import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { Icon, Icons } from '../../shared/icons'
import { formatFileSize } from '../../shared/bytes'
import { isVideoSticker, type StickerMsgMeta } from '../../services/stickerBody'
import { mp4Tracks, stickerMediaMime } from '../../services/stickerRules'
import {
  favoriteSticker,
  loadStickerSwarmBlob,
  saveStickerFromBlob,
  stickerSourceHashFromMeta,
  type StickerView,
} from '../../services/stickers'

export interface StickerPalette {
  text: string
  heading: string
  muted: string
  accent: string
  input: string
  border: string
  main: string
  green: string
  red: string
  yellow: string
}

export function StickerCard({
  meta,
  imageUrl,
  palette: pal,
  mine,
  onToast,
}: {
  meta: StickerMsgMeta
  imageUrl?: string
  palette: StickerPalette
  mine?: boolean
  onToast?: (message: string) => void
}) {
  const [localUrl, setLocalUrl] = useState('')
  const [visible, setVisible] = useState(false)
  const [loadAttempt, setLoadAttempt] = useState(0)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [audioUrl, setAudioUrl] = useState('')
  const [audioBusy, setAudioBusy] = useState(false)
  const [audioError, setAudioError] = useState<string | null>(null)
  const [embeddedAudio, setEmbeddedAudio] = useState(false)
  const [playing, setPlaying] = useState(false)
  const [wantPlay, setWantPlay] = useState(false)
  const [saved, setSaved] = useState<StickerView | null>(null)
  const [busy, setBusy] = useState<'save' | 'fav' | null>(null)
  const audioRef = useRef<HTMLAudioElement | null>(null)
  const videoRef = useRef<HTMLVideoElement | null>(null)
  const urlRef = useRef('')
  const audioUrlRef = useRef('')
  const boxRef = useRef<HTMLDivElement | null>(null)

  const video = isVideoSticker(meta)
  const shownUrl = imageUrl || localUrl

  // Carrega sozinho ao ficar visível; o download continua sob demanda do swarm.
  useEffect(() => {
    const el = boxRef.current
    if (!el || typeof IntersectionObserver === 'undefined') { setVisible(true); return }
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        setVisible(true)
        observer.disconnect()
      }
    }, { rootMargin: '200px' })
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  useEffect(() => {
    if (imageUrl || urlRef.current || !visible) return
    let alive = true
    setLoading(true)
    setError(null)
    void loadStickerSwarmBlob(meta.image, loadAttempt > 0)
      .then((blob) => {
        if (!alive) return
        const ext = meta.image.name.split('.').pop() ?? ''
        const typed = new Blob([blob], { type: stickerMediaMime(ext) })
        const url = URL.createObjectURL(typed)
        urlRef.current = url
        setLocalUrl(url)
      })
      .catch((e: unknown) => { if (alive) setError(String((e as Error)?.message ?? e)) })
      .finally(() => { if (alive) setLoading(false) })
    return () => {
      alive = false
      if (urlRef.current) {
        URL.revokeObjectURL(urlRef.current)
        urlRef.current = ''
      }
    }
  }, [imageUrl, meta.image.file_id, meta.image.name, visible, loadAttempt])

  useEffect(() => () => {
    try { audioRef.current?.pause() } catch { }
    try { videoRef.current?.pause() } catch { }
    if (audioUrlRef.current) {
      URL.revokeObjectURL(audioUrlRef.current)
      audioUrlRef.current = ''
    }
  }, [])

  // Anúncio antigo pode não declarar som: o MP4 real decide, só após carregar.
  useEffect(() => {
    if (!video || meta.sound) {
      setEmbeddedAudio(false)
      return
    }
    const source = imageUrl || localUrl
    if (!source) return
    let alive = true
    const load = async () => {
      const blob = await (await fetch(source)).blob()
      if (!alive) return
      const bytes = new Uint8Array(await blob.arrayBuffer())
      if (alive && mp4Tracks(bytes)?.audio) setEmbeddedAudio(true)
    }
    void load().catch(() => {  })
    return () => { alive = false }
  }, [video, meta.sound, imageUrl, localUrl])

  useEffect(() => {
    if (!wantPlay || !audioUrl) return
    const el = audioRef.current
    if (!el) return
    setWantPlay(false)
    void el.play().then(() => setPlaying(true)).catch((e: unknown) => {
      setAudioError(String((e as Error)?.message ?? e) || 'o navegador bloqueou o áudio')
    })
  }, [audioUrl, wantPlay])

  async function toggleAudio() {
    if (video) {
      const el = videoRef.current
      if (!el) return
      if (playing) {
        el.muted = true
        setPlaying(false)
        return
      }
      try {
        el.muted = false
        await el.play()
        setPlaying(true)
        setAudioError(null)
      } catch (e: unknown) {
        setAudioError(String((e as Error)?.message ?? e))
      }
      return
    }
    if (playing) {
      audioRef.current?.pause()
      setPlaying(false)
      return
    }
    if (audioUrl) {
      try {
        await audioRef.current?.play()
        setPlaying(true)
      } catch (e: unknown) {
        setAudioError(String((e as Error)?.message ?? e))
      }
      return
    }
    if (!meta.audio) return
    setAudioBusy(true)
    setAudioError(null)
    try {
      const blob = await loadStickerSwarmBlob(meta.audio, !!audioError)
      const url = URL.createObjectURL(blob)
      audioUrlRef.current = url
      setAudioUrl(url)
      setWantPlay(true)
    } catch (e: unknown) {
      setAudioError(String((e as Error)?.message ?? e))
    } finally {
      setAudioBusy(false)
    }
  }

  async function save(favorite: boolean) {
    if (busy) return
    setBusy(favorite ? 'fav' : 'save')
    try {
      if (saved) {
        await favoriteSticker(saved.id, favorite)
        setSaved({ ...saved, favorite })
        onToast?.(favorite ? 'figurinha favoritada' : 'figurinha removida das favoritas')
        return
      }
      const image = await loadStickerSwarmBlob(meta.image)
      const audio = meta.sound && meta.audio ? await loadStickerSwarmBlob(meta.audio) : null
      const view = await saveStickerFromBlob(
        meta.name,
        image,
        audio,
        favorite,
        stickerSourceHashFromMeta(meta.image.hash, meta.audio?.hash),
      )
      setSaved(view)
      onToast?.(favorite ? 'figurinha salva nas favoritas' : 'figurinha salva')
    } catch (e: unknown) {
      onToast?.(String((e as Error)?.message ?? e))
    } finally {
      setBusy(null)
    }
  }

  const favorite = !!saved?.favorite
  const hasAudio = (!!meta.sound || embeddedAudio) && (!!meta.audio || video)
  const audioLabel = audioBusy
    ? 'carregando áudio…'
    : playing
      ? 'desligar áudio'
      : audioUrl
        ? 'tocar áudio'
        : 'ativar áudio'

  return (
    <div style={{ marginTop: 6, display: 'inline-flex', flexDirection: 'column', gap: 5, maxWidth: 220 }}>
      <div ref={boxRef} style={{ position: 'relative', width: 180, maxWidth: '100%', minHeight: 100 }}>
        {shownUrl ? (
          video ? (
            <video
              ref={videoRef}
              src={shownUrl}
              muted={!playing}
              autoPlay
              loop
              playsInline
              title={meta.name}
              style={{ width: 180, maxWidth: '100%', maxHeight: 180, objectFit: 'contain', borderRadius: 10, display: 'block', background: 'rgba(0,0,0,.16)' }}
            />
          ) : (
            <img
              src={shownUrl}
              alt={meta.name}
              className={playing ? 'sticker-bounce' : undefined}
              style={{ width: 180, maxWidth: '100%', maxHeight: 180, objectFit: 'contain', borderRadius: 10, display: 'block', background: 'rgba(0,0,0,.16)' }}
            />
          )
        ) : !visible && !error ? (
          <div style={{
            width: 180, height: 100, borderRadius: 10, background: pal.input,
            border: `1px dashed ${pal.border}`, color: pal.muted,
            display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 5, fontSize: 11, textAlign: 'center', padding: 8,
          }}>
            <Icon d={Icons.sticker} size={13} />
            figurinha
          </div>
        ) : !error || loading ? (
          <div style={{
            width: 180, height: 100, borderRadius: 10, background: pal.input,
            border: `1px dashed ${pal.border}`, color: pal.muted,
            display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 11, textAlign: 'center', padding: 8,
          }}>
            carregando figurinha…
          </div>
        ) : (
          <div style={{
            width: 180, height: 100, borderRadius: 10, background: pal.input,
            border: `1px dashed ${pal.border}`, color: pal.muted,
            display: 'flex', flexDirection: 'column', gap: 6, alignItems: 'center', justifyContent: 'center', fontSize: 11, textAlign: 'center', padding: 8,
          }}>
            <span>{error ?? 'figurinha indisponível'}</span>
            <button
              type="button"
              onClick={() => { setError(null); setLoadAttempt((n) => n + 1) }}
              title="Tentar baixar a figurinha de novo"
              style={{ ...pillStyle(pal, pal.accent), borderRadius: 8 }}
            >
              <Icon d={Icons.download} size={11} />
              Tentar de novo
            </button>
          </div>
        )}
        {error && shownUrl && (
          <span title={error} style={{ position: 'absolute', top: 4, right: 4, color: pal.red, background: pal.main, borderRadius: 99, padding: 2, display: 'inline-flex' }}>
            <Icon d={Icons.warn} size={12} />
          </span>
        )}
      </div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
        <span style={{ fontSize: 10.5, fontWeight: 700, color: pal.muted, maxWidth: 120, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={meta.name}>
          {meta.name}{video ? ' · vídeo' : meta.animated ? ' · animada' : ''}
        </span>
        {hasAudio && (
          <button
            type="button"
            onClick={() => void toggleAudio()}
            disabled={audioBusy}
            title="Ativar áudio desta figurinha"
            aria-label={audioLabel}
            style={pillStyle(pal, playing ? pal.green : pal.accent)}
          >
            <Icon d={playing ? Icons.volumeX : Icons.speaker} size={11} />
            {audioLabel}
          </button>
        )}
        <button
          type="button"
          onClick={() => void save(!favorite)}
          disabled={busy !== null}
          title={favorite ? 'Remover das favoritas' : 'Salvar nas favoritas'}
          aria-label={favorite ? 'Remover das favoritas' : 'Salvar nas favoritas'}
          style={pillStyle(pal, favorite ? pal.yellow : pal.muted)}
        >
          <Icon d={Icons.star} size={11} />
        </button>
        <button
          type="button"
          onClick={() => void save(false)}
          disabled={busy !== null || !!saved}
          title={saved ? 'Figurinha já salva' : 'Salvar figurinha'}
          aria-label="Salvar figurinha"
          style={pillStyle(pal, saved ? pal.green : pal.muted)}
        >
          <Icon d={Icons.save} size={11} />
          {busy === 'save' ? '…' : saved ? 'salva' : 'salvar'}
        </button>
      </div>
      {hasAudio && (
        <div style={{ fontSize: 9.5, color: audioError ? pal.red : pal.muted }}>
          {audioError
            ? `áudio: ${audioError}`
            : `${formatFileSize(meta.audio?.size ?? meta.image.size)} · toque em “ativar áudio” para ouvir`}
        </div>
      )}
      {audioUrl && (
        <audio ref={audioRef} src={audioUrl} preload="auto" onEnded={() => setPlaying(false)} onPause={() => setPlaying(false)} style={{ display: 'none' }} />
      )}
      {mine && <span style={{ fontSize: 9, color: pal.muted, opacity: 0.7 }}>figurinha enviada</span>}
    </div>
  )
}

function pillStyle(pal: StickerPalette, color: string): CSSProperties {
  return {
    display: 'inline-flex', alignItems: 'center', gap: 4,
    background: 'transparent', border: `1px solid ${pal.border}`, color,
    borderRadius: 99, padding: '2px 7px', fontSize: 10, fontWeight: 800,
    cursor: 'pointer', lineHeight: 1.2,
  }
}
