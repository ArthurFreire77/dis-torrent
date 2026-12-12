import test from 'node:test'
import assert from 'node:assert/strict'
import { build } from 'esbuild'
import { CHUNK } from '../src/services/fileRules.ts'

// Recuperação da Parte 7.8: o módulo real importa serviços e Tauri; aqui os
// dois entram como stubs mutáveis para simular plano, registro e salvamento.
const svc: any = { kind: 'browser' }
const calls = {
  register: [] as unknown[][],
  plans: [] as unknown[][],
  invoke: [] as [string, any][],
  spool: [] as unknown[][],
}
;(globalThis as any).__recoveryServices = svc
;(globalThis as any).__recoveryInvoke = async (cmd: string, args: any) => {
  calls.invoke.push([cmd, args])
  return 'C:/saida/arquivo.bin'
}

const bundle = await build({
  absWorkingDir: process.cwd(),
  entryPoints: ['src/services/fileSwarm.ts'],
  bundle: true,
  format: 'esm',
  platform: 'node',
  write: false,
  logLevel: 'silent',
  plugins: [{
    name: 'stubs-da-recuperacao',
    setup(build) {
      build.onResolve({ filter: /^\.\/index$/ }, (args) => {
        if (!args.importer.endsWith('fileSwarm.ts')) return undefined
        return { path: 'services-index', namespace: 'recuperacao' }
      })
      build.onResolve({ filter: /^@tauri-apps\/api\/core$/ }, () => ({
        path: 'tauri-core',
        namespace: 'recuperacao',
      }))
      build.onLoad({ filter: /.*/, namespace: 'recuperacao' }, (args) => ({
        contents: args.path === 'services-index'
          ? 'export const services = globalThis.__recoveryServices'
          : 'export const invoke = (...a) => globalThis.__recoveryInvoke(...a)',
        loader: 'js',
      }))
    },
  }],
})

const encoded = Buffer.from(bundle.outputFiles[0].text).toString('base64')
const mod = await import(`data:text/javascript;base64,${encoded}`)

const META = { file_id: 'file-antigo', name: 'antigo.bin', size: 300 * 1024, chunks: 2, hash: 'hash-do-arquivo' }

function fakeStorage() {
  const values = new Map<string, string>()
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => { values.set(key, String(value)) },
    removeItem: (key: string) => { values.delete(key) },
    clear: () => { values.clear() },
  }
}

const originalStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')
const originalWindow = Object.getOwnPropertyDescriptor(globalThis, 'window')

function newSwarm() {
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: fakeStorage() })
  const swarm = new (mod as any).FileSwarm()
  // O foco é o plano e a atribuição de fonte; o laço de pedidos tem testes próprios.
  swarm.fetchSwarm = async () => {}
  return swarm
}

function plan(over: Record<string, unknown> = {}) {
  return {
    file_id: META.file_id,
    name: META.name,
    size: META.size,
    chunks: META.chunks,
    hash: META.hash,
    owner_fp: 'fp-autor',
    missing_count: 2,
    missing_ranges: [{ start: 0, end: 1 }],
    next_cursor: 0,
    holders: [],
    known_verified: 0,
    checked_peers: 0,
    complete: false,
    available: false,
    reason: null,
    ...over,
  }
}

function reset() {
  calls.register.length = 0
  calls.plans.length = 0
  calls.invoke.length = 0
  calls.spool.length = 0
  svc.kind = 'browser'
  delete svc.fileRecoveryRegister
  delete svc.fileRecoveryPlan
  delete svc.fileRecoveryRequest
  delete svc.spoolFinish
  delete svc.fileRequestChunk
}

test.afterEach(() => {
  if (originalStorage) Object.defineProperty(globalThis, 'localStorage', originalStorage)
  else delete (globalThis as any).localStorage
  if (originalWindow) Object.defineProperty(globalThis, 'window', originalWindow)
  else delete (globalThis as any).window
  reset()
})

test('recupera conversa antiga: registra o autor e usa só as fontes do plano', async () => {
  const swarm = newSwarm()
  svc.fileRecoveryRegister = async (...args: unknown[]) => { calls.register.push(args); return true }
  svc.fileRecoveryPlan = async (...args: unknown[]) => {
    calls.plans.push(args)
    return plan({
      available: true,
      holders: [
        { peer_fp: 'fp-replica', verified: true, verified_at: 1 },
        { peer_fp: 'fp-autor', verified: false, verified_at: 0 },
      ],
    })
  }

  const resultado = await swarm.recover(META, 'fp-autor')

  assert.equal(resultado?.available, true)
  assert.deepEqual(calls.register, [[META.file_id, META.name, META.size, META.chunks, META.hash, 'fp-autor']])
  assert.deepEqual(calls.plans, [[META.file_id, [0, 1]]])
  const sf = swarm.files.get(META.file_id)
  assert.ok(sf, 'o metadado da mensagem prepara o arquivo mesmo sem anúncio')
  assert.equal(sf.owner_fp, 'fp-autor')
  assert.deepEqual([...sf.seeders].sort(), ['fp-autor', 'fp-replica'])
  assert.deepEqual([...sf.recoverySources].sort(), ['fp-autor', 'fp-replica'])
})

