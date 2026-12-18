import { services } from './index'
import { isAndroidRuntime } from './screenShare'
import { isWindowsRuntime, isIOSRuntime } from '../shared/runtime'
import {
  applyMuteToAudioStreams,
  applyRemoteVideoActivity,
  pickCallVideoTransceiver,
  setCallVideoSending,
} from './callMedia'
import { getParticipantPlaybackSettings, playbackStreamGain } from './callPlayback'
import { effectsAudioKey, participantTileId } from './callTiles'
import { addVoiceParticipant, removeVoiceParticipant, setParticipantNickname, updateVoiceParticipantState, type CallParticipantView } from './callParticipants'
import { isCollectiveRoom, leaveOutcome } from './callRoomRules'
import { shouldInitiatePair } from './callRepair'
import { nextIceRestartDelay } from './callConnectivity'
import { callEventTargetsMe } from './callSignalRouting'
import { isDirectOnlyMode } from './relayMode'
import { mergeRemoteStream, type RemoteStreamLike, type RemoteTrackLike } from './callRemoteTracks'
import {
  type CallEvent,
  type CallLivenessInput,
  type CallPhase,
  nextCallPhase,
  isCallPhaseActive,
  staleCallReason,
} from './callPhases'
import type { VoiceMediaStats } from './models'
import {
  detectScreenEnvironment,
  buildDisplayMediaConstraints,
  derivedDisplayConstraints,
  classifyScreenShareError,
  applyScreenConstraints,
  applySenderTuning,
  applyCameraTuning,
  setScreenContentHint,
  setCameraContentHint,
  ScreenShareError,
  ScreenCaptureMonitor,
  ScreenStatsCollector,
  normalizeOptions,
  isScreenSampleBad,
  compareQuality,
  ceilingOf,
  lowerScreenQuality,
  raiseScreenQuality,
  SCREEN_DEFAULT_OPTIONS,
  type ScreenQualityKey,
  type ScreenShareOptions,
  type ScreenShareMetrics,
  type ScreenShareErrorCode,
  type ScreenEnvironment,
  emptyScreenMetrics,
} from './screenShare'

export type CallKind = 'voice' | 'video' | 'screen'

import { parseWireSdp, parseWireCandidate, type WireSdp } from './callWire'
import { parseVoiceCallId } from './voiceChannelRef'
import {
  CallCollabSession,
  COLLAB_MAX_OPS_PER_MESSAGE,
  COLLAB_MID,
  decodeCollabWire,
  encodeCollabOp,
  encodeCollabOps,
  encodeCollabRequest,
  encodeCollabRole,
  type CollabLocalResult,
  type CollabView,
} from './callCollab'
import type {
  CollabApplyResult,
  CollabObjectType,
  CollabPayload,
  CollabRole,
} from './collabObjects'
export { parseWireSdp, parseWireCandidate } from './callWire'
export type { WireSdp } from './callWire'

export interface IncomingCall {
  call_id: string
  from_fp: string
  kind: string
  nickname?: string
}

export {
  CALL_QUALITY_KEY,
  QUALITY_ORDER,
  QUALITY_CONSTRAINTS,
  CAMERA_CONSTRAINTS,
  probeVideoLimits,
  formatVideoLimits,
  getStoredQuality,
  lowerQuality,
  isBadStatsSample,
  type VideoDeviceLimits,
} from './callQuality'
import {
  CALL_QUALITY_KEY,
  CAMERA_CONSTRAINTS,
  QUALITY_CONSTRAINTS,
  getStoredQuality,
  lowerQuality,
  isBadStatsSample,
  buildCallTopologyAdvice,
  type CallQuality,
  type CallTopologyAdvice,
} from './callQuality'
export type { CallQuality, CallTopologyAdvice }
export {
  TURN_URL_KEY,
  isValidTurnUrl,
  getTurnUrl,
  getFallbackStunServers,
  getIceServers,
  hasRelayConfigured,
} from './callIce'
import { getIceServers, bytesToBase64 } from './callIce'
export { bytesToBase64 } from './callIce'

export interface CallState {
  callId: string
  kind: CallKind
  convId: string
  phase: CallPhase
  muted: boolean
  deafened: boolean
  cameraOn: boolean
  sharing: boolean
  participants: CallParticipantView[]
  startAt: number
  quality?: CallQuality
  qualityNotice?: string | null
  relayActive?: boolean
  relayManual?: boolean
  relayReason?: string | null
  /** Sem par ICE selecionado após o prazo: o selo diz "sem rota", não "Conectando…". */
  routeLost?: boolean
  localScreenStream?: MediaStream | null
  localStream?: MediaStream | null
  nativeMedia?: boolean
  invited?: { fp: string; nickname: string }[]
  ringing?: boolean
  /** O outro lado atendeu (call_accepted) ou deu prova de par vivo. */
  accepted?: boolean
}

export {
  getCallPrivacyMode,
  setCallPrivacyForIce,
  getCallPrivacyForIce,
  isIcePublicFallbackSuppressed,
  type CallPrivacyMode,
} from './callIcePrivacy'
import {
  CALL_MEDIA_PREFS_KEY,
  DEFAULT_CALL_MEDIA_PREFS,
  audioConstraintsFromPrefs,
  parseCallMediaPrefs,
  videoConstraintsFromPrefs,
  type CallMediaPrefs,
} from './callMediaPrefs'
import { cameraDevices, nextCameraId, sameCamera } from './callCameras'

let mediaPrefs: CallMediaPrefs = (() => {
  try {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(CALL_MEDIA_PREFS_KEY) : null
    const p = parseCallMediaPrefs(raw)
    try { localStorage.setItem(CALL_MEDIA_PREFS_KEY, JSON.stringify(p)) } catch {  }
    return p
  } catch { return { ...DEFAULT_CALL_MEDIA_PREFS } }
})()

export function getCallMediaPrefs(): CallMediaPrefs {
  return { ...mediaPrefs }
}

export function setCallMediaPrefs(patch: Partial<CallMediaPrefs>): CallMediaPrefs {
  mediaPrefs = parseCallMediaPrefs({ ...mediaPrefs, ...patch })
  try { localStorage.setItem(CALL_MEDIA_PREFS_KEY, JSON.stringify(mediaPrefs)) } catch {  }
  return { ...mediaPrefs }
}

export {
  newPeerConnection,
  tuneOpusSdp,
  createTunedOffer,
  createTunedAnswer,
} from './callPeer'
export { AUDIO_CONSTRAINTS } from './callMediaGate'
export { applyOfferInStable } from './callSdpTuning'
import { applyOfferInStable } from './callSdpTuning'
import { AUDIO_CONSTRAINTS } from './callMediaGate'
import { newPeerConnection, createTunedAnswer } from './callPeer'
import { soundboard } from './soundboard'
import type { SoundMeta } from './soundboardRules'

export const CALLS_UNAVAILABLE_MSG = 'chamadas de voz/vídeo indisponíveis neste aparelho'
export const SCREEN_UNAVAILABLE_MSG = 'este aparelho não expõe captura de tela (o Android só libera em WebViews recentes — atualize o Android System WebView; no iPhone/iPad não existe mesmo)';
export const CALLS_UPDATE_WEBVIEW_HINT = 'atualize o WebView do sistema (Android System WebView/Chrome) e libere a permissão de microfone, ou use o app nativo'
export const ICE_RELAY_MSG = 'sem rota de áudio direta — tentando via relay…'
export const ICE_FAILED_MSG = 'conexão de áudio falhou — verifique sua rede ou configure um TURN próprio'
export function supportsCalls(): boolean {
  try {
    if (typeof RTCPeerConnection !== 'undefined' && RTCPeerConnection
        && typeof navigator !== 'undefined' && (navigator as any).mediaDevices) return true
  } catch {  }
  return nativeVoiceAvailable === true
}

export function supportsScreenShare(): boolean {
  try {
    if (typeof navigator === 'undefined') return false
    return getScreenShareBackend() !== 'none'
  } catch { return false }
}

export function screenShareUnavailableReason(): string | null {
  try {
    if (supportsScreenShare()) return null
    const env = detectScreenEnvironment(getScreenShareBackend() === 'native')
    return env.notes.length ? env.notes.join(' · ') : SCREEN_UNAVAILABLE_MSG
  } catch { return SCREEN_UNAVAILABLE_MSG }
}

export type ScreenShareBackend = 'display-media' | 'native' | 'none'
export function getScreenShareBackend(): ScreenShareBackend {
  try {
    if (isAndroidRuntime()) {
      if (nativeVoiceAvailable === true) return 'native'
      return 'none'
    }
    const md: any = typeof navigator !== 'undefined' ? (navigator as any).mediaDevices : null
    if (md?.getDisplayMedia) return 'display-media'
    if (nativeVoiceAvailable === true) return 'native'
    return 'none'
  } catch { return 'none' }
}

function hasLiveVideoTrack(stream: MediaStream | null | undefined): boolean {
  try {
    return !!stream?.getVideoTracks?.().some((t) => t.readyState === 'live')
  } catch {
    return false
  }
}

function attachRemoteTrack(
  state: CallState | null,
  onUpdate: (s: CallState | null) => void,
  fp: string,
  stream: MediaStream,
) {
  if (!state) return
  try {
    const p = state.participants.find(x => x.fp === fp)
    if (!p) {
      state.participants.push({ fp, nickname: fp.slice(0, 6), stream })
      onUpdate({ ...state })
      return
    }
    const temVideo = hasLiveVideoTrack(stream)
    const telaAtual = (p as any).screenStream as MediaStream | null | undefined
    // `p.sharing` pode chegar DEPOIS do ontrack (sinal é outro frame). Se já
    // existe uma tela neste peer e chega outro vídeo, é troca de tela — não
    // pode virar câmera. Antes a tela do outro aparecia no card da câmera.
    const pareceTela = !!(p as any).sharing || (!!telaAtual && temVideo)
    const ehTela = pareceTela && temVideo && !!p.stream && p.stream.id !== stream.id
    if (ehTela) {
      if (!telaAtual || telaAtual.id !== stream.id) {
        ;(p as any).screenStream = stream
        ;(p as any).sharing = true
        onUpdate({ ...state })
      }
      return
    }
    if (telaAtual && telaAtual.id === stream.id) {
      // Reentrega da MESMA tela (ontrack repetido): mantém no quadro da tela.
      p.sharing = true
      onUpdate({ ...state })
      return
    }
    if (!p.stream) {
      p.stream = stream
      onUpdate({ ...state })
      return
    }
    if (p.stream.id === stream.id) {
      p.stream = stream
      onUpdate({ ...state })
      return
    }
    try {
      mergeRemoteStream(
        p.stream as unknown as RemoteStreamLike<RemoteTrackLike>,
        stream as unknown as RemoteStreamLike<RemoteTrackLike>,
      )
      onUpdate({ ...state })
    } catch {
      p.stream = stream
      onUpdate({ ...state })
    }
  } catch {  }
}

export interface CallsDiagnosis {
  hasRTC: boolean
  hasMediaDevices: boolean
  hasGetUserMedia: boolean
  hasMediaRecorder: boolean
  hasAudioContext: boolean
  missing: string[]
  isWebViewLike: boolean
  level: CallsSupportLevel
}
export function diagnoseCallsSupport(): CallsDiagnosis {
  try {
    void services.webrtcReport(
      `RTC=${typeof RTCPeerConnection} md=${typeof (navigator as any).mediaDevices} VideoDecoder=${typeof (globalThis as any).VideoDecoder} VideoEncoder=${typeof (globalThis as any).VideoEncoder} EncodedVideoChunk=${typeof (globalThis as any).EncodedVideoChunk} VideoFrame=${typeof (globalThis as any).VideoFrame} gDM=${typeof (navigator as any).mediaDevices?.getDisplayMedia}`,
    )
  } catch {  }
  let hasRTC: boolean
  try { hasRTC = typeof RTCPeerConnection !== 'undefined' && !!RTCPeerConnection } catch { hasRTC = false }
  let hasMediaDevices: boolean
  let hasGetUserMedia: boolean
  try {
    const md: any = typeof navigator !== 'undefined' ? (navigator as any).mediaDevices : null
    hasMediaDevices = !!md
    hasGetUserMedia = !!(md && typeof md.getUserMedia === 'function')
  } catch { hasMediaDevices = false; hasGetUserMedia = false }
  let hasMediaRecorder: boolean
  try { hasMediaRecorder = typeof MediaRecorder !== 'undefined' && !!MediaRecorder } catch { hasMediaRecorder = false }
  let hasAudioContext: boolean
  try {
    if (typeof AudioContext !== 'undefined' && AudioContext) hasAudioContext = true
    else {
      const w: any = typeof window !== 'undefined' ? (window as any) : null
      hasAudioContext = !!(w && w.webkitAudioContext)
    }
  } catch { hasAudioContext = false }
  const missing: string[] = []
  if (!hasRTC) {
    if (nativeVoiceAvailable === true) missing.push('WebRTC na página (a voz nativa em Rust cobre)')
    else missing.push('WebRTC (RTCPeerConnection ausente)')
  }
  if (!hasGetUserMedia) {
    missing.push(hasMediaDevices
      ? 'microfone (getUserMedia ausente)'
      : 'microfone (mediaDevices/getUserMedia ausente)')
  }
  let level: CallsSupportLevel
  try { level = getCallsSupport() } catch { level = 'none' }
  if (level === 'none') {
    if (!hasMediaRecorder) missing.push('gravador de áudio (MediaRecorder ausente)')
    if (!hasAudioContext) missing.push('saída de áudio (AudioContext ausente)')
  }
  let isWebViewLike = false
  try {
    const ua: string = typeof navigator !== 'undefined' ? String((navigator as any).userAgent ?? '') : ''
    if (!hasRTC && (hasMediaDevices || hasMediaRecorder || hasAudioContext)) isWebViewLike = true
    if (/;\s*wv\)|Version\/.*Chrome\/.*Mobile|FBAN|FBAV|Instagram|Line\//i.test(ua)) isWebViewLike = true
  } catch {  }
  return { hasRTC, hasMediaDevices, hasGetUserMedia, hasMediaRecorder, hasAudioContext, missing, isWebViewLike, level }
}
export function canUseRelayCalls(): boolean {
  try { return !isDirectOnlyMode() && (supportsRelayFallback() || supportsRelayPlayback()) } catch { return false }
}
function relayRouteHint(): string {
  return isDirectOnlyMode()
    ? 'modo somente direto ativo: relay e TURN desligados — NAT restritivo/CGNAT pode impedir'
    : 'configure um TURN ou ative o modo compatibilidade nos dois lados'
}
export function getCallsUnavailableMessage(): string {
  try {
    const d = diagnoseCallsSupport()
    if (d.level !== 'none') return CALLS_UNAVAILABLE_MSG
    const what = d.missing.length > 0 ? `falta ${d.missing.join('; ')}` : 'recursos de áudio indisponíveis'
    const native = (() => {
      try {
        const g: any = globalThis as any
        return !!(g.__TAURI__ || g.__TAURI_INTERNALS__ || g.__TAURI_METADATA__)
      } catch { return false }
    })()
    const isLinuxDesktop = (() => {
      try { return !/android|iphone|ipad/i.test(navigator.userAgent) } catch { return false }
    })()
    if (native && isLinuxDesktop && !d.hasRTC) {
      return `${CALLS_UNAVAILABLE_MSG}: ${what}. Este é o WebKitGTK do Linux, que vem compilado sem WebRTC — não é falta de atualização, e não há como corrigir pelo app. A voz nativa em Rust também não subiu (sem dispositivo de áudio, ou desligada por DISTORRENT_NO_NATIVE_VOICE=1), então no desktop Linux resta a conversa por texto.`
    }
    let hint: string
    if (native) {
      hint = 'atualize o Android System WebView pela Play Store e libere a permissão de microfone nas configurações do app'
    } else {
      hint = CALLS_UPDATE_WEBVIEW_HINT
    }
    return `${CALLS_UNAVAILABLE_MSG}: ${what}. ${hint}`
  } catch { return CALLS_UNAVAILABLE_MSG }
}

let localMediaNotice: ((msg: string) => void) | null = null
export function setLocalMediaNotice(cb: ((msg: string) => void) | null) {
  localMediaNotice = cb
}
export { describeMediaError, comFilaDeCaptura }
import { describeMediaError, comFilaDeCaptura } from './callMediaGate'

async function getLocalMedia(constraints: MediaStreamConstraints): Promise<MediaStream | null> {
  return comFilaDeCaptura(() => getLocalMediaInner(constraints))
}

async function getLocalMediaInner(constraints: MediaStreamConstraints): Promise<MediaStream | null> {
  try {
    const md: any = (typeof navigator !== 'undefined' ? (navigator as any).mediaDevices : null)
    if (!md?.getUserMedia) {
      try { localMediaNotice?.('microfone indisponível neste aparelho (getUserMedia ausente)') } catch {  }
      return null
    }
    const merged: MediaStreamConstraints = { ...constraints }
    if (constraints.audio) {
      const baseAudio = audioConstraintsFromPrefs(mediaPrefs)
      merged.audio = constraints.audio === true
        ? baseAudio
        : { ...baseAudio, ...(constraints.audio as MediaTrackConstraints) }
    }
    if (constraints.video && typeof constraints.video === 'object') {
      const baseVideo = videoConstraintsFromPrefs(mediaPrefs)
      merged.video = { ...baseVideo, ...(constraints.video as MediaTrackConstraints) }
    }
    try {
      return await md.getUserMedia(merged)
    } catch (e) {
      const nome = (e as Error)?.name ?? ''
      const usaDeviceExato = !!mediaPrefs.videoInputId || !!mediaPrefs.audioInputId
      if (
        usaDeviceExato &&
        (nome === 'OverconstrainedError' || nome === 'NotFoundError' || nome === 'NotReadableError')
      ) {
        try {
          const s = await md.getUserMedia({
            ...merged,
            audio: merged.audio
              ? {
                  echoCancellation: mediaPrefs.echoCancellation,
                  noiseSuppression: mediaPrefs.noiseSuppression,
                  autoGainControl: mediaPrefs.autoGainControl,
                  channelCount: 1,
                }
              : merged.audio,
            video: merged.video
              ? { ...videoConstraintsFromPrefs({ ...mediaPrefs, videoInputId: '' }) }
              : merged.video,
          })
          setCallMediaPrefs({ audioInputId: '', videoInputId: '' })
          try { localMediaNotice?.('o aparelho salvo não está mais disponível — usei o microfone/câmera padrão') } catch {  }
          return s
        } catch {  }
      }
      if (merged.video && (e as Error)?.name === 'OverconstrainedError') {
        const quedas: MediaTrackConstraints[] = [
          { width: { min: 640, ideal: 1280 }, height: { min: 480, ideal: 720 }, frameRate: { min: 15, ideal: 30 } },
          { width: { min: 640, ideal: 1280 }, height: { min: 480, ideal: 720 }, frameRate: { min: 15, ideal: 60, max: 60 } },
          { width: { min: 320, ideal: 640 }, height: { min: 240, ideal: 480 }, frameRate: { min: 15, ideal: 30 } },
        ]
        for (const q of quedas) {
          try {
            return await md.getUserMedia({ ...merged, video: q })
          } catch {  }
        }
        try {
          localMediaNotice?.('câmera não aceitou as resoluções pedidas — seguindo só com voz')
          return await md.getUserMedia({ ...merged, video: false })
        } catch {  }
      }
      if (merged.video && (e as Error)?.name === 'NotReadableError') {
        for (const espera of [300, 700, 1200, 2000]) {
          await new Promise((r) => setTimeout(r, espera))
          try {
            const s = await md.getUserMedia(merged)
            try { setLocalMediaNotice(null) } catch {  }
            return s
          } catch {  }
        }
      }
      if (merged.video && (e as Error)?.name !== 'OverconstrainedError') {
        try {
          const s = await md.getUserMedia({ ...merged, video: false })
          const why = describeMediaError(e)
          try { localMediaNotice?.(`${why ? `${why.split(' — ')[0]} — ` : ''}seguindo só com voz`) } catch {  }
          return s
        } catch {  }
      }
      if ((e as Error)?.name === 'AbortError') {
        for (const espera of [250, 900]) {
          await new Promise((r) => setTimeout(r, espera))
          try {
            return await md.getUserMedia(merged)
          } catch {  }
        }
        try {
          return await md.getUserMedia({ ...merged, video: false })
        } catch {  }
      }
      const honest = describeMediaError(e)
      try { localMediaNotice?.(honest ?? `falha ao abrir microfone/câmera (${(e as Error)?.name ?? 'erro'})`) } catch {  }
      return null
    }
  } catch { return null }
}

export {
  ICE_DISCONNECTED_GRACE_MS,
  RUNG_LABEL,
  buildPeerDiagnostics,
  type IceFailureState,
  type IceFailureInfo,
  type IceMediaReport,
  type DistorrentNatEndpoint,
  type MediaRung,
  type CallDiagnostics,
} from './callDiagnostics'
import {
  ICE_DISCONNECTED_GRACE_MS,
  buildPeerDiagnostics,
  type DistorrentNatEndpoint,
  type CallDiagnostics,
  type IceFailureInfo,
  type IceMediaReport,
} from './callDiagnostics'

type IceFailureListener = (info: IceFailureInfo) => void
const iceFailureListeners = new Set<IceFailureListener>()
export function subscribeIceFailures(cb: IceFailureListener): () => void {
  iceFailureListeners.add(cb)
  return () => { iceFailureListeners.delete(cb) }
}
function emitIceFailure(info: IceFailureInfo) {
  iceFailureListeners.forEach(cb => { try { cb(info) } catch {  } })
}

export interface IceRecoveredInfo { fp: string; callId: string }
type IceRecoveredListener = (info: IceRecoveredInfo) => void
const iceRecoveredListeners = new Set<IceRecoveredListener>()
export function subscribeIceRecovered(cb: IceRecoveredListener): () => void {
  iceRecoveredListeners.add(cb)
  return () => { iceRecoveredListeners.delete(cb) }
}
function emitIceRecovered(info: IceRecoveredInfo) {
  iceRecoveredListeners.forEach(cb => { try { cb(info) } catch {  } })
}
export {
  RELAY_TIMESLICE_MS,
  RELAY_ICE_FAIL_MS,
  RELAY_MAX_DELAY_MS,
  RELAY_MID,
  RELAY_VIA_LABEL,
  RELAY_BC_NAME,
  RELAY_WINDOW_EVENT,
  isRelayChunkPayload,
  supportsRelayPlayback,
  supportsRelayFallback,
  type RelayChunkPayload,
} from './callRelayCodec'
import {
  RELAY_TIMESLICE_MS,
  RELAY_MAX_DELAY_MS,
  RELAY_MID,
  RELAY_BC_NAME,
  RELAY_WINDOW_EVENT,
  isRelayChunkPayload,
  buildRelayRecorder,
  b64ToBytes,
  supportsRelayPlayback,
  supportsRelayFallback,
  type RelayChunkPayload,
} from './callRelayCodec'
export type CallsSupportLevel = 'full' | 'none'
let nativeVoiceAvailable: boolean | null = null
let nativeRoute: string | null = null

export async function detectNativeVoice(force?: boolean): Promise<boolean> {
  if (!force && nativeVoiceAvailable !== null) return nativeVoiceAvailable
  try {
    nativeVoiceAvailable = await services.voiceMediaAvailable()
  } catch {
    nativeVoiceAvailable = false
  }
  return nativeVoiceAvailable
}

export function resetNativeVoiceCache(): void {
  nativeVoiceAvailable = null
}

export function getCallsSupport(): CallsSupportLevel {
  try { if (supportsCalls()) return 'full' } catch {  }
  if (nativeVoiceAvailable === true) return 'full'
  return 'none'
}

function readIceReport(pc: RTCPeerConnection, stats: RTCStatsReport): IceMediaReport {
  const byId = new Map<string, any>()
  try { stats.forEach((r: any) => { if (r && r.id) byId.set(String(r.id), r) }) } catch {  }
  let pair: any = null
  try {
    stats.forEach((r: any) => {
      if (r && r.type === 'candidate-pair' && (r.nominated || r.selected)) pair = r
    })
    if (!pair) stats.forEach((r: any) => {
      if (!pair && r && r.type === 'candidate-pair' && r.state === 'succeeded') pair = r
    })
  } catch {  }
  const local = pair ? byId.get(String(pair.localCandidateId ?? '')) : null
  const remote = pair ? byId.get(String(pair.remoteCandidateId ?? '')) : null
  let bytesOut = 0
  try {
    stats.forEach((r: any) => {
      if (r && r.type === 'outbound-rtp' && typeof r.bytesSent === 'number') bytesOut += r.bytesSent
    })
  } catch {  }
  const rtt = pair && typeof pair.currentRoundTripTime === 'number' ? Math.round(pair.currentRoundTripTime * 1000) : null
  return {
    iceState: String(pc.iceConnectionState ?? 'unknown'),
    localType: local ? String(local.candidateType ?? '') || null : null,
    remoteType: remote ? String(remote.candidateType ?? '') || null : null,
    rttMs: rtt,
    bytesOut,
  }
}

function logIceState(pc: RTCPeerConnection, fp: string, callId: string) {
  let grace: ReturnType<typeof setTimeout> | null = null
  const clearGrace = () => {
    try { if (grace) clearTimeout(grace) } catch {  }
    grace = null
  }
  try {
    pc.oniceconnectionstatechange = () => {
      const st = pc.iceConnectionState
      console.debug(`[call] ICE ${callId} peer=${fp.slice(0, 8)} state=${st}`)
      try {
        if (st === 'failed') {
          clearGrace()
          emitIceFailure({ fp, callId, state: 'failed' })
        } else if (st === 'disconnected') {
          clearGrace()
          try {
            grace = setTimeout(() => {
              try {
                const cur = pc.iceConnectionState
                if (cur === 'disconnected') emitIceFailure({ fp, callId, state: 'disconnected' })
                else if (cur === 'failed') emitIceFailure({ fp, callId, state: 'failed' })
              } catch {  }
            }, ICE_DISCONNECTED_GRACE_MS)
          } catch {  }
        } else if (st === 'connected' || st === 'completed') {
          clearGrace()
          emitIceRecovered({ fp, callId })
        }
      } catch {  }
    }
  } catch {  }
}

export class CallManager {
  private pcs = new Map<string, RTCPeerConnection>()
  private cameraBusy = false
  private pendingIce = new Map<string, Map<string, RTCIceCandidateInit[]>>()
  private localIce = new Map<string, RTCIceCandidate[]>()
  private pendingOffers = new Map<string, { callId: string; sdp: string }>()
  /** `call_accepted` que chegou antes do state (one-shot no fio). */
  private pendingAccepts = new Map<string, number>()
  private pendingRingings = new Map<string, number>()
  private pendingVoiceJoins = new Map<string, Set<string>>()
  private pendingVoiceStates = new Map<string, Map<string, { muted: boolean; deafened: boolean }>>()
  private acceptedCalls = new Set<string>()
  private lastRemoteOffer = new Map<string, string>()
  private iceRestarts = new Map<string, number>()
  private ultimaTrocaDeRede = 0
  private netOff: (() => void) | null = null
  private iceRestartTimers = new Map<string, ReturnType<typeof setTimeout>>()
  private offerQueue = new Map<string, Promise<unknown>>()
  private iceServersUsed: RTCIceServer[] | null = null
  private iceReports = new Map<string, IceMediaReport>()
  private distorrentNat: DistorrentNatEndpoint | null = null
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null
  private static readonly RECONNECT_TIMEOUT_MS = 45_000
  private static readonly RECONNECT_LINK_GRACE_MS = 20_000
  private static readonly VOICE_LEFT_LINK_GRACE_MS = 20_000
  private pendingVoiceRemovals = new Map<string, ReturnType<typeof setTimeout>>()
  private callPeers = new Set<string>()
  private static readonly RELAY_CONNECT_GRACE_MS = 2_500
  private relayFallbackTimer: ReturnType<typeof setTimeout> | null = null
  private nativeVoiceTimer: ReturnType<typeof setInterval> | null = null
  private nativeVoiceSince = -1
  private endedCalls = new Set<string>()
  private pairStuckSince = new Map<string, number>()
  private soloWaitSince = new Map<string, number>()
  private accepting = new Set<string>()
  private leavingCalls = new Set<string>()
  private starting = false
  private roomConvId: string | null = null
  private collectiveRoom = false
  /** A chamada atual nasceu numa conversa de grupo: dura até o último sair. */
  private callIsGroup = false
  private micRecoveryTimer: ReturnType<typeof setTimeout> | null = null
  private micRecoveryAttempts = 0
  private watchedMicTrack: MediaStreamTrack | null = null
  private roomTimer: ReturnType<typeof setInterval> | null = null
  private ringRetry: { callId: string; kind: CallKind; targets: string[]; group: boolean } | null = null
  private ringTimer: ReturnType<typeof setInterval> | null = null
  private static readonly RING_RETRY_MS = 6_000
  private connectTimer: ReturnType<typeof setTimeout> | null = null
  private static readonly CONNECT_TIMEOUT_MS = 20_000
  private outgoingTimer: ReturnType<typeof setTimeout> | null = null
  private static readonly OUTGOING_TIMEOUT_MS = 45_000
  /** Prorrogação quando o link do convidado está sendo reaberto (relay/Pong). */
  private static readonly OUTGOING_LINK_GRACE_MS = 20_000
  private incomingTimer: ReturnType<typeof setTimeout> | null = null
  private static readonly INCOMING_TIMEOUT_MS = 60_000
  private static readonly NATIVE_VOICE_TIMEOUT_MS = 45_000
  private connectWatchdogGrants = 0
  private relayRecDedicated = false
  private localStream: MediaStream | null = null
  private screenStream: MediaStream | null = null
  private screenAudioSenders = new Map<RTCPeerConnection, RTCRtpSender>()
  private screenOp: Promise<unknown> = Promise.resolve()
  private screenGen = 0
  private screenSource: 'monitor' | 'window' = 'monitor'
  private screenOptions: ScreenShareOptions = { ...SCREEN_DEFAULT_OPTIONS }
  private screenQualityCeiling: ScreenQualityKey = ceilingOf(SCREEN_DEFAULT_OPTIONS.quality)
  private screenEnv: ScreenEnvironment = detectScreenEnvironment(getScreenShareBackend() === 'native')
  private screenMonitor = new ScreenCaptureMonitor()
  private screenStats = new ScreenStatsCollector()
  private screenMetrics: ScreenShareMetrics = emptyScreenMetrics()
  private screenStatsTimer: ReturnType<typeof setInterval> | null = null
  private screenError: { code: ScreenShareErrorCode; message: string } | null = null
  private screenRecoveryAttempts = 0
  private screenBadSamples = 0
  private screenGoodSamples = 0
  private screenTrackMuted = false
  private static readonly SCREEN_MAX_RECOVERY = 5
  private screenRecoveryTimer: ReturnType<typeof setTimeout> | null = null
  private screenLastSize = ''
  public onScreenDebug: ((m: ScreenShareMetrics & { options: ScreenShareOptions; env: ScreenEnvironment; error: { code: ScreenShareErrorCode; message: string } | null }) => void) | null = null
  public onRoomsChanged: (() => void) | null = null
  private collab: CallCollabSession | null = null
  private collabListeners = new Set<(v: CollabView | null) => void>()
  private lastCollabSyncAt = 0
  private onUpdate: (s: CallState | null) => void = () => {}
  private state: CallState | null = null
  private myFp = ''
  private lastPhase: CallPhase = 'idle'
  private engineOff?: () => void
  private quality: CallQuality = getStoredQuality()
  private qualityNotice: string | null = null
  private statsTimer: ReturnType<typeof setInterval> | null = null
  private rosterTimer: ReturnType<typeof setInterval> | null = null
  private repairTimer: ReturnType<typeof setInterval> | null = null
  private signalRetryTimer: ReturnType<typeof setInterval> | null = null
  private static readonly SIGNAL_RETRY_MS = 4_000
  private badWindows = 0
  private prevLost = new Map<string, number>()
  private healthTimer: ReturnType<typeof setInterval> | null = null
  private phaseMark: { callId: string; phase: CallPhase; since: number } | null = null
  private lastPeerProofAt = 0
  private prevMediaCounters = new Map<string, number>()
  public onQualityNotice: ((msg: string) => void) | null = null
  public onCallNotice: ((msg: string) => void) | null = null
  public onIceFailed: ((info: IceFailureInfo) => void) | null = null
  public onIncomingGone: ((callId: string) => void) | null = null
  private iceFailOff: (() => void) | null = null
  private relayManual = false
  private relayActive = false
  private relayReason: string | null = null
  private relaySeq = 0
  private relayHeaderBytes: Uint8Array | null = null
  private relayRecorder: MediaRecorder | null = null
  private relayRecStream: MediaStream | null = null
  private relayRecTrack: MediaStreamTrack | null = null
  private relayFxSeq = 0
  private relayFxHeaderBytes: Uint8Array | null = null
  private relayFxRecorder: MediaRecorder | null = null
  private relayAudioCtx: AudioContext | null = null
  /** Contexto de mixagem do soundboard (separado do relay). */
  private sfxCtx: AudioContext | null = null
  private sfxDestination: MediaStreamAudioDestinationNode | null = null
  private fxDestination: MediaStreamAudioDestinationNode | null = null
  private fxSenders = new Map<RTCPeerConnection, RTCRtpSender>()
  /** PCs cujo SDP já anunciou a m-line de efeitos (evita renegociar a cada som). */
  private fxSignaled = new WeakSet<RTCPeerConnection>()
  private voiceAudioSenders = new Map<RTCPeerConnection, RTCRtpSender>()
  private sfxMicSource: MediaStreamAudioSourceNode | null = null
  private remoteFxStreamIds = new Map<string, string>()
  private remoteFxTrackIds = new Map<string, string>()
  /** Sender de áudio ao qual o soundboard está ligado (o da track do mic). */
  private sfxSender: RTCRtpSender | null = null
  /** Track de microfone usada pelo sink atual (revalida troca de dispositivo). */
  private sfxMicTrack: MediaStreamTrack | null = null
  private relayQueues = new Map<string, { nextSeq: number; nextTime: number; pending: Map<number, { buf: AudioBuffer; ts: number }> }>()
  private relayPlaybackGains = new Map<string, GainNode>()
  /** Efeitos viajam em chunks próprios para terem mute por pessoa. */
  private relayFxQueues = new Map<string, { nextSeq: number; nextTime: number; pending: Map<number, { buf: AudioBuffer; ts: number }> }>()
  private relayFxPlaybackGains = new Map<string, GainNode>()
  private relayBc: BroadcastChannel | null = null
  private iceRecoveredOff: (() => void) | null = null
  private relayWindowHandler: ((e: Event) => void) | null = null

