export type IdentityVerificationState = 'unverified' | 'verified' | 'changed'

export interface IdentityStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

interface VerificationRecord {
  owner: string
  safety: string
  verifiedAt: number
}

const STORAGE_KEY = 'distorrent:identity-verification:v1'
const MAX_RECORDS = 256

function browserStorage(): IdentityStorage | null {
  try { return typeof localStorage === 'undefined' ? null : localStorage } catch { return null }
}

function valid(owner: string, fp: string, safety: string): boolean {
  return owner.length > 0 && owner.length <= 128 && fp.length > 0 && fp.length <= 128
    && safety.trim().length >= 8 && safety.length <= 512
}

function recordKey(owner: string, fp: string): string {
  return `${owner}:${fp}`
}

function readAll(storage: IdentityStorage | null): Record<string, VerificationRecord> {
  if (!storage) return {}
  try {
    const value: unknown = JSON.parse(storage.getItem(STORAGE_KEY) ?? '{}')
    if (!value || typeof value !== 'object' || Array.isArray(value)) return {}
    const entries = Object.entries(value as Record<string, unknown>).slice(-MAX_RECORDS)
    return Object.fromEntries(entries.flatMap(([key, raw]) => {
      if (!raw || typeof raw !== 'object') return []
      const record = raw as Record<string, unknown>
      const owner = typeof record.owner === 'string' ? record.owner : ''
      const fp = typeof record.peer === 'string' ? record.peer : key.slice(owner.length + 1)
      const safety = typeof record.safety === 'string' ? record.safety : ''
      const verifiedAt = Number(record.verifiedAt)
      return valid(owner, fp, safety) && Number.isFinite(verifiedAt)
        ? [[recordKey(owner, fp), { owner, safety, verifiedAt }]]
        : []
    }))
  } catch { return {} }
}

export function identityVerificationState(
  fp: string,
  currentSafety: string,
  ownerFp: string,
  storage: IdentityStorage | null = browserStorage(),
): IdentityVerificationState {
  if (!valid(ownerFp, fp, currentSafety)) return 'unverified'
  const record = readAll(storage)[recordKey(ownerFp, fp)]
  if (!record) return 'unverified'
  return record.safety === currentSafety ? 'verified' : 'changed'
}

export function markIdentityVerified(
  fp: string,
  currentSafety: string,
  ownerFp: string,
  storage: IdentityStorage | null = browserStorage(),
  now = Date.now(),
): boolean {
  if (!valid(ownerFp, fp, currentSafety) || !storage) return false
  const all = readAll(storage)
  const key = recordKey(ownerFp, fp)
  delete all[key]
  all[key] = { owner: ownerFp, safety: currentSafety, verifiedAt: now }
  try {
    const trimmed = Object.fromEntries(Object.entries(all).slice(-MAX_RECORDS))
    storage.setItem(STORAGE_KEY, JSON.stringify(trimmed))
    return true
  } catch { return false }
}

export function clearIdentityVerification(
  fp: string,
  ownerFp: string,
  storage: IdentityStorage | null = browserStorage(),
): void {
  if (!storage) return
  const all = readAll(storage)
  delete all[recordKey(ownerFp, fp)]
  try { storage.setItem(STORAGE_KEY, JSON.stringify(all)) } catch {  }
}
