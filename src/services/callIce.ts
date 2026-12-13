import { isIcePublicFallbackSuppressed } from './callIcePrivacy.ts'
import { filterRelayIceServers, isDirectOnlyMode } from './relayMode.ts'
export const TURN_URL_KEY = 'distorrent:turn_url'

export function isValidTurnUrl(u: string): boolean {
  const v = (u ?? '').trim()
  if (!(v.startsWith('turn:') || v.startsWith('turns:'))) return false
  const rest = v.replace(/^turns?:(\/\/)?/, '')
  return rest.length > 0 && !rest.startsWith('/') && !/\s/.test(v)
}

export function getTurnUrl(): string {
  try {
    return typeof localStorage !== 'undefined' ? (localStorage.getItem(TURN_URL_KEY) ?? '') : ''
  } catch { return '' }
}

const FALLBACK_STUN_URLS = [
  'stun:stun.l.google.com:19302',
  'stun:stun1.l.google.com:19302',
  'stun:stun.cloudflare.com:3478',
  // UDP/443 costuma passar onde 3478 é filtrado.
  'stun:stun.nextcloud.com:443',
]

export function getFallbackStunServers(): RTCIceServer[] {
  return FALLBACK_STUN_URLS.map((urls) => ({ urls }))
}

export function bytesToBase64(bytes: Uint8Array): string {
  let bin = ''
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i])
  return btoa(bin)
}

/**
 * Credencial TURN de um servidor do usuário (URL + usuário + senha).
 *
 * O "TURN público de reserva" (openrelay.metered.ca) FOI REMOVIDO: o domínio
 * resolve para 192.0.2.1 (faixa de documentação, RFC 5737) e não responde UDP
 * nem na 3478, nem na 80, nem na 443. Anunciá-lo fazia o ICE coletar candidatos
 * para um relay inexistente e a chamada ficar "Conectando..." para sempre,
 * porque o navegador só desiste depois de esgotar o TURN. Com a lista vazia o
 * ICE fecha rápido e o app cai na rota de áudio pela sinalização.
 */
export function getFallbackTurnCredential(): { username: string; credential: string } | null {
  return null
}

export function getFallbackTurnServer(): RTCIceServer | null {
  return null
}

export function getClassicTurnServer(): RTCIceServer | null {
  return null
}

export interface ParsedTurnUrl {
  /** URL normalizada, sem credenciais embutidas. */
  url: string
  username: string | null
  credential: string | null
  transport: 'udp' | 'tcp' | null
}

export function splitIceUrls(raw: string): string[] {
  if (typeof raw !== 'string' || !raw.trim()) return []
  return raw.split(/[\s,;]+/).map((s) => s.trim()).filter(Boolean)
}

function safeDecode(value: string): string {
  try { return decodeURIComponent(value) } catch { return value }
}

/**
 * `turn:usuario:senha@host:3478` é o único formato que a UI oferece para
 * credenciais. Antes o app ignorava as credenciais da URL e mandava
 * `distorrent/distorrent`, o que fazia o TURN responder 401 e a rota nunca abrir.
 */
