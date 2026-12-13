import { invoke as tauriInvoke } from '@tauri-apps/api/core'
import { blake3 } from '@noble/hashes/blake3.js'
import { bytesToBase64, tryBase64ToBytes } from '../shared/base64'
import { isTauriRuntime } from '../shared/runtime'
import { readString, writeJson } from './browserStore'
import { fileSwarm } from './fileSwarm'
import { services } from './index'
import type { FileMsgMeta } from './fileRules'
import {
  STICKER_MAX_AUDIO_BYTES,
  STICKER_MAX_COUNT,
  STICKER_MAX_VIDEO_BYTES,
  checkStickerAudio,
  checkStickerMedia,
  mp4Tracks,
  sanitizeStickerName,
  stickerAudioFileName,
  stickerAudioMime,
  stickerCacheKeyForMeta,
  stickerCacheKind,
  stickerFileMetaValid,
  stickerMaxBytes,
  stickerMediaFileName,
  stickerMediaMime,
} from './stickerRules'

export interface StickerView {
  id: string
  name: string
  image_ext: string
  image_bytes: number
  audio_ext: string
  audio_bytes: number
  animated: boolean
  audio: boolean
  video_audio: boolean
  favorite: boolean
  created_at: number
  source_hash: string
}

export interface StickerBytes {
  image_b64: string
  audio_b64: string
}

export interface StickerSaveInput {
  name: string
  image: Uint8Array
  audio?: Uint8Array | null
  favorite?: boolean
  sourceHash?: string
}

const LS_KEY = 'distorrent:stickers:v1'
const ID_RE = /^[A-Za-z0-9_-]{1,80}$/

function toHex(bytes: Uint8Array): string {
  return Array.from(bytes).map((x) => x.toString(16).padStart(2, '0')).join('')
}

export function stickerSourceHash(image: Uint8Array, audio?: Uint8Array | null): string {
  const h = blake3.create()
  const len = new Uint8Array(8)
  const view = new DataView(len.buffer)
  view.setUint32(0, image.length, true)
  h.update(len)
  h.update(image)
  if (audio && audio.length) {
    view.setUint32(0, audio.length, true)
    h.update(len)
    h.update(audio)
  }
  return toHex(h.digest())
}

export function stickerSourceHashFromMeta(imageHash: string, audioHash?: string): string {
  const a = String(imageHash ?? '').toLowerCase().slice(0, 64)
  const b = String(audioHash ?? '').toLowerCase().slice(0, 64)
  return (b ? `${a}:${b}` : a).slice(0, 128)
}

function validId(id: string): boolean {
  return ID_RE.test(String(id ?? ''))
}

interface BrowserSticker extends Omit<StickerView, 'video_audio'> {
  image_b64: string
  audio_b64: string
  video_audio?: boolean
}

function readBrowserAll(): BrowserSticker[] {
  const raw = readString(LS_KEY)
  if (!raw) return []
  try {
    const parsed = JSON.parse(raw) as unknown
    if (!Array.isArray(parsed)) return []
    return parsed.filter((x): x is BrowserSticker => {
      if (!x || typeof x !== 'object') return false
      const o = x as Record<string, unknown>
      return typeof o.id === 'string' && validId(o.id)
        && typeof o.name === 'string'
        && typeof o.image_ext === 'string'
        && typeof o.image_b64 === 'string'
        && typeof o.created_at === 'number'
    })
  } catch { return [] }
}

function publicView(s: BrowserSticker): StickerView {
  return {
    id: s.id,
    name: s.name,
    image_ext: s.image_ext,
    image_bytes: s.image_bytes,
    audio_ext: s.audio_ext,
    audio_bytes: s.audio_bytes,
    animated: s.animated,
    audio: s.audio,
    video_audio: !!s.video_audio,
    favorite: s.favorite,
    created_at: s.created_at,
    source_hash: s.source_hash,
  }
}

