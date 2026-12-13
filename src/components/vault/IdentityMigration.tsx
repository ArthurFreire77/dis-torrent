import { useEffect, useRef, useState } from 'react'
import { services } from '../../services'
import type { MigrationHostStart, MigrationHostStatus } from '../../services/models'

export interface MigrationPalette {
  input: string
  border: string
  text: string
  muted: string
  accent: string
  green?: string
}

/** Pareamento na LAN: dois papéis no cofre, só o destino na criação de conta. */
export function IdentityMigration({ palette, hostOnly = false, sourceOnly = false }: {
  palette: MigrationPalette
  hostOnly?: boolean
  /** Aparelho que já tem conta: só pode enviar, nunca receber. */
  sourceOnly?: boolean
}) {
  const p = palette
  const green = p.green ?? '#23a559'
  const input: React.CSSProperties = {
    width: '100%', background: p.input, border: `1px solid ${p.border}`, borderRadius: 8,
    padding: '10px 12px', color: p.text, fontSize: 13, boxSizing: 'border-box',
  }
  const label: React.CSSProperties = { display: 'block', fontSize: 10, fontWeight: 700, letterSpacing: 1, color: p.muted, marginBottom: 6 }
  const btn = (bg: string, fg = '#fff'): React.CSSProperties => ({ background: bg, color: fg, border: 'none', padding: '10px 14px', borderRadius: 8, fontWeight: 800, cursor: 'pointer', fontSize: 12 })
  const codeRef = useRef<HTMLTextAreaElement | null>(null)
  const [role, setRole] = useState<'idle' | 'host' | 'source'>('idle')
  const [start, setStart] = useState<MigrationHostStart | null>(null)
  const [status, setStatus] = useState<MigrationHostStatus | null>(null)
  const [paste, setPaste] = useState('')
  const [copied, setCopied] = useState(false)
  const [busy, setBusy] = useState(false)
  const [msg, setMsg] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)

  const polling = role === 'host' && start !== null && (status === null || status.state === 'waiting')

  useEffect(() => {
    if (!start || !polling) return
    let alive = true
    let timer = 0
    const tick = async () => {
      try {
        const next = await services.migrationHostStatus(start.host_id)
        if (!alive) return
        setStatus(next)
        if (next.state !== 'waiting') return
      } catch (e) {
        if (!alive) return
        setStatus({ state: 'error', message: String((e as Error)?.message ?? e) })
        return
      }
      if (alive) timer = window.setTimeout(() => { void tick() }, 1200)
    }
    void tick()
    return () => {
      alive = false
      window.clearTimeout(timer)
    }
  }, [start, polling])

  const reset = () => {
    setMsg(null)
    setErr(null)
  }

  const startHost = async () => {
    setBusy(true)
    reset()
    try {
      const s = await services.migrationHostStart()
      setRole('host')
      setStart(s)
      setStatus({ state: 'waiting' })
      setCopied(false)
    } catch (e) {
      setErr(`não consegui abrir a migração: ${String((e as Error)?.message ?? e)}`)
    } finally {
      setBusy(false)
    }
  }

  const cancelHost = async (quiet = false) => {
    const current = start
    setStart(null)
    setStatus(null)
    setRole('idle')
    setCopied(false)
    if (!current) return
    try {
      await services.migrationHostCancel(current.host_id)
    } catch {  }
    if (!quiet) setMsg('migração cancelada — nada foi salvo neste aparelho')
  }

  const choose = (next: 'host' | 'source') => {
    if (next === 'host') {
      void startHost()
      return
    }
    if (start) void cancelHost(true)
    reset()
    setRole(next)
  }

  const copyCode = async () => {
    if (!start) return
    try {
      await navigator.clipboard.writeText(start.code)
      setCopied(true)
      setErr(null)
    } catch {
      codeRef.current?.focus()
      codeRef.current?.select()
      setErr('não consegui copiar sozinho — o código está selecionado, use Ctrl+C')
    }
  }

  const confirmHost = async () => {
    if (!start) return
    setBusy(true)
    reset()
    try {
      const identity = await services.migrationHostConfirm(start.host_id)
      setStatus({ state: 'imported', identity })
      setMsg(`Identidade ${identity.nickname} (${identity.fingerprint}) importada. Recarregando para entrar com a senha do cofre…`)
      window.setTimeout(() => window.location.reload(), 2500)
    } catch (e) {
      setErr(String((e as Error)?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  const sendSource = async () => {
    const code = paste.trim()
    if (!code) {
      setErr('cole o código mostrado no aparelho novo')
      return
    }
    const ok = window.confirm(
      'Enviar sua identidade e o cofre cifrado para o aparelho novo? ' +
      'Depois de confirmado, apague os dados DESTE aparelho para não ficar com duas cópias. ' +
      'Não existe revogação remota.',
    )
    if (!ok) return
    setBusy(true)
    reset()
    try {
      const r = await services.migrationSourceSend(code, null)
      setPaste('')
      setMsg(`Identidade ${r.fingerprint} recebida pelo aparelho novo. Confirme a importação nele e depois apague os dados deste aparelho (Zona de perigo) — sem isso existem duas cópias da mesma identidade.`)
    } catch (e) {
      setErr(String((e as Error)?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  const minutesLeft = start ? Math.max(0, Math.ceil((start.expires_ms - Date.now()) / 60000)) : 0

  return (
    <div>
      <div style={{ background: p.input, border: `1px solid ${p.border}`, borderRadius: 10, padding: '12px 14px', marginBottom: 10, fontSize: 11.5, color: p.muted, lineHeight: 1.6 }}>
        Leva <b style={{ color: p.text }}>só a identidade</b> (chave + cofre cifrado pela senha) para um aparelho novo na
        mesma rede. Histórico e arquivos NÃO vão — para backup completo use o <b style={{ color: p.text }}>.stormvault</b>.
        O canal usa um segredo de uso único; o código contém esse segredo, então não publique nem mande por chat.
      </div>
      {!hostOnly && (
        <div style={{ display: 'flex', gap: 8, marginBottom: 10, flexWrap: 'wrap' }}>
          {!sourceOnly && (
            <button
              onClick={() => choose('host')}
              disabled={busy}
              style={{ ...btn(role === 'host' ? p.accent : p.input, role === 'host' ? '#fff' : p.text), border: `1px solid ${p.border}`, flex: 1, minWidth: 180 }}
            >
              Este é o dispositivo novo
            </button>
          )}
          <button
            onClick={() => choose('source')}
            disabled={busy}
            style={{ ...btn(role === 'source' ? p.accent : p.input, role === 'source' ? '#fff' : p.text), border: `1px solid ${p.border}`, flex: 1, minWidth: 180 }}
          >
            Este é o dispositivo antigo
          </button>
        </div>
      )}
      {err && <div role="alert" style={{ background: '#2a1518', border: '1px solid #f23f4355', borderRadius: 8, padding: '8px 10px', marginBottom: 10, fontSize: 12, color: '#ff9c9c', lineHeight: 1.5 }}>{err}</div>}
      {msg && <div role="status" style={{ background: '#1a3329', border: '1px solid #23a55955', borderRadius: 8, padding: '8px 10px', marginBottom: 10, fontSize: 12, color: '#8cf5b8', lineHeight: 1.5 }}>{msg}</div>}

      {hostOnly && role === 'idle' && (
        <div style={{ marginBottom: 10 }}>
          <button onClick={() => void startHost()} disabled={busy} style={{ ...btn(p.accent), width: '100%' }}>
            {busy ? 'abrindo…' : 'Gerar código neste aparelho novo'}
          </button>
          <div style={{ fontSize: 11, color: p.muted, marginTop: 8, lineHeight: 1.5 }}>
            Gere o código aqui e cole no aparelho antigo. O código vale por até 5 minutos e uma única tentativa.
          </div>
        </div>
      )}

      {role === 'host' && start && (
        <div style={{ background: p.input, border: `1px solid ${p.border}`, borderRadius: 10, padding: '12px 14px' }}>
          <div style={{ ...label, marginTop: 0 }}>CÓDIGO PARA O APARELHO ANTIGO</div>
          <textarea
            ref={codeRef}
            readOnly
            value={start.code}
            rows={3}
            onFocus={(e) => e.currentTarget.select()}
            aria-label="Código de pareamento da migração"
            style={{ ...input, fontFamily: 'JetBrains Mono', fontSize: 10.5, lineHeight: 1.4, resize: 'vertical' }}
          />
          <div style={{ display: 'flex', gap: 8, marginTop: 8, flexWrap: 'wrap' }}>
            <button onClick={() => void copyCode()} style={btn(p.accent)}>{copied ? 'Copiado' : 'Copiar código'}</button>
            <button onClick={() => void cancelHost()} style={{ ...btn(p.input, p.text), border: `1px solid ${p.border}` }}>Cancelar</button>
          </div>
          {(status === null || status.state === 'waiting') && (
            <div style={{ fontSize: 11, color: p.muted, marginTop: 8, lineHeight: 1.5 }}>
              aguardando o aparelho antigo conectar… o código expira em ~{minutesLeft} min.
              Os dois aparelhos precisam estar na mesma rede; se o Windows perguntar, permita o acesso.
            </div>
          )}
          {status?.state === 'preview' && (
            <div style={{ marginTop: 10, borderTop: `1px solid ${p.border}`, paddingTop: 10 }}>
              <div style={{ fontSize: 11.5, color: p.text, lineHeight: 1.6 }}>
                Recebi a identidade de <b>{status.nickname}</b> — fingerprint{' '}
                <b style={{ fontFamily: 'JetBrains Mono' }}>{status.fingerprint}</b>. Nada foi salvo ainda neste aparelho.
              </div>
              <div style={{ fontSize: 11, color: '#faa61a', marginTop: 6 }}>
                Confira o fingerprint no aparelho antigo antes de importar.
              </div>
              <div style={{ display: 'flex', gap: 8, marginTop: 8, flexWrap: 'wrap' }}>
                <button onClick={() => void confirmHost()} disabled={busy} style={btn(green)}>Importar identidade</button>
                <button onClick={() => void cancelHost()} disabled={busy} style={{ ...btn(p.input, p.text), border: `1px solid ${p.border}` }}>Recusar</button>
              </div>
            </div>
          )}
          {status?.state === 'error' && (
            <div style={{ marginTop: 10, fontSize: 11.5, color: '#ff9c9c', lineHeight: 1.5 }}>
              {status.message}
              <div style={{ display: 'flex', gap: 8, marginTop: 8, flexWrap: 'wrap' }}>
                <button onClick={() => void startHost()} disabled={busy} style={btn(p.accent)}>Gerar outro código</button>
                <button onClick={() => void cancelHost()} disabled={busy} style={{ ...btn(p.input, p.text), border: `1px solid ${p.border}` }}>Fechar</button>
              </div>
            </div>
          )}
        </div>
      )}

      {!hostOnly && role === 'idle' && (
        <div style={{ fontSize: 11, color: p.muted, lineHeight: 1.5 }}>
          {sourceOnly
            ? 'Este aparelho já tem uma conta: use “Este é o dispositivo antigo” e cole o código gerado no aparelho novo.'
            : 'No aparelho NOVO (sem conta), gere o código. No aparelho ANTIGO (com a conta), cole o código e envie.'}{' '}
          O código vale por até 5 minutos e uma única tentativa.
        </div>
      )}

      {!hostOnly && role === 'source' && (
        <div style={{ background: p.input, border: `1px solid ${p.border}`, borderRadius: 10, padding: '12px 14px' }}>
          <div style={{ ...label, marginTop: 0 }}>CÓDIGO MOSTRADO NO APARELHO NOVO</div>
          <textarea
            value={paste}
            onChange={(e) => setPaste(e.target.value)}
            rows={3}
            placeholder="cole aqui o código distorrent://migrate?code=…"
            aria-label="Código de pareamento do aparelho novo"
            style={{ ...input, fontFamily: 'JetBrains Mono', fontSize: 10.5, lineHeight: 1.4, resize: 'vertical' }}
          />
          <button onClick={() => void sendSource()} disabled={busy || paste.trim().length === 0} style={{ ...btn(p.accent), marginTop: 8 }}>
            Enviar identidade
          </button>
          <div style={{ fontSize: 11, color: '#faa61a', marginTop: 8, lineHeight: 1.5 }}>
            Envia a chave dentro do cofre JÁ cifrado pela senha e só retorna depois que o aparelho novo confirma o
            recebimento. A limpeza deste aparelho não é automática: depois de confirmar a importação lá, use a Zona de
            perigo abaixo para apagar tudo. Sem apagar, ficam duas cópias da mesma identidade — não existe revogação remota.
          </div>
        </div>
      )}
    </div>
  )
}
