import { useEffect, useState } from 'react'
import { services } from '../services'
import { formatFileSize } from '../shared/bytes'
import { isAndroidRuntime } from '../shared/runtime'
import type { DownloadBrowseView } from '../services/models'
import { answerDownloadDir, type DownloadDirPromptInfo } from '../services/downloadDirPrompt'

import { themedPalette } from '../shared/theme'

const t = themedPalette({
  input: '#1e1f22',
  border: '#26272b',
  text: '#dbdee1',
  muted: '#949ba4',
  accent: '#5865f2',
  green: '#23a559',
  heading: '#f2f3f5',
  yellow: '#f0b232',
})

const botao = (bg: string, fg = '#fff'): React.CSSProperties => ({
  background: bg,
  color: fg,
  border: 'none',
  padding: '9px 14px',
  borderRadius: 8,
  fontWeight: 800,
  cursor: 'pointer',
  fontSize: 12,
})

/**
 * Modal "onde salvar?" para download grande. Monta nos dois shells e responde
 * pelo evento — cancelar é honesto: nada é baixado.
 */
export function DownloadDirPrompt() {
  const [info, setInfo] = useState<DownloadDirPromptInfo | null>(null)
  const [browse, setBrowse] = useState<DownloadBrowseView | null>(null)
  const [busy, setBusy] = useState(false)
  const [erro, setErro] = useState<string | null>(null)
  const android = isAndroidRuntime()

  useEffect(() => {
    const onAsk = (ev: Event) => {
      const det = (ev as CustomEvent<DownloadDirPromptInfo>).detail
      if (det) {
        setInfo(det)
        setBrowse(null)
        setErro(null)
      }
    }
    window.addEventListener('distorrent:download-dir-ask', onAsk as EventListener)
    return () => window.removeEventListener('distorrent:download-dir-ask', onAsk as EventListener)
  }, [])

  if (!info) return null

  const livre = info.freeBytes > 0 ? formatFileSize(info.freeBytes) : null
  const cabe = info.freeBytes === 0 || info.freeBytes > info.size * 1.05

  const responder = (path: string | null) => {
    setInfo(null)
    setBrowse(null)
    answerDownloadDir(path)
  }

  const abrirNavegador = async (path?: string | null) => {
    setErro(null)
    try {
      setBrowse(await services.downloadDirBrowse(path ?? info.dir))
    } catch (e) {
      setErro(String((e as Error)?.message ?? e))
    }
  }

  const usarPasta = async () => {
    if (!browse || busy) return
    setBusy(true)
    setErro(null)
    try {
      const d = await services.downloadDirSet(browse.path)
      responder(d.dir)
    } catch (e) {
      setErro(String((e as Error)?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Escolher pasta do download"
      onClick={() => responder(null)}
      style={{
        position: 'fixed', inset: 0, zIndex: 120, background: 'rgba(0,0,0,.72)',
        display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 16,
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          background: '#2b2d31', border: `1px solid ${t.border}`, borderRadius: 14,
          padding: 22, width: 440, maxWidth: '100%', boxSizing: 'border-box',
          maxHeight: '88dvh', overflowY: 'auto',
        }}
      >
        <div style={{ fontSize: 17, fontWeight: 900, color: t.heading, marginBottom: 4 }}>
          Onde salvar?
        </div>
        <div style={{ fontSize: 12, color: t.muted, lineHeight: 1.6, marginBottom: 12 }}>
          <b style={{ color: t.text }}>{info.name}</b> tem {formatFileSize(info.size)} — grande.
          Confirme a pasta antes de começar; o download continua de onde parou se você fechar o app.
        </div>
        <div style={{
          background: t.input, border: `1px solid ${t.border}`, borderRadius: 8,
          padding: '10px 12px', fontSize: 11.5, fontFamily: 'JetBrains Mono', color: t.text,
          wordBreak: 'break-all', marginBottom: 8,
        }}>
          {android ? 'Downloads do sistema (via MediaStore)' : info.dir}
        </div>
        {android ? (
          <div style={{ fontSize: 11, color: t.muted, marginBottom: 14, lineHeight: 1.55 }}>
            No Android o arquivo é gravado pelo MediaStore em Downloads/Arquivos. Escolher outra
            pasta não está disponível nesta plataforma.
          </div>
        ) : (
          <>
            <div style={{ fontSize: 11, color: cabe ? t.muted : '#faa61a', marginBottom: 10, lineHeight: 1.5 }}>
              {livre ? `${livre} livres neste disco${cabe ? '' : ' — pode não caber'}` : 'espaço livre desconhecido'}
            </div>
            {!browse && (
              <button type="button" onClick={() => void abrirNavegador()} style={{ ...botao(t.input, t.text), border: `1px solid ${t.border}`, marginBottom: 10 }}>
                Trocar pasta…
              </button>
            )}
            {browse && (
              <div style={{ border: `1px solid ${t.border}`, borderRadius: 8, background: t.input, padding: 10, marginBottom: 10 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 8 }}>
                  {browse.parent && (
                    <button type="button" onClick={() => void abrirNavegador(browse.parent)} style={{ ...botao(t.input, t.text), border: `1px solid ${t.border}`, padding: '3px 8px', fontSize: 11 }}>
                      ↑ acima
                    </button>
                  )}
                  <div style={{ flex: 1, minWidth: 0, fontSize: 10.5, fontFamily: 'JetBrains Mono', color: t.muted, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={browse.path}>
                    {browse.path}
                  </div>
                </div>
                {browse.drives.length > 1 && (
                  <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', marginBottom: 8 }}>
                    {browse.drives.map((d) => (
                      <button key={d} type="button" onClick={() => void abrirNavegador(d)} style={{ ...botao(t.input, t.text), border: `1px solid ${t.border}`, padding: '3px 8px', fontSize: 11 }}>
                        {d}
                      </button>
                    ))}
                  </div>
                )}
                <div style={{ maxHeight: 180, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 2 }}>
                  {browse.dirs.length === 0 && <div style={{ fontSize: 11, color: t.muted }}>nenhuma subpasta aqui</div>}
                  {browse.dirs.map((d) => (
                    <button
                      key={d.path}
                      type="button"
                      onClick={() => void abrirNavegador(d.path)}
                      style={{ background: 'transparent', border: 'none', color: t.text, textAlign: 'left', padding: '5px 6px', borderRadius: 6, cursor: 'pointer', fontSize: 12, display: 'flex', gap: 6, alignItems: 'center' }}
                    >
                      <span style={{ color: t.yellow }}>▸</span>
                      <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{d.name}</span>
                    </button>
                  ))}
                </div>
                <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
                  <button type="button" onClick={() => void usarPasta()} disabled={busy} style={{ ...botao(t.green), opacity: busy ? 0.6 : 1 }}>
                    {busy ? 'Salvando…' : 'Usar esta pasta'}
                  </button>
                  <button type="button" onClick={() => { setBrowse(null); setErro(null) }} style={{ ...botao(t.input, t.text), border: `1px solid ${t.border}` }}>
                    Voltar
                  </button>
                </div>
              </div>
            )}
            {erro && <div style={{ fontSize: 11, color: '#ff9c9c', marginBottom: 10, lineHeight: 1.5 }}>{erro}</div>}
          </>
        )}
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
          <button type="button" onClick={() => responder(null)} style={{ ...botao(t.input, t.text), border: `1px solid ${t.border}` }}>
            Cancelar
          </button>
          {!android && (
            <button
              type="button"
              onClick={() => {
                // Sem plugin de diálogo, abrir a pasta é o caminho honesto.
                void services.downloadDirOpen(info.dir).catch(() => {})
              }}
              style={{ ...botao(t.input, t.text), border: `1px solid ${t.border}` }}
            >
              Abrir pasta
            </button>
          )}
          <button type="button" onClick={() => responder(info.dir)} style={botao(t.green)}>
            {android ? 'Baixar em Downloads' : 'Baixar aqui'}
          </button>
        </div>
        <div style={{ fontSize: 10.5, color: t.muted, marginTop: 10, lineHeight: 1.5 }}>
          {android
            ? 'O destino é definido pelo sistema; não há escolha de pasta no Android.'
            : 'Para trocar a pasta padrão: Cofre & Backup → Onde salvar os downloads.'}
        </div>
      </div>
    </div>
  )
}

export default DownloadDirPrompt