function sortStickers(list: StickerView[]): StickerView[] {
  return [...list].sort((a, b) => {
    if (a.favorite !== b.favorite) return a.favorite ? -1 : 1
    return b.created_at - a.created_at
  })
}

export async function listStickers(): Promise<StickerView[]> {
  if (isTauriRuntime()) {
    try {
      const list = await tauriInvoke<StickerView[]>('sticker_list')
      return sortStickers(Array.isArray(list) ? list : [])
    } catch { return [] }
  }
  return sortStickers(readBrowserAll().map(publicView))
}

export async function readSticker(id: string): Promise<StickerBytes> {
  if (!validId(id)) throw new Error('id de figurinha inválido')
  if (isTauriRuntime()) {
    return await tauriInvoke<StickerBytes>('sticker_read', { id })
  }
  const found = readBrowserAll().find((s) => s.id === id)
  if (!found) throw new Error('figurinha não existe mais')
  return { image_b64: found.image_b64, audio_b64: found.audio_b64 }
}

export async function readStickerBytes(id: string): Promise<{ image: Uint8Array; audio?: Uint8Array }> {
  const data = await readSticker(id)
  const image = tryBase64ToBytes(data.image_b64)
  if (!image || image.length === 0) throw new Error('mídia da figurinha corrompida')
  if (image.length > STICKER_MAX_VIDEO_BYTES) throw new Error('mídia da figurinha acima do limite')
  const audio = data.audio_b64 ? tryBase64ToBytes(data.audio_b64) ?? undefined : undefined
  if (audio && audio.length > STICKER_MAX_AUDIO_BYTES) throw new Error('áudio da figurinha acima do limite')
  return { image, audio: audio && audio.length ? audio : undefined }
}

