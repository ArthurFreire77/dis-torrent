// Mapa da rede (DI Parte 10): modelo puro, privado e sem dados sensíveis.
// Fixtures usam valores fictícios; nada aqui é dado real de rede.
import test from 'node:test'
import assert from 'node:assert/strict'
import type { NetDiag, PeerView, RelayLegStatus } from '../src/services/models.ts'
import { buildNetworkMap } from '../src/services/networkMap.ts'

function peer(overrides: Partial<PeerView> = {}, i = 0): PeerView {
  return {
    fp: `fp000000000000000${i}`,
    pubkey_hex: '',
    nickname: '',
    addr: null,
    last_seen: 0,
    origin: 'test',
    state: 'CONNECTED',
    ...overrides,
  }
}

const legOk: RelayLegStatus = { name: 'broker secreto:1883', ok: true, latency_ms: 20, last_error: null }
const legFail: RelayLegStatus = { name: 'outro broker:1883', ok: false, latency_ms: null, last_error: 'timeout' }

function variados(): PeerView[] {
  return [
    peer({
      fp: 'a1b2c3d4e5f60718',
      pubkey_hex: 'aa'.repeat(32),
      nickname: 'Alice Sensível',
      addr: '170.254.152.96:52559',
      state: 'CONNECTED',
    }, 1),
    peer({
      fp: 'bbccddeeff0011223344',
      pubkey_hex: 'bb'.repeat(32),
      nickname: 'Bruno',
      addr: '192.168.0.44:4001',
      state: 'DISCONNECTED',
    }, 2),
    peer({
      fp: 'c0ffee001122334455',
      pubkey_hex: 'cc'.repeat(32),
      nickname: 'Peer 1',
      addr: '10.0.0.9:9000',
      state: 'CONNECTED',
      via_relay: true,
    }, 3),
  ]
}

const netDiagOk: NetDiag = {
  stun_ok: true, stun_addr: '179.68.2.70:5257', stun_ms: 10,
  announce_addr: '170.254.152.96:52559', announce_ms: 5, nat_source: 'stun',
  dht_ok: true, dht_ms: 3,
}

test('nenhum IP, fingerprint, pubkey, apelido, addr ou nome de relay aparece no modelo', () => {
  const model = buildNetworkMap({
    peers: variados(),
    legs: [legOk, legFail],
    state: 'CONNECTED',
    netDiag: netDiagOk,
    sessionSeed: 42,
  })
  const text = JSON.stringify(model)
  for (const sensivel of [
    'a1b2c3d4e5f60718', 'bbccddeeff0011223344', 'c0ffee001122334455',
    'aa'.repeat(32), 'bb'.repeat(32), 'cc'.repeat(32),
    'Alice Sensível', 'Bruno',
    '170.254.152.96', '192.168.0.44', '10.0.0.9', '179.68.2.70',
    'broker secreto', '52559', '5257',
  ]) {
    assert.equal(text.includes(sensivel), false, `dado sensível vazou: ${sensivel}`)
  }
  // O modelo só usa vocabulário gerado.
  for (const n of model.nodes) {
    assert.ok(['self', 'peer', 'relay'].includes(n.kind))
    assert.ok(n.label === 'Você' || /^Peer \d+$/.test(n.label) || /^Relay \d+$/.test(n.label) || n.label === '(nó)')
  }
})

test('IDs temporários mudam com seeds diferentes e são estáveis com a mesma seed', () => {
  const peers = variados()
  const base = buildNetworkMap({ peers, legs: [], state: 'CONNECTED', sessionSeed: 1 })
  const mesmaSeed = buildNetworkMap({ peers, legs: [], state: 'CONNECTED', sessionSeed: 1 })
  assert.deepEqual(mesmaSeed.nodes, base.nodes)

  // Com peers suficientes, outra seed embaralha a numeração em algum momento.
  let achouDiferente = false
  for (let s = 2; s <= 12 && !achouDiferente; s++) {
    const outra = buildNetworkMap({ peers, legs: [], state: 'CONNECTED', sessionSeed: s })
    achouDiferente = JSON.stringify(outra.nodes.map((n) => [n.label, n.state]))
      !== JSON.stringify(base.nodes.map((n) => [n.label, n.state]))
  }
  assert.ok(achouDiferente, 'seeds diferentes deveriam embaralhar os labels')

  // Seed textual também é aceita e determinística.
  const textual = buildNetworkMap({ peers, legs: [], state: 'CONNECTED', sessionSeed: 'sessao-x' })
  const textual2 = buildNetworkMap({ peers, legs: [], state: 'CONNECTED', sessionSeed: 'sessao-x' })
  assert.deepEqual(textual2.nodes, textual.nodes)
})

