export const CALL_QUALITY_KEY = 'distorrent:call_quality'
export const QUALITY_ORDER: CallQuality[] = ['480p', '720p', '1080p', '4K']
export type CallQuality = '480p' | '720p' | '1080p' | '4K'

// `min` fica baixo de propósito: câmera fraca recusa `min` igual ao ideal.
export const QUALITY_CONSTRAINTS: Record<CallQuality, MediaTrackConstraints> = {
  '480p': { width: { min: 640, ideal: 640, max: 1280 }, height: { min: 480, ideal: 480, max: 720 }, frameRate: { min: 15, ideal: 60, max: 120 } },
  '720p': { width: { min: 640, ideal: 1280, max: 1920 }, height: { min: 480, ideal: 720, max: 1080 }, frameRate: { min: 15, ideal: 60, max: 120 } },
  '1080p': { width: { min: 640, ideal: 1920, max: 1920 }, height: { min: 480, ideal: 1080, max: 1080 }, frameRate: { min: 15, ideal: 60, max: 120 } },
  '4K': { width: { min: 640, ideal: 3840, max: 3840 }, height: { min: 480, ideal: 2160, max: 2160 }, frameRate: { min: 15, ideal: 60, max: 120 } },
}

export const CAMERA_CONSTRAINTS: MediaTrackConstraints = {
  width: { min: 640, ideal: 1280, max: 1920 },
  height: { min: 480, ideal: 720, max: 1080 },
  frameRate: { min: 15, ideal: 60, max: 120 },
}

export interface VideoDeviceLimits {
  maxWidth: number | null
  maxHeight: number | null
  maxFrameRate: number | null
  curWidth: number | null
  curHeight: number | null
  curFrameRate: number | null
}

export function probeVideoLimits(track?: MediaStreamTrack | null): VideoDeviceLimits | null {
  try {
    if (!track || track.kind !== 'video' || track.readyState !== 'live') return null
    const caps: any = typeof (track as any).getCapabilities === 'function' ? (track as any).getCapabilities() : null
    const st: any = typeof track.getSettings === 'function' ? track.getSettings() : {}
    const num = (v: any): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)
    return {
      maxWidth: num(caps?.width?.max) ?? null,
      maxHeight: num(caps?.height?.max) ?? null,
      maxFrameRate: num(caps?.frameRate?.max) ?? null,
      curWidth: num(st?.width) ?? null,
      curHeight: num(st?.height) ?? null,
      curFrameRate: num(st?.frameRate) ?? null,
    }
  } catch { return null }
}

export function formatVideoLimits(l: VideoDeviceLimits | null): string | null {
  try {
    if (!l) return null
    const w = l.curWidth ?? l.maxWidth
    const h = l.curHeight ?? l.maxHeight
    const f = l.curFrameRate ?? l.maxFrameRate
    if (!w || !h) return null
    return `até ${w}x${h}${f ? `@${Math.round(f)}` : ''}`
  } catch { return null }
}

export function getStoredQuality(): CallQuality {
  try {
    const v = typeof localStorage !== 'undefined' ? localStorage.getItem(CALL_QUALITY_KEY) : null
    if (v === '480p' || v === '720p' || v === '1080p' || v === '4K') return v
  } catch {  }
  return '720p'
}

export function lowerQuality(q: CallQuality): CallQuality | null {
  const i = QUALITY_ORDER.indexOf(q)
  return i > 0 ? QUALITY_ORDER[i - 1] : null
}

export function isBadStatsSample(packetsLostDelta: number, jitter: number): boolean {
  return packetsLostDelta > 20 || jitter > 0.1
}

// --- Chamadas adaptativas (DI Parte 17.1) ---

export type CallTopology = 'p2p' | 'mesh' | 'sfu' | 'refuse'

export interface CallTopologyInput {
  participants: number
  latencyMs?: number | null
  lossPct?: number | null
  uploadKbps?: number | null
  cpuLoad?: number | null
  /** true só se houver SFU/relay comunitário REALMENTE anunciado; o app não tem SFU embutido. */
  sfuAvailable?: boolean
  /** true se a mídia não pode passar por terceiro (SFU/relay fora de questão). */
  privacySensitive?: boolean
}

export interface CallTopologyDecision {
  topology: CallTopology
  reason: string
  /** Métricas ausentes na decisão; desconhecido nunca vira zero. */
  gaps: string[]
}

export const MESH_SAFE_MAX = 6
export const MESH_STREAM_KBPS = 1200
export const CALL_PARTICIPANT_HARD_MAX = 50

const finite = (v: number | null | undefined): v is number =>
  typeof v === 'number' && Number.isFinite(v)

