import { useEffect, useState } from 'react'
import {
  applyMountedParticipantPlayback,
  getParticipantPlaybackSettings,
  saveParticipantPlaybackSettings,
  volumeBoostSupported,
  MAX_PARTICIPANT_VOLUME,
} from '../../services/callPlayback'
import { themedPalette } from '../../shared/theme'

const T = themedPalette({ accent: '#5865f2' })

export function ParticipantAudioControls({
  fp,
  nickname,
  callDeafened,
  kind = 'participant',
  combined = false,
  offset = 0,
}: {
  fp: string
  nickname: string
  callDeafened: boolean
  kind?: 'participant' | 'screen' | 'effects'
  combined?: boolean
  offset?: number
}) {
  const [settings, setSettings] = useState(() => getParticipantPlaybackSettings(fp))
  const [aberto, setAberto] = useState(false)
  // Pergunta ao WebView uma vez: em WebView2 o áudio da call não amplifica.
  const [boostOk] = useState(() => volumeBoostSupported())
  const label = nickname || fp.slice(0, 8)

  useEffect(() => {
    setSettings(getParticipantPlaybackSettings(fp))
  }, [fp])

  function update(patch: { volume?: number; muted?: boolean }) {
    const next = saveParticipantPlaybackSettings(fp, patch)
    setSettings(next)
    applyMountedParticipantPlayback(fp, callDeafened, next)
  }

  const silenciado = settings.muted || callDeafened
  const subject = kind === 'screen'
    ? `Áudio da tela de ${label}`
    : kind === 'effects'
      ? `Efeitos de ${label}`
      : combined
        ? `Voz e efeitos de ${label} (modo compatibilidade)`
        : `Voz de ${label}`

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      onPointerDown={(e) => e.stopPropagation()}
      style={{ position: 'absolute', top: 8, right: 8 + offset, zIndex: 6 }}
    >
      <button
        type="button"
        aria-label={subject}
        aria-expanded={aberto}
        title={`${subject} — somente neste aparelho`}
        onClick={() => setAberto((v) => !v)}
        style={{
          cursor: 'pointer', userSelect: 'none',
          border: `1px solid ${aberto ? '#ffffffaa' : '#ffffff55'}`, borderRadius: 6,
          background: aberto ? '#000000cc' : '#111c',
          color: silenciado ? '#ff9c9c' : '#fff',
          padding: '4px 7px', fontSize: 12,
          display: 'flex', alignItems: 'center', justifyContent: 'center',
        }}
      >
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor"
          strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
          {silenciado
            ? <><path d="M11 5L6 9H2v6h4l5 4z" /><path d="M23 9l-6 6M17 9l6 6" /></>
            : <><path d="M11 5L6 9H2v6h4l5 4z" /><path d="M15.54 8.46a5 5 0 0 1 0 7.08" /></>}
        </svg>
      </button>

      {aberto && (
        <div
          role="group"
          aria-label={subject}
          style={{
            position: 'absolute', top: 30, right: 0, width: 200,
            padding: 10, borderRadius: 8, background: '#202226',
            border: '1px solid #ffffff44', boxShadow: '0 4px 16px #0009', color: '#fff',
          }}
        >
          <button
            type="button"
            aria-pressed={settings.muted}
            onClick={() => update({ muted: !settings.muted })}
            style={{
              width: '100%', padding: '6px 8px', borderRadius: 6,
              border: '1px solid #ffffff33',
              background: settings.muted ? '#a83238' : '#34373d',
              color: '#fff', cursor: 'pointer', textAlign: 'left', fontSize: 11.5,
            }}
          >{settings.muted ? 'Ativar áudio para mim' : 'Silenciar para mim'}</button>

          <label style={{ display: 'block', marginTop: 9, fontSize: 11 }}>
            Volume local: {settings.volume}%{settings.volume > 100 ? ' (amplificado)' : ''}
            <input
              type="range"
              min={0}
              max={MAX_PARTICIPANT_VOLUME}
              step={5}
              value={settings.volume}
              aria-label={`Volume de ${subject}`}
              onChange={(event) => update({ volume: Number(event.target.value) })}
              style={{ display: 'block', width: '100%', marginTop: 6, accentColor: T.accent }}
            />
            <span style={{ display: 'flex', justifyContent: 'space-between', fontSize: 9.5, color: '#9aa0aa', marginTop: 2 }}>
              <span>0%</span>
              <span>100%</span>
              <span>{MAX_PARTICIPANT_VOLUME}%</span>
            </span>
            {settings.volume > 100 && (
              <span style={{ display: 'block', fontSize: 10, color: '#f0b232', marginTop: 5, lineHeight: 1.4 }}>
                {boostOk
                  ? 'Acima de 100% o som é amplificado e pode distorcer.'
                  : 'Nesta plataforma o áudio da chamada não amplifica acima de 100%: o som fica no volume normal.'}
              </span>
            )}
          </label>

          {callDeafened && (
            <div style={{ fontSize: 10.5, color: '#ff9c9c', marginTop: 6, lineHeight: 1.4 }}>
              Você está ensurdecido — o áudio está mudo até desativar.
            </div>
          )}
        </div>
      )}
    </div>
  )
}