  private readonly getIdentity: () => { fingerprint: string; nickname: string } | null

  constructor(getIdentity: () => { fingerprint: string; nickname: string } | null) {
    this.getIdentity = getIdentity
  }

  bind(cb: (s: CallState | null) => void) {
    try { this.netOff?.() } catch {  }
    const aoMudarRede = () => this.onNetworkChanged('sem conexão')
    const aoVoltar = () => this.onNetworkChanged('conexão de volta')
    try {
      window.addEventListener('online', aoVoltar)
      window.addEventListener('offline', aoMudarRede)
      this.netOff = () => {
        try { window.removeEventListener('online', aoVoltar) } catch {  }
        try { window.removeEventListener('offline', aoMudarRede) } catch {  }
      }
    } catch {
      this.netOff = null
    }
    this.onUpdate = (s) => {
      try { this.noteCallPhase(s) } catch {  }
      try { this.syncCollabSession() } catch {  }
      if (s) {
        try {
          const withScreen = s as CallState
          if (withScreen.localScreenStream !== (this.screenStream ?? null)) {
            withScreen.localScreenStream = this.screenStream ?? null
          }
          if (withScreen.localStream !== (this.localStream ?? null)) {
            withScreen.localStream = this.localStream ?? null
          }
          withScreen.participants = (withScreen.participants ?? []).map((p) => ({ ...p }))
        } catch {  }
      }
      cb(s)
    }
    try { setLocalMediaNotice((m) => { try { this.onCallNotice?.(m) } catch {  } }) } catch {  }
    try { const me = this.getIdentity(); if (me && !this.myFp) this.myFp = me.fingerprint } catch {  }
    try { this.engineOff?.() } catch {  }
    this.engineOff = services.subscribe((ev: any) => {
      const meForRoute = this.getIdentity()
      if (!callEventTargetsMe(ev, meForRoute?.fingerprint ?? this.myFp)) return
      const fpOk = typeof ev?.from_fp === 'string' && ev.from_fp.length > 0
      if (fpOk && (ev.type === 'call_offer' || ev.type === 'call_answer' || ev.type === 'call_ice')) {
        try {
          const meNow = this.getIdentity()
          if (meNow && ev.from_fp === meNow.fingerprint) return
        } catch {  }
      }
      if (ev.type === 'call_offer' && fpOk) {
        try { if (this.state && (ev as any).call_id === this.state.callId) this.promoteOnSignal(String((ev as any).call_id ?? '')) } catch {  }
        this.handleOffer(ev.from_fp, ev.call_id, ev.sdp)
      }
      if (ev.type === 'call_answer' && fpOk) {
        this.handleAnswer(ev.from_fp, ev.call_id, ev.sdp)
      }
      if (ev.type === 'call_ice' && fpOk) {
        try { if (this.state && (ev as any).call_id === this.state.callId) this.promoteOnSignal(String((ev as any).call_id ?? '')) } catch {  }
        this.handleIce(ev.from_fp, ev.call_id, ev.candidate, ev.mid)
      }
      if ((ev.type === 'call_signal' || ev.type === 'call-signal' || ev.type === 'call_relay') && fpOk) {
        try {
          const payload = (ev as any).payload ?? (ev as any).data ?? (ev as any).sdp ?? (ev as any).signal ?? ''
          if (typeof payload === 'string' && payload.indexOf('audio-chunk') >= 0) {
            this.handleRelayChunk(ev.from_fp, ev.call_id, payload)
          }
        } catch {  }
      }
      if (ev.type === 'call_incoming' && typeof ev.call_id === 'string') {
        try {
          const meNow = this.getIdentity()
          if (meNow && ev.from_fp === meNow.fingerprint) return
        } catch {  }
        if (!this.state || !isCallPhaseActive(this.state.phase)) {
          const me = this.getIdentity()
          if (me) {
            this.myFp = me.fingerprint
          this.state = {
            callId: String(ev.call_id),
            kind: (ev.kind === 'video' ? 'video' : 'voice') as CallKind,
            convId: '',
            phase: 'incoming',
            muted: false,
            deafened: false,
            cameraOn: false,
            sharing: false,
            participants: [{ fp: me.fingerprint, nickname: me.nickname }],
            startAt: Date.now(),
            quality: this.quality,
            ...(nativeVoiceAvailable === true ? { nativeMedia: true } : {}),
            accepted: false,
          } as unknown as CallState
          this.collectiveRoom = false
          this.stopMicRecovery()
            this.startIncomingWatchdog()
            this.onUpdate({ ...this.state })
          }
        }
      }
      if (ev.type === 'call_accepted') {
        if (this.state && this.state.callId === ev.call_id) {
          this.state.accepted = true
          this.applyPhase('accept')
          this.announceSelfToRoom(ev.call_id)
        }
        // `call_accepted` é one-shot no fio: guardar aqui cobre o caso de ele
        // chegar durante o `call_invite`, antes do state existir.
        else this.pendingAccepts.set(String(ev.call_id ?? ''), Date.now())
      }
      if (ev.type === 'call_ringing') {
        if (this.state && this.state.callId === ev.call_id) {
          this.state.ringing = true
          this.onUpdate({ ...this.state })
        } else this.pendingRingings.set(String(ev.call_id ?? ''), Date.now())
      }
      if (ev.type === 'call_rejected') {
        if (this.state && this.state.callId === ev.call_id) {
          const fp = String((ev as { from_fp?: string }).from_fp ?? '')
          const coletiva = this.isCollectiveCall(this.state)
          if (coletiva) {
            if (fp && fp !== this.myFp) {
              this.pendingOffers.delete(fp)
              try { this.pcs.get(fp)?.close() } catch {  }
              this.pcs.delete(fp)
              this.iceRestarts.delete(fp)
              this.localIce.delete(fp)
              this.lastRemoteOffer.delete(fp)
              this.pendingIce.delete(fp)
              const st = this.state
              if (st && removeVoiceParticipant(st.participants, fp)) {
                this.onUpdate({ ...st })
              } else if (st) {
                this.onUpdate({ ...st })
              }
              this.onCallNotice?.(`${fp.slice(0, 8)} não entrou na chamada`)
            }
          } else {
            this.applyPhase('remote-reject')
            this.onIncomingGone?.(String(ev.call_id))
            const motivo = String((ev as { reason?: string }).reason ?? '').trim()
            this.onCallNotice?.(motivo || 'chamada recusada')
            void this.leave()
          }
        }
      }
      if (ev.type === 'call_participant_added') {
        this.onParticipantAdded(String(ev.call_id ?? ''), String(ev.fp ?? ''))
      }
      if (ev.type === 'voice_joined' && typeof ev.community_id === 'string' && typeof ev.channel_id === 'string') {
        this.onVoiceParticipantJoined(`voice-${ev.community_id}-${ev.channel_id}`, String(ev.fp ?? ''))
      }
      if (ev.type === 'voice_left' && typeof ev.community_id === 'string' && typeof ev.channel_id === 'string') {
        this.onVoiceParticipantLeft(`voice-${ev.community_id}-${ev.channel_id}`, String(ev.fp ?? ''))
      }
      if (ev.type === 'voice_state_changed' && typeof ev.community_id === 'string' && typeof ev.channel_id === 'string') {
        this.onVoiceParticipantState(
          `voice-${ev.community_id}-${ev.channel_id}`,
          String(ev.fp ?? ''),
          !!ev.muted,
          !!ev.deafened,
        )
      }
      if (ev.type === 'screen_share_offer') {
        this.onScreenShareSignal(String(ev.call_id ?? ''), String(ev.from_fp ?? ''), String(ev.sdp ?? ''))
      }
      if (ev.type === 'peer_offline' && typeof (ev as any).fp === 'string') this.onPeerGone((ev as any).fp)
      if (ev.type === 'peer_online' && typeof (ev as any).fp === 'string') this.onPeerBack((ev as any).fp)
      if ((ev as any).type === 'nat_endpoint') {
        try {
          const addr = String((ev as any).addr ?? '')
          const source = String((ev as any).source ?? '')
          if (addr && source) this.distorrentNat = { addr, source }
        } catch {  }
      }
      if (ev.type === 'call_ended') {
        const st = this.state
        if (st && st.callId === ev.call_id) {
          const wasIncoming = st.phase === 'incoming'
          const fp = String((ev as { from_fp?: string }).from_fp ?? '')
          if (this.isCollectiveCall(st)) this.collectiveRoom = true
          const saiuEu = !!fp && fp === this.myFp
          const outros = (st.participants ?? []).filter(
            (p) => !!p.fp && p.fp !== this.myFp && p.fp !== fp,
          )
          const decisao = leaveOutcome({
            collective: this.collectiveRoom,
            othersRemain: outros.length > 0,
          })
          if (decisao === 'keep' && !saiuEu) {
            if (fp && fp !== this.myFp) this.removePeerEverywhere(st.callId, fp)
            return
          }
          this.applyPhase('remote-ended')
          if (wasIncoming) {
            this.onCallNotice?.('chamada perdida')
            this.onIncomingGone?.(st.callId)
          }
          this.leave()
        }
      }
    })
    try { this.iceFailOff?.() } catch {  }
    this.iceFailOff = subscribeIceFailures((info) => {
      const st = this.state
      const aguardando = !!st && info.callId === st.callId
        && st.accepted !== true
        && this.outrosParticipantes(st) === 0
        && !this.isCollectiveCall(st)
      try { if (!aguardando) this.onIceFailed?.(info) } catch {  }
      try {
        if (st && info.callId === st.callId && !aguardando) {
          this.setFailureCause(
            info.state === 'failed'
              ? `ICE failed com ${info.fp.slice(0, 8)} (sem rota direta nem via TURN; NAT restritivo/CGNAT ou TURN fora)`
              : `rota com ${info.fp.slice(0, 8)} caiu (disconnected >12s; rede trocou/caiu — tentando ICE restart)`,
          )
          this.applyPhase('ice-failed')
          if (st.phase === 'reconnecting' && !this.reconnectTimer) this.startReconnectWatchdog()
          const pc = this.pcs.get(info.fp)
          if (pc) void this.tryIceRestart(info.fp, pc, st.callId, info.state === 'disconnected')
        }
      } catch {  }
    })
    try { this.iceRecoveredOff?.() } catch {  }
    try {
      this.iceRecoveredOff = subscribeIceRecovered((info) => {
        try {
          if (!this.state || info.callId !== this.state.callId) return
          const p = this.state.participants.find((x: any) => x.fp === info.fp)
          if (p) p.disconnected = false
          this.iceRestarts.delete(info.fp)
          const pending = this.iceRestartTimers.get(info.fp)
          if (pending) clearTimeout(pending)
          this.iceRestartTimers.delete(info.fp)
          this.applyPhase('media-connected')
          this.requestCollabSync()
        } catch {  }
      })
    } catch { this.iceRecoveredOff = null }
    this.ensureRelayTransport()
    this.startCallHealthMonitor()
    try {
      if (this.state) this.onUpdate({ ...this.state } as CallState)
    } catch {  }
  }

  unbind() {
    this.stopCallHealthMonitor()
    this.engineOff?.()
    try { this.netOff?.() } catch {  }
    this.netOff = null
    try { setLocalMediaNotice(null) } catch {  }
    try { this.iceFailOff?.() } catch {  }
    this.iceFailOff = null
    try { this.iceRecoveredOff?.() } catch {  }
    this.iceRecoveredOff = null
    this.teardownRelayTransport()
  }

  private startCallHealthMonitor() {
    if (this.healthTimer) return
    try {
      this.healthTimer = setInterval(() => { void this.releaseStaleState() }, 30_000)
    } catch { this.healthTimer = null }
  }

  private stopCallHealthMonitor() {
    try { if (this.healthTimer) clearInterval(this.healthTimer) } catch {  }
    this.healthTimer = null
  }

  /** Marca quando a fase atual começou; trocar de fase reinicia a carência. */
  private noteCallPhase(st: CallState | null) {
    if (!st) return
    const m = this.phaseMark
    if (!m || m.callId !== st.callId || m.phase !== st.phase) {
      this.phaseMark = { callId: st.callId, phase: st.phase, since: Date.now() }
      if (st.phase === 'connected' && !this.lastPeerProofAt) this.lastPeerProofAt = Date.now()
    }
  }

  private livenessSnapshot(st: CallState): CallLivenessInput {
    const now = Date.now()
    this.noteCallPhase(st)
    let hasMediaPair = false
    let mediaPairLive = false
    for (const pc of this.pcs.values()) {
      hasMediaPair = true
      if (
        pc.connectionState === 'connected'
        || pc.iceConnectionState === 'connected'
        || pc.iceConnectionState === 'completed'
      ) {
        mediaPairLive = true
        break
      }
    }
    const mark = this.phaseMark
    const daFase = mark && mark.callId === st.callId && mark.phase === st.phase
      ? now - mark.since
      : 0
    // Relay-only não tem RTCPeerConnection: o áudio chega em chunks e também
    // conta como par vivo (a prova é atualizada a cada chunk).
    if (this.relayActive) {
      hasMediaPair = true
      mediaPairLive = true
    }
    return {
      phase: st.phase,
      accepted: st.accepted === true,
      ageMs: now - (st.startAt || now),
      phaseAgeMs: daFase,
      remoteParticipants: this.outrosParticipantes(st),
      collective: this.isCollectiveCall(st),
      nativeMedia: st.nativeMedia === true,
      hasMediaPair,
      mediaPairLive,
      lastPeerProofAt: this.lastPeerProofAt || null,
      nowMs: now,
    }
  }

  /**
   * Timers podem ficar suspensos em background e deixar uma chamada morta
   * bloqueando novas. Só libera com evidência de que não há mais mídia.
   */
  private async releaseStaleState(exceptCallId?: string): Promise<boolean> {
    const st = this.state
    if (!st || (exceptCallId && st.callId === exceptCallId)) return false
    if (this.starting || this.leavingCalls.has(st.callId) || this.accepting.size > 0) return false
    const motivo = staleCallReason(this.livenessSnapshot(st))
    if (!motivo) return false
    const callId = st.callId
    this.setFailureCause(`chamada anterior encerrada automaticamente (${motivo})`)
    this.onCallNotice?.(`chamada anterior sem sinal — liberando para uma nova (${motivo})`)
    if (st.phase === 'incoming') {
      try { this.onIncomingGone?.(callId) } catch {  }
    }
    await this.forceReset()
    return true
  }

  isAccepting(callId: string): boolean {
    return this.accepting.has(callId)
  }

  private resetCallLiveness() {
    this.phaseMark = null
    this.lastPeerProofAt = 0
    this.prevMediaCounters.clear()
  }

  getPhase(): CallPhase {
    return this.state?.phase ?? this.lastPhase
  }

  private applyPhase(ev: CallEvent): CallPhase | null {
    try {
      const st = this.state
      if (!st) return null
      const anterior = st.phase
      const next = nextCallPhase(st.phase, ev)
      if (next !== st.phase) {
        st.phase = next
        this.lastPhase = next
        this.noteCallPhase(st)
        if (next === 'connected') {
          st.routeLost = false
          this.setFailureCause(null)
        }
        // 1:1 ainda sem aceite continua sendo discagem mesmo se um sinal
        // espúrio empurrou a fase para connecting/reconnecting.
        const esperandoAtendimento = next !== 'incoming'
          && st.accepted !== true
          && this.outrosParticipantes(st) === 0
          && !this.isCollectiveCall(st)
        if (next === 'outgoing') this.startOutgoingWatchdog()
        else if (!esperandoAtendimento || (next !== 'connecting' && next !== 'reconnecting')) {
          this.stopOutgoingWatchdog()
        }
        if (
          next !== 'outgoing'
          && next !== 'connecting'
          && !(next === 'reconnecting' && esperandoAtendimento)
        ) this.stopRingRetry()
        if (next === 'incoming') this.startIncomingWatchdog()
        else this.stopIncomingWatchdog()
        if (next === 'reconnecting') this.startReconnectWatchdog()
        if (next === 'connected' || next === 'failed') this.stopReconnectWatchdog()
        if (next === 'connecting') this.startConnectWatchdog()
        if (next !== 'connecting') this.stopConnectWatchdog()
        if (next === 'ended' || next === 'rejected' || next === 'failed' || next === 'missed') {
          this.stopOutgoingWatchdog()
          this.stopIncomingWatchdog()
          this.stopConnectWatchdog()
        }
        this.onUpdate({ ...st })
      }
      this.syncCollabSession()
      if (next === 'connected' && anterior !== 'connected') this.requestCollabSync()
      return next
    } catch {  }
    return null
  }

  private startOutgoingWatchdog(grace = false) {
    this.stopOutgoingWatchdog()
    try {
      const callId = this.state?.callId
      this.outgoingTimer = setTimeout(() => {
        this.outgoingTimer = null
        void this.checkOutgoingTimeout(callId, grace)
      }, grace ? CallManager.OUTGOING_LINK_GRACE_MS : CallManager.OUTGOING_TIMEOUT_MS)
    } catch {  }
  }

  private async checkOutgoingTimeout(callId: string | undefined, grace: boolean) {
    try {
      const st = this.state
      if (!st || st.callId !== callId) return
      const ativo = st.phase === 'outgoing' || st.phase === 'connecting' || st.phase === 'reconnecting'
      if (!ativo) return
      const esperando = st.accepted !== true
        && this.outrosParticipantes(st) === 0
        && !this.isCollectiveCall(st)
      if (!esperando && st.phase !== 'outgoing') return
      // Engano caro: o link pode estar em RECONNECTING via relay (Pong até 60s);
      // desistir antes disso acusa "não atendeu" quem só está reabrindo a rota.
      if (!grace && await this.linkDoConvidadoReabrindo()) {
        const agora = this.state
        if (!agora || agora.callId !== callId) return
        const aindaEsperando = agora.accepted !== true
          && this.outrosParticipantes(agora) === 0
          && !this.isCollectiveCall(agora)
          && (agora.phase === 'outgoing' || agora.phase === 'connecting' || agora.phase === 'reconnecting')
        if (!aindaEsperando) return
        try {
          this.onCallNotice?.('ainda tentando alcançar o outro lado — a rota está sendo reaberta (relay/Pong)')
        } catch {  }
        this.startOutgoingWatchdog(true)
        return
      }
      const fim = this.state
      if (!fim || fim.callId !== callId) return
      if (fim.accepted === true || this.outrosParticipantes(fim) > 0 || this.isCollectiveCall(fim)) return
      const segundos = grace ? 65 : 45
      this.setFailureCause(`não foi possível chamar: o outro lado não atendeu em ${segundos}s (offline, ocupado ou sinalização perdida)`)
      this.onCallNotice?.(`não foi possível chamar — o outro lado não atendeu em ${segundos}s`)
      this.applyPhase('reconnect-timeout')
      void this.leave()
    } catch {  }
  }

  /** O convidado tem link vivo/em reparo? Só a prova do próprio peer evita a desistência. */
  private async linkDoConvidadoReabrindo(): Promise<boolean> {
    const st = this.state
    if (!st) return false
    const alvos = new Set(
      (st.invited ?? []).map((i) => i.fp).filter((fp) => !!fp && fp !== this.myFp),
    )
    return this.linksEmReabertura(alvos)
  }

  private async linkDeParticipanteReabrindo(st: CallState): Promise<boolean> {
    const alvos = new Set(
      [...(st.participants ?? []).map((p) => p.fp), ...(st.invited ?? []).map((i) => i.fp)]
        .filter((fp) => !!fp && fp !== this.myFp),
    )
    return this.linksEmReabertura(alvos)
  }

  private async linksEmReabertura(alvos: Set<string>): Promise<boolean> {
    if (alvos.size === 0) return false
    try {
      const lista = await services.peersList()
      let encontrado = false
      for (const p of lista) {
        if (!alvos.has(p.fp)) continue
        encontrado = true
        if (p.state === 'CONNECTING' || p.state === 'RECONNECTING') return true
      }
      if (encontrado) return false
      // Sem entrada do alvo na lista, o estado agregado é a única pista de
      // que o engine ainda está reabrindo alguma rota (relay/Pong).
      const net = await services.networkStatus().catch(() => null)
      return net?.state === 'CONNECTING' || net?.state === 'RECONNECTING'
    } catch {  }
    return false
  }
  private stopOutgoingWatchdog() {
    try { if (this.outgoingTimer) clearTimeout(this.outgoingTimer) } catch {  }
    this.outgoingTimer = null
  }

  private startRingRetry(callId: string, kind: CallKind, targets: string[]) {
    this.stopRingRetry()
    const alvos = targets.filter((fp) => !!fp && fp !== this.myFp)
    if (alvos.length === 0) return
    this.ringRetry = { callId, kind, targets: alvos, group: this.callIsGroup }
    try {
      this.ringTimer = setInterval(() => {
        const r = this.ringRetry
        const st = this.state
        const buscando = !!st && (
          st.phase === 'outgoing'
          || st.phase === 'connecting'
          || (st.phase === 'reconnecting' && st.accepted !== true)
        )
        if (!r || !st || st.callId !== r.callId || !buscando) {
          this.stopRingRetry()
          return
        }
        for (const fp of r.targets) services.callRingRetry(r.callId, fp, r.kind, r.group).catch(() => {})
        void this.resendPendingOffers(r.callId)
      }, CallManager.RING_RETRY_MS)
    } catch { this.ringTimer = null }
  }

  private stopRingRetry() {
    try { if (this.ringTimer) clearInterval(this.ringTimer) } catch {  }
    this.ringTimer = null
    this.ringRetry = null
  }

  private async resendPendingOffers(callId: string): Promise<void> {
    for (const [fp, pc] of this.pcs) {
      try {
        if (this.state?.callId !== callId || pc.signalingState !== 'have-local-offer') continue
        const desc = pc.localDescription
        if (!desc || desc.type !== 'offer') continue
        await services.callOffer(fp, callId, this.serializeDescription(pc, desc)).catch(() => {})
        this.replayLocalIce(fp, pc, callId)
      } catch {  }
    }
  }
  private startIncomingWatchdog() {
    this.stopIncomingWatchdog()
    try {
      const callId = this.state?.callId
      this.incomingTimer = setTimeout(() => {
        this.incomingTimer = null
        try {
          const st = this.state
          if (!st || st.callId !== callId || st.phase !== 'incoming') return
          this.setFailureCause('chamada perdida: quem ligou sumiu sem enviar call_ended (rede caiu)')
          this.applyPhase('reconnect-timeout')
          this.onCallNotice?.('chamada perdida')
          this.onIncomingGone?.(callId)
          void this.leave()
        } catch {  }
      }, CallManager.INCOMING_TIMEOUT_MS)
    } catch {  }
  }

  rejectIncoming(callId: string, fromFp: string, reason = 'ocupado') {
    const st = this.state
    if (st && st.callId === callId && st.phase === 'incoming') {
      this.stopIncomingWatchdog()
      this.state = null
      this.lastPhase = 'rejected'
      this.onIncomingGone?.(callId)
      this.onUpdate(null as any)
    }
    services.callReject(callId, fromFp, reason).catch(() => {})
  }
  private stopIncomingWatchdog() {
    try { if (this.incomingTimer) clearTimeout(this.incomingTimer) } catch {  }
    this.incomingTimer = null
  }

  private promoteOnSignal(callId: string) {
    try {
      const st = this.state
      if (!st || st.callId !== callId) return
      if (st.phase !== 'outgoing') return
      // ICE/sinal antes do aceite não prova que o outro lado atendeu: sem
      // participante e sem `accepted`, continua sendo uma discagem.
      if (
        st.accepted !== true
        && this.outrosParticipantes(st) === 0
        && !this.isCollectiveCall(st)
      ) return
      this.applyPhase('signal')
    } catch {  }
  }

  /** A fase sobe com QUALQUER prova de par vivo, não com um evento único. */
  private promoteFromPairEvidence(callId: string): void {
    try {
      const st = this.state
      if (!st || st.callId !== callId) return
      let conectado = false
      let temRemote = false
      let iceOk = false
      for (const pc of this.pcs.values()) {
        if ((pc as any).connectionState === 'connected') conectado = true
        if (pc.remoteDescription) temRemote = true
        const ice = pc.iceConnectionState
        if (ice === 'connected' || ice === 'completed') iceOk = true
      }
      if (conectado || iceOk) {
        if (st.phase === 'outgoing' || st.phase === 'connecting' || st.phase === 'reconnecting') {
          this.applyPhase('media-connected')
        }
        return
      }
      if (st.phase === 'outgoing' && temRemote) this.applyPhase('signal')
    } catch {  }
  }

  private startConnectWatchdog() {
    this.stopConnectWatchdog()
    this.connectWatchdogGrants = 0
    try {
      const callId = this.state?.callId
      this.connectTimer = setTimeout(() => this.onConnectWatchdogFire(callId), CallManager.CONNECT_TIMEOUT_MS)
    } catch {  }
  }

  private onConnectWatchdogFire(callId?: string) {
    if (callId && (!this.state || this.state.callId !== callId)) return
    this.connectTimer = null
    try {
      const st = this.state
      if (!st || st.phase !== 'connecting') return
      if (this.relayActive) return
      if ((st as any)?.nativeMedia) return
      const outros = this.outrosParticipantes(st)
      if (outros === 0 && st.accepted !== true && !this.isCollectiveCall(st)) {
        // 1:1 esperando o outro lado atender. Sem par não existe "sem rota":
        // o watchdog de discagem (45 s) é quem encerra se ninguém aparecer.
        this.stopConnectWatchdog()
        return
      }
      let anyAlive = false
      for (const pc of this.pcs.values()) {
        if (pc.iceConnectionState === 'connected' || pc.iceConnectionState === 'completed') {
          anyAlive = true
          break
        }
      }
      if (anyAlive) { this.setRouteLost(false); return }
      if (this.pcs.size === 0 && this.isCollectiveCall(st)) {
        const sozinho = outros === 0
        if (sozinho) {
          // Sozinho no canal não há par para negociar: "conectando" eterno era
          // mentira. Sem ninguém, o estado correto é conectado (só você), e o
          // tick de roster promove a mídia quando alguém entrar.
          this.connectWatchdogGrants = 0
          this.setRouteLost(false)
          this.applyPhase('media-connected')
          return
        }
        // Canal com gente mas sem par algum: não é terminal e não sai do canal;
        // o selo passa a dizer "sem rota" enquanto o reparo continua tentando.
        this.setRouteLost(true)
        this.setFailureCause(
          'há gente na call mas nenhuma conexão abriu — o outro lado não mandou oferta ou a montagem da conexão falhou',
        )
        this.onCallNotice?.('não foi possível abrir a conexão com quem está na call — use "Tentar de novo"')
        this.applyPhase('ice-failed')
        return
      }
      let stillGathering = false
      for (const pc of this.pcs.values()) {
        if (pc.iceGatheringState === 'gathering') { stillGathering = true; break }
      }
      if (stillGathering && this.connectWatchdogGrants < 2) {
        this.connectWatchdogGrants++
        this.connectTimer = setTimeout(() => this.onConnectWatchdogFire(callId), CallManager.CONNECT_TIMEOUT_MS)
        return
      }
      let negociando = false
      let algumPC = false
      for (const pc of this.pcs.values()) {
        algumPC = true
        const ice = pc.iceConnectionState
        if (ice === 'failed' || ice === 'disconnected') continue
        negociando = true
        break
      }
      if (algumPC && negociando && this.connectWatchdogGrants < 2) {
        this.connectWatchdogGrants++
        this.connectTimer = setTimeout(() => this.onConnectWatchdogFire(callId), CallManager.CONNECT_TIMEOUT_MS)
        return
      }
      // Prorrogações esgotadas: agora sim "sem rota" é factual. Antes disso o
      // selo dizia "Conectando…" + "sem rota" aos ~20s, ainda coletando/checando.
      this.setRouteLost(true)
      if (!this.lastFailureCause) {
        this.setFailureCause(
          'sem par ICE selecionado ainda — tentando rota direta/STUN; sem TURN próprio, NAT restritivo ou CGNAT pode impedir o áudio',
        )
      }
      try { this.onCallNotice?.('sem rota P2P — reiniciando ICE sem trocar para relay') } catch {  }
      this.setFailureCause('sem rota P2P após o prazo de conexão (ICE preso em checking/gathering sem par selecionado; NAT/CGNAT — ver painel)')
      this.restartIceAll(st.callId)
      this.applyPhase('ice-failed')
    } catch {  }
  }

  private stopConnectWatchdog() {
    try { if (this.connectTimer) clearTimeout(this.connectTimer) } catch {  }
    this.connectTimer = null
  }

