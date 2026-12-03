import { test, expect, chromium } from '@playwright/test'

type AnswerProbe = {
  invalidKeptOutgoing: boolean
  invalidKeptInvite: boolean
  resendRequested: boolean
  resentCurrentOffer: boolean
  validAnswerJoined: boolean
}

type SignalProbe = {
  done: boolean
  error?: string
  ringing?: {
    stateAbsent: boolean
    buffered: boolean
    restored: boolean
    consumed: boolean
  }
  direct?: AnswerProbe
  pending?: AnswerProbe
}

declare global {
  interface Window {
    __callManagerSignalProbe?: SignalProbe
  }
}

test('ringing adiantado e answers inválidas/atrasadas no CallManager real', async () => {
  const browser = await chromium.launch({
    headless: true,
    args: [
      '--use-fake-device-for-media-stream',
      '--use-fake-ui-for-media-stream',
      '--no-sandbox',
    ],
  })
  try {
    const context = await browser.newContext()
    const page = await context.newPage()
    await page.goto('/')
    await expect(page.getByRole('button', { name: 'Criar conta' })).toBeVisible({ timeout: 20000 })

    await page.addScriptTag({
      type: 'module',
      content: `
        import { CallManager } from '/src/services/callManager.ts'
        import { services } from '/src/services/index.ts'

        const probe = { done: false }
        window.__callManagerSignalProbe = probe
        const listeners = new Set()
        const sentOffers = []
        const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
        const waitFor = async (predicate, ms = 5000) => {
          const until = Date.now() + ms
          while (Date.now() < until) {
            if (predicate()) return
            await sleep(20)
          }
          throw new Error('condição de sinalização não ocorreu')
        }
        const emit = (ev) => {
          for (const listener of [...listeners]) listener(ev)
        }
        const identity = () => ({ fingerprint: 'caller', nickname: 'Caller' })
        const outgoingState = (callId) => ({
          callId,
          kind: 'voice',
          convId: 'conv',
          phase: 'outgoing',
          muted: false,
          deafened: false,
          cameraOn: false,
          sharing: false,
          participants: [{ fp: 'caller', nickname: 'Caller' }],
          invited: [{ fp: 'callee', nickname: 'Callee' }],
          startAt: Date.now(),
        })

        services.subscribe = (listener) => {
          listeners.add(listener)
          return () => listeners.delete(listener)
        }
        services.voiceMediaAvailable = async () => false
        services.callOffer = async (fp, callId, sdp) => { sentOffers.push({ fp, callId, sdp }) }
        services.callIce = async () => {}
        services.callEnd = async () => {}
        services.callAddParticipant = async () => {}
        services.callRingRetry = async () => {}
        services.screenShareOffer = async () => {}

        async function checkEarlyRinging() {
          const callId = 'ringing-early'
          let releaseInvite
          let inviteStarted
          const started = new Promise((resolve) => { inviteStarted = resolve })
          services.callInvite = () => {
            inviteStarted()
            return new Promise((resolve) => { releaseInvite = () => resolve(callId) })
          }
          const manager = new CallManager(identity)
          manager.createPC = async () => {}
          manager.bind(() => {})
          try {
            const starting = manager.start('voice', 'conv', ['callee'])
            await started
            emit({ type: 'call_ringing', call_id: callId, from_fp: 'callee' })
            const stateAbsent = manager.state === null
            const buffered = manager.pendingRingings.has(callId)
            releaseInvite()
            const state = await starting
            return {
              stateAbsent,
              buffered,
              restored: state.ringing === true,
              consumed: !manager.pendingRingings.has(callId),
            }
          } finally {
            manager.cleanup(callId)
            manager.unbind()
          }
        }

        async function checkAnswers(mode) {
          const callId = 'answer-' + mode
          const manager = new CallManager(identity)
          manager.myFp = 'caller'
          manager.state = outgoingState(callId)
          if (mode === 'direct') manager.bind(() => {})
          const local = new RTCPeerConnection({ iceServers: [] })
          const remote = new RTCPeerConnection({ iceServers: [] })
          try {
            local.addTransceiver('audio', { direction: 'sendrecv' })
            await local.setLocalDescription(await local.createOffer())
            const localSdp = local.localDescription.sdp
            await remote.setRemoteDescription({ type: 'offer', sdp: localSdp })
            await remote.setLocalDescription(await remote.createAnswer())
            const validAnswer = JSON.stringify({
              type: 'answer',
              sdp: remote.localDescription.sdp,
            })
            manager.pcs.set('callee', local)

            const deliver = async (raw, invalid) => {
              if (mode === 'pending') {
                manager.pendingAnswers.set('callee', { callId, sdp: raw })
                await manager.flushPendingAnswer('callee', local, callId)
                return
              }
              emit({ type: 'call_answer', call_id: callId, from_fp: 'callee', sdp: raw })
              if (invalid) await waitFor(() => manager.renegociacaoPendente.has('callee'))
              else await waitFor(() => local.signalingState === 'stable' && manager.state.phase === 'connecting')
            }

            const invalidAnswer = JSON.stringify({ type: 'answer', sdp: 'v=0\\r\\ninvalid=answer\\r\\n' })
            await deliver(invalidAnswer, true)
            const invalidKeptOutgoing = manager.state.phase === 'outgoing'
            const invalidKeptInvite = !manager.state.participants.some((p) => p.fp === 'callee')
              && manager.state.invited.some((p) => p.fp === 'callee')
            const pending = manager.renegociacaoPendente.get('callee')
            const resendRequested = pending?.mode === 'resend'
            if (!pending) throw new Error('answer inválida não marcou reenvio')
            pending.since = Date.now() - 3000
            const expectedResendSdp = local.localDescription?.sdp
            sentOffers.length = 0
            await manager.repairMidiaDivergente(manager.state)
            manager.stopRenegociacaoRetry()
            const resent = sentOffers.length === 1 ? JSON.parse(sentOffers[0].sdp) : null
            const resentCurrentOffer = resent?.type === 'offer' && resent.sdp === expectedResendSdp

            await deliver(validAnswer, false)
            return {
              invalidKeptOutgoing,
              invalidKeptInvite,
              resendRequested,
              resentCurrentOffer,
              validAnswerJoined: local.signalingState === 'stable'
                && manager.state.phase === 'connecting'
                && manager.state.participants.some((p) => p.fp === 'callee')
                && !manager.state.invited.some((p) => p.fp === 'callee'),
            }
          } finally {
            manager.stopRenegociacaoRetry()
            manager.cleanup(callId)
            manager.unbind()
            remote.close()
          }
        }

        ;(async () => {
          probe.ringing = await checkEarlyRinging()
          probe.direct = await checkAnswers('direct')
          probe.pending = await checkAnswers('pending')
          probe.done = true
        })().catch((error) => {
          probe.error = String(error?.stack ?? error?.message ?? error)
        })
      `,
    })

    await page.waitForFunction(() => {
      const probe = window.__callManagerSignalProbe
      return !!probe && (probe.done || !!probe.error)
    }, { timeout: 30000 })
    const probe = await page.evaluate(() => window.__callManagerSignalProbe)
    expect(probe?.error).toBeUndefined()
    expect(probe?.done).toBe(true)
    expect(probe?.ringing).toEqual({
      stateAbsent: true,
      buffered: true,
      restored: true,
      consumed: true,
    })
    for (const answer of [probe?.direct, probe?.pending]) {
      expect(answer).toEqual({
        invalidKeptOutgoing: true,
        invalidKeptInvite: true,
        resendRequested: true,
        resentCurrentOffer: true,
        validAnswerJoined: true,
      })
    }
  } finally {
    await browser.close()
  }
})
