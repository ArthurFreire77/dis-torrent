import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { build } from 'esbuild'

async function loadManager(): Promise<any> {
  const result = await build({
    entryPoints: ['src/services/callManager.ts'], bundle: true, write: false,
    format: 'esm', platform: 'node', target: 'node22',
    plugins: [{
      name: 'presence-stub',
      setup(builder) {
        builder.onResolve({ filter: /^\.\/index$/ }, args => args.importer.endsWith('callManager.ts')
          ? { path: 'services', namespace: 'presence' }
          : undefined)
        builder.onLoad({ filter: /.*/, namespace: 'presence' }, () => ({
          contents: `
            const provider = {
              calls: { offer: [], answer: [], ice: [] },
              voiceStates: async () => [],
              peersList: async () => [],
              networkStatus: async () => ({ state: 'ONLINE' }),
            }
            globalThis.__callTestProvider = provider
            const record = (bucket) => async (...args) => { provider.calls[bucket].push(args) }
            export const services = {
              voiceMediaAvailable: async () => false,
              callIce: record('ice'),
              callOffer: record('offer'),
              callAnswer: record('answer'),
              callRingRetry: async () => {},
              callEnd: async () => {},
              callLeave: async () => {},
              voiceLeave: async () => {},
              voiceStates: (...args) => provider.voiceStates(...args),
              peersList: (...args) => provider.peersList(...args),
              networkStatus: (...args) => provider.networkStatus(...args),
              subscribe: () => () => {},
            }
          `, loader: 'ts',
        }))
      },
    }],
  })
  return import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString('base64')}`)
}

const { CallManager } = await loadManager()
const provider = (globalThis as any).__callTestProvider

const SDP = 'v=0\r\no=- 0 0 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\n'
const offerSdp = JSON.stringify({ type: 'offer', sdp: SDP })
const answerSdp = JSON.stringify({ type: 'answer', sdp: SDP })
const CALL_ID = 'voice-community-channel'

function makeManager(): any {
  const manager: any = new CallManager(() => ({ fingerprint: 'me', nickname: 'Eu' }))
  manager.myFp = 'me'
  return manager
}

function voiceState(phase = 'connecting', participants = [{ fp: 'me', nickname: 'Eu' }]): any {
  return {
    callId: CALL_ID, kind: 'voice', convId: 'channel', phase,
    muted: false, deafened: false, cameraOn: false, sharing: false, startAt: Date.now(),
    participants,
  }
}

function clearCalls(): void {
  provider.calls.offer.length = 0
  provider.calls.answer.length = 0
  provider.calls.ice.length = 0
}

test('saída remove tudo e avisa uma única vez', () => {
  const manager: any = new CallManager(() => ({ fingerprint: 'me', nickname: 'Eu' }))
  manager.myFp = 'me'
  manager.state = {
    callId: 'voice-community-channel', kind: 'voice', convId: 'channel', phase: 'connected',
    muted: false, deafened: false, cameraOn: false, sharing: false, startAt: Date.now(),
    participants: [{ fp: 'peer', nickname: 'Bob', muted: false }],
  }
  let closed = 0
  const pc = { close: () => { closed += 1 } }
  manager.pcs.set('peer', pc)
  manager.voiceAudioSenders.set(pc, {})
  manager.fxSenders.set(pc, {})
  manager.screenAudioSenders.set(pc, {})
  manager.nativeVideoSeqs.set('peer', 100)
  manager.pendingVoiceJoins.set(manager.state.callId, new Set(['peer']))
  manager.pendingVoiceStates.set(manager.state.callId, new Map([['peer', { muted: true, deafened: false }]]))
  const notices: string[] = []
  manager.onCallNotice = (message: string) => notices.push(message)

  assert.equal(manager.removePeerEverywhere(manager.state.callId, 'peer'), 'Bob')
  assert.equal(manager.removePeerEverywhere(manager.state.callId, 'peer'), null)
  assert.equal(closed, 1)
  assert.equal(manager.state.participants.length, 0)
  assert.equal(manager.nativeVideoSeqs.has('peer'), false)
  assert.equal(manager.pendingVoiceJoins.get(manager.state.callId).size, 0)
  assert.equal(manager.pendingVoiceStates.get(manager.state.callId).size, 0)
  assert.deepEqual(notices, ['Bob saiu da chamada'])
})

test('voice_left antes do estado cancela entrada e estado pendente', () => {
  const manager: any = new CallManager(() => ({ fingerprint: 'me', nickname: 'Eu' }))
  manager.pendingVoiceJoins.set('voice-c-ch', new Set(['peer']))
  manager.pendingVoiceStates.set('voice-c-ch', new Map([['peer', { muted: true, deafened: true }]]))
  manager.onVoiceParticipantLeft('voice-c-ch', 'peer')
  assert.equal(manager.pendingVoiceJoins.get('voice-c-ch').size, 0)
  assert.equal(manager.pendingVoiceStates.get('voice-c-ch').size, 0)
})

test('offer de canal adiciona peer desconhecido sem esperar voice_joined', async () => {
  const manager = makeManager()
  manager.state = voiceState()
  manager.acceptedCalls.add(CALL_ID)
  await manager.handleOffer('peer1', CALL_ID, offerSdp)
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer1'))
})

test('answer aplicada em canal adiciona peer desconhecido', async () => {
  const manager = makeManager()
  manager.state = voiceState()
  let signalingState = 'have-local-offer'
  let remoteDescription: any = null
  const pc = {
    get signalingState() { return signalingState },
    get remoteDescription() { return remoteDescription },
    connectionState: 'new',
    iceConnectionState: 'new',
    async setRemoteDescription(desc: any) { remoteDescription = desc; signalingState = 'stable' },
    async addIceCandidate() {},
  }
  manager.pcs.set('peer1', pc)
  await manager.handleAnswer('peer1', CALL_ID, answerSdp)
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer1'))
})

test('answer antecipada só sai da fila quando o PC aceita offer local', async () => {
  const manager = makeManager()
  manager.state = voiceState()
  manager.pendingAnswers.set('peer1', { callId: CALL_ID, sdp: answerSdp })
  let signalingState = 'stable'
  let remoteDescription: any = null
  let applied = 0
  const pc = {
    get signalingState() { return signalingState },
    get remoteDescription() { return remoteDescription },
    connectionState: 'new',
    iceConnectionState: 'new',
    async setRemoteDescription(desc: any) { applied += 1; remoteDescription = desc; signalingState = 'stable' },
    async addIceCandidate() {},
  }
  manager.pcs.set('peer1', pc)
  await manager.flushPendingAnswer('peer1', pc, CALL_ID)
  assert.equal(applied, 0)
  assert.equal(manager.pendingAnswers.has('peer1'), true)
  signalingState = 'have-local-offer'
  await manager.flushPendingAnswer('peer1', pc, CALL_ID)
  assert.equal(applied, 1)
  assert.equal(manager.pendingAnswers.has('peer1'), false)
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer1'))
})

test('ICE de chamada aceita também marca o peer como participante', async () => {
  const manager = makeManager()
  manager.state = voiceState()
  manager.acceptedCalls.add(CALL_ID)
  await manager.handleIce('peer1', CALL_ID, 'candidate:1 1 udp 1 127.0.0.1 5000 typ host', '0')
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer1'))
})

test('ontrack de canal anexa o stream e cria participante mesmo sem voice_joined', () => {
  const manager = makeManager()
  manager.state = voiceState()
  const pc: any = {
    signalingState: 'stable', connectionState: 'new', iceConnectionState: 'new',
    addEventListener() {}, close() {}, getSenders: () => [], getTransceivers: () => [],
    addTrack: () => ({ track: null, replaceTrack: async () => {} }),
    addTransceiver: () => ({ sender: { track: null, replaceTrack: async () => {} }, receiver: { track: null } }),
  }
  manager.pcs.set('peer1', pc)
  manager.wirePC(pc, 'peer1', CALL_ID)
  const track = { id: 'a1', kind: 'audio', readyState: 'live', enabled: true, muted: false, addEventListener() {} }
  const stream = {
    id: 's1', getTracks: () => [track], getVideoTracks: () => [], getAudioTracks: () => [track],
    addTrack() {}, removeTrack() {},
  }
  pc.ontrack({ streams: [stream], track })
  const participant = manager.state.participants.find((p: any) => p.fp === 'peer1')
  assert.ok(participant)
  assert.equal(participant.stream, stream)
})

test('fase connecting/reconnecting sobe para connected com evidência de ICE', () => {
  const manager = makeManager()
  manager.state = voiceState('connecting', [{ fp: 'me', nickname: 'Eu' }, { fp: 'peer', nickname: 'Peer' }])
  manager.state.accepted = true
  const pc: any = { connectionState: 'new', iceConnectionState: 'completed', signalingState: 'stable' }
  manager.pcs.set('peer', pc)
  manager.promoteFromPairEvidence(CALL_ID)
  assert.equal(manager.state.phase, 'connected')
  manager.state.phase = 'reconnecting'
  pc.iceConnectionState = 'connected'
  manager.promoteFromPairEvidence(CALL_ID)
  assert.equal(manager.state.phase, 'connected')
})

test('retryCallSignaling reenvia offer/answer e ICE enquanto não há par vivo', async () => {
  const manager = makeManager()
  manager.state = voiceState('connecting', [{ fp: 'me', nickname: 'Eu' }, { fp: 'peer', nickname: 'Peer' }])
  manager.state.accepted = true
  manager.acceptedCalls.add(CALL_ID)
  const pc: any = {
    signalingState: 'have-local-offer', connectionState: 'new', iceConnectionState: 'new',
    localDescription: { type: 'offer', sdp: 'v=0\r\na=ice-ufrag:uf1\r\n' },
    remoteDescription: null,
  }
  manager.pcs.set('peer', pc)
  manager.localIce.set('peer', [{
    candidate: 'candidate:1 1 udp 1 127.0.0.1 5000 typ host ufrag uf1',
    usernameFragment: 'uf1', sdpMid: '0',
  }])
  clearCalls()
  await manager.retryCallSignaling(CALL_ID)
  assert.equal(provider.calls.offer.length, 1)
  assert.equal(provider.calls.offer[0][0], 'peer')
  assert.equal(JSON.parse(provider.calls.offer[0][2]).type, 'offer')
  assert.ok(provider.calls.ice.some((a: any[]) => a[3] === '0' && String(a[2]).includes('candidate:1')))

  pc.signalingState = 'stable'
  pc.remoteDescription = { type: 'offer', sdp: 'v=0\r\n' }
  pc.localDescription = { type: 'answer', sdp: 'v=0\r\na=ice-ufrag:uf1\r\n' }
  clearCalls()
  await manager.retryCallSignaling(CALL_ID)
  assert.equal(provider.calls.answer.length, 1)
  assert.equal(JSON.parse(provider.calls.answer[0][2]).type, 'answer')
  assert.ok(provider.calls.ice.some((a: any[]) => a[3] === '0'))

  pc.connectionState = 'connected'
  clearCalls()
  await manager.retryCallSignaling(CALL_ID)
  assert.equal(provider.calls.offer.length, 0)
  assert.equal(provider.calls.answer.length, 0)
})

test('startMeshRepair liga retry de sinalização e stop limpa os dois timers', () => {
  const manager = makeManager()
  manager.state = voiceState()
  manager.startMeshRepair(CALL_ID)
  assert.ok(manager.repairTimer)
  assert.ok(manager.signalRetryTimer)
  manager.stopMeshRepair()
  assert.equal(manager.repairTimer, null)
  assert.equal(manager.signalRetryTimer, null)
})

test('reconciliação de roster mantém peer com PC vivo e remove ausente sem PC', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] })
  const manager = makeManager()
  manager.state = voiceState('connecting', [
    { fp: 'me', nickname: 'Eu' },
    { fp: 'vivo', nickname: 'Vivo' },
    { fp: 'fantasma', nickname: 'Fantasma' },
  ])
  manager.acceptedCalls.add(CALL_ID)
  let closed = 0
  manager.pcs.set('vivo', {
    connectionState: 'connected', iceConnectionState: 'connected',
    close() { closed += 1 },
  })
  provider.voiceStates = async () => []
  t.after(() => {
    manager.stopRosterReconcile()
    provider.voiceStates = async () => []
  })
  manager.startRosterReconcile(CALL_ID, 'c', 'ch')
  t.mock.timers.tick(10_000)
  await new Promise<void>((resolve) => setImmediate(resolve))
  const fps = manager.state.participants.map((p: any) => p.fp)
  assert.ok(fps.includes('vivo'))
  assert.equal(closed, 0)
  assert.equal(fps.includes('fantasma'), false)
})

test('atender chamada existente inicia reparo e retry e drena ofertas pendentes', () => {
  const src = readFileSync('src/services/callManager.ts', 'utf8')
  const aceite = src.slice(src.indexOf('private async acceptInboundInner'))
  const ramoInicio = aceite.indexOf('this.collectiveRoom = false')
  const i = aceite.lastIndexOf('if (this.state && this.state.callId === callId)', ramoInicio)
  const fim = aceite.indexOf('\n    if (!this.localStream) {', ramoInicio)
  assert.ok(i > 0 && fim > i)
  const bloco = aceite.slice(i, fim)
  assert.match(bloco, /this\.startQualityMonitor\(\)/)
  assert.match(bloco, /this\.startMeshRepair\(callId\)/)
  assert.match(bloco, /for \(const fp of alvos\)/)
})

test('canal de eventos do core comporta rajada de sinalização sem Lagged', () => {
  const lifecycle = readFileSync('distorrent-core/src/net/engine/lifecycle.rs', 'utf8')
  const canais = [...lifecycle.matchAll(/broadcast::channel\((\d+)\)/g)].map((m) => Number(m[1]))
  assert.ok(canais.length >= 2)
  assert.ok(canais.every((n) => n > 256))
})

function connectedState(callId: string, participants: any[]): any {
  return {
    callId, kind: 'voice', phase: 'connected', accepted: true,
    muted: false, deafened: false, cameraOn: false, sharing: false, startAt: Date.now(),
    participants,
  }
}

async function flushMicrotasks(): Promise<void> {
  await new Promise<void>((resolve) => setImmediate(resolve))
  await new Promise<void>((resolve) => setImmediate(resolve))
}

test('voice_left após peer_offline adia a remoção e preserva o PC', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const manager = makeManager()
  manager.state = connectedState(CALL_ID, [
    { fp: 'me', nickname: 'Eu' },
    { fp: 'peer', nickname: 'Peer' },
  ])
  let closed = 0
  manager.pcs.set('peer', {
    connectionState: 'connected', iceConnectionState: 'connected',
    close() { closed += 1 },
  })
  manager.onPeerGone('peer')
  assert.equal(manager.state.participants.find((p: any) => p.fp === 'peer').disconnected, true)
  manager.onVoiceParticipantLeft(CALL_ID, 'peer')
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer'))
  assert.equal(manager.pendingVoiceRemovals.has('peer'), true)
  assert.equal(closed, 0)
  t.mock.timers.tick(19_999)
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer'))
  t.mock.timers.tick(1)
  assert.equal(manager.state.participants.some((p: any) => p.fp === 'peer'), false)
  assert.equal(manager.pendingVoiceRemovals.size, 0)
  assert.equal(closed, 1)
})

test('voice_left sem queda remove o peer imediatamente', () => {
  const manager = makeManager()
  manager.state = connectedState(CALL_ID, [
    { fp: 'me', nickname: 'Eu' },
    { fp: 'peer', nickname: 'Peer' },
  ])
  manager.rememberCallPeer('peer')
  let closed = 0
  manager.pcs.set('peer', { connectionState: 'connected', iceConnectionState: 'connected', close() { closed += 1 } })
  manager.onVoiceParticipantLeft(CALL_ID, 'peer')
  assert.equal(manager.state.participants.some((p: any) => p.fp === 'peer'), false)
  assert.equal(manager.pendingVoiceRemovals.size, 0)
  assert.equal(closed, 1)
  assert.equal(manager.callPeers.has('peer'), false)
})

test('voice_joined cancela remoção adiada e limpa disconnected', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const manager = makeManager()
  manager.state = connectedState(CALL_ID, [
    { fp: 'me', nickname: 'Eu' },
    { fp: 'peer', nickname: 'Peer' },
  ])
  let closed = 0
  manager.pcs.set('peer', {
    connectionState: 'connected', iceConnectionState: 'connected',
    close() { closed += 1 },
  })
  manager.onPeerGone('peer')
  manager.onVoiceParticipantLeft(CALL_ID, 'peer')
  assert.equal(manager.pendingVoiceRemovals.has('peer'), true)
  manager.onVoiceParticipantJoined(CALL_ID, 'peer')
  const peer = manager.state.participants.find((p: any) => p.fp === 'peer')
  assert.equal(peer.disconnected, false)
  assert.equal(manager.pendingVoiceRemovals.size, 0)
  t.mock.timers.tick(30_000)
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer'))
  assert.equal(closed, 0)
})

test('onPeerBack readiciona peer direto lembrado e recria o PC', () => {
  const manager = makeManager()
  const callId = 'call-direct'
  manager.state = {
    callId, kind: 'voice', phase: 'connected', accepted: true,
    muted: false, deafened: false, cameraOn: false, sharing: false, startAt: Date.now(),
    participants: [{ fp: 'me', nickname: 'Eu' }, { fp: 'peer', nickname: 'Peer' }],
  }
  manager.acceptedCalls.add(callId)
  manager.pcs.set('peer', {
    connectionState: 'connected', iceConnectionState: 'connected',
    close() {},
  })
  manager.onPeerGone('peer')
  manager.removePeerEverywhere(callId, 'peer')
  assert.equal(manager.state.participants.some((p: any) => p.fp === 'peer'), false)
  assert.equal(manager.callPeers.has('peer'), true)
  const rebuilt: any[] = []
  manager.createPC = (fp: string, cid: string, initiator: boolean) => {
    rebuilt.push([fp, cid, initiator])
    manager.pcs.set(fp, { connectionState: 'new', iceConnectionState: 'new', close() {} })
    return Promise.resolve()
  }
  manager.onPeerBack('peer')
  assert.ok(manager.state.participants.some((p: any) => p.fp === 'peer'))
  assert.deepEqual(rebuilt, [['peer', callId, false]])
  assert.equal(manager.pcs.has('peer'), true)
})

test('watchdog de reconexão dá 20s extras enquanto o link do peer reabre', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const manager = makeManager()
  manager.state = {
    callId: 'call-direct', kind: 'voice', phase: 'reconnecting', accepted: true,
    muted: false, deafened: false, cameraOn: false, sharing: false, startAt: Date.now(),
    participants: [{ fp: 'me', nickname: 'Eu' }, { fp: 'peer', nickname: 'Peer' }],
  }
  let left = 0
  const notices: string[] = []
  manager.leave = async () => { left += 1 }
  manager.onCallNotice = (message: string) => notices.push(message)
  provider.peersList = async () => [{ fp: 'peer', state: 'RECONNECTING' }]
  t.after(() => { provider.peersList = async () => [] })
  manager.startReconnectWatchdog()
  t.mock.timers.tick(45_000)
  await flushMicrotasks()
  assert.equal(left, 0)
  assert.ok(manager.reconnectTimer)
  assert.ok(notices.some((n) => n.includes('reabrindo')))
  t.mock.timers.tick(20_000)
  await flushMicrotasks()
  assert.equal(left, 1)
  assert.equal(manager.state.phase, 'failed')
})

test('watchdog de reconexão encerra aos 45s quando o link não reabre', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const manager = makeManager()
  manager.state = {
    callId: 'call-direct', kind: 'voice', phase: 'reconnecting', accepted: true,
    muted: false, deafened: false, cameraOn: false, sharing: false, startAt: Date.now(),
    participants: [{ fp: 'me', nickname: 'Eu' }, { fp: 'peer', nickname: 'Peer' }],
  }
  let left = 0
  const notices: string[] = []
  manager.leave = async () => { left += 1 }
  manager.onCallNotice = (message: string) => notices.push(message)
  provider.peersList = async () => [{ fp: 'peer', state: 'ONLINE' }]
  t.after(() => { provider.peersList = async () => [] })
  manager.startReconnectWatchdog()
  t.mock.timers.tick(45_000)
  await flushMicrotasks()
  assert.equal(left, 1)
  assert.equal(notices.some((n) => n.includes('reabrindo')), false)
})

test('forceReset e cleanup limpam remoções adiadas e callPeers', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const manager = makeManager()
  manager.state = connectedState(CALL_ID, [
    { fp: 'me', nickname: 'Eu' },
    { fp: 'peer', nickname: 'Peer', disconnected: true },
  ])
  manager.rememberCallPeer('peer')
  manager.scheduleVoiceRemovalAfterLinkLoss(CALL_ID, 'peer')
  assert.equal(manager.pendingVoiceRemovals.size, 1)
  await manager.forceReset()
  assert.equal(manager.pendingVoiceRemovals.size, 0)
  assert.equal(manager.callPeers.size, 0)
  assert.equal(manager.state, null)

  manager.state = connectedState(CALL_ID, [
    { fp: 'me', nickname: 'Eu' },
    { fp: 'peer', nickname: 'Peer', disconnected: true },
  ])
  manager.rememberCallPeer('peer')
  manager.scheduleVoiceRemovalAfterLinkLoss(CALL_ID, 'peer')
  manager.cleanup()
  assert.equal(manager.pendingVoiceRemovals.size, 0)
  assert.equal(manager.callPeers.size, 0)
})