  private startReconnectWatchdog(grace = false) {
    this.stopReconnectWatchdog()
    try {
      const callId = this.state?.callId
      this.reconnectTimer = setTimeout(() => {
        this.reconnectTimer = null
        try {
          const st = this.state
          if (callId && (!st || st.callId !== callId)) return
          if (!st || !isCallPhaseActive(st.phase)) return
          const outros = this.outrosParticipantes(st)
          if (outros === 0 && st.accepted !== true && !this.isCollectiveCall(st)) {
            // Continua uma discagem aguardando resposta: não há reconexão.
            this.stopReconnectWatchdog()
            return
          }
          let anyAlive = false
          for (const pc of this.pcs.values()) {
            const s = pc.iceConnectionState
            if (s === 'connected' || s === 'completed') { anyAlive = true; break }
          }
          if (anyAlive) {
            this.setRouteLost(false)
            this.applyPhase('media-reconnected')
            return
          }
          if (this.isCollectiveCall(st)) {
            // Sala persistente não é encerrada por falta de rota: ninguém é
            // expulso do canal, mas o selo assume "sem rota" e o reparo segue.
            const mudou = this.setRouteLost(true)
            this.setFailureCause(
              `sem rota de mídia após 45s de reparo — o canal segue aberto; ${relayRouteHint()}`,
            )
            if (mudou) {
              this.onCallNotice?.(
                `sem rota de mídia — o canal segue aberto; ${relayRouteHint()}`,
              )
            }
            return
          }
          const tentar = (reabrindo: boolean) => {
            const cur = this.state
            if (!cur || cur.callId !== callId) return
            if (reabrindo && !grace) {
              this.onCallNotice?.('conexão caiu — o link ainda está reabrindo, aguardando mais 20s')
              this.startReconnectWatchdog(true)
              return
            }
            this.setFailureCause('reconexão P2P falhou — sem rota de mídia após 45s (ICE restarts esgotados; NAT/CGNAT)')
            this.applyPhase('reconnect-timeout')
            this.onCallNotice?.('reconexão falhou — sem rota de mídia após 45s')
            void this.leave()
          }
          if (grace) tentar(false)
          else void this.linkDeParticipanteReabrindo(st).then(tentar, () => tentar(false))
        } catch {  }
      }, grace ? CallManager.RECONNECT_LINK_GRACE_MS : CallManager.RECONNECT_TIMEOUT_MS)
    } catch {  }
  }

  private stopReconnectWatchdog() {
    try { if (this.reconnectTimer) clearTimeout(this.reconnectTimer) } catch {  }
    this.reconnectTimer = null
  }

  private clearIceRestartTimers() {
    for (const t of this.iceRestartTimers.values()) {
      try { clearTimeout(t) } catch {  }
    }
    this.iceRestartTimers.clear()
  }

  private onPeerGone(fp: string) {
    try {
      const st = this.state
      if (!st || !fp || fp === this.myFp) return
      const p = st.participants.find((x: any) => x.fp === fp)
      if (!p) return
      this.rememberCallPeer(fp)
      p.disconnected = true
      if ((st as any).nativeMedia) {
        this.onUpdate({ ...st })
        return
      }
      const pc = this.pcs.get(fp)
      const midiaViva = !!pc && (
        pc.iceConnectionState === 'connected' ||
        pc.iceConnectionState === 'completed' ||
        pc.connectionState === 'connected'
      )
      if (midiaViva) {
        this.onUpdate({ ...st })
        return
      }
      if (st.phase === 'connected' || st.phase === 'connecting') this.applyPhase('ice-failed')
      else this.onUpdate({ ...st })
    } catch {  }
  }

  private onPeerBack(fp: string) {
    try {
      const st = this.state
      if (!st || !fp || fp === this.myFp) return
      this.cancelPendingVoiceRemoval(fp)
      let p = st.participants.find((x: any) => x.fp === fp)
      if (!p) {
        if (
          st.callId.startsWith('voice-')
          || st.phase === 'incoming'
          || !isCallPhaseActive(st.phase)
          || !this.acceptedCalls.has(st.callId)
          || !this.callPeers.has(fp)
        ) return
        addVoiceParticipant(st.participants, fp)
        p = st.participants.find((x: any) => x.fp === fp)
      }
      if (p) p.disconnected = false
      const pc = this.pcs.get(fp)
      const dead = !pc
        || pc.connectionState === 'closed'
        || pc.connectionState === 'failed'
        || pc.iceConnectionState === 'failed'
        || pc.iceConnectionState === 'closed'
      if (
        dead
        && isCallPhaseActive(st.phase)
        && !(st as any).nativeMedia
        && this.acceptedCalls.has(st.callId)
      ) {
        try { pc?.close() } catch {  }
        this.pcs.delete(fp)
        this.iceRestarts.delete(fp)
        this.localIce.delete(fp)
        this.lastRemoteOffer.delete(fp)
        this.pendingIce.delete(fp)
        this.pairStuckSince.delete(fp)
        this.createPC(fp, st.callId, this.myFp > fp).catch(() => {})
      }
      this.requestCollabSync()
      this.onUpdate({ ...st })
    } catch {  }
  }

  private onParticipantAdded(callId: string, fp: string) {
    try {
      const st = this.state
      if (!st || st.callId !== callId) return
      if (!fp || fp === this.myFp) return
      this.rememberCallPeer(fp)
      this.promoteFromPairEvidence(callId)
      const nativo = !!(st as any).nativeMedia
      const aceita = this.acceptedCalls.has(callId)
      const p = st.participants.find((x: any) => x.fp === fp)
      if (!p) {
        // Sem aceite só entra no roster; a malha nasce no accept (evita offer precoce).
        if (this.pcs.has(fp) || nativo || !aceita) this.markJoined(fp)
        else if (isCallPhaseActive(st.phase)) void this.createPC(fp, callId, this.myFp > fp).catch(() => {})
        return
      }
      if (p.disconnected) {
        p.disconnected = false
        this.onUpdate({ ...st })
      }
      if (!this.pcs.has(fp) && isCallPhaseActive(st.phase) && !nativo && aceita) {
        this.createPC(fp, callId, this.myFp > fp).catch(() => {  })
      }
    } catch {  }
  }

  private onVoiceParticipantJoined(callId: string, fp: string) {
    try {
      const st = this.state
      if (!fp || fp === this.myFp) return
      if (!st || st.callId !== callId) {
        if (callId.startsWith('voice-')) {
          let set = this.pendingVoiceJoins.get(callId)
          if (!set) { set = new Set(); this.pendingVoiceJoins.set(callId, set) }
          set.add(fp)
        }
        return
      }
      this.cancelPendingVoiceRemoval(fp)
      this.rememberCallPeer(fp)
      const added = addVoiceParticipant(st.participants, fp)
      const participant = st.participants.find((x: any) => x.fp === fp)
      let changed = added
      if (participant?.disconnected) {
        participant.disconnected = false
        changed = true
      }
      if (changed) {
        this.dropInvite(fp)
        this.syncCollabSession()
        this.requestCollabSync()
        this.onUpdate({ ...st })
      }
      if (!(st as any).nativeMedia && isCallPhaseActive(st.phase)) {
        const pc = this.pcs.get(fp)
        const dead = !!pc && (
          pc.connectionState === 'closed'
          || pc.connectionState === 'failed'
          || pc.iceConnectionState === 'failed'
          || pc.iceConnectionState === 'closed'
        )
        if (dead) {
          try { pc?.close() } catch {  }
          this.pcs.delete(fp)
          this.iceRestarts.delete(fp)
          this.localIce.delete(fp)
          this.lastRemoteOffer.delete(fp)
          this.pendingIce.delete(fp)
          this.pairStuckSince.delete(fp)
        }
        if (!this.pcs.has(fp)) {
          void this.createPC(fp, callId, this.myFp > fp).catch(() => {  })
        }
      }
    } catch {  }
  }

  private removePeerEverywhere(callId: string, fp: string): string | null {
    const st = this.state
    if (!st || st.callId !== callId || !fp || fp === this.myFp) return null
    this.cancelPendingVoiceRemoval(fp)
    const participant = st.participants.find(p => p.fp === fp)
    const name = participant?.nickname || fp.slice(0, 8)
    if (participant && !participant.disconnected) this.callPeers.delete(fp)
    const removed = removeVoiceParticipant(st.participants, fp)
    this.pendingVoiceJoins.get(callId)?.delete(fp)
    this.pendingVoiceStates.get(callId)?.delete(fp)
    this.pendingOffers.delete(fp)
    this.pendingAnswers.delete(fp)
    this.pendingIce.delete(fp)
    this.localIce.delete(fp)
    this.lastRemoteOffer.delete(fp)
    this.remoteFxStreamIds.delete(fp)
    this.remoteFxTrackIds.delete(fp)
    this.iceRestarts.delete(fp)
    this.renegociacaoPendente.delete(fp)
    this.offerQueue.delete(fp)
    this.pairStuckSince.delete(fp)
    this.soloWaitSince.delete(fp)
    this.nativeVideoSeqs.delete(fp)
    this.relayQueues.delete(fp)
    this.relayFxQueues.delete(fp)
    const relayGain = this.relayPlaybackGains.get(fp)
    if (relayGain) {
      try { relayGain.disconnect() } catch {  }
      this.relayPlaybackGains.delete(fp)
    }
    const relayFxGain = this.relayFxPlaybackGains.get(fp)
    if (relayFxGain) {
      try { relayFxGain.disconnect() } catch {  }
      this.relayFxPlaybackGains.delete(fp)
    }
    const pc = this.pcs.get(fp)
    if (pc) {
      this.voiceAudioSenders.delete(pc)
      this.fxSenders.delete(pc)
      this.screenAudioSenders.delete(pc)
      try { pc.close() } catch {  }
      this.pcs.delete(fp)
    }
    this.dropInvite(fp)
    if (removed) {
      if (!st.participants.some((p) => !!p.fp && p.fp !== this.myFp)) {
        st.routeLost = false
      }
      this.syncCollabSession()
      if (!callId.startsWith('voice-')) this.publishRoom()
      this.onUpdate({ ...st })
      this.onCallNotice?.(`${name} saiu da chamada`)
      return name
    }
    return null
  }

  private onVoiceParticipantLeft(callId: string, fp: string) {
    try {
      if (!fp || fp === this.myFp) return
      if (!this.state || this.state.callId !== callId) {
        this.pendingVoiceJoins.get(callId)?.delete(fp)
        this.pendingVoiceStates.get(callId)?.delete(fp)
        return
      }
      const p = this.state.participants.find((x: any) => x.fp === fp)
      if (!p) return
      if (p.disconnected) {
        this.scheduleVoiceRemovalAfterLinkLoss(callId, fp)
        return
      }
      this.removePeerEverywhere(callId, fp)
    } catch {  }
  }

  private cancelPendingVoiceRemoval(fp: string): void {
    const timer = this.pendingVoiceRemovals.get(fp)
    if (timer) {
      try { clearTimeout(timer) } catch {  }
      this.pendingVoiceRemovals.delete(fp)
    }
  }

  private stopPendingVoiceRemovals(): void {
    for (const timer of this.pendingVoiceRemovals.values()) {
      try { clearTimeout(timer) } catch {  }
    }
    this.pendingVoiceRemovals.clear()
  }

  private scheduleVoiceRemovalAfterLinkLoss(callId: string, fp: string): void {
    this.cancelPendingVoiceRemoval(fp)
    try {
      const timer = setTimeout(() => {
        this.pendingVoiceRemovals.delete(fp)
        const st = this.state
        if (!st || st.callId !== callId) return
        const p = st.participants.find((x: any) => x.fp === fp)
        if (!p || p.disconnected) this.removePeerEverywhere(callId, fp)
      }, CallManager.VOICE_LEFT_LINK_GRACE_MS)
      this.pendingVoiceRemovals.set(fp, timer)
    } catch {  }
  }

  private rememberCallPeer(fp: string): void {
    if (fp && fp !== this.myFp) this.callPeers.add(fp)
  }

  private onVoiceParticipantState(callId: string, fp: string, muted: boolean, deafened: boolean) {
    try {
      const st = this.state
      if (!fp || fp === this.myFp) return
      if (!st || st.callId !== callId) {
        if (callId.startsWith('voice-')) {
          let set = this.pendingVoiceJoins.get(callId)
          if (!set) { set = new Set(); this.pendingVoiceJoins.set(callId, set) }
          set.add(fp)
          let states = this.pendingVoiceStates.get(callId)
          if (!states) { states = new Map(); this.pendingVoiceStates.set(callId, states) }
          states.set(fp, { muted, deafened })
        }
        return
      }
      const added = addVoiceParticipant(st.participants, fp)
      const changed = updateVoiceParticipantState(st.participants, fp, muted, deafened)
      if (added) this.dropInvite(fp)
      if (added || changed) this.onUpdate({ ...st })
      if (
        added &&
        !(st as any).nativeMedia &&
        !this.pcs.has(fp) &&
        isCallPhaseActive(st.phase) &&
        this.myFp &&
        this.myFp > fp
      ) {
        void this.createPC(fp, callId, true).catch(() => {  })
      }
    } catch {  }
  }

  private onScreenShareSignal(callId: string, fromFp: string, sdpStr: string) {
    try {
      const st = this.state
      if (!st || st.callId !== callId || !fromFp || fromFp === this.myFp) return
      const p = st.participants.find((x: any) => x.fp === fromFp)
      if (!p) return
      let on: boolean | null = null
      let cameraOn: boolean | null = null
      try {
        const parsed = JSON.parse(sdpStr)
        if (parsed && typeof parsed === 'object') {
          on = (parsed as any).screen === 'on'
          if (typeof (parsed as any).cameraOn === 'boolean') cameraOn = (parsed as any).cameraOn
        }
      } catch {  }
      if (on !== null) {
        p.sharing = on
        if (cameraOn !== null) p.cameraOn = cameraOn
        if (on) {
          // O vídeo pode ter chegado ANTES deste sinal e ido para o card da
          // câmera. Ao saber que é tela, move o stream atual para o quadro de
          // tela — era o "um amigo vê a tela, o outro vê na câmera".
          const atual = (p as any).screenStream as MediaStream | null | undefined
          if (!atual && p.stream) {
            const hasVideo = p.stream.getVideoTracks?.().some(t => t.readyState === 'live')
            if (hasVideo) {
              ;(p as any).screenStream = p.stream
              // A câmera continua no card dela se ainda houver outra trilha.
              const outras = p.stream.getVideoTracks?.().filter(t => t.readyState === 'live') ?? []
              if (outras.length <= 1) p.stream = undefined
            }
          }
        } else {
          try { delete (p as any).videoUrl } catch {  }
          try { (p as any).videoSeq = -1 } catch {  }
          try { (p as any).screenStream = null } catch {  }
        }
        this.onUpdate({ ...st })
      }
    } catch {  }
  }

  private broadcastScreenSignal(on: boolean, cameraOn?: boolean) {
    try {
      const st = this.state
      if (!st) return
      const payload = JSON.stringify({ screen: on ? 'on' : 'off', ...(cameraOn === undefined ? {} : { cameraOn }) })
      for (const p of st.participants) {
        if (!p.fp || p.fp === this.myFp) continue
        services.screenShareOffer(p.fp, st.callId, payload).catch(() => {})
      }
    } catch {  }
  }

  async start(kind: CallKind, convId: string, targetFps: string[], opts?: { group?: boolean }): Promise<CallState> {
    await this.releaseStaleState()
    if (this.state && isCallPhaseActive(this.state.phase)) {
      throw new Error('já existe uma chamada em andamento — encerre a atual antes')
    }
    // Duplo clique passava pelos dois `await` e criava dois call_id; o atendente
    // aceitava um e todos os guards do outro descartavam accept/answer/ICE.
    if (this.starting) throw new Error('a chamada já está sendo iniciada')
    this.starting = true
    try {
      return await this.startInner(kind, convId, targetFps, opts)
    } finally {
      this.starting = false
    }
  }

  private async startInner(kind: CallKind, convId: string, targetFps: string[], opts?: { group?: boolean }): Promise<CallState> {
    await detectNativeVoice(true)
    if (!supportsCalls()) throw new Error(getCallsUnavailableMessage())
    const me = this.getIdentity()
    if (!me) throw new Error('sem identidade')
    this.myFp = me.fingerprint
    this.callIsGroup = opts?.group === true
    this.collectiveRoom = this.callIsGroup

    this.quality = getStoredQuality()
    this.qualityNotice = null
    this.badWindows = 0
    this.lastFailureCause = null
    try { this.lastStats.clear() } catch {  }
    try { this.lastNativeStats = null } catch {  }
    this.prevLost.clear()
    const callId = await services.callInvite(targetFps[0] ?? convId, kind, this.callIsGroup)
    this.acceptedCalls.add(callId)
    for (const fp of targetFps.slice(1)) {
      if (fp === me.fingerprint) continue
      try { await services.callAddParticipant(fp, callId, fp, kind) } catch {  }
    }
    this.startRingRetry(callId, kind, targetFps)

    const convidados = [...new Set(
      [targetFps[0], ...targetFps.slice(1)]
        .filter((fp): fp is string => !!fp && fp !== me.fingerprint),
    )]
    if (nativeVoiceAvailable === true) {
      this.localStream = null
      this.screenStream = null
      this.resetCallLiveness()
      this.resetRelayForNewCall()
      this.state = {
        callId,
        kind,
        convId,
        phase: 'outgoing',
        startedAt: Date.now(),
        startAt: Date.now(),
        quality: this.quality,
        muted: false,
        deafened: false,
        cameraOn: false,
        screenOn: false,
        sharing: false,
        participants: [{ fp: me.fingerprint, nickname: me.nickname, muted: false }],
        invited: convidados.map(fp => ({ fp, nickname: fp.slice(0, 6) })),
        nativeMedia: true,
        accepted: false,
      } as unknown as CallState
      this.state.ringing = this.pendingRingings.delete(callId)
      this.startNativeVoiceMonitor(callId)
      this.publishRoom()
      this.startMeshRepair(this.state.callId)
      this.onUpdate({ ...this.state })
      this.startCallForeground()
      return this.state
    }

    // Estado antes da captura: a answer pode voltar durante o getUserMedia.
    this.resetCallLiveness()
    this.resetRelayForNewCall()
    this.state = {
      callId,
      kind,
      convId,
      phase: 'outgoing',
      ringing: this.pendingRingings.delete(callId),
      muted: false,
      deafened: false,
      cameraOn: false,
      sharing: false,
      participants: [{ fp: me.fingerprint, nickname: me.nickname }],
      invited: convidados.map(fp => ({ fp, nickname: fp.slice(0, 6) })),
      startAt: Date.now(),
      quality: this.quality,
      qualityNotice: null,
      relayActive: false,
      relayManual: false,
      relayReason: null,
      accepted: false,
    }
    this.startOutgoingWatchdog()
    this.onUpdate({ ...this.state })
    if (this.pendingAccepts.delete(callId)) {
      this.state.accepted = true
      this.applyPhase('accept')
    }

    const qOrVideo: MediaTrackConstraints | boolean = kind === 'video' ? { ...CAMERA_CONSTRAINTS } : false
    const constraints: MediaStreamConstraints = kind === 'video' ? { audio: true, video: qOrVideo } : { audio: true, video: false }
    try {
      this.localStream = await getLocalMedia(constraints)
    } catch (e) {
      if (this.state?.callId !== callId) throw e
      this.localStream = null
      this.setFailureCause(`captura falhou: ${(e as Error)?.message ?? e}`)
    }
    if (this.state?.callId !== callId) return this.state as CallState
    this.state.cameraOn = this.hasLiveCamera()
    const eu = this.state.participants.find((p) => p.fp === me.fingerprint)
    if (eu && this.localStream) eu.stream = this.localStream
    if (!this.localStream?.getAudioTracks().some((t) => t.readyState === 'live' && !t.muted)) {
      this.scheduleMicRecovery(callId)
    }
    this.watchLocalMic(callId)
    try { this.ensureSoundboardSink() } catch {  }

    this.ensureRelayTransport()
    this.startQualityMonitor()
    for (const fp of targetFps) {
      if (fp === me.fingerprint) continue
      await this.createPC(fp, callId, true)
    }
    for (const alvo of convidados) {
      for (const outro of convidados) {
        if (outro === alvo) continue
        services.callAddParticipant(alvo, callId, outro, '').catch(() => {  })
      }
    }
    this.startMeshRepair(callId)
    this.publishRoom()
    this.onUpdate({ ...this.state })
    this.startCallForeground()
    return this.state
  }

  async joinVoice(communityId: string, channelId: string) {
    if (!supportsCalls()) throw new Error(getCallsUnavailableMessage())
    if (this.state && isCallPhaseActive(this.state.phase) && !this.state.callId.startsWith('voice-')) {
      throw new Error('já existe uma chamada em andamento — encerre a atual antes de entrar num canal de voz')
    }
    const alvo = `voice-${communityId}-${channelId}`
    if (
      this.state
      && this.state.callId === alvo
      && isCallPhaseActive(this.state.phase)
    ) {
      return this.state
    }
    if (
      this.state
      && this.state.callId.startsWith('voice-')
      && this.state.callId !== alvo
      && isCallPhaseActive(this.state.phase)
    ) {
      try { await this.leave() } catch {  }
    }
    await detectNativeVoice(true)
    await services.voiceJoin(communityId, channelId)
    const me = this.getIdentity()
    if (!me) return
    this.myFp = me.fingerprint
    const callId = `voice-${communityId}-${channelId}`
    this.acceptedCalls.add(callId)
    this.quality = getStoredQuality()
    this.qualityNotice = null
    this.badWindows = 0
    this.lastFailureCause = null
    try { this.lastStats.clear() } catch {  }
    try { this.lastNativeStats = null } catch {  }
    this.prevLost.clear()
    this.resetCallLiveness()
    this.resetRelayForNewCall()

    if (nativeVoiceAvailable === true) {
      this.localStream = null
      this.screenStream = null
      this.state = {
        callId,
        kind: 'voice',
        convId: channelId,
        phase: 'connecting',
        startedAt: Date.now(),
        startAt: Date.now(),
        quality: this.quality,
        muted: false,
        deafened: false,
        cameraOn: false,
        screenOn: false,
        sharing: false,
        participants: [{ fp: me.fingerprint, nickname: me.nickname, muted: false }],
        nativeMedia: true,
      } as unknown as CallState
      try {
        const states = await services.voiceStates(communityId, channelId)
        for (const [fp, muted, deafened] of states) {
          if (!fp || fp === me.fingerprint) continue
          if (!this.state.participants.some((p: any) => p.fp === fp)) {
            this.state.participants.push({
              fp,
              nickname: fp.slice(0, 6),
              muted: !!muted,
              deafened: !!deafened,
            })
          }
        }
      } catch {  }
      const adiantadosNativo = this.pendingVoiceJoins.get(callId)
      this.pendingVoiceJoins.delete(callId)
      if (adiantadosNativo) {
        for (const fp of adiantadosNativo) {
          if (!fp || fp === me.fingerprint) continue
          if (!this.state.participants.some((p: any) => p.fp === fp)) {
            this.state.participants.push({ fp, nickname: fp.slice(0, 6) })
          }
        }
      }
      this.startRosterReconcile(callId, communityId, channelId)
      this.startNativeVoiceMonitor(callId)
      if ((this.state?.participants ?? []).filter((p: any) => p.fp && p.fp !== me.fingerprint).length === 0) {
        this.applyPhase('media-connected')
      }
      this.onUpdate({ ...this.state })
      return this.state
    }

    this.localStream = await getLocalMedia({ audio: true })
    if (!this.localStream?.getAudioTracks().some((t) => t.readyState === 'live' && !t.muted)) {
      this.scheduleMicRecovery(callId)
    }
    this.watchLocalMic(callId)
    try { this.ensureSoundboardSink() } catch {  }
    this.state = {
      callId,
      kind: 'voice',
      convId: channelId,
      phase: 'connecting',
      muted: false,
      deafened: false,
      cameraOn: false,
      sharing: false,
      participants: [{ fp: me.fingerprint, nickname: me.nickname, stream: this.localStream ?? undefined }],
      startAt: Date.now(),
      quality: this.quality,
      qualityNotice: null,
      relayActive: false,
      relayManual: false,
      relayReason: null,
      accepted: true,
    }
    try {
      const states = await services.voiceStates(communityId, channelId)
      for (const [fp, muted, deafened] of states) {
        if (!fp || fp === me.fingerprint) continue
        if (!this.state.participants.some((p: any) => p.fp === fp)) {
          this.state.participants.push({ fp, nickname: fp.slice(0, 6), muted: !!muted, deafened: !!deafened })
        } else {
          updateVoiceParticipantState(this.state.participants, fp, !!muted, !!deafened)
        }
        // Não cria PC para todo mundo: quem tem fp maior inicia, o outro espera
        // a oferta. Criar dos dois lados dava duas m-lines e a call "conectava"
        // sem áudio (glare).
        const euInicio = shouldInitiatePair({
          myFp: me.fingerprint, peerFp: fp, hasPair: this.pcs.has(fp), nowMs: Date.now(),
        })
        if (!this.pcs.has(fp)) {
          try { await this.createPC(fp, callId, euInicio) } catch {  }
        }
      }
    } catch {  }
    const adiantados = this.pendingVoiceJoins.get(callId)
    const estadosAdiantados = this.pendingVoiceStates.get(callId)
    this.pendingVoiceJoins.delete(callId)
    this.pendingVoiceStates.delete(callId)
    if (adiantados) {
      for (const fp of adiantados) {
        if (!fp || fp === me.fingerprint) continue
        if (!this.state.participants.some((p: any) => p.fp === fp)) {
          const pending = estadosAdiantados?.get(fp)
          this.state.participants.push({ fp, nickname: fp.slice(0, 6), muted: pending?.muted, deafened: pending?.deafened })
        }
        const pending = estadosAdiantados?.get(fp)
        if (pending) updateVoiceParticipantState(this.state.participants, fp, pending.muted, pending.deafened)
        if (!this.pcs.has(fp)) {
          try { await this.createPC(fp, callId, me.fingerprint > fp) } catch {  }
        }
      }
    }
    this.startRosterReconcile(callId, communityId, channelId)
    this.catchUpVoiceRoster(callId, communityId, channelId)
    // Sozinho no canal não há par para negociar: ficar em `connecting` era o
    // "Conectando…" eterno do botão verde.
    if ((this.state?.participants ?? []).filter((p: any) => p.fp && p.fp !== me.fingerprint).length === 0) {
      this.applyPhase('media-connected')
    }
    try {
      for (const fp of [...this.pendingOffers.keys()]) {
        const pend = this.pendingOffers.get(fp)
        if (!pend || pend.callId !== callId) continue
        this.pendingOffers.delete(fp)
        await this.handleOffer(fp, pend.callId, pend.sdp).catch(() => {  })
      }
    } catch {  }
    this.startConnectWatchdog()
    this.ensureRelayTransport()
    this.startQualityMonitor()
    this.publishRoom()
    this.startMeshRepair(this.state.callId)
    this.onUpdate({ ...this.state })
    this.startCallForeground()
    return this.state
  }

  private catchUpVoiceRoster(callId: string, communityId: string, channelId: string) {
    const delays = [1200, 3000, 6000, 10000, 16000, 25000]
    for (const ms of delays) {
      try {
        setTimeout(() => {
          const st = this.state
          if (!st || st.callId !== callId) return
          void services.voiceStates(communityId, channelId).then(async (states) => {
            const cur = this.state
            if (!cur || cur.callId !== callId) return
            for (const [fp] of states) {
              if (!fp || fp === this.myFp) continue
              if (!cur.participants.some((p: any) => p.fp === fp)) {
                cur.participants.push({ fp, nickname: fp.slice(0, 6) })
                this.onUpdate({ ...cur })
              }
              if (this.pcs.has(fp)) continue
              const euInicio = shouldInitiatePair({
                myFp: this.myFp,
                peerFp: fp,
                hasPair: false,
                waitingSinceMs: cur.startAt,
                nowMs: Date.now(),
              })
              if (!euInicio) continue
              try { await this.createPC(fp, callId, true) } catch {  }
            }
          }).catch(() => {  })
        }, ms)
      } catch {  }
    }
  }

  activeCallInfo(): { callId: string; myFp: string; participantFps: string[]; participants: { fp: string; nickname?: string }[] } | null {
    const st = this.state
    if (!st || !isCallPhaseActive(st.phase)) return null
    return {
      callId: st.callId,
      myFp: this.myFp,
      participantFps: st.participants.map(p => p.fp).filter(Boolean),
      participants: st.participants.map(p => ({ fp: p.fp, nickname: p.nickname })),
    }
  }

  getQuality(): CallQuality { return this.quality }

  getQualityNotice(): string | null { return this.qualityNotice }
  isRelayActive(): boolean { return this.relayActive }
  isRelayManual(): boolean { return this.relayManual }
  getRelayReason(): string | null { return this.relayReason }
  supportsRelay(): boolean {
    try { return supportsRelayFallback() || supportsRelayPlayback() } catch { return false }
  }

  async setRelayMode(on: boolean, reason?: string): Promise<boolean> {
    try {
      if (on) {
        if (!canUseRelayCalls()) return false
        this.relayManual = reason === 'manual'
        await this.startRelay(reason ?? 'manual')
        this.syncRelayToState()
        return true
      }
      this.stopRelayFull()
      this.syncRelayToState()
      return true
    } catch { return false }
  }

  /** Ação explícita da UI: refaz a rota sem sair do canal e sem ligar relay. */
  async retryRoute(): Promise<boolean> {
    const st = this.state
    if (!st || !isCallPhaseActive(st.phase) || (st as any).nativeMedia) return false
    this.setFailureCause(null)
    this.setRouteLost(false)
    this.pairStuckSince.clear()
    this.iceRestarts.clear()
    for (const p of st.participants) {
      const fp = p.fp
      if (!fp || fp === this.myFp || this.pcs.has(fp)) continue
      try { await this.createPC(fp, st.callId, this.myFp > fp) } catch {  }
    }
    this.restartIceAll(st.callId, true)
    try { this.onCallNotice?.('tentando abrir a rota de mídia de novo…') } catch {  }
    if (this.state) this.onUpdate({ ...this.state })
    return true
  }

  getRungSummary(): string {
    try {
      if (this.relayActive) return 'relay'
      if (nativeRoute && nativeRoute !== 'n/d') return nativeRoute
      const reports = [...this.iceReports.values()]
      if (!reports.length) return 'n/d'
      const comPar = reports.filter((r) => !!r.localType || !!r.remoteType)
      if (!comPar.length) return 'n/d'
      const routes = comPar.map((r) => {
        const t = r.remoteType || r.localType || 'host'
        return t === 'relay' ? 'TURN' : t === 'srflx' ? 'STUN' : t === 'prflx' ? 'P2P' : 'LAN'
      })
      const uniq = [...new Set(routes)]
      return uniq.join('+') || 'n/d'
    } catch { return 'n/d' }
  }

  /**
   * Rótulo do chip de rota. "sem rota" só depois de uma tentativa real de par;
   * aguardando resposta não há par para diagnosticar.
   */
  getRouteSummary(): { text: string; tone: 'ok' | 'warn' | 'bad' | 'muted'; title: string } {
    try {
      const st = this.state
      const rota = this.getRungSummary()
      const aguardando = !st
        || st.phase === 'outgoing'
        || st.phase === 'incoming'
        || (st.accepted !== true && this.outrosParticipantes(st) === 0 && !this.isCollectiveCall(st))
      if (rota === 'relay') {
        return {
          text: 'rota relay',
          tone: 'warn',
          title: 'Áudio pela sinalização (modo compatibilidade): latência alta e sem vídeo',
        }
      }
      if (rota !== 'n/d') {
        const title = rota === 'TURN'
          ? 'Rota via TURN: os dois estão atrás de CGNAT e o tráfego WebRTC sai pelo servidor TURN'
          : rota === 'LAN'
            ? 'Rota direta na rede local'
            : 'Rota direta via STUN (saiu do NAT)'
        return { text: `rota ${rota}`, tone: 'ok', title }
      }
      if (aguardando) {
        return {
          text: 'rota aguardando par',
          tone: 'muted',
          title: 'Ainda não há par para negociar: a chamada está aguardando o outro lado.',
        }
      }
      if (st?.routeLost) {
        return {
          text: 'sem rota',
          tone: 'bad',
          title: 'Nenhum par ICE selecionado após o prazo: o app continua tentando rota direta/STUN/TURN.',
        }
      }
      return { text: 'rota —', tone: 'muted', title: 'Sem par ICE selecionado ainda.' }
    } catch { return { text: 'rota —', tone: 'muted', title: '' } }
  }

  private resetRelayForNewCall() {
    try {
      this.clearRelayFallbackTimer()
      this.relayActive = false
      this.relayManual = false
      this.relayReason = null
      this.collectiveRoom = false
      this.stopMicRecovery()
    } catch {  }
  }