test('sem réplica verificada online falha com o motivo do plano e não inventa fonte', async () => {
  const swarm = newSwarm()
  svc.fileRecoveryRegister = async () => true
  svc.fileRecoveryPlan = async () => plan({
    available: false,
    reason: 'as réplicas verificadas deste arquivo estão offline',
  })

  await assert.rejects(
    () => swarm.recover(META, 'fp-autor'),
    /réplicas verificadas deste arquivo estão offline/,
  )
  const sf = swarm.files.get(META.file_id)
  assert.ok(sf)
  assert.equal(sf.seeders.size, 0)
  assert.equal(sf.recoverySources, undefined)
})

test('erro de registro aparece junto do erro do catálogo para não esconder a causa', async () => {
  const swarm = newSwarm()
  svc.fileRecoveryRegister = async () => { throw new Error('quota do Storage Guard cheia') }
  svc.fileRecoveryPlan = async () => { throw new Error('arquivo desconhecido no catálogo') }

  await assert.rejects(
    () => swarm.recover(META, 'fp-autor'),
    /arquivo desconhecido no catálogo — registro local falhou: quota do Storage Guard cheia/,
  )
})

test('singleSource só aceita quem serviu todos os blocos da sessão', () => {
  const swarm = newSwarm()
  const sf = swarm.ensureFromMeta(META, 'fp-autor')
  sf.have.add(0)
  sf.have.add(1)
  sf.blockSources = new Map([[0, 'peer-a'], [1, 'peer-a']])
  assert.equal(swarm.singleSource(sf), 'peer-a')

  sf.blockSources = new Map([[0, 'peer-a'], [1, 'peer-b']])
  assert.equal(swarm.singleSource(sf), null, 'arquivo montado de dois peers não é réplica de nenhum')

  sf.blockSources = new Map()
  assert.equal(swarm.singleSource(sf), null, 'sem prova de origem não há réplica')

  sf.have.delete(1)
  sf.blockSources = new Map([[0, 'peer-a']])
  assert.equal(swarm.singleSource(sf), null, 'arquivo incompleto nunca vira réplica')
})

test('save_file_stream registra a fonte apenas quando ela serviu o arquivo inteiro', async () => {
  const swarm = newSwarm()
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    value: { __TAURI_INTERNALS__: {}, setTimeout, clearTimeout },
  })
  const sf = swarm.ensureFromMeta(META, 'fp-autor')
  sf.have.add(0)
  sf.have.add(1)
  sf.data.set(0, new Uint8Array(CHUNK))
  sf.data.set(1, new Uint8Array(META.size - CHUNK))
  sf.blockSources = new Map([[0, 'peer-a'], [1, 'peer-a']])

  await swarm.download(sf)
  assert.equal(calls.invoke.length, 2)
  assert.deepEqual(calls.invoke.map(([, args]) => args.sourceFp), ['peer-a', 'peer-a'])
  assert.equal(calls.invoke[1][1].flush, true)
  assert.equal(calls.invoke[1][1].expectBlake3, META.hash)

  calls.invoke.length = 0
  sf.blockSources = new Map([[0, 'peer-a'], [1, 'peer-b']])
  await swarm.download(sf)
  assert.deepEqual(calls.invoke.map(([, args]) => args.sourceFp), [null, null])
})

test('spool_finish de arquivo grande só recebe fonte única', async () => {
  const swarm = newSwarm()
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    value: { __TAURI_INTERNALS__: {}, setTimeout, clearTimeout },
  })
  svc.spoolFinish = async (...args: unknown[]) => { calls.spool.push(args); return 'C:/Downloads/antigo.bin' }
  const sf = swarm.ensureFromMeta(META, 'fp-autor')
  sf.onDisk = true
  sf.have.add(0)
  sf.have.add(1)
  sf.blockSources = new Map([[0, 'peer-a'], [1, 'peer-a']])

  await swarm.download(sf)
  assert.equal(calls.spool.length, 1)
  assert.equal(calls.spool[0][4], 'peer-a')

  calls.spool.length = 0
  sf.blockSources = new Map([[0, 'peer-a'], [1, 'peer-b']])
  await swarm.download(sf)
  assert.equal(calls.spool[0][4], null, 'fonte mista não vira réplica verificada')
})
