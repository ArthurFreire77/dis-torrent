import test from 'node:test'
import assert from 'node:assert/strict'

import {
  createCollabState,
  setCollabRole,
  nextLamport,
  makeCollabOp,
  applyCollabOperation,
  mergeCollabOps,
  liveCollabObjects,
  snapshotCollab,
  restoreCollabSnapshot,
  opsSince,
  setCollabOwner,
  newCollabObjectId,
  DEFAULT_COLLAB_LIMITS,
} from '../src/services/collabObjects.ts'
import type { CollabState, CollabOperation } from '../src/services/collabObjects.ts'

const OWNER = 'fp-owner'
const ALICE = 'fp-alice'
const BOB = 'fp-bob'

function stateWithEditors(): CollabState {
  const state = createCollabState(OWNER)
  setCollabRole(state, OWNER, ALICE, 'editor')
  setCollabRole(state, OWNER, BOB, 'editor')
  return state
}

test('add cria objeto e reaplicar a mesma operação é idempotente', () => {
  const state = stateWithEditors()
  const op = makeCollabOp('add', 'obj-1', ALICE, nextLamport(state), { type: 'note', data: 'olá' })
  assert.equal(applyCollabOperation(state, op).applied, true)
  const aposPrimeira = liveCollabObjects(state)
  assert.equal(aposPrimeira.length, 1)
  assert.equal(aposPrimeira[0].author, ALICE)
  assert.equal(aposPrimeira[0].data, 'olá')
  assert.equal(aposPrimeira[0].version, 1)
  const duplicada = applyCollabOperation(state, op)
  assert.equal(duplicada.ok, false)
  assert.equal(duplicada.reason, 'duplicada')
  assert.equal(liveCollabObjects(state).length, 1)
})

test('update e move por lamport maior vencem; operação atrasada não ressuscita o passado', () => {
  const state = stateWithEditors()
  mergeCollabOps(state, [
    makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note', data: 'v1' }),
    makeCollabOp('update', 'obj-1', BOB, 5, { data: 'v5' }),
    makeCollabOp('move', 'obj-1', ALICE, 3, { x: 10, y: 20 }),
  ])
  const obj = liveCollabObjects(state)[0]
  assert.equal(obj.data, 'v5')
  assert.equal(obj.x, 10)
  assert.equal(obj.lamport, 5)
  assert.equal(obj.lastAuthor, BOB)
  assert.equal(obj.version, 3)
})

test('empate de lamport é resolvido por autor de forma determinística', () => {
  const s1 = stateWithEditors()
  mergeCollabOps(s1, [
    makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note' }),
    makeCollabOp('update', 'obj-1', ALICE, 7, { data: 'de-alice' }),
    makeCollabOp('update', 'obj-1', BOB, 7, { data: 'de-bob' }),
  ])
  const s2 = stateWithEditors()
  mergeCollabOps(s2, [
    makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note' }),
    makeCollabOp('update', 'obj-1', BOB, 7, { data: 'de-bob' }),
    makeCollabOp('update', 'obj-1', ALICE, 7, { data: 'de-alice' }),
  ])
  assert.deepEqual(liveCollabObjects(s1), liveCollabObjects(s2))
  assert.equal(liveCollabObjects(s1)[0].data, 'de-bob')
})

test('estado final é igual em qualquer ordem de chegada (concorrência real, op a op)', () => {
  const ops: CollabOperation[] = [
    makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'whiteboard', data: 'traço' }),
    makeCollabOp('add', 'obj-2', BOB, 2, { type: 'note', data: 'postit' }),
    makeCollabOp('update', 'obj-1', BOB, 4, { data: 'traço 2' }),
    makeCollabOp('move', 'obj-2', ALICE, 6, { x: 50, y: 60 }),
    makeCollabOp('delete', 'obj-2', BOB, 8),
    makeCollabOp('update', 'obj-1', ALICE, 9, { w: 400, h: 300 }),
  ]
  const s1 = stateWithEditors()
  mergeCollabOps(s1, ops)
  const s2 = stateWithEditors()
  for (const op of [ops[3], ops[0], ops[5], ops[2], ops[4], ops[1]]) {
    assert.equal(applyCollabOperation(s2, op).ok, true, op.kind)
  }
  assert.equal(s1.lamport, s2.lamport)
  assert.deepEqual(liveCollabObjects(s1), liveCollabObjects(s2))
  const vivos = liveCollabObjects(s1)
  assert.equal(vivos.length, 1)
  assert.equal(vivos[0].id, 'obj-1')
  assert.equal(vivos[0].data, 'traço 2')
  assert.equal(vivos[0].w, 400)
})

