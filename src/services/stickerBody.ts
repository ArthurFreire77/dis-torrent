import { base64ToBytes, bytesToBase64 } from '../shared/base64.ts'
import type { FileMsgMeta } from './fileRules.ts'
import {
  STICKER_MAX_AUDIO_BYTES,
  STICKER_MAX_IMAGE_BYTES,
  STICKER_MAX_NAME_CHARS,
  STICKER_MAX_VIDEO_BYTES,
  isStickerAudioName,
  isStickerMediaName,
  sanitizeStickerName,
  stickerFileMetaValid,
  stickerMediaIsVideo,
} from './stickerRules.ts'

export const STICKER_MARKER = '__DISTORRENT_STICKER__'
export const STICKER_PREFIX = '[figurinha] '
export const STICKER_LABEL = 'Figurinha'

export interface StickerMsgMeta {
  v: 1
  name: string
  animated: boolean
  image: FileMsgMeta
  audio?: FileMsgMeta
  sound: boolean
}

const MAX_TOKEN_CHARS = 4096

export function encodeStickerBody(meta: StickerMsgMeta): string {
  const payload = {
    v: 1,
    name: sanitizeStickerName(meta.name),
    animated: !!meta.animated,
    image: {
      file_id: meta.image.file_id,
      name: meta.image.name,
      size: meta.image.size,
      chunks: meta.image.chunks,
      hash: meta.image.hash,
    },
    ...(meta.audio ? {
      audio: {
        file_id: meta.audio.file_id,
        name: meta.audio.name,
        size: meta.audio.size,
        chunks: meta.audio.chunks,
        hash: meta.audio.hash,
      },
    } : {}),
    sound: !!meta.sound,
  }
  return `${STICKER_PREFIX}${payload.name} ${STICKER_MARKER}:${bytesToBase64(new TextEncoder().encode(JSON.stringify(payload)))}`
}

export function isStickerBody(body: string): boolean {
  return typeof body === 'string' && body.indexOf(STICKER_MARKER + ':') >= 0
}

export function isVideoSticker(meta: StickerMsgMeta): boolean {
  return stickerMediaIsVideo(meta.image.name.split('.').pop() ?? '')
}

function parseFileMeta(raw: unknown, media: boolean): FileMsgMeta | null {
  if (!raw || typeof raw !== 'object') return null
  const o = raw as Record<string, unknown>
  const meta: FileMsgMeta = {
    file_id: typeof o.file_id === 'string' ? o.file_id : '',
    name: typeof o.name === 'string' ? o.name : '',
    size: typeof o.size === 'number' ? o.size : NaN,
    chunks: typeof o.chunks === 'number' ? o.chunks : NaN,
    hash: typeof o.hash === 'string' ? o.hash : '',
  }
  const video = stickerMediaIsVideo(meta.name.split('.').pop() ?? '')
  const max = media
    ? (video ? STICKER_MAX_VIDEO_BYTES : STICKER_MAX_IMAGE_BYTES)
    : STICKER_MAX_AUDIO_BYTES
  if (!stickerFileMetaValid(meta, max)) return null
  if (media ? !isStickerMediaName(meta.name) : !isStickerAudioName(meta.name)) return null
  return meta
}

export function parseStickerBody(body: string): StickerMsgMeta | null {
  if (!isStickerBody(body)) return null
  const at = body.indexOf(STICKER_MARKER + ':')
  const token = body.slice(at + STICKER_MARKER.length + 1).split(/\s/)[0] ?? ''
  if (!token || token.length > MAX_TOKEN_CHARS) return null
  let parsed: unknown
  try {
    parsed = JSON.parse(new TextDecoder().decode(base64ToBytes(token)))
  } catch { return null }
  if (!parsed || typeof parsed !== 'object') return null
  const o = parsed as Record<string, unknown>
  if (o.v !== 1) return null
  const image = parseFileMeta(o.image, true)
  if (!image) return null
  const audio = parseFileMeta(o.audio, false)
  const name = sanitizeStickerName(typeof o.name === 'string' ? o.name : 'figurinha')
  return {
    v: 1,
    name: name.slice(0, STICKER_MAX_NAME_CHARS),
    animated: o.animated === true,
    image,
    ...(audio ? { audio } : {}),
    sound: o.sound === true,
  }
}

export function stickerFileMetas(meta: StickerMsgMeta): FileMsgMeta[] {
  return meta.audio ? [meta.image, meta.audio] : [meta.image]
}

export function stickerBodyLabel(body: string): string | null {
  return isStickerBody(body) ? STICKER_LABEL : null
}
