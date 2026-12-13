// Decisões puras de atividade e reanúncio de presença (testáveis sem Tauri).
import type { PresenceStatus } from './models'

export type AppActivity = 'active' | 'background'

/** Reanúncio periódico mantém o status fresco mesmo sem mudança local. */
export const PRESENCE_HEARTBEAT_MS = 30_000
/** Rajada de eventos de retomada não pode virar uma enxurrada de IPC. */
export const PRESENCE_FORCE_GAP_MS = 3_000

export function computeAppActivity(input: {
  hidden: boolean
  hasFocus: boolean
  /** WebView móvel: hasFocus() mente com teclado, seletor ou overlay aberto. */
  mobile: boolean
}): AppActivity {
  if (input.hidden) return 'background'
  if (input.mobile) return 'active'
  return input.hasFocus ? 'active' : 'background'
}

export interface PresenceAnnouncement {
  status: PresenceStatus | null
  atMs: number
}

export function shouldAnnouncePresence(input: {
  previous: PresenceAnnouncement
  next: PresenceStatus
  nowMs: number
  force?: boolean
  heartbeatMs?: number
  minForceGapMs?: number
}): boolean {
  if (input.previous.status === null) return true
  if (input.previous.status !== input.next) return true
  const since = input.nowMs - input.previous.atMs
  if (input.force) return !(input.previous.atMs > 0 && since < (input.minForceGapMs ?? PRESENCE_FORCE_GAP_MS))
  return since >= (input.heartbeatMs ?? PRESENCE_HEARTBEAT_MS)
}
