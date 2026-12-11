import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { Icon, Icons } from '../../shared/icons'
import { formatFileSize } from '../../shared/bytes'
import {
  checkStickerAudio,
  checkStickerMedia,
  mp4Tracks,
  sanitizeStickerName,
  stickerAudioMime,
  stickerMediaMime,
} from '../../services/stickerRules'
import {
  deleteSticker,
  favoriteSticker,
  listStickers,
  readSticker,
  saveSticker,
  type StickerView,
} from '../../services/stickers'
import { base64ToBytes } from '../../shared/base64'

export interface StickerPickerPalette {
  input: string
  border: string
  text: string
  heading: string
  muted: string
  accent: string
  main: string
  green: string
  red: string
  yellow: string
}

const thumbCache = new Map<string, string>()
const thumbPending = new Map<string, Promise<string>>()

async function stickerThumbUrl(id: string, ext: string): Promise<string> {
  const cached = thumbCache.get(id)
  if (cached) return cached
  const pending = thumbPending.get(id)
  if (pending) return await pending
  const task = (async () => {
    const data = await readSticker(id)
    const copy = new Uint8Array(base64ToBytes(data.image_b64))
    const url = URL.createObjectURL(new Blob([copy], { type: stickerMediaMime(ext) }))
    thumbCache.set(id, url)
    return url
  })()
  thumbPending.set(id, task)
  try { return await task } finally { thumbPending.delete(id) }
}

function StickerThumb({ sticker, size = 74 }: { sticker: StickerView; size?: number }) {
  const [url, setUrl] = useState(() => thumbCache.get(sticker.id) ?? '')
  const [failed, setFailed] = useState(false)
  const video = sticker.image_ext === 'mp4'
  useEffect(() => {
    if (url) return
    let alive = true
    void stickerThumbUrl(sticker.id, sticker.image_ext)
      .then((u) => { if (alive) setUrl(u) })
      .catch(() => { if (alive) setFailed(true) })
    return () => { alive = false }
  }, [sticker.id, sticker.image_ext, url])
  if (url) {
    return video
      ? <video src={url} muted autoPlay loop playsInline style={{ width: size, height: size, objectFit: 'contain', borderRadius: 8, display: 'block' }} />
      : <img src={url} alt={sticker.name} style={{ width: size, height: size, objectFit: 'contain', borderRadius: 8, display: 'block' }} />
  }
  return (
    <div style={{ width: size, height: size, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 10, opacity: 0.7, textAlign: 'center', padding: 4 }}>
      {failed ? 'falhou' : '…'}
    </div>
  )
}