  async acceptInbound(callId: string, kind: CallKind, convId: string, fromFp: string, nickname?: string): Promise<CallState> {
    const me = this.getIdentity()
    if (!me) throw new Error('sem identidade')
    this.myFp = me.fingerprint
    await this.releaseStaleState(callId)
    const porquê = this.canAccept(callId)
    if (porquê) throw new Error(porquê)
    this.accepting.add(callId)
    try {
      return await this.acceptInboundInner(callId, kind, convId, fromFp, nickname, me)
    } finally {
      this.accepting.delete(callId)
    }
  }

  private async acceptInboundInner(
    callId: string,
    kind: CallKind,
    convId: string,
    fromFp: string,
    nickname: string | undefined,
    me: { fingerprint: string; nickname: string },
  ): Promise<CallState> {
    if (this.state && this.state.callId !== callId && isCallPhaseActive(this.state.phase)) {
      throw new Error('já existe uma chamada em andamento — encerre a atual antes de atender outra')
    }
    this.endedCalls.delete(callId)
    this.acceptedCalls.add(callId)
    await detectNativeVoice(true)
    if (nativeVoiceAvailable === true) {
      this.lastFailureCause = null
      if (this.state && this.state.callId === callId) {
        this.state.accepted = true
        if (this.state.phase === 'incoming') this.applyPhase('accept')
        this.stopConnectWatchdog()
        if (!this.state.convId && convId) this.state.convId = convId
        if (!this.state.participants.find(p => p.fp === fromFp)) {
          this.state.participants.push({ fp: fromFp, nickname: nickname ?? fromFp.slice(0, 6) })
        }
        ;(this.state as any).nativeMedia = true
        this.localStream = null
        this.startNativeVoiceMonitor(callId)
        this.onUpdate({ ...this.state })
        this.startCallForeground()
        return this.state
      }
      this.state = {
        callId,
        kind,
        convId,
        phase: 'connecting',
        muted: false,
        deafened: false,
        cameraOn: false,
        sharing: false,
        participants: [
          { fp: me.fingerprint, nickname: me.nickname },
          ...(fromFp === me.fingerprint ? [] : [{ fp: fromFp, nickname: nickname ?? fromFp.slice(0, 6) }]),
        ],
        startAt: Date.now(),
        quality: this.quality,
        nativeMedia: true,
        accepted: true,
      } as unknown as CallState
      this.stopConnectWatchdog()
      this.startNativeVoiceMonitor(callId)
      this.startCallForeground()
      this.publishRoom()
      this.onUpdate({ ...this.state })
      return this.state
    }
    if (this.state && this.state.callId === callId) {
      this.state.accepted = true
      if (this.state.phase === 'incoming') this.applyPhase('accept')
      this.collectiveRoom = false
      if (!this.state.convId && convId) this.state.convId = convId
      if (!this.state.participants.find(p => p.fp === fromFp)) {
        this.state.participants.push({ fp: fromFp, nickname: nickname ?? fromFp.slice(0, 6) })
        this.syncRelayToState()
      }
      if (!this.localStream) {
        try {
          this.localStream = kind === 'video'
            ? await getLocalMedia({ audio: true, video: { ...CAMERA_CONSTRAINTS } })
            : await getLocalMedia({ audio: true })
        } catch { this.localStream = null }
      }
      // Atendedor precisa do destino de efeitos antes de criar/responder PCs,
      // senão a m-line de efeitos não entra na negociação inicial.
      try { this.ensureSoundboardSink() } catch {  }
      this.watchLocalMic(callId)
      await this.ensureMediaOnAllPCs()
      try {
        const alvos = [fromFp, ...this.pendingOffers.keys()].filter(
          (fp, i, arr) => !!fp && arr.indexOf(fp) === i,
        )
        for (const fp of alvos) {
          const pend = this.pendingOffers.get(fp)
          if (!pend || pend.callId !== callId) continue
          this.pendingOffers.delete(fp)
          await this.handleOffer(fp, pend.callId, pend.sdp).catch(() => {  })
        }
      } catch {  }
      this.startQualityMonitor()
      this.startMeshRepair(callId)
      this.startCallForeground()
      this.announceSelfToRoom(callId)
      return this.state
    }
    if (!this.localStream) {
      try {
        this.localStream = kind === 'video'
          ? await getLocalMedia({ audio: true, video: { ...CAMERA_CONSTRAINTS } })
          : await getLocalMedia({ audio: true })
      } catch { this.localStream = null }
    }
    this.resetCallLiveness()
    this.resetRelayForNewCall()
    this.lastFailureCause = null
    try { this.lastStats.clear() } catch {  }
    try { this.lastNativeStats = null } catch {  }
    this.state = {
      callId,
      kind,
      convId,
      phase: 'connecting',
      muted: false,
      deafened: false,
      cameraOn: this.hasLiveCamera(),
      sharing: false,
      participants: [
        { fp: me.fingerprint, nickname: me.nickname, stream: this.localStream ?? undefined },
        ...(fromFp === me.fingerprint ? [] : [{ fp: fromFp, nickname: nickname ?? fromFp.slice(0, 6) }]),
      ],
      startAt: Date.now(),
      quality: this.quality,
      qualityNotice: null,
      relayActive: false,
      relayManual: false,
      relayReason: null,
      accepted: true,
    }
    this.startConnectWatchdog()
    this.startQualityMonitor()
    this.ensureRelayTransport()
    this.syncRelayToState()
    try { this.ensureSoundboardSink() } catch {  }
    this.watchLocalMic(callId)
    await this.ensureMediaOnAllPCs()
    try {
      const alvos = [fromFp, ...this.pendingOffers.keys()].filter(
        (fp, i, arr) => fp && arr.indexOf(fp) === i,
      )
      for (const fp of alvos) {
        const pend = this.pendingOffers.get(fp)
        if (!pend || pend.callId !== callId) continue
        this.pendingOffers.delete(fp)
        await this.handleOffer(fp, pend.callId, pend.sdp).catch((e) => {
          console.warn(`[call] offer retida de ${fp.slice(0, 8)} falhou ao aplicar: ${(e as Error)?.message ?? e}`)
        })
      }
      for (const fp of alvos) {
        if (!fp || fp === me.fingerprint) continue
        if (!this.state.participants.some((p: any) => p.fp === fp)) {
          this.state.participants.push({ fp, nickname: fp.slice(0, 6) })
        }
      }
      this.onUpdate({ ...this.state })
    } catch {  }
    this.announceSelfToRoom(callId)
    this.startMeshRepair(callId)
    this.publishRoom()
    this.startCallForeground()
    return this.state
  }

  private syncRelayToState() {
    if (!this.state) return
    try {
      this.state = {
        ...this.state,
        relayActive: this.relayActive,
        relayManual: this.relayManual,
        relayReason: this.relayReason,
        routeLost: this.relayActive ? false : this.state.routeLost,
      }
      this.onUpdate({ ...this.state })
    } catch {  }
  }
  private async startRelay(reason: string): Promise<void> {
    this.relayActive = true
    this.relayReason = reason
    this.ensureRelayTransport()
    this.syncRelayToState()
    try {
      await this.ensureRelayRecorder()
    } catch (e) {
      this.relayActive = true
      try {
        this.onCallNotice?.(
          `só dá para OUVIR nesta chamada: ${(e as Error)?.message ?? 'microfone indisponível'}`,
        )
      } catch {  }
    }
    this.markRelayConnectedFallback()
    this.syncRelayToState()
  }
  private markRelayAudioLive() {
    try {
      const st = this.state
      if (!st) return
      if (st.phase === 'connected') return
      this.applyPhase('relay-audio-live')
    } catch {  }
  }

  private markRelayConnectedFallback() {
    try {
      const st = this.state
      if (!st || !this.relayActive) return
      if (st.phase === 'connected' || st.phase === 'ended' || st.phase === 'failed') return
      try { if (this.relayFallbackTimer) clearTimeout(this.relayFallbackTimer) } catch {  }
      this.relayFallbackTimer = setTimeout(() => {
        this.relayFallbackTimer = null
        try {
          const cur = this.state
          if (!cur || !this.relayActive) return
          if (cur.phase === 'connected' || cur.phase === 'ended' || cur.phase === 'failed') return
          this.onCallNotice?.('relay ativo — aguardando áudio remoto do outro participante')
        } catch {  }
      }, CallManager.RELAY_CONNECT_GRACE_MS)
    } catch {  }
  }

  private clearRelayFallbackTimer() {
    try { if (this.relayFallbackTimer) clearTimeout(this.relayFallbackTimer) } catch {  }
    this.relayFallbackTimer = null
  }

  private stopRelaySender() {
    try { this.relayRecorder?.stop() } catch {  }
    this.relayRecorder = null
    try { this.relayFxRecorder?.stop() } catch {  }
    this.relayFxRecorder = null
    this.relayHeaderBytes = null
    this.relayFxHeaderBytes = null
    const shared = !this.relayRecDedicated
    if (!shared) {
      try { this.relayRecStream?.getTracks().forEach(t => { try { t.stop() } catch {  } }) } catch {  }
    }
    this.relayRecDedicated = false
    this.relayRecStream = null
    this.relayRecTrack = null
  }
  private stopRelayFull() {
    this.stopRelaySender()
    for (const gain of this.relayPlaybackGains.values()) {
      try { gain.disconnect() } catch {  }
    }
    this.relayPlaybackGains.clear()
    for (const gain of this.relayFxPlaybackGains.values()) {
      try { gain.disconnect() } catch {  }
    }
    this.relayFxPlaybackGains.clear()
    try { void this.relayAudioCtx?.close() } catch {  }
    this.relayAudioCtx = null
    this.relayQueues.clear()
    this.relayFxQueues.clear()
    this.relayActive = false
    this.relayReason = null
    this.relayManual = false
    this.clearRelayFallbackTimer()
  }
  private ensureRelayTransport() {
    try {
      if (!this.relayBc && typeof BroadcastChannel !== 'undefined') {
        this.relayBc = new BroadcastChannel(RELAY_BC_NAME)
        this.relayBc.onmessage = (ev: MessageEvent) => {
          try {
            const d: any = (ev as any).data
            if (!d || d.type !== 'distorrent-call-relay') return
            if (typeof d.payload !== 'string') return
            if (d.from_fp === this.myFp) return
            this.handleRelayChunk(String(d.from_fp ?? ''), String(d.call_id ?? ''), d.payload)
          } catch {  }
        }
      }
    } catch { this.relayBc = null }
    try {
      if (typeof window !== 'undefined' && !this.relayWindowHandler) {
        this.relayWindowHandler = (e: Event) => {
          try {
            const d: any = (e as CustomEvent).detail
            if (!d || typeof d.payload !== 'string') return
            if (d.from_fp === this.myFp) return
            this.handleRelayChunk(String(d.from_fp ?? ''), String(d.call_id ?? ''), d.payload)
          } catch {  }
        }
        window.addEventListener(RELAY_WINDOW_EVENT, this.relayWindowHandler as EventListener)
      }
    } catch {  }
  }
  private teardownRelayTransport() {
    try { this.relayBc?.close() } catch {  }
    this.relayBc = null
    try {
      if (typeof window !== 'undefined' && this.relayWindowHandler) {
        window.removeEventListener(RELAY_WINDOW_EVENT, this.relayWindowHandler as EventListener)
      }
    } catch {  }
    this.relayWindowHandler = null
  }
  private async ensureRelayRecorder(): Promise<void> {
    if (this.relayRecorder) {
      try {
        const atual = this.localStream?.getAudioTracks().find((t) => t.readyState === 'live') ?? null
        // A track pode trocar (mic recuperado): recorder preso na antiga
        // continuava enviando silêncio.
        if (this.relayRecorder.state === 'recording' && this.relayRecTrack === atual) {
          this.ensureRelayFxRecorder()
          return
        }
        this.relayRecorder.stop()
      } catch { return }
      this.relayRecorder = null
      // Stream dedicado antigo não é mais referenciado: sem parar as tracks,
      // o dispositivo continuava capturando depois do mic recuperado.
      if (this.relayRecDedicated && this.relayRecStream && this.relayRecStream !== this.localStream) {
        try { this.relayRecStream.getTracks().forEach(t => { try { t.stop() } catch {  } }) } catch {  }
      }
    }
    const MR: any = typeof MediaRecorder !== 'undefined' ? MediaRecorder : null
    if (!MR) throw new Error('MediaRecorder indisponível')
    // Voz e efeitos saem em recorders separados: assim o mute de efeitos de
    // um participante não silencia a voz dele (e vice-versa).
    try { this.ensureSoundboardSink() } catch {  }
    let stream: MediaStream | null = null
    try {
      const audioTracks = this.localStream?.getAudioTracks().filter(t => t.readyState === 'live') ?? []
      stream = audioTracks.length > 0 ? this.localStream : await getLocalMedia({ audio: true })
    } catch { stream = null }
    if (!stream) throw new Error('sem microfone para o modo compatibilidade')
    try {
      if (this.localStream && stream !== this.localStream) {
        const at = stream.getAudioTracks()[0]
        if (at && this.localStream.getAudioTracks().length === 0) {
          try { this.localStream.addTrack(at) } catch {  }
        }
      }
      if (!this.localStream) this.localStream = stream
    } catch {  }
    this.relayRecStream = stream
    this.relayRecTrack = stream.getAudioTracks()[0] ?? null
    this.relayRecDedicated = stream !== this.localStream
    const { rec, mime: mimeUsed } = buildRelayRecorder(MR, stream)
    this.relaySeq = this.relaySeq || 0
    this.relayHeaderBytes = null
    rec.ondataavailable = (e: BlobEvent) => {
      try {
        const blob = e.data
        if (!blob || blob.size === 0) return
        if (this.state?.muted) return
        if (!this.relayActive) return
        void this.encodeRelayChunk(blob, false).then((b64) => {
          try {
            if (!b64) return
            if (!this.relayActive || !this.state) return
            if (this.state.muted) return
            this.relaySeq += 1
            const payload = JSON.stringify({
              kind: 'audio-chunk',
              seq: this.relaySeq,
              data: b64,
              ts: Date.now(),
              mime: mimeUsed,
            } satisfies RelayChunkPayload)
            this.sendRelayToParticipants(payload)
          } catch {  }
        }).catch(() => {})
      } catch {  }
    }
    try { rec.onerror = () => {} } catch {  }
    this.relayRecorder = rec
    try { rec.start(RELAY_TIMESLICE_MS) } catch {  }
    this.ensureRelayFxRecorder()
  }

  private ensureRelayFxRecorder(): void {
    try {
      if (!this.relayActive) return
      if (this.relayFxRecorder) {
        try { if (this.relayFxRecorder.state === 'recording') return } catch { return }
      }
      const MR: any = typeof MediaRecorder !== 'undefined' ? MediaRecorder : null
      if (!MR) return
      const stream = this.fxDestination?.stream ?? null
      if (!stream || !stream.getAudioTracks().some(t => t.readyState === 'live')) return
      const { rec, mime: mimeUsed } = buildRelayRecorder(MR, stream)
      this.relayFxSeq = this.relayFxSeq || 0
      this.relayFxHeaderBytes = null
      rec.ondataavailable = (e: BlobEvent) => {
        try {
          const blob = e.data
          if (!blob || blob.size === 0) return
          if (!this.relayActive) return
          void this.encodeRelayChunk(blob, true).then((b64) => {
            try {
              if (!b64 || !this.relayActive || !this.state) return
              this.relayFxSeq += 1
              const payload = JSON.stringify({
                kind: 'audio-chunk',
                track: 'fx',
                seq: this.relayFxSeq,
                data: b64,
                ts: Date.now(),
                mime: mimeUsed,
              } satisfies RelayChunkPayload)
              this.sendRelayToParticipants(payload)
            } catch {  }
          }).catch(() => {})
        } catch {  }
      }
      try { rec.onerror = () => {} } catch {  }
      this.relayFxRecorder = rec
      rec.start(RELAY_TIMESLICE_MS)
    } catch {  }
  }

  private sendRelayToParticipants(payload: string): void {
    try {
      const st = this.state
      if (!st) return
      const targets = new Set<string>()
      for (const p of st.participants) if (p.fp && p.fp !== this.myFp) targets.add(p.fp)
      for (const k of this.pcs.keys()) if (k !== this.myFp) targets.add(k)
      if (targets.size === 0) return
      for (const fp of targets) this.sendRelayPayload(fp, st.callId, payload)
    } catch {  }
  }
  private async encodeRelayChunk(blob: Blob, fx = false): Promise<string | null> {
    try {
      const buf = new Uint8Array(await blob.arrayBuffer())
      const header = fx ? this.relayFxHeaderBytes : this.relayHeaderBytes
      if (!header) {
        if (fx) this.relayFxHeaderBytes = buf
        else this.relayHeaderBytes = buf
      }
      let full = buf
      if (header && header !== buf) {
        full = new Uint8Array(header.length + buf.length)
        full.set(header, 0)
        full.set(buf, header.length)
      }
      return bytesToBase64(full)
    } catch { return null }
  }

  private sendRelayPayload(targetFp: string, callId: string, payload: string) {
    try {
      const anySvc: any = services as any
      if (typeof anySvc?.callSignal === 'function') {
        try { anySvc.callSignal(targetFp, callId, payload).catch(() => {}) } catch {  }
      }
    } catch {  }
    try { services.callIce(targetFp, callId, payload, RELAY_MID).catch(() => {}) } catch {  }
    try { this.relayBc?.postMessage({ type: 'distorrent-call-relay', call_id: callId, from_fp: this.myFp, payload }) } catch {  }
    try {
      if (typeof window !== 'undefined') {
        window.dispatchEvent(new CustomEvent(RELAY_WINDOW_EVENT, { detail: { call_id: callId, from_fp: this.myFp, payload } }))
      }
    } catch {  }
  }
  private handleRelayChunk(fromFp: string, callId: string, payloadStr: string) {
    try {
      if (!fromFp || !callId || typeof payloadStr !== 'string') return
      if (!this.state || this.state.callId !== callId) return
      if (fromFp === this.myFp) return
      // Áudio relay chegando é prova de que o outro lado ainda está na chamada.
      this.lastPeerProofAt = Date.now()
      if (this.state.deafened) return
      let parsed: any = null
      try { parsed = JSON.parse(payloadStr) } catch { return }
      if (!isRelayChunkPayload(parsed)) return
      const chunk = parsed as RelayChunkPayload
      try { if (Date.now() - Number(chunk.ts || 0) > RELAY_MAX_DELAY_MS) return } catch {  }
      if (!chunk.data || chunk.data.length === 0) return
      void this.playRelayChunk(fromFp, chunk)
    } catch {  }
  }
  private ensureSoundboardSink(): void {
    try {
      const mic = this.localStream?.getAudioTracks().find(t => t.readyState === 'live') ?? null
      if (this.sfxDestination && this.fxDestination && this.sfxMicTrack === mic) {
        // O clique do som é gesto do usuário: aproveita para retomar o contexto
        // que o WebView suspendeu, senão o destino de efeitos fica mudo.
        try { if (this.sfxCtx?.state === 'suspended') void this.sfxCtx.resume().catch(() => {}) } catch {  }
        if (this.relayActive) this.ensureRelayFxRecorder()
        return
      }
      if (this.sfxDestination) this.stopSoundboard(true)
      const AC: any = typeof AudioContext !== 'undefined' ? AudioContext : (typeof window !== 'undefined' ? (window as any).webkitAudioContext : null)
      if (!AC) return
      this.sfxCtx = this.sfxCtx && this.sfxCtx.state !== 'closed' ? this.sfxCtx : new AC()
      const ctx = this.sfxCtx
      if (!ctx || ctx.state === 'closed') return
      try { if (ctx.state === 'suspended') void ctx.resume().catch(() => {}) } catch {  }
      this.sfxDestination = ctx.createMediaStreamDestination()
      if (!this.fxDestination) this.fxDestination = ctx.createMediaStreamDestination()
      applyMuteToAudioStreams([this.sfxDestination.stream], !!this.state?.muted)
      if (mic) {
        try {
          this.sfxMicSource = ctx.createMediaStreamSource(new MediaStream([mic]))
          this.sfxMicSource.connect(this.sfxDestination)
        } catch {  }
      }
      this.sfxMicTrack = mic
      this.mixSoundboardIntoPeers()
      soundboard.attach({ ctx, destination: this.sfxDestination, effectDestination: this.fxDestination })
      if (this.relayActive) this.ensureRelayFxRecorder()
    } catch {  }
  }

  private prepareFxSender(pc: RTCPeerConnection): RTCRtpSender | null {
    const stream = this.fxDestination?.stream ?? null
    const track = stream?.getAudioTracks()[0] ?? null
    if (!stream || !track) return null
    try {
      let sender = this.fxSenders.get(pc) ?? pc.getSenders().find(s => s.track === track) ?? null
      if (!sender) {
        // addTrack publica a m-line já na primeira answer; com addTransceiver o
        // Chrome criava outro transceiver no respondente e o efeito não saía.
        sender = pc.addTrack(track, stream)
      } else if (sender.track !== track) {
        void sender.replaceTrack(track).catch(() => {  })
      }
      this.fxSenders.set(pc, sender)
      return sender
    } catch { return null }
  }

  private async publishEffectsIntoPeers(): Promise<void> {
    if (this.relayActive) return
    for (const [fp, pc] of this.pcs) {
      try {
        if (pc.signalingState === 'closed' || this.relayActive) continue
        if (!this.prepareFxSender(pc)) continue
        if (this.fxSignaled.has(pc)) continue
        // PC novo: a m-line entra na oferta/answer inicial. PC já negociado:
        // precisa de uma oferta própria, e ela só pode sair em `stable`.
        if (!pc.remoteDescription) continue
        if (pc.signalingState !== 'stable') {
          this.marcarRenegociacaoPendente(fp, 'new')
          continue
        }
        if (!(await this.renegotiate(fp, pc))) this.marcarRenegociacaoPendente(fp, 'new')
      } catch {  }
    }
  }

  private mixSoundboardIntoPeers(): void {
    if (this.relayActive) {
      // O relay manda voz e efeitos em trilhas próprias; o recorder de efeitos
      // acompanha o fxDestination criado acima.
      this.ensureRelayFxRecorder()
      return
    }
    void this.publishEffectsIntoPeers().catch(() => {  })
  }

  private stopSoundboard(preserveFx = false): void {
    try { soundboard.stop() } catch {  }
    try { soundboard.detach() } catch {  }
    try { this.sfxMicSource?.disconnect() } catch {  }
    this.sfxMicSource = null
    this.sfxSender = null
    this.sfxMicTrack = null
    this.sfxDestination = null
    if (preserveFx) return
    try { this.relayFxRecorder?.stop() } catch {  }
    this.relayFxRecorder = null
    this.relayFxHeaderBytes = null
    try { if (this.sfxCtx && this.sfxCtx.state !== 'closed') void this.sfxCtx.close().catch(() => {}) } catch {  }
    this.sfxCtx = null
    this.fxDestination = null
    this.fxSenders.clear()
  }

  /** Toca um efeito do soundboard. `toPeers=false` = só local (prévia). */
  async playSound(meta: SoundMeta, toPeers = true): Promise<boolean> {
    if (!toPeers) return soundboard.play(meta, false)
    this.ensureSoundboardSink()
    try { if (this.sfxCtx?.state === 'suspended') await this.sfxCtx.resume() } catch {  }
    if (this.relayActive) this.ensureRelayFxRecorder()
    else {
      // O som não pode começar antes de a m-line de efeitos existir no PC.
      try { await this.publishEffectsIntoPeers() } catch {  }
    }
    return soundboard.play(meta, !!this.fxDestination)
  }

  soundboardLive(): boolean {
    if (this.state?.nativeMedia) return false
    return !!this.fxDestination
  }

  private ensureAudioCtx(): AudioContext | null {
    try {
      if (this.relayAudioCtx) {
        try { if (this.relayAudioCtx.state === 'suspended') void this.relayAudioCtx.resume().catch(() => {}) } catch {  }
        return this.relayAudioCtx
      }
      const AC: any = typeof AudioContext !== 'undefined' ? AudioContext : (typeof window !== 'undefined' ? (window as any).webkitAudioContext : null)
      if (!AC) return null
      this.relayAudioCtx = new AC()
      try { if (this.relayAudioCtx && this.relayAudioCtx.state === 'suspended') void this.relayAudioCtx.resume().catch(() => {}) } catch {  }
      return this.relayAudioCtx
    } catch { return null }
  }
  private async playRelayChunk(fromFp: string, chunk: RelayChunkPayload): Promise<void> {
    try {
      const ctx = this.ensureAudioCtx()
      if (!ctx) return
      try { if (Date.now() - Number(chunk.ts || 0) > RELAY_MAX_DELAY_MS) return } catch {  }
      let bytes: Uint8Array
      try { bytes = b64ToBytes(chunk.data) } catch { return }
      if (bytes.length === 0) return
      let buf: AudioBuffer | null = null
      try {
        const ab = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer
        buf = await ctx.decodeAudioData(ab)
      } catch { return }
      if (!buf) return
      const queues = chunk.track === 'fx' ? this.relayFxQueues : this.relayQueues
      let entry = queues.get(fromFp)
      if (!entry) {
        entry = { nextSeq: chunk.seq, nextTime: 0, pending: new Map() }
        queues.set(fromFp, entry)
      }
      try {
        entry.pending.set(chunk.seq, { buf, ts: Number(chunk.ts || Date.now()) })
        if (entry.pending.size > 12) {
          const keys = [...entry.pending.keys()].sort((a, b) => a - b)
          const drop = keys.slice(0, entry.pending.size - 12)
          for (const k of drop) entry.pending.delete(k)
          if (entry.nextSeq < (keys[0] ?? entry.nextSeq)) entry.nextSeq = keys[0] ?? entry.nextSeq
        }
      } catch {  }
      this.scheduleRelayPlayback(fromFp, chunk.track === 'fx' ? 'fx' : 'voice')
    } catch {  }
  }
  private scheduleRelayPlayback(fp: string, kind: 'voice' | 'fx' = 'voice') {
    try {
      const queue = kind === 'fx' ? this.relayFxQueues : this.relayQueues
      const gainMap = kind === 'fx' ? this.relayFxPlaybackGains : this.relayPlaybackGains
      const entry = queue.get(fp)
      const ctx = this.relayAudioCtx
      if (!entry || !ctx) return
      let guard = 0
      while (entry.pending.size > 0 && guard++ < 8) {
        const keys = [...entry.pending.keys()].sort((a, b) => a - b)
        const pick = keys.find(k => k >= entry.nextSeq) ?? null
        if (pick === null) break
        const item = entry.pending.get(pick)
        if (!item) break
        entry.pending.delete(pick)
        entry.nextSeq = pick + 1
        if (Date.now() - item.ts > RELAY_MAX_DELAY_MS) continue
        const now = ctx.currentTime
        if (entry.nextTime < now + 0.02) entry.nextTime = now + 0.05
        const src = ctx.createBufferSource()
        src.buffer = item.buf
        let gain = gainMap.get(fp) ?? null
        if (!gain) {
          gain = ctx.createGain()
          gain.connect(ctx.destination)
          gainMap.set(fp, gain)
        }
        // Voz e efeitos têm chaves de mute independentes (`p:` e `fx:`).
        const playbackKey = kind === 'fx' ? effectsAudioKey(fp) : participantTileId(fp)
        const playback = getParticipantPlaybackSettings(playbackKey)
        gain.gain.value = this.state?.deafened || playback.muted ? 0 : playbackStreamGain(playback.volume)
        try { src.connect(gain) } catch {  }
        try { src.start(entry.nextTime) } catch {  }
        entry.nextTime += item.buf.duration
        this.markRelayAudioLive()
      }
    } catch {  }
  }

  async applyMediaPrefs(patch: Partial<CallMediaPrefs>): Promise<CallMediaPrefs> {
    const antes = getCallMediaPrefs()
    const depois = setCallMediaPrefs(patch)
    const trocouMic = !!antes.audioInputId !== !!depois.audioInputId || antes.audioInputId !== depois.audioInputId
    const trocouCam = antes.videoInputId !== depois.videoInputId

    const audioTrack = this.localStream?.getAudioTracks()[0] ?? null
    if (trocouMic) {
      try {
        const novo = await getLocalMedia({ audio: audioConstraintsFromPrefs(depois) })
        const track = novo?.getAudioTracks()[0]
        if (track) {
          track.enabled = !this.state?.muted
          if (this.localStream) {
            try { this.localStream.addTrack(track) } catch {  }
            if (audioTrack) { try { this.localStream.removeTrack(audioTrack); audioTrack.stop() } catch {  } }
          } else {
            try { this.localStream = new MediaStream([track]) } catch {  }
          }
          this.ensureSoundboardSink()
          this.watchedMicTrack = null
          this.watchLocalMic(this.state?.callId ?? '')
          for (const pc of this.pcs.values()) {
            try {
              const screenSender = this.screenAudioSenders.get(pc)
              const fxSender = this.fxSenders.get(pc)
              const sender = this.voiceAudioSenders.get(pc)
                ?? pc.getSenders().find((s) => s.track?.kind === 'audio' && s !== screenSender && s !== fxSender)
                ?? null
              if (sender) {
                await sender.replaceTrack(track)
                this.voiceAudioSenders.set(pc, sender)
              }
            } catch {  }
          }
          // Sender ausente precisa de addTrack + renegociação; replaceTrack
          // sozinho só cobre quem já tinha m-line de voz.
          await this.ensureMediaOnAllPCs()
          if (this.relayActive) void this.ensureRelayRecorder().catch(() => {  })
          applyMuteToAudioStreams([this.localStream], !!this.state?.muted)
        }
      } catch (e) {
        setCallMediaPrefs({ audioInputId: antes.audioInputId })
        throw new Error(`não foi possível trocar o microfone: ${String((e as Error)?.message ?? e)}`)
      }
    } else if (audioTrack) {
      try {
        await audioTrack.applyConstraints(audioConstraintsFromPrefs(depois))
      } catch {  }
    }

    const camTrack = this.localStream?.getVideoTracks()[0] ?? null
    const trocouFacing = antes.facingMode !== depois.facingMode
    if ((trocouCam || trocouFacing) && camTrack && camTrack.readyState === 'live') {
      try {
        await this.trocarFeedDeCamera({
          soltarAntes: true,
          reverter: () => setCallMediaPrefs(antes),
        })
      } catch (e) {
        setCallMediaPrefs(antes)
        throw new Error(
          `não foi possível trocar a câmera: ${describeMediaError(e) ?? String((e as Error)?.message ?? e)}`,
        )
      }
    } else if (camTrack) {
      try {
        await camTrack.applyConstraints(videoConstraintsFromPrefs(depois))
      } catch {  }
    }

    if (this.state) this.onUpdate({ ...this.state })
    return getCallMediaPrefs()
  }

