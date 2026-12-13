import type { CallState } from './callManager'
import { getIceConfigSummary, type IceConfigSummary } from './callIce.ts'
import {
  candidateFromStats,
  formatCandidateTypes,
  candidateTypeCounts,
  maskCandidateAddress,
  parseIceCandidate,
  type ParsedIceCandidate,
} from './callConnectivity.ts'

export type IceFailureState = 'failed' | 'disconnected'
export interface IceFailureInfo { fp: string; callId: string; state: IceFailureState }
export const ICE_DISCONNECTED_GRACE_MS = 12000

export type MediaRung = 'direto-host' | 'direto-srflx' | 'relay' | 'conectando' | 'falhou' | 'sem-rota'
export const RUNG_LABEL: Record<MediaRung, string> = {
  'direto-host': 'direta (rede local)',
  'direto-srflx': 'direta (NAT furado)',
  'relay': 'via relay configurado',
  'conectando': 'conectando…',
  'falhou': 'sem rota',
  'sem-rota': 'sem rota',
}

export interface IceMediaReport {
  iceState: string
  localType: string | null
  remoteType: string | null
  rttMs: number | null
  bytesOut: number
}
export interface DistorrentNatEndpoint { addr: string; source: string }

export interface CallDiagnostics {
  fp: string
  connectionState: string
  iceConnectionState: string
  signalingState: string
  localType: string | null
  remoteType: string | null
  selectedPair: string | null
  rttMs: number | null
  audioBitrateKbps: number | null
  videoBitrateKbps: number | null
  resolution: string | null
  fps: number | null
  framesReceived: number | null
  framesLost: number | null
  packetsLost: number | null
  packetLossPct: number | null
  codec: string | null
  jitterMs: number | null
  camera: string
  microphone: string
  // Diagnóstico de rota (opcional: o caminho nativo do Rust não preenche).
  iceGatheringState?: string
  localCandidateCount?: number
  remoteCandidateCount?: number
  localCandidateTypes?: string
  remoteCandidateTypes?: string
  pairCount?: number
  pairStates?: string
  selectedPairProtocol?: string | null
  selectedPairAddress?: string | null
  routeHint?: string | null
  iceConfig?: string | null
  turnConfigured?: boolean
}

interface PairInfo {
  id: string
  localId: string
  remoteId: string
  selected: boolean
  nominated: boolean
  state: string
  requestsSent: number
  responsesReceived: number
}

interface IceStatsSnapshot {
  local: ParsedIceCandidate[]
  remote: ParsedIceCandidate[]
  pairs: PairInfo[]
}

function readIceStats(stats: RTCStatsReport): IceStatsSnapshot {
  const snap: IceStatsSnapshot = { local: [], remote: [], pairs: [] }
  try {
    stats.forEach((r: any) => {
      try {
        if (!r) return
        if (r.type === 'local-candidate' || r.type === 'remote-candidate') {
          const c = candidateFromStats(r)
          if (c) (r.type === 'remote-candidate' ? snap.remote : snap.local).push(c)
          return
        }
        if (r.type === 'candidate') {
          const c = parseIceCandidate(r.candidate ?? r.address)
          if (c) (r.isRemote === true ? snap.remote : snap.local).push(c)
          return
        }
        if (r.type === 'candidate-pair') {
          snap.pairs.push({
            id: String(r.id ?? ''),
            localId: String(r.localCandidateId ?? ''),
            remoteId: String(r.remoteCandidateId ?? ''),
            selected: r.selected === true,
            nominated: r.nominated === true,
            state: String(r.state ?? ''),
            requestsSent: typeof r.requestsSent === 'number' ? r.requestsSent : 0,
            responsesReceived: typeof r.responsesReceived === 'number' ? r.responsesReceived : 0,
          })
        }
      } catch {  }
    })
  } catch {  }
  return snap
}

function pickPair(pairs: PairInfo[]): PairInfo | null {
  return pairs.find((p) => p.selected)
    ?? pairs.find((p) => p.nominated && p.state === 'succeeded')
    ?? pairs.find((p) => p.state === 'succeeded')
    ?? null
}

function summarizePairStates(pairs: PairInfo[]): string | null {
  if (pairs.length === 0) return null
  const counts = new Map<string, number>()
  for (const p of pairs) {
    const key = p.state || '?'
    counts.set(key, (counts.get(key) ?? 0) + 1)
  }
  return [...counts.entries()].map(([k, n]) => `${k} ${n}`).join(' · ')
}

