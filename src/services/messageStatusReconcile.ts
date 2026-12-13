import type { MessageStatus } from './models.ts'

/**
 * Eventos de status podem chegar antes de a mensagem definitiva entrar na
 * lista (o ID otimista ainda está lá). O overlay guarda o último status por
 * ID para reconciliar no append/replace sem perder o check.
 */
export type StatusOverlay = Map<string, MessageStatus>

const TERMINAL_RANK: Record<string, number> = { delivered: 1, read: 2 }

/** Status terminal (delivered/read) não regride; fora dele o evento mais novo manda. */
export function mergeMessageStatus(
  current: MessageStatus | undefined,
  incoming: MessageStatus,
): MessageStatus {
  if (!current) return incoming
  if (current === incoming) return current
  const curRank = TERMINAL_RANK[current] ?? 0
  if (curRank > 0) {
    const nextRank = TERMINAL_RANK[incoming] ?? 0
    return nextRank >= curRank ? incoming : current
  }
  return incoming
}

export function recordStatus(
  overlay: StatusOverlay,
  msgId: string,
  status: MessageStatus,
  cap = 400,
): MessageStatus {
  const merged = mergeMessageStatus(overlay.get(msgId), status)
  overlay.delete(msgId)
  overlay.set(msgId, merged)
  while (overlay.size > cap) {
    const oldest = overlay.keys().next().value
    if (oldest === undefined) break
    overlay.delete(oldest)
  }
  return merged
}

export function applyStatusToMessage<T extends { id: string; status: MessageStatus }>(
  message: T,
  overlay: StatusOverlay,
): T {
  const overlayStatus = overlay.get(message.id)
  if (!overlayStatus) return message
  const status = mergeMessageStatus(message.status, overlayStatus)
  return status === message.status ? message : { ...message, status }
}

export function applyStatusToMessages<T extends { id: string; status: MessageStatus }>(
  messages: T[],
  overlay: StatusOverlay,
): T[] {
  if (overlay.size === 0) return messages
  let changed = false
  const next = messages.map((m) => {
    const out = applyStatusToMessage(m, overlay)
    if (out !== m) changed = true
    return out
  })
  return changed ? next : messages
}
