// Mapa da rede (DI Parte 10): visualização local e PRIVADA da topologia P2P.
// Regra inegociável: nenhum campo do modelo pode carregar fp, pubkey, apelido,
// addr, IP ou nome de relay. Labels são temporários e embaralhados por seed de
// sessão, sem correlação estável entre montagens.
import type { NetDiag, NetworkState, PeerView, RelayLegStatus } from './models'
import { stateLabel } from './connectionDiagnostics.ts'

export type MapHealth = 'saudavel' | 'atencao' | 'degradada' | 'desconhecida'

export type MapNodeKind = 'self' | 'peer' | 'relay'

export type MapNodeState = 'online' | 'connecting' | 'offline' | 'unknown'

export interface NetworkMapNode {
  /** Identificador temporário de uso interno do mapa; nunca é dado de rede. */
  id: string
  label: string
  kind: MapNodeKind
  state: MapNodeState
  viaRelay: boolean | null
}

export interface NetworkMapEdge {
  id: string
  from: string
  to: string
  kind: 'direct' | 'relay'
}

export interface NetworkMapModel {
  nodes: NetworkMapNode[]
  edges: NetworkMapEdge[]
  health: MapHealth
  counts: { peers: number; direct: number; relay: number; relays: number }
  connectivity: {
    nat: { known: boolean; ok: boolean | null }
    dht: { known: boolean; ok: boolean | null }
  }
  /** Réplica só existe quando o app forneceu dado real; senão `available: false`. */
  replicas: { available: boolean; scarce: number | null; records: number | null }
  /** Estado de sincronização da rede (label legível) ou null quando desconhecido. */
  sync: string | null
}

export interface NetworkMapInput {
  peers: PeerView[]
  legs: RelayLegStatus[]
  legsError?: string | null
  state?: NetworkState | null
  netDiag?: NetDiag | null
  /** Só passe contagens reais; sem dado, deixe null e o mapa mostra "indisponível". */
  replicas?: { scarce: number; records: number } | null
  /** Seed da sessão: embaralha a numeração dos labels entre montagens. */
  sessionSeed: number | string
}

/** PRNG determinístico por seed (mulberry32) para o shuffle dos labels. */
function mulberry32(seed: number): () => number {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

function seedToNumber(seed: number | string): number {
  if (typeof seed === 'number' && Number.isFinite(seed)) return Math.floor(Math.abs(seed)) || 1
  // FNV-1a: seed textual (ex.: id de sessão) vira número estável.
  let h = 0x811c9dc5
  const s = String(seed)
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i)
    h = Math.imul(h, 0x01000193)
  }
  return h >>> 0 || 1
}

/** Fisher–Yates: devolve a ordem de apresentação dos índices. */
function shuffledOrder(n: number, rnd: () => number): number[] {
  const order = Array.from({ length: n }, (_, i) => i)
  for (let i = n - 1; i > 0; i--) {
    const j = Math.floor(rnd() * (i + 1))
    const tmp = order[i]
    order[i] = order[j]
    order[j] = tmp
  }
  return order
}

function nodeStateOf(state: NetworkState | undefined | null): MapNodeState {
  if (state === 'CONNECTED') return 'online'
  if (state === 'CONNECTING' || state === 'RECONNECTING') return 'connecting'
  if (state === 'DISCONNECTED') return 'offline'
  return 'unknown'
}

/**
 * Rede de segurança: nenhum valor sensível pode aparecer em qualquer string do
 * modelo. Valores curtos (< 8) são ignorados para não confundir apelido genérico
 * com label do mapa; fp/pubkey/addr reais são longos e sempre detectados.
 */
function sanitize(model: NetworkMapModel, sensitive: string[]): NetworkMapModel {
  const big = sensitive.map((s) => (s ?? '').trim()).filter((s) => s.length >= 8)
  const clean = (s: string): string => {
    let out = s
    for (const v of big) {
      if (out.includes(v)) {
        out = '(nó)'
        break
      }
    }
    return out
  }
  return {
    ...model,
    nodes: model.nodes.map((n) => ({ ...n, id: clean(n.id), label: clean(n.label) })),
    edges: model.edges.map((e) => ({ ...e, id: clean(e.id), from: clean(e.from), to: clean(e.to) })),
    sync: model.sync === null ? null : clean(model.sync),
  }
}