export async function saveSticker(input: StickerSaveInput): Promise<StickerView> {
  const mediaCheck = checkStickerMedia(input.image)
  if (!mediaCheck.ok || !mediaCheck.ext) throw new Error(mediaCheck.reason ?? 'mídia inválida')
  let audio: Uint8Array | undefined
  let audioExt = ''
  if (input.audio && input.audio.length) {
    const audioCheck = checkStickerAudio(input.audio)
    if (!audioCheck.ok || !audioCheck.ext) throw new Error(audioCheck.reason ?? 'áudio inválido')
    audio = input.audio
    audioExt = audioCheck.ext
  }
  const name = sanitizeStickerName(input.name)
  const sourceHash = (input.sourceHash ?? stickerSourceHash(input.image, audio)).slice(0, 128)
  const videoAudio = mediaCheck.ext === 'mp4' ? !!mp4Tracks(input.image)?.audio : false

  if (isTauriRuntime()) {
    return await tauriInvoke<StickerView>('sticker_save', {
      name,
      imageB64: bytesToBase64(input.image),
      audioB64: audio ? bytesToBase64(audio) : null,
      favorite: !!input.favorite,
      sourceHash,
    })
  }

  const all = readBrowserAll()
  const existing = all.find((s) => s.source_hash && s.source_hash === sourceHash)
  if (existing) {
    if (input.favorite && !existing.favorite) {
      existing.favorite = true
      if (!writeJson(LS_KEY, all)) throw new Error('não foi possível salvar a figurinha no navegador')
    }
    return publicView(existing)
  }
  if (all.length >= STICKER_MAX_COUNT) throw new Error(`limite de ${STICKER_MAX_COUNT} figurinhas — apague alguma antes`)
  const view: BrowserSticker = {
    id: `stk-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    name,
    image_ext: mediaCheck.ext,
    image_bytes: input.image.length,
    audio_ext: audioExt,
    audio_bytes: audio?.length ?? 0,
    animated: !!mediaCheck.animated,
    audio: !!audio,
    video_audio: videoAudio,
    favorite: !!input.favorite,
    created_at: Date.now(),
    source_hash: sourceHash,
    image_b64: bytesToBase64(input.image),
    audio_b64: audio ? bytesToBase64(audio) : '',
  }
  all.push(view)
  if (!writeJson(LS_KEY, all)) throw new Error('armazenamento do navegador cheio — apague figurinhas antigas')
  return publicView(view)
}

export async function deleteSticker(id: string): Promise<void> {
  if (!validId(id)) throw new Error('id de figurinha inválido')
  if (isTauriRuntime()) {
    await tauriInvoke<void>('sticker_delete', { id })
    return
  }
  const all = readBrowserAll().filter((s) => s.id !== id)
  if (!writeJson(LS_KEY, all)) throw new Error('não foi possível apagar a figurinha')
}

export async function favoriteSticker(id: string, favorite: boolean): Promise<void> {
  if (!validId(id)) throw new Error('id de figurinha inválido')
  if (isTauriRuntime()) {
    await tauriInvoke<void>('sticker_favorite', { id, favorite })
    return
  }
  const all = readBrowserAll()
  const found = all.find((s) => s.id === id)
  if (!found) throw new Error('figurinha não existe mais')
  found.favorite = !!favorite
  if (!writeJson(LS_KEY, all)) throw new Error('não foi possível atualizar a figurinha')
}

export async function stickerFiles(view: StickerView): Promise<{ image: File; audio?: File }> {
  const bytes = await readStickerBytes(view.id)
  const image = new File([new Uint8Array(bytes.image)], stickerMediaFileName(view.name, view.image_ext), {
    type: stickerMediaMime(view.image_ext),
  })
  const audio = bytes.audio && view.audio_ext
    ? new File([new Uint8Array(bytes.audio)], stickerAudioFileName(view.name, view.audio_ext), {
        type: stickerAudioMime(view.audio_ext),
      })
    : undefined
  return { image, audio }
}

/** Detecta som no próprio arquivo: metadado salvo não decide o envio. */
export async function stickerEmbeddedAudio(view: StickerView, image: Blob): Promise<boolean> {
  if (view.image_ext !== 'mp4') return false
  try {
    return !!mp4Tracks(new Uint8Array(await image.arrayBuffer()))?.audio
  } catch {
    return false
  }
}

const STICKER_MEMORY_MAX_BYTES = 48 * 1024 * 1024
const STICKER_MEMORY_MAX_ENTRIES = 24
const STICKER_ANNOUNCE_WAIT_MS = 5000
const STICKER_FETCH_TIMEOUT_MS = 20_000

const stickerMemory = new Map<string, { blob: Blob; size: number }>()
let stickerMemoryBytes = 0

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

function stickerHashMatches(bytes: Uint8Array, hash: string): boolean {
  const h = String(hash ?? '').toLowerCase()
  if (!/^[0-9a-f]{8,128}$/.test(h)) return false
  return toHex(blake3(bytes)).slice(0, h.length) === h
}

function rememberStickerBlob(key: string, blob: Blob): void {
  const old = stickerMemory.get(key)
  if (old) stickerMemoryBytes -= old.size
  stickerMemory.delete(key)
  stickerMemory.set(key, { blob, size: blob.size })
  stickerMemoryBytes += blob.size
  while (
    stickerMemory.size > 1
    && (stickerMemory.size > STICKER_MEMORY_MAX_ENTRIES || stickerMemoryBytes > STICKER_MEMORY_MAX_BYTES)
  ) {
    const first = stickerMemory.keys().next().value
    if (first === undefined) break
    const entry = stickerMemory.get(first)
    stickerMemory.delete(first)
    stickerMemoryBytes -= entry?.size ?? 0
  }
}

async function readStickerCache(key: string | null, meta: FileMsgMeta): Promise<Blob | null> {
  if (!key) return null
  const mem = stickerMemory.get(key)
  if (mem) {
    rememberStickerBlob(key, mem.blob)
    return mem.blob
  }
  try {
    const b64 = await services.cacheGet(key)
    if (!b64) return null
    const bytes = tryBase64ToBytes(b64)
    if (!bytes || bytes.length !== meta.size || !stickerHashMatches(bytes, meta.hash)) {
      void services.cacheDelete(key).catch(() => {})
      return null
    }
    const blob = new Blob([new Uint8Array(bytes)])
    rememberStickerBlob(key, blob)
    return blob
  } catch {
    return null
  }
}

async function writeStickerCache(key: string | null, meta: FileMsgMeta, blob: Blob): Promise<void> {
  if (!key) return
  try {
    const bytes = new Uint8Array(await blob.arrayBuffer())
    if (bytes.length !== meta.size || !stickerHashMatches(bytes, meta.hash)) return
    rememberStickerBlob(key, new Blob([new Uint8Array(bytes)]))
    await services.cachePut(key, bytesToBase64(bytes))
  } catch {
    // Cache é melhor-esforço: falha no disco não pode impedir a figurinha.
  }
}

function stickerMetaMaxBytes(meta: FileMsgMeta): number {
  if (stickerCacheKind(meta) === 'audio') return STICKER_MAX_AUDIO_BYTES
  return stickerMaxBytes(String(meta?.name ?? '').split('.').pop() ?? '')
}

/** Traz os bytes da figurinha: cache por hash primeiro, swarm depois. */
export async function loadStickerSwarmBlob(meta: FileMsgMeta, force = false): Promise<Blob> {
  if (!stickerFileMetaValid(meta, stickerMetaMaxBytes(meta))) {
    throw new Error('anúncio de figurinha inválido — recusado')
  }
  const key = stickerCacheKeyForMeta(meta)
  if (!force) {
    const hit = await readStickerCache(key, meta)
    if (hit) return hit
  }

  const sf = fileSwarm.ensureFromMeta(meta)
  if (sf.have.size < sf.chunks && sf.seeders.size === 0) {
    const until = Date.now() + STICKER_ANNOUNCE_WAIT_MS
    while (sf.seeders.size === 0 && Date.now() < until) await sleep(150)
  }
  let recoverError = ''
  if (sf.have.size < sf.chunks && sf.seeders.size === 0 && services.kind === 'native') {
    try {
      await fileSwarm.recover(meta)
    } catch (e) {
      recoverError = String((e as Error)?.message ?? e)
    }
  }
  if (sf.have.size < sf.chunks && sf.seeders.size === 0) {
    throw new Error(recoverError || 'ninguém com esta figurinha está online agora — tente quando o autor voltar')
  }

  if (force) fileSwarm.resetForRetry(meta.file_id)
  if (sf.have.size < sf.chunks) {
    await fileSwarm.fetchOnly(meta.file_id, undefined, STICKER_FETCH_TIMEOUT_MS)
  }
  const blob = await fileSwarm.ensureBlobFor(meta.file_id)
  if (!blob) throw new Error('figurinha incompleta — tente de novo em alguns segundos')
  if (blob.size !== meta.size) throw new Error('figurinha com tamanho divergente — recusada')
  const bytes = new Uint8Array(await blob.arrayBuffer())
  if (!stickerHashMatches(bytes, meta.hash)) {
    fileSwarm.invalidateChunks(meta.file_id)
    throw new Error('figurinha corrompida (hash não confere) — recusada')
  }
  const out = new Blob([new Uint8Array(bytes)])
  void writeStickerCache(key, meta, out)
  return out
}

export async function saveStickerFromBlob(
  name: string,
  image: Blob,
  audio?: Blob | null,
  favorite = false,
  sourceHash?: string,
): Promise<StickerView> {
  const imageBytes = new Uint8Array(await image.arrayBuffer())
  const audioBytes = audio ? new Uint8Array(await audio.arrayBuffer()) : undefined
  return await saveSticker({ name, image: imageBytes, audio: audioBytes, favorite, sourceHash })
}

export function stickerDownloadName(view: StickerView): string {
  return stickerMediaFileName(view.name, view.image_ext)
}

export function stickerByteSize(view: StickerView): number {
  return (view.image_bytes || 0) + (view.audio_bytes || 0)
}