export function StickerPicker({
  palette: pal,
  onSend,
  onClose,
  onToast,
}: {
  palette: StickerPickerPalette
  onSend: (sticker: StickerView) => Promise<void>
  onClose: () => void
  onToast?: (message: string) => void
}) {
  const [view, setView] = useState<'list' | 'create'>('list')
  const [tab, setTab] = useState<'favorites' | 'all'>('all')
  const [list, setList] = useState<StickerView[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [sending, setSending] = useState<string | null>(null)
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null)
  const [visible, setVisible] = useState(48)

  const [name, setName] = useState('')
  const [mediaBytes, setMediaBytes] = useState<Uint8Array | null>(null)
  const [mediaIsVideo, setMediaIsVideo] = useState(false)
  const [mediaAudio, setMediaAudio] = useState(false)
  const [audioBytes, setAudioBytes] = useState<Uint8Array | null>(null)
  const [mediaPreview, setMediaPreview] = useState('')
  const [audioPreview, setAudioPreview] = useState('')
  const [includeAudio, setIncludeAudio] = useState(true)
  const [saving, setSaving] = useState(false)
  const [formError, setFormError] = useState<string | null>(null)
  const mediaInput = useRef<HTMLInputElement | null>(null)
  const audioInput = useRef<HTMLInputElement | null>(null)
  const previewUrls = useRef<string[]>([])

  async function refresh() {
    setLoading(true)
    try {
      const next = await listStickers()
      setList(next)
      setError(null)
    } catch (e: unknown) {
      setError(String((e as Error)?.message ?? e))
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => { void refresh() }, [])
  useEffect(() => () => {
    for (const url of previewUrls.current) {
      try { URL.revokeObjectURL(url) } catch { }
    }
    previewUrls.current = []
  }, [])
  useEffect(() => { setVisible(48) }, [tab, list.length])

  function resetForm() {
    setName('')
    setMediaBytes(null)
    setMediaIsVideo(false)
    setMediaAudio(false)
    setAudioBytes(null)
    setIncludeAudio(true)
    setFormError(null)
    for (const url of previewUrls.current) {
      try { URL.revokeObjectURL(url) } catch { }
    }
    previewUrls.current = []
    setMediaPreview('')
    setAudioPreview('')
  }

  async function pickMedia(file: File | undefined) {
    if (!file) return
    setFormError(null)
    try {
      const bytes = new Uint8Array(await file.arrayBuffer())
      const check = checkStickerMedia(bytes)
      if (!check.ok || !check.ext) throw new Error(check.reason ?? 'mídia inválida')
      const video = check.ext === 'mp4'
      setMediaBytes(bytes)
      setMediaIsVideo(video)
      setMediaAudio(video ? !!mp4Tracks(bytes)?.audio : false)
      if (!name.trim()) setName(sanitizeStickerName(file.name))
      if (video) {
        setAudioBytes(null)
        setAudioPreview('')
      }
      if (mediaPreview) URL.revokeObjectURL(mediaPreview)
      const url = URL.createObjectURL(new Blob([bytes], { type: stickerMediaMime(check.ext) }))
      previewUrls.current.push(url)
      setMediaPreview(url)
    } catch (e: unknown) {
      setFormError(String((e as Error)?.message ?? e))
    }
  }

  async function pickAudio(file: File | undefined) {
    if (!file) return
    setFormError(null)
    try {
      const bytes = new Uint8Array(await file.arrayBuffer())
      const check = checkStickerAudio(bytes)
      if (!check.ok || !check.ext) throw new Error(check.reason ?? 'áudio inválido')
      setAudioBytes(bytes)
      setIncludeAudio(true)
      if (audioPreview) URL.revokeObjectURL(audioPreview)
      const url = URL.createObjectURL(new Blob([bytes], { type: stickerAudioMime(check.ext) }))
      previewUrls.current.push(url)
      setAudioPreview(url)
    } catch (e: unknown) {
      setFormError(String((e as Error)?.message ?? e))
    }
  }

  async function createSticker() {
    if (!mediaBytes || saving) return
    setSaving(true)
    setFormError(null)
    try {
      const view = await saveSticker({
        name: name.trim() || 'figurinha',
        image: mediaBytes,
        audio: !mediaIsVideo && includeAudio ? audioBytes : undefined,
      })
      setList((cur) => [view, ...cur.filter((s) => s.id !== view.id)])
      setView('list')
      setTab('all')
      resetForm()
      onToast?.(
        view.video_audio
          ? 'figurinha MP4 salva com som — quem receber escolhe ativar'
          : view.audio
            ? 'figurinha salva com áudio — quem receber escolhe ativar'
            : view.image_ext === 'mp4'
              ? 'figurinha MP4 salva (sem faixa de áudio)'
              : 'figurinha salva',
      )
    } catch (e: unknown) {
      setFormError(String((e as Error)?.message ?? e))
    } finally {
      setSaving(false)
    }
  }

  async function send(sticker: StickerView) {
    if (sending) return
    setSending(sticker.id)
    setError(null)
    try {
      await onSend(sticker)
      onClose()
    } catch (e: unknown) {
      setError(String((e as Error)?.message ?? e))
    } finally {
      setSending(null)
    }
  }

  async function toggleFavorite(sticker: StickerView) {
    try {
      const favorite = !sticker.favorite
      await favoriteSticker(sticker.id, favorite)
      setList((cur) => cur.map((s) => s.id === sticker.id ? { ...s, favorite } : s))
    } catch (e: unknown) {
      setError(String((e as Error)?.message ?? e))
    }
  }

  async function remove(sticker: StickerView) {
    if (confirmDelete !== sticker.id) {
      setConfirmDelete(sticker.id)
      return
    }
    try {
      await deleteSticker(sticker.id)
      thumbCache.delete(sticker.id)
      setList((cur) => cur.filter((s) => s.id !== sticker.id))
      setConfirmDelete(null)
      onToast?.('figurinha apagada')
    } catch (e: unknown) {
      setError(String((e as Error)?.message ?? e))
    }
  }

  const favorites = list.filter((s) => s.favorite)
  const shown = (tab === 'favorites' ? favorites : list).slice(0, visible)

  return (
    <div
      role="dialog"
      aria-label="Figurinhas"
      style={{
        width: 344, maxWidth: 'calc(100vw - 16px)', maxHeight: 440,
        background: pal.input, border: `1px solid ${pal.border}`, borderRadius: 12,
        boxShadow: '0 16px 44px rgba(0,0,0,.55)', display: 'flex', flexDirection: 'column',
        overflow: 'hidden', color: pal.text,
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '9px 10px', borderBottom: `1px solid ${pal.border}` }}>
        {view === 'create' ? (
          <button onClick={() => { setView('list'); setFormError(null) }} style={iconBtn(pal)} title="Voltar" aria-label="Voltar">
            <Icon d={Icons.chevronLeft} size={15} />
          </button>
        ) : (
          <span style={{ display: 'flex', color: pal.accent }}><Icon d={Icons.sticker} size={17} /></span>
        )}
        <span style={{ fontWeight: 800, fontSize: 13, color: pal.heading, flex: 1 }}>
          {view === 'create' ? 'Nova figurinha' : 'Figurinhas'}
        </span>
        {view === 'list' && (
          <button onClick={() => setView('create')} style={smallBtn(pal, pal.accent)} title="Criar figurinha" aria-label="Criar figurinha">
            <Icon d={Icons.plus} size={13} /> Nova
          </button>
        )}
        <button onClick={onClose} style={iconBtn(pal)} title="Fechar" aria-label="Fechar">
          <Icon d={Icons.x} size={15} />
        </button>
      </div>

      {view === 'list' ? (
        <>
          <div style={{ display: 'flex', gap: 6, padding: '7px 10px 0' }}>
            <button onClick={() => setTab('favorites')} style={tabBtn(pal, tab === 'favorites')}>
              <Icon d={Icons.star} size={11} /> Favoritas {favorites.length > 0 ? `(${favorites.length})` : ''}
            </button>
            <button onClick={() => setTab('all')} style={tabBtn(pal, tab === 'all')}>
              Todas {list.length > 0 ? `(${list.length})` : ''}
            </button>
          </div>
          <div style={{ overflowY: 'auto', padding: 10, flex: 1, minHeight: 120 }}>
            {loading ? (
              <div style={emptyStyle(pal)}>carregando figurinhas…</div>
            ) : shown.length === 0 ? (
              <div style={emptyStyle(pal)}>
                {tab === 'favorites'
                  ? 'nenhuma favorita ainda — use o botão de estrela em uma figurinha'
                  : 'nenhuma figurinha ainda — crie uma com imagem, GIF, MP4 e áudio opcional'}
              </div>
            ) : (
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(92px, 1fr))', gap: 8 }}>
                {shown.map((sticker) => (
                  <div key={sticker.id} style={{
                    position: 'relative', background: pal.main, border: `1px solid ${pal.border}`,
                    borderRadius: 10, padding: 5, display: 'flex', flexDirection: 'column', gap: 4,
                  }}>
                    <button
                      type="button"
                      onClick={() => void send(sticker)}
                      disabled={sending !== null}
                      title={`Enviar ${sticker.name}`}
                      aria-label={`Enviar figurinha ${sticker.name}`}
                      style={{ background: 'transparent', border: 'none', padding: 0, cursor: sending ? 'progress' : 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', minHeight: 76 }}
                    >
                      <StickerThumb sticker={sticker} />
                    </button>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                      <span style={{ flex: 1, minWidth: 0, fontSize: 9.5, color: pal.muted, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={sticker.name}>
                        {sending === sticker.id ? 'enviando…' : sticker.name}
                      </span>
                      <button onClick={() => void toggleFavorite(sticker)} style={miniBtn(pal, sticker.favorite ? pal.yellow : pal.muted)} title={sticker.favorite ? 'Remover das favoritas' : 'Favoritar'} aria-label={sticker.favorite ? 'Remover das favoritas' : 'Favoritar'}>
                        <Icon d={Icons.star} size={11} />
                      </button>
                      <button onClick={() => void remove(sticker)} style={miniBtn(pal, confirmDelete === sticker.id ? pal.red : pal.muted)} title={confirmDelete === sticker.id ? 'Confirme para apagar' : 'Apagar'} aria-label="Apagar figurinha">
                        <Icon d={Icons.trash} size={11} />
                      </button>
                    </div>
                    {(sticker.audio || sticker.video_audio) && (
                      <span style={{ position: 'absolute', top: 4, left: 4, background: pal.main, border: `1px solid ${pal.border}`, borderRadius: 99, padding: 2, display: 'inline-flex', color: pal.accent }} title="tem áudio">
                        <Icon d={Icons.speaker} size={10} />
                      </span>
                    )}
                    {sticker.animated && (
                      <span style={{ position: 'absolute', top: 4, right: 4, fontSize: 8, fontWeight: 800, background: pal.accent, color: '#fff', borderRadius: 4, padding: '1px 3px' }}>
                        {sticker.image_ext === 'mp4' ? 'MP4' : sticker.image_ext === 'gif' ? 'GIF' : 'ANIM'}
                      </span>
                    )}
                  </div>
                ))}
              </div>
            )}
            {shown.length < (tab === 'favorites' ? favorites.length : list.length) && (
              <button onClick={() => setVisible((v) => v + 48)} style={{ ...smallBtn(pal, pal.muted), width: '100%', justifyContent: 'center', marginTop: 8 }}>
                mostrar mais
              </button>
            )}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap', borderTop: `1px solid ${pal.border}`, padding: '5px 10px', fontSize: 10, color: pal.muted }}>
            clique envia
            <span style={{ opacity: 0.6 }}>·</span>
            <Icon d={Icons.star} size={10} /> favorita
            <span style={{ opacity: 0.6 }}>·</span>
            <Icon d={Icons.trash} size={10} /> apaga
            <span style={{ opacity: 0.6 }}>·</span>
            áudio só toca quando a pessoa ativar
          </div>
        </>
      ) : (
        <div style={{ overflowY: 'auto', padding: 10, display: 'flex', flexDirection: 'column', gap: 8 }}>
          <input ref={mediaInput} type="file" accept="image/png,image/jpeg,image/gif,image/webp,video/mp4,.png,.jpg,.jpeg,.gif,.webp,.mp4" style={{ display: 'none' }}
            onChange={(e) => { void pickMedia(e.target.files?.[0]); e.target.value = '' }} />
          <input ref={audioInput} type="file" accept="audio/mpeg,audio/ogg,audio/wav,audio/flac,audio/mp4,.mp3,.ogg,.wav,.flac,.m4a" style={{ display: 'none' }}
            onChange={(e) => { void pickAudio(e.target.files?.[0]); e.target.value = '' }} />

          <div style={{ display: 'flex', gap: 8 }}>
            <button onClick={() => mediaInput.current?.click()} style={dropBox(pal)}>
              {mediaPreview
                ? mediaIsVideo
                  ? <video src={mediaPreview} muted autoPlay loop playsInline style={{ width: 96, height: 96, objectFit: 'contain', borderRadius: 8 }} />
                  : <img src={mediaPreview} alt="prévia da figurinha" style={{ width: 96, height: 96, objectFit: 'contain', borderRadius: 8 }} />
                : <><Icon d={Icons.attach} size={16} /> imagem / GIF / MP4</>}
            </button>
            <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <label style={{ fontSize: 10, color: pal.muted }}>nome</label>
              <input
                value={name}
                onChange={(e) => setName(e.target.value.slice(0, 40))}
                placeholder="gatinho dançando"
                style={{ background: pal.main, border: `1px solid ${pal.border}`, borderRadius: 6, color: pal.text, padding: '6px 7px', fontSize: 12, outline: 'none' }}
              />
              {mediaIsVideo ? (
                <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 10, color: pal.muted, lineHeight: 1.35 }}>
                  <Icon d={Icons.video} size={12} />
                  {mediaAudio
                    ? 'áudio do MP4 detectado — fica desligado até a pessoa ativar'
                    : 'este MP4 não tem faixa de áudio'}
                </div>
              ) : (
                <>
                  <button onClick={() => audioInput.current?.click()} style={smallBtn(pal, audioBytes ? pal.green : pal.muted)}>
                    <Icon d={Icons.music} size={12} /> {audioBytes ? 'trocar áudio' : 'adicionar áudio'}
                  </button>
                  {audioBytes && (
                    <label style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 10.5, color: pal.muted, cursor: 'pointer' }}>
                      <input type="checkbox" checked={includeAudio} onChange={(e) => setIncludeAudio(e.target.checked)} />
                      incluir áudio (a pessoa ativa se quiser)
                    </label>
                  )}
                </>
              )}
            </div>
          </div>

          {audioBytes && includeAudio && !mediaIsVideo && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, background: pal.main, border: `1px solid ${pal.border}`, borderRadius: 8, padding: '6px 8px' }}>
              <Icon d={Icons.speaker} size={12} />
              <span style={{ flex: 1, fontSize: 10.5, color: pal.muted }}>{formatFileSize(audioBytes.length)} de áudio · exemplo:</span>
              <audio src={audioPreview} controls style={{ height: 26, maxWidth: 170 }} />
            </div>
          )}

          <div style={{ fontSize: 10.5, color: pal.muted, lineHeight: 1.45 }}>
            PNG/JPG: figurinha estática. GIF/WebP animado: anima sozinho. MP4: figurinha em vídeo,
            com o áudio do arquivo desligado até a pessoa tocar em “ativar áudio”. Em imagens, um
            áudio opcional faz o mesmo.
          </div>
          {formError && <div style={{ fontSize: 11, color: pal.red }}>{formError}</div>}
          <div style={{ display: 'flex', gap: 6, justifyContent: 'flex-end' }}>
            <button onClick={() => { setView('list'); resetForm() }} style={smallBtn(pal, pal.muted)}>cancelar</button>
            <button onClick={() => void createSticker()} disabled={!mediaBytes || saving} style={{ ...smallBtn(pal, '#fff'), background: mediaBytes && !saving ? pal.accent : pal.border, border: 'none', opacity: mediaBytes ? 1 : 0.6 }}>
              {saving ? 'salvando…' : 'salvar figurinha'}
            </button>
          </div>
        </div>
      )}

      {error && (
        <div style={{ borderTop: `1px solid ${pal.border}`, padding: '5px 10px', fontSize: 10.5, color: pal.red }}>
          {error}
        </div>
      )}
    </div>
  )
}

