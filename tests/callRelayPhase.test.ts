import test from 'node:test'
import assert from 'node:assert/strict'
import { build } from 'esbuild'

async function loadCallManager(): Promise<any> {
  const result = await build({
    entryPoints: ['src/services/callManager.ts'],
    bundle: true,
    write: false,
    format: 'esm',
    platform: 'node',
    target: 'node22',
    plugins: [{
      name: 'stub-call-services',
      setup(builder) {
        builder.onResolve({ filter: /^\.\/index$/ }, (args) => {
          if (args.importer.endsWith('callManager.ts')) {
            return { path: 'call-services', namespace: 'call-test' }
          }
        })
        builder.onLoad({ filter: /.*/, namespace: 'call-test' }, () => ({
          contents: 'export const services = { callIce: async () => {} }',
          loader: 'ts',
        }))
      },
    }],
  })
  const code = result.outputFiles[0].text
  return import(`data:text/javascript;base64,${Buffer.from(code).toString('base64')}`)
}

const { CallManager } = await loadCallManager()

function relayHarness(phase = 'connecting'): any {
  const manager: any = new CallManager(() => ({ fingerprint: 'me', nickname: 'Eu' }))
  manager.myFp = 'me'
  manager.state = {
    callId: 'call-relay',
    kind: 'voice',
    convId: '',
    phase,
    muted: false,
    deafened: false,
    cameraOn: false,
    sharing: false,
    participants: [{ fp: 'peer', nickname: 'Par' }],
    startAt: Date.now(),
  }
  manager.relayActive = true
  return manager
}

test('relay não conecta ao enviar um chunk apenas local', async (t) => {
  const manager = relayHarness()
  const previousRecorder = (globalThis as any).MediaRecorder
  class FakeRecorder {
    static isTypeSupported() { return true }
    state = 'inactive'
    ondataavailable: ((event: { data: Blob }) => void) | null = null
    start() { this.state = 'recording' }
    stop() { this.state = 'inactive' }
  }
  ;(globalThis as any).MediaRecorder = FakeRecorder
  manager.localStream = { getAudioTracks: () => [{ readyState: 'live' }] }
  t.after(() => {
    manager.stopRelayFull()
    if (previousRecorder) (globalThis as any).MediaRecorder = previousRecorder
    else delete (globalThis as any).MediaRecorder
  })

  await manager.ensureRelayRecorder()
  manager.relayRecorder.ondataavailable({ data: new Blob(['áudio local']) })
  await new Promise<void>((resolve) => setImmediate(resolve))

  assert.equal(manager.state.phase, 'connecting')
})

test('relay sem nenhum chunk remoto continua esperando depois da carência', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const manager = relayHarness('reconnecting')
  const notices: string[] = []
  manager.onCallNotice = (message: string) => notices.push(message)
  t.after(() => manager.stopRelayFull())

  manager.markRelayConnectedFallback()
  t.mock.timers.tick(2_500)

  assert.equal(manager.state.phase, 'reconnecting')
  assert.match(notices.at(-1) ?? '', /aguardando áudio remoto/i)
})

test('relay conecta quando um chunk remoto válido é decodificado e agendado', async (t) => {
  const manager = relayHarness()
  let started = 0
  manager.relayAudioCtx = {
    currentTime: 1,
    destination: {},
    decodeAudioData: async () => ({ duration: 0.5 }),
    createGain: () => ({ gain: { value: 1 }, connect() {}, disconnect() {} }),
    createBufferSource: () => ({
      connect() {},
      start() { started += 1 },
    }),
  }
  t.after(() => manager.stopRelayFull())

  await manager.playRelayChunk('peer', {
    kind: 'audio-chunk',
    seq: 1,
    data: btoa('áudio remoto'),
    ts: Date.now(),
    mime: 'audio/webm;codecs=opus',
  })

  assert.equal(started, 1)
  assert.equal(manager.state.phase, 'connected')
})

test('chunk de efeitos usa a fila fx e não se mistura com a voz', async (t) => {
  const manager = relayHarness()
  let started = 0
  manager.relayAudioCtx = {
    currentTime: 1,
    destination: {},
    decodeAudioData: async () => ({ duration: 0.5 }),
    createGain: () => ({ gain: { value: 1 }, connect() {}, disconnect() {} }),
    createBufferSource: () => ({
      connect() {},
      start() { started += 1 },
    }),
  }
  t.after(() => manager.stopRelayFull())

  await manager.playRelayChunk('peer', {
    kind: 'audio-chunk',
    track: 'fx',
    seq: 1,
    data: btoa('palmas remotas'),
    ts: Date.now(),
    mime: 'audio/webm;codecs=opus',
  })

  assert.equal(started, 1)
  assert.equal(manager.relayFxQueues.has('peer'), true, 'efeitos têm fila própria')
  assert.equal(manager.relayQueues.has('peer'), false, 'efeito não vira voz')
})
