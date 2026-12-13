import { isCollectiveRoom } from './callRoomRules.ts'

/**
 * Estado honesto de uma chamada.
 *
 * Entrar num canal de voz sozinho não é "conectar com alguém": não existe par
 * para negociar. O mesmo vale para uma sala de grupo persistente. Já uma
 * chamada 1:1 esperando resposta não é "Conectando…" nem "sem rota": é uma
 * discagem aguardando o outro lado atender.
 */

export interface VoiceCallPhaseInput {
  callId?: string | null
  phase?: string | null
  participants?: Array<{ fp?: string | null }> | null
  myFp?: string | null
  /** Sala persistente (canal voice-*, grupo/servidor): sozinho já é estar nela. */
  collective?: boolean
  invited?: Array<{ fp?: string | null }> | null
  /** O outro lado atendeu (call_accepted) ou deu prova de par. */
  accepted?: boolean
  ringing?: boolean
}

/** Quantos participantes além de mim estão na chamada. */
export function outrosNaChamada(input: VoiceCallPhaseInput): number {
  const me = typeof input.myFp === 'string' ? input.myFp : ''
  return (Array.isArray(input.participants) ? input.participants : [])
    .filter((p) => typeof p?.fp === 'string' && p.fp && p.fp !== me)
    .length
}

function fpsList(value: Array<{ fp?: string | null }> | null | undefined): string[] {
  return (Array.isArray(value) ? value : [])
    .map((item) => (typeof item?.fp === 'string' ? item.fp : ''))
    .filter((fp): fp is string => fp.length > 0)
}

function salaColetiva(input: VoiceCallPhaseInput): boolean {
  if (typeof input.collective === 'boolean') return input.collective
  return isCollectiveRoom({
    callId: typeof input.callId === 'string' ? input.callId : '',
    participants: fpsList(input.participants),
    invited: fpsList(input.invited),
  })
}

/**
 * Um canal de voz sozinho já está "na chamada": não há o que conectar.
 * Devolve `true` só quando é canal de voz, a fase é `connecting`/`reconnecting`
 * e não há par.
 */
export function canalDeVozSozinho(input: VoiceCallPhaseInput): boolean {
  const callId = typeof input.callId === 'string' ? input.callId : ''
  if (!callId.startsWith('voice-')) return false
  if (input.phase !== 'connecting' && input.phase !== 'reconnecting') return false
  return outrosNaChamada(input) === 0
}

/**
 * Zero pares numa chamada 1:1: é discagem esperando atender, não negociação.
 * `accepted` é a prova de que o outro lado já entrou na chamada.
 */
export function aguardandoResposta(input: VoiceCallPhaseInput): boolean {
  const fase = typeof input.phase === 'string' ? input.phase : ''
  if (fase !== 'outgoing' && fase !== 'connecting' && fase !== 'reconnecting') return false
  if (outrosNaChamada(input) !== 0) return false
  if (salaColetiva(input)) return false
  return input.accepted !== true
}

/** Fase exibida: nunca "Conectando…" antes de o outro lado atender. */
export function faseExibida(input: VoiceCallPhaseInput): string {
  const fase = typeof input.phase === 'string' ? input.phase : ''
  if (!fase) return 'idle'
  if (fase === 'outgoing' || fase === 'incoming') return fase
  if (canalDeVozSozinho(input)) return 'connected'
  if ((fase === 'connecting' || fase === 'reconnecting') && outrosNaChamada(input) === 0) {
    if (salaColetiva(input)) return 'connected'
    if (aguardandoResposta(input)) return 'outgoing'
  }
  return fase
}