export function parseTurnUrl(raw: string): ParsedTurnUrl | null {
  let v = (raw ?? '').trim()
  if (!v) return null
  v = v.replace(/^(turns?):\/\//i, '$1:')
  if (!isValidTurnUrl(v)) return null
  const scheme = v.slice(0, v.indexOf(':')).toLowerCase() as 'turn' | 'turns'
  let rest = v.replace(/^turns?:/i, '')
  let transport: ParsedTurnUrl['transport'] = null
  const q = rest.indexOf('?')
  if (q >= 0) {
    const query = rest.slice(q + 1)
    rest = rest.slice(0, q)
    const m = /(?:^|[&;])transport=(udp|tcp)/i.exec(query)
    if (m) transport = m[1].toLowerCase() as 'udp' | 'tcp'
  }
  let username: string | null = null
  let credential: string | null = null
  const at = rest.lastIndexOf('@')
  if (at > 0) {
    const creds = rest.slice(0, at)
    rest = rest.slice(at + 1)
    const colon = creds.indexOf(':')
    if (colon > 0) {
      username = safeDecode(creds.slice(0, colon))
      credential = safeDecode(creds.slice(colon + 1))
    } else {
      username = safeDecode(creds)
    }
  }
  if (!rest) return null
  const url = `${scheme}:${rest}${transport ? `?transport=${transport}` : ''}`
  return { url, username, credential, transport }
}

function iceServerUrls(server: RTCIceServer): string[] {
  const u = server.urls
  return Array.isArray(u) ? u.map((x) => String(x)) : [String(u ?? '')]
}

function isTurnServer(server: RTCIceServer): boolean {
  return iceServerUrls(server).some((u) => /(^|\s)turns?:/i.test(u))
}

function isStunServer(server: RTCIceServer): boolean {
  return iceServerUrls(server).some((u) => /(^|\s)stuns?:/i.test(u))
}

function envString(env: Record<string, unknown>, key: string): string {
  const v = env[key]
  return typeof v === 'string' ? v.trim() : ''
}

interface TurnBuildResult {
  servers: RTCIceServer[]
  /** URLs TURN encontradas, mesmo as que ficaram sem credenciais. */
  configured: number
  withoutCredential: number
  invalid: number
}

function buildTurnServers(env: Record<string, unknown>): TurnBuildResult {
  const out: TurnBuildResult = { servers: [], configured: 0, withoutCredential: 0, invalid: 0 }
  const envUser = envString(env, 'VITE_TURN_USERNAME')
  const envCred = envString(env, 'VITE_TURN_CREDENTIAL')
  const raw = [getTurnUrl(), envString(env, 'VITE_TURN_URL'), envString(env, 'VITE_TURN_URLS')].filter(Boolean).join(',')
  const seen = new Set<string>()
  for (const piece of splitIceUrls(raw)) {
    const parsed = parseTurnUrl(piece)
    if (!parsed) { out.invalid += 1; continue }
    const username = parsed.username ?? (envUser || null)
    const credential = parsed.credential ?? (envCred || null)
    const key = `${parsed.url}|${username ?? ''}`
    if (seen.has(key)) continue
    seen.add(key)
    out.configured += 1
    if (!username && !credential) out.withoutCredential += 1
    const server: RTCIceServer = { urls: parsed.url }
    if (username) server.username = username
    if (credential) server.credential = credential
    out.servers.push(server)
  }
  return out
}

export function getIceServers(): RTCIceServer[] {
  const servers: RTCIceServer[] = []
  const env: any = (import.meta as any)?.env ?? {}
  try {
    servers.push(...buildTurnServers(env).servers)
  } catch {  }
  if (isIcePublicFallbackSuppressed()) {
    return filterRelayIceServers(servers)
  }
  try {
    const seen = new Set(servers.map((s) => (Array.isArray(s.urls) ? s.urls.join(',') : String(s.urls)).trim()))
    for (const s of getFallbackStunServers()) {
      const key = (Array.isArray(s.urls) ? s.urls.join(',') : String(s.urls)).trim()
      if (!key || seen.has(key)) continue
      seen.add(key)
      servers.push(s)
    }
  } catch {  }
  return filterRelayIceServers(servers)
}

export interface IceConfigSummary {
  stun: number
  turn: number
  relayConfigured: boolean
  turnConfigured: boolean
  policy: 'all' | 'relay'
  directOnly: boolean
  publicStunSuppressed: boolean
  notes: string[]
}

export function getIceConfigSummary(servers?: RTCIceServer[]): IceConfigSummary {
  const notes: string[] = []
  let list: RTCIceServer[] = []
  try { list = servers ?? getIceServers() } catch { list = [] }
  const turn = list.filter(isTurnServer).length
  const stun = list.filter(isStunServer).length
  const env: any = (import.meta as any)?.env ?? {}
  let built: TurnBuildResult = { servers: [], configured: 0, withoutCredential: 0, invalid: 0 }
  try { built = buildTurnServers(env) } catch {  }
  const directOnly = (() => { try { return isDirectOnlyMode() } catch { return false } })()
  const suppressed = (() => { try { return isIcePublicFallbackSuppressed() } catch { return false } })()
  if (directOnly) notes.push('modo somente direto: TURN removido da configuração')
  if (suppressed) notes.push('STUN público desligado pelo modo de privacidade')
  if (built.invalid > 0) notes.push(`${built.invalid} URL(s) TURN inválida(s) ignorada(s)`)
  if (built.withoutCredential > 0) {
    notes.push('TURN sem credenciais — use turn:usuário:senha@host ou VITE_TURN_USERNAME/VITE_TURN_CREDENTIAL')
  }
  if (turn === 0 && !suppressed && !directOnly) {
    notes.push('sem TURN próprio: NAT simétrico/CGNAT não terá rota de mídia')
  }
  return {
    stun,
    turn,
    relayConfigured: turn > 0,
    turnConfigured: turn > 0,
    policy: 'all',
    directOnly,
    publicStunSuppressed: suppressed,
    notes,
  }
}

/** Configuração única de ICE. `relay` nunca é forçado sem TURN válido. */
export function getIceConfig(): RTCConfiguration {
  return {
    iceServers: getIceServers(),
    iceTransportPolicy: 'all',
    bundlePolicy: 'max-bundle',
    rtcpMuxPolicy: 'require',
    iceCandidatePoolSize: 4,
  }
}

export function hasRelayConfigured(servers?: RTCIceServer[]): boolean {
  try {
    const list = servers ?? getIceServers()
    return list.some(isTurnServer)
  } catch { return false }
}