  async switchCamera(): Promise<{ deviceId: string; available: number }> {
    const md = typeof navigator !== 'undefined' ? navigator.mediaDevices : undefined
    if (!md || typeof md.enumerateDevices !== 'function') {
      throw new Error('este aparelho não expõe as câmeras para alternância')
    }
    if (this.cameraBusy) throw new Error('a câmera está trocando — aguarde um instante')
    const lista = cameraDevices(await md.enumerateDevices())
    if (lista.length < 2) {
      const brutos = (await md.enumerateDevices()).filter((d) => d.kind === 'videoinput')
      const mobile = isAndroidRuntime() || isIOSRuntime()
      if (brutos.length < 2 && !mobile) {
        throw new Error('só há uma câmera disponível neste aparelho')
      }
      const antes = getCallMediaPrefs()
      const alvo: 'user' | 'environment' = antes.facingMode === 'user' ? 'environment' : 'user'
      const reverter = () => setCallMediaPrefs({ facingMode: antes.facingMode })
      setCallMediaPrefs({ videoInputId: '', facingMode: alvo })
      if (this.hasLiveCamera()) {
        const settingsAntes = this.localStream?.getVideoTracks()[0]?.getSettings?.() ?? null
        this.cameraBusy = true
        try {
          await this.trocarFeedDeCamera({ soltarAntes: false, reverter })
          const depois = this.localStream?.getVideoTracks()[0]?.getSettings?.() ?? null
          if (sameCamera(settingsAntes, depois)) {
            // O aparelho expôs uma câmera só: reabrir a mesma não é "inverter".
            try { this.onCallNotice?.('este aparelho não expôs uma segunda câmera') } catch {  }
          }
          if (this.state) this.onUpdate({ ...this.state })
        } catch (e) {
          reverter()
          throw new Error(
            `não foi possível inverter a câmera: ${describeMediaError(e) ?? String((e as Error)?.message ?? e)}`,
          )
        } finally {
          this.cameraBusy = false
        }
      }
      return { deviceId: alvo, available: Math.max(brutos.length, mobile ? 2 : 0) }
    }
    const atual = getCallMediaPrefs().videoInputId
    const proximo = nextCameraId(lista, atual)
    if (!proximo) throw new Error('não foi possível escolher a próxima câmera')
    if (!this.state) {
      setCallMediaPrefs({ videoInputId: proximo, facingMode: '' })
      return { deviceId: proximo, available: lista.length }
    }
    const camLive = this.hasLiveCamera()
    if (!camLive) {
      setCallMediaPrefs({ videoInputId: proximo, facingMode: '' })
      try {
        this.onCallNotice?.('câmera trocada — a próxima transmissão já usa a nova')
      } catch {  }
      return { deviceId: proximo, available: lista.length }
    }
    const antes = getCallMediaPrefs()
    const reverter = () => setCallMediaPrefs({ videoInputId: antes.videoInputId })
    setCallMediaPrefs({ videoInputId: proximo, facingMode: '' })
    this.cameraBusy = true
    try {
      await this.trocarFeedDeCamera({ soltarAntes: true, reverter })
      if (this.state) this.onUpdate({ ...this.state })
      return { deviceId: proximo, available: lista.length }
    } catch (e) {
      reverter()
      throw new Error(
        `não foi possível trocar a câmera: ${describeMediaError(e) ?? String((e as Error)?.message ?? e)}`,
      )
    } finally {
      this.cameraBusy = false
    }
  }

  async setQuality(q: CallQuality): Promise<void> {
    const prev = this.quality
    try {
      const tracks: MediaStreamTrack[] = []
      const camTrack = this.localStream?.getVideoTracks()[0] ?? null
      if (camTrack && camTrack.readyState === 'live') tracks.push(camTrack)
      for (const track of tracks) {
        try {
          await track.applyConstraints({ ...QUALITY_CONSTRAINTS[q] } as MediaTrackConstraints)
        } catch {  }
      }
      if (tracks.length > 0 && this.state && this.pcs.size > 0) {
        for (const fp of this.pcs.keys()) {
          try {
            await this.sendOffer(fp, this.state.callId)
          } catch {  }
        }
      }
      this.quality = q
      try { localStorage.setItem(CALL_QUALITY_KEY, q) } catch {  }
      this.badWindows = 0
      if (this.state) {
        this.state = { ...this.state, quality: q }
        this.onUpdate({ ...this.state })
      }
    } catch (e: any) {
      this.quality = prev
      const wrapped = new Error(`não foi possível aplicar ${q}: ${String(e?.message ?? e)}`)
      ;(wrapped as any).cause = e
      throw wrapped
    }
  }

  private startQualityMonitor() {
    this.stopQualityMonitor()
    this.badWindows = 0
    this.prevLost.clear()
    try {
      this.statsTimer = setInterval(() => { void this.pollStats() }, 5000)
    } catch { this.statsTimer = null }
  }

  private stopQualityMonitor() {
    try { if (this.statsTimer) clearInterval(this.statsTimer) } catch {  }
    this.statsTimer = null
  }

  private async pollStats() {
    if (!this.state || this.pcs.size === 0) return
    try {
      let bad = false
      let parSelecionado = false
      for (const [fp, pc] of this.pcs) {
        try {
          if (pc.connectionState === 'closed') continue
          const stats = await pc.getStats()
          try {
            const rep = readIceReport(pc, stats)
            this.iceReports.set(fp, rep)
            if (rep.localType || rep.remoteType) parSelecionado = true
          } catch {  }
          try { this.lastStats.set(fp, stats) } catch {  }
          let prova = false
          stats.forEach((r: any) => {
            if (r && (r.type === 'inbound-rtp' || r.type === 'remote-inbound-rtp')) {
              const chave = `${fp}|${r.type}|${r.id}`
              const recebidos = Number(r.packetsReceived ?? 0)
              const anterior = this.prevMediaCounters.get(chave)
              if (anterior !== undefined && recebidos > anterior) prova = true
              this.prevMediaCounters.set(chave, recebidos)
            }
            if (r && r.type === 'inbound-rtp') {
              const lost = Number(r.packetsLost ?? 0)
              const jitter = Number(r.jitter ?? 0)
              const key = `${fp}`
              const prev = this.prevLost.has(key) ? (this.prevLost.get(key) ?? lost) : lost
              const delta = Math.max(0, lost - prev)
              this.prevLost.set(key, lost)
              if (isBadStatsSample(delta, jitter)) bad = true
            }
          })
          if (prova) this.lastPeerProofAt = Date.now()
        } catch {  }
      }
      if (parSelecionado && this.state && this.state.phase !== 'connected') {
        this.applyPhase('media-connected')
      }
      if (bad) this.badWindows += 1
      else this.badWindows = 0
      if (this.badWindows >= 3) {
        this.badWindows = 0
        const next = lowerQuality(this.quality)
        if (!next) return
        try {
          await this.setQuality(next)
          const msg = `qualidade ajustada para ${next}`
          this.qualityNotice = msg
          if (this.state) {
            this.state = { ...this.state, qualityNotice: msg }
            this.onUpdate({ ...this.state })
          }
          try { this.onQualityNotice?.(msg) } catch {  }
        } catch {  }
      }
    } catch {  }
  }

  private lastStats = new Map<string, RTCStatsReport>()
  private lastFailureCause: string | null = null
  private setFailureCause(cause: string | null) {
    try { this.lastFailureCause = cause } catch {  }
  }
  /** Marca/limpa a ausência de rota. Devolve `true` se o estado mudou. */
  private setRouteLost(lost: boolean): boolean {
    try {
      const st = this.state
      if (!st) return false
      const next = !!lost
      if (!!st.routeLost === next) return false
      st.routeLost = next
      this.onUpdate({ ...st })
      return true
    } catch { return false }
  }
  getFailureCause(): string | null {
    try { return this.lastFailureCause } catch { return null }
  }
  private lastNativeStats: VoiceMediaStats | null = null

  private nativeFailureReason(st: CallState): string {
    try {
      const s = this.lastNativeStats
      if (!s) {
        if (st.phase === 'outgoing') return 'voz nativa: aguardando o outro lado atender (mídia do Rust ainda sem sessão)'
        return 'voz nativa: mídia do Rust ainda sem sessão para esta chamada (offer nativa ainda não criada ou sem VoiceMedia)'
      }
      const io = `saída=${s.packets_out ?? 0} entrada=${s.packets_in ?? 0} plc=${s.plc_frames ?? 0} erros=${s.decode_errors ?? 0}`
      if (s.speaker_error) return `voz nativa: o alto-falante não abriu (${s.speaker_error}) - o áudio chega mas não sai desta máquina`
      if (s.mic_error && (s.packets_out ?? 0) === 0) return `voz nativa: o microfone não abriu (${s.mic_error}) - este lado está só recebendo`
      if (s.state === 'connected') return `voz nativa conectada via ${s.route} (${io})`
      if (s.state === 'failed') return `voz nativa: rota perdida (${s.route}; ${io}) — NAT/CGNAT sem TURN válido ou peer caiu`
      if ((s.packets_out ?? 0) === 0 && (s.packets_in ?? 0) === 0) {
        return `voz nativa negociando (rota ${s.route}): nenhum pacote trocado ainda — outro lado pode não ter atendido ou SDP/ICE não chegou`
      }
      return `voz nativa conectando via ${s.route} (${io}) — ICE ainda sem par final`
    } catch { return 'voz nativa: falha ao inspecionar a mídia do Rust' }
  }

  getCallFailureReason(): string {
    try {
      if (this.lastFailureCause) return this.lastFailureCause
      const st = this.state
      if (!st) return 'sem chamada ativa'
      if (!supportsCalls()) {
        try { return getCallsUnavailableMessage() } catch { return 'WebRTC indisponível neste aparelho' }
      }
      try { if ((st as any)?.nativeMedia) return this.nativeFailureReason(st) } catch {  }
      if (this.pcs.size === 0) {
        if (st.phase === 'outgoing') return 'aguardando o outro lado atender (sinalização ainda não completou)'
        if (st.phase === 'incoming') return 'aguardando atendimento local'
        return 'nenhuma conexão WebRTC criada (offer ainda não enviada ou peer offline)'
      }
      const parts: string[] = []
      for (const [fp, pc] of this.pcs) {
        try {
          const ice = String((pc as any).iceConnectionState ?? '?')
          const conn = String((pc as any).connectionState ?? '?')
          const sig = String((pc as any).signalingState ?? '?')
          const gath = String((pc as any).iceGatheringState ?? '?')
          const rep = this.iceReports.get(fp)
          const short = fp.slice(0, 8)
          if (ice === 'failed' || conn === 'failed') {
            parts.push(`${short}: ICE falhou (sem rota direta nem via TURN; NAT restritivo/CGNAT ou TURN fora)`)
          } else if (ice === 'disconnected') {
            parts.push(`${short}: rota caiu (rede trocou/caiu); tentando ICE restart`)
          } else if (ice === 'checking' || ice === 'new') {
            if (gath === 'gathering') parts.push(`${short}: coletando candidatos ICE (TURN pode demorar no 4G)`)
            else if (!pc.remoteDescription) parts.push(`${short}: aguardando SDP remoto (offer/answer ainda não aplicada)`)
            else if (sig !== 'stable') parts.push(`${short}: sinalização em ${sig} (renegociação em andamento)`)
            else parts.push(`${short}: ICE em ${ice} sem par selecionado (NAT/CGNAT sem rota — STUN/TURN tentados)`)
          } else if (!rep || (!rep.localType && !rep.remoteType)) {
            parts.push(`${short}: conectado (${ice}) mas sem par ICE selecionado ainda`)
          }
        } catch {  }
      }
      if (parts.length > 0) return parts.join(' | ')
      try {
        const micLive = this.localStream?.getAudioTracks().some(t => t.readyState === 'live') ?? false
        const camLive = this.localStream?.getVideoTracks().some(t => t.readyState === 'live') ?? false
        if (!micLive && st.kind !== 'video') return 'conectado, mas sem microfone ativo (permissão negada ou sem dispositivo)'
        if (st.kind === 'video' && st.cameraOn && !camLive) return 'conectado, mas sem câmera ativa (permissão negada, em uso ou sem dispositivo)'
      } catch {  }
      return 'sem falha detectada (mídia negociando ou conectada)'
    } catch { return 'falha desconhecida ao inspecionar a chamada' }
  }

  async getCallDiagnostics(): Promise<CallDiagnostics[]> {
    const out: CallDiagnostics[] = []
    try {
      const st = this.state
      if (!st) return out
      for (const [fp, pc] of this.pcs) {
        try {
          let stats: RTCStatsReport | null = this.lastStats.get(fp) ?? null
          try {
            if ((pc as any).connectionState !== 'closed') {
              stats = await pc.getStats()
              if (stats) this.lastStats.set(fp, stats)
            }
          } catch {  }
          out.push(buildPeerDiagnostics(fp, pc, stats, this.iceReports.get(fp) ?? null, st))
        } catch {  }
      }
      if (out.length === 0 && (st as any)?.nativeMedia) {
        try {
          const s = await services.voiceMediaStats(st.callId).catch(() => null)
          if (s) { try { this.lastNativeStats = s } catch {  } }
          const audioIo = s ? `audio out=${s.packets_out ?? 0} in=${s.packets_in ?? 0} plc=${s.plc_frames ?? 0}` : null
          const videoIo = s ? `vídeo RTP in=${s.video_packets_in ?? 0} frames in=${s.frames_in ?? 0} out=${s.frames_out ?? 0}` : null
          out.push({
            fp: 'nativa (Rust)',
            connectionState: s ? s.state : 'desconhecida',
            iceConnectionState: s ? s.state : 'desconhecida',
            signalingState: 'estável (core)',
            localType: null, remoteType: null,
            selectedPair: s ? `rota ${s.route} • ${audioIo} • ${videoIo}` : null,
            rttMs: s?.rtt_ms ?? null,
            audioBitrateKbps: null, videoBitrateKbps: null,
            resolution: null, fps: null,
            framesReceived: s?.frames_in ?? null,
            framesLost: null,
            packetsLost: s ? Number(s.plc_frames ?? 0) : null,
            packetLossPct: null,
            codec: s?.video_codec ? `Opus + ${s.video_codec}` : 'Opus (nativo)',
            jitterMs: s ? s.jitter_depth_ms : null,
            camera: s?.video_source === 'camera' && s.video_state === 'live' ? 'capturando' : 'n/d (nativa)',
            microphone: s ? ((s.packets_out ?? 0) > 0 ? 'enviando' : 'sem saída ainda') : 'n/d (nativa)',
          })
        } catch {  }
      }
    } catch {  }
    return out
  }

  /** Topologia recomendada com métricas reais desta chamada; o app não tem SFU embutido. */
  async getCallTopologyAdvice(): Promise<CallTopologyAdvice | null> {
    try {
      const info = this.activeCallInfo()
      if (!info) return null
      let worstLoss: number | null = null
      let worstRtt: number | null = null
      for (const [fp, pc] of this.pcs) {
        try {
          if ((pc as any).connectionState === 'closed') continue
          const stats = this.lastStats.get(fp) ?? await pc.getStats()
          if (stats) {
            let pkts = 0
            let lost = 0
            stats.forEach((r: any) => {
              try {
                if (!r || r.type !== 'inbound-rtp') return
                if (typeof r.packetsLost === 'number') lost += Math.max(0, r.packetsLost)
                if (typeof r.packetsReceived === 'number') pkts += r.packetsReceived
              } catch {  }
            })
            if (pkts + lost > 0) {
              const pct = Math.round((lost / (pkts + lost)) * 1000) / 10
              if (worstLoss === null || pct > worstLoss) worstLoss = pct
            }
          }
        } catch {  }
        const rep = this.iceReports.get(fp)
        if (rep && typeof rep.rttMs === 'number' && rep.rttMs >= 0) {
          if (worstRtt === null || rep.rttMs > worstRtt) worstRtt = rep.rttMs
        }
      }
      // CPU/upload não são medidos aqui: ficam null (gap), nunca viram zero.
      return buildCallTopologyAdvice({
        participants: Math.max(1, info.participants.length),
        latencyMs: worstRtt,
        lossPct: worstLoss,
        uploadKbps: null,
        cpuLoad: null,
        sfuAvailable: false,
      })
    } catch { return null }
  }

  canAccept(callId: string): string | null {
    if (this.accepting.has(callId)) return 'aceitando…'
    const st = this.state
    if (st && st.callId !== callId && isCallPhaseActive(st.phase)) {
      // Estado sem prova de vida não pode bloquear: acceptInbound libera antes.
      if (staleCallReason(this.livenessSnapshot(st))) return null
      return 'já existe uma chamada em andamento — encerre a atual antes de atender outra'
    }
    return null
  }

  /** Escuta a track ativa: `ended` e `mute` eram invisíveis e o mic ficava mudo. */
  private watchLocalMic(callId: string) {
    if (!callId) return
    const track = this.localStream?.getAudioTracks().find((t) => t.readyState === 'live') ?? null
    if (this.watchedMicTrack === track && track) return
    this.watchedMicTrack = track
    if (!track || track.muted) {
      this.scheduleMicRecovery(callId)
      if (!track) return
    }
    const check = () => {
      if (this.state?.callId !== callId) return
      const viva = this.localStream?.getAudioTracks().some((t) => t.readyState === 'live' && !t.muted)
      if (!viva) this.scheduleMicRecovery(callId)
    }
    try { track.addEventListener('ended', check) } catch {  }
    try { track.addEventListener('mute', check) } catch {  }
    try {
      track.addEventListener('unmute', () => {
        // O aparelho voltou sozinho: zera o backoff para um próximo corte.
        this.micRecoveryAttempts = 0
      })
    } catch {  }
  }

  private scheduleMicRecovery(callId: string) {
    if (this.micRecoveryTimer || this.micRecoveryAttempts >= 8) return
    const atraso = [1500, 4000, 8000, 15000, 30000, 30000, 30000, 30000][this.micRecoveryAttempts] ?? 30000
    this.micRecoveryAttempts += 1
    this.micRecoveryTimer = setTimeout(async () => {
      this.micRecoveryTimer = null
      try {
        const st = this.state
        if (!st || st.callId !== callId) return
        if (st.phase === 'ended' || st.phase === 'failed' || st.phase === 'rejected') return
        if (this.localStream?.getAudioTracks().some((t) => t.readyState === 'live' && !t.muted)) {
          this.micRecoveryAttempts = 0
          return
        }
        const s = await getLocalMedia({ audio: true })
        const track = s?.getAudioTracks().find((t) => t.readyState === 'live' && !t.muted)
          ?? s?.getAudioTracks().find((t) => t.readyState === 'live')
        if (!track || track.readyState !== 'live') {
          this.scheduleMicRecovery(callId)
          return
        }
        // Track `muted` continua "live": contar como sucesso zerava o backoff
        // e reabria o device em loop enquanto o SO não liberava a captura.
        const saudavel = !track.muted
        track.enabled = !st.muted
        if (this.localStream) {
          // A track antiga podia estar apenas `muted`: manter as duas fazia o
          // getAudioTracks()[0] continuar apontando para a que não capta.
          for (const antiga of this.localStream.getAudioTracks()) {
            if (antiga === track) continue
            try { this.localStream.removeTrack(antiga) } catch {  }
            try { antiga.stop() } catch {  }
          }
          try { this.localStream.addTrack(track) } catch {  }
        } else {
          this.localStream = new MediaStream([track])
        }
        this.micRecoveryAttempts = saudavel ? 0 : this.micRecoveryAttempts
        this.watchedMicTrack = null
        // O mic mudou: o sink apontava para a track morta. Sem reconstruir,
        // o efeito tocava num grafo que ninguém enviava.
        try { this.ensureSoundboardSink() } catch {  }
        applyMuteToAudioStreams([this.localStream, this.sfxDestination?.stream], st.muted)
        this.watchLocalMic(callId)
        await this.ensureMediaOnAllPCs()
        if (this.relayActive) void this.ensureRelayRecorder().catch(() => {  })
        if (saudavel) this.onCallNotice?.('microfone conectado — o áudio começou a sair agora')
        if (this.state) this.onUpdate({ ...this.state })
      } catch {  }
    }, atraso)
  }

  private stopMicRecovery() {
    if (this.micRecoveryTimer) {
      try { clearTimeout(this.micRecoveryTimer) } catch {  }
      this.micRecoveryTimer = null
    }
    this.micRecoveryAttempts = 0
    this.watchedMicTrack = null
  }

  async forceReset(): Promise<void> {
    const st = this.state
    const cid = st?.callId
    this.leavingCalls.add(cid ?? '__force__')
    try {
      if (cid) {
        try {
          if (cid.startsWith('voice-')) {
            const ch = st?.convId
            const community = ch && cid.endsWith(`-${ch}`)
              ? cid.slice('voice-'.length, cid.length - `-${ch}`.length)
              : ''
            if (community && ch) await services.voiceLeave(community, ch).catch(() => {})
          } else {
            await services.callEnd(cid).catch(() => {})
          }
        } catch {  }
      }
      this.stopOutgoingWatchdog()
      this.stopIncomingWatchdog()
      this.stopConnectWatchdog()
      this.stopReconnectWatchdog()
      this.clearIceRestartTimers()
      this.stopNativeVoiceMonitor()
      this.stopMicRecovery()
      this.stopQualityMonitor()
      this.stopRosterReconcile()
      this.stopRingRetry()
      this.stopPendingVoiceRemovals()
      this.callPeers.clear()
      this.stopCallForeground()
      this.pcs.forEach((pc) => { try { pc.close() } catch {  } })
      this.pcs.clear()
      this.voiceAudioSenders.clear()
      this.fxSenders.clear()
      this.remoteFxStreamIds.clear()
      this.remoteFxTrackIds.clear()
      this.localStream?.getTracks().forEach((t) => { try { t.stop() } catch {  } })
      this.localStream = null
      this.resetScreenRuntime()
      this.resetCallLiveness()
      this.resetRelayForNewCall()
      this.pendingIce.clear()
      this.localIce.clear()
      this.pendingOffers.clear()
      this.pendingAnswers.clear()
      this.pendingRingings.clear()
      this.pendingVoiceJoins.clear()
      this.pendingVoiceStates.clear()
      this.acceptedCalls.clear()
      this.lastRemoteOffer.clear()
      this.iceReports.clear()
      this.iceRestarts.clear()
      this.pairStuckSince.clear()
      this.soloWaitSince.clear()
      this.accepting.clear()
      this.closeRoom()
      if (cid) this.endedCalls.delete(cid)
      this.state = null
      this.lastPhase = 'ended'
      this.lastFailureCause = null
      this.qualityNotice = null
      this.onUpdate(null as any)
    } finally {
      this.leavingCalls.delete(cid ?? '__force__')
    }
  }

  async leave() {
    const st = this.state
    if (!st) {
      this.closeRoom()
      return
    }
    const cid = st.callId
    if (this.leavingCalls.has(cid)) return
    this.leavingCalls.add(cid)
    try {
      this.applyPhase('hangup')
      this.stopReconnectWatchdog()
      this.clearIceRestartTimers()
      this.stopNativeVoiceMonitor()

      let endSignal: Promise<unknown> = Promise.resolve()
      if (cid.startsWith('voice-')) {
        const ch = st.convId
        const community = ch && cid.endsWith(`-${ch}`)
          ? cid.slice('voice-'.length, cid.length - `-${ch}`.length)
          : ''
        if (community) endSignal = services.voiceLeave(community, ch as string).catch(() => {})
      } else {
        endSignal = services.callEnd(cid).catch(() => {})
      }

      try {
        if ((st as any).nativeMedia) {
          for (const p of st.participants ?? []) {
            if (p.fp && p.fp !== this.myFp) {
              try { void services.voiceVideoStop(cid, p.fp) } catch {  }
            }
          }
        }
      } catch {  }
      this.stopCallForeground()
      this.cleanup(cid)
      await endSignal
      this.refreshRooms()
    } finally {
      this.leavingCalls.delete(cid)
    }
  }

  private refreshRooms() {
    try { this.onRoomsChanged?.() } catch {  }
  }

  async leaveVoice(communityId: string, channelId: string) {
    const ref = this.state ? parseVoiceCallId(this.state.callId, this.state.convId) : null
    if (!ref || ref.communityId !== communityId || ref.channelId !== channelId) return
    await this.leave()
  }

  private resetScreenRuntime(): void {
    this.screenGen += 1
    this.stopScreenStatsTimer()
    try { if (this.screenRecoveryTimer) clearTimeout(this.screenRecoveryTimer) } catch {  }
    this.screenRecoveryTimer = null
    this.screenMonitor.detach()
    this.screenAudioSenders.clear()
    this.screenStream?.getTracks().forEach(t => { try { t.stop() } catch {  } })
    this.screenStream = null
    try {
      for (const p of this.state?.participants ?? []) {
        delete (p as any).videoUrl
        ;(p as any).videoSeq = -1
        ;(p as any).sharing = false
      }
    } catch {  }
    this.screenLastSize = ''
    this.screenMetrics = emptyScreenMetrics()
    this.screenError = null
    this.screenRecoveryAttempts = 0
    this.screenBadSamples = 0
    this.screenGoodSamples = 0
    this.screenStats.reset()
  }

  toggleMute() {
    if (!this.state) return
    this.state.muted = !this.state.muted
    const muted = this.state.muted
    applyMuteToAudioStreams([
      this.localStream,
      this.relayRecStream,
      this.sfxDestination?.stream,
    ], muted)
    if ((this.state as any)?.nativeMedia) {
      services.voiceSetMuted(this.state.callId, muted).catch(() => {})
    }
    // Canal de SERVIDOR usa voice_states: sem publicar, o ícone de mic dos
    // outros nunca mudava (o botão parecia não funcionar).
    const ref = parseVoiceCallId(this.state.callId, this.state.convId)
    if (ref) {
      services
        .voiceState(ref.communityId, ref.channelId, muted, !!this.state.deafened)
        .catch(() => {  })
    }
    this.onUpdate({ ...this.state })
  }

  toggleDeafen() {
    if (!this.state) return
    this.state.deafened = !this.state.deafened
    if (this.state.deafened) this.state.muted = true
    applyMuteToAudioStreams([
      this.localStream,
      this.relayRecStream,
      this.sfxDestination?.stream,
    ], this.state.muted)
    if ((this.state as any)?.nativeMedia) {
      services.voiceSetDeafened(this.state.callId, this.state.deafened).catch(() => {})
      if (this.state.deafened) services.voiceSetMuted(this.state.callId, true).catch(() => {})
    }
    const ref = parseVoiceCallId(this.state.callId, this.state.convId)
    if (ref) {
      services
        .voiceState(ref.communityId, ref.channelId, !!this.state.muted, !!this.state.deafened)
        .catch(() => {  })
    }
    this.onUpdate({ ...this.state })
  }

  private async toggleNativeVideo(source: 'camera' | 'screen'): Promise<void> {
    const st = this.state
    if (!st) return
    const on = source === 'camera' ? !st.cameraOn : !st.sharing
    const targets = st.participants.filter(p => p.fp && p.fp !== this.myFp)
    if (on) {
      const monitorId: number | null = null
      let ok = 0
      let lastErr: string | null = null
      for (const p of targets) {
        try {
          await services.voiceVideoStart(st.callId, p.fp, source, monitorId)
          ok++
        } catch (e) {
          lastErr = String((e as Error)?.message ?? e)
        }
      }
      if (ok === 0 && targets.length > 0) {
        this.onCallNotice?.(lastErr ? `vídeo nativo falhou: ${lastErr}` : 'vídeo nativo falhou')
        throw new Error(lastErr ? `não foi possível ligar o vídeo nativo: ${lastErr}` : 'não foi possível ligar o vídeo nativo')
      }
      if (ok < targets.length) this.onCallNotice?.(`o vídeo abriu para ${ok} de ${targets.length} participantes${lastErr ? ` — ${lastErr}` : ''}`)
      if (source === 'camera') st.cameraOn = true
      else st.sharing = true
    } else {
      for (const p of targets) {
        try { await services.voiceVideoStop(st.callId, p.fp) } catch {  }
      }
      if (source === 'camera') st.cameraOn = false
      else st.sharing = false
    }
    this.broadcastScreenSignal(st.sharing, st.cameraOn)
    this.onUpdate({ ...st })
  }

  private nativeVideoTimer: ReturnType<typeof setInterval> | null = null
  private nativeVideoSeqs = new Map<string, number>()
  private startNativeVideoMonitor(callId: string) {
    this.stopNativeVideoMonitor()
    try {
      this.nativeVideoTimer = setInterval(() => {
        const st = this.state
        if (!st || st.callId !== callId) { this.stopNativeVideoMonitor(); return }
        for (const p of st.participants) {
          if (!p.fp || p.fp === this.myFp) continue
          const since = this.nativeVideoSeqs.get(p.fp) ?? null
          void services.voiceVideoFrame(callId, p.fp, since).then((f) => {
            try {
              const cur = this.state
              if (!f || !cur || cur.callId !== callId) return
              const part = cur.participants.find((x: any) => x.fp === p.fp)
              if (!part) return
              if (f.seq !== (this.nativeVideoSeqs.get(p.fp) ?? -1)) {
                this.nativeVideoSeqs.set(p.fp, f.seq)
                if (f.jpeg) {
                  ;(part as any).videoUrl = `data:image/jpeg;base64,${f.jpeg}`
                  ;(part as any).videoSeq = f.seq
                  this.onUpdate({ ...cur })
                }
              }
            } catch {  }
          }).catch(() => {  })
        }
      }, 40)
    } catch { this.nativeVideoTimer = null }
  }
  private stopNativeVideoMonitor() {
    try { if (this.nativeVideoTimer) clearInterval(this.nativeVideoTimer) } catch {  }
    this.nativeVideoTimer = null
    this.nativeVideoSeqs.clear()
  }

  private startRosterReconcile(callId: string, communityId: string, channelId: string) {
    this.stopRosterReconcile()
    const tick = () => {
      const st = this.state
      if (!st || st.callId !== callId) { this.stopRosterReconcile(); return }
      void services.voiceStates(communityId, channelId).then((states) => {
        const cur = this.state
        if (!cur || cur.callId !== callId) return
        let changed = false
        const noMotor = new Set(states.map(([fp]) => fp).filter(Boolean))
        // Entrou gente: aparece na tela (mesmo sem oferta pronta ainda).
        for (const [fp, muted, deafened] of states) {
          if (!fp || fp === this.myFp) continue
          if (addVoiceParticipant(cur.participants, fp)) changed = true
          if (updateVoiceParticipantState(cur.participants, fp, !!muted, !!deafened)) changed = true
        }
        const ausentes = cur.participants.filter((p) => {
          if (!p.fp || p.fp === this.myFp || noMotor.has(p.fp)) return false
          // Par vivo prova presença mesmo se o VoiceJoin/store ainda não sincronizou.
          const pc = this.pcs.get(p.fp)
          if (pc && pc.connectionState !== 'closed' && pc.connectionState !== 'failed'
            && pc.iceConnectionState !== 'failed' && pc.iceConnectionState !== 'closed') return false
          return true
        })
        for (const participant of ausentes) this.removePeerEverywhere(callId, participant.fp)
        if (changed) this.onUpdate({ ...cur })
        // Entrou alguém e ainda não há PC: monta a malha (quem tem fp maior
        // inicia), senão a pessoa fica na lista sem nunca conectar.
        if (!(cur as any).nativeMedia) {
          for (const fp of noMotor) {
            if (!fp || fp === this.myFp || this.pcs.has(fp)) continue
            if (this.myFp && this.myFp > fp) {
              void this.createPC(fp, callId, true).catch(() => {  })
            }
          }
        }
      }).catch(() => {  })
    }
    try {
      this.rosterTimer = setInterval(tick, 10_000)
    } catch { this.rosterTimer = null }
    this.startMeshRepair(callId)
  }

  private startMeshRepair(callId: string) {
    this.stopMeshRepair()
    try {
      this.repairTimer = setInterval(() => {
        const st = this.state
        if (!st || st.callId !== callId) { this.stopMeshRepair(); return }
        if (!isCallPhaseActive(st.phase)) return
        if (st.phase === 'outgoing' || st.phase === 'connecting') {
          this.promoteFromPairEvidence(callId)
        }
        this.announceSelfToRoom(callId)
        void this.repairHalfOpenPairs().catch(() => {  })
      }, 15_000)
    } catch { this.repairTimer = null }
    this.startSignalRetry(callId)
  }

  private stopMeshRepair() {
    try { if (this.repairTimer) clearInterval(this.repairTimer) } catch {  }
    this.repairTimer = null
    this.stopSignalRetry()
  }

  private startSignalRetry(callId: string) {
    this.stopSignalRetry()
    try {
      this.signalRetryTimer = setInterval(() => {
        const st = this.state
        if (!st || st.callId !== callId) { this.stopSignalRetry(); return }
        if (!isCallPhaseActive(st.phase)) return
        if ((st as any).nativeMedia || this.relayActive) return
        void this.retryCallSignaling(callId).catch(() => {  })
      }, CallManager.SIGNAL_RETRY_MS)
    } catch { this.signalRetryTimer = null }
  }

  private stopSignalRetry() {
    try { if (this.signalRetryTimer) clearInterval(this.signalRetryTimer) } catch {  }
    this.signalRetryTimer = null
  }

