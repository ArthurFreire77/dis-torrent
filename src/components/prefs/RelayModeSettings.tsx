import { useState } from 'react'
import { setRelayModePreference } from '../../services/relayModeService'
import { useRelayMode } from '../../services/useRelayMode'
import type { RelayMode } from '../../services/models'

const OPTIONS = [
  {
    mode: 'auto' as const,
    label: 'Automático — direto primeiro',
    desc: 'Tenta LAN/mDNS, DHT, UPnP, perfuração TCP e IP manual. O relay só entra quando nada direto abre, e a rota direta volta assim que possível.',
  },
  {
    mode: 'direct' as const,
    label: 'Somente direto — sem relay',
    desc: 'Desliga broker e TURN. Mensagens para quem está offline ficam pendentes até uma rota direta abrir. NAT restritivo, CGNAT ou firewall podem impedir chamadas.',
  },
]

/**
 * Preferência de relay aplicada pelo motor. `direct` não é só visual: o core
 * derruba sessões via relay e recusa novos discais enquanto estiver ativo.
 */
export function RelayModeSettings({ T, inputBg, borderColor, text, muted, anonymous }: {
  T: Record<string, string>
  inputBg: string
  borderColor: string
  text: string
  muted: string
  anonymous?: boolean
}) {
  const snapshot = useRelayMode()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const choose = async (mode: RelayMode) => {
    if (busy || !snapshot.loaded || mode === snapshot.mode) return
    if (mode === 'direct' && anonymous) {
      setError('Privacidade proxy/Tor exige o relay para o anonimato. Volte para normal/criptografado para usar somente direto.')
      return
    }
    setBusy(true)
    setError(null)
    try {
      await setRelayModePreference(mode)
    } catch (e) {
      setError(String((e as Error)?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  const effective = snapshot.effective_mode === 'anonymity'
    ? 'relay anônimo (proxy/Tor)'
    : snapshot.effective_mode === 'direct'
      ? 'relay desligado'
      : 'relay de último recurso'

  return (
    <div>
      <div role="radiogroup" aria-label="Modo de relay" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {OPTIONS.map((opt) => {
          const active = snapshot.mode === opt.mode
          const blocked = opt.mode === 'direct' && !!anonymous
          return (
            <button
              key={opt.mode}
              type="button"
              role="radio"
              aria-checked={active}
              disabled={!snapshot.loaded || busy || blocked}
              onClick={() => void choose(opt.mode)}
              style={{
                display: 'flex', alignItems: 'flex-start', gap: 10, width: '100%', textAlign: 'left',
                background: active ? `${T.accent}14` : inputBg,
                border: `1px solid ${active ? T.accent : borderColor}`,
                borderRadius: 10, padding: '10px 12px',
                cursor: !snapshot.loaded || busy || blocked ? 'default' : 'pointer',
                color: text, opacity: blocked ? 0.55 : snapshot.loaded ? 1 : 0.75,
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
      <div data-testid="relay-mode-status" style={{ fontSize: 10.5, color: muted, marginTop: 8, lineHeight: 1.5 }}>
        {!snapshot.loaded && 'lendo o modo de relay no motor…'}
        {snapshot.loaded && <>motor: {effective}{snapshot.reason ? ` • ${snapshot.reason}` : ''}</>}
      </div>
      {anonymous && (
        <div style={{ fontSize: 10.5, color: T.yellow ?? '#f0b232', marginTop: 6, lineHeight: 1.5 }}>
          Com privacidade proxy/Tor o relay é obrigatório para não vazar o IP real.
        </div>
      )}
      {error && <div style={{ fontSize: 11, color: T.red ?? '#f23f43', marginTop: 8, lineHeight: 1.5 }}>{error}</div>}
      <div style={{ fontSize: 10.5, color: muted, marginTop: 8, lineHeight: 1.5 }}>
        A escolha é aplicada pelo motor, não só pela tela. No modo somente direto, nada é descartado: mensagens esperam uma rota direta.
      </div>
    </div>
  )
}
