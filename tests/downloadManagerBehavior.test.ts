import test from 'node:test'
import assert from 'node:assert/strict'
import { Buffer } from 'node:buffer'
import { build } from 'esbuild'
import { blake3Hex } from '../src/services/downloadQueue.ts'

const LS_KEY = 'distorrent:downloads:v1'
const SWARM_GLOBAL = '__distorrentDownloadManagerBehaviorSwarm'

const bundle = await build({
  absWorkingDir: process.cwd(),
  entryPoints: ['src/services/downloadManager.ts'],
  bundle: true,
  format: 'esm',
  platform: 'node',
  write: false,
  logLevel: 'silent',
  plugins: [{
    name: 'fake-file-swarm',
    setup(build) {
      build.onResolve({ filter: /^\.\/fileSwarm$/ }, () => ({ path: 'fileSwarm', namespace: 'download-test' }))
      build.onLoad({ filter: /.*/, namespace: 'download-test' }, () => ({
        contents: `export const fileSwarm = globalThis.${SWARM_GLOBAL}`,
        loader: 'js',
      }))
    },
  }],
})
const managerCode = bundle.outputFiles[0].text
const originalStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')
let moduleSequence = 0

test.afterEach(() => {
  if (originalStorage) Object.defineProperty(globalThis, 'localStorage', originalStorage)
  else delete (globalThis as any).localStorage
  delete (globalThis as any)[SWARM_GLOBAL]
})

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej })
  return { promise, resolve, reject }
}

function fakeStorage() {
  const values = new Map<string, string>()
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => { values.set(key, String(value)) },
    removeItem: (key: string) => { values.delete(key) },
    clear: () => { values.clear() },
  }
}

async function loadManager(swarm: any, storage: ReturnType<typeof fakeStorage>) {
  ;(globalThis as any)[SWARM_GLOBAL] = swarm
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: storage })
  const encoded = Buffer.from(managerCode).toString('base64')
  const module = await import(`data:text/javascript;base64,${encoded}#${++moduleSequence}`)
  return module.downloadManager as any
}

function storedItems(storage: ReturnType<typeof fakeStorage>): any[] {
  return JSON.parse(storage.getItem(LS_KEY) ?? '[]')
}

function makeFile(bytes: Uint8Array, onDisk = false) {
  return {
    file_id: 'file-1',
    name: 'arquivo.bin',
    size: bytes.length,
    chunks: 1,
    hash: blake3Hex(bytes),
    have: new Set([0]),
    data: new Map([[0, bytes]]),
    seeders: new Set(['peer-1']),
    owner_fp: 'peer-1',
    lastSeen: new Map([['peer-1', Date.now()]]),
    pendingWrites: 0,
    onDisk,
  }
}

function makeSwarm(sf: any) {
  const calls = { download: 0, fetch: 0, invalidate: 0, mark: 0, release: 0 }
  const swarm = {
    files: new Map([[sf.file_id, sf]]),
    lastError: null,
    resetForRetry: () => {},
    resumeFile: () => {},
    pauseFile: () => {},
    fetchSwarm: async () => { calls.fetch++ },
    pruneSeeders: () => {},
    restoreSeeds: async () => 0,
    assembleAndDownload: () => { throw new Error('montagem não configurada') },
    download: async () => { throw new Error('salvamento não configurado') },
    markDownloaded: () => { calls.mark++ },
    rememberSeedPath: async () => {},
    invalidateChunks: () => {
      calls.invalidate++
      sf.have.clear()
      sf.data.clear()
      sf.completed = false
    },
    releaseChunks: () => { calls.release++ },
  }
  return { swarm, calls }
}

function enqueue(manager: any, sf: any) {
  return manager.enqueue({
    file_id: sf.file_id,
    name: sf.name,
    size: sf.size,
    chunks: sf.chunks,
    hash: sf.hash,
  })
}

async function flushPromises() {
  await new Promise<void>((resolve) => setImmediate(resolve))
  await new Promise<void>((resolve) => setImmediate(resolve))
}

test('cancelar na verificação não salva, não conclui e persiste cancelled/remoção', async () => {
  const bytes = new Uint8Array([1, 2, 3])
  const sf = makeFile(bytes)
  const { swarm, calls } = makeSwarm(sf)
  const storage = fakeStorage()
  const manager = await loadManager(swarm, storage)
  const arrayBuffer = deferred<ArrayBuffer>()
  let downloadCalls = 0
  const done: any[] = []
  swarm.assembleAndDownload = () => ({ arrayBuffer: () => arrayBuffer.promise })
  swarm.download = async () => { downloadCalls++; return '/nao-deve-salvar' }
  manager.onDone((item: any) => { done.push(item) })

  enqueue(manager, sf)
  assert.equal(manager.get(sf.file_id).status, 'verifying')
  manager.cancel(sf.file_id)
  assert.equal(manager.get(sf.file_id).status, 'cancelled')
  assert.equal(storedItems(storage)[0].status, 'cancelled')

  arrayBuffer.resolve(bytes.slice().buffer)
  await flushPromises()
  const cancelled = manager.get(sf.file_id)
  assert.equal(cancelled.status, 'cancelled')
  assert.equal(cancelled.progress, 0)
  assert.equal(cancelled.savedPath, undefined)
  assert.equal(downloadCalls, 0)
  assert.equal(calls.mark, 0)
  assert.equal(done.length, 0)

  manager.remove(sf.file_id)
  assert.deepEqual(storedItems(storage), [])
  const reloaded = await loadManager(swarm, storage)
  assert.deepEqual(await reloaded.load(), [])
})

