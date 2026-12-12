import test from 'node:test'
import assert from 'node:assert/strict'
import { Buffer } from 'node:buffer'
import { build } from 'esbuild'
import { MAX_FILE_SIZE, CHUNK } from '../src/services/fileRules.ts'

const MAX_BLOCOS = Math.ceil(MAX_FILE_SIZE / CHUNK)

// O módulo real importa o seletor de serviços e a API Tauri; aqui só o
// catálogo interessa, então esses dois entram como stubs.
const bundle = await build({
  absWorkingDir: process.cwd(),
  entryPoints: ['src/services/fileSwarm.ts'],
  bundle: true,
  format: 'esm',
  platform: 'node',
  write: false,
  logLevel: 'silent',
  plugins: [{
    name: 'stubs-do-swarm',
    setup(build) {
      build.onResolve({ filter: /^\.\/index$/ }, (args) => {
        if (!args.importer.endsWith('fileSwarm.ts')) return undefined
        return { path: 'services-index', namespace: 'swarm-catalog' }
      })
      build.onResolve({ filter: /^@tauri-apps\/api\/core$/ }, () => ({
        path: 'tauri-core',
        namespace: 'swarm-catalog',
      }))
      build.onLoad({ filter: /.*/, namespace: 'swarm-catalog' }, (args) => ({
        contents: args.path === 'services-index'
          ? 'export const services = { kind: "browser" }'
          : 'export const invoke = async () => null',
        loader: 'js',
      }))
    },
  }],
})

const encoded = Buffer.from(bundle.outputFiles[0].text).toString('base64')
const mod = await import(`data:text/javascript;base64,${encoded}`)

const originalStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')

function fakeStorage() {
  const values = new Map<string, string>()
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => { values.set(key, String(value)) },
    removeItem: (key: string) => { values.delete(key) },
    clear: () => { values.clear() },
  }
}

function newSwarm() {
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: fakeStorage() })
  return new (mod as any).FileSwarm() as {
    files: Map<string, any>
    lastError: string | null
    onAnnounce(file_id: string, name: string, size: number, chunks: number, hash: string, from_fp: string, chunkHashes?: string[]): boolean
  }
}

test.afterEach(() => {
  if (originalStorage) Object.defineProperty(globalThis, 'localStorage', originalStorage)
  else delete (globalThis as any).localStorage
})

test('flood de anúncios não passa do teto do catálogo', () => {
  const swarm = newSwarm()
  for (let i = 0; i < 1200; i++) {
    assert.equal(
      swarm.onAnnounce(`f${i}`, `arquivo-${i}.bin`, 1024, 1, 'h', 'peer-flood'),
      true,
      'com despejo do passivo mais antigo o anúncio cabe',
    )
    assert.ok(swarm.files.size <= 1000, 'catálogo nunca cresce sem teto')
  }
  assert.equal(swarm.files.size, 1000)
})

test('anúncio com download em andamento não é despejado pelo flood', () => {
  const swarm = newSwarm()
  assert.equal(swarm.onAnnounce('ativo', 'ativo.bin', 1024, 1, 'h', 'peer-a'), true)
  swarm.files.get('ativo')!.have.add(0)
  for (let i = 0; i < 1100; i++) {
    swarm.onAnnounce(`g${i}`, 'g.bin', 1024, 1, 'h', 'peer-b')
  }
  assert.ok(swarm.files.has('ativo'), 'arquivo com progresso não pode ser despejado')
  assert.ok(swarm.files.size <= 1000)
})

test('orçamento de blocos recusa anúncio quando não há passivo para despejar', () => {
  const swarm = newSwarm()
  let aceitos = 0
  for (;;) {
    const id = `grande${aceitos}`
    const ok = swarm.onAnnounce(id, 'grande.bin', MAX_FILE_SIZE, MAX_BLOCOS, 'h', 'peer-z')
    if (!ok) break
    swarm.files.get(id)!.have.add(0)
    aceitos++
    assert.ok(aceitos < 20, 'guarda deveria parar antes')
  }
  assert.ok(aceitos >= 7, 'os primeiros arquivos grandes cabem')
  assert.equal(swarm.lastError, 'catálogo de arquivos cheio — anúncio ignorado')
})
