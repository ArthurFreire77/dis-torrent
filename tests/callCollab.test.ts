import test from 'node:test'
import assert from 'node:assert/strict'

import {
  CallCollabSession,
  COLLAB_MAX_WIRE_CHARS,
  COLLAB_MID,
  decodeCollabWire,
  encodeCollabOp,
  encodeCollabOps,
  encodeCollabRequest,
  encodeCollabRole,
} from '../src/services/callCollab.ts'
import { makeCollabOp } from '../src/services/collabObjects.ts'

const A = 'fp-aaa'
const B = 'fp-bbb'
const C = 'fp-ccc'

function sess(myFp = A, participants: string[] = [A, B], limits?: any): CallCollabSession {
  return new CallCollabSession({
    callId: 'call-1',
    myFp,
    participants,
    ...(limits ? { limits } : {}),
    now: () => 1_700_000_000_000,
  })
}

test('sessão nasce vazia e só cria objeto com operação explícita', () => {
  const s = sess()
  assert.equal(s.view().objects.length, 0)
  const r = s.localAdd('note', { data: 'olá' })
  assert.equal(r.ok, true)
  assert.ok(r.op)
  assert.equal(s.view().objects.length, 1)
  assert.equal(s.view().objects[0].author, A)
  assert.equal(s.view().objects[0].data, 'olá')
})

test('operação remota só entra se o autor for o remetente autenticado', () => {
  const s = sess()
  const legítima = makeCollabOp('add', 'obj-1', B, 1, { type: 'note', data: 'da b' })
  assert.equal(s.remoteOp(legítima, B).applied, true)

  const forjada = makeCollabOp('add', 'obj-2', A, 2, { type: 'note' })
  const r = s.remoteOp(forjada, B)
  assert.equal(r.ok, false)
  assert.match(r.reason ?? '', /não confere/)
  assert.equal(s.view().objects.length, 1, 'nada forjado entrou')
})

test('remetente fora da chamada não escreve no quadro', () => {
  const s = sess()
  const deFora = makeCollabOp('add', 'obj-1', C, 1, { type: 'note' })
  const r = s.remoteOp(deFora, C)
  assert.equal(r.ok, false)
  assert.match(r.reason ?? '', /fora da chamada/)
})

test('papel de leitor bloqueia escrita local e remota', () => {
  const dono = sess(A)
  assert.equal(dono.localSetRole(B, 'viewer'), true)
  assert.equal(dono.remoteOp(makeCollabOp('add', 'o1', B, 1, { type: 'note' }), B).ok, false)

  const leitor = sess(B)
  assert.equal(leitor.remoteRole(A, B, 'viewer'), true)
  assert.equal(leitor.view().canWrite, false)
  assert.equal(leitor.localAdd('note', { data: 'não devia' }).ok, false)
})

test('só o dono atual muda papéis; dono não é rebaixado por mensagem', () => {
  const s = sess(B, [A, B])
  assert.equal(s.ownerFp, A)
  assert.equal(s.remoteRole(B, A, 'viewer'), false, 'editor não manda papel')
  assert.equal(s.localSetRole(A, 'viewer'), false, 'não sou o dono')
  assert.equal(s.remoteRole(A, A, 'viewer'), false, 'dono não se rebaixa')
  assert.equal(s.remoteRole(A, C, 'viewer'), false, 'alvo fora da chamada')
  assert.equal(s.remoteRole(A, B, 'viewer'), true)
})

test('saída do dono transfere o comando de forma determinística', () => {
  const s = sess(B, [A, B])
  const daA = makeCollabOp('add', 'obj-a', A, 1, { type: 'note', data: 'da a' })
  assert.equal(s.remoteOp(daA, A).applied, true)
  assert.equal(s.view().ownerFp, A)
  assert.equal(s.rosterChanged([B]), true)
  assert.equal(s.view().ownerFp, B)
  assert.equal(s.view().objects.length, 1)
  assert.equal(s.localDelete('obj-a').ok, true, 'novo dono apaga objeto do antigo')
  assert.equal(s.view().objects.length, 0)
})

