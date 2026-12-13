/**
 * Lógica pura de ICE/conectividade: sem DOM, sem RTCPeerConnection.
 * Usada pelo diagnóstico e (via patch) pelo callManager para decidir
 * "sem rota" só quando for honesto.
 */

export type IceCandidateType = 'host' | 'srflx' | 'prflx' | 'relay' | 'unknown'
export type IceProtocol = 'udp' | 'tcp' | 'unknown'
export type AddressFamily = 'ipv4' | 'ipv6' | 'mdns' | 'unknown'

export interface ParsedIceCandidate {
  raw: string
  type: IceCandidateType
  protocol: IceProtocol
  family: AddressFamily
  address: string | null
  port: number | null
  component: number | null
  tcpType: 'active' | 'passive' | 'so' | null
  /** Endereço privado, loopback, link-local ou CGNAT: não roteável fora da rede local. */
  local: boolean
  cgnat: boolean
}

const IPV4_RE = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/

function ipv4Octets(addr: string): number[] | null {
  const m = IPV4_RE.exec(addr)
  if (!m) return null
  const parts = [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4])]
  if (parts.some((n) => n < 0 || n > 255)) return null
  return parts
}

export function isIpv4(addr: string): boolean {
  return ipv4Octets(addr) !== null
}

export function isIpv6(addr: string): boolean {
  return addr.includes(':')
}

/** Faixa compartilhada 100.64.0.0/10 (RFC 6598) — típica de CGNAT de operadora. */
export function isCgnatIpv4(addr: string): boolean {
  const p = ipv4Octets(addr)
  if (!p) return false
  return p[0] === 100 && p[1] >= 64 && p[1] <= 127
}

export function isPrivateIpv4(addr: string): boolean {
  const p = ipv4Octets(addr)
  if (!p) return false
  if (p[0] === 10) return true
  if (p[0] === 127) return true
  if (p[0] === 169 && p[1] === 254) return true
  if (p[0] === 172 && p[1] >= 16 && p[1] <= 31) return true
  if (p[0] === 192 && p[1] === 168) return true
  return false
}

export function isPrivateIpv6(addr: string): boolean {
  const a = addr.toLowerCase()
  if (a === '::1') return true
  if (a.startsWith('fe80:')) return true
  if (a.startsWith('fc') || a.startsWith('fd')) return true
  return false
}

export function isMdnsName(addr: string): boolean {
  return /\.local\.?$/i.test(addr)
}

export function addressFamilyOf(addr: string): AddressFamily {
  if (!addr) return 'unknown'
  if (isMdnsName(addr)) return 'mdns'
  if (isIpv4(addr)) return 'ipv4'
  if (isIpv6(addr)) return 'ipv6'
  return 'unknown'
}

function normalizeType(value: string | null | undefined): IceCandidateType {
  const v = (value ?? '').trim().toLowerCase()
  if (v === 'host' || v === 'srflx' || v === 'prflx' || v === 'relay') return v
  return 'unknown'
}

/**
 * Aceita a string `candidate:...` do evento ICE e o `candidateType` já
 * normalizado dos stats. Nunca lança: entrada inválida devolve null.
 */
export function parseIceCandidate(candidate: string | null | undefined): ParsedIceCandidate | null {
  if (typeof candidate !== 'string') return null
  const raw = candidate.trim()
  if (!raw) return null
  let body = raw
  if (body.startsWith('a=')) body = body.slice(2)
  if (body.startsWith('candidate:')) body = body.slice('candidate:'.length)
  const tokens = body.split(/\s+/).filter(Boolean)
  if (tokens.length < 8) return null

  const component = /^\d+$/.test(tokens[1]) ? Number(tokens[1]) : null
  const protoToken = (tokens[2] ?? '').toLowerCase()
  const protocol: IceProtocol = protoToken === 'udp' || protoToken === 'tcp' ? (protoToken as IceProtocol) : 'unknown'
  const address = tokens[4] || null
  const port = /^\d+$/.test(tokens[5] ?? '') ? Number(tokens[5]) : null
  const typIdx = tokens.indexOf('typ')
  const type = normalizeType(typIdx >= 0 ? tokens[typIdx + 1] : null)
  if (type === 'unknown') return null
  let tcpType: ParsedIceCandidate['tcpType'] = null
  const tcpIdx = tokens.indexOf('tcptype')
  if (tcpIdx >= 0) {
    const v = tokens[tcpIdx + 1]
    if (v === 'active' || v === 'passive' || v === 'so') tcpType = v
  }
  const family = addressFamilyOf(address ?? '')
  const local = family === 'mdns'
    || (family === 'ipv4' && (isPrivateIpv4(address ?? '') || isCgnatIpv4(address ?? '')))
    || (family === 'ipv6' && isPrivateIpv6(address ?? ''))
  return {
    raw,
    type,
    protocol,
    family,
    address,
    port,
    component,
    tcpType,
    local,
    cgnat: family === 'ipv4' && isCgnatIpv4(address ?? ''),
  }
}

