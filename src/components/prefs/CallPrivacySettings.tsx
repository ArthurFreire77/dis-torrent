import { useEffect, useState } from 'react'
import { services } from '../../services'

const OPTIONS = [
  {
    allowed: false,
    label: 'Somente amigos aceitos',
    desc: 'Quem não for amizade aceita não toca sua campainha. Chamadas de grupo e canal continuam valendo pela participação.',
  },
  {
    allowed: true,
    label: 'Qualquer pessoa',
    desc: 'Aceita chamada 1:1 de contatos e desconhecidos que tenham o seu fingerprint.',
  },
] as const

/**
 * Política de entrada das chamadas 1:1. O motor é a autoridade (um cliente
 * modificado não ignora a opção); esta tela só liga a chave persistida.
 */
export function CallPrivacySettings({ T, inputBg, borderColor, text, muted }: {
  T: Record<string, string>
  inputBg: string
  borderColor: string
  text: string
  muted: string
}) {
  const [strangersAllowed, setStrangersAllowed] = useState(false)
  const [loaded, setLoaded] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let alive = true
    services.callsFromStrangersAllowed()
      .then((v) => { if (alive) { setStrangersAllowed(!!v); setLoaded(true) } })
      .catch((e: unknown) => {
        if (!alive) return
        setError(String((e as Error)?.message ?? e))
        setLoaded(true)
      })
    return () => { alive = false }
  }, [])

  const choose = async (allowed: boolean) => {
    if (busy || !loaded || allowed === strangersAllowed) return
    setBusy(true)
    setError(null)
    try {
      await services.callsFromStrangersSet(allowed)
      setStrangersAllowed(allowed)
    } catch (e) {
      setError(String((e as Error)?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div>
      <div role="radiogroup" aria-label="Quem pode ligar para você" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {OPTIONS.map((opt) => {
          const active = strangersAllowed === opt.allowed
          return (
            <button
              key={opt.label}
              type="button"
              role="radio"
              aria-checked={active}
              disabled={!loaded || busy}
              onClick={() => void choose(opt.allowed)}
              style={{
                display: 'flex', alignItems: 'flex-start', gap: 10, width: '100%', textAlign: 'left',
                background: active ? `${T.accent}14` : inputBg,
                border: `1px solid ${active ? T.accent : borderColor}`,
                borderRadius: 10, padding: '10px 12px',
                cursor: !loaded || busy ? 'default' : 'pointer',
                color: text, opacity: loaded ? 1 : 0.75,
              }}
            >
              <span
                aria-hidden
                style={{
                  width: 14, height: 14, marginTop: 2, flexShrink: 0, borderRadius: '50%',
                  border: `2px solid ${active ? T.accent : borderColor}`,
                  background: active ? T.accent : 'transparent',
                  boxShadow: active ? `inset 0 0 0 2px ${inputBg}` : 'none',
                }}
              />
              <span style={{ flex: 1, minWidth: 0 }}>
                <span style={{ display: 'block', fontSize: 12.5, fontWeight: 800 }}>{opt.label}</span>
                <span style={{ display: 'block', fontSize: 11, color: muted, marginTop: 2, lineHeight: 1.5 }}>{opt.desc}</span>
              </span>
            </button>
          )
        })}
      </div>
      {!loaded && <div style={{ fontSize: 11, color: muted, marginTop: 8 }}>lendo a configuração…</div>}
      {error && <div style={{ fontSize: 11, color: T.red ?? '#f23f43', marginTop: 8, lineHeight: 1.5 }}>{error}</div>}
      <div style={{ fontSize: 10.5, color: muted, marginTop: 8, lineHeight: 1.5 }}>
        No app nativo o bloqueio é aplicado no motor, não só na tela. Vale para novas chamadas; uma chamada já aceita não cai.
      </div>
    </div>
  )
}
