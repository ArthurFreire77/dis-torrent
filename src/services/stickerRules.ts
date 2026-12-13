import { CHUNK, chunkCountFor, type FileMsgMeta } from './fileRules.ts'
import { sniffAudioExt, type SoundExt } from './soundboardRules.ts'

export const STICKER_MAX_IMAGE_BYTES = 4 * 1024 * 1024
export const STICKER_MAX_VIDEO_BYTES = 8 * 1024 * 1024
export const STICKER_MAX_AUDIO_BYTES = 2 * 1024 * 1024
export const STICKER_MAX_COUNT = 200
export const STICKER_MAX_NAME_CHARS = 40

export type StickerMediaExt = 'png' | 'jpg' | 'gif' | 'webp' | 'mp4'
export type StickerAudioExt = SoundExt

const MEDIA_MIME: Record<StickerMediaExt, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  mp4: 'video/mp4',
}

const AUDIO_MIME: Record<StickerAudioExt, string> = {
  wav: 'audio/wav',
  ogg: 'audio/ogg',
  flac: 'audio/flac',
  m4a: 'audio/mp4',
  mp3: 'audio/mpeg',
}

export function stickerMediaMime(ext: string): string {
  return MEDIA_MIME[ext as StickerMediaExt] ?? 'application/octet-stream'
}

export function stickerAudioMime(ext: string): string {
  return AUDIO_MIME[ext as StickerAudioExt] ?? 'application/octet-stream'
}

export function stickerMediaIsVideo(ext: string): boolean {
  return String(ext ?? '').toLowerCase() === 'mp4'
}

export function stickerMaxBytes(ext: string): number {
  return stickerMediaIsVideo(ext) ? STICKER_MAX_VIDEO_BYTES : STICKER_MAX_IMAGE_BYTES
}

export function stickerMaxBytesForName(name: string): number {
  return stickerMaxBytes(String(name ?? '').split('.').pop() ?? '')
}

/** Extensão por magic bytes: renomear um executável para .gif não passa. */
export function sniffStickerMediaExt(bytes: Uint8Array): StickerMediaExt | null {
  if (!bytes || bytes.length < 12) return null
  const b = bytes
  if (b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47
    && b[4] === 0x0d && b[5] === 0x0a && b[6] === 0x1a && b[7] === 0x0a) return 'png'
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'jpg'
  if (b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x38
    && (b[4] === 0x37 || b[4] === 0x39) && b[5] === 0x61) return 'gif'
  if (b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46
    && b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50) return 'webp'
  const tracks = mp4Tracks(b)
  if (tracks?.video) return 'mp4'
  return null
}

export function sniffStickerAudioExt(bytes: Uint8Array): StickerAudioExt | null {
  return sniffAudioExt(bytes)
}

export interface Mp4Tracks {
  video: boolean
  audio: boolean
}

function asciiAt(bytes: Uint8Array, at: number, text: string): boolean {
  if (at < 0 || at + text.length > bytes.length) return false
  for (let i = 0; i < text.length; i++) {
    if (bytes[at + i] !== text.charCodeAt(i)) return false
  }
  return true
}

function be32(bytes: Uint8Array, at: number): number {
  return ((bytes[at] << 24) | (bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3]) >>> 0
}

function walkMp4(bytes: Uint8Array, start: number, end: number, depth: number, tracks: Mp4Tracks): boolean {
  let at = start
  while (at + 8 <= end) {
    let size = be32(bytes, at)
    let header = 8
    if (size === 1) {
      if (at + 16 > end) return false
      size = be32(bytes, at + 8) * 0x100000000 + be32(bytes, at + 12)
      header = 16
    } else if (size === 0) {
      size = end - at
    }
    if (!Number.isFinite(size) || size < header || at + size > end) return false
    const payload = at + header
    const boxEnd = at + size
    if (asciiAt(bytes, at + 4, 'moov') || asciiAt(bytes, at + 4, 'trak') || asciiAt(bytes, at + 4, 'mdia')) {
      if (depth >= 6 || !walkMp4(bytes, payload, boxEnd, depth + 1, tracks)) return false
    } else if (asciiAt(bytes, at + 4, 'hdlr') && payload + 12 <= boxEnd) {
      if (asciiAt(bytes, payload + 8, 'vide')) tracks.video = true
      else if (asciiAt(bytes, payload + 8, 'soun')) tracks.audio = true
    }
    at = boxEnd
  }
  return at === end
}

/** Lê as faixas reais do MP4: áudio renomeado não vira figurinha de vídeo. */
export function mp4Tracks(bytes: Uint8Array): Mp4Tracks | null {
  if (!bytes || bytes.length < 16 || !asciiAt(bytes, 4, 'ftyp')) return null
  const tracks: Mp4Tracks = { video: false, audio: false }
  if (!walkMp4(bytes, 0, bytes.length, 0, tracks)) return null
  return tracks
}

function hasAscii(bytes: Uint8Array, needle: string): boolean {
  const n = needle.length
  if (n === 0 || bytes.length < n) return false
  for (let i = 0; i <= bytes.length - n; i++) {
    let ok = true
    for (let j = 0; j < n; j++) {
      if (bytes[i + j] !== needle.charCodeAt(j)) { ok = false; break }
    }
    if (ok) return true
  }
  return false
}

