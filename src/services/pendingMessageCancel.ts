// Cancelamento local de mensagens otimistas (`pending-*`) que ainda não têm ID real.
const canceled = new Set<string>()
const listeners = new Set<() => void>()
let version = 0
const MAX_CANCELED = 200

export function isPendingMessageId(id: string): boolean {
  return typeof id === 'string' && id.startsWith('pending-')
}

export function cancelPendingMessage(id: string): boolean {
  if (!isPendingMessageId(id) || canceled.has(id)) return false
  canceled.add(id)
  while (canceled.size > MAX_CANCELED) {
    const first = canceled.values().next().value
    if (first === undefined) break
    canceled.delete(first)
  }
  version++
  for (const fn of [...listeners]) {
    try { fn() } catch { /* listener quebrado não impede os outros */ }
  }
  return true
}

export function isPendingMessageCanceled(id: string): boolean {
  return canceled.has(id)
}

export function pendingCanceledVersion(): number {
  return version
}

export function subscribePendingCanceled(fn: () => void): () => void {
  listeners.add(fn)
  return () => { listeners.delete(fn) }
}
