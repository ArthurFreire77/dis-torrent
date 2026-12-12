import test from 'node:test'
import assert from 'node:assert/strict'
import {
  MESH_SAFE_MAX,
  CALL_PARTICIPANT_HARD_MAX,
  buildCallTopologyAdvice,
  type CallTopologyInput,
} from '../src/services/callQuality.ts'

function input(patch: Partial<CallTopologyInput>): CallTopologyInput {
  return {
    participants: 2,
    latencyMs: null,
    lossPct: null,
    uploadKbps: null,
    cpuLoad: null,
    sfuAvailable: false,
    ...patch,
  }
}

test('1:1 é P2P direto sem aviso nem bloqueio', () => {
  const a = buildCallTopologyAdvice(input({ participants: 2 }))
  assert.equal(a.topology, 'p2p')
  assert.equal(a.rawTopology, 'p2p')
  assert.equal(a.severity, 'ok')
  assert.equal(a.meshOverloaded, false)

  const sozinho = buildCallTopologyAdvice(input({ participants: 1 }))
  assert.equal(sozinho.topology, 'p2p')
  assert.equal(sozinho.severity, 'ok')
})

test('malha pequena (3..6) fica ok, dentro do teto seguro', () => {
  for (const n of [3, MESH_SAFE_MAX]) {
    const a = buildCallTopologyAdvice(input({ participants: n }))
    assert.equal(a.topology, 'mesh')
    assert.equal(a.severity, 'ok')
    assert.equal(a.meshOverloaded, false)
  }
})

test('7..16 sem SFU NÃO bloqueia: segue em malha com aviso de sobrecarga', () => {
  for (const n of [MESH_SAFE_MAX + 1, 10, 16]) {
    const a = buildCallTopologyAdvice(input({ participants: n }))
    assert.equal(a.rawTopology, 'refuse', `${n} cru deveria ser refuse (sem SFU)`)
    assert.equal(a.topology, 'mesh', `${n} deve seguir em malha, não recusar`)
    assert.equal(a.severity, 'aviso', `${n} deve ser aviso, nunca bloqueio`)
    assert.equal(a.meshOverloaded, true, `${n} deve marcar sobrecarga da malha`)
    assert.notEqual(a.reason, '')
  }
})

test('perda medida acima de 25% bloqueia, mesmo em malha pequena', () => {
  const a = buildCallTopologyAdvice(input({ participants: 4, lossPct: 30 }))
  assert.equal(a.topology, 'refuse')
  assert.equal(a.severity, 'bloqueio')
  assert.equal(a.meshOverloaded, false)

  const limite = buildCallTopologyAdvice(input({ participants: 4, lossPct: 25.1 }))
  assert.equal(limite.severity, 'bloqueio')

  const noLimite = buildCallTopologyAdvice(input({ participants: 4, lossPct: 25 }))
  assert.equal(noLimite.severity, 'ok')
})

test('perda desconhecida (null) não bloqueia e não vira zero', () => {
  const a = buildCallTopologyAdvice(input({ participants: 4, lossPct: null }))
  assert.equal(a.severity, 'ok')
  assert.ok(a.gaps.includes('lossPct'), 'gap de perda deve ser declarado')

  const grande = buildCallTopologyAdvice(input({ participants: 12, lossPct: null }))
  assert.equal(grande.topology, 'mesh')
  assert.equal(grande.severity, 'aviso', 'perda null não pode virar bloqueio')
})

test('métricas desconhecidas viram gaps, nunca zeros', () => {
  const a = buildCallTopologyAdvice(input({ participants: 4 }))
  assert.deepEqual(
    [...a.gaps].sort(),
    ['cpuLoad', 'latencyMs', 'lossPct', 'uploadKbps'],
  )
})

test('acima do limite duro recusa com bloqueio', () => {
  const acima = buildCallTopologyAdvice(input({ participants: CALL_PARTICIPANT_HARD_MAX + 1 }))
  assert.equal(acima.topology, 'refuse')
  assert.equal(acima.severity, 'bloqueio')

  const zero = buildCallTopologyAdvice(input({ participants: 0 }))
  assert.equal(zero.severity, 'bloqueio')

  const fracionario = buildCallTopologyAdvice(input({ participants: 2.5 }))
  assert.equal(fracionario.severity, 'bloqueio')
})

test('limite duro exato (50) é malha com aviso, não bloqueio', () => {
  const a = buildCallTopologyAdvice(input({ participants: CALL_PARTICIPANT_HARD_MAX }))
  assert.equal(a.topology, 'mesh')
  assert.equal(a.severity, 'aviso')
  assert.equal(a.meshOverloaded, true)
})

test('SFU anunciado acima do teto vira sfu sem aviso de sobrecarga de malha', () => {
  const a = buildCallTopologyAdvice(input({ participants: 12, sfuAvailable: true }))
  assert.equal(a.topology, 'sfu')
  assert.equal(a.severity, 'ok')
  assert.equal(a.meshOverloaded, false)
})