/** GIF sempre anima; WebP animado declara ANIM; MP4 é vídeo. */
export function stickerIsAnimated(bytes: Uint8Array, ext: string): boolean {
  if (ext === 'gif') return true
  if (ext === 'mp4') return true
  if (ext === 'webp') return hasAscii(bytes, 'ANIM')
  return false
}

export function sanitizeStickerName(raw: string, fallback = 'figurinha'): string {
  const base = String(raw ?? '').replace(/\\/g, '/').split('/').pop() ?? ''
  const stem = base.includes('.') ? base.slice(0, base.lastIndexOf('.')) : base
  const cleaned = Array.from(stem)
    .filter((c) => c.charCodeAt(0) > 31)
    .join('')
    .trim()
  return (cleaned || fallback).slice(0, STICKER_MAX_NAME_CHARS)
}

export function stickerSlug(name: string): string {
  const slug = sanitizeStickerName(name).toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 32)
  return slug || 'figurinha'
}

export function stickerMediaFileName(name: string, ext: string): string {
  return `${stickerSlug(name)}.${ext}`
}

export function stickerAudioFileName(name: string, ext: string): string {
  return `${stickerSlug(name)}-audio.${ext}`
}

export interface StickerMediaCheck {
  ok: boolean
  reason?: string
  ext?: StickerMediaExt
  animated?: boolean
}

export function checkStickerMedia(bytes: Uint8Array): StickerMediaCheck {
  if (!bytes || bytes.length === 0) return { ok: false, reason: 'mídia vazia' }
  const ext = sniffStickerMediaExt(bytes)
  if (!ext) {
    return { ok: false, reason: 'formato não reconhecido — use PNG, JPG, GIF, WebP ou MP4 com faixa de vídeo' }
  }
  const max = stickerMaxBytes(ext)
  if (bytes.length > max) {
    return {
      ok: false,
      reason: `${ext === 'mp4' ? 'vídeo' : 'imagem'} com ${Math.ceil(bytes.length / 1024)} KB — o limite é ${max / 1024} KB`,
    }
  }
  return { ok: true, ext, animated: stickerIsAnimated(bytes, ext) }
}

export interface StickerAudioCheck {
  ok: boolean
  reason?: string
  ext?: StickerAudioExt
}

export function checkStickerAudio(bytes: Uint8Array): StickerAudioCheck {
  if (!bytes || bytes.length === 0) return { ok: false, reason: 'áudio vazio' }
  if (bytes.length > STICKER_MAX_AUDIO_BYTES) {
    return { ok: false, reason: `áudio com ${Math.ceil(bytes.length / 1024)} KB — o limite é ${STICKER_MAX_AUDIO_BYTES / 1024} KB` }
  }
  const ext = sniffStickerAudioExt(bytes)
  if (!ext) return { ok: false, reason: 'formato de áudio não reconhecido — use MP3, OGG, WAV, FLAC ou M4A' }
  return { ok: true, ext }
}

const MEDIA_NAME_RE = /\.(png|jpe?g|gif|webp|mp4)$/i
const AUDIO_NAME_RE = /\.(mp3|ogg|wav|flac|m4a)$/i

export function isStickerMediaName(name: string): boolean {
  return MEDIA_NAME_RE.test(String(name ?? '').trim())
}

export function isStickerAudioName(name: string): boolean {
  return AUDIO_NAME_RE.test(String(name ?? '').trim())
}

/** Metadados do anúncio precisam casar com o tamanho do arquivo. */
export function stickerFileMetaValid(meta: FileMsgMeta, maxBytes: number): boolean {
  if (!meta || typeof meta.file_id !== 'string' || !meta.file_id) return false
  if (!/^[A-Za-z0-9_-]{1,64}$/.test(meta.file_id)) return false
  if (typeof meta.name !== 'string' || !meta.name || meta.name.length > 200) return false
  if (!Number.isFinite(meta.size) || meta.size <= 0 || meta.size > maxBytes) return false
  if (!Number.isFinite(meta.chunks) || meta.chunks !== chunkCountFor(meta.size)) return false
  if (typeof meta.hash !== 'string' || !/^[0-9a-f]{8,128}$/i.test(meta.hash)) return false
  return true
}

export type StickerCacheKind = 'image' | 'audio'

export function stickerCacheKind(meta: FileMsgMeta): StickerCacheKind {
  return isStickerAudioName(meta?.name ?? '') ? 'audio' : 'image'
}

/** Chave estável por conteúdo: nome/extensão não mudam o que está cacheado. */
export function stickerCacheKey(kind: StickerCacheKind, hash: string): string | null {
  const h = String(hash ?? '').toLowerCase()
  if (!/^[0-9a-f]{8,128}$/.test(h)) return null
  return `sticker:v1:${kind}:${h}`
}

export function stickerCacheKeyForMeta(meta: FileMsgMeta): string | null {
  return stickerCacheKey(stickerCacheKind(meta), meta?.hash ?? '')
}

export function expectedStickerChunks(size: number): number {
  return Math.max(1, Math.ceil(size / CHUNK))
}