  /** Offer/answer/ICE são best-effort: reenvia o que ainda não virou par vivo. */
  private async retryCallSignaling(callId: string): Promise<void> {
    const st = this.state
    if (!st || st.callId !== callId || !isCallPhaseActive(st.phase)) return
    if (!this.acceptedCalls.has(callId) || !this.myFp) return
    for (const p of st.participants) {
      const fp = p.fp
      if (!fp || fp === this.myFp || this.pcs.has(fp) || (p as any).disconnected) continue
      await this.createPC(fp, callId, this.myFp > fp).catch(() => {  })
    }
    for (const [fp, pc] of [...this.pcs]) {
      try {
        if (this.state?.callId !== callId || this.pcs.get(fp) !== pc) continue
        if (pc.signalingState === 'closed' || pc.connectionState === 'closed') continue
        const vivo = pc.connectionState === 'connected'
          || pc.iceConnectionState === 'connected'
          || pc.iceConnectionState === 'completed'
        if (vivo) continue
        if (pc.signalingState === 'have-local-offer') {
          const desc = pc.localDescription
          if (desc?.sdp && desc.type === 'offer') {
            await services.callOffer(fp, callId, this.serializeDescription(pc, desc)).catch(() => {  })
            this.replayLocalIce(fp, pc, callId)
          }
          await this.flushPendingAnswer(fp, pc, callId).catch(() => {  })
          continue
        }
        if (pc.signalingState === 'stable' && pc.remoteDescription) {
          const local = pc.localDescription
          if (local?.type === 'answer' && local.sdp) {
            await services.callAnswer(fp, callId, this.serializeDescription(pc, local)).catch(() => {  })
          }
          this.replayLocalIce(fp, pc, callId)
        }
      } catch {  }
    }
  }

  private stopRosterReconcile() {
    try { if (this.rosterTimer) clearInterval(this.rosterTimer) } catch {  }
    this.rosterTimer = null
    this.stopMeshRepair()
  }

  private findVideoTransceiver(pc: RTCPeerConnection): RTCRtpTransceiver | null {
    try {
      return pickCallVideoTransceiver(pc.getTransceivers())
    } catch { return null }
  }

  private findVideoSender(pc: RTCPeerConnection): RTCRtpSender | null {
    try {
      return this.findVideoTransceiver(pc)?.sender
        ?? pc.getSenders().find(s => s.track?.kind === 'video')
        ?? null
    } catch { return null }
  }

  private hasLiveCamera(): boolean {
    try {
      return !!this.localStream?.getVideoTracks().some(t => t.readyState === 'live')
    } catch { return false }
  }

  /** Manda a track de câmera para TODOS os pares, promovendo a m-line de
   *  vídeo para envio. Devolve quantos pares confirmaram o envio. */
  private async publicarCameraEmTodos(track: MediaStreamTrack): Promise<number> {
    const st = this.state
    if (!st) return 0
    let ok = 0
    for (const [fp, pc] of this.pcs) {
      try {
        if (pc.signalingState === 'closed') continue
        const tr = this.findVideoTransceiver(pc)
        let precisaOffer = false
        if (tr) {
          const anterior = tr.sender?.track?.id ?? null
          precisaOffer = setCallVideoSending(tr, true)
          await tr.sender.replaceTrack(track)
          if (!precisaOffer && anterior !== track.id) precisaOffer = true
        } else {
          pc.addTrack(track, this.localStream ?? new MediaStream([track]))
          precisaOffer = true
        }
        if (precisaOffer) {
          const saiu = await this.enviarOfferComRetry(fp, st.callId)
          if (!saiu) {
            this.marcarRenegociacaoPendente(fp)
            continue
          }
        }
        const sender = tr?.sender ?? pc.getSenders().find((s) => s.track === track) ?? null
        if (sender) await applyCameraTuning(sender, this.cameraQuality())
        ok++
      } catch {  }
    }
    return ok
  }

  /** Renegociação que insiste um pouco: uma offer perdida deixava a câmera
   *  "ligada" sem vídeo saindo — e no canal de servidor há mais pares
   *  disputando a mesma fila de negociação. */
  private async enviarOfferComRetry(fp: string, callId: string): Promise<boolean> {
    for (let i = 0; i < 3; i++) {
      if (await this.sendOffer(fp, callId)) return true
      if (!this.state || this.state.callId !== callId) return false
      await new Promise<void>((r) => setTimeout(r, 350))
    }
    return false
  }

  /** Troca o feed da câmera AGORA, sem reiniciar a chamada.
   *  `reverter` devolve a preferência anterior e é chamado antes de reabrir. */
  private async trocarFeedDeCamera(opts: {
    soltarAntes: boolean
    reverter?: () => void
  }): Promise<boolean> {
    const st = this.state
    if (!st) return false
    const antigo = this.localStream?.getVideoTracks()[0] ?? null
    if (opts.soltarAntes) {
      try { antigo?.stop() } catch {  }
      if (antigo && this.localStream) try { this.localStream.removeTrack(antigo) } catch {  }
      await new Promise<void>((r) => setTimeout(r, 60))
    }
    const constraints: MediaTrackConstraints = { ...videoConstraintsFromPrefs(getCallMediaPrefs()) }
    let novo: MediaStream | null = null
    try {
      novo = await getLocalMedia({ video: constraints })
      const track = novo?.getVideoTracks()[0] ?? null
      if (!track) throw new Error('a câmera escolhida não entregou imagem')
      setCameraContentHint(track)
      if (!this.localStream) {
        try { this.localStream = new MediaStream([track]) } catch { this.localStream = null }
      } else {
        try { this.localStream.addTrack(track) } catch {  }
      }
      if (!this.localStream) throw new Error('não foi possível montar o stream local')
      await this.publicarCameraEmTodos(track)
      st.cameraOn = true
      if (!opts.soltarAntes) {
        try { antigo?.stop() } catch {  }
        if (antigo && this.localStream) try { this.localStream.removeTrack(antigo) } catch {  }
      }
      this.broadcastScreenSignal(!!st.sharing, true)
      return true
    } catch (e) {
      try { novo?.getTracks().forEach((t) => { try { t.stop() } catch {  } }) } catch {  }
      if (antigo) {
        try { opts.reverter?.() } catch {  }
        try {
          const volta = await getLocalMedia({
            video: { ...videoConstraintsFromPrefs(getCallMediaPrefs()) },
          })
          const track = volta?.getVideoTracks()[0] ?? null
          if (track) {
            if (!this.localStream) this.localStream = new MediaStream([track])
            else try { this.localStream.addTrack(track) } catch {  }
            await this.publicarCameraEmTodos(track)
            st.cameraOn = true
            this.broadcastScreenSignal(!!st.sharing, true)
          }
        } catch {  }
      }
      throw e
    }
  }

  async toggleCamera() {
    if (!this.state) return
    if ((this.state as any)?.nativeMedia) {
      await this.toggleNativeVideo('camera')
      return
    }
    if (this.cameraBusy) return
    if (!this.state.cameraOn && this.state.sharing) {
      try {
        this.onCallNotice?.('a tela está no ar — pare o compartilhamento para ligar a câmera')
      } catch {  }
      return
    }
    this.cameraBusy = true
    try {
      if (this.state.cameraOn) {
        const mine = this.localStream
        const camTrack = mine?.getVideoTracks()[0] ?? null
        if (mine) {
          if (!this.state.sharing) {
            for (const pc of this.pcs.values()) {
              try {
                const sender = this.findVideoSender(pc)
                if (!sender) continue
                if (sender.track && camTrack && sender.track.id !== camTrack.id) continue
                await sender.replaceTrack(null)
              } catch {  }
            }
          }
          for (const t of mine.getVideoTracks()) {
            try { t.stop() } catch {  }
            try { mine.removeTrack(t) } catch {  }
          }
        }
        this.state.cameraOn = false
      } else {
        const constraints: MediaTrackConstraints = {
          ...videoConstraintsFromPrefs(getCallMediaPrefs()),
          ...QUALITY_CONSTRAINTS[this.quality],
        }
        const vs = await getLocalMedia({ video: constraints })
        const track = vs?.getVideoTracks()[0]
        if (!track) {
          this.state.cameraOn = false
          try {
            this.onCallNotice?.('a câmera não entregou imagem — verifique a permissão ou escolha outra câmera')
          } catch {  }
        } else {
          try { vs?.getTracks().forEach((t) => { if (t !== track) t.stop() }) } catch {  }
          if (!this.localStream) {
            try { this.localStream = new MediaStream([track]) }
            catch { this.localStream = null }
          } else {
            try { this.localStream.addTrack(track) } catch {  }
          }
          setCameraContentHint(track)
          if (this.localStream) {
            const sent = await this.publicarCameraEmTodos(track)
            if (this.pcs.size > 0 && sent === 0) {
              try { track.stop() } catch {  }
              try { this.localStream?.removeTrack(track) } catch {  }
              this.state.cameraOn = false
              try {
                this.onCallNotice?.('não foi possível enviar a câmera — a negociação com os outros não completou')
              } catch {  }
            } else {
              this.state.cameraOn = true
            }
          }
        }
      }
    } catch (e) {
      try { localMediaNotice?.(describeMediaError(e) ?? `falha ao abrir a câmera (${(e as Error)?.name ?? 'erro'})`) } catch {  }
    } finally {
      this.cameraBusy = false
    }
    this.broadcastScreenSignal(!!this.state.sharing, !!this.state.cameraOn)
    this.onUpdate({ ...this.state })
  }

  async toggleScreen(): Promise<void> {
    return this.enqueueScreenOp(async () => {
      if (this.state?.sharing) await this.stopScreenShareNow()
      else await this.startScreenShareNow()
    })
  }

  private enqueueScreenOp<T>(op: () => Promise<T>): Promise<T> {
    const next = this.screenOp.then(op, op)
    this.screenOp = next.catch(() => {})
    return next
  }

  async startScreenShare(opts?: Partial<ScreenShareOptions>): Promise<void> {
    return this.enqueueScreenOp(() => this.startScreenShareNow(opts))
  }

  private async startScreenShareNow(opts?: Partial<ScreenShareOptions>): Promise<void> {
    if (!this.state) {
      throw new ScreenShareError('no-source', 'entre na chamada antes de compartilhar a tela', false)
    }
    const gen = ++this.screenGen
    if ((this.state as any)?.nativeMedia) {
      const next = normalizeOptions(opts, this.screenOptions)
      if (next.source === 'window' || next.source === 'monitor') {
        const msg = 'no caminho nativo a captura é sempre da tela inteira — janela ou monitor específico não é suportado'
        this.setScreenError('unsupported', msg)
        throw new ScreenShareError('unsupported', msg, false)
      }
      const wantsSystem = next.audio === 'system' || next.audio === 'system+mic'
      if (wantsSystem) {
        try { this.onCallNotice?.('o caminho nativo não captura áudio do sistema — compartilhando só a tela (o microfone da chamada continua ativo)') } catch {  }
      }
      this.screenOptions = { ...next, source: 'screen', audio: wantsSystem ? (next.audio === 'system+mic' ? 'mic' : 'none') : next.audio }
      await this.toggleNativeVideo('screen')
      return
    }
    this.screenEnv = detectScreenEnvironment(getScreenShareBackend() === 'native')
    if (!supportsScreenShare()) {
      const reason = screenShareUnavailableReason()
      this.setScreenError('unsupported', reason ?? SCREEN_UNAVAILABLE_MSG)
      throw new ScreenShareError('unsupported', reason ?? SCREEN_UNAVAILABLE_MSG, false)
    }
    if (this.pcs.size === 0) {
      this.onCallNotice?.('preparando a tela — ela começa a ser enviada quando a chamada conectar')
    }
    this.screenOptions = normalizeOptions(opts, this.screenOptions)
    this.screenQualityCeiling = ceilingOf(this.screenOptions.quality)

    let stream: MediaStream
    try {
      stream = await this.acquireScreenStream(this.screenOptions)
    } catch (e) {
      const err = classifyScreenShareError(e)
      this.setScreenError(err.code, err.message)
      throw err
    }
    const track = stream.getVideoTracks()[0]
    if (!track) {
      try { stream.getTracks().forEach(t => { try { t.stop() } catch {  } }) } catch {  }
      const err = new ScreenShareError('no-source', 'nenhuma trilha de vídeo na tela compartilhada', true)
      this.setScreenError(err.code, err.message)
      throw err
    }
    if (gen !== this.screenGen || !this.state) {
      try { stream.getTracks().forEach(t => { try { t.stop() } catch {  } }) } catch {  }
      return
    }

    try { this.stopScreenStreamOnly() } catch {  }
    this.screenStream = stream
    this.state.sharing = true
    this.onUpdate({ ...this.state })
    this.screenError = null
    try {
      const queriaAudio = this.screenOptions.audio === 'system' || this.screenOptions.audio === 'system+mic'
      if (queriaAudio && stream.getAudioTracks().length === 0) {
        this.noteScreenEvent('tela compartilhada SEM áudio do sistema (este WebView não entregou o áudio)')
      }
    } catch {  }
    this.screenRecoveryAttempts = 0
    this.screenBadSamples = 0
    this.screenGoodSamples = 0
    this.screenStats.reset()
    this.screenMetrics = emptyScreenMetrics()
    this.watchScreenTrack(track, gen)
    this.screenMonitor.attach(track)
    // O sinal vai ANTES da renegociação: se o vídeo chegar primeiro, o outro
    // lado não sabe que aquele stream é tela e mostra no card da câmera. Era a
    // corrida que fazia um amigo ver a tela certa e o outro ver na câmera.
    this.broadcastScreenSignal(true, false)
    await this.tuneScreenTrack(track)
    try {
      const audioTracks = await this.collectScreenAudioTracks(stream)
      await this.seedScreenPeers(stream, track, audioTracks)
    } catch (e) {
      if (gen === this.screenGen) {
        this.stopScreenStatsTimer()
        try { await this.clearScreenAudioSenders() } catch {  }
        this.stopScreenStreamOnly()
        this.screenMonitor.detach()
        this.screenLastSize = ''
        this.state.sharing = false
        try { await this.restoreCameraAfterScreen() } catch {  }
      }
      const cameraOn = !!this.localStream?.getVideoTracks().some(cam => cam.readyState === 'live' && cam.enabled)
      this.broadcastScreenSignal(false, cameraOn)
      this.onUpdate({ ...this.state })
      const err = e instanceof ScreenShareError
        ? e
        : new ScreenShareError('unknown', String((e as Error)?.message ?? e), true, e)
      this.setScreenError(err.code, err.message)
      throw err
    }
    if (gen !== this.screenGen) return
    this.startScreenStatsTimer()
    // Repetir é idempotente e cobre quem entrou na call no meio do caminho.
    this.broadcastScreenSignal(true, false)
    this.onUpdate({ ...this.state })
    void services.hideShareBar?.().catch(() => {})
  }

  async ensureShareBarHidden(): Promise<void> {
    try { await services.hideShareBar?.() } catch {  }
  }

  private async acquireScreenStream(opts: ScreenShareOptions): Promise<MediaStream> {
    const md: any = (typeof navigator !== 'undefined' ? (navigator as any).mediaDevices : null)
    if (!md?.getDisplayMedia) throw new ScreenShareError('unsupported', SCREEN_UNAVAILABLE_MSG, false)
    const constraints = buildDisplayMediaConstraints(opts, this.screenEnv)
    try {
      return await md.getDisplayMedia(constraints) as MediaStream
    } catch (e) {
      const first = classifyScreenShareError(e)
      if (first.code === 'denied' || first.code === 'cancelled' || first.code === 'no-source') throw first
      let last: unknown = e
      const derived = derivedDisplayConstraints(constraints)
      if (derived) {
        try {
          return await md.getDisplayMedia(derived) as MediaStream
        } catch (next) { last = next }
      }
      try {
        return await md.getDisplayMedia({ video: true, audio: false } as never) as MediaStream
      } catch (next) {
        last = next
        try {
          return await md.getDisplayMedia({ video: true } as never) as MediaStream
        } catch (finalError) {
          throw finalError ?? last
        }
      }
    }
  }

  private watchScreenTrack(track: MediaStreamTrack, gen: number): void {
    try {
      const aindaAtual = () => gen === this.screenGen && this.screenStream?.getVideoTracks()[0] === track
      track.onended = () => {
        if (!aindaAtual()) return
        void this.handleScreenEnded(gen)
      }
      track.onmute = () => {
        if (!aindaAtual()) return
        this.screenTrackMuted = true
        this.noteScreenEvent('captura pausada pelo sistema (fonte oculta, monitor trocado ou app em segundo plano)')
      }
      track.onunmute = () => {
        if (!aindaAtual()) return
        this.screenTrackMuted = false
        this.screenStats.reset()
        this.screenBadSamples = 0
        this.noteScreenEvent('captura retomada')
      }
    } catch {  }
  }

  private async handleScreenEnded(gen: number): Promise<void> {
    if (!this.state?.sharing || gen !== this.screenGen) return
    const msg = 'o compartilhamento de tela foi encerrado pelo sistema'
    this.setScreenError('ended', msg)
    try { this.onCallNotice?.(msg) } catch {  }
    await this.stopScreenShare()
  }

  private async tuneScreenTrack(track: MediaStreamTrack): Promise<void> {
    setScreenContentHint(track, this.screenOptions.source)
    await applyScreenConstraints(track, this.screenOptions)
    try {
      const st = track.getSettings()
      this.screenLastSize = `${st.width ?? 0}x${st.height ?? 0}`
    } catch {  }
    await this.applyScreenSenderTuning()
  }

  private async applyScreenSenderTuning(): Promise<void> {
    for (const pc of this.pcs.values()) {
      try {
        const sender = this.findVideoSender(pc)
        if (!sender) continue
        await applySenderTuning(sender, this.screenOptions)
      } catch {  }
    }
  }

  private scheduleRetune(): void {
    try { if (this.retuneTimer) clearTimeout(this.retuneTimer) } catch {  }
    this.retuneTimer = setTimeout(() => {
      this.retuneTimer = null
      for (const pc of this.pcs.values()) void this.retuneSenders(pc).catch(() => {})
    }, 1500)
  }

  private retuneTimer: ReturnType<typeof setTimeout> | null = null

  private async retuneSenders(pc: RTCPeerConnection): Promise<void> {
    try {
      if (pc.signalingState === 'closed') return
      const sender = this.findVideoSender(pc)
      if (sender?.track) {
        if (this.state?.sharing) await applySenderTuning(sender, this.screenOptions)
        else await applyCameraTuning(sender, this.cameraQuality())
      }
      const audio = pc.getSenders().find((s) => s.track?.kind === 'audio') ?? null
      if (audio) await this.applyAudioBitrate(audio)
    } catch {  }
  }

  private cameraQuality(): '480p' | '720p' | '1080p' | '4K' {
    try { return getCallMediaPrefs().quality } catch { return this.quality }
  }

  // ── Entrada de mídia externa (participante que não é o dono) ────────────
  // Um processo externo (bot) não alcança os peers: o app cria uma track de
  // áudio própria e a liga na call. Para a UI é um participante a mais; para o
  // motor é só mais um fluxo de áudio. O app NÃO sabe de onde vem o som.

  private mediaExternaSenders = new Map<RTCPeerConnection, RTCRtpSender>()
  private mediaExternaStream: MediaStream | null = null
  private mediaExternaCtx: AudioContext | null = null
  private mediaExternaDestino: MediaStreamAudioDestinationNode | null = null
  private mediaExternaLigada = false

  private ensureMediaExterna(): { stream: MediaStream; ctx: AudioContext } | null {
    try {
      if (this.mediaExternaStream && this.mediaExternaCtx && this.mediaExternaCtx.state !== 'closed') {
        return { stream: this.mediaExternaStream, ctx: this.mediaExternaCtx }
      }
      const AC: any =
        typeof AudioContext !== 'undefined'
          ? AudioContext
          : (typeof window !== 'undefined' ? (window as any)?.webkitAudioContext : null)
      if (!AC) return null
      this.mediaExternaCtx = new AC()
      const ctx = this.mediaExternaCtx
      if (!ctx || ctx.state === 'closed') return null
      if (ctx.state === 'suspended') void ctx.resume().catch(() => {})
      this.mediaExternaDestino = ctx.createMediaStreamDestination()
      this.mediaExternaStream = this.mediaExternaDestino.stream
      return { stream: this.mediaExternaStream, ctx }
    } catch {
      return null
    }
  }

  /**
   * Liga/desliga a track de mídia externa em todos os peers e registra o
   * participante `fp` na call. Devolve `false` sem Web Audio.
   */
  async setBotMusicEnabled(on: boolean, nome = 'Bot', fp = 'bot'): Promise<boolean> {
    if (on === this.mediaExternaLigada) {
      if (on && this.state) {
        const ja = this.state.participants.some((p) => p.fp === fp)
        if (!ja && addVoiceParticipant(this.state.participants, fp)) {
          setParticipantNickname(this.state.participants, fp, nome)
          const p = this.state.participants.find((x) => x.fp === fp)
          if (p && this.mediaExternaStream) p.stream = this.mediaExternaStream
          this.onUpdate({ ...this.state })
        }
      }
      return this.mediaExternaLigada
    }

    const criado = on ? this.ensureMediaExterna() : null
    const track = criado?.stream.getAudioTracks()[0] ?? null
    if (on && (!track || !criado)) return false

    this.mediaExternaLigada = on
    const ofertas: string[] = []

    for (const [alvo, pc] of this.pcs) {
      try {
        if (pc.signalingState === 'closed') continue
        let sender = this.mediaExternaSenders.get(pc) ?? null
        if (on && track && criado) {
          if (!sender) {
            sender = pc.addTrack(track, criado.stream)
            this.mediaExternaSenders.set(pc, sender)
            ofertas.push(alvo)
          } else {
            await sender.replaceTrack(track)
            ofertas.push(alvo)
          }
        } else if (sender) {
          await sender.replaceTrack(null).catch(() => {})
          ofertas.push(alvo)
        }
      } catch {}
    }

    for (const alvo of ofertas) {
      const callId = this.state?.callId
      if (callId) await this.sendOffer(alvo, callId).catch(() => {})
    }

    if (this.state) {
      if (on) {
        if (addVoiceParticipant(this.state.participants, fp)) {
          setParticipantNickname(this.state.participants, fp, nome)
          const p = this.state.participants.find((x) => x.fp === fp)
          if (p && criado) p.stream = criado.stream
        }
      } else if (removeVoiceParticipant(this.state.participants, fp)) {
        void 0
      }
      this.onUpdate({ ...this.state })
    }
    return on
  }

  /** Contexto e destino da mídia externa (o bot conecta a fonte aqui). */
  botMusicSink(): { ctx: AudioContext | null; destination: MediaStreamAudioDestinationNode | null } {
    if (!this.mediaExternaLigada) return { ctx: null, destination: null }
    return { ctx: this.mediaExternaCtx, destination: this.mediaExternaDestino }
  }

  botMusicLive(): boolean {
    return this.mediaExternaLigada && !!this.mediaExternaStream
  }

  private async applyAudioBitrate(sender: RTCRtpSender): Promise<boolean> {
    try {
      const params = sender.getParameters()
      if (!params.encodings || params.encodings.length === 0) return false
      const enc = params.encodings[0] as RTCRtpEncodingParameters & { maxBitrate?: number }
      enc.maxBitrate = 64000
      enc.priority = 'high'
      await sender.setParameters(params)
      return true
    } catch { return false }
  }

  private async seedScreenPeers(stream: MediaStream, track: MediaStreamTrack, audioTracks: MediaStreamTrack[] = []): Promise<void> {
    const failures: string[] = []
    let peersSeeded = 0
    for (const [fp, pc] of this.pcs) {
      try {
        if (pc.signalingState === 'closed') continue
        const transceiver = this.findVideoTransceiver(pc)
        let needsOffer = false
        if (transceiver) {
          const anterior = transceiver.sender?.track?.id ?? null
          needsOffer = setCallVideoSending(transceiver, true)
          await transceiver.sender.replaceTrack(track)
          if (!needsOffer && anterior !== track.id) needsOffer = true
        } else {
          pc.addTrack(track, stream)
          needsOffer = true
        }
        for (const atrack of audioTracks) {
          try {
            if (pc.getSenders().some(x => x.track === atrack)) continue
            const reusable = this.screenAudioSenders.get(pc)
            if (reusable && pc.getSenders().includes(reusable)) {
              await reusable.replaceTrack(atrack)
              continue
            }
            const audioSender = pc.addTrack(atrack, stream)
            this.screenAudioSenders.set(pc, audioSender)
            needsOffer = true
          } catch {  }
        }
        if (needsOffer) {
          if (!this.state) throw new Error('chamada encerrada durante o compartilhamento')
          const saiu = await this.enviarOfferComRetry(fp, this.state.callId)
          if (!saiu) {
            this.marcarRenegociacaoPendente(fp)
            throw new Error('negociação ocupada; não foi possível enviar a nova track agora')
          }
        }
        peersSeeded++
      } catch (e) {
        failures.push(`${fp.slice(0, 6)}: ${String((e as Error)?.message ?? e)}`)
      }
    }
    if (failures.length) {
      const notice = `não foi possível negociar a tela com ${failures.join('; ')}`
      try { this.onCallNotice?.(notice) } catch {  }
      if (this.pcs.size > 0 && peersSeeded === 0) {
        throw new ScreenShareError('unknown', notice, true)
      }
    }
    await this.applyScreenSenderTuning()
    this.scheduleRetune()
  }

  private async collectScreenAudioTracks(stream: MediaStream): Promise<MediaStreamTrack[]> {
    const mode = this.screenOptions.audio
    const out: MediaStreamTrack[] = []
    if (mode === 'system' || mode === 'system+mic') {
      const atrack = stream.getAudioTracks()[0]
      if (!atrack) {
        this.noteScreenEvent('áudio do sistema indisponível nesta fonte — o vídeo continua normalmente')
      } else {
        out.push(atrack)
      }
    }
    if (mode === 'mic' || mode === 'system+mic') {
      const live = this.localStream?.getAudioTracks().find(t => t.readyState === 'live') ?? null
      if (!live) {
        const captured = await this.captureShareMicrophone()
        if (captured) {
          this.attachMissingLocalTracks()
        } else this.noteScreenEvent('microfone indisponível — compartilhando sem a sua voz')
      }
    }
    return out
  }

  private async captureShareMicrophone(): Promise<MediaStreamTrack | null> {
    let captured: MediaStream | null
    try {
      captured = await getLocalMedia({ audio: { ...AUDIO_CONSTRAINTS }, video: false })
    } catch { return null }
    const track = captured?.getAudioTracks()[0] ?? null
    if (!track) return null
    try { track.enabled = !this.state?.muted } catch {  }
    try {
      if (this.localStream) this.localStream.addTrack(track)
      else this.localStream = captured
    } catch {  }
    return track
  }

  private async clearScreenAudioSenders(): Promise<void> {
    for (const [pc, sender] of this.screenAudioSenders) {
      try {
        if (pc.signalingState !== 'closed' && pc.getSenders().includes(sender)) await sender.replaceTrack(null)
      } catch {  }
    }
    this.screenAudioSenders.clear()
  }

  async stopScreenShare(): Promise<void> {
    return this.enqueueScreenOp(() => this.stopScreenShareNow())
  }

  private async stopScreenShareNow(): Promise<void> {
    if (!this.state) return
    this.screenGen += 1
    if ((this.state as any)?.nativeMedia) {
      await this.toggleNativeVideo('screen')
      return
    }
    this.stopScreenStatsTimer()
    try { if (this.screenRecoveryTimer) clearTimeout(this.screenRecoveryTimer) } catch {  }
    this.screenRecoveryTimer = null
    await this.clearScreenAudioSenders()
    this.stopScreenStreamOnly()
    this.screenMonitor.detach()
    this.screenLastSize = ''
    this.screenMetrics = emptyScreenMetrics()
    this.state.sharing = false
    await this.restoreCameraAfterScreen()
    const cameraOn = !!this.localStream?.getVideoTracks().some(track => track.readyState === 'live' && track.enabled)
    this.broadcastScreenSignal(false, cameraOn)
    this.onUpdate({ ...this.state })
  }

  private stopScreenStreamOnly(): void {
    const tracks = this.screenStream?.getTracks() ?? []
    for (const t of tracks) {
      if (t.kind !== 'video') continue
      try { t.stop() } catch {  }
    }
    const micTrack = this.localStream?.getAudioTracks()[0] ?? null
    for (const t of tracks) {
      if (t.kind !== 'audio' || t === micTrack) continue
      try { t.stop() } catch {  }
    }
    this.screenStream = null
  }

  private async restoreCameraAfterScreen(): Promise<void> {
    const cam = this.localStream?.getVideoTracks().find(tr => tr.readyState === 'live') ?? null
    for (const [fp, pc] of this.pcs) {
      try {
        if (pc.signalingState === 'closed') continue
        const transceiver = this.findVideoTransceiver(pc)
        let needsOffer = false
        if (transceiver) {
          const anterior = transceiver.sender?.track?.id ?? null
          needsOffer = setCallVideoSending(transceiver, !!cam)
          await transceiver.sender.replaceTrack(cam)
          if (!needsOffer && (cam?.id ?? null) !== anterior) needsOffer = true
        } else if (cam && this.localStream) {
          pc.addTrack(cam, this.localStream)
          needsOffer = true
        }
        if (needsOffer && this.state) {
          const saiu = await this.enviarOfferComRetry(fp, this.state.callId)
          if (!saiu) this.marcarRenegociacaoPendente(fp)
        }
      } catch {  }
    }
  }

  async setScreenShareOptions(patch: Partial<ScreenShareOptions>): Promise<void> {
    const prev = this.screenOptions
    const next = normalizeOptions(patch, this.screenOptions)
    this.screenOptions = next
    if (patch.quality) this.screenQualityCeiling = ceilingOf(patch.quality)
    this.screenEnv = detectScreenEnvironment(getScreenShareBackend() === 'native')
    if (!this.state?.sharing) return
    const sourceChanged = next.source !== prev.source
    const audioChanged = next.audio !== prev.audio
    if (sourceChanged || audioChanged) {
      await this.enqueueScreenOp(() => this.recaptureScreen(next))
      return
    }
    const track = this.screenStream?.getVideoTracks()[0] ?? null
    if (track) {
      await applyScreenConstraints(track, next)
      setScreenContentHint(track, next.source)
    }
    await this.applyScreenSenderTuning()
    this.emitScreenDebug()
  }

  private async recaptureScreen(opts: ScreenShareOptions): Promise<void> {
    const gen = ++this.screenGen
    const wasSharing = !!this.state?.sharing
    try {
      const stream = await this.acquireScreenStream(opts)
      const track = stream.getVideoTracks()[0]
      if (!track) {
        try { stream.getTracks().forEach(t => { try { t.stop() } catch {  } }) } catch {  }
        throw new ScreenShareError('no-source', 'nenhuma trilha de vídeo na tela compartilhada', true)
      }
      if (gen !== this.screenGen || !this.state) {
        try { stream.getTracks().forEach(t => { try { t.stop() } catch {  } }) } catch {  }
        return
      }
      this.stopScreenStatsTimer()
      await this.clearScreenAudioSenders()
      this.stopScreenStreamOnly()
      this.screenMonitor.detach()
      this.screenStream = stream
      this.watchScreenTrack(track, gen)
      this.screenMonitor.attach(track)
      await this.tuneScreenTrack(track)
      const audioTracks = await this.collectScreenAudioTracks(stream)
      await this.seedScreenPeers(stream, track, audioTracks)
      if (gen !== this.screenGen) return
      this.startScreenStatsTimer()
      if (!wasSharing && this.state) {
        this.state.sharing = true
        this.broadcastScreenSignal(true)
      }
      this.screenError = null
      if (this.state) this.onUpdate({ ...this.state })
      void services.hideShareBar?.().catch(() => {})
    } catch (e) {
      const err = classifyScreenShareError(e)
      this.setScreenError(err.code, err.message)
      if (this.state && gen === this.screenGen) {
        this.stopScreenStatsTimer()
        try { await this.clearScreenAudioSenders() } catch {  }
        this.stopScreenStreamOnly()
        this.screenMonitor.detach()
        this.screenLastSize = ''
        this.state.sharing = false
        try { await this.restoreCameraAfterScreen() } catch {  }
        const cameraOn = !!this.localStream?.getVideoTracks().some(cam => cam.readyState === 'live' && cam.enabled)
        this.broadcastScreenSignal(false, cameraOn)
        this.onUpdate({ ...this.state })
      }
      throw err
    }
  }

