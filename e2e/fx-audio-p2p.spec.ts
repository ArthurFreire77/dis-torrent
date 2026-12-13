import { test, expect, chromium } from '@playwright/test'

// Regressão do bug real: no respondente o efeito não chegava. Com
// `addTransceiver` o Chrome criava outro transceiver na answer e a m-line de
// efeitos ficava sem mid; `addTrack` publica voz e efeitos já na 1ª negociação.
test('respondente também envia voz e efeitos na primeira answer', async () => {
  const browser = await chromium.launch({ headless: false, args: ['--use-fake-ui-for-media-stream', '--no-sandbox', '--autoplay-policy=no-user-gesture-required'] })
  const page = await browser.newPage()
  const errors: string[] = []
  page.on('pageerror', error => errors.push(String(error)))
  try {
    await page.goto('/')
    const result = await page.addScriptTag({
      type: 'module',
      content: `
        import { parseWireSdp } from '/src/services/callWire.ts'
        const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
        const context = new AudioContext()
        const elements = []
        async function playRemote(stream) {
          const element = new Audio()
          elements.push(element)
          element.srcObject = stream
          element.autoplay = true
          element.volume = 0.01
          await element.play()
        }
        function tone(frequency) {
          const buffer = context.createBuffer(1, context.sampleRate, context.sampleRate)
          const samples = buffer.getChannelData(0)
          for (let i = 0; i < samples.length; i++) samples[i] = Math.sin(2 * Math.PI * frequency * i / context.sampleRate) * 0.6
          const source = context.createBufferSource()
          source.buffer = buffer
          source.loop = true
          const destination = context.createMediaStreamDestination()
          source.connect(destination)
          source.start()
          return destination.stream
        }
        function analyser(stream) {
          const source = context.createMediaStreamSource(stream)
          const analyser = context.createAnalyser()
          analyser.fftSize = 2048
          const silent = context.createGain()
          silent.gain.value = 0
          source.connect(analyser)
          analyser.connect(silent)
          silent.connect(context.destination)
          return analyser
        }
        function rms(analyser) {
          const samples = new Float32Array(analyser.fftSize)
          analyser.getFloatTimeDomainData(samples)
          let sum = 0
          for (const sample of samples) sum += sample * sample
          return Math.sqrt(sum / samples.length)
        }
        async function run() {
          await context.resume()
          const voiceA = tone(220)
          const effectsA = tone(330)
          const voiceB = tone(440)
          const effectsB = tone(880)
          const a = new RTCPeerConnection()
          const b = new RTCPeerConnection()
          a.onicecandidate = event => { if (event.candidate) void b.addIceCandidate(event.candidate) }
          b.onicecandidate = event => { if (event.candidate) void a.addIceCandidate(event.candidate) }
          // Mesma ordem do callManager: voz, vídeo recvonly, efeitos.
          a.addTrack(voiceA.getAudioTracks()[0], voiceA)
          a.addTransceiver('video', { direction: 'recvonly' })
          a.addTrack(effectsA.getAudioTracks()[0], effectsA)
          b.addTrack(voiceB.getAudioTracks()[0], voiceB)
          b.addTransceiver('video', { direction: 'recvonly' })
          b.addTrack(effectsB.getAudioTracks()[0], effectsB)
          let remoteEffectsA = ''
          let remoteEffectsB = ''
          let voiceFromA = null
          let voiceFromB = null
          let fxFromA = null
          let fxFromB = null
          a.ontrack = event => {
            const stream = event.streams[0]
            if (stream.id === remoteEffectsB) fxFromB = stream
            else if (stream.getAudioTracks().length > 0) voiceFromB = stream
          }
          b.ontrack = event => {
            const stream = event.streams[0]
            if (stream.id === remoteEffectsA) fxFromA = stream
            else if (stream.getAudioTracks().length > 0) voiceFromA = stream
          }
          const offer = await a.createOffer()
          await a.setLocalDescription(offer)
          const wireOffer = JSON.stringify({ type: 'offer', sdp: offer.sdp, fxStreamId: effectsA.id })
          const parsedOffer = parseWireSdp(wireOffer, 'offer')
          remoteEffectsA = parsedOffer.fxStreamId
          await b.setRemoteDescription(parsedOffer)
          const answer = await b.createAnswer()
          await b.setLocalDescription(answer)
          const wireAnswer = JSON.stringify({ type: 'answer', sdp: answer.sdp, fxStreamId: effectsB.id })
          const parsedAnswer = parseWireSdp(wireAnswer, 'answer')
          remoteEffectsB = parsedAnswer.fxStreamId
          await a.setRemoteDescription(parsedAnswer)
          for (let i = 0; i < 100 && (a.iceConnectionState !== 'connected' || !fxFromA || !fxFromB); i++) await sleep(100)
          if (!fxFromA || !fxFromB) return { ok: false, why: 'm-line de efeitos não chegou', fromA: !!fxFromA, fromB: !!fxFromB }
          await playRemote(voiceFromA)
          await playRemote(fxFromA)
          await playRemote(voiceFromB)
          await playRemote(fxFromB)
          const voiceAAnalyser = analyser(voiceFromA)
          const fxAAnalyser = analyser(fxFromA)
          const voiceBAnalyser = analyser(voiceFromB)
          const fxBAnalyser = analyser(fxFromB)
          await sleep(900)
          const initial = {
            aHearsVoiceB: rms(voiceBAnalyser), aHearsFxB: rms(fxBAnalyser),
            bHearsVoiceA: rms(voiceAAnalyser), bHearsFxA: rms(fxAAnalyser),
          }
          voiceA.getAudioTracks()[0].enabled = false
          await sleep(500)
          const voiceAMuted = { aHearsVoiceB: rms(voiceBAnalyser), aHearsFxB: rms(fxBAnalyser), bHearsVoiceA: rms(voiceAAnalyser), bHearsFxA: rms(fxAAnalyser) }
          voiceA.getAudioTracks()[0].enabled = true
          effectsA.getAudioTracks()[0].enabled = false
          await sleep(500)
          const effectsAMuted = { aHearsVoiceB: rms(voiceBAnalyser), aHearsFxB: rms(fxBAnalyser), bHearsVoiceA: rms(voiceAAnalyser), bHearsFxA: rms(fxAAnalyser) }
          return {
            ok: true,
            answerHasEffectsB: answer.sdp.includes(effectsB.id),
            distinctStreams: fxFromA.id !== voiceFromA.id && fxFromB.id !== voiceFromB.id,
            initial, voiceAMuted, effectsAMuted,
          }
        }
        window.__fxProbe = { result: null, error: null }
        run().then(result => { window.__fxProbe.result = result }).catch(error => { window.__fxProbe.error = String(error?.stack ?? error) })
      `,
    })
    void result
    await page.waitForFunction(() => (window as any).__fxProbe?.result || (window as any).__fxProbe?.error, null, { timeout: 25000 })
    const probe = await page.evaluate(() => (window as any).__fxProbe)
    console.log('fx-probe', JSON.stringify(probe))
    expect(probe.error).toBeNull()
    expect(probe.result?.ok).toBe(true)
    expect(probe.result?.answerHasEffectsB).toBe(true)
    expect(probe.result?.distinctStreams).toBe(true)
    expect(probe.result?.initial.aHearsVoiceB).toBeGreaterThan(0.01)
    expect(probe.result?.initial.aHearsFxB).toBeGreaterThan(0.01)
    expect(probe.result?.initial.bHearsVoiceA).toBeGreaterThan(0.01)
    expect(probe.result?.initial.bHearsFxA).toBeGreaterThan(0.01)
    expect(probe.result?.voiceAMuted.bHearsVoiceA).toBeLessThan(0.01)
    expect(probe.result?.voiceAMuted.bHearsFxA).toBeGreaterThan(0.01)
    expect(probe.result?.effectsAMuted.bHearsFxA).toBeLessThan(0.01)
    expect(probe.result?.effectsAMuted.bHearsVoiceA).toBeGreaterThan(0.01)
    expect(errors).toEqual([])
  } finally {
    await browser.close()
  }
})
