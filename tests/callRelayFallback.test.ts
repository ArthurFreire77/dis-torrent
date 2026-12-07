import test from 'node:test'
import assert from 'node:assert/strict'

import { shouldFallbackToRelay, shouldDropRelayAfterIceRecovered, relayCoversVideo } from '../src/services/callRelayFallback.ts'

const base = { relayActive: false, relaySupported: true, phase: 'connecting', relayManual: false }

test('ICE ruim nunca liga relay automaticamente', () => {
  for (const phase of ['outgoing', 'connecting', 'reconnecting', 'connected']) {
    assert.equal(shouldFallbackToRelay({ ...base, phase }), false, `fase ${phase}`)
  }
})

test('relay permanece desligado com ou sem suporte de mídia', () => {
  assert.equal(shouldFallbackToRelay({ ...base, relaySupported: false }), false)
  assert.equal(shouldFallbackToRelay({ ...base, relayManual: true }), false)
  assert.equal(shouldFallbackToRelay({ ...base, relayActive: true }), false)
})

test('relay legado some quando o ICE volta; escolha manual permanece', () => {
  assert.equal(shouldDropRelayAfterIceRecovered({ relayActive: true, relayManual: false }), true)
  assert.equal(shouldDropRelayAfterIceRecovered({ relayActive: true, relayManual: true }), false)
  assert.equal(shouldDropRelayAfterIceRecovered({ relayActive: false, relayManual: false }), false)
})

test('a rota manual de reserva carrega só áudio — nunca promete vídeo', () => {
  assert.equal(relayCoversVideo(), false)
})
