import test from 'node:test'
import assert from 'node:assert/strict'

import { chooseCallTopology, MESH_SAFE_MAX, CALL_PARTICIPANT_HARD_MAX } from '../src/services/callQuality.ts'

test('1:1 é sempre P2P, mesmo com SFU anunciado', () => {
  const base = { participants: 2, latencyMs: 40, lossPct: 1, uploadKbps: 5000, cpuLoad: 0.2 }
  assert.equal(chooseCallTopology(base).topology, 'p2p')
  assert.equal(chooseCallTopology({ ...base, sfuAvailable: true }).topology, 'p2p')
})

test('sozinho na chamada não precisa de malha', () => {
  assert.equal(chooseCallTopology({ participants: 1 }).topology, 'p2p')
})

test('grupo pequeno dentro do teto seguro é mesh', () => {
  const d = chooseCallTopology({ participants: 5, latencyMs: 60, lossPct: 2, uploadKbps: 20000, cpuLoad: 0.3 })
  assert.equal(d.topology, 'mesh')
  assert.equal(chooseCallTopology({ participants: MESH_SAFE_MAX }).topology, 'mesh')
})

test('acima do teto sem SFU recusa com razão honesta (não inventa servidor)', () => {
  const d = chooseCallTopology({ participants: MESH_SAFE_MAX + 1 })
  assert.equal(d.topology, 'refuse')
  assert.match(d.reason, /SFU/)
})

test('acima do teto com SFU comunitário anunciado escolhe SFU', () => {
  const d = chooseCallTopology({ participants: 12, sfuAvailable: true })
  assert.equal(d.topology, 'sfu')
})

test('privacidade sensível nunca passa por SFU/relay', () => {
  const d = chooseCallTopology({ participants: 12, sfuAvailable: true, privacySensitive: true })
  assert.equal(d.topology, 'refuse')
  assert.match(d.reason, /privacidade/)
})

test('CPU sobrecarregada reduz o teto da malha', () => {
  const d = chooseCallTopology({ participants: 5, cpuLoad: 0.95 })
  assert.equal(d.topology, 'refuse')
  assert.equal(chooseCallTopology({ participants: 4, cpuLoad: 0.95 }).topology, 'mesh')
  assert.equal(chooseCallTopology({ participants: 5, cpuLoad: 0.95, sfuAvailable: true }).topology, 'sfu')
})

test('upload conhecido insuficiente recusa mesh; com SFU encaminha', () => {
  const d = chooseCallTopology({ participants: 4, uploadKbps: 2000 })
  assert.equal(d.topology, 'refuse')
  assert.match(d.reason, /upload/)
  const comSfu = chooseCallTopology({ participants: 4, uploadKbps: 2000, sfuAvailable: true })
  assert.equal(comSfu.topology, 'sfu')
})

test('upload suficiente sustenta mesh', () => {
  const d = chooseCallTopology({ participants: 4, uploadKbps: 4 * 1200 })
  assert.equal(d.topology, 'mesh')
})

test('perda de pacote extrema recusa em vez de prometer qualidade', () => {
  const d = chooseCallTopology({ participants: 2, lossPct: 30 })
  assert.equal(d.topology, 'refuse')
  assert.equal(chooseCallTopology({ participants: 2, lossPct: 25 }).topology, 'p2p')
})

test('entrada inválida recusa', () => {
  assert.equal(chooseCallTopology({ participants: 0 }).topology, 'refuse')
  assert.equal(chooseCallTopology({ participants: -3 }).topology, 'refuse')
  assert.equal(chooseCallTopology({ participants: 2.5 }).topology, 'refuse')
  assert.equal(chooseCallTopology({ participants: NaN }).topology, 'refuse')
  assert.equal(chooseCallTopology({ participants: CALL_PARTICIPANT_HARD_MAX + 1 }).topology, 'refuse')
})

test('métrica desconhecida não vira zero: vai para gaps e não recusa sozinha', () => {
  const d = chooseCallTopology({ participants: 4 })
  assert.equal(d.topology, 'mesh')
  for (const gap of ['latencyMs', 'lossPct', 'uploadKbps', 'cpuLoad']) {
    assert.ok(d.gaps.includes(gap), `gap ${gap} ausente`)
  }
  const soLatencia = chooseCallTopology({ participants: 3, latencyMs: 500 })
  assert.equal(soLatencia.topology, 'mesh')
  assert.deepEqual(soLatencia.gaps, ['lossPct', 'uploadKbps', 'cpuLoad'])
})