  private scheduleScreenRecovery(reason: string): void {
    if (!this.state?.sharing) return
    if (this.screenRecoveryAttempts >= CallManager.SCREEN_MAX_RECOVERY) {
      this.noteScreenEvent(`recuperação automática desistiu após ${CallManager.SCREEN_MAX_RECOVERY} tentativas (${reason})`)
      return
    }
    this.screenRecoveryAttempts += 1
    this.noteScreenEvent(`recuperando a captura (${reason}) — tentativa ${this.screenRecoveryAttempts}/${CallManager.SCREEN_MAX_RECOVERY}`)
    try { if (this.screenRecoveryTimer) clearTimeout(this.screenRecoveryTimer) } catch {  }
    const delay = Math.min(8000, 800 * this.screenRecoveryAttempts)
    this.screenRecoveryTimer = setTimeout(() => {
      this.screenRecoveryTimer = null
      void this.recoverScreen(reason)
    }, delay)
  }

  private async recoverScreen(reason: string): Promise<void> {
    if (!this.state?.sharing) return
    try {
      await this.enqueueScreenOp(async () => {
        const track = this.screenStream?.getVideoTracks()[0] ?? null
        if (!track || track.readyState !== 'live') {
          await this.recaptureScreen(this.screenOptions)
          return
        }
        await applyScreenConstraints(track, this.screenOptions)
        await this.applyScreenSenderTuning()
        this.screenStats.reset()
        this.noteScreenEvent(`captura recuperada (${reason})`)
      })
    } catch {
      await this.enqueueScreenOp(() => this.recaptureScreen(this.screenOptions)).catch(() => {})
    }
  }

  private checkScreenGeometry(): void {
    const track = this.screenStream?.getVideoTracks()[0] ?? null
    if (!track) return
    let size: string
    try {
      const st = track.getSettings()
      size = `${st.width ?? 0}x${st.height ?? 0}`
    } catch { return }
    if (!size || size === '0x0') return
    if (this.screenLastSize && size !== this.screenLastSize) {
      this.scheduleScreenRecovery(`a captura mudou de ${this.screenLastSize} para ${size}`)
    }
    this.screenLastSize = size
  }

  private startScreenStatsTimer(): void {
    this.stopScreenStatsTimer()
    try {
      this.screenStatsTimer = setInterval(() => { void this.sampleScreenStats() }, 1000)
    } catch { this.screenStatsTimer = null }
    this.startShareBarWatch()
  }

  private startShareBarWatch(): void {
    if (!isWindowsRuntime()) return
    try {
      void services.shareBarWatch?.(true).catch(() => {  })
      void services.hideShareBar?.().catch(() => {  })
    } catch {  }
  }

  private stopShareBarWatch(): void {
    try { void services.shareBarWatch?.(false).catch(() => {  }) } catch {  }
  }

  private stopScreenStatsTimer(): void {
    try { if (this.screenStatsTimer) clearInterval(this.screenStatsTimer) } catch {  }
    this.screenStatsTimer = null
    this.stopShareBarWatch()
  }

  private async sampleScreenStats(): Promise<void> {
    if (!this.state?.sharing) return
    try {
      const capture = this.screenMonitor.sample()
      let stats: RTCStatsReport | null = null
      for (const pc of this.pcs.values()) {
        try {
          if (pc.connectionState === 'closed') continue
          stats = await pc.getStats()
          if (stats) break
        } catch {  }
      }
      const prevRtt = this.screenMetrics.rttMs
      this.screenMetrics = this.screenStats.read(stats, capture, prevRtt)
      this.checkScreenGeometry()
      this.adaptScreenQuality()
      this.emitScreenDebug()
      void this.ensureShareBarHidden()
    } catch {  }
  }

  private adaptScreenQuality(): void {
    if (this.screenTrackMuted) return
    if (this.screenOptions.quality === 'auto') {
      if (!isScreenSampleBad(this.screenMetrics)) return
      this.screenOptions = { ...this.screenOptions, quality: this.screenQualityCeiling }
    }
    const m = this.screenMetrics
    if (isScreenSampleBad(m)) {
      this.screenGoodSamples = 0
      this.screenBadSamples += 1
      if (this.screenBadSamples < 2) return
      this.screenBadSamples = 0
      const next = lowerScreenQuality(this.screenOptions.quality)
      if (next === this.screenOptions.quality) return
      this.screenOptions = { ...this.screenOptions, quality: next }
      const track = this.screenStream?.getVideoTracks()[0] ?? null
      if (track) void applyScreenConstraints(track, this.screenOptions)
      void this.applyScreenSenderTuning()
      this.noteScreenEvent(`qualidade da tela ajustada para ${next} (rede ruim)`)
      this.emitScreenDebug()
      return
    }
    this.screenBadSamples = 0
    if (this.screenRecoveryAttempts > 0) this.screenRecoveryAttempts = 0
    if (this.screenOptions.quality === this.screenQualityCeiling) return
    this.screenGoodSamples += 1
    if (this.screenGoodSamples < 15) return
    this.screenGoodSamples = 0
    const up = raiseScreenQuality(this.screenOptions.quality)
    if (up === this.screenOptions.quality) return
    if (compareQuality(up, this.screenQualityCeiling) > 0) return
    this.screenOptions = { ...this.screenOptions, quality: up }
    const track = this.screenStream?.getVideoTracks()[0] ?? null
    if (track) void applyScreenConstraints(track, this.screenOptions)
    void this.applyScreenSenderTuning()
    this.noteScreenEvent(`qualidade da tela voltou para ${up}`)
    this.emitScreenDebug()
  }

  private setScreenError(code: ScreenShareErrorCode, message: string): void {
    this.screenError = { code, message }
    this.emitScreenDebug()
  }

  private noteScreenEvent(_message: string): void {
    this.emitScreenDebug()
  }

  private emitScreenDebug(): void {
    try {
      this.onScreenDebug?.({
        ...this.screenMetrics,
        options: { ...this.screenOptions },
        env: this.screenEnv,
        error: this.screenError,
      })
    } catch {  }
  }

  getScreenShareOptions(): ScreenShareOptions {
    return { ...this.screenOptions }
  }

  getScreenShareEnvironment(): ScreenEnvironment {
    this.screenEnv = detectScreenEnvironment(getScreenShareBackend() === 'native')
    return this.screenEnv
  }

  getScreenShareMetrics(): ScreenShareMetrics & { options: ScreenShareOptions; env: ScreenEnvironment; error: { code: ScreenShareErrorCode; message: string } | null } {
    return { ...this.screenMetrics, options: { ...this.screenOptions }, env: this.screenEnv, error: this.screenError }
  }

  getScreenShareError(): { code: ScreenShareErrorCode; message: string } | null {
    return this.screenError
  }

  setScreenSource(src: 'monitor' | 'window'): void {
    this.screenSource = src === 'window' ? 'window' : 'monitor'
    const source = src === 'window' ? 'window' : 'screen'
    this.screenOptions = { ...this.screenOptions, source }
  }

  getScreenSource(): 'monitor' | 'window' {
    return this.screenSource
  }

  addParticipant(fp: string, nickname: string) {
    if (!this.state) return
    if (fp === this.myFp) return
    if (!this.state.participants.find(p => p.fp === fp)) {
      this.state.participants.push({ fp, nickname })
    }
    this.createPC(fp, this.state.callId, true).catch(() => {})
    for (const p of this.state.participants) {
      if (!p.fp || p.fp === this.myFp) continue
      const kind = p.fp === fp ? (this.state.kind ?? 'voice') : ''
      services.callAddParticipant(p.fp, this.state.callId, fp, kind).catch(() => {})
    }
    this.onUpdate({ ...this.state })
  }

  private announceSelfToRoom(callId: string) {
    const st = this.state
    if (!st || st.callId !== callId || !this.myFp) return
    // Reanunciar o estado de TELA junto com a malha: quem entrou depois (ou
    // perdeu o frame) precisa saber que o vídeo que vai chegar é tela.
    if (st.sharing) {
      try { this.broadcastScreenSignal(true, !!st.cameraOn) } catch {  }
    }
    const outros = st.participants
      .map(p => p.fp)
      .filter(fp => !!fp && fp !== this.myFp)
    if (outros.length === 0) return
    for (const porta of outros) {
      for (const fp of outros) {
        if (fp === porta) continue
        services.callAddParticipant(porta, callId, fp, '').catch(() => {})
      }
      if (!this.pcs.has(porta)) {
        void this.createPC(porta, callId, this.myFp > porta).catch(() => {  })
      }
    }
  }

  private isPolite(peerFp: string): boolean {
    return this.myFp > peerFp
  }

  private serializeDescription(pc: RTCPeerConnection, desc: { type: string; sdp?: string }): string {
    const fxStreamId = this.fxDestination?.stream.id ?? ''
    const fxTrackId = this.fxDestination?.stream.getAudioTracks()[0]?.id ?? ''
    if (this.relayActive || !fxStreamId || !this.fxSenders.has(pc) || !desc.sdp?.includes(fxStreamId)) {
      return JSON.stringify(desc)
    }
    this.fxSignaled.add(pc)
    return JSON.stringify({ ...desc, fxStreamId, ...(fxTrackId ? { fxTrackId } : {}) })
  }

  private attachLocalStreamToPC(pc: RTCPeerConnection) {
    try {
      const streams: MediaStream[] = []
      if (this.localStream) streams.push(this.localStream)
      if (this.screenStream && this.screenStream !== this.localStream) streams.push(this.screenStream)
      for (const s of streams) {
        for (const t of s.getTracks()) {
          try {
            if (t.kind === 'video' && s === this.localStream && this.screenStream && this.state?.sharing) continue
            if (t.kind === 'audio' && s === this.localStream) {
              const voiceSender = this.voiceAudioSenders.get(pc) ?? null
              if (voiceSender) {
                if (voiceSender.track !== t) void voiceSender.replaceTrack(t).catch(() => {  })
                continue
              }
              const existingVoice = pc.getSenders().find(x => x.track === t)
              if (existingVoice) {
                this.voiceAudioSenders.set(pc, existingVoice)
                continue
              }
            }
            const already = pc.getSenders().some(x => x.track === t)
            if (already) {
              if (t.kind === 'audio' && s === this.screenStream) {
                const sender = pc.getSenders().find(x => x.track === t)
                if (sender) this.screenAudioSenders.set(pc, sender)
              }
              continue
            }
            if (t.kind === 'video') {
              const tr = this.findVideoTransceiver(pc)
              if (tr && !tr.sender.track) {
                try { setCallVideoSending(tr, true) } catch {  }
                tr.sender.replaceTrack(t).catch(() => {  })
                continue
              }
            }
            const added = pc.addTrack(t, s)
            if (t.kind === 'audio' && s === this.localStream) this.voiceAudioSenders.set(pc, added)
            if (t.kind === 'audio' && s === this.screenStream) this.screenAudioSenders.set(pc, added)
          } catch {  }
        }
      }
    } catch {  }
    this.ensureMlines(pc)
    this.mixSoundboardIntoPeers()
  }

  private ensureMlines(pc: RTCPeerConnection) {
    try {
      const kinds = new Set<string>()
      for (const t of pc.getTransceivers()) {
        const k = t.receiver?.track?.kind ?? t.sender?.track?.kind
        if (k) kinds.add(k)
      }
      for (const s of pc.getSenders()) {
        if (s.track?.kind) kinds.add(s.track.kind)
      }
      if (!kinds.has('audio')) pc.addTransceiver('audio', { direction: 'recvonly' })
      if (!kinds.has('video')) pc.addTransceiver('video', { direction: 'recvonly' })
    } catch {  }
  }

  private attachMissingLocalTracks(): string[] {
    const changed: string[] = []
    for (const [fp, pc] of this.pcs) {
      try {
        const antes = new Set(pc.getSenders().map((s) => s.track).filter(Boolean))
        this.attachLocalStreamToPC(pc)
        const ganhou = pc.getSenders().some((s) => s.track && !antes.has(s.track))
        if (ganhou) changed.push(fp)
      } catch {  }
    }
    return changed
  }

  private async ensureMediaOnAllPCs(): Promise<void> {
    const changed = this.attachMissingLocalTracks()
    for (const fp of changed) {
      const pc = this.pcs.get(fp)
      if (pc && pc.remoteDescription && pc.signalingState === 'stable') await this.renegotiate(fp, pc)
    }
  }

  private wirePC(pc: RTCPeerConnection, fp: string, callId: string) {
    logIceState(pc, fp, callId)
    pc.ontrack = (e) => {
      try {
        if (this.pcs.get(fp) !== pc) return
        const st = (e.streams && e.streams[0]) ?? (e.track ? new MediaStream([(e.track as MediaStreamTrack)]) : null)
        if (!st) return
        // Stream sem nenhuma trilha viva não é mídia: é resíduo de negociação.
        const temViva = (st.getTracks?.() ?? []).some((t) => t.readyState === 'live')
        if (!temViva) return
        for (const track of st.getVideoTracks()) {
          const sync = () => {
            const current = this.state
            const participant = current?.participants.find(p => p.fp === fp)
            if (!current || !participant) return
            const active = track.readyState === 'live' && track.enabled && !track.muted
            if (applyRemoteVideoActivity(participant, track.id, active)) {
              this.onUpdate({ ...current })
            }
          }
          track.addEventListener('ended', sync)
          track.addEventListener('mute', sync)
          track.addEventListener('unmute', sync)
        }
        const ehFx = this.remoteFxStreamIds.get(fp) === st.id
          || (!!e.track && this.remoteFxTrackIds.get(fp) === e.track.id)
        if (ehFx) {
          if (st.getVideoTracks().length > 0) return
          let participant = this.state?.participants.find(p => p.fp === fp)
          if (!participant) {
            this.markJoined(fp)
            participant = this.state?.participants.find(p => p.fp === fp)
          }
          if (participant) {
            participant.fxStream = st
            if (this.state) this.onUpdate({ ...this.state })
          }
          return
        }
        if (this.state) {
          this.markJoined(fp)
          attachRemoteTrack(this.state, (s) => this.onUpdate(s), fp, st)
        }
      } catch {  }
      try {
        const st2 = this.state
        if (st2 && st2.callId === callId) {
          this.promoteFromPairEvidence(callId)
        }
      } catch {  }
    }
    pc.onicecandidate = (e) => {
      if (!e.candidate) {
        this.finishLocalIce(fp, pc, callId)
        return
      }
      this.sendLocalIce(fp, callId, e.candidate, pc)
    }
    try {
      pc.addEventListener('iceconnectionstatechange', () => {
        try {
          if (pc.iceConnectionState === 'failed') void this.tryIceRestart(fp, pc, callId)
          if (pc.iceConnectionState === 'connected' || pc.iceConnectionState === 'completed') {
            try {
              const st = this.state
              if (st && st.callId === callId) this.promoteFromPairEvidence(callId)
            } catch {  }
          }
        } catch {  }
      })
    } catch {  }
    try {
      pc.addEventListener('connectionstatechange', () => {
        try {
          const cs = (pc as any).connectionState
          if (cs === 'connected') {
            const st = this.state
            if (st && st.callId === callId) this.promoteFromPairEvidence(callId)
          } else if (cs === 'failed') {
            void this.tryIceRestart(fp, pc, callId)
          }
        } catch {  }
      })
    } catch {  }
  }

  private sendLocalIce(fp: string, callId: string, cand: RTCIceCandidate, pc: RTCPeerConnection) {
    try {
      if (this.state?.callId !== callId || this.pcs.get(fp) !== pc) return
      const list = this.localIce.get(fp) ?? []
      list.push(cand)
      this.localIce.set(fp, list)
      void services.callIce(fp, callId, JSON.stringify(cand), cand.sdpMid ?? '0').catch(() => {})
    } catch {  }
  }

  /**
   * Reenvia os candidatos locais do ufrag atual: `call_ice` é best-effort e um
   * frame perdido deixava o outro lado sem rota até o ICE restart.
   */
  private replayLocalIce(fp: string, pc: RTCPeerConnection, callId: string) {
    try {
      if (this.state?.callId !== callId || this.pcs.get(fp) !== pc) return
      const sdp = pc.localDescription?.sdp ?? ''
      const ufrag = /a=ice-ufrag:(\S+)/.exec(sdp)?.[1] ?? ''
      if (!ufrag) return
      for (const cand of this.localIce.get(fp) ?? []) {
        const linha = typeof cand.candidate === 'string' ? cand.candidate : ''
        const dono = typeof cand.usernameFragment === 'string' ? cand.usernameFragment : ''
        if (dono && dono !== ufrag) continue
        if (!dono && !linha.includes(`ufrag ${ufrag}`)) continue
        void services.callIce(fp, callId, JSON.stringify(cand), cand.sdpMid ?? '0').catch(() => {})
      }
    } catch {  }
  }

  private finishLocalIce(fp: string, pc: RTCPeerConnection, callId: string) {
    try {
      if (this.state?.callId !== callId || this.pcs.get(fp) !== pc) return
      void services.callIce(fp, callId, '', '0').catch(() => {})
    } catch {  }
  }

  private startNativeVoiceMonitor(callId: string) {
    this.stopNativeVoiceMonitor()
    this.nativeVoiceSince = -1
    this.startNativeVideoMonitor(callId)
    const t = setInterval(() => {
      const st = this.state
      if (!st || st.callId !== callId) { this.stopNativeVoiceMonitor(); return }
      if (this.nativeVoiceSince < 0) this.nativeVoiceSince = Date.now()
      const waited = this.nativeVoiceSince > 0 ? Date.now() - this.nativeVoiceSince : 0
      void services.voiceMediaStats(callId).then((s) => {
        if (!this.state || this.state.callId !== callId) return
        if (!s) {
          if (waited > CallManager.NATIVE_VOICE_TIMEOUT_MS) {
            this.nativeVoiceSince = -1
            this.setFailureCause(
              `sem rota de midia nativa em ${Math.round(CallManager.NATIVE_VOICE_TIMEOUT_MS / 1000)}s — a oferta nao virou sessao (SDP recusado ou offer perdida)`,
            )
            this.onCallNotice?.('sem rota de midia nativa — a chamada nao conseguiu negociar')
            this.applyPhase('reconnect-timeout')
            this.leave()
          }
          return
        }
        try { this.lastNativeStats = s } catch {  }
        if (nativeRoute !== s.route) { nativeRoute = s.route; this.onUpdate({ ...this.state }) }
        try {
          const vs = (s as any).video_state as string | null | undefined
          const vsrc = (s as any).video_source as string | null | undefined
          const verr = (s as any).video_error as string | null | undefined
          const cur = this.state
          if (cur && vs) {
            if (vs === 'live') {
              if (vsrc === 'camera' && !cur.cameraOn) { cur.cameraOn = true; this.onUpdate({ ...cur }) }
              if (vsrc === 'screen' && !cur.sharing) {
                cur.sharing = true
                this.broadcastScreenSignal(true)
                this.onUpdate({ ...cur })
              }
            } else if (vs === 'failed') {
              if (verr) { this.onCallNotice?.(verr); this.setFailureCause(verr) }
              if (vsrc === 'camera') { cur.cameraOn = false; this.onUpdate({ ...cur }) }
              if (vsrc === 'screen' && cur.sharing) {
                cur.sharing = false
                this.broadcastScreenSignal(false)
                this.onUpdate({ ...cur })
              }
            } else if (vs === 'off') {
              if (vsrc === 'camera' && cur.cameraOn) { cur.cameraOn = false; this.onUpdate({ ...cur }) }
              if (vsrc === 'screen' && cur.sharing) {
                cur.sharing = false
                this.broadcastScreenSignal(false)
                this.onUpdate({ ...cur })
              }
            }
          }
        } catch {  }
        if (s.state === 'connected' || (s.peers_connected ?? 0) > 0) {
          this.nativeVoiceSince = -1
          this.applyPhase('media-connected')
        } else if (this.nativeCallIsDead(s, waited)) {
          this.nativeVoiceSince = -1
          this.setFailureCause(
            s.state === 'failed'
              ? `rota de mídia nativa perdida (${s.route}; pacotes in=${s.packets_in} out=${s.packets_out} plc=${s.plc_frames})`
              : `sem rota de mídia nativa em ${Math.round(CallManager.NATIVE_VOICE_TIMEOUT_MS / 1000)}s (${s.route}) — CGNAT/NAT simétrico provável`,
          )
          this.onCallNotice?.(
            s.state === 'failed'
              ? `rota de mídia perdida (${s.route})`
              : `sem rota de mídia em ${Math.round(CallManager.NATIVE_VOICE_TIMEOUT_MS / 1000)}s (${s.route}) — sua rede ou a da outra pessoa está atrás de CGNAT`,
          )
          this.applyPhase('reconnect-timeout')
          this.leave()
        } else if (s.state === 'failed' || s.state === 'connecting' || s.state === 'reconnecting') {
          this.setFailureCause(
            `um participante sem rota de mídia (${s.route}; ${s.peers_connected ?? '?'}/${s.peers_total ?? '?'} conectados)`,
          )
        }
      }).catch(() => {  })
    }, 700)
    this.nativeVoiceTimer = t
  }

  private stopNativeVoiceMonitor() {
    if (this.nativeVoiceTimer) { clearInterval(this.nativeVoiceTimer); this.nativeVoiceTimer = null }
    this.stopNativeVideoMonitor()
  }

  private nativeCallIsDead(
    s: { state?: string | null; peers_connected?: number | null; peers_total?: number | null },
    waited: number,
  ): boolean {
    const connected = typeof s.peers_connected === 'number' ? s.peers_connected : null
    if (connected !== null && connected > 0) return false
    if (s.state === 'failed') return true
    return waited > CallManager.NATIVE_VOICE_TIMEOUT_MS
  }

  private async tryIceRestart(fp: string, pc: RTCPeerConnection, callId: string, force = false) {
    try {
      if (this.pcs.get(fp) !== pc) return
      const semRota = pc.iceConnectionState === 'failed'
        || pc.iceConnectionState === 'disconnected'
        || pc.connectionState === 'failed'
        || pc.connectionState === 'disconnected'
      if (!force && !semRota) return
      if (pc.connectionState === 'closed' || pc.iceConnectionState === 'closed') return
      if (this.iceRestartTimers.has(fp)) return
      const n = this.iceRestarts.get(fp) ?? 0
      const wait = nextIceRestartDelay(n)
      if (wait === null) return
      this.iceRestarts.set(fp, n + 1)
      const t = setTimeout(() => {
        this.iceRestartTimers.delete(fp)
        void this.doIceRestart(fp, callId, force, pc).catch(() => {})
      }, wait)
      this.iceRestartTimers.set(fp, t)
    } catch {  }
  }

  private restartIceAll(callId: string, forceAll = false) {
    for (const [fp, pc] of this.pcs) {
      try {
        if (!forceAll) {
          const s = pc.iceConnectionState
          if (s === 'connected' || s === 'completed') continue
        }
      } catch {  }
      try { void this.tryIceRestart(fp, pc, callId, true) } catch {  }
    }
  }

  /**
   * Troca de rede (Wi-Fi ↔ dados, troca de SSID, cabo): a rota ICE antiga morre
   * mas o `iceConnectionState` demora a virar `failed`, então o app ficava
   * "conectado" mudo. Aqui todo PC é renegociado de imediato.
   */
  private onNetworkChanged(motivo: string) {
    const st = this.state
    if (!st || !isCallPhaseActive(st.phase)) return
    const agora = Date.now()
    if (agora - this.ultimaTrocaDeRede < 4000) return
    this.ultimaTrocaDeRede = agora
    try { this.onCallNotice?.(`rede mudou (${motivo}) — refazendo a rota da chamada`) } catch {  }
    this.setFailureCause(null)
    this.clearIceRestartTimers()
    this.iceRestarts.clear()
    this.restartIceAll(st.callId, true)
    if (this.state) this.onUpdate({ ...this.state })
  }

  private async doIceRestart(
    fp: string,
    callId: string,
    force = false,
    expected?: RTCPeerConnection,
  ) {
    const pc = this.pcs.get(fp)
    if (!pc || (expected && pc !== expected)) return
    if (pc.connectionState === 'closed' || pc.iceConnectionState === 'closed') return
    if (!force && pc.iceConnectionState !== 'failed' && pc.iceConnectionState !== 'disconnected') return
    if (this.state?.callId !== callId) return
    this.localIce.delete(fp)
    await this.sendOffer(fp, callId, { iceRestart: true })
  }

  private async renegotiate(fp: string, pc: RTCPeerConnection): Promise<boolean> {
    try {
      if (!this.state || this.pcs.get(fp) !== pc) return false
      const callId = this.state.callId
      return await this.sendOffer(fp, callId)
    } catch { return false }
  }

  private async waitForStable(pc: RTCPeerConnection, budgetMs = 3000): Promise<boolean> {
    const limite = Date.now() + budgetMs
    while (pc.signalingState !== 'stable' && pc.signalingState !== 'closed' && Date.now() < limite) {
      await new Promise((r) => setTimeout(r, 120))
    }
    return pc.signalingState === 'stable'
  }

  private async sendOffer(fp: string, callId: string, opts?: { iceRestart?: boolean }): Promise<boolean> {
    const anterior = this.offerQueue.get(fp) ?? Promise.resolve()
    const tarefa = anterior
      .catch(() => {  })
      .then(async () => {
        const pc = this.pcs.get(fp)
        if (!pc || pc.signalingState === 'closed') return false
        if (this.state && this.state.callId !== callId) return false
        if (!(await this.waitForStable(pc, 12_000))) return false
        const offer = await applyOfferInStable(pc, opts)
        if (!offer) return false
        if ((this.state && this.state.callId !== callId) || this.pcs.get(fp) !== pc) return false
        await services.callOffer(fp, callId, this.serializeDescription(pc, offer))
        this.replayLocalIce(fp, pc, callId)
        await this.flushPendingAnswer(fp, pc, callId)
        return true
      })
    this.offerQueue.set(fp, tarefa)
    try {
      return await tarefa
    } finally {
      if (this.offerQueue.get(fp) === tarefa) this.offerQueue.delete(fp)
    }
  }

  private async createPC(fp: string, callId: string, initiator: boolean) {
    if (!supportsCalls()) throw new Error(getCallsUnavailableMessage())
    try { this.iceServersUsed = getIceServers() } catch { this.iceServersUsed = null }
    const anterior = this.pcs.get(fp)
    if (anterior) {
      const cs = anterior.connectionState
      if (cs === 'connected' || cs === 'connecting' || cs === 'new') {
        return
      }
      try { anterior.close() } catch {  }
      this.voiceAudioSenders.delete(anterior)
      this.fxSenders.delete(anterior)
      this.remoteFxStreamIds.delete(fp)
      this.remoteFxTrackIds.delete(fp)
      const participant = this.state?.participants.find(p => p.fp === fp)
      if (participant) participant.fxStream = undefined
    }
    const pc = newPeerConnection()
    this.pcs.set(fp, pc)
    this.wirePC(pc, fp, callId)
    this.attachLocalStreamToPC(pc)
    if (initiator) {
      try {
        await this.sendOffer(fp, callId)
      } catch (e) {
        try { pc.close() } catch {  }
        if (this.pcs.get(fp) === pc) this.pcs.delete(fp)
        console.debug('[call] offer inicial falhou, PC descartado:', String((e as any)?.message ?? e))
        throw e
      }
    }
  }

  /** Pares com negociação pendente. `resend` reenvia a offer já criada (glare);
   *  `new` cria outra (a anterior se perdeu). Sem esta fila, a única forma de
   *  refazer a negociação era o usuário mexer de novo no botão. */
  private renegociacaoPendente = new Map<string, { since: number; mode: 'resend' | 'new'; tentativas: number }>()

  private static readonly MAX_RENEGOCIACOES = 6

  private marcarRenegociacaoPendente(fp: string, mode: 'resend' | 'new' = 'new'): void {
    const atual = this.renegociacaoPendente.get(fp)
    if (atual && atual.tentativas >= CallManager.MAX_RENEGOCIACOES) return
    if (!atual) {
      this.renegociacaoPendente.set(fp, { since: Date.now(), mode, tentativas: 0 })
    } else if (atual.mode === 'new' && mode === 'resend') {
      this.renegociacaoPendente.set(fp, { ...atual, mode, since: Date.now() })
    }
    if (this.renegociacaoTimer) return
    try {
      this.renegociacaoTimer = setTimeout(() => {
        this.renegociacaoTimer = null
        const st = this.state
        if (!st || !isCallPhaseActive(st.phase)) return
        void this.repairMidiaDivergente(st).catch(() => {  })
      }, 2_500)
    } catch { this.renegociacaoTimer = null }
  }

  private renegociacaoTimer: ReturnType<typeof setTimeout> | null = null

  private stopRenegociacaoRetry(): void {
    try { if (this.renegociacaoTimer) clearTimeout(this.renegociacaoTimer) } catch {  }
    this.renegociacaoTimer = null
    this.renegociacaoPendente.clear()
  }

  private async repairMidiaDivergente(st: CallState): Promise<void> {
    if (this.renegociacaoPendente.size === 0) return
    for (const [fp, pend] of [...this.renegociacaoPendente]) {
      try {
        const pc = this.pcs.get(fp)
        if (!pc || pc.signalingState === 'closed') {
          this.renegociacaoPendente.delete(fp)
          continue
        }
        if (Date.now() - pend.since < 2_000) continue

        if (pc.signalingState === 'have-local-offer') {
          if (pend.mode !== 'resend') {
            this.renegociacaoPendente.delete(fp)
            continue
          }
          const local = pc.localDescription
          if (!local?.sdp) {
            this.renegociacaoPendente.delete(fp)
            continue
          }
          await services.callOffer(fp, st.callId, this.serializeDescription(pc, { type: 'offer', sdp: local.sdp })).catch(() => {})
          const feitas = pend.tentativas + 1
          if (feitas >= CallManager.MAX_RENEGOCIACOES) this.renegociacaoPendente.delete(fp)
          else this.renegociacaoPendente.set(fp, { since: Date.now(), mode: 'new', tentativas: feitas })
          continue
        }

        if (pc.signalingState !== 'stable' || !pc.remoteDescription) continue
        if (pc.connectionState === 'failed' || pc.connectionState === 'closed' || pc.connectionState === 'disconnected') continue

        const temMidia = pc.getSenders().some((s) => s.track && s.track.readyState === 'live')
          || !!st.cameraOn || !!st.sharing
        if (!temMidia) {
          this.renegociacaoPendente.delete(fp)
          continue
        }
        if (await this.enviarOfferComRetry(fp, st.callId)) {
          this.renegociacaoPendente.delete(fp)
        } else {
          const feitas = pend.tentativas + 1
          if (feitas >= CallManager.MAX_RENEGOCIACOES) this.renegociacaoPendente.delete(fp)
          else this.renegociacaoPendente.set(fp, { since: Date.now(), mode: 'new', tentativas: feitas })
        }
      } catch {  }
    }
  }

