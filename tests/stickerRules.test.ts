import assert from 'node:assert/strict'
import { describe, test } from 'node:test'
import {
  STICKER_MAX_AUDIO_BYTES,
  STICKER_MAX_IMAGE_BYTES,
  STICKER_MAX_VIDEO_BYTES,
  checkStickerAudio,
  checkStickerMedia,
  mp4Tracks,
  sanitizeStickerName,
  sniffStickerMediaExt,
  stickerCacheKey,
  stickerCacheKeyForMeta,
  stickerCacheKind,
  stickerMediaFileName,
  stickerIsAnimated,
  stickerSlug,
} from '../src/services/stickerRules.ts'
import {
  STICKER_MARKER,
  STICKER_PREFIX,
  encodeStickerBody,
  isStickerBody,
  parseStickerBody,
  stickerFileMetas,
} from '../src/services/stickerBody.ts'

const PNG = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a,
  0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
])
const GIF = new Uint8Array([
  0x47, 0x49, 0x46, 0x38, 0x39, 0x61,
  0x01, 0x00, 0x01, 0x00, 0x00, 0x00,
  0x3b,
])
const JPG = new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 0, 0, 0, 0, 0, 0, 0, 0])
const WEBP = new Uint8Array([
  0x52, 0x49, 0x46, 0x46, 0x10, 0x00, 0x00, 0x00,
  0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4c,
])
const WEBP_ANIM = new Uint8Array([
  0x52, 0x49, 0x46, 0x46, 0x20, 0x00, 0x00, 0x00,
  0x57, 0x45, 0x42, 0x50,
  0x41, 0x4e, 0x49, 0x4d, 0x00, 0x00, 0x00, 0x00,
])
const MP3 = new Uint8Array([0x49, 0x44, 0x33, 0x03, 0, 0, 0, 0, 0, 0, 0, 0])
const WAV = new Uint8Array([
  0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0x00, 0x00,
  0x57, 0x41, 0x56, 0x45,
])
const EXE = new Uint8Array([0x4d, 0x5a, 0x90, 0x00, 0x03, 0, 0, 0, 0x04, 0, 0, 0])

function concat(...parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0))
  let at = 0
  for (const p of parts) { out.set(p, at); at += p.length }
  return out
}

function box(kind: string, payload: Uint8Array): Uint8Array {
  const out = new Uint8Array(8 + payload.length)
  out[0] = (out.length >>> 24) & 0xff
  out[1] = (out.length >>> 16) & 0xff
  out[2] = (out.length >>> 8) & 0xff
  out[3] = out.length & 0xff
  for (let i = 0; i < 4; i++) out[4 + i] = kind.charCodeAt(i)
  out.set(payload, 8)
  return out
}

function mp4With(handler: 'vide' | 'soun'): Uint8Array {
  const hdlrPayload = new Uint8Array(24)
  for (let i = 0; i < 4; i++) hdlrPayload[8 + i] = handler.charCodeAt(i)
  const hdlr = box('hdlr', hdlrPayload)
  const mdia = box('mdia', hdlr)
  const trak = box('trak', mdia)
  const moov = box('moov', trak)
  const ftyp = box('ftyp', new TextEncoder().encode('isomisom'))
  return concat(ftyp, moov)
}

const MP4_VIDEO = mp4With('vide')
const MP4_AUDIO = mp4With('soun')

function hdlrBox(handler: string): Uint8Array {
  const payload = new Uint8Array(24)
  for (let i = 0; i < 4; i++) payload[8 + i] = handler.charCodeAt(i)
  return box('hdlr', payload)
}

function trackBox(handler: string): Uint8Array {
  return box('trak', box('mdia', hdlrBox(handler)))
}

function mp4WithTracks(handlers: string[]): Uint8Array {
  return concat(
    box('ftyp', new TextEncoder().encode('isomisom')),
    box('moov', concat(...handlers.map((h) => trackBox(h)))),
  )
}

function mediaMeta(name = 'gatinho.png', size = 1000) {
  return {
    file_id: 'file-img-1',
    name,
    size,
    chunks: Math.max(1, Math.ceil(size / (256 * 1024))),
    hash: 'a'.repeat(64),
  }
}

function audioMeta(size = 900) {
  return {
    file_id: 'file-aud-1',
    name: 'gatinho-audio.mp3',
    size,
    chunks: Math.max(1, Math.ceil(size / (256 * 1024))),
    hash: 'b'.repeat(64),
  }
}

