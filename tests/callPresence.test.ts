import test from 'node:test'
import assert from 'node:assert/strict'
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
          contents: 'export const services={callIce:async()=>{}}', loader: 'ts',
        }))
      },
    }],
  })
  return import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString('base64')}`)
}

const { CallManager } = await loadManager()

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