/** Igual a parseIceCandidate, mas a partir de um registro de stats já separado. */
export function candidateFromStats(entry: {
  candidateType?: string | null
  protocol?: string | null
  address?: string | null
  port?: number | null
} | null | undefined): ParsedIceCandidate | null {
  if (!entry) return null
  const address = typeof entry.address === 'string' ? entry.address : null
  const protocol: IceProtocol = entry.protocol === 'udp' || entry.protocol === 'tcp' ? entry.protocol : 'unknown'
  return {
    raw: '',
    type: normalizeType(entry.candidateType),
    protocol,
    family: addressFamilyOf(address ?? ''),
    address,
    port: typeof entry.port === 'number' ? entry.port : null,
    component: null,
    tcpType: null,
    local: address
      ? (isMdnsName(address)
        || (isIpv4(address) && (isPrivateIpv4(address) || isCgnatIpv4(address)))
        || (isIpv6(address) && isPrivateIpv6(address)))
      : false,
    cgnat: !!address && isIpv4(address) && isCgnatIpv4(address),
  }
}

export function candidateTypeCounts(candidates: Array<{ type: IceCandidateType }>): Record<IceCandidateType, number> {
  const out: Record<IceCandidateType, number> = { host: 0, srflx: 0, prflx: 0, relay: 0, unknown: 0 }
  for (const c of candidates) out[c.type] = (out[c.type] ?? 0) + 1
  return out
}

export function formatCandidateTypes(counts: Partial<Record<IceCandidateType, number>> | null | undefined): string {
  if (!counts) return 'nenhum'
  const parts: string[] = []
  for (const key of ['host', 'srflx', 'prflx', 'relay'] as const) {
    const n = counts[key] ?? 0
    if (n > 0) parts.push(`${key} ${n}`)
  }
  return parts.length ? parts.join(', ') : 'nenhum'
}

export type RouteRung = 'direto-host' | 'direto-srflx' | 'relay' | 'conectando' | 'sem-rota'

/** Rótulo curto consistente com o selo da chamada ("LAN", "STUN", "TURN", "P2P"). */
export function routeLabelFromTypes(
  localType: string | null | undefined,
  remoteType: string | null | undefined,
): 'LAN' | 'STUN' | 'TURN' | 'P2P' | 'n/d' {
  const types = [localType, remoteType].map((v) => (v ?? '').toLowerCase())
  if (!types[0] && !types[1]) return 'n/d'
  if (types.includes('relay')) return 'TURN'
  if (types.includes('srflx')) return 'STUN'
  if (types.includes('prflx')) return 'P2P'
  if (types.includes('host')) return 'LAN'
  return 'n/d'
}

/**
 * Preferência de rota: host/LAN > srflx (NAT furado) > prflx > relay.
 * Serve para diagnóstico e para nunca escolher relay "de graça" na explicação.
 */
export function rankCandidatePair(
  local: ParsedIceCandidate | null | undefined,
  remote: ParsedIceCandidate | null | undefined,
): number {
  const score = (c: ParsedIceCandidate | null | undefined): number => {
    if (!c) return 0
    if (c.type === 'host') return c.local || c.family === 'mdns' ? 5 : 4
    if (c.type === 'srflx') return 3
    if (c.type === 'prflx') return 2
    if (c.type === 'relay') return 1
    return 0
  }
  const l = score(local)
  const r = score(remote)
  if (l === 0 && r === 0) return 0
  return Math.min(l, r) * 10 + Math.max(l, r)
}

export function pickBestPair<T>(
  pairs: T[],
  get: (pair: T) => { local?: ParsedIceCandidate | null; remote?: ParsedIceCandidate | null },
): T | null {
  let best: T | null = null
  let bestRank = -1
  for (const pair of pairs) {
    const { local, remote } = get(pair)
    const rank = rankCandidatePair(local, remote)
    if (rank > bestRank) { bestRank = rank; best = pair }
  }
  return best
}

export const ICE_REMOTE_SDP_GRACE_MS = 15_000
export const ICE_GATHER_GRACE_MS = 15_000
export const ICE_CHECK_GRACE_MS = 25_000
export const ICE_HARD_LIMIT_MS = 60_000
export const MAX_ICE_RESTARTS = 4
export const ICE_RESTART_DELAYS_MS = [1_000, 3_500, 8_000, 15_000] as const