describe('figurinhas: magic bytes', () => {
  test('reconhece PNG, JPG, GIF, WebP e MP4 com vídeo', () => {
    assert.equal(sniffStickerMediaExt(PNG), 'png')
    assert.equal(sniffStickerMediaExt(JPG), 'jpg')
    assert.equal(sniffStickerMediaExt(GIF), 'gif')
    assert.equal(sniffStickerMediaExt(WEBP), 'webp')
    assert.equal(sniffStickerMediaExt(MP4_VIDEO), 'mp4')
  })

  test('MP4 só com áudio e executável renomeado não passam', () => {
    assert.equal(sniffStickerMediaExt(MP4_AUDIO), null)
    assert.equal(mp4Tracks(MP4_AUDIO)?.audio, true)
    assert.equal(sniffStickerMediaExt(EXE), null)
    assert.equal(sniffStickerMediaExt(new Uint8Array()), null)
    assert.equal(checkStickerMedia(EXE).ok, false)
    assert.equal(checkStickerMedia(new Uint8Array()).ok, false)
  })

  test('MP4 com vídeo e áudio detecta as duas faixas, com moov antes ou depois do mdat', () => {
    const comSom = mp4WithTracks(['vide', 'soun'])
    assert.deepEqual(mp4Tracks(comSom), { video: true, audio: true })
    assert.equal(checkStickerMedia(comSom).ok, true)

    const moovNoFim = concat(
      box('ftyp', new TextEncoder().encode('isomisom')),
      box('mdat', new Uint8Array(32)),
      box('moov', concat(trackBox('vide'), trackBox('soun'))),
    )
    assert.deepEqual(mp4Tracks(moovNoFim), { video: true, audio: true })
    assert.deepEqual(mp4Tracks(mp4WithTracks(['vide'])), { video: true, audio: false })
  })

  test('limita imagem, vídeo e áudio ao tamanho máximo', () => {
    const bigImage = new Uint8Array(STICKER_MAX_IMAGE_BYTES + 1)
    bigImage.set(PNG.subarray(0, 16))
    assert.equal(checkStickerMedia(bigImage).ok, false)

    const bigVideo = new Uint8Array(STICKER_MAX_VIDEO_BYTES + 1)
    bigVideo.set(MP4_VIDEO)
    assert.equal(checkStickerMedia(bigVideo).ok, false)

    const bigAudio = new Uint8Array(STICKER_MAX_AUDIO_BYTES + 1)
    bigAudio.set(MP3.subarray(0, 12))
    assert.equal(checkStickerAudio(bigAudio).ok, false)
  })

  test('detecta animação em GIF, WebP com ANIM e MP4', () => {
    assert.equal(stickerIsAnimated(GIF, 'gif'), true)
    assert.equal(stickerIsAnimated(WEBP, 'webp'), false)
    assert.equal(stickerIsAnimated(WEBP_ANIM, 'webp'), true)
    assert.equal(stickerIsAnimated(MP4_VIDEO, 'mp4'), true)
    assert.equal(stickerIsAnimated(PNG, 'png'), false)
  })

  test('áudio só passa com assinatura conhecida', () => {
    assert.equal(checkStickerAudio(MP3).ext, 'mp3')
    assert.equal(checkStickerAudio(WAV).ext, 'wav')
    assert.equal(checkStickerAudio(EXE).ok, false)
  })
})

describe('figurinhas: nomes', () => {
  test('remove caminho, extensão e caracteres de controle', () => {
    assert.equal(sanitizeStickerName('C:\\fotos\\gato.png'), 'gato')
    assert.equal(sanitizeStickerName('/tmp/coelho.gif'), 'coelho')
    assert.equal(sanitizeStickerName('\u0000\u0001'), 'figurinha')
    assert.equal(sanitizeStickerName('x'.repeat(80)).length, 40)
  })

  test('slug seguro e nomes sem colisão de áudio', () => {
    assert.equal(stickerSlug('Gato Dançando!'), 'gato-dan-ando')
    assert.equal(stickerMediaFileName('Gato Dançando!', 'gif'), 'gato-dan-ando.gif')
    assert.equal(stickerMediaFileName('Gato Dançando!', 'mp4'), 'gato-dan-ando.mp4')
  })
})

