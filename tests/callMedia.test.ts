import test from 'node:test'
import assert from 'node:assert/strict'
import {
  applyMuteToAudioStreams,
  applyRemoteVideoActivity,
  pickCallVideoTransceiver,
  setCallVideoSending,
  type CallVideoDirection,
} from '../src/services/callMedia.ts'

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

test('câmera usa a m-line de vídeo negociada, não a transceiver órfã', () => {
  const orfa = { mid: null, direction: 'recvonly' as CallVideoDirection, receiver: { track: { kind: 'video' } } }
  const negociada = { mid: '1', direction: 'recvonly' as CallVideoDirection, receiver: { track: { kind: 'video' } } }
  assert.equal(pickCallVideoTransceiver([orfa, negociada]), negociada)
})

test('transceiver de vídeo com track local vence na escolha', () => {
  const recebida = { mid: '1', direction: 'recvonly' as CallVideoDirection, receiver: { track: { kind: 'video' } } }
  const enviando = { mid: '2', direction: 'sendrecv' as CallVideoDirection, sender: { track: { kind: 'video' } } }
  assert.equal(pickCallVideoTransceiver([recebida, enviando]), enviando)
})

test('sem transceiver de vídeo devolve null, sem inventar m-line', () => {
  const audio = { mid: '0', direction: 'sendrecv' as CallVideoDirection, sender: { track: { kind: 'audio' } } }
  assert.equal(pickCallVideoTransceiver([audio]), null)
  assert.equal(pickCallVideoTransceiver([]), null)
})

test('flags de vídeo remoto seguem a track, mesmo com stream remesclado', () => {
  const cameraTrack = { id: 'cam-1' }
  const screenTrack = { id: 'scr-1' }
  const p: {
    stream: { getVideoTracks: () => Array<{ id?: string }> }
    screenStream: { getVideoTracks: () => Array<{ id?: string }> }
    cameraOn?: boolean
    sharing?: boolean
  } = {
    stream: { getVideoTracks: () => [cameraTrack] },
    screenStream: { getVideoTracks: () => [screenTrack] },
  }
  assert.equal(applyRemoteVideoActivity(p, 'cam-1', true), true)
  assert.equal(p.cameraOn, true)
  assert.equal(p.sharing, undefined, 'track de tela não mexe na câmera')
  assert.equal(applyRemoteVideoActivity(p, 'cam-1', true), false, 'sem mudança real não redesenha')
  assert.equal(applyRemoteVideoActivity(p, 'scr-1', true), true)
  assert.equal(p.sharing, true)
  assert.equal(applyRemoteVideoActivity(p, 'outra', true), false, 'track desconhecida é ignorada')
})
