import { blake3 } from '@noble/hashes/blake3.js'
import { services } from './index'
import type { EngineEvent } from './models'
import { callManager } from './callManager'
import { base64ToBytes, bytesToBase64 } from '../shared/base64'
import { soundRead, soundSave, soundboard } from './soundboard'
import { checkSoundUpload, type SoundMeta } from './soundboardRules'
import {
  expectedSoundShareChunkSize,
  parseSoundShareOffer,
  SOUND_SHARE_CHUNK_BYTES,
  SOUND_SHARE_MAX_PENDING,
  SOUND_SHARE_TTL_MS,
  type SoundShareWireOffer,
} from './soundShareRules'

export type SoundShareStatus = 'pending' | 'sending' | 'sent' | 'declined' | 'receiving' | 'validating' | 'saved' | 'failed'

export interface SoundShareIncomingView {
  offer: SoundShareWireOffer
  fromFp: string
  status: SoundShareStatus
  received: number
  error?: string
  savedName?: string
}

export interface SoundShareOutgoingView {
  offer: SoundShareWireOffer
  targetFp: string
  status: SoundShareStatus
  error?: string
}

interface IncomingInternal extends SoundShareIncomingView {
  updatedAt: number
  chunks: Map<number, Uint8Array>
}

interface OutgoingInternal extends SoundShareOutgoingView {
  bytes?: Uint8Array
  updatedAt: number
}

const incoming = new Map<string, IncomingInternal>()
const outgoing = new Map<string, OutgoingInternal>()
const listeners = new Set<() => void>()

function emit(): void {
  for (const listener of listeners) {
    try { listener() } catch {  }
  }
}

function prune(): void {
  const limit = Date.now() - SOUND_SHARE_TTL_MS
  for (const [id, item] of incoming) {
    if (item.updatedAt < limit) incoming.delete(id)
  }
  for (const item of outgoing.values()) {
    if (item.status === 'pending' && item.updatedAt < limit) {
      item.status = 'failed'
      item.error = 'a oferta expirou'
      item.bytes = undefined
    }
  }
}

function currentCall(callId: string, fromFp: string) {
  const current = callManager.activeCallInfo()
  if (!current || current.callId !== callId || fromFp === current.myFp) return null
  if (!current.participantFps.includes(fromFp)) return null
  return current
}

function hashHex(bytes: Uint8Array): string {
  return Array.from(blake3(bytes)).map(x => x.toString(16).padStart(2, '0')).join('')
}

function transferId(): string {
  try {
    const bytes = new Uint8Array(16)
    crypto.getRandomValues(bytes)
    return Array.from(bytes).map(x => x.toString(16).padStart(2, '0')).join('')
  } catch {
    return `snd-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 18)}`
  }
}

async function handleOffer(ev: Extract<EngineEvent, { type: 'sound_share_offer' }>): Promise<void> {
  const offer = parseSoundShareOffer(ev)
  if (!offer || !currentCall(offer.call_id, ev.from_fp)) return
  prune()
  if (incoming.has(offer.transfer_id) || outgoing.has(offer.transfer_id)) return
  const active = [...incoming.values()].filter(x => x.status === 'pending' || x.status === 'receiving' || x.status === 'validating')
  if (active.length >= SOUND_SHARE_MAX_PENDING) return
  incoming.set(offer.transfer_id, {
    offer,
    fromFp: ev.from_fp,
    status: 'pending',
    received: 0,
    updatedAt: Date.now(),
    chunks: new Map(),
  })
  emit()
}

function handleResponse(ev: Extract<EngineEvent, { type: 'sound_share_response' }>): void {
  const item = outgoing.get(ev.transfer_id)
  if (!item || item.status !== 'pending') return
  if (!currentCall(ev.call_id, ev.from_fp) || item.targetFp !== ev.from_fp || item.offer.call_id !== ev.call_id) return
  if (!ev.accepted) {
    item.status = 'declined'
    item.bytes = undefined
    emit()
    return
  }
  item.status = 'sending'
  emit()
  void sendChunks(item)
}

async function sendChunks(item: OutgoingInternal): Promise<void> {
  try {
    const bytes = item.bytes
    if (!bytes) throw new Error('o som não está mais disponível')
    for (let index = 0; index < item.offer.chunks; index++) {
      if (item.status !== 'sending') return
      const start = index * SOUND_SHARE_CHUNK_BYTES
      const data = bytes.slice(start, start + SOUND_SHARE_CHUNK_BYTES)
      if (data.length !== expectedSoundShareChunkSize(bytes.length, index)) throw new Error('bloco local inconsistente')
      await services.soundShareChunk(
        item.targetFp,
        item.offer.call_id,
        item.offer.transfer_id,
        index,
        bytesToBase64(data),
      )
    }
    item.status = 'sent'
    item.bytes = undefined
  } catch (e) {
    item.status = 'failed'
    item.error = String((e as Error)?.message ?? e)
    item.bytes = undefined
  }
  emit()
}

async function handleChunk(ev: Extract<EngineEvent, { type: 'sound_share_chunk' }>): Promise<void> {
  const item = incoming.get(ev.transfer_id)
  if (!item || item.status !== 'receiving') return
  if (!currentCall(ev.call_id, item.fromFp) || ev.from_fp !== item.fromFp || item.offer.call_id !== ev.call_id) return
  if (!Number.isInteger(ev.index) || ev.index < 0 || ev.index >= item.offer.chunks || item.chunks.has(ev.index)) return
  let bytes: Uint8Array
  try { bytes = base64ToBytes(ev.data_b64) } catch { return }
  if (bytes.length !== expectedSoundShareChunkSize(item.offer.size, ev.index)) return
  item.chunks.set(ev.index, bytes)
  item.received = item.chunks.size
  item.updatedAt = Date.now()
  emit()
  if (item.received === item.offer.chunks) await finishIncoming(item)
}