describe('figurinhas: contrato da mensagem', () => {
  test('prefixo não usa emoji', () => {
    const body = encodeStickerBody({
      v: 1,
      name: 'gatinho',
      animated: false,
      image: mediaMeta(),
      sound: false,
    })
    assert.equal(body.startsWith(STICKER_PREFIX), true)
    assert.equal(/[\u{1F000}-\u{1FAFF}]/u.test(STICKER_PREFIX), false)
  })

  test('ida e volta preserva imagem, áudio e som', () => {
    const body = encodeStickerBody({
      v: 1,
      name: 'gatinho',
      animated: true,
      image: mediaMeta(),
      audio: audioMeta(),
      sound: true,
    })
    assert.equal(isStickerBody(body), true)
    assert.equal(body.includes(STICKER_MARKER), true)
    const parsed = parseStickerBody(body)
    assert.ok(parsed)
    assert.equal(parsed.name, 'gatinho')
    assert.equal(parsed.animated, true)
    assert.equal(parsed.image.file_id, 'file-img-1')
    assert.equal(parsed.image.size, 1000)
    assert.equal(parsed.audio?.file_id, 'file-aud-1')
    assert.equal(parsed.sound, true)
    assert.equal(stickerFileMetas(parsed).length, 2)
  })

  test('MP4 carrega som embutido sem arquivo de áudio separado', () => {
    const size = 6 * 1024 * 1024
    const body = encodeStickerBody({
      v: 1,
      name: 'video',
      animated: true,
      image: mediaMeta('video.mp4', size),
      sound: true,
    })
    const parsed = parseStickerBody(body)
    assert.ok(parsed)
    assert.equal(parsed.image.name, 'video.mp4')
    assert.equal(parsed.audio, undefined)
    assert.equal(parsed.sound, true)
    assert.equal(stickerFileMetas(parsed).length, 1)
  })

  test('figurinha sem áudio não inventa som', () => {
    const body = encodeStickerBody({
      v: 1,
      name: 'estática',
      animated: false,
      image: mediaMeta(),
      sound: false,
    })
    const parsed = parseStickerBody(body)
    assert.ok(parsed)
    assert.equal(parsed.audio, undefined)
    assert.equal(parsed.sound, false)
    assert.equal(stickerFileMetas(parsed).length, 1)
  })

  test('recusa corpo sem marcador, token corrompido e executável disfarçado', () => {
    assert.equal(parseStickerBody('olá'), null)
    assert.equal(isStickerBody('olá'), false)
    assert.equal(parseStickerBody(`${STICKER_PREFIX}x ${STICKER_MARKER}:%%%%`), null)

    const fake = encodeStickerBody({
      v: 1,
      name: 'maliciosa',
      animated: false,
      image: { ...mediaMeta(), name: 'maliciosa.exe' },
      sound: false,
    })
    assert.equal(parseStickerBody(fake), null)
  })

  test('recusa metadados acima do limite ou com chunks divergentes', () => {
    const oversized = encodeStickerBody({
      v: 1,
      name: 'grande',
      animated: false,
      image: mediaMeta('grande.png', STICKER_MAX_IMAGE_BYTES + 1),
      sound: false,
    })
    assert.equal(parseStickerBody(oversized), null)

    const bigVideo = encodeStickerBody({
      v: 1,
      name: 'video-grande',
      animated: true,
      image: mediaMeta('video.mp4', STICKER_MAX_VIDEO_BYTES + 1),
      sound: false,
    })
    assert.equal(parseStickerBody(bigVideo), null)

    const badChunks = encodeStickerBody({
      v: 1,
      name: 'errada',
      animated: false,
      image: { ...mediaMeta(), chunks: 99 },
      sound: false,
    })
    assert.equal(parseStickerBody(badChunks), null)
  })

  test('chave de cache usa hash por conteúdo e separa imagem de áudio', () => {
    const img = mediaMeta('gatinho.png')
    const aud = audioMeta()
    assert.equal(stickerCacheKind(img), 'image')
    assert.equal(stickerCacheKind(aud), 'audio')
    assert.equal(stickerCacheKeyForMeta(img), `sticker:v1:image:${img.hash}`)
    assert.notEqual(stickerCacheKeyForMeta(img), stickerCacheKeyForMeta(aud))
    assert.equal(stickerCacheKey('image', 'a'.repeat(64)), `sticker:v1:image:${'a'.repeat(64)}`)
  })

  test('hash inválido não gera chave de cache', () => {
    assert.equal(stickerCacheKey('image', ''), null)
    assert.equal(stickerCacheKey('image', 'xyz'), null)
    assert.equal(stickerCacheKey('image', 'a'.repeat(129)), null)
    assert.equal(stickerCacheKey('image', 'a'.repeat(128)), `sticker:v1:image:${'a'.repeat(128)}`)
  })
})