test('arestas diretas vs. relay seguem via_relay e as pernas do relay', () => {
  const peers = variados()
  const model = buildNetworkMap({ peers, legs: [legOk], state: 'CONNECTED', sessionSeed: 7 })

  const diretas = model.edges.filter((e) => e.kind === 'direct')
  const relay = model.edges.filter((e) => e.kind === 'relay')
  assert.equal(diretas.length, 2)
  assert.equal(model.counts.relay, 1)

  // Toda aresta direta sai do nó local; a de relay sai de um relay.
  for (const e of diretas) assert.equal(e.from, 'self')
  const relayIds = model.nodes.filter((n) => n.kind === 'relay').map((n) => n.id)
  for (const e of relay) {
    assert.ok(relayIds.includes(e.from) || e.from === 'self')
  }
  // Perna ok do relay conecta ao nó local; peer via relay pendura nela.
  assert.ok(relay.some((e) => e.from === 'self' && relayIds.includes(e.to)))
  assert.ok(relay.some((e) => e.from !== 'self'))

  // Sem pernas informadas, o peer via relay ganha relay anônimo honesto.
  const semLegs = buildNetworkMap({ peers, legs: [], state: 'CONNECTED', sessionSeed: 7 })
  assert.equal(semLegs.nodes.filter((n) => n.kind === 'relay').length, 1)
  assert.equal(semLegs.nodes.filter((n) => n.kind === 'relay')[0].state, 'unknown')
})

test('contadores de peers, diretas, relay e relays batem com a entrada', () => {
  const model = buildNetworkMap({ peers: variados(), legs: [legOk, legFail], state: 'CONNECTED', sessionSeed: 3 })
  assert.equal(model.counts.peers, 3)
  assert.equal(model.counts.direct, 2)
  assert.equal(model.counts.relay, 1)
  assert.equal(model.counts.relays, 2)

  const vazio = buildNetworkMap({ peers: [], legs: [], sessionSeed: 3 })
  assert.deepEqual(vazio.counts, { peers: 0, direct: 0, relay: 0, relays: 0 })
  assert.deepEqual(vazio.nodes.map((n) => n.kind), ['self'])
})

test('saúde desconhecida sem dados; classificação honesta com dados', () => {
  assert.equal(buildNetworkMap({ peers: [], legs: [], sessionSeed: 1 }).health, 'desconhecida')
  assert.equal(
    buildNetworkMap({ peers: [], legs: [], netDiag: { ...netDiagOk, stun_ok: null, dht_ok: null }, sessionSeed: 1 }).health,
    'desconhecida',
  )
  assert.equal(
    buildNetworkMap({ peers: [], legs: [], legsError: 'sem resposta', sessionSeed: 1 }).health,
    'desconhecida',
  )

  const online = [peer({ state: 'CONNECTED' }, 1), peer({ state: 'CONNECTED' }, 2)]
  assert.equal(
    buildNetworkMap({ peers: online, legs: [legOk], state: 'CONNECTED', sessionSeed: 1 }).health,
    'saudavel',
  )

  // Perna de relay falhou → degradada, mesmo com peers online.
  assert.equal(
    buildNetworkMap({ peers: online, legs: [legOk, legFail], state: 'CONNECTED', sessionSeed: 1 }).health,
    'degradada',
  )
  // Todos os peers conhecidos offline → degradada.
  assert.equal(
    buildNetworkMap({ peers: [peer({ state: 'DISCONNECTED' }, 1)], legs: [legOk], state: 'DISCONNECTED', sessionSeed: 1 }).health,
    'degradada',
  )
  // Conectando sem nenhum online → atenção.
  assert.equal(
    buildNetworkMap({ peers: [peer({ state: 'CONNECTING' }, 1)], legs: [legOk], state: 'CONNECTING', sessionSeed: 1 }).health,
    'atencao',
  )
})

test('réplicas só aparecem quando fornecidas e nunca carregam ids de conteúdo', () => {
  const semDado = buildNetworkMap({ peers: [], legs: [], sessionSeed: 1 })
  assert.equal(semDado.replicas.available, false)
  assert.equal(semDado.replicas.scarce, null)

  const comDado = buildNetworkMap({
    peers: [], legs: [], sessionSeed: 1,
    replicas: { scarce: 4, records: 12 },
  })
  assert.equal(comDado.replicas.available, true)
  assert.equal(comDado.replicas.scarce, 4)
  assert.equal(comDado.replicas.records, 12)
  assert.equal(JSON.stringify(comDado).includes('arquivo-secreto'), false)
})

test('conectividade NAT/DHT só é afirmada quando o dado existe', () => {
  const semDiag = buildNetworkMap({ peers: [], legs: [], sessionSeed: 1 })
  assert.equal(semDiag.connectivity.nat.known, false)
  assert.equal(semDiag.connectivity.nat.ok, null)

  const comDiag = buildNetworkMap({ peers: [], legs: [], netDiag: netDiagOk, sessionSeed: 1 })
  assert.equal(comDiag.connectivity.nat.known, true)
  assert.equal(comDiag.connectivity.nat.ok, true)
  assert.equal(comDiag.connectivity.dht.ok, true)

  const falhou = buildNetworkMap({ peers: [], legs: [], netDiag: { ...netDiagOk, stun_ok: false, dht_ok: false }, sessionSeed: 1 })
  assert.equal(falhou.connectivity.nat.ok, false)
  assert.equal(falhou.connectivity.dht.ok, false)
})
