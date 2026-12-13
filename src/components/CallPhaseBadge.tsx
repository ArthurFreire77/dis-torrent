import { CALL_PHASE_LABELS, type CallPhase } from '../services/callPhases'

import { themedPalette } from '../shared/theme'

const t = themedPalette({
  accent: '#5865f2',
  green: '#23a559',
  yellow: '#f0b232',
  red: '#f23f42',
  link: '#00a8fc',
})

function formatDuration(nowMs: number, startAt: number): string {
  const total = Math.max(0, Math.floor((nowMs - startAt) / 1000))
  const mm = String(Math.floor(total / 60)).padStart(2, '0')
  const ss = String(total % 60).padStart(2, '0')
  return `${mm}:${ss}`
}

export default function CallPhaseBadge({ phase, startAt, nowMs, mediaLive, ringing, noRoute }: {
  phase: CallPhase
  startAt: number
  nowMs: number
  mediaLive?: boolean
  ringing?: boolean
  /** Sem par ICE selecionado: o rótulo não pode prometer conexão eterna. */
  noRoute?: boolean
}) {
  if (phase === 'idle') return null

  let background = t.red
  let color = '#fff'
  let text = CALL_PHASE_LABELS[phase]
  let hint = text
  if (noRoute === true && (phase === 'connecting' || phase === 'reconnecting')) {
    background = t.red
    text = 'Sem rota de mídia'
    hint = 'Nenhum par ICE selecionado: as redes não abriram um caminho P2P. O app continua tentando; use "Tentar de novo", configure um TURN ou ative o modo compatibilidade nos dois lados.'
  } else if (phase === 'connected') {
    background = t.green
    text = `Conectado • ${formatDuration(nowMs, startAt)}`
    if (mediaLive === false) {
      background = t.yellow
      color = '#000'
      text = `Conectado sem mídia • ${formatDuration(nowMs, startAt)}`
    }
  } else if (phase === 'outgoing') {
    background = t.accent
    text = ringing ? 'Chamando…' : 'Discando…'
  } else if (phase === 'incoming') {
    background = t.accent
    text = 'Recebendo chamada'
  } else if (phase === 'connecting') {
    background = t.link
    text = 'Conectando…'
  } else if (phase === 'reconnecting') {
    background = t.yellow
    color = '#000'
    text = 'Reconectando…'
  }

  return (
    <span
      title={hint}
      aria-live="polite"
      style={{
        borderRadius: 99,
        padding: '3px 10px',
        fontSize: 11,
        fontWeight: 800,
        color,
        background,
      }}
    >
      {text}
    </span>
  )
}
