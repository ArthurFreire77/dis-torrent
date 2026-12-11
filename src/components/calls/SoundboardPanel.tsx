import React, { useEffect, useRef, useState } from 'react'
import { Ic } from '../../shared/icons'
import { callManager } from '../../services/callManager'
import {
  SOUND_MAX_BYTES, SOUND_MAX_SECONDS,
  isDownloadableSoundUrl, type SoundMeta, soundNameSlug,
} from '../../services/soundboardRules'
import {
  soundDelete, soundDownload, soundList, soundSave, soundboard,
} from '../../services/soundboard'
import { soundShare } from '../../services/soundShare'
import { base64ToBytes } from '../../shared/base64'

const STATUS_LABELS = {
  pending: 'aguardando aceite',
  sending: 'enviando…',
  sent: 'enviado',
  declined: 'recusado',
  receiving: 'recebendo…',
  validating: 'validando…',
  saved: 'salvo',
  failed: 'falhou',
} as const

export function SoundboardPanel({ open, onClose, onIncomingOffer, palette }: {
  open: boolean
  onClose: () => void
  onIncomingOffer?: () => void
  palette: { input: string; border: string; text: string; muted: string; accent: string; panel: string }
}) {
  const [sons, setSons] = useState<SoundMeta[]>([])
  const [busy, setBusy] = useState<string | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [aviso, setAviso] = useState<string | null>(null)
  const [url, setUrl] = useState('')
  const [tocando, setTocando] = useState<string | null>(null)
  const [busca, setBusca] = useState('')
  const [shareMeta, setShareMeta] = useState<SoundMeta | null>(null)
  const [shareTarget, setShareTarget] = useState('')
  const [, setTransferTick] = useState(0)
  const fileRef = useRef<HTMLInputElement | null>(null)
  const notified = useRef(new Set<string>())
  const saved = useRef(new Set<string>())

  const recarregar = React.useCallback(async (forcar = false) => {
    try {
      setSons(await soundList())
    } catch {
      if (forcar) setSons([])
    }
  }, [])

  useEffect(() => { if (open) void recarregar() }, [open, recarregar])
  useEffect(() => {
    const sync = () => {
      setTransferTick(n => n + 1)
      const recebidos = soundShare.incoming()
      const novo = recebidos.find(x => x.status === 'pending' && !notified.current.has(x.offer.transfer_id))
      if (novo) {
        notified.current.add(novo.offer.transfer_id)
        if (!open) onIncomingOffer?.()
      }
      const concluido = recebidos.find(x => x.status === 'saved' && !saved.current.has(x.offer.transfer_id))
      if (concluido) {
        saved.current.add(concluido.offer.transfer_id)
        setAviso(`"${concluido.savedName ?? concluido.offer.name}" adicionado aos seus efeitos`)
        void recarregar(true)
      }
    }
    const off = soundShare.subscribe(sync)
    sync()
    return off
  }, [open, onIncomingOffer, recarregar])
  useEffect(() => {
    if (!aviso) return
    const timer = setTimeout(() => setAviso(null), 4200)
    return () => clearTimeout(timer)
  }, [aviso])
  useEffect(() => {
    if (!open) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation()
        if (shareMeta) setShareMeta(null)
        else onClose()
      }
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [open, onClose, shareMeta])

  const filtrados = React.useMemo(() => {
    const query = busca.trim().toLowerCase()
    return query ? sons.filter(s => s.name.toLowerCase().includes(query)) : sons
  }, [sons, busca])

  if (!open) return null

  async function tocar(meta: SoundMeta) {
    setErro(null)
    setTocando(meta.id)
    try {
      const ok = await callManager.playSound(meta, true)
      if (!ok) setErro('não foi possível decodificar este som')
      else if (!callManager.soundboardLive()) setAviso('microfone fechado ou rota nativa — o som tocou só para você')
    } catch (e: any) { setErro(String(e?.message ?? e)) }
    setTimeout(() => setTocando(current => current === meta.id ? null : current), 400)
  }

  async function preaquecer() {
    setBusy('warm')
    try {
      let ok = 0
      for (const sound of filtrados.slice(0, 40)) {
        if (await soundboard.preload(sound)) ok += 1
      }
      setAviso(`pré-carregados: ${ok} de ${Math.min(filtrados.length, 40)} (memória limitada a 32 MB)`)
    } finally { setBusy(null) }
  }

  async function subir(file: File) {
    setErro(null)
    setBusy('upload')
    await new Promise(resolve => setTimeout(resolve, 0))
    try {
      const prep = await soundboard.prepare(file)
      const savedSound = await soundSave(prep.meta, prep.bytes)
      await recarregar(true)
      setAviso(`"${savedSound.name}" salvo (${savedSound.seconds.toFixed(1)}s)`)
    } catch (e: any) { setErro(String(e?.message ?? e)) } finally { setBusy(null) }
  }

  async function baixar() {
    const alvo = url.trim()
    if (!isDownloadableSoundUrl(alvo)) {
      setErro('cole um link https:// direto do áudio (MP3, OGG, WAV…)')
      return
    }
    setErro(null)
    setBusy('download')
    try {
      const got = await soundDownload(alvo)
      const bytes = base64ToBytes(got.bytes_b64)
      const prep = await soundboard.prepare(new File([bytes as unknown as BlobPart], `${got.name}.${got.ext}`))
      const savedSound = await soundSave({
        ...prep.meta,
        name: soundNameSlug(got.name),
        source: alvo,
      }, bytes)
      setUrl('')
      await recarregar(true)
      setAviso(`"${savedSound.name}" baixado e salvo`)
    } catch (e: any) { setErro(String(e?.message ?? e)) } finally { setBusy(null) }
  }

  async function apagar(meta: SoundMeta) {
    setErro(null)
    try {
      await soundDelete(meta.id)
      soundboard.clearCache()
      await recarregar(true)
    } catch (e: any) { setErro(String(e?.message ?? e)) }
  }

  async function enviar() {
    if (!shareMeta || !shareTarget) return
    setErro(null)
    setBusy('share')
    try {
      await soundShare.send(shareMeta, shareTarget)
      setAviso(`oferta de "${shareMeta.name}" enviada — aguardando aceite`)
      setShareMeta(null)
    } catch (e: any) { setErro(String(e?.message ?? e)) } finally { setBusy(null) }
  }

  async function responder(id: string, accepted: boolean) {
    setErro(null)
    setBusy(`${accepted ? 'accept' : 'decline'}:${id}`)
    try {
      if (accepted) await soundShare.accept(id)
      else await soundShare.decline(id)
    } catch (e: any) { setErro(String(e?.message ?? e)) } finally { setBusy(null) }
  }

  const head: React.CSSProperties = { fontSize: 11, fontWeight: 800, letterSpacing: 0.8, color: palette.muted, marginBottom: 8 }
  const secondaryButton: React.CSSProperties = {
    background: palette.input, border: `1px solid ${palette.border}`, color: palette.text,
    borderRadius: 8, padding: '9px 11px', fontSize: 12, fontWeight: 700, cursor: 'pointer',
  }
  const recebidos = soundShare.incoming()
  const enviados = soundShare.outgoing().slice(-4).reverse()
  const call = callManager.activeCallInfo()
  const recipients = call?.participants.filter(p => p.fp && p.fp !== call.myFp) ?? []
  const nameOf = (fp: string) => call?.participants.find(p => p.fp === fp)?.nickname || fp.slice(0, 10)

  return (
    <>
      <style>{`
        .soundboard-sounds { display:grid; grid-template-columns:repeat(auto-fill,minmax(210px,1fr)); gap:9px; }
        @media (max-width:600px) {
          .soundboard-panel { left:8px !important; right:8px !important; bottom:76px !important; width:auto !important; max-height:82dvh !important; padding:14px !important; }
          .soundboard-sounds { grid-template-columns:repeat(auto-fill,minmax(150px,1fr)); }
        }
      `}</style>
      <div onMouseDown={onClose} aria-hidden style={{ position: 'fixed', inset: 0, zIndex: 199, background: 'transparent' }} />
      <section
        className="soundboard-panel"
        role="dialog"
        aria-label="Efeitos sonoros da chamada"
        style={{
          position: 'fixed', bottom: 92, right: 16, zIndex: 200,
          width: 'min(560px, calc(100vw - 32px))', maxHeight: 'min(78dvh, 720px)', overflowY: 'auto',
          background: palette.panel, border: `1px solid ${palette.border}`, borderRadius: 14,
          padding: 16, boxShadow: '0 16px 48px rgba(0,0,0,.6)', color: palette.text,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
          <div>
            <div style={{ ...head, margin: 0 }}>EFEITOS DA CHAMADA</div>
            <div style={{ fontSize: 12, color: palette.muted, marginTop: 4 }}>Toque, receba e compartilhe áudios curtos</div>
          </div>
          <button onClick={onClose} aria-label="Fechar efeitos" style={{ ...secondaryButton, padding: 7, display: 'flex' }}><Ic name="x" size={16} /></button>
        </div>

        <div style={{ display: 'flex', gap: 8, marginBottom: 10, flexWrap: 'wrap' }}>
          <button
            onClick={() => fileRef.current?.click()}
            disabled={busy !== null}
            style={{ flex: 1, minWidth: 170, background: palette.accent, color: '#fff', border: 'none', borderRadius: 9, padding: '11px 14px', fontWeight: 800, fontSize: 13, cursor: busy ? 'progress' : 'pointer', opacity: busy ? 0.6 : 1 }}
          >{busy === 'upload' ? 'Validando áudio…' : '＋ Adicionar áudio'}</button>
          <input
            ref={fileRef} type="file" accept="audio/wav,audio/ogg,audio/flac,audio/mp4,audio/mpeg,.wav,.ogg,.flac,.m4a,.mp3" hidden
            aria-label="Escolher arquivo de som"
            onChange={event => {
              const file = event.target.files?.[0]
              event.target.value = ''
              if (file) void subir(file)
            }}
          />
          {sons.length > 0 && <button onClick={() => void preaquecer()} disabled={busy !== null} title="Decodifica os sons sem estourar a memória" style={secondaryButton}>{busy === 'warm' ? 'Preparando…' : 'Pré-carregar'}</button>}
        </div>

        <div style={{ display: 'flex', gap: 7, marginBottom: 8 }}>
          <input
            value={url} onChange={event => setUrl(event.target.value)} onKeyDown={event => { if (event.key === 'Enter') void baixar() }}
            placeholder="https://… link direto do áudio" aria-label="Link do som para baixar"
            style={{ flex: 1, minWidth: 0, background: palette.input, border: `1px solid ${palette.border}`, borderRadius: 8, padding: '10px 11px', color: palette.text, fontSize: 13, outline: 'none' }}
          />
          <button onClick={() => void baixar()} disabled={busy !== null || !url.trim()} style={{ ...secondaryButton, opacity: busy || !url.trim() ? 0.55 : 1 }}>{busy === 'download' ? 'Baixando…' : 'Baixar'}</button>
        </div>
        <div style={{ fontSize: 12, color: palette.muted, lineHeight: 1.5, marginBottom: 12 }}>
          Até {SOUND_MAX_SECONDS}s e {SOUND_MAX_BYTES / 1024 / 1024} MB. O tamanho e o formato são verificados antes da decodificação.
        </div>

        {erro && <div role="alert" style={{ color: '#ff9c9c', background: '#f23f4215', border: '1px solid #f23f4244', borderRadius: 8, padding: 10, fontSize: 12.5, marginBottom: 10 }}>{erro}</div>}
        {aviso && <div role="status" style={{ color: '#9be7b0', background: '#23a55915', border: '1px solid #23a55944', borderRadius: 8, padding: 10, fontSize: 12.5, marginBottom: 10 }}>{aviso}</div>}

        {recebidos.length > 0 && <div style={{ marginBottom: 16 }}>
          <div style={head}>RECEBIDOS · {recebidos.length}</div>
          <div style={{ display: 'grid', gap: 8 }}>
            {recebidos.map(item => <div key={item.offer.transfer_id} style={{ background: palette.input, border: `1px solid ${palette.border}`, borderRadius: 10, padding: 11 }}>
              <div style={{ fontSize: 13, fontWeight: 800 }}>{item.offer.name}</div>
              <div style={{ fontSize: 11.5, color: palette.muted, marginTop: 3 }}>
                de {nameOf(item.fromFp)} · {(item.offer.size / 1024).toFixed(0)} KB · {STATUS_LABELS[item.status]}
              </div>
              {item.status === 'receiving' && <div style={{ fontSize: 11.5, color: palette.muted, marginTop: 5 }}>{item.received}/{item.offer.chunks} blocos — nada foi salvo ainda</div>}
              {item.status === 'saved' && <div style={{ fontSize: 12, color: '#9be7b0', marginTop: 5 }}>Áudio validado e adicionado à lista.</div>}
              {item.status === 'failed' && <div style={{ fontSize: 12, color: '#ff9c9c', marginTop: 5 }}>{item.error}</div>}
              {item.status === 'pending' && <div style={{ display: 'flex', gap: 8, marginTop: 9 }}>
                <button disabled={busy !== null} onClick={() => void responder(item.offer.transfer_id, true)} style={{ ...secondaryButton, background: palette.accent, color: '#fff', border: 'none' }}>Aceitar</button>
                <button disabled={busy !== null} onClick={() => void responder(item.offer.transfer_id, false)} style={secondaryButton}>Recusar</button>
              </div>}
            </div>)}
          </div>
        </div>}

        {enviados.length > 0 && <div style={{ marginBottom: 14 }}>
          <div style={head}>COMPARTILHAMENTOS</div>
          {enviados.map(item => <div key={item.offer.transfer_id} style={{ display: 'flex', justifyContent: 'space-between', gap: 10, fontSize: 12, color: palette.muted, padding: '4px 0' }}>
            <span title={item.error} style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{item.offer.name} → {nameOf(item.targetFp)}</span>
            <span style={{ flexShrink: 0, color: item.status === 'failed' || item.status === 'declined' ? '#ff9c9c' : palette.text }}>{STATUS_LABELS[item.status]}</span>
          </div>)}
        </div>}

        {shareMeta && <div style={{ background: palette.input, border: `1px solid ${palette.accent}`, borderRadius: 10, padding: 12, marginBottom: 14 }}>
          <div style={{ fontSize: 13, fontWeight: 800, marginBottom: 8 }}>Compartilhar “{shareMeta.name}”</div>
          {recipients.length === 0 ? <div style={{ fontSize: 12, color: palette.muted }}>Não há outra pessoa nesta chamada.</div> : <>
            <label htmlFor="sound-share-target" style={{ display: 'block', fontSize: 12, color: palette.muted, marginBottom: 5 }}>Pessoa na chamada</label>
            <select id="sound-share-target" value={shareTarget} onChange={event => setShareTarget(event.target.value)} style={{ width: '100%', background: palette.panel, border: `1px solid ${palette.border}`, color: palette.text, borderRadius: 8, padding: 10, fontSize: 13 }}>
              {recipients.map(person => <option key={person.fp} value={person.fp}>{person.nickname || person.fp.slice(0, 10)}</option>)}
            </select>
            <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
              <button disabled={busy !== null || !shareTarget} onClick={() => void enviar()} style={{ ...secondaryButton, background: palette.accent, color: '#fff', border: 'none' }}>{busy === 'share' ? 'Enviando oferta…' : 'Enviar oferta'}</button>
              <button disabled={busy === 'share'} onClick={() => setShareMeta(null)} style={secondaryButton}>Cancelar</button>
            </div>
          </>}
        </div>}

        <div style={head}>SEUS SONS · {filtrados.length}{busca ? ` de ${sons.length}` : ''}</div>
        {sons.length > 4 && <input
          value={busca} onChange={event => setBusca(event.target.value)} placeholder="Buscar efeito…" aria-label="Buscar efeito sonoro"
          style={{ width: '100%', boxSizing: 'border-box', marginBottom: 10, background: palette.input, border: `1px solid ${palette.border}`, borderRadius: 8, padding: '10px 11px', color: palette.text, fontSize: 13, outline: 'none' }}
        />}
        {sons.length === 0 ? <div style={{ fontSize: 13, color: palette.muted, padding: '10px 0' }}>Nada ainda. Adicione um arquivo curto ou baixe de um link.</div>
          : filtrados.length === 0 ? <div style={{ fontSize: 13, color: palette.muted, padding: '10px 0' }}>Nenhum efeito com “{busca}”.</div>
            : <div className="soundboard-sounds">
              {filtrados.map(sound => {
                const builtin = sound.id.startsWith('builtin:')
                return <article key={sound.id} style={{ background: palette.input, border: `1px solid ${palette.border}`, borderRadius: 10, padding: 9, minWidth: 0 }}>
                  <button
                    onClick={() => void tocar(sound)} title={`${sound.name}${sound.seconds ? ` · ${sound.seconds.toFixed(1)}s` : ''}`}
                    style={{ width: '100%', display: 'flex', alignItems: 'center', gap: 7, background: tocando === sound.id ? palette.accent : 'transparent', border: 'none', color: tocando === sound.id ? '#fff' : palette.text, borderRadius: 7, padding: '9px 7px', fontSize: 13, fontWeight: 750, cursor: 'pointer', textAlign: 'left' }}
                  ><Ic name="play" size={14} /><span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{sound.name}</span></button>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 5, marginTop: 5 }}>
                    <span title={sound.source} style={{ flex: 1, fontSize: 11, color: palette.muted, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{builtin ? 'embutido' : sound.seconds ? `${sound.seconds.toFixed(1)}s` : sound.ext}</span>
                    <button onClick={() => {
                      setShareMeta(sound)
                      setShareTarget(current => current || recipients[0]?.fp || '')
                    }} aria-label={`Compartilhar ${sound.name}`} title="Compartilhar com alguém na chamada" style={{ ...secondaryButton, padding: 7, display: 'flex' }}><Ic name="send" size={13} /></button>
                    {!builtin && <button onClick={() => void apagar(sound)} aria-label={`Apagar ${sound.name}`} title="Apagar" style={{ ...secondaryButton, padding: 7, display: 'flex' }}><Ic name="trash" size={13} /></button>}
                  </div>
                </article>
              })}
            </div>}
      </section>
    </>
  )
}
