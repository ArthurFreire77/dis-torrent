// Soundboard: toca local e mistura na track do mic via Web Audio (sem renegociar).
import { checkSoundUpload, playableSeconds, soundSizeError, type SoundMeta } from './soundboardRules'
import { base64ToBytes, bytesToBase64 } from '../shared/base64'

interface SoundSink {
  /** Destino mixado usado pelo relay. */
  destination: MediaStreamAudioDestinationNode | null
  /** Trilha independente de efeitos no WebRTC. */
  effectDestination?: MediaStreamAudioDestinationNode | null
  /** Contexto do sink; nulo quando não há chamada. */
  ctx: AudioContext | null
}

const noopSink: SoundSink = { destination: null, ctx: null }

let sink: SoundSink = noopSink
let buffers = new Map<string, AudioBuffer>()
let bufferedBytes = 0
const MAX_BUFFERED_BYTES = 32 * 1024 * 1024
let localCtx: AudioContext | null = null
let playing: AudioBufferSourceNode | null = null
let playingId: string | null = null

function ac(): AudioContext | null {
  try {
    if (localCtx && localCtx.state !== 'closed') {
      if (localCtx.state === 'suspended') void localCtx.resume().catch(() => {})
      return localCtx
    }
    const AC: typeof AudioContext | undefined =
      (typeof AudioContext !== 'undefined' && AudioContext) ||
      (typeof window !== 'undefined' ? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext : undefined)
    if (!AC) return null
    localCtx = new AC()
    if (localCtx.state === 'suspended') void localCtx.resume().catch(() => {})
    return localCtx
  } catch { return null }
}

async function decode(meta: SoundMeta, bytes: Uint8Array): Promise<AudioBuffer | null> {
  const ctx = ac()
  if (!ctx) return null
  const ab = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer
  try { return await ctx.decodeAudioData(ab) } catch { return null }
}

function cacheDecoded(id: string, buf: AudioBuffer): boolean {
  const previous = buffers.get(id)
  if (previous) bufferedBytes -= previous.length * previous.numberOfChannels * 4
  buffers.delete(id)
  const size = buf.length * buf.numberOfChannels * 4
  while (buffers.size > 0 && bufferedBytes + size > MAX_BUFFERED_BYTES) {
    const oldest = buffers.keys().next().value as string | undefined
    if (!oldest) break
    const old = buffers.get(oldest)
    if (old) bufferedBytes -= old.length * old.numberOfChannels * 4
    buffers.delete(oldest)
  }
  if (size > MAX_BUFFERED_BYTES) return false
  buffers.set(id, buf)
  bufferedBytes += size
  return true
}