export function nextIceRestartDelay(attemptsDone: number): number | null {
  if (!Number.isFinite(attemptsDone) || attemptsDone < 0) return ICE_RESTART_DELAYS_MS[0]
  if (attemptsDone >= MAX_ICE_RESTARTS) return null
  return ICE_RESTART_DELAYS_MS[Math.min(Math.floor(attemptsDone), ICE_RESTART_DELAYS_MS.length - 1)]
}

export type ConnectivityStatus =
  | 'sem-peer'
  | 'negociando'
  | 'coletando'
  | 'checando'
  | 'conectado'
  | 'sem-rota'
  | 'falhou'

export interface ConnectivityInput {
  /** Tempo desde a criação da conexão/mídia desta chamada. */
  elapsedMs: number
  /** Tempo desde que o SDP remoto foi aplicado (null = ainda não). */
  sinceRemoteMs?: number | null
  /** O outro lado atendeu/entrou na chamada e deveria estar negociando. */
  remoteAccepted: boolean
  hasPc: boolean
  hasLocalDescription: boolean
  hasRemoteDescription: boolean
  iceState: string
  connectionState: string
  gatheringState: string
  localCandidates: number
  remoteCandidates: number
  selectedPair: boolean
  localTypes?: Partial<Record<IceCandidateType, number>>
  remoteTypes?: Partial<Record<IceCandidateType, number>>
  relayConfigured: boolean
  turnConfigured?: boolean
  iceRestartsDone?: number
  /** Todos os candidatos host de um lado são mDNS (.local). */
  localMdnsOnly?: boolean
  remoteMdnsOnly?: boolean
}

export interface ConnectivityDecision {
  status: ConnectivityStatus
  /** Só true quando mostrar "sem rota" é factual, não ansiedade do watchdog. */
  declareNoRoute: boolean
  reason: string
  waitingFor: string[]
  restart: 'none' | 'ice'
  retryInMs: number | null
}

function hasAnyType(counts: Partial<Record<IceCandidateType, number>> | undefined, type: IceCandidateType): boolean {
  return (counts?.[type] ?? 0) > 0
}

export function diagnoseNoPair(input: ConnectivityInput): string {
  const localTypes = input.localTypes ?? {}
  const remoteTypes = input.remoteTypes ?? {}
  if (input.remoteCandidates === 0) {
    return 'nenhum candidato ICE do outro lado chegou — a sinalização de candidates se perdeu ou o outro lado não os gerou'
  }
  if (input.localCandidates === 0) {
    return 'este lado não gerou nenhum candidato ICE — coleta bloqueada (firewall/UDP) ou rede sem interfaces utilizáveis'
  }
  const localStun = hasAnyType(localTypes, 'srflx') || hasAnyType(localTypes, 'prflx')
  const remoteStun = hasAnyType(remoteTypes, 'srflx') || hasAnyType(remoteTypes, 'prflx')
  const anyRelay = hasAnyType(localTypes, 'relay') || hasAnyType(remoteTypes, 'relay')
  const onlyHost = !localStun && !remoteStun && !anyRelay
  const onlyMdnsHost = onlyHost && (input.localMdnsOnly === true || input.remoteMdnsOnly === true)
  if (input.turnConfigured && !anyRelay) {
    return 'TURN configurado não gerou candidato relay — credenciais recusadas, porta bloqueada ou servidor fora do ar'
  }
  if (onlyHost && onlyMdnsHost) {
    return 'só chegaram candidatos host mDNS (.local) — o outro lado não resolveu o nome; firewall/mDNS pode bloquear'
  }
  if (onlyHost) {
    return 'só há candidatos host (rede local); sem STUN/TURN alcançável, NAT diferente ou firewall bloqueia o par'
  }
  if (input.relayConfigured && anyRelay) {
    return 'há candidato relay, mas o par TURN não fechou — TURN inacessível, credenciais inválidas ou UDP/TCP bloqueado'
  }
  if (localStun || remoteStun) {
    return 'STUN respondeu, mas o NAT não abriu o par — NAT simétrico/restritivo, CGNAT ou UDP filtrado; TURN próprio é necessário'
  }
  return 'candidatos trocados, mas nenhum par respondeu — firewall no caminho ou NAT incompatível'
}

/**
 * Decide o estado honesto da rota. A regra central: não declarar "sem rota"
 * enquanto o outro lado ainda não atendeu ou enquanto o SDP/gathering podem
 * plausivelmente completar.
 */
