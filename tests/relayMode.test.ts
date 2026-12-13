import assert from 'node:assert/strict'
import test from 'node:test'
import {
  applyRelayModeInfo,
  filterRelayIceServers,
  getRelayModeSnapshot,
  isDirectOnlyMode,
  isDirectOnlyState,
  subscribeRelayMode,
} from '../src/services/relayMode.ts'
import { buildDiagReport } from '../src/services/connectionDiagnostics.ts'

const auto = { mode: 'auto' as const, effective_mode: 'auto' as const, relay_enabled: true, reason: null }
const direct = { mode: 'direct' as const, effective_mode: 'direct' as const, relay_enabled: false, reason: null }

test('modo somente direto remove TURN e mantém STUN', () => {
  applyRelayModeInfo(direct)
  assert.equal(isDirectOnlyMode(), true)
  assert.equal(getRelayModeSnapshot().relay_enabled, false)

  const filtrados = filterRelayIceServers([
    { urls: 'turn:relay.invalid:3478' },
    { urls: 'stun:stun.invalid:3478' },
    { urls: 'turns:relay.invalid:5349' },
  ])
  assert.deepEqual(filtrados.map((s) => String(s.urls)), ['stun:stun.invalid:3478'])
  applyRelayModeInfo(auto)
  assert.equal(isDirectOnlyMode(), false)
})

test('anonymity mantém relay mesmo com preferência salva como direto', () => {
  applyRelayModeInfo({ mode: 'direct', effective_mode: 'anonymity', relay_enabled: true, reason: 'proxy/Tor' })
  assert.equal(isDirectOnlyMode(), false)
  const mantidos = filterRelayIceServers([{ urls: 'turn:relay.invalid:3478' }])
  assert.equal(mantidos.length, 1, 'proxy/Tor usa o relay pelo proxy; o filtro não pode remover')
  applyRelayModeInfo(auto)
})

test('espelho local direto vale antes da resposta do motor', () => {
  assert.equal(isDirectOnlyState({ mode: 'direct', effective_mode: 'auto', loaded: false }), true)
  assert.equal(isDirectOnlyState({ mode: 'auto', effective_mode: 'auto', loaded: false }), false)
  assert.equal(isDirectOnlyState({ mode: 'direct', effective_mode: 'auto', loaded: true }), false)
})

test('assinantes são avisados quando o modo muda', () => {
  let hits = 0
  const off = subscribeRelayMode(() => { hits += 1 })
  applyRelayModeInfo(direct)
  applyRelayModeInfo(auto)
  off()
  applyRelayModeInfo(auto)
  assert.equal(hits, 2)
})

test('relatório de diagnóstico mostra relay desligado', () => {
  const report = buildDiagReport({
    version: '1.1.78-pre-alpha',
    fp: 'fp',
    nickname: 'Teste',
    state: 'CONNECTED',
    onlinePeers: 0,
    listenPort: 51413,
    peers: [],
    legs: [],
    legsError: null,
    netDiag: null,
    kind: 'native',
    redactSensitive: true,
    relayMode: direct,
  })
  assert.match(report, /relay: direct \(desligado\)/)
})
