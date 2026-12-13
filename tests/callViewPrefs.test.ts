import test from 'node:test'
import assert from 'node:assert/strict'
import {
  CALL_VIEW_STORAGE_KEY,
  getCallViewPrefs,
  readCallViewPrefs,
  saveCallViewPrefs,
  type KeyValueStorage,
} from '../src/services/callViewPrefs.ts'

function fakeStorage(initial?: string): KeyValueStorage & { raw: () => string } {
  const data = new Map<string, string>()
  if (initial !== undefined) data.set(CALL_VIEW_STORAGE_KEY, initial)
  return {
    getItem: (key) => data.get(key) ?? null,
    setItem: (key, value) => { data.set(key, value) },
    raw: () => data.get(CALL_VIEW_STORAGE_KEY) ?? '',
  }
}

test('sem nada salvo, ninguém está com vídeo desativado', () => {
  const storage = fakeStorage()
  assert.deepEqual(readCallViewPrefs(storage), {})
  assert.deepEqual(getCallViewPrefs('aaaa', storage), { videoOff: false })
})

test('desativar vídeo persiste e volta na próxima leitura', () => {
  const storage = fakeStorage()
  const saved = saveCallViewPrefs('bbbb', { videoOff: true }, storage)
  assert.deepEqual(saved, { videoOff: true })
  assert.deepEqual(readCallViewPrefs(storage), { bbbb: { videoOff: true } })
  assert.deepEqual(getCallViewPrefs('bbbb', storage), { videoOff: true })
})

test('religar o vídeo sobrescreve a preferência anterior', () => {
  const storage = fakeStorage()
  saveCallViewPrefs('bbbb', { videoOff: true }, storage)
  saveCallViewPrefs('bbbb', { videoOff: false }, storage)
  assert.deepEqual(readCallViewPrefs(storage), { bbbb: { videoOff: false } })
})

test('JSON corrompido não derruba o app nem inventa estado', () => {
  const storage = fakeStorage('{isso não é json')
  assert.deepEqual(readCallViewPrefs(storage), {})
  assert.deepEqual(getCallViewPrefs('bbbb', storage), { videoOff: false })
})

test('lista/valor estranho é ignorado em vez de virar preferência', () => {
  const storage = fakeStorage(JSON.stringify({ bbbb: { videoOff: 'sim' }, cccc: null }))
  assert.deepEqual(readCallViewPrefs(storage), {
    bbbb: { videoOff: false },
    cccc: { videoOff: false },
  })
})

test('fingerprint vazio ou gigante não é salvo', () => {
  const storage = fakeStorage()
  saveCallViewPrefs('', { videoOff: true }, storage)
  saveCallViewPrefs('x'.repeat(129), { videoOff: true }, storage)
  assert.equal(storage.raw(), '')
})

test('o armazenamento cresce no máximo 256 participantes', () => {
  const storage = fakeStorage()
  for (let i = 0; i < 260; i++) {
    saveCallViewPrefs(`fp-${String(i).padStart(3, '0')}`, { videoOff: i % 2 === 0 }, storage)
  }
  const all = readCallViewPrefs(storage)
  assert.equal(Object.keys(all).length, 256)
  assert.equal(all['fp-000'], undefined, 'os mais antigos saem primeiro')
  assert.deepEqual(all['fp-259'], { videoOff: false })
})

test('falha ao gravar (cota cheia) devolve a preferência sem quebrar', () => {
  const storage: KeyValueStorage = {
    getItem: () => null,
    setItem: () => { throw new Error('QuotaExceededError') },
  }
  assert.deepEqual(saveCallViewPrefs('bbbb', { videoOff: true }, storage), { videoOff: true })
})

test('sem storage (modo restrito) a leitura é vazia e não lança', () => {
  assert.deepEqual(readCallViewPrefs(null), {})
  assert.deepEqual(saveCallViewPrefs('bbbb', { videoOff: true }, null), { videoOff: true })
})