function iceRouteHint(snap: IceStatsSnapshot, config: IceConfigSummary | null): string | null {
  const all = [...snap.local, ...snap.remote]
  if (all.length === 0) return 'stats ainda sem candidatos ICE'
  if (snap.remote.length === 0 && snap.local.length > 0) return 'nenhum candidato do outro lado chegou (sinalização/ICE)'
  if (snap.local.length === 0) return 'este lado não gerou candidato ICE'
  const anyRelay = all.some((c) => c.type === 'relay')
  const anyStun = all.some((c) => c.type === 'srflx' || c.type === 'prflx')
  const hostOnly = !anyRelay && !anyStun
  const mdnsOnly = hostOnly && all.every((c) => c.type !== 'host' || c.family === 'mdns')
  const cgnat = all.some((c) => c.cgnat)
  if (config?.turnConfigured && !anyRelay) return 'TURN configurado sem candidato relay (credenciais/porta/servidor)'
  if (hostOnly && mdnsOnly) return 'só host mDNS (.local): o outro lado pode não resolver; firewall/mDNS'
  if (hostOnly) return 'só candidatos host: sem STUN/TURN alcançável, NAT diferente bloqueia'
  if (cgnat) return 'endereço CGNAT (100.64/10) na rota: TURN próprio é necessário'
  if (anyStun && !anyRelay) return 'STUN respondeu; se o par não fecha, NAT simétrico/CGNAT exige TURN'
  return null
}

function describeIceConfig(config: IceConfigSummary | null): string | null {
  if (!config) return null
  const base = `STUN ${config.stun} · TURN ${config.turn} · política ${config.policy}`
  return config.notes.length ? `${base} — ${config.notes.join('; ')}` : base
}