test('delete é tombstone: update posterior não ressuscita', () => {
  const state = stateWithEditors()
  mergeCollabOps(state, [
    makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note' }),
    makeCollabOp('delete', 'obj-1', ALICE, 2),
    makeCollabOp('update', 'obj-1', BOB, 3, { data: 'fantasma' }),
  ])
  assert.equal(liveCollabObjects(state).length, 0)
})

test('permissões: viewer não escreve; editor não apaga alheio; dono da sala apaga tudo', () => {
  const state = createCollabState(OWNER)
  setCollabRole(state, OWNER, ALICE, 'editor')
  setCollabRole(state, OWNER, BOB, 'editor')
  mergeCollabOps(state, [makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note', data: 'da alice' })])

  const deDesconhecido = makeCollabOp('update', 'obj-1', 'fp-z', 2, { data: 'intruso' })
  assert.equal(applyCollabOperation(state, deDesconhecido).reason, 'sem permissão de escrita')

  const updateAlheio = makeCollabOp('update', 'obj-1', BOB, 3, { data: 'editado por bob' })
  assert.equal(applyCollabOperation(state, updateAlheio).ok, true)

  applyCollabOperation(state, makeCollabOp('delete', 'obj-1', BOB, 4))
  assert.equal(liveCollabObjects(state).length, 1, 'editor não apaga objeto alheio')

  mergeCollabOps(state, [makeCollabOp('add', 'obj-2', BOB, 5, { type: 'note' })])
  assert.equal(applyCollabOperation(state, makeCollabOp('delete', 'obj-2', BOB, 6)).ok, true)
  assert.equal(liveCollabObjects(state).length, 1)

  applyCollabOperation(state, makeCollabOp('delete', 'obj-1', OWNER, 7))
  assert.equal(liveCollabObjects(state).length, 0)
})

test('autor não pode ser forjado quando o transporte autentica o remetente', () => {
  const state = stateWithEditors()
  const forjada = makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note' })
  const r = applyCollabOperation(state, forjada, BOB)
  assert.equal(r.ok, false)
  assert.match(r.reason ?? '', /não confere/)
  assert.equal(liveCollabObjects(state).length, 0)
})

test('limites: conteúdo acima do máximo, relógio inválido e salto de relógio são recusados', () => {
  const state = stateWithEditors()
  const grande = 'x'.repeat(DEFAULT_COLLAB_LIMITS.maxDataChars + 1)
  assert.equal(
    applyCollabOperation(state, makeCollabOp('add', 'obj-1', ALICE, 1, { data: grande })).ok,
    false,
  )
  assert.equal(applyCollabOperation(state, makeCollabOp('add', 'obj-2', ALICE, 0)).ok, false)
  assert.equal(applyCollabOperation(state, makeCollabOp('add', 'obj-3', ALICE, 1.5)).ok, false)
  const salto = makeCollabOp('add', 'obj-4', ALICE, DEFAULT_COLLAB_LIMITS.maxLamportJump + 1)
  assert.match(applyCollabOperation(state, salto).reason ?? '', /relógio/)
  assert.equal(liveCollabObjects(state).length, 0)
})

test('limite de objetos é aplicado por evicção determinística e converge entre peers', () => {
  const limits = { maxObjects: 3, maxDataChars: 100, maxOpsLog: 500, maxLamportJump: 10000 }
  const mkState = () => {
    const s = createCollabState(OWNER, limits)
    setCollabRole(s, OWNER, ALICE, 'editor')
    setCollabRole(s, OWNER, BOB, 'editor')
    return s
  }
  const ops: CollabOperation[] = [1, 2, 3, 4, 5].map((i) =>
    makeCollabOp('add', `obj-${i}`, i % 2 ? ALICE : BOB, i, { type: 'note', data: `n${i}` }),
  )
  const s1 = mkState()
  mergeCollabOps(s1, ops)
  const s2 = mkState()
  for (const op of [...ops].reverse()) {
    assert.equal(applyCollabOperation(s2, op).ok, true)
  }
  const vivos1 = liveCollabObjects(s1)
  assert.equal(vivos1.length, 3)
  assert.deepEqual(vivos1, liveCollabObjects(s2))
  assert.deepEqual(
    vivos1.map((o) => o.id).sort(),
    ['obj-3', 'obj-4', 'obj-5'],
  )
})

test('recuperação após desconexão: snapshot, opsSince e reenvio idempotente', () => {
  const origem = stateWithEditors()
  mergeCollabOps(origem, [
    makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note', data: 'antes' }),
    makeCollabOp('move', 'obj-1', ALICE, 2, { x: 5, y: 5 }),
  ])
  const snap = snapshotCollab(origem)
  const reconectado = restoreCollabSnapshot(snap, OWNER)
  setCollabRole(reconectado, OWNER, ALICE, 'editor')
  setCollabRole(reconectado, OWNER, BOB, 'editor')
  assert.deepEqual(liveCollabObjects(reconectado), liveCollabObjects(origem))

  mergeCollabOps(origem, [
    makeCollabOp('update', 'obj-1', BOB, 3, { data: 'depois' }),
    makeCollabOp('add', 'obj-2', BOB, 4, { type: 'note', data: 'novo' }),
  ])
  const novas = opsSince(origem, snap.lamport)
  assert.equal(novas.length, 2)
  mergeCollabOps(reconectado, novas)
  assert.deepEqual(liveCollabObjects(reconectado), liveCollabObjects(origem))
  mergeCollabOps(reconectado, novas)
  assert.deepEqual(liveCollabObjects(reconectado), liveCollabObjects(origem))
})

test('log é compactado ao atingir o teto sem perder o estado', () => {
  const limits = { maxObjects: 50, maxDataChars: 50, maxOpsLog: 10, maxLamportJump: 10000 }
  const state = createCollabState(OWNER, limits)
  setCollabRole(state, OWNER, ALICE, 'editor')
  const ops: CollabOperation[] = []
  for (let i = 1; i <= 15; i++) {
    ops.push(makeCollabOp('add', `obj-${i}`, ALICE, i, { type: 'note', data: `n${i}` }))
  }
  mergeCollabOps(state, ops)
  assert.ok(state.log.length <= limits.maxOpsLog)
  assert.equal(liveCollabObjects(state).length, 15)
  mergeCollabOps(state, [makeCollabOp('update', 'obj-15', ALICE, 16, { data: 'final' })])
  assert.equal(liveCollabObjects(state).find((o) => o.id === 'obj-15')?.data, 'final')
})

test('troca de dono compacta o log e preserva decisões passadas', () => {
  const state = stateWithEditors()
  mergeCollabOps(state, [
    makeCollabOp('add', 'obj-1', ALICE, 1, { type: 'note', data: 'da alice' }),
    makeCollabOp('delete', 'obj-1', OWNER, 2),
  ])
  assert.equal(liveCollabObjects(state).length, 0)
  assert.equal(setCollabOwner(state, BOB, [ALICE, BOB]), true)
  assert.equal(state.ownerFp, BOB)
  assert.equal(state.log.length, 0, 'log dobrado na base antes da troca')
  assert.equal(liveCollabObjects(state).length, 0, 'o apagamento do dono antigo continua valendo')
  assert.equal(applyCollabOperation(state, makeCollabOp('add', 'obj-2', ALICE, 3, { type: 'note' })).ok, true)
  applyCollabOperation(state, makeCollabOp('delete', 'obj-2', OWNER, 4))
  assert.equal(liveCollabObjects(state).length, 1, 'ex-dono vira editor e não apaga objeto alheio')
  applyCollabOperation(state, makeCollabOp('delete', 'obj-2', BOB, 5))
  assert.equal(liveCollabObjects(state).length, 0, 'o novo dono apaga qualquer objeto')
})

test('id de objeto é curto e carrega o autor', () => {
  const a = newCollabObjectId('fp-alice-1234567890', 1, 1_700_000_000_000)
  const b = newCollabObjectId('fp-alice-1234567890', 2, 1_700_000_000_000)
  assert.ok(a.length <= 64)
  assert.notEqual(a, b)
  assert.match(a, /^o-fp-alice-/)
})

test('nenhum objeto nasce de mensagem: criar exige operação explícita com autor e relógio', () => {
  const state = createCollabState(OWNER)
  assert.equal(liveCollabObjects(state).length, 0)
  assert.equal(nextLamport(state), 1)
  assert.equal(liveCollabObjects(state).length, 0)
})
