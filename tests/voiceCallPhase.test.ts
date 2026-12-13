import test from 'node:test'
import assert from 'node:assert/strict'

import {
  aguardandoResposta,
  canalDeVozSozinho,
  faseExibida,
  outrosNaChamada,
} from '../src/services/voiceCallPhase.ts'
import { nextCallPhase } from '../src/services/callPhases.ts'

const ME = 'aaaaaaaaaaaa'
const OUTRO = 'bbbbbbbbbbbb'

test('sozinho num canal de voz não fica "Conectando…" para sempre', () => {
  const input = {
    callId: 'voice-comunidade-canal',
    phase: 'connecting',
    participants: [{ fp: ME }],
    myFp: ME,
  }
  assert.equal(outrosNaChamada(input), 0)
  assert.equal(canalDeVozSozinho(input), true, 'não há par para negociar')
  assert.equal(faseExibida(input), 'connected', 'quem entrou no canal já está na chamada')
  assert.equal(aguardandoResposta(input), false, 'canal de voz não é discagem 1:1')
})

test('com outra pessoa no canal a fase real manda (conectando é honesto)', () => {
  const input = {
    callId: 'voice-c-c',
    phase: 'connecting',
    participants: [{ fp: ME }, { fp: OUTRO }],
    myFp: ME,
  }
  assert.equal(outrosNaChamada(input), 1)
  assert.equal(canalDeVozSozinho(input), false)
  assert.equal(faseExibida(input), 'connecting', 'há par: conectar é trabalho de verdade')
})

test('DM aguardando resposta é "Chamando…", não "Conectando…" nem "sem rota"', () => {
  const input = {
    callId: 'call-abc-123',
    phase: 'connecting',
    participants: [{ fp: ME }],
    invited: [{ fp: OUTRO }],
    myFp: ME,
  }
  assert.equal(canalDeVozSozinho(input), false, 'só canal de voz usa a regra')
  assert.equal(aguardandoResposta(input), true, 'ninguém atendeu ainda')
  assert.equal(faseExibida(input), 'outgoing', 'é uma discagem esperando o outro lado')
})

test('fase outgoing é sempre preservada, com ou sem convidado', () => {
  assert.equal(faseExibida({ callId: 'call-x', phase: 'outgoing', myFp: ME }), 'outgoing')
  assert.equal(
    faseExibida({ callId: 'call-x', phase: 'outgoing', invited: [{ fp: OUTRO }], myFp: ME }),
    'outgoing',
  )
})

test('depois de call_accepted a 1:1 volta a mostrar "Conectando…"', () => {
  const input = {
    callId: 'call-abc-123',
    phase: 'connecting',
    participants: [{ fp: ME }],
    invited: [{ fp: OUTRO }],
    myFp: ME,
    accepted: true,
  }
  assert.equal(aguardandoResposta(input), false, 'o outro lado já atendeu')
  assert.equal(faseExibida(input), 'connecting')
})

test('sala coletiva sozinha já é estar nela, mesmo em connecting', () => {
  const input = {
    callId: 'call-grupo',
    phase: 'connecting',
    participants: [{ fp: ME }],
    invited: [{ fp: OUTRO }, { fp: 'cccccccccccc' }],
    myFp: ME,
    collective: true,
  }
  assert.equal(aguardandoResposta(input), false, 'grupo não é discagem 1:1')
  assert.equal(faseExibida(input), 'connected')
})

test('timeout do ring termina em failed, sem "Conectando…" eterno', () => {
  const durante = {
    callId: 'call-abc-123',
    phase: 'outgoing',
    participants: [{ fp: ME }],
    invited: [{ fp: OUTRO }],
    myFp: ME,
  }
  assert.equal(faseExibida(durante), 'outgoing')
  const depois = { ...durante, phase: nextCallPhase('outgoing', 'reconnect-timeout') }
  assert.equal(depois.phase, 'failed')
  assert.equal(faseExibida(depois), 'failed', 'o prazo encerra a discagem')
})

test('chamada recebida preserva "Recebendo chamada"', () => {
  assert.equal(faseExibida({ callId: 'call-x', phase: 'incoming', myFp: ME }), 'incoming')
  assert.equal(aguardandoResposta({ callId: 'call-x', phase: 'incoming', myFp: ME }), false)
})

test('entrar no canal depois que o outro saiu volta a ser sozinho', () => {
  const comAlguem = {
    callId: 'voice-c-c',
    phase: 'connected',
    participants: [{ fp: ME }, { fp: OUTRO }],
    myFp: ME,
  }
  assert.equal(canalDeVozSozinho(comAlguem), false)
  const sozinho = { ...comAlguem, participants: [{ fp: ME }] }
  assert.equal(outrosNaChamada(sozinho), 0)
  assert.equal(faseExibida(sozinho), 'connected')
})

test('entrada inválida não quebra nem inventa fase', () => {
  assert.equal(outrosNaChamada({}), 0)
  assert.equal(canalDeVozSozinho({}), false)
  assert.equal(aguardandoResposta({}), false)
  assert.equal(faseExibida({}), 'idle')
  assert.equal(faseExibida({ phase: 'connected' }), 'connected')
})

test('sozinho no canal depois de uma queda também não fica "Reconectando…"', () => {
  const input = {
    callId: 'voice-comunidade-canal',
    phase: 'reconnecting',
    participants: [{ fp: ME }],
    myFp: ME,
  }
  assert.equal(canalDeVozSozinho(input), true, 'não há par para reconectar')
  assert.equal(faseExibida(input), 'connected', 'quem está sozinho no canal já está nele')
})

test('participante sem fp não conta como par', () => {
  const input = {
    callId: 'voice-c-c',
    phase: 'connecting',
    participants: [{ fp: '' }, { fp: null }, {}],
    myFp: ME,
  }
  assert.equal(outrosNaChamada(input), 0)
  assert.equal(canalDeVozSozinho(input), true)
})