export function buildPeerDiagnostics(
  fp: string,
  pc: RTCPeerConnection,
  stats: RTCStatsReport | null,
  rep: IceMediaReport | null,
  st: CallState | null,
  iceConfig?: IceConfigSummary | null,
): CallDiagnostics {
  const safe = (v: unknown): string => {
    try { return String((v as any) ?? '?') } catch { return '?' }
  }
  let config: IceConfigSummary | null = iceConfig ?? null
  if (config === null) {
    try { config = getIceConfigSummary() } catch { config = null }
  }
  let rttMs: number | null = rep?.rttMs ?? null
  let localType: string | null = rep?.localType ?? null
  let remoteType: string | null = rep?.remoteType ?? null
  let selectedPair: string | null = null
  let selectedPairProtocol: string | null = null
  let selectedPairAddress: string | null = null
  let resolution: string | null = null
  let fps: number | null = null
  let framesReceived: number | null = null
  let framesLost: number | null = null
  let packetsLost: number | null = null
  let packetLossPct: number | null = null
  let codec: string | null = null
  let jitterMs: number | null = null
  let localCandidateCount: number | undefined
  let remoteCandidateCount: number | undefined
  let localCandidateTypes: string | undefined
  let remoteCandidateTypes: string | undefined
  let pairCount: number | undefined
  let pairStates: string | undefined
  let routeHint: string | null = null
  let gatheringState: string | undefined
  try { gatheringState = String((pc as any).iceGatheringState ?? '') || undefined } catch {  }
  try {
    if (stats) {
      const byId = new Map<string, any>()
      try { stats.forEach((r: any) => { if (r && r.id) byId.set(String(r.id), r) }) } catch {  }
      const snap = readIceStats(stats)
      localCandidateCount = snap.local.length
      remoteCandidateCount = snap.remote.length
      localCandidateTypes = formatCandidateTypes(candidateTypeCounts(snap.local))
      remoteCandidateTypes = formatCandidateTypes(candidateTypeCounts(snap.remote))
      pairCount = snap.pairs.length
      pairStates = summarizePairStates(snap.pairs) ?? undefined
      let pair: any = null
      try {
        stats.forEach((r: any) => {
          if (r && r.type === 'candidate-pair' && (r.nominated || r.selected)) pair = r
        })
        if (!pair) stats.forEach((r: any) => {
          if (!pair && r && r.type === 'candidate-pair' && r.state === 'succeeded') pair = r
        })
      } catch {  }
      const picked = pickPair(snap.pairs)
      if (!pair && picked) pair = byId.get(picked.id)
      if (pair) {
        const local = byId.get(String(pair.localCandidateId ?? ''))
        const remote = byId.get(String(pair.remoteCandidateId ?? ''))
        if (local?.candidateType && !localType) localType = String(local.candidateType)
        if (remote?.candidateType && !remoteType) remoteType = String(remote.candidateType)
        if (typeof pair.currentRoundTripTime === 'number') rttMs = Math.round(pair.currentRoundTripTime * 1000)
        try {
          const lt = local ? `${local.candidateType ?? '?'}:${local.protocol ?? 'udp'}` : '?'
          const rt = remote ? `${remote.candidateType ?? '?'}` : '?'
          selectedPair = `${lt} ↔ ${rt}`
          selectedPairProtocol = local?.protocol ? String(local.protocol) : null
          selectedPairAddress = remote?.address ? String(remote.address) : null
        } catch {  }
      }
      routeHint = iceRouteHint(snap, config)
      let aPkts = 0; let aLost = 0
      stats.forEach((r: any) => {
        try {
          if (!r) return
          if (r.type === 'inbound-rtp') {
            if (typeof r.jitter === 'number' && jitterMs === null) jitterMs = Math.round(r.jitter * 1000)
            if (typeof r.packetsLost === 'number') {
              packetsLost = (packetsLost ?? 0) + r.packetsLost
              if (r.kind === 'audio' || String(r.mediaType ?? '') === 'audio') { aLost += r.packetsLost }
            }
            if (typeof r.packetsReceived === 'number' && (r.kind === 'audio' || String(r.mediaType ?? '') === 'audio')) {
              aPkts += r.packetsReceived
            }
            if ((r.kind === 'video' || String(r.mediaType ?? '') === 'video')) {
              if (typeof r.framesReceived === 'number') framesReceived = (framesReceived ?? 0) + r.framesReceived
              if (typeof r.framesDropped === 'number' || typeof r.framesLost === 'number') {
                framesLost = (framesLost ?? 0) + Number(r.framesDropped ?? r.framesLost ?? 0)
              }
              if (typeof r.frameWidth === 'number' && typeof r.frameHeight === 'number') {
                resolution = `${r.frameWidth}x${r.frameHeight}`
              }
              if (typeof r.framesPerSecond === 'number') fps = Math.round(r.framesPerSecond)
            }
            if (typeof r.mimeType === 'string' && !codec) codec = r.mimeType.replace('video/', '').replace('audio/', '')
            if (typeof r.codecId === 'string' && byId.has(r.codecId)) {
              const c = byId.get(r.codecId)
              if (c?.mimeType && !codec) codec = String(c.mimeType).replace('video/', '').replace('audio/', '')
            }
          }
          if (r.type === 'outbound-rtp') {
            if ((r.kind === 'video' || String(r.mediaType ?? '') === 'video')) {
              if (typeof r.frameWidth === 'number' && typeof r.frameHeight === 'number' && !resolution) {
                resolution = `${r.frameWidth}x${r.frameHeight}`
              }
              if (typeof r.framesPerSecond === 'number' && fps === null) fps = Math.round(r.framesPerSecond)
            }
          }
        } catch {  }
      })
      if (aPkts + aLost > 0) packetLossPct = Math.round((aLost / (aPkts + aLost)) * 1000) / 10
    }
  } catch {  }
  let camera = 'desligada'
  let microphone = 'desligado'
  try {
    const p: any = (st?.participants as any[])?.find((x: any) => x.fp === fp)
    const stream: MediaStream | undefined = p?.stream
    if (stream) {
      try {
        const vt = stream.getVideoTracks()[0]
        camera = vt ? (vt.readyState === 'live' ? (vt.enabled ? `ativa (${vt.label || 'câmera'})` : 'mutada') : 'encerrada') : 'sem vídeo'
      } catch { camera = 'desconhecida' }
      try {
        const at = stream.getAudioTracks()[0]
        microphone = at ? (at.readyState === 'live' ? (at.enabled ? 'ativo' : 'mutado') : 'encerrado') : 'sem áudio'
      } catch { microphone = 'desconhecido' }
    } else {
      camera = 'sem track remota'
      microphone = 'sem track remota'
    }
  } catch {  }
  return {
    fp,
    connectionState: safe((pc as any).connectionState),
    iceConnectionState: safe((pc as any).iceConnectionState),
    signalingState: safe((pc as any).signalingState),
    localType, remoteType, selectedPair,
    selectedPairProtocol, selectedPairAddress,
    rttMs,
    audioBitrateKbps: null, videoBitrateKbps: null,
    resolution, fps, framesReceived, framesLost,
    packetsLost, packetLossPct, codec, jitterMs,
    camera, microphone,
    iceGatheringState: gatheringState,
    localCandidateCount,
    remoteCandidateCount,
    localCandidateTypes,
    remoteCandidateTypes,
    pairCount,
    pairStates,
    routeHint,
    iceConfig: describeIceConfig(config),
    turnConfigured: config?.turnConfigured ?? false,
  }
}

/** Endereço do par remoto só aparece no painel local; o relatório redige. */
export function selectedPairAddressForReport(diag: CallDiagnostics, redact: boolean): string | null {
  if (!diag.selectedPairAddress) return null
  return redact ? maskCandidateAddress(diag.selectedPairAddress) : diag.selectedPairAddress
}