export function chooseCallTopology(input: CallTopologyInput): CallTopologyDecision {
  const gaps: string[] = []
  if (!finite(input.latencyMs)) gaps.push('latencyMs')
  if (!finite(input.lossPct)) gaps.push('lossPct')
  if (!finite(input.uploadKbps)) gaps.push('uploadKbps')
  if (!finite(input.cpuLoad)) gaps.push('cpuLoad')

  const n = input.participants
  if (!Number.isInteger(n) || n < 1 || n > CALL_PARTICIPANT_HARD_MAX) {
    return {
      topology: 'refuse',
      reason: 'quantidade de participantes inválida ou acima do limite testado',
      gaps,
    }
  }
  if (finite(input.lossPct) && (input.lossPct as number) > 25) {
    return {
      topology: 'refuse',
      reason: 'perda de pacote acima de 25% inviabiliza mídia; recusando em vez de prometer qualidade',
      gaps,
    }
  }
  if (n === 1) return { topology: 'p2p', reason: 'sem outro participante', gaps }
  if (n === 2) {
    return {
      topology: 'p2p',
      reason: '1:1 é P2P direto: menor latência e sem terceiro no caminho',
      gaps,
    }
  }

  const cpu = finite(input.cpuLoad) ? (input.cpuLoad as number) : null
  const cap = cpu !== null && cpu > 0.8 ? 4 : MESH_SAFE_MAX
  const privacy = input.privacySensitive === true
  const sfu = input.sfuAvailable === true && !privacy

  if (n <= cap) {
    if (finite(input.uploadKbps)) {
      const upload = input.uploadKbps as number
      const preciso = n * MESH_STREAM_KBPS
      if (upload < preciso) {
        if (sfu) {
          return {
            topology: 'sfu',
            reason: `upload de ${Math.round(upload)} kbps não sustenta mesh de ${n}; usando SFU/relay comunitário anunciado`,
            gaps,
          }
        }
        return {
          topology: 'refuse',
          reason: `upload insuficiente para mesh de ${n} (~${preciso} kbps) e sem SFU/relay disponível`,
          gaps,
        }
      }
    }
    return {
      topology: 'mesh',
      reason: `${n} participantes cabem na malha segura (teto ${cap})`,
      gaps,
    }
  }

  if (privacy) {
    return {
      topology: 'refuse',
      reason: `acima de ${cap} participantes a malha sobrecarrega e a privacidade impede SFU/relay`,
      gaps,
    }
  }
  if (input.sfuAvailable === true) {
    return {
      topology: 'sfu',
      reason: `${n} participantes excedem a malha segura (${cap}); encaminhando pelo SFU/relay comunitário`,
      gaps,
    }
  }
  return {
    topology: 'refuse',
    reason: `${n} participantes excedem a malha segura (${cap}) e não há SFU/relay comunitário anunciado`,
    gaps,
  }
}

export type CallTopologySeverity = 'ok' | 'aviso' | 'bloqueio'

export interface CallTopologyAdvice {
  /** Decisão efetiva: malha de 7..limite segue funcionando, com aviso em vez de recusa. */
  topology: CallTopology
  /** Decisão crua de chooseCallTopology, mantida para diagnóstico honesto. */
  rawTopology: CallTopology
  severity: CallTopologySeverity
  /** true quando a malha recomendada excede o teto seguro sem SFU real. */
  meshOverloaded: boolean
  reason: string
  gaps: string[]
}

export function buildCallTopologyAdvice(input: CallTopologyInput): CallTopologyAdvice {
  const decision = chooseCallTopology(input)
  const n = input.participants
  const entradaInvalida = !Number.isInteger(n) || n < 1 || n > CALL_PARTICIPANT_HARD_MAX
  const perdaAlta = finite(input.lossPct) && (input.lossPct as number) > 25
  if (entradaInvalida || perdaAlta) {
    return {
      topology: decision.topology,
      rawTopology: decision.topology,
      severity: 'bloqueio',
      meshOverloaded: false,
      reason: decision.reason,
      gaps: decision.gaps,
    }
  }
  if (decision.topology === 'refuse') {
    // Chamadas 7..16 sem SFU já funcionam hoje em malha: vira aviso, não bloqueio.
    const cpu = finite(input.cpuLoad) ? (input.cpuLoad as number) : null
    const cap = cpu !== null && cpu > 0.8 ? 4 : MESH_SAFE_MAX
    return {
      topology: 'mesh',
      rawTopology: decision.topology,
      severity: 'aviso',
      meshOverloaded: n > cap,
      reason: decision.reason,
      gaps: decision.gaps,
    }
  }
  return {
    topology: decision.topology,
    rawTopology: decision.topology,
    severity: 'ok',
    meshOverloaded: false,
    reason: decision.reason,
    gaps: decision.gaps,
  }
}