test('cancelar depois do início do salvamento é tarde: conclui e persiste sem estado impossível', async () => {
  const bytes = new Uint8Array([4, 5, 6])
  const sf = makeFile(bytes, true)
  const { swarm } = makeSwarm(sf)
  const storage = fakeStorage()
  const manager = await loadManager(swarm, storage)
  const saving = deferred<string>()
  const done = deferred<any>()
  swarm.download = async () => {
    const path = await saving.promise
    sf.savedPath = path
    return path
  }
  manager.onDone(done.resolve)

  enqueue(manager, sf)
  assert.equal(manager.get(sf.file_id).status, 'saving')
  manager.cancel(sf.file_id)
  assert.equal(manager.get(sf.file_id).status, 'saving')
  saving.resolve('/downloads/arquivo.bin')
  const completed = await done.promise

  assert.equal(completed.status, 'completed')
  assert.equal(completed.progress, 100)
  assert.equal(completed.savedPath, '/downloads/arquivo.bin')
  assert.equal(manager.get(sf.file_id).status, 'completed')
  assert.deepEqual(storedItems(storage).map((item) => ({
    status: item.status,
    progress: item.progress,
    savedPath: item.savedPath,
  })), [{ status: 'completed', progress: 100, savedPath: '/downloads/arquivo.bin' }])

  manager.clearFinished()
  assert.deepEqual(storedItems(storage), [])
  const reloaded = await loadManager(swarm, storage)
  assert.deepEqual(await reloaded.load(), [])
})

test('re-download grande sem os bytes no spool reinicia a transferência em vez de salvar de novo', async () => {
  const bytes = new Uint8Array([7, 8, 9])
  const sf = makeFile(bytes, true)
  const { swarm, calls } = makeSwarm(sf)
  const storage = fakeStorage()
  const manager = await loadManager(swarm, storage)
  const firstDone = deferred<any>()
  swarm.download = async () => {
    calls.download++
    if (sf.have.size !== sf.chunks) throw new Error('spool já foi movido')
    sf.savedPath = '/downloads/primeira.bin'
    return sf.savedPath
  }
  swarm.markDownloaded = () => {
    calls.mark++
    sf.have.clear()
    sf.data.clear()
    sf.completed = true
  }
  manager.onDone(firstDone.resolve)

  enqueue(manager, sf)
  await firstDone.promise
  assert.equal(calls.download, 1)
  assert.equal(sf.have.size, 0)

  await manager.redownload(sf.file_id)
  const restarted = manager.get(sf.file_id)
  assert.equal(restarted.status, 'downloading')
  assert.equal(restarted.progress, 0)
  assert.equal(restarted.savedPath, undefined)
  assert.equal(calls.download, 1, 'não pode tentar spoolFinish sem os blocos')
  assert.equal(calls.invalidate, 1, 'descarta a reserva e o spool anterior')
  assert.ok(calls.fetch > 0, 'volta a buscar os blocos no swarm')
  assert.ok(['queued', 'downloading'].includes(storedItems(storage)[0].status))

  manager.cancel(sf.file_id)
  await flushPromises()
})

test('limite de transferências simultâneas é aplicado e fica entre 1 e 16', async () => {
  const { swarm } = makeSwarm(makeFile(new Uint8Array([1])))
  const manager = await loadManager(swarm, fakeStorage())
  manager.setMaxTransfers(99)
  assert.equal(manager.maxActiveTransfers, 16)
  manager.setMaxTransfers(0)
  assert.equal(manager.maxActiveTransfers, 1)
  manager.setMaxTransfers(4)
  assert.equal(manager.maxActiveTransfers, 4)
})

test('re-download pequeno com bytes disponíveis continua salvando outra cópia', async () => {
  const bytes = new Uint8Array([10, 11, 12])
  const sf = makeFile(bytes)
  const { swarm, calls } = makeSwarm(sf)
  const storage = fakeStorage()
  const manager = await loadManager(swarm, storage)
  const done = deferred<any>()
  swarm.assembleAndDownload = () => new Blob([bytes])
  swarm.download = async () => {
    calls.download++
    return `/downloads/copia-${calls.download}.bin`
  }
  manager.onDone(done.resolve)

  enqueue(manager, sf)
  await done.promise
  await manager.redownload(sf.file_id)

  assert.equal(calls.download, 2)
  assert.equal(calls.invalidate, 0)
  assert.equal(manager.get(sf.file_id).status, 'completed')
  assert.equal(sf.have.size, sf.chunks)
})