async function finishIncoming(item: IncomingInternal): Promise<void> {
  item.status = 'validating'
  emit()
  try {
    if (!currentCall(item.offer.call_id, item.fromFp)) throw new Error('a chamada terminou antes da conclusão')
    const bytes = new Uint8Array(item.offer.size)
    for (let index = 0; index < item.offer.chunks; index++) {
      const chunk = item.chunks.get(index)
      if (!chunk) throw new Error('o áudio chegou incompleto')
      bytes.set(chunk, index * SOUND_SHARE_CHUNK_BYTES)
    }
    if (hashHex(bytes) !== item.offer.hash) throw new Error('o áudio não confere com o hash da oferta')
    const initial = checkSoundUpload({ bytes })
    if (!initial.ok) throw new Error(initial.reason ?? 'áudio inválido')
    const file = new File([bytes as unknown as BlobPart], `${item.offer.name}.${item.offer.ext}`)
    const prepared = await soundboard.prepare(file)
    const saved = await soundSave({
      ...prepared.meta,
      source: `recebido de ${item.fromFp.slice(0, 8)}`,
    }, bytes)
    item.status = 'saved'
    item.savedName = saved.name
    item.chunks.clear()
  } catch (e) {
    item.status = 'failed'
    item.error = String((e as Error)?.message ?? e)
    item.chunks.clear()
  }
  item.updatedAt = Date.now()
  emit()
}

async function handleEvent(ev: EngineEvent): Promise<void> {
  const target = (ev as { target_fp?: string }).target_fp
  const me = callManager.activeCallInfo()?.myFp
  if (target && me && target !== me) return
  if (ev.type === 'sound_share_offer') await handleOffer(ev)
  else if (ev.type === 'sound_share_response') handleResponse(ev)
  else if (ev.type === 'sound_share_chunk') await handleChunk(ev)
}

services.subscribe((ev) => { void handleEvent(ev).catch(() => {}) })

export const soundShare = {
  subscribe(listener: () => void): () => void {
    listeners.add(listener)
    return () => listeners.delete(listener)
  },

  incoming(): SoundShareIncomingView[] {
    prune()
    return [...incoming.values()].map(({ chunks: _chunks, updatedAt: _updatedAt, ...item }) => ({ ...item }))
  },

  outgoing(): SoundShareOutgoingView[] {
    prune()
    return [...outgoing.values()].map(({ bytes: _bytes, updatedAt: _updatedAt, ...item }) => ({ ...item }))
  },

  async send(meta: SoundMeta, targetFp: string): Promise<string> {
    const current = callManager.activeCallInfo()
    if (!current) throw new Error('entre na chamada para compartilhar um efeito')
    if (!targetFp || targetFp === current.myFp || !current.participantFps.includes(targetFp)) {
      throw new Error('escolha uma pessoa que está nesta chamada')
    }
    const bytes = base64ToBytes(await soundRead(meta.id))
    const initial = checkSoundUpload({ bytes })
    if (!initial.ok) throw new Error(initial.reason ?? 'áudio inválido')
    const offer = parseSoundShareOffer({
      call_id: current.callId,
      transfer_id: transferId(),
      name: meta.name,
      ext: initial.ext,
      size: bytes.length,
      seconds: Math.max(0, meta.seconds || 0),
      hash: hashHex(bytes),
      chunks: Math.ceil(bytes.length / SOUND_SHARE_CHUNK_BYTES),
    })
    if (!offer) throw new Error('não foi possível preparar a oferta deste efeito')
    if (outgoing.size >= 16) {
      const terminal = [...outgoing.entries()].find(([, item]) => item.status !== 'pending' && item.status !== 'sending')
      if (terminal) outgoing.delete(terminal[0])
      else throw new Error('há muitas transferências aguardando aceite')
    }
    const item: OutgoingInternal = { offer, targetFp, status: 'pending', bytes, updatedAt: Date.now() }
    outgoing.set(offer.transfer_id, item)
    emit()
    try {
      await services.soundShareOffer(targetFp, {
        callId: offer.call_id,
        transferId: offer.transfer_id,
        name: offer.name,
        ext: offer.ext,
        size: offer.size,
        seconds: offer.seconds,
        hash: offer.hash,
        chunks: offer.chunks,
      })
    } catch (e) {
      item.status = 'failed'
      item.error = String((e as Error)?.message ?? e)
      item.bytes = undefined
      emit()
      throw e
    }
    return offer.transfer_id
  },

  async accept(id: string): Promise<void> {
    const item = incoming.get(id)
    if (!item || item.status !== 'pending') return
    if (!currentCall(item.offer.call_id, item.fromFp)) throw new Error('esta oferta não pertence mais à chamada atual')
    item.status = 'receiving'
    item.updatedAt = Date.now()
    emit()
    try {
      await services.soundShareRespond(item.fromFp, item.offer.call_id, id, true)
    } catch (e) {
      item.status = 'pending'
      emit()
      throw e
    }
  },

  async decline(id: string): Promise<void> {
    const item = incoming.get(id)
    if (!item || item.status !== 'pending') return
    await services.soundShareRespond(item.fromFp, item.offer.call_id, id, false)
    incoming.delete(id)
    emit()
  },
}
