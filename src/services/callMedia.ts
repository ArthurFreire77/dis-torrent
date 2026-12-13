export type CallVideoDirection = 'sendrecv' | 'sendonly' | 'recvonly' | 'inactive' | 'stopped'

interface AudioTrackMute {
  enabled: boolean
}

interface AudioStreamMute {
  getAudioTracks(): AudioTrackMute[]
}

export function applyMuteToAudioStreams(
  streams: Array<AudioStreamMute | null | undefined>,
  muted: boolean,
): void {
  const seen = new Set<AudioStreamMute>()
  for (const stream of streams) {
    if (!stream || seen.has(stream)) continue
    seen.add(stream)
    try {
      for (const track of stream.getAudioTracks()) track.enabled = !muted
    } catch {  }
  }
}

export interface CallVideoTransceiver {
  direction: CallVideoDirection
}

export function setCallVideoSending(
  transceiver: CallVideoTransceiver,
  sending: boolean,
): boolean {
  const next: CallVideoDirection = sending
    ? (transceiver.direction === 'recvonly' || transceiver.direction === 'inactive'
      ? 'sendrecv'
      : transceiver.direction)
    : (transceiver.direction === 'sendrecv'
      ? 'recvonly'
      : transceiver.direction === 'sendonly'
        ? 'inactive'
        : transceiver.direction)

  if (next === transceiver.direction) return false
  transceiver.direction = next
  return true
}

export interface CallVideoTransceiverLike {
  mid?: string | null
  direction: CallVideoDirection
  sender?: { track?: { kind?: string } | null } | null
  receiver?: { track?: { kind?: string } | null } | null
}

/**
 * A m-line de vídeo já negociada vence a transceiver órfã (`mid` nulo).
 * Escolher a órfã criava uma m-line extra e a câmera saía numa trilha que o
 * outro lado não lia.
 */
export function pickCallVideoTransceiver<T extends CallVideoTransceiverLike>(
  transceivers: readonly T[],
): T | null {
  const videos = transceivers.filter((item) => {
    const kind = item.sender?.track?.kind ?? item.receiver?.track?.kind
    return kind === 'video'
  })
  if (videos.length === 0) return null
  const anexada = (item: T): boolean => item.mid != null
  return videos.find((item) => anexada(item) && item.sender?.track?.kind === 'video')
    ?? videos.find(anexada)
    ?? videos[0]
}

export interface RemoteVideoFlagTarget {
  stream?: { getVideoTracks?: () => Array<{ id?: string }> } | null
  screenStream?: { getVideoTracks?: () => Array<{ id?: string }> } | null
  cameraOn?: boolean
  sharing?: boolean
}

function streamContemTrack(
  stream: RemoteVideoFlagTarget['stream'],
  trackId: string,
): boolean {
  try {
    return !!stream?.getVideoTracks?.().some((track) => track.id === trackId)
  } catch {
    return false
  }
}

/**
 * O `ontrack` pode chegar num stream que depois é mesclado em outro objeto.
 * Marcar pela pertinência da track mantém `cameraOn`/`sharing` corretos mesmo
 * quando `participant.stream` já não é o stream do evento.
 */
export function applyRemoteVideoActivity(
  target: RemoteVideoFlagTarget,
  trackId: string,
  active: boolean,
): boolean {
  if (!trackId) return false
  let changed = false
  if (streamContemTrack(target.stream, trackId) && target.cameraOn !== active) {
    target.cameraOn = active
    changed = true
  }
  if (streamContemTrack(target.screenStream, trackId) && target.sharing !== active) {
    target.sharing = active
    changed = true
  }
  return changed
}

export interface OfferSession {
  readonly signalingState: string
  createOffer(options?: { iceRestart?: boolean }): Promise<{ type: string; sdp?: string }>
  setLocalDescription(desc: any): Promise<void>
}

export async function applyOfferInStable<T extends { type: string; sdp?: string }>(
  pc: OfferSession,
  opts?: { iceRestart?: boolean; tuneSdp?: (sdp: string) => string },
): Promise<T | null> {
  const sig = (): string => String(pc.signalingState ?? '')
  if (sig() !== 'stable') return null
  const offer = (await pc.createOffer(
    opts?.iceRestart ? { iceRestart: true } : undefined,
  )) as T
  if (sig() !== 'stable') return null
  if (opts?.tuneSdp) offer.sdp = opts.tuneSdp(offer.sdp ?? '')
  await pc.setLocalDescription(offer)
  return offer
}