export function classifyConnectivity(input: ConnectivityInput): ConnectivityDecision {
  const waitingFor: string[] = []
  const attemptRestart = (): Pick<ConnectivityDecision, 'restart' | 'retryInMs'> => {
    const delay = nextIceRestartDelay(input.iceRestartsDone ?? 0)
    return delay === null ? { restart: 'none', retryInMs: null } : { restart: 'ice', retryInMs: delay }
  }

  if (input.selectedPair || input.iceState === 'connected' || input.iceState === 'completed'
      || input.connectionState === 'connected') {
    return { status: 'conectado', declareNoRoute: false, reason: 'par ICE selecionado', waitingFor: [], restart: 'none', retryInMs: null }
  }

  if (!input.hasPc) {
    if (!input.remoteAccepted) {
      return {
        status: 'sem-peer',
        declareNoRoute: false,
        reason: 'aguardando o outro lado atender/entrar',
        waitingFor: ['atendimento do outro lado'],
        restart: 'none',
        retryInMs: null,
      }
    }
    if (input.elapsedMs < ICE_REMOTE_SDP_GRACE_MS) {
      return {
        status: 'negociando',
        declareNoRoute: false,
        reason: 'montando a conexão com quem está na chamada',
        waitingFor: ['offer/answer'],
        restart: 'none',
        retryInMs: null,
      }
    }
    return {
      status: 'sem-rota',
      declareNoRoute: true,
      reason: 'o outro lado consta na chamada, mas nenhuma conexão foi montada',
      waitingFor: [],
      restart: 'none',
      retryInMs: 5_000,
    }
  }

  if (!input.hasRemoteDescription) {
    if (!input.remoteAccepted) {
      return {
        status: 'sem-peer',
        declareNoRoute: false,
        reason: 'aguardando o outro lado atender',
        waitingFor: ['atendimento do outro lado'],
        restart: 'none',
        retryInMs: null,
      }
    }
    waitingFor.push('offer/answer do outro lado')
    if (input.elapsedMs < ICE_REMOTE_SDP_GRACE_MS) {
      return { status: 'negociando', declareNoRoute: false, reason: 'aguardando o SDP do outro lado', waitingFor, restart: 'none', retryInMs: null }
    }
    return {
      status: 'sem-rota',
      declareNoRoute: true,
      reason: 'a resposta do outro lado não chegou — o problema está na sinalização/entrega, não no NAT',
      waitingFor,
      restart: 'none',
      retryInMs: 5_000,
    }
  }

  if (input.iceState === 'failed' || input.iceState === 'closed'
      || input.connectionState === 'failed' || input.connectionState === 'closed') {
    const plan = attemptRestart()
    return {
      status: 'falhou',
      declareNoRoute: true,
      reason: `ICE falhou (${input.iceState}/${input.connectionState}) — ${diagnoseNoPair(input)}`,
      waitingFor: [],
      ...plan,
    }
  }

  const sinceRemote = typeof input.sinceRemoteMs === 'number' && input.sinceRemoteMs >= 0
    ? input.sinceRemoteMs
    : input.elapsedMs
  const hardLimit = input.elapsedMs >= ICE_HARD_LIMIT_MS

  if (input.gatheringState === 'gathering' && input.localCandidates === 0 && !hardLimit) {
    if (sinceRemote < ICE_GATHER_GRACE_MS || input.elapsedMs < ICE_GATHER_GRACE_MS) {
      return {
        status: 'coletando',
        declareNoRoute: false,
        reason: 'coletando candidatos ICE (STUN/TURN podem demorar)',
        waitingFor: ['coleta de candidatos'],
        restart: 'none',
        retryInMs: null,
      }
    }
  }

  if (!hardLimit && sinceRemote < ICE_CHECK_GRACE_MS) {
    if (input.localCandidates === 0) waitingFor.push('candidatos locais')
    if (input.remoteCandidates === 0) waitingFor.push('candidatos do outro lado')
    if (waitingFor.length === 0) waitingFor.push('par ICE respondendo')
    return {
      status: 'checando',
      declareNoRoute: false,
      reason: waitingFor.length === 2
        ? 'trocando candidatos ICE'
        : `checando pares ICE (${waitingFor.join(', ')})`,
      waitingFor,
      restart: 'none',
      retryInMs: null,
    }
  }

  const plan = attemptRestart()
  return {
    status: 'sem-rota',
    declareNoRoute: true,
    reason: diagnoseNoPair(input),
    waitingFor: [],
    ...plan,
  }
}

export function maskCandidateAddress(address: string | null | undefined): string {
  if (!address) return '(sem endereço)'
  if (isMdnsName(address)) return '(mDNS .local)'
  if (isIpv4(address)) return 'IPv4 (oculto)'
  if (isIpv6(address)) return 'IPv6 (oculto)'
  return '(oculto)'
}