function iconBtn(pal: StickerPickerPalette): CSSProperties {
  return { background: 'transparent', border: 'none', color: pal.muted, cursor: 'pointer', padding: 3, display: 'inline-flex', borderRadius: 4 }
}

function smallBtn(pal: StickerPickerPalette, color: string): CSSProperties {
  return {
    display: 'inline-flex', alignItems: 'center', gap: 4, background: pal.main,
    border: `1px solid ${pal.border}`, color, borderRadius: 6, padding: '4px 8px',
    fontSize: 10.5, fontWeight: 800, cursor: 'pointer',
  }
}

function miniBtn(pal: StickerPickerPalette, color: string): CSSProperties {
  return { background: 'transparent', border: 'none', color, cursor: 'pointer', padding: 1, display: 'inline-flex' }
}

function tabBtn(pal: StickerPickerPalette, active: boolean): CSSProperties {
  return {
    flex: 1, display: 'inline-flex', alignItems: 'center', justifyContent: 'center', gap: 4,
    background: active ? pal.main : 'transparent', border: `1px solid ${active ? pal.border : 'transparent'}`,
    color: active ? pal.heading : pal.muted, borderRadius: 6, padding: '4px 6px',
    fontSize: 10.5, fontWeight: 800, cursor: 'pointer',
  }
}

function dropBox(pal: StickerPickerPalette): CSSProperties {
  return {
    width: 104, minHeight: 104, background: pal.main, border: `1px dashed ${pal.border}`,
    borderRadius: 8, color: pal.muted, cursor: 'pointer', display: 'flex',
    alignItems: 'center', justifyContent: 'center', flexDirection: 'column', gap: 5,
    fontSize: 10, padding: 4,
  }
}

function emptyStyle(pal: StickerPickerPalette): CSSProperties {
  return { textAlign: 'center', color: pal.muted, fontSize: 11, padding: '18px 10px', lineHeight: 1.5 }
}
