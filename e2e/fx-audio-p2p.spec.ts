import { test, expect, chromium } from '@playwright/test'

test('voz e efeitos usam tracks e mutes independentes em WebRTC real', async () => {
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
        const pcs = []
        const streams = []
        const sources = []
        const mediaElements = []
        async function playRemote(stream) {
          const element = new Audio()
          mediaElements.push(element)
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
          sources.push(source)
          source.buffer = buffer
          source.loop = true
          const destination = context.createMediaStreamDestination()
          source.connect(destination)
          source.start()
          streams.push(destination.stream)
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
        function measurement(analyser) {
          const frequencies = new Float32Array(analyser.frequencyBinCount)
          const samples = new Float32Array(analyser.fftSize)
          analyser.getFloatFrequencyData(frequencies)
          analyser.getFloatTimeDomainData(samples)
          let peak = 0
          let index = 0
          let rms = 0
          for (let i = 0; i < frequencies.length; i++) {
            if (frequencies[i] > peak) { peak = frequencies[i]; index = i }
          }
          for (const sample of samples) rms += sample * sample
          return { hz: Math.round(index * context.sampleRate / analyser.fftSize), rms: Math.sqrt(rms / samples.length) }
        }
        async function audioStats(pc) {
          const report = await pc.getStats()
          const out = []
          report.forEach(item => {
            if (item.type === 'inbound-rtp' && item.kind === 'audio') out.push({
              audioLevel: item.audioLevel ?? null,
              packetsReceived: item.packetsReceived ?? 0,
              trackIdentifier: item.trackIdentifier ?? '',
              muted: item.muted ?? null,
            })
          })
          return out
        }
        async function run() {
          await context.resume()
          const voice = tone(220)
          const effects = tone(880)
          const voiceTrack = voice.getAudioTracks()[0]
          const effectsTrack = effects.getAudioTracks()[0]
          const localVoiceAnalyser = analyser(voice)
          const localEffectsAnalyser = analyser(effects)
          const a = new RTCPeerConnection()
          const b = new RTCPeerConnection()
          pcs.push(a, b)
          a.addTransceiver(voiceTrack, { direction: 'sendrecv', streams: [voice] })
          a.addTransceiver(effectsTrack, { direction: 'sendrecv', streams: [effects] })
          a.onicecandidate = event => { if (event.candidate) void b.addIceCandidate(event.candidate) }
          b.onicecandidate = event => { if (event.candidate) void a.addIceCandidate(event.candidate) }
          let remoteFxId = ''
          let remoteVoiceStream = null
          let remoteFxStream = null
          let tracks = 0
          b.ontrack = event => {
            const stream = event.streams[0]
            if (stream.id === remoteFxId) remoteFxStream = stream
            else remoteVoiceStream = stream
            tracks++
          }
          const offer = await a.createOffer()
          await a.setLocalDescription(offer)
          const wire = JSON.stringify({ type: 'offer', sdp: offer.sdp, fxStreamId: effects.id })
          const parsed = parseWireSdp(wire, 'offer')
          remoteFxId = parsed.fxStreamId
          await b.setRemoteDescription(parsed)
          const answer = await b.createAnswer()
          await b.setLocalDescription(answer)
          await a.setRemoteDescription(answer)
          for (let i = 0; i < 100 && (!remoteVoiceStream || !remoteFxStream || a.iceConnectionState !== 'connected'); i++) await sleep(100)
          if (!remoteVoiceStream || !remoteFxStream) return { ok: false, why: 'streams não chegaram', tracks, ice: a.iceConnectionState }
          await playRemote(remoteVoiceStream)
          await playRemote(remoteFxStream)
          const voiceAnalyser = analyser(remoteVoiceStream)
          const effectsAnalyser = analyser(remoteFxStream)
          await sleep(700)
          const initial = { voice: measurement(voiceAnalyser), effects: measurement(effectsAnalyser), localVoice: measurement(localVoiceAnalyser), localEffects: measurement(localEffectsAnalyser), stats: await audioStats(b) }
          voiceTrack.enabled = false
          await sleep(500)
          const voiceMuted = { voice: measurement(voiceAnalyser), effects: measurement(effectsAnalyser) }
          voiceTrack.enabled = true
          effectsTrack.enabled = false
          await sleep(500)
          const effectsMuted = { voice: measurement(voiceAnalyser), effects: measurement(effectsAnalyser) }
          return {
            ok: true,
            audioMlines: (offer.sdp.match(/m=audio/g) || []).length,
            distinctStreams: remoteVoiceStream.id !== remoteFxStream.id,
            initial, voiceMuted, effectsMuted, contextState: context.state,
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
    expect(probe.result?.audioMlines).toBe(2)
    expect(probe.result?.distinctStreams).toBe(true)
    expect(probe.result?.initial.voice.rms).toBeGreaterThan(0.01)
    expect(probe.result?.initial.effects.rms).toBeGreaterThan(0.01)
    expect(probe.result?.voiceMuted.voice.rms).toBeLessThan(0.01)
    expect(probe.result?.voiceMuted.effects.rms).toBeGreaterThan(0.01)
    expect(probe.result?.effectsMuted.effects.rms).toBeLessThan(0.01)
    expect(probe.result?.effectsMuted.voice.rms).toBeGreaterThan(0.01)
    expect(errors).toEqual([])
  } finally {
    await browser.close()
  }
})