  private async repairHalfOpenPairs(): Promise<void> {
    const st = this.state
    if (!st || !isCallPhaseActive(st.phase) || !this.myFp) return
    await this.repairMidiaDivergente(st)
    for (const p of st.participants) {
      const fp = p.fp
      if (!fp || fp === this.myFp) continue
      const pc = this.pcs.get(fp)
      const cs = pc?.connectionState
      if (cs === 'connected') {
        this.soloWaitSince.delete(fp)
        continue
      }
      if (pc && (cs === 'disconnected' || pc.iceConnectionState === 'disconnected')) {
        void this.tryIceRestart(fp, pc, st.callId, true)
        continue
      }
      if (!(this.myFp > fp) && !pc) {
        const desde = this.soloWaitSince.get(fp) ?? 0
        if (desde === 0) { this.soloWaitSince.set(fp, Date.now()); continue }
        if (!shouldInitiatePair({ myFp: this.myFp, peerFp: fp, hasPair: false, waitingSinceMs: desde, nowMs: Date.now() })) continue
      }
      if (pc && cs === 'failed') {
        try {
          const saiu = await this.sendOffer(fp, st.callId, { iceRestart: true })
          if (saiu) {
            this.setFailureCause(`reparando rota com ${fp.slice(0, 8)}…`)
            continue
          }
        } catch {  }
      }
      if (!pc || cs === 'failed' || cs === 'closed' || !cs) {
        this.soloWaitSince.delete(fp)
        this.restorePeerMedia(fp, st.callId)
        continue
      }
      const esperando = cs === 'new' || cs === 'connecting'
      if (esperando) {
        const desde = this.pairStuckSince.get(fp) ?? 0
        if (desde === 0) {
          this.pairStuckSince.set(fp, Date.now())
        } else if (Date.now() - desde > 25_000) {
          this.pairStuckSince.delete(fp)
          this.setFailureCause(`par com ${fp.slice(0, 8)} sem rota há 25s — refazendo a negociação`)
          try { pc.close() } catch {  }
          this.pcs.delete(fp)
          this.localIce.delete(fp)
          this.pendingIce.delete(fp)
          this.lastRemoteOffer.delete(fp)
          this.iceRestarts.delete(fp)
          this.restorePeerMedia(fp, st.callId)
        }
      } else {
        this.pairStuckSince.delete(fp)
      }
    }
  }

  private restorePeerMedia(fp: string, callId: string): void {
    void this.createPC(fp, callId, true)
      .then(async () => {
        const stream = this.screenStream
        const track = stream?.getVideoTracks()[0] ?? null
        if (!this.state?.sharing || !track || !stream) return
        const pc = this.pcs.get(fp)
        if (!pc || pc.signalingState === 'closed') return
        const tr = this.findVideoTransceiver(pc)
        if (!tr) return
        const precisaOffer = setCallVideoSending(tr, true)
        await tr.sender.replaceTrack(track)
        if (precisaOffer && this.state) await this.sendOffer(fp, this.state.callId).catch(() => false)
      })
      .catch(() => {  })
  }

  private outrosParticipantes(st: { participants?: { fp?: string }[] }): number {
    return (st.participants ?? []).filter((p) => !!p.fp && p.fp !== this.myFp).length
  }

  /** Sala persistente (canal/grupo): sozinho não é falha de conexão. */
  isCallCollective(): boolean {
    try { return !!this.state && this.isCollectiveCall(this.state) } catch { return false }
  }

  private isCollectiveCall(st: { callId: string; participants?: { fp: string }[]; invited?: { fp: string }[] }): boolean {
    return isCollectiveRoom({
      callId: st.callId,
      participants: (st.participants ?? []).map((p) => p.fp),
      invited: (st.invited ?? []).map((i) => i.fp),
      group: this.callIsGroup,
    })
  }

  private markJoined(fp: string) {
    try {
      if (!this.state || !fp || fp === this.myFp) return
      this.rememberCallPeer(fp)
      // Prova de par vivo também tira o chamador de "Discando…".
      this.state.accepted = true
      if (this.state.phase === 'outgoing') this.applyPhase('signal')
      const st = this.state
      if (!st) return
      const eraConvidado = this.dropInvite(fp)
      if (st.participants.find((p: any) => p.fp === fp)) {
        if (eraConvidado) this.onUpdate({ ...st })
        return
      }
      st.participants.push({ fp, nickname: fp.slice(0, 6) })
      this.syncCollabSession()
      this.requestCollabSync()
      this.onUpdate({ ...st })
    } catch {  }
  }

  private dropInvite(fp: string): boolean {
    const st = this.state
    if (!st || !Array.isArray(st.invited)) return false
    const antes = st.invited.length
    st.invited = st.invited.filter((i) => i.fp !== fp)
    return st.invited.length !== antes
  }

  /** Reenvia a answer local quando a offer remota repete (answer perdida). */
  private async reenviarAnswerLocal(
    fp: string,
    callId: string,
    pc: RTCPeerConnection,
    offerSdp: string,
  ): Promise<void> {
    try {
      if (this.pcs.get(fp) !== pc || pc.signalingState !== 'stable') return
      if (this.state?.callId !== callId) return
      const local = pc.localDescription
      if (!local?.sdp || local.type !== 'answer') return
      const remote = pc.remoteDescription
      // `offerSdp` chega do fio como JSON (`{"type":"offer","sdp":...}`) e o
      // remoteDescription é SDP puro: comparar os dois crus nunca casava e a
      // answer nunca era reenviada.
      if (!remote?.sdp || remote.sdp !== offerSdp) return
      await services.callAnswer(fp, callId, this.serializeDescription(pc, { type: 'answer', sdp: local.sdp })).catch(() => {})
    } catch {  }
  }

  private async handleOffer(fromFp: string, callId: string, sdpStr: string) {
    if (!fromFp || fromFp === this.myFp) return
    if (this.endedCalls.has(callId)) return
    const offer = parseWireSdp(sdpStr, 'offer')
    if (!offer) return
    if (!this.state || this.state.callId !== callId) {
      const me = this.getIdentity()
      if (!me) return
      if (!this.myFp) this.myFp = me.fingerprint
      if (nativeVoiceAvailable !== true) {
        this.pendingOffers.set(fromFp, { callId, sdp: sdpStr })
      }
      return
    }
    if (!this.acceptedCalls.has(callId)) {
      if (nativeVoiceAvailable !== true) {
        this.pendingOffers.set(fromFp, { callId, sdp: sdpStr })
        console.debug(`[call] offer de ${fromFp.slice(0, 8)} retida até o aceite (ring em andamento)`)
      }
      return
    }
    this.markJoined(fromFp)

    let pc = this.pcs.get(fromFp)
    if (pc && (pc.connectionState === 'closed' || pc.iceConnectionState === 'failed' || pc.iceConnectionState === 'closed')) {
      try { pc.close() } catch {  }
      this.pcs.delete(fromFp)
      this.localIce.delete(fromFp)
      this.pendingIce.delete(fromFp)
      pc = undefined
    }
    if (!pc) {
      if (!supportsCalls()) { console.debug('[call] oferta ignorada: WebRTC indisponível neste aparelho'); return }
      try {
        pc = newPeerConnection()
      } catch (e) {
        console.warn(`[call] RTCPeerConnection indisponível para offer de ${fromFp.slice(0, 8)}: ${(e as Error)?.message ?? e}`)
        return
      }
      this.pcs.set(fromFp, pc)
      this.wirePC(pc, fromFp, callId)
      this.attachLocalStreamToPC(pc)
    }

    if (pc.signalingState === 'stable' && this.lastRemoteOffer.get(fromFp) === sdpStr) {
      void this.reenviarAnswerLocal(fromFp, callId, pc, offer.sdp)
      return
    }

    const anterior = this.offerQueue.get(fromFp) ?? Promise.resolve()
    const tarefa = anterior
      .catch(() => {})
      .then(() => this.handleOfferSerialized(fromFp, callId, sdpStr, pc, offer))
    this.offerQueue.set(fromFp, tarefa)
    try {
      await tarefa
    } finally {
      if (this.offerQueue.get(fromFp) === tarefa) this.offerQueue.delete(fromFp)
    }
  }

  private async handleOfferSerialized(
    fromFp: string,
    callId: string,
    sdpStr: string,
    pc: RTCPeerConnection,
    offer: WireSdp,
  ): Promise<void> {
    if (this.pcs.get(fromFp) !== pc) return
    const polite = this.isPolite(fromFp)
    if (pc.signalingState === 'have-local-offer') {
      if (!polite) {
        console.debug(`[call] GLARE ${callId}: impolite ignora offer de ${fromFp.slice(0, 8)}`)
        this.marcarRenegociacaoPendente(fromFp, 'resend')
        return
      }
      try {
        await pc.setLocalDescription({ type: 'rollback' } as RTCSessionDescriptionInit)
        const stateAfter = pc.signalingState as string
        if (stateAfter !== 'stable') {
          console.warn(`[call] GLARE ${callId}: rollback não estabilizou PC com ${fromFp.slice(0, 8)} (estado: ${stateAfter})`)
          this.marcarRenegociacaoPendente(fromFp, 'resend')
          return
        }
      } catch (e) {
        console.warn(`[call] GLARE ${callId}: rollback falhou para ${fromFp.slice(0, 8)}: ${(e as Error)?.message ?? e}`)
        this.marcarRenegociacaoPendente(fromFp, 'resend')
        return
      }
    }
    const previousFx = this.remoteFxStreamIds.get(fromFp)
    const previousFxTrack = this.remoteFxTrackIds.get(fromFp)
    if (offer.fxStreamId) this.remoteFxStreamIds.set(fromFp, offer.fxStreamId)
    else this.remoteFxStreamIds.delete(fromFp)
    if (offer.fxTrackId) this.remoteFxTrackIds.set(fromFp, offer.fxTrackId)
    else this.remoteFxTrackIds.delete(fromFp)
    try {
      await pc.setRemoteDescription(offer)
      if (this.state?.callId !== callId || this.pcs.get(fromFp) !== pc) return
      if (pc.signalingState !== 'have-remote-offer') return
      this.lastRemoteOffer.set(fromFp, sdpStr)
      await this.flushPendingIce(fromFp, pc, callId)
      const answer = await createTunedAnswer(pc)
      if (pc.signalingState !== 'have-remote-offer') return
      await pc.setLocalDescription(answer)
      if (this.state?.callId !== callId || this.pcs.get(fromFp) !== pc) return
      await services.callAnswer(fromFp, callId, this.serializeDescription(pc, answer))
      this.renegociacaoPendente.delete(fromFp)
    } catch (e) {
      if (previousFx) this.remoteFxStreamIds.set(fromFp, previousFx)
      else this.remoteFxStreamIds.delete(fromFp)
      if (previousFxTrack) this.remoteFxTrackIds.set(fromFp, previousFxTrack)
      else this.remoteFxTrackIds.delete(fromFp)
      console.warn(`[call] falha ao responder offer de ${fromFp.slice(0, 8)}: ${(e as Error)?.message ?? e}`)
    }
  }

  private async handleAnswer(fromFp: string, callId: string, sdpStr: string) {
    if (!fromFp || fromFp === this.myFp) return
    // Sem state/PC ainda, a answer fica guardada para o createPC aplicar.
    if (this.state && this.state.callId !== callId) return
    const pc = this.pcs.get(fromFp)
    if (!pc) {
      this.pendingAnswers.set(fromFp, { callId, sdp: sdpStr })
      return
    }
    const ans = parseWireSdp(sdpStr, 'answer')
    if (!ans) return
    const previousFx = this.remoteFxStreamIds.get(fromFp)
    const previousFxTrack = this.remoteFxTrackIds.get(fromFp)
    try {
      if (pc.signalingState !== 'have-local-offer') {
        if (pc.signalingState === 'stable') {
          // Duplicata de answer já aplicada é inofensiva; answer para offer
          // antiga/revertida não pode ser guardada e aplicada numa offer nova.
          if (pc.remoteDescription?.type === 'answer' && pc.remoteDescription.sdp === ans.sdp) {
            this.pendingAnswers.delete(fromFp)
          }
          return
        }
        this.marcarRenegociacaoPendente(fromFp)
        return
      }
      if (ans.fxStreamId) this.remoteFxStreamIds.set(fromFp, ans.fxStreamId)
      else this.remoteFxStreamIds.delete(fromFp)
      if (ans.fxTrackId) this.remoteFxTrackIds.set(fromFp, ans.fxTrackId)
      else this.remoteFxTrackIds.delete(fromFp)
      await pc.setRemoteDescription(ans as RTCSessionDescriptionInit)
      if (this.state?.callId !== callId || this.pcs.get(fromFp) !== pc) return
      this.markJoined(fromFp)
      this.pendingAnswers.delete(fromFp)
      this.renegociacaoPendente.delete(fromFp)
      await this.flushPendingIce(fromFp, pc, callId)
    } catch (e) {
      if (previousFx) this.remoteFxStreamIds.set(fromFp, previousFx)
      else this.remoteFxStreamIds.delete(fromFp)
      if (previousFxTrack) this.remoteFxTrackIds.set(fromFp, previousFxTrack)
      else this.remoteFxTrackIds.delete(fromFp)
      console.warn(`[call] falha ao aplicar answer de ${fromFp.slice(0, 8)}: ${(e as Error)?.message ?? e}`)
      this.marcarRenegociacaoPendente(fromFp, 'resend')
    }
  }

  /** Answers que chegaram antes do PC (ou da offer local) estarem prontos. */
  private pendingAnswers = new Map<string, { callId: string; sdp: string }>()

  private async flushPendingAnswer(fp: string, pc: RTCPeerConnection, callId: string): Promise<void> {
    const pend = this.pendingAnswers.get(fp)
    if (!pend || pend.callId !== callId) return
    if (pc.signalingState !== 'have-local-offer') return
    this.pendingAnswers.delete(fp)
    const ans = parseWireSdp(pend.sdp, 'answer')
    if (!ans) return
    const previousFx = this.remoteFxStreamIds.get(fp)
    const previousFxTrack = this.remoteFxTrackIds.get(fp)
    try {
      if (ans.fxStreamId) this.remoteFxStreamIds.set(fp, ans.fxStreamId)
      else this.remoteFxStreamIds.delete(fp)
      if (ans.fxTrackId) this.remoteFxTrackIds.set(fp, ans.fxTrackId)
      else this.remoteFxTrackIds.delete(fp)
      await pc.setRemoteDescription(ans as RTCSessionDescriptionInit)
      if (this.state?.callId !== callId || this.pcs.get(fp) !== pc) return
      this.markJoined(fp)
      this.renegociacaoPendente.delete(fp)
      await this.flushPendingIce(fp, pc, callId)
    } catch (e) {
      if (previousFx) this.remoteFxStreamIds.set(fp, previousFx)
      else this.remoteFxStreamIds.delete(fp)
      if (previousFxTrack) this.remoteFxTrackIds.set(fp, previousFxTrack)
      else this.remoteFxTrackIds.delete(fp)
      console.warn(`[call] falha ao aplicar answer retida de ${fp.slice(0, 8)}: ${(e as Error)?.message ?? e}`)
      this.marcarRenegociacaoPendente(fp, 'resend')
    }
  }

  private async handleIce(fromFp: string, callId: string, candidateStr: string, mid: string) {
    if (!fromFp || fromFp === this.myFp || this.endedCalls.has(callId)) return
    if (this.state && this.state.callId !== callId) return
    if (mid === COLLAB_MID) {
      this.handleCollabWire(fromFp, callId, candidateStr)
      return
    }
    try {
      if ((mid === RELAY_MID || (typeof candidateStr === 'string' && candidateStr.indexOf('audio-chunk') >= 0)) && typeof candidateStr === 'string') {
        try {
          const parsed = JSON.parse(candidateStr)
          if (isRelayChunkPayload(parsed)) {
            this.handleRelayChunk(fromFp, callId, candidateStr)
            return
          }
        } catch {  }
        if (mid === RELAY_MID) {
          try { this.handleRelayChunk(fromFp, callId, candidateStr) } catch {  }
          return
        }
      }
    } catch {  }
    if (this.state && this.acceptedCalls.has(callId)) this.markJoined(fromFp)
    const pc = this.pcs.get(fromFp)
    const cand = parseWireCandidate(candidateStr, mid)
    if (!cand) return
    if (!pc || !pc.remoteDescription) {
      let byCall = this.pendingIce.get(fromFp)
      if (!byCall) {
        byCall = new Map()
        this.pendingIce.set(fromFp, byCall)
      }
      let q = byCall.get(callId)
      if (!q) {
        q = []
        byCall.set(callId, q)
        while (byCall.size > 4) {
          const oldest = byCall.keys().next().value
          if (!oldest) break
          byCall.delete(oldest)
        }
      }
      if (q.length >= 256) q.shift()
      q.push(cand)
      return
    }
      if (this.state?.callId !== callId || this.pcs.get(fromFp) !== pc) return
    try {
      await pc.addIceCandidate(cand)
    } catch (e) {
      console.debug(
        `[call] candidato ICE recusado (${cand.sdpMid ?? cand.sdpMLineIndex ?? '?'}): ${(e as Error)?.message ?? e}`,
      )
    }
    // ICE chegando é prova de que o outro lado já tem a offer: tira de discando.
    this.promoteFromPairEvidence(callId)
  }

  private collabParticipants(): string[] {
    const out: string[] = []
    const push = (fp: unknown) => {
      if (typeof fp !== 'string' || !fp || fp.length > 64 || out.includes(fp)) return
      out.push(fp)
    }
    push(this.myFp)
    for (const p of this.state?.participants ?? []) push(p.fp)
    return out
  }

  /** Cria/atualiza a sessão colaborativa da chamada atual; nunca fora dela. */
  private syncCollabSession() {
    try {
      const st = this.state
      if (!st || !this.myFp || !isCallPhaseActive(st.phase)) {
        if (this.collab) {
          this.collab = null
          this.notifyCollab()
        }
        return
      }
      const participantes = this.collabParticipants()
      if (!this.collab || this.collab.callId !== st.callId) {
        this.collab = new CallCollabSession({
          callId: st.callId,
          myFp: this.myFp,
          participants: participantes,
        })
        this.lastCollabSyncAt = 0
        this.notifyCollab()
        return
      }
      if (this.collab.rosterChanged(participantes)) this.notifyCollab()
    } catch {  }
  }

  private resetCollab() {
    if (!this.collab) return
    this.collab = null
    this.lastCollabSyncAt = 0
    this.notifyCollab()
  }

  getCollabView(): CollabView | null {
    return this.collab?.view() ?? null
  }

  subscribeCollab(cb: (v: CollabView | null) => void): () => void {
    this.collabListeners.add(cb)
    try { cb(this.getCollabView()) } catch {  }
    return () => { this.collabListeners.delete(cb) }
  }

  private notifyCollab() {
    const view = this.getCollabView()
    for (const cb of [...this.collabListeners]) {
      try { cb(view) } catch {  }
    }
  }

  collabCreate(type: CollabObjectType, payload?: CollabPayload): CollabApplyResult {
    const r = this.collab?.localAdd(type, payload)
    return this.depoisDeCollab(r)
  }

  collabUpdate(objectId: string, payload: CollabPayload): CollabApplyResult {
    const r = this.collab?.localUpdate(objectId, payload)
    return this.depoisDeCollab(r)
  }

  collabMove(objectId: string, x: number, y: number): CollabApplyResult {
    const r = this.collab?.localMove(objectId, x, y)
    return this.depoisDeCollab(r)
  }

  collabDelete(objectId: string): CollabApplyResult {
    const r = this.collab?.localDelete(objectId)
    return this.depoisDeCollab(r)
  }

  collabSetRole(fp: string, role: CollabRole): CollabApplyResult {
    const ok = this.collab?.localSetRole(fp, role) === true
    if (!ok) return { ok: false, applied: false, reason: 'somente o dono pode mudar papéis' }
    this.broadcastCollabRaw(encodeCollabRole(fp, role))
    this.notifyCollab()
    return { ok: true, applied: true }
  }

  private depoisDeCollab(r: CollabLocalResult | undefined): CollabApplyResult {
    if (!r) return { ok: false, applied: false, reason: 'sem chamada ativa' }
    if (!r.ok || !r.op) return { ok: r.ok, applied: r.applied, ...(r.reason ? { reason: r.reason } : {}) }
    this.broadcastCollabRaw(encodeCollabOp(r.op))
    this.notifyCollab()
    return { ok: true, applied: true }
  }

  private sendCollabRaw(targetFp: string, raw: string) {
    const callId = this.state?.callId
    if (!callId || !targetFp || targetFp === this.myFp) return
    try { services.callIce(targetFp, callId, raw, COLLAB_MID).catch(() => {  }) } catch {  }
  }

  private broadcastCollabRaw(raw: string) {
    const st = this.state
    if (!st) return
    const targets = new Set<string>()
    for (const p of st.participants) if (p.fp && p.fp !== this.myFp) targets.add(p.fp)
    for (const fp of this.pcs.keys()) if (fp !== this.myFp) targets.add(fp)
    for (const fp of targets) this.sendCollabRaw(fp, raw)
  }

  private requestCollabSync() {
    if (!this.collab || !this.state) return
    const agora = Date.now()
    if (agora - this.lastCollabSyncAt < 3_000) return
    this.lastCollabSyncAt = agora
    this.broadcastCollabRaw(encodeCollabRequest(0))
  }

  private sendCollabAuthored(targetFp: string, have: number) {
    const ops = this.collab?.authoredSince(have) ?? []
    for (let i = 0; i < ops.length; i += 40) {
      const lote = ops.slice(i, i + Math.min(40, COLLAB_MAX_OPS_PER_MESSAGE))
      this.sendCollabRaw(targetFp, encodeCollabOps(lote))
    }
  }

  private handleCollabWire(fromFp: string, callId: string, raw: string) {
    try {
      const st = this.state
      if (!st || st.callId !== callId || !fromFp || fromFp === this.myFp) return
      if (!st.participants.some((p) => p.fp === fromFp)) {
        // Sinalização autenticada da própria chamada também prova presença,
        // igual ao ICE normal; sem isso um novato ficaria fora do quadro.
        this.markJoined(fromFp)
      }
      this.syncCollabSession()
      const wire = decodeCollabWire(raw)
      const sess = this.collab
      if (!wire || !sess) return
      if (wire.k === 'request') {
        this.sendCollabAuthored(fromFp, wire.have)
        return
      }
      let mudou = false
      if (wire.k === 'op') {
        mudou = sess.remoteOp(wire.op, fromFp).applied
      } else if (wire.k === 'ops') {
        for (const r of sess.remoteOps(wire.ops, fromFp)) if (r.applied) mudou = true
      } else if (wire.k === 'role') {
        mudou = sess.remoteRole(fromFp, wire.fp, wire.role)
      }
      if (mudou) this.notifyCollab()
    } catch {  }
  }

  private async flushPendingIce(fp: string, pc: RTCPeerConnection, callId: string) {
    const byCall = this.pendingIce.get(fp)
    const q = byCall?.get(callId)
    if (!q || q.length === 0) return
    byCall?.delete(callId)
    if (byCall?.size === 0) this.pendingIce.delete(fp)
    for (const cand of q) {
      if (this.state?.callId !== callId || this.pcs.get(fp) !== pc) return
      try { await pc.addIceCandidate(cand) } catch {  }
    }
    this.promoteFromPairEvidence(callId)
  }

  private startCallForeground() {
    if (!isAndroidRuntime()) return
    try {
      void import('@tauri-apps/api/core').then(({ invoke }) => {
        void services.notificationPermission().then((state) => {
          if (state === 'prompt') void services.notificationRequestPermission().catch(() => {})
        }).catch(() => {})
        invoke('plugin:callfg|start').catch((e) => {
          this.onCallNotice?.(
            'não consegui manter a chamada em segundo plano — o microfone pode ser cortado ao minimizar',
          )
          void e
        })
      }).catch(() => {  })
    } catch {  }
  }

  private stopCallForeground() {
    if (!isAndroidRuntime()) return
    try {
      void import('@tauri-apps/api/core').then(({ invoke }) => {
        invoke('plugin:callfg|stop').catch(() => {  })
      }).catch(() => {  })
    } catch {  }
  }

  private publishRoom() {
    const st = this.state
    if (!st || !st.convId) return
    if (st.callId.startsWith('voice-')) return
    try {
      this.roomConvId = st.convId
      const participantes = st.participants.map((p) => p.fp).filter(Boolean)
      void services
        .callRoomPublish(st.callId, st.convId, st.kind, participantes)
        .catch(() => {  })
      if (!this.roomTimer) {
        this.roomTimer = setInterval(() => { try { this.publishRoom() } catch {  } }, 15_000)
      }
    } catch {  }
  }

  private closeRoom() {
    if (this.roomTimer) {
      try { clearInterval(this.roomTimer) } catch {  }
      this.roomTimer = null
    }
    const convId = this.roomConvId ?? this.state?.convId
    this.roomConvId = null
    if (!convId) return
    try {
      void services.callRoomLeave(convId).catch(() => {  })
    } catch {  }
  }

  getRoomConvId(): string | null {
    return this.roomConvId
  }

  async enterRoom(convId: string, kind: 'voice' | 'video' = 'voice', fps: string[] = []): Promise<CallState> {
    const me = this.getIdentity()
    if (!me) throw new Error('sem identidade')
    await this.releaseStaleState()
    if (this.state && isCallPhaseActive(this.state.phase)) {
      throw new Error('já existe uma chamada em andamento — encerre a atual antes de entrar')
    }
    if (this.state) {
      try { await this.forceReset() } catch {  }
    }
    await detectNativeVoice(true)
    if (!supportsCalls()) throw new Error(getCallsUnavailableMessage())
    let [callId, alvos] = await services.callRoomJoin(convId, kind)
    if (!alvos.length) {
      // O anúncio pode ter chegado depois do último sync: revalidar antes de
      // dizer "ninguém na sala" evita o botão verde morrer em "entrando…".
      try { await new Promise<void>((ok) => setTimeout(ok, 350)) } catch {  }
      ;[callId, alvos] = await services.callRoomJoin(convId, kind)
    }
    if (!alvos.length) throw new Error('a chamada encerrou — ninguém mais está na sala')
    try { void services.groupPairNow?.(convId)?.catch(() => {  }) } catch {  }
    this.endedCalls.delete(callId)
    this.myFp = me.fingerprint
    this.quality = getStoredQuality()
    this.qualityNotice = null
    this.badWindows = 0
    this.lastFailureCause = null
    try { this.lastStats.clear() } catch {  }
    try { this.lastNativeStats = null } catch {  }
    this.prevLost.clear()
    this.resetCallLiveness()
    this.resetRelayForNewCall()
    this.acceptedCalls.add(callId)
    this.roomConvId = convId

    if (nativeVoiceAvailable === true) {
      this.localStream = null
      this.screenStream = null
      this.state = {
        callId,
        kind,
        convId,
        phase: 'connecting',
        startedAt: Date.now(),
        startAt: Date.now(),
        quality: this.quality,
        muted: false,
        deafened: false,
        cameraOn: false,
        screenOn: false,
        sharing: false,
        participants: [
          { fp: me.fingerprint, nickname: me.nickname, muted: false },
          ...alvos.map((fp) => ({ fp, nickname: fp.slice(0, 6), muted: false })),
        ],
        nativeMedia: true,
        accepted: true,
      } as unknown as CallState
      this.startNativeVoiceMonitor(callId)
      this.announceSelfToRoom(callId)
      this.startMeshRepair(callId)
      this.publishRoom()
      this.onUpdate({ ...this.state })
      this.startCallForeground()
      return this.state
    }

    if (!this.localStream) {
      try {
        this.localStream = kind === 'video'
          ? await getLocalMedia({ audio: true, video: { ...CAMERA_CONSTRAINTS } })
          : await getLocalMedia({ audio: true })
      } catch { this.localStream = null }
    }
    this.state = {
      callId,
      kind,
      convId,
      phase: 'connecting',
      muted: false,
      deafened: false,
      cameraOn: this.hasLiveCamera(),
      sharing: false,
      participants: [
        { fp: me.fingerprint, nickname: me.nickname, stream: this.localStream ?? undefined },
        ...alvos.map((fp) => ({ fp, nickname: fp.slice(0, 6) })),
      ],
      startAt: Date.now(),
      quality: this.quality,
      qualityNotice: null,
      relayActive: false,
      relayManual: false,
      relayReason: null,
      accepted: true,
    }
    this.startConnectWatchdog()
    this.startQualityMonitor()
    this.ensureRelayTransport()
    try { this.ensureSoundboardSink() } catch {  }
    for (const fp of new Set([...alvos, ...fps.filter((f) => f && f !== me.fingerprint)])) {
      await this.createPC(fp, callId, me.fingerprint > fp).catch(() => {  })
    }
    try {
      for (const fp of [...this.pendingOffers.keys()]) {
        const pend = this.pendingOffers.get(fp)
        if (!pend || pend.callId !== callId) continue
        this.pendingOffers.delete(fp)
        await this.handleOffer(fp, pend.callId, pend.sdp).catch(() => {  })
        if (!this.state?.participants.some((p) => p.fp === fp)) {
          this.state?.participants.push({ fp, nickname: fp.slice(0, 6) })
        }
      }
    } catch {  }
    this.announceSelfToRoom(callId)
    this.publishRoom()
    this.startMeshRepair(callId)
    this.onUpdate({ ...this.state })
    this.startCallForeground()
    return this.state
  }

  private cleanup(expectedCallId?: string) {
    if (expectedCallId && this.state?.callId !== expectedCallId) return
    this.stopRingRetry()
    this.stopCallForeground()
    this.stopRosterReconcile()
    try {
      const st = this.state
      if ((st as any)?.nativeMedia) {
        for (const p of st?.participants ?? []) {
          if (p.fp && p.fp !== this.myFp) {
            try { if (st) void services.voiceVideoStop(st.callId, p.fp) } catch {  }
          }
        }
      }
    } catch {  }
    this.stopQualityMonitor()
    this.stopReconnectWatchdog()
    this.stopConnectWatchdog()
    this.stopOutgoingWatchdog()
    this.stopIncomingWatchdog()
    this.stopNativeVoiceMonitor()
    this.stopPendingVoiceRemovals()
    this.callPeers.clear()
    this.clearIceRestartTimers()
    this.resetCallLiveness()
    try { this.lastStats.clear() } catch {  }
    try { this.lastNativeStats = null } catch {  }
    this.clearRelayFallbackTimer()
    try { this.stopRelayFull() } catch {  }
    try { this.stopSoundboard() } catch {  }
    this.resetCollab()
    this.badWindows = 0
    this.prevLost.clear()
    this.pendingIce.clear()
    this.localIce.clear()
    this.pendingOffers.clear()
    this.pendingAnswers.clear()
    this.pendingRingings.clear()
    this.pendingVoiceJoins.clear()
    this.pendingVoiceStates.clear()
    this.offerQueue.clear()
    this.acceptedCalls.clear()
    this.lastRemoteOffer.clear()
    this.iceReports.clear()
    this.iceRestarts.clear()
    this.pairStuckSince.clear()
    this.soloWaitSince.clear()
    this.qualityNotice = null
    this.renegociacaoPendente.clear()
    this.stopRenegociacaoRetry()
    this.pcs.forEach(pc => { try { pc.close() } catch {  } })
    this.pcs.clear()
    this.voiceAudioSenders.clear()
    this.fxSenders.clear()
    this.remoteFxStreamIds.clear()
    this.remoteFxTrackIds.clear()
    this.localStream?.getTracks().forEach(t => { try { t.stop() } catch {  } })
    this.resetScreenRuntime()
    this.localStream = null
    this.closeRoom()
    if (this.state) {
      if (!this.state.callId.startsWith('voice-')) {
        this.endedCalls.add(this.state.callId)
        if (this.endedCalls.size > 64) {
          const maisAntigo = this.endedCalls.values().next().value
          if (maisAntigo) this.endedCalls.delete(maisAntigo)
        }
      }
    }
    this.state = null
    this.accepting.clear()
    this.cameraBusy = false
    nativeRoute = null
    this.onUpdate(null as any)
  }
}

void detectNativeVoice()

export const callManager = new CallManager(() => {
  if (cachedCallIdentity) return cachedCallIdentity
  try {
    const raw = (typeof sessionStorage !== 'undefined' ? sessionStorage.getItem('distorrent:identity') : null)
      ?? localStorage.getItem('distorrent:identity') ?? localStorage.getItem('identity') ?? ''
    if (!raw) return null
    const j = JSON.parse(raw)
    return { fingerprint: j.fingerprint ?? 'local', nickname: j.nickname ?? 'você' }
  } catch { return null }
})

let cachedCallIdentity: { fingerprint: string; nickname: string } | null = null
export function setCallIdentity(id: { fingerprint: string; nickname: string } | null) {
  cachedCallIdentity = id
  void detectNativeVoice(true)
}