test('recuperação após queda: cada autor devolve só o que ele mesmo escreveu', () => {
  const a = sess(A)
  const b = sess(B)
  a.localAdd('note', { data: 'antes da queda' })
  const perdidas = a.authoredSince(0)
  assert.equal(perdidas.length, 1)
  assert.equal(b.view().objects.length, 0)
  assert.deepEqual(b.remoteOps(perdidas, A).map((r) => r.applied), [true])
  assert.equal(b.view().objects.length, 1)
  assert.equal(b.view().objects[0].data, 'antes da queda')

  // Duplicata é idempotente e não cria cópia.
  assert.deepEqual(b.remoteOps(perdidas, A).map((r) => r.applied), [false])
  assert.equal(b.view().objects.length, 1)

  b.localAdd('note', { data: 'depois da queda' })
  const doB = b.authoredSince(0)
  assert.equal(doB.length, 1, 'o outro peer não guarda/reenvia autoria alheia')
  assert.deepEqual(a.remoteOps(doB, B).map((r) => r.applied), [true])
  assert.equal(a.view().objects.length, 2)
  assert.equal(a.authoredSince(99).length, 0, 'cursor alto não reenvia histórico')
})

test('limites de conteúdo e de log são aplicados na sessão', () => {
  const s = sess(A, [A, B], { maxDataChars: 20, maxOpsLog: 2 })
  assert.equal(s.localAdd('note', { data: 'x'.repeat(21) }).ok, false)
  assert.equal(s.localAdd('note', { data: 'ok' }).ok, true)
  assert.equal(s.localAdd('note', { data: 'ok2' }).ok, true)
  const bloqueada = s.localAdd('note', { data: 'ok3' })
  assert.equal(bloqueada.ok, false)
  assert.match(bloqueada.reason ?? '', /limite/)
})

test('fio colaborativo faz round-trip e recusa lixo/oversize', () => {
  const op = makeCollabOp('add', 'obj-1', A, 1, { type: 'note', data: 'oi' })
  assert.deepEqual(decodeCollabWire(encodeCollabOp(op)), { t: 'collab', v: 1, k: 'op', op })
  assert.deepEqual(decodeCollabWire(encodeCollabOps([op])), { t: 'collab', v: 1, k: 'ops', ops: [op] })
  assert.deepEqual(decodeCollabWire(encodeCollabRequest(0)), { t: 'collab', v: 1, k: 'request', have: 0 })
  assert.deepEqual(decodeCollabWire(encodeCollabRole(B, 'viewer')), { t: 'collab', v: 1, k: 'role', fp: B, role: 'viewer' })

  assert.equal(decodeCollabWire(''), null)
  assert.equal(decodeCollabWire('{}'), null)
  assert.equal(decodeCollabWire('{"t":"collab","v":1,"k":"ops","ops":[]}'), null)
  assert.equal(decodeCollabWire('{"t":"collab","v":1,"k":"rol","fp":"x","role":"viewer"}'), null)
  assert.equal(decodeCollabWire('x'.repeat(COLLAB_MAX_WIRE_CHARS + 1)), null)
  assert.equal(decodeCollabWire(JSON.stringify({ t: 'collab', v: 1, k: 'ops', ops: new Array(101).fill(op) })), null)
  assert.equal(decodeCollabWire(JSON.stringify({ t: 'collab', v: 2, k: 'request', have: 0 })), null)
  assert.equal(decodeCollabWire(JSON.stringify({ t: 'collab', v: 1, k: 'request', have: -1 })), null)
})

test('o fio colaborativo usa um MID próprio, fora do relay de áudio', () => {
  assert.equal(COLLAB_MID, 'distorrent-collab')
  assert.notEqual(COLLAB_MID, 'distorrent-relay')
})

test('segunda sessão não herda autoria de terceiros por relay', () => {
  const b = sess(B)
  const daC = makeCollabOp('add', 'obj-c', C, 1, { type: 'note' })
  const r = b.remoteOp(daC, C)
  assert.equal(r.ok, false)
  assert.equal(b.view().objects.length, 0)
})
