export const CALL_VIEW_STORAGE_KEY = 'distorrent:call-view:v1'

/** Preferências locais de exibição de um participante (nunca vão para a rede). */
export interface CallViewPrefs {
  videoOff: boolean
}

export type CallViewPrefsMap = Record<string, CallViewPrefs>

export interface KeyValueStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

const MAX_SAVED_PARTICIPANTS = 256

function browserStorage(): KeyValueStorage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    return null
  }
}

function validParticipantId(fp: string): boolean {
  return typeof fp === 'string' && fp.length > 0 && fp.length <= 128
}

function normalizePrefs(value: unknown): CallViewPrefs {
  if (!value || typeof value !== 'object') return { videoOff: false }
  return { videoOff: (value as Record<string, unknown>).videoOff === true }
}

function readAll(storage: KeyValueStorage | null): CallViewPrefsMap {
  if (!storage) return {}
  try {
    const value: unknown = JSON.parse(storage.getItem(CALL_VIEW_STORAGE_KEY) ?? '{}')
    if (!value || typeof value !== 'object' || Array.isArray(value)) return {}
    const entries = Object.entries(value as Record<string, unknown>)
      .filter(([fp]) => validParticipantId(fp))
      .slice(-MAX_SAVED_PARTICIPANTS)
    return Object.fromEntries(entries.map(([fp, prefs]) => [fp, normalizePrefs(prefs)]))
  } catch {
    return {}
  }
}

export function readCallViewPrefs(storage: KeyValueStorage | null = browserStorage()): CallViewPrefsMap {
  return readAll(storage)
}

export function getCallViewPrefs(
  fp: string,
  storage: KeyValueStorage | null = browserStorage(),
): CallViewPrefs {
  if (!validParticipantId(fp)) return { videoOff: false }
  return readAll(storage)[fp] ?? { videoOff: false }
}

export function saveCallViewPrefs(
  fp: string,
  patch: Partial<CallViewPrefs>,
  storage: KeyValueStorage | null = browserStorage(),
): CallViewPrefs {
  const base = getCallViewPrefs(fp, storage)
  const next: CallViewPrefs = { videoOff: patch.videoOff ?? base.videoOff }
  if (!validParticipantId(fp) || !storage) return next
  const all = readAll(storage)
  delete all[fp]
  all[fp] = next
  const trimmed = Object.fromEntries(Object.entries(all).slice(-MAX_SAVED_PARTICIPANTS))
  try {
    storage.setItem(CALL_VIEW_STORAGE_KEY, JSON.stringify(trimmed))
  } catch {  }
  return next
}