export const soundboard = {
  /** Liga o destino de mixagem criado pelo callManager. */
  attach(s: SoundSink): void {
    sink = s
    if (!s.ctx) {
      playing?.stop()
      playing = null
      playingId = null
    }
  },

  detach(): void {
    sink = noopSink
  },

  isLive(): boolean {
    return !!(sink.effectDestination ?? sink.destination)
  },

  clearCache(): void {
    buffers = new Map()
    bufferedBytes = 0
  },

  /**
   * Decodifica e guarda em memória. O primeiro clique de um som decodifica
   * (200–600 ms); pré-carregar os usados troca isso por zero no meio da call.
   */
  async preload(meta: SoundMeta): Promise<boolean> {
    if (buffers.has(meta.id)) return true
    const buf = await decode(meta, await soundRead(meta.id).then(base64ToBytes).catch(() => new Uint8Array(0)))
    if (!buf) return false
    return cacheDecoded(meta.id, buf)
  },

  /** Toca um som; com chamada viva o efeito também vai para os peers. */
  async play(meta: SoundMeta, toPeers = true): Promise<boolean> {
    const ctx = ac()
    if (!ctx) return false
    let buf = buffers.get(meta.id) ?? null
    if (!buf) {
      let bytes: Uint8Array
      try { bytes = base64ToBytes(await soundRead(meta.id)) } catch { return false }
      if (!bytes.length) return false
      buf = await decode(meta, bytes)
      if (!buf) return false
      cacheDecoded(meta.id, buf)
    }
    try {
      playing?.stop()
    } catch {  }
    const src = ctx.createBufferSource()
    src.buffer = buf
    const gain = ctx.createGain()
    gain.gain.value = 0.9
    src.connect(gain)
    gain.connect(ctx.destination)
    const remoteDestinations = [sink.effectDestination, sink.destination]
      .filter((item, index, all): item is MediaStreamAudioDestinationNode => !!item && all.indexOf(item) === index)
    if (toPeers) for (const remoteDestination of remoteDestinations) {
      if (sink.ctx && sink.ctx !== ctx) {
        try {
          const clone = sink.ctx.createBuffer(buf.numberOfChannels, buf.length, buf.sampleRate)
          for (let c = 0; c < buf.numberOfChannels; c++) clone.copyToChannel(buf.getChannelData(c), c)
          const remote = sink.ctx.createBufferSource()
          remote.buffer = clone
          const rg = sink.ctx.createGain()
          rg.gain.value = 0.85
          remote.connect(rg)
          rg.connect(remoteDestination)
          remote.start(0, 0, playableSeconds(meta.seconds))
        } catch {  }
      } else {
        try {
          const remote = ctx.createBufferSource()
          remote.buffer = buf
          const rg = ctx.createGain()
          rg.gain.value = 0.85
          remote.connect(rg)
          rg.connect(remoteDestination)
          remote.start(0, 0, playableSeconds(meta.seconds))
        } catch {  }
      }
    }
    try { src.start(0, 0, playableSeconds(meta.seconds)) } catch { return false }
    playing = src
    playingId = meta.id
    src.onended = () => { if (playing === src) { playing = null; playingId = null } }
    return true
  },

  stop(): void {
    try { playing?.stop() } catch {  }
    playing = null
    playingId = null
  },

  currentId(): string | null {
    return playingId
  },

  /** Converte o arquivo escolhido pelo usuário em metadados + bytes. */
  async prepare(file: Blob & { name?: string }): Promise<{ meta: Omit<SoundMeta, 'id' | 'created_at'>; bytes: Uint8Array }> {
    const sizeError = soundSizeError(file.size)
    if (sizeError) throw new Error(sizeError)
    const bytes = new Uint8Array(await file.arrayBuffer())
    const preliminary = checkSoundUpload({ bytes, name: file.name })
    if (!preliminary.ok) throw new Error(preliminary.reason ?? 'som inválido')
    const decoded = await decodeDuration(bytes)
    if (decoded === null) throw new Error('não foi possível decodificar este áudio — tente WAV, OGG, FLAC, M4A ou MP3 válido')
    const check = checkSoundUpload({ bytes, decodedSeconds: decoded, name: file.name })
    if (!check.ok) throw new Error(check.reason ?? 'som inválido')
    const name = (file.name ?? 'som').replace(/\.[^.]+$/, '').slice(0, 40) || 'som'
    return {
      meta: {
        name,
        ext: check.ext ?? 'wav',
        bytes: bytes.length,
        seconds: check.seconds ?? 0,
        source: 'upload local',
      },
      bytes,
    }
  },
}

let durationCtx: AudioContext | null = null

/** Duração real do arquivo (o header só serve para WAV). */
export async function decodeDuration(bytes: Uint8Array): Promise<number | null> {
  let timer: ReturnType<typeof setTimeout> | null = null
  try {
    const AC: typeof AudioContext | undefined =
      (typeof AudioContext !== 'undefined' && AudioContext) ||
      (typeof window !== 'undefined' ? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext : undefined)
    if (!AC) return null
    durationCtx = durationCtx && durationCtx.state !== 'closed' ? durationCtx : new AC()
    const ab = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer
    const decoding = durationCtx.decodeAudioData(ab)
    const timeout = new Promise<null>((resolve) => {
      timer = setTimeout(() => resolve(null), 12_000)
    })
    const buf = await Promise.race([decoding, timeout])
    return buf?.duration ?? null
  } catch { return null } finally {
    if (timer) clearTimeout(timer)
  }
}

// Ponte com o Tauri; sem `invoke` (navegador) o soundboard fica vazio.
async function invokeSound<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const w = globalThis as { __TAURI_INTERNALS__?: { invoke?: (c: string, a?: unknown) => Promise<unknown> } }
  const inv = w.__TAURI_INTERNALS__?.invoke
  if (!inv) throw new Error('soundboard indisponível neste ambiente')
  return await inv(cmd, args) as T
}

export async function soundList(): Promise<SoundMeta[]> {
  try { return await invokeSound<SoundMeta[]>('sound_list') } catch { return [] }
}

export async function soundRead(id: string): Promise<string> {
  const data = await invokeSound<{ bytes_b64: string }>('sound_read', { id })
  return data.bytes_b64
}

export async function soundSave(
  meta: Omit<SoundMeta, 'id' | 'created_at'>,
  bytes: Uint8Array,
): Promise<SoundMeta> {
  const encoded = bytesToBase64(bytes)
  return await invokeSound<SoundMeta>('sound_save', {
    name: meta.name,
    bytesB64: encoded,
    seconds: meta.seconds,
    source: meta.source,
  })
}

export async function soundDelete(id: string): Promise<void> {
  await invokeSound<void>('sound_delete', { id })
}

export async function soundDownload(url: string): Promise<{ name: string; ext: string; bytes_b64: string; bytes: number }> {
  return await invokeSound('sound_download', { url })
}
