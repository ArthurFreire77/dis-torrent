import test from 'node:test'
import assert from 'node:assert/strict'
import {
  nextCallPhase,
  CALL_PHASE_LABELS,
  CALL_RING_STALE_MS,
  CALL_SETUP_STALE_MS,
  CALL_SILENCE_STALE_MS,
  isCallPhaseActive,
  isMediaPhase,
  staleCallReason,
  type CallLivenessInput,
  type CallPhase,
  type CallEvent,
} from '../src/services/callPhases.ts'

const ALL_PHASES: CallPhase[] = [
  'idle', 'outgoing', 'incoming', 'connecting', 'connected',
  'reconnecting', 'ended', 'rejected', 'failed', 'missed',
]

test('idle: dial → outgoing; ring → incoming; demais eventos → idle', () => {
  assert.equal(nextCallPhase('idle', 'dial'), 'outgoing')
  assert.equal(nextCallPhase('idle', 'ring'), 'incoming')
  const others: CallEvent[] = ['accept', 'signal', 'media-connected', 'ice-failed', 'hangup']
  for (const ev of others) {
    assert.equal(nextCallPhase('idle', ev), 'idle', `idle + ${ev}`)
  }
})

test('outgoing: accept/signal → connecting; recusa/desligar → terminais', () => {
  assert.equal(nextCallPhase('outgoing', 'accept'), 'connecting')
  assert.equal(nextCallPhase('outgoing', 'signal'), 'connecting')
  assert.equal(nextCallPhase('outgoing', 'remote-reject'), 'rejected')
  assert.equal(nextCallPhase('outgoing', 'hangup'), 'ended')
  assert.equal(nextCallPhase('outgoing', 'remote-ended'), 'ended')
  assert.equal(nextCallPhase('outgoing', 'media-connected'), 'connected')
  assert.equal(nextCallPhase('outgoing', 'ice-failed'), 'reconnecting')
  assert.equal(nextCallPhase('outgoing', 'reconnect-timeout'), 'failed')
})

test('incoming: accept → connecting; hangup → rejected; remote-ended → missed; ice-failed → incoming', () => {
  assert.equal(nextCallPhase('incoming', 'accept'), 'connecting')
  assert.equal(nextCallPhase('incoming', 'hangup'), 'rejected')
  assert.equal(nextCallPhase('incoming', 'remote-ended'), 'missed')
  assert.equal(nextCallPhase('incoming', 'ice-failed'), 'incoming')
  assert.equal(nextCallPhase('incoming', 'reconnect-timeout'), 'missed')
})

test('connecting: media-connected → connected; remote-ended/hangup → ended', () => {
  assert.equal(nextCallPhase('connecting', 'media-connected'), 'connected')
  assert.equal(nextCallPhase('connecting', 'remote-ended'), 'ended')
  assert.equal(nextCallPhase('connecting', 'hangup'), 'ended')
})

test('connecting: ice-failed → reconnecting (senão o watchdog de CGNAT é no-op e trava em Conectando…)', () => {
  assert.equal(nextCallPhase('connecting', 'ice-failed'), 'reconnecting')
  assert.equal(nextCallPhase('connecting', 'signal'), 'connecting')
  assert.equal(nextCallPhase('connecting', 'accept'), 'connecting')
  assert.equal(nextCallPhase('reconnecting', 'ice-failed'), 'reconnecting')
})

test('connecting: reconnect-timeout → failed (senão o watchdog desiste e a tela fica em "Conectando…")', () => {
  assert.equal(nextCallPhase('connecting', 'reconnect-timeout'), 'failed')
  assert.equal(isCallPhaseActive(nextCallPhase('connecting', 'reconnect-timeout')), false)
})

test('CGNAT: o caminho connecting → terminating é TERMINAL (nada de "Conectando…" infinito)', () => {
  let p: CallPhase = 'connecting'
  p = nextCallPhase(p, 'ice-failed')
  assert.equal(p, 'reconnecting')
  p = nextCallPhase(p, 'ice-failed')
  assert.equal(p, 'reconnecting', 'ICE repetido não abre novo ciclo')
  p = nextCallPhase(p, 'reconnect-timeout')
  assert.equal(p, 'failed')
  assert.equal(nextCallPhase(p, 'ice-failed'), 'failed')
  assert.equal(isCallPhaseActive(p), false)
})

