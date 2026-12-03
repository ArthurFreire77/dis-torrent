import test from 'node:test'
import assert from 'node:assert/strict'
import {
  decideDownloadAction, canDownload, confirmLargeDestination,
  type LargeDestinationDeps,
} from '../src/services/downloadActionRules.ts'

const LARGE = 512 * 1024 * 1024

function fakeDestination(over: Partial<LargeDestinationDeps> = {}) {
  const calls: string[] = []
  const deps: LargeDestinationDeps = {
    getDir: async () => { calls.push('get'); return '/antiga' },
    getFreeBytes: async () => 1000,
    chooseDir: async () => { calls.push('choose'); return '/nova' },
    setDir: async () => { calls.push('set') },
    ...over,
  }
  return { deps, calls }
}

test('download novo entra na fila', () => {
  assert.equal(decideDownloadAction(false, undefined), 'enqueued')
})

test('pausado retoma (não reinicia nem duplica)', () => {
  assert.equal(decideDownloadAction(false, 'paused'), 'resumed')
})

test('falhou tenta de novo pelo gesto do usuário', () => {
  assert.equal(decideDownloadAction(false, 'failed'), 'retried')
})

test('já concluído pela fila: salvar OUTRA cópia', () => {
  assert.equal(decideDownloadAction(true, 'completed'), 'resaved')
})

test('completo no swarm e nunca salvo passa pela FILA (verifica o hash)', () => {
  assert.equal(decideDownloadAction(true, undefined), 'enqueued')
})

test('completo e ainda na fila (verificando/salvando) não duplica o ciclo', () => {
  assert.equal(decideDownloadAction(true, 'verifying'), 'enqueued')
  assert.equal(decideDownloadAction(true, 'saving'), 'enqueued')
})

test('botão só habilita quando o anúncio chegou', () => {
  assert.equal(canDownload(false), false)
  assert.equal(canDownload(true), true)
})

test('destino grande: falha ao ler a pasta cancela antes de baixar', async () => {
  const { deps, calls } = fakeDestination({ getDir: async () => { throw new Error('sem preferência') } })
  assert.equal(await confirmLargeDestination({ name: 'a.bin', size: LARGE }, true, deps), false)
  assert.deepEqual(calls, [])
})

test('destino grande: falha ao gravar a escolha também cancela', async () => {
  const { deps, calls } = fakeDestination({ setDir: async () => { throw new Error('disco cheio') } })
  assert.equal(await confirmLargeDestination({ name: 'a.bin', size: LARGE }, true, deps), false)
  assert.deepEqual(calls, ['get', 'choose'])
})

test('destino grande: cancelar o seletor não grava nem baixa', async () => {
  const { deps, calls } = fakeDestination({ chooseDir: async () => null })
  assert.equal(await confirmLargeDestination({ name: 'a.bin', size: LARGE }, true, deps), false)
  assert.deepEqual(calls, ['get'])
})

test('destino grande: escolha confirmada é persistida; arquivo pequeno não pergunta', async () => {
  const grande = fakeDestination()
  assert.equal(await confirmLargeDestination({ name: 'a.bin', size: LARGE }, true, grande.deps), true)
  assert.deepEqual(grande.calls, ['get', 'choose', 'set'])
  const pequeno = fakeDestination()
  assert.equal(await confirmLargeDestination({ name: 'a.txt', size: 10 }, true, pequeno.deps), true)
  assert.deepEqual(pequeno.calls, [])
})

test('arquivo grande é o que pede pasta (>= 512 MB)', async () => {
  const { LARGE_DOWNLOAD_BYTES } = await import('../src/services/downloadDirPrompt.ts')
  assert.equal(LARGE_DOWNLOAD_BYTES, 512 * 1024 * 1024)
  assert.ok(LARGE_DOWNLOAD_BYTES > 512 * 1024 * 1024 - 1)
})
