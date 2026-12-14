export type CallPhase =
  | 'idle'
  | 'outgoing'
  | 'incoming'
  | 'connecting'
  | 'connected'
  | 'reconnecting'
  | 'ended'
  | 'rejected'
  | 'failed'
  | 'missed'

export type CallEvent =
  | 'dial'
  | 'ring'
  | 'accept'
  | 'signal'
  | 'media-connected'
  | 'relay-audio-live'
  | 'ice-failed'
  | 'media-reconnected'
  | 'remote-reject'
  | 'remote-ended'
  | 'reconnect-timeout'
  | 'hangup'

export function nextCallPhase(phase: CallPhase, ev: CallEvent): CallPhase {
  switch (phase) {
    case 'idle':
      if (ev === 'dial') return 'outgoing'
      if (ev === 'ring') return 'incoming'
      return phase
    case 'incoming':
      if (ev === 'accept' || ev === 'signal') return 'connecting'
      if (ev === 'hangup') return 'rejected'
      if (ev === 'remote-ended') return 'missed'
      if (ev === 'remote-reject') return 'ended'
      if (ev === 'reconnect-timeout') return 'missed'
      return phase
    case 'outgoing':
      if (ev === 'accept' || ev === 'signal') return 'connecting'
      if (ev === 'media-connected') return 'connected'
      if (ev === 'relay-audio-live') return 'connected'
      if (ev === 'ice-failed') return 'reconnecting'
      if (ev === 'reconnect-timeout') return 'failed'
      if (ev === 'remote-reject') return 'rejected'
      if (ev === 'remote-ended') return 'ended'
      if (ev === 'hangup') return 'ended'
      return phase
    case 'connecting':
      if (ev === 'media-connected' || ev === 'relay-audio-live') return 'connected'
      if (ev === 'remote-ended' || ev === 'hangup') return 'ended'
      if (ev === 'remote-reject') return 'rejected'
      if (ev === 'ice-failed') return 'reconnecting'
      if (ev === 'reconnect-timeout') return 'failed'
      return phase
    case 'connected':
      if (ev === 'ice-failed') return 'reconnecting'
      if (ev === 'remote-ended' || ev === 'hangup') return 'ended'
      return phase
    case 'reconnecting':
      if (ev === 'media-connected' || ev === 'media-reconnected' || ev === 'relay-audio-live') return 'connected'
      if (ev === 'reconnect-timeout') return 'failed'
      if (ev === 'remote-ended' || ev === 'hangup') return 'ended'
      return phase
    default:
      return phase
  }
}

export const CALL_PHASE_LABELS: Record<CallPhase, string> = {
  idle: '',
  outgoing: 'Chamando…',
  incoming: 'Recebendo chamada',
  connecting: 'Conectando…',
  connected: 'Conectado',
  reconnecting: 'Reconectando…',
  ended: 'Chamada encerrada',
  rejected: 'Chamada recusada',
  failed: 'Chamada falhou',
  missed: 'Chamada perdida',
}

export function isCallPhaseActive(phase: CallPhase): boolean {
  return phase === 'outgoing' || phase === 'incoming' || phase === 'connecting'
    || phase === 'connected' || phase === 'reconnecting'
}

/** Toque/discagem sem aceite não pode sobreviver ao timeout do core (65 s). */
export const CALL_RING_STALE_MS = 90_000
/** Setup/reconexão 1:1 sem par vivo depois desta janela é resto de chamada. */
export const CALL_SETUP_STALE_MS = 180_000
/** Conectada 1:1 sem nenhuma prova do peer por este tempo está morta. */
export const CALL_SILENCE_STALE_MS = 10 * 60_000

export interface CallLivenessInput {
  phase: CallPhase
  accepted?: boolean
  ageMs: number
  phaseAgeMs: number
  remoteParticipants: number
  collective: boolean
  nativeMedia?: boolean
  hasMediaPair?: boolean
  mediaPairLive?: boolean
  lastPeerProofAt?: number | null
  nowMs: number
}

/**
 * Motivo para liberar uma chamada que os watchdogs não conseguiram encerrar
 * (timers suspensos em background, evento perdido). Só acusa quando não há
 * prova de vida; sala persistente nunca é julgada aqui.
 */
export function staleCallReason(s: CallLivenessInput): string | null {
  if (!isCallPhaseActive(s.phase) || s.collective) return null
  const age = Math.max(0, s.ageMs)
  const phaseAge = Math.max(0, s.phaseAgeMs)
  const remotos = Math.max(0, s.remoteParticipants)
  if (s.phase === 'incoming') {
    return age > CALL_RING_STALE_MS ? 'toque antigo sem aceite' : null
  }
  if (s.phase === 'outgoing') {
    return s.accepted !== true && remotos === 0 && age > CALL_RING_STALE_MS
      ? 'discagem antiga sem aceite nem participante'
      : null
  }
  if (s.phase === 'connecting' || s.phase === 'reconnecting') {
    if (s.accepted !== true && remotos === 0 && age > CALL_RING_STALE_MS) {
      return 'discagem antiga sem aceite nem participante'
    }
    if (s.nativeMedia) return null
    if (s.hasMediaPair !== true) {
      return phaseAge > CALL_SETUP_STALE_MS ? 'sem par de mídia' : null
    }
    if (s.mediaPairLive !== true) {
      return phaseAge > CALL_SETUP_STALE_MS ? 'par de mídia sem rota' : null
    }
    return null
  }
  if (s.phase === 'connected') {
    if (s.nativeMedia) return null
    if (remotos === 0) {
      return phaseAge > CALL_SETUP_STALE_MS ? 'conectada sem outro participante' : null
    }
    if (s.hasMediaPair !== true) {
      return phaseAge > CALL_SETUP_STALE_MS ? 'conectada sem conexão de mídia' : null
    }
    const prova = s.lastPeerProofAt ?? 0
    if (prova > 0 && s.nowMs - prova > CALL_SILENCE_STALE_MS) {
      return 'sem prova de vida do outro lado há muito tempo'
    }
  }
  return null
}

export function isMediaPhase(phase: CallPhase): boolean {
  return phase === 'connecting' || phase === 'connected' || phase === 'reconnecting'
}