test('connected: ice-failed → reconnecting; remote-ended/hangup → ended; signal não muda', () => {
  assert.equal(nextCallPhase('connected', 'ice-failed'), 'reconnecting')
  assert.equal(nextCallPhase('connected', 'remote-ended'), 'ended')
  assert.equal(nextCallPhase('connected', 'hangup'), 'ended')
  assert.equal(nextCallPhase('connected', 'signal'), 'connected')
})

test('reconnecting: mídia volta → connected; timeout → failed; terminais; peer-online mantém', () => {
  assert.equal(nextCallPhase('reconnecting', 'media-connected'), 'connected')
  assert.equal(nextCallPhase('reconnecting', 'media-reconnected'), 'connected')
  assert.equal(nextCallPhase('reconnecting', 'reconnect-timeout'), 'failed')
  assert.equal(nextCallPhase('reconnecting', 'remote-ended'), 'ended')
  assert.equal(nextCallPhase('reconnecting', 'hangup'), 'ended')
  assert.equal(nextCallPhase('reconnecting', 'peer-online' as CallEvent), 'reconnecting')
})

test('terminais (ended/rejected/failed/missed): nenhum evento reabre', () => {
  const terminals: CallPhase[] = ['ended', 'rejected', 'failed', 'missed']
  const events: CallEvent[] = ['dial', 'accept', 'media-connected']
  for (const st of terminals) {
    for (const ev of events) {
      assert.equal(nextCallPhase(st, ev), st, `${st} + ${ev}`)
    }
  }
})

test('isCallPhaseActive: true só nas fases de overlay aberto', () => {
  const active: CallPhase[] = ['outgoing', 'incoming', 'connecting', 'connected', 'reconnecting']
  const inactive: CallPhase[] = ['idle', 'ended', 'rejected', 'failed', 'missed']
  for (const p of active) assert.equal(isCallPhaseActive(p), true, `ativo: ${p}`)
  for (const p of inactive) assert.equal(isCallPhaseActive(p), false, `inativo: ${p}`)
  assert.equal(active.length + inactive.length, ALL_PHASES.length)
})

test('isMediaPhase: true só em connecting/connected/reconnecting', () => {
  const media: CallPhase[] = ['connecting', 'connected', 'reconnecting']
  const notMedia: CallPhase[] = ['idle', 'outgoing', 'incoming', 'ended', 'rejected', 'failed', 'missed']
  for (const p of media) assert.equal(isMediaPhase(p), true, `mídia: ${p}`)
  for (const p of notMedia) assert.equal(isMediaPhase(p), false, `sem mídia: ${p}`)
})

test('CALL_PHASE_LABELS: 10 fases cobertas, vazio só em idle', () => {
  assert.equal(Object.keys(CALL_PHASE_LABELS).length, 10)
  for (const p of ALL_PHASES) {
    assert.ok(p in CALL_PHASE_LABELS, `falta label para ${p}`)
    if (p === 'idle') assert.equal(CALL_PHASE_LABELS[p], '')
    else assert.notEqual(CALL_PHASE_LABELS[p], '', `label vazio em ${p}`)
  }
})

test('relay-only sai de outgoing quando o áudio sobe', () => {
  assert.equal(nextCallPhase('outgoing', 'relay-audio-live'), 'connected')
})
test('relay-only sai de connecting quando o áudio toca', () => {
  assert.equal(nextCallPhase('connecting', 'relay-audio-live'), 'connected')
})
test('relay-audio-live tira de reconnecting também', () => {
  assert.equal(nextCallPhase('reconnecting', 'relay-audio-live'), 'connected')
})
test('relay-audio-live não mexe em connected nem em terminais', () => {
  assert.equal(nextCallPhase('connected', 'relay-audio-live'), 'connected')
  assert.equal(nextCallPhase('ended', 'relay-audio-live'), 'ended')
  assert.equal(nextCallPhase('rejected', 'relay-audio-live'), 'rejected')
  assert.equal(nextCallPhase('idle', 'relay-audio-live'), 'idle')
})

function liveness(over: Partial<CallLivenessInput> = {}): CallLivenessInput {
  return {
    phase: 'connected',
    accepted: true,
    ageMs: 60_000,
    phaseAgeMs: 60_000,
    remoteParticipants: 1,
    collective: false,
    hasMediaPair: true,
    mediaPairLive: true,
    lastPeerProofAt: 1_000,
    nowMs: 6_000,
    ...over,
  }
}