export function buildNetworkMap(input: NetworkMapInput): NetworkMapModel {
  const peers = Array.isArray(input.peers) ? input.peers : []
  const legs = Array.isArray(input.legs) ? input.legs : []
  const rnd = mulberry32(seedToNumber(input.sessionSeed))

  const selfState = nodeStateOf(input.state ?? null)
  const nodes: NetworkMapNode[] = [
    { id: 'self', label: 'Você', kind: 'self', state: selfState, viaRelay: null },
  ]
  const edges: NetworkMapEdge[] = []
  let directCount = 0
  let relayedPeerCount = 0

  // Numeração embaralhada: a posição na lista não revela nada entre sessões.
  const peerOrder = shuffledOrder(peers.length, rnd)
  const peerIdByIndex = new Map<number, string>()
  for (const [visualIndex, peerIndex] of peerOrder.entries()) {
    const p = peers[peerIndex]
    const id = `p${visualIndex + 1}`
    peerIdByIndex.set(peerIndex, id)
    nodes.push({
      id,
      label: `Peer ${visualIndex + 1}`,
      kind: 'peer',
      state: nodeStateOf(p?.state),
      viaRelay: p?.via_relay === true,
    })
  }

  const legOrder = shuffledOrder(legs.length, rnd)
  const relayIdByIndex = new Map<number, string>()
  for (const [visualIndex, legIndex] of legOrder.entries()) {
    const leg = legs[legIndex]
    const id = `r${visualIndex + 1}`
    relayIdByIndex.set(legIndex, id)
    nodes.push({
      id,
      label: `Relay ${visualIndex + 1}`,
      kind: 'relay',
      state: leg?.ok ? 'online' : 'offline',
      viaRelay: true,
    })
    // Só desenho a perna quando o broker está alcançável de verdade.
    if (leg?.ok) edges.push({ id: `e-self-${id}`, from: 'self', to: id, kind: 'relay' })
  }

  const hasAnyRelayNode = legs.length > 0
  const hasRelayedPeer = peers.some((p) => p.via_relay === true)
  if (!hasAnyRelayNode && hasRelayedPeer) {
    // Peer declara relay mas o estado das pernas não chegou: nó anônimo honesto.
    nodes.push({ id: 'r1', label: 'Relay 1', kind: 'relay', state: 'unknown', viaRelay: true })
    edges.push({ id: 'e-self-r1', from: 'self', to: 'r1', kind: 'relay' })
  }

  for (const [peerIndex, p] of peers.entries()) {
    const peerId = peerIdByIndex.get(peerIndex)
    if (!peerId) continue
    if (p.via_relay === true) {
      const okRelay = legs.findIndex((l) => l.ok)
      const chosen = okRelay >= 0 ? relayIdByIndex.get(okRelay) : relayIdByIndex.get(0) ?? 'r1'
      edges.push({ id: `e-${chosen}-${peerId}`, from: chosen ?? 'r1', to: peerId, kind: 'relay' })
      relayedPeerCount += 1
    } else {
      edges.push({ id: `e-self-${peerId}`, from: 'self', to: peerId, kind: 'direct' })
      directCount += 1
    }
  }

  const online = peers.filter((p) => p.state === 'CONNECTED').length
  const connecting = peers.filter((p) => p.state === 'CONNECTING' || p.state === 'RECONNECTING').length
  const legFail = legs.some((l) => !l.ok)
  const nd = input.netDiag ?? null
  const temDados =
    peers.length > 0 ||
    legs.length > 0 ||
    input.legsError != null ||
    input.state != null ||
    (nd != null && (nd.stun_ok !== null || nd.dht_ok !== null))

  let health: MapHealth
  if (!temDados) health = 'desconhecida'
  else if (legFail) health = 'degradada'
  else if (peers.length > 0 && online === 0 && connecting === 0) health = 'degradada'
  else if (online === 0 && (connecting > 0 || input.state === 'CONNECTED')) health = 'atencao'
  else if (connecting > 0) health = 'atencao'
  else if (online > 0) health = 'saudavel'
  else health = 'desconhecida'

  const model: NetworkMapModel = {
    nodes,
    edges,
    health,
    counts: {
      peers: peers.length,
      direct: directCount,
      relay: relayedPeerCount,
      relays: nodes.filter((n) => n.kind === 'relay').length,
    },
    connectivity: {
      nat: { known: nd != null && nd.stun_ok !== null, ok: nd?.stun_ok === true ? true : nd?.stun_ok === false ? false : null },
      dht: { known: nd != null && nd.dht_ok !== null, ok: nd?.dht_ok === true ? true : nd?.dht_ok === false ? false : null },
    },
    replicas: {
      available: input.replicas != null,
      scarce: input.replicas?.scarce ?? null,
      records: input.replicas?.records ?? null,
    },
    sync: input.state ? stateLabel[input.state] : null,
  }

  // Nunca deixa passar fp, pubkey, apelido, addr, IP ou nome de relay.
  const sensitive: string[] = []
  for (const p of peers) sensitive.push(p?.fp ?? '', p?.pubkey_hex ?? '', p?.nickname ?? '', p?.addr ?? '')
  for (const l of legs) sensitive.push(l?.name ?? '')
  if (nd) sensitive.push(nd.stun_addr ?? '', nd.announce_addr ?? '')
  return sanitize(model, sensitive)
}
