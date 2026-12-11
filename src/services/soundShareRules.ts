import { SOUND_MAX_BYTES, SOUND_MAX_SECONDS, type SoundExt } from './soundboardRules.ts'

export const SOUND_SHARE_CHUNK_BYTES = 49_152
export const SOUND_SHARE_MAX_PENDING = 8
export const SOUND_SHARE_TTL_MS = 120_000

export interface SoundShareWireOffer {
  call_id: string
  transfer_id: string
  name: string
  ext: SoundExt
  size: number
  seconds: number
  hash: string
  chunks: number
}

export function soundShareChunkCount(size: number): number {
  return Math.ceil(size / SOUND_SHARE_CHUNK_BYTES)
}

export function expectedSoundShareChunkSize(size: number, index: number): number {
  const chunks = soundShareChunkCount(size)
  if (!Number.isInteger(index) || index < 0 || index >= chunks) return -1
  return index === chunks - 1 ? size - index * SOUND_SHARE_CHUNK_BYTES : SOUND_SHARE_CHUNK_BYTES
}

function text(value: unknown, max: number): string | null {
  if (typeof value !== 'string') return null
  const clean = Array.from(value).filter(c => c.charCodeAt(0) > 31).join('').trim()
  return clean && clean.length <= max ? clean : null
}

export function parseSoundShareOffer(value: unknown): SoundShareWireOffer | null {
  if (!value || typeof value !== 'object') return null
  const raw = value as Record<string, unknown>
  const call_id = text(raw.call_id, 200)
  const transfer_id = text(raw.transfer_id, 80)
  const name = text(raw.name, 40)
  const hash = text(raw.hash, 64)?.toLowerCase() ?? null
  const ext = text(raw.ext, 4)
  const size = Number(raw.size)
  const seconds = Number(raw.seconds)
  const chunks = Number(raw.chunks)
  if (!call_id || !transfer_id || !/^[A-Za-z0-9-]{8,80}$/.test(transfer_id)) return null
  if (!name || !hash || !/^[0-9a-f]{64}$/.test(hash)) return null
  if (!ext || !['wav', 'ogg', 'flac', 'm4a', 'mp3'].includes(ext)) return null
  if (!Number.isSafeInteger(size) || size <= 0 || size > SOUND_MAX_BYTES) return null
  if (!Number.isFinite(seconds) || seconds < 0 || seconds > SOUND_MAX_SECONDS + 0.25) return null
  if (!Number.isInteger(chunks) || chunks !== soundShareChunkCount(size)) return null
  return { call_id, transfer_id, name, ext: ext as SoundExt, size, seconds, hash, chunks }
}