test('stale: toque antigo sem aceite é liberado, recente não', () => {
  assert.equal(staleCallReason(liveness({
    phase: 'incoming', accepted: false, ageMs: CALL_RING_STALE_MS + 1, lastPeerProofAt: null,
  })), 'toque antigo sem aceite')
  assert.equal(staleCallReason(liveness({
    phase: 'incoming', accepted: false, ageMs: CALL_RING_STALE_MS - 1, lastPeerProofAt: null,
  })), null)
})

test('stale: discagem sem aceite nem participante não bloqueia para sempre', () => {
  assert.equal(staleCallReason(liveness({
    phase: 'outgoing', accepted: false, remoteParticipants: 0, ageMs: CALL_RING_STALE_MS + 1,
  })), 'discagem antiga sem aceite nem participante')
  assert.equal(staleCallReason(liveness({
    phase: 'outgoing', accepted: false, remoteParticipants: 0, ageMs: CALL_RING_STALE_MS - 1,
  })), null)
  assert.equal(staleCallReason(liveness({
    phase: 'connecting', accepted: true, remoteParticipants: 1, ageMs: CALL_RING_STALE_MS + 1,
  })), null)
})

test('stale: sala persistente nunca é encerrada pela heurística', () => {
  for (const phase of ['incoming', 'outgoing', 'connecting', 'connected', 'reconnecting'] as CallPhase[]) {
    assert.equal(staleCallReason(liveness({
      phase, collective: true, ageMs: 7 * 24 * 60 * 60_000, phaseAgeMs: 7 * 24 * 60 * 60_000,
      lastPeerProofAt: 1,
    })), null, `coletiva em ${phase}`)
  }
})

test('stale: conectada sem prova do peer há muito tempo é morta; com prova recente não', () => {
  const agora = 10 * 60_000 + 1_000
  assert.equal(staleCallReason(liveness({
    nowMs: agora, lastPeerProofAt: 500, phaseAgeMs: agora,
  })), 'sem prova de vida do outro lado há muito tempo')
  assert.equal(staleCallReason(liveness({
    nowMs: agora, lastPeerProofAt: agora - CALL_SILENCE_STALE_MS + 1, phaseAgeMs: agora,
  })), null)
})

test('stale: setup sem par de mídia ganha carência antes de ser considerado morto', () => {
  for (const phase of ['connecting', 'reconnecting'] as CallPhase[]) {
    assert.equal(staleCallReason(liveness({
      phase, hasMediaPair: false, mediaPairLive: false,
      phaseAgeMs: CALL_SETUP_STALE_MS - 1, lastPeerProofAt: null,
    })), null, `${phase} dentro da carência`)
    assert.equal(staleCallReason(liveness({
      phase, hasMediaPair: false, mediaPairLive: false,
      phaseAgeMs: CALL_SETUP_STALE_MS + 1, lastPeerProofAt: null,
    })), 'sem par de mídia', `${phase} depois da carência`)
  }
})

test('stale: conectada sem par de mídia ou sem outro participante é liberada', () => {
  assert.equal(staleCallReason(liveness({
    hasMediaPair: false, phaseAgeMs: CALL_SETUP_STALE_MS + 1,
  })), 'conectada sem conexão de mídia')
  assert.equal(staleCallReason(liveness({
    remoteParticipants: 0, phaseAgeMs: CALL_SETUP_STALE_MS + 1,
  })), 'conectada sem outro participante')
})

test('stale: mídia nativa não é julgada por pacotes WebRTC', () => {
  for (const phase of ['connecting', 'connected', 'reconnecting'] as CallPhase[]) {
    assert.equal(staleCallReason(liveness({
      phase, nativeMedia: true, hasMediaPair: false, mediaPairLive: false,
      phaseAgeMs: 24 * 60 * 60_000, lastPeerProofAt: 1,
    })), null, `nativa em ${phase}`)
  }
})

test('stale: fases inativas nunca são consideradas presas', () => {
  for (const phase of ['idle', 'ended', 'rejected', 'failed', 'missed'] as CallPhase[]) {
    assert.equal(staleCallReason(liveness({ phase })), null, phase)
  }
})
