import test from 'node:test'
import assert from 'node:assert/strict'
import { applyMuteToAudioStreams, setCallVideoSending, type CallVideoDirection } from '../src/services/callMedia.ts'

function transceiver(direction: CallVideoDirection) {
  return { direction }
}

test('regressão: compartilhar tela promove vídeo recvonly para sendrecv', () => {
  const video = transceiver('recvonly')
  assert.equal(setCallVideoSending(video, true), true)
  assert.equal(video.direction, 'sendrecv')
})

test('regressão: transceiver inactive também é promovido ao enviar câmera ou tela', () => {
  const video = transceiver('inactive')
  assert.equal(setCallVideoSending(video, true), true)
  assert.equal(video.direction, 'sendrecv')
})

test('regressão: parar vídeo local preserva a recepção remota', () => {
  const video = transceiver('sendrecv')
  assert.equal(setCallVideoSending(video, false), true)
  assert.equal(video.direction, 'recvonly')
})

test('direção não muda quando o estado de envio já está aplicado', () => {
  const video = transceiver('sendrecv')
  assert.equal(setCallVideoSending(video, true), false)
  assert.equal(video.direction, 'sendrecv')
})

test('mute alcança microfone, relay e trilha mixada sem repetir streams', () => {
  const mic = { enabled: true }
  const efeito = { enabled: true }
  const cru = { getAudioTracks: () => [mic] }
  const mixada = { getAudioTracks: () => [efeito] }
  applyMuteToAudioStreams([cru, cru, mixada, null], true)
  assert.equal(mic.enabled, false)
  assert.equal(efeito.enabled, false)
  applyMuteToAudioStreams([cru, mixada], false)
  assert.equal(mic.enabled, true)
  assert.equal(efeito.enabled, true)
})
