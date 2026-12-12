export interface WireSdp {
  type: 'offer' | 'answer'
  sdp: string
  fxStreamId?: string
  fxTrackId?: string
}

export function parseWireSdp(raw: unknown, want: 'offer' | 'answer'): WireSdp | null {
  if (typeof raw !== 'string' || !raw) return null
  const t = raw.trimStart()
  if (t.startsWith('{')) {
    try {
      const j = JSON.parse(t)
      if (j && typeof j === 'object' && j.type === want && typeof j.sdp === 'string' && j.sdp) {
        const sdp = j.sdp
        if (!isValidSdp(sdp)) return null
        const fxStreamId = typeof j.fxStreamId === 'string' && j.fxStreamId.length > 0 && j.fxStreamId.length <= 256
          ? j.fxStreamId
          : undefined
        const fxTrackId = typeof j.fxTrackId === 'string' && j.fxTrackId.length > 0 && j.fxTrackId.length <= 256
          ? j.fxTrackId
          : undefined
        return {
          type: want,
          sdp,
          ...(fxStreamId ? { fxStreamId } : {}),
          ...(fxTrackId ? { fxTrackId } : {}),
        }
      }
      return null
    } catch {
      return null
    }
  }
  if (t.startsWith('v=0')) {
    if (!isValidSdp(raw)) return null
    return { type: want, sdp: raw }
  }
  return null
}

/**
 * Guarda só o tamanho. Quem valida SDP é a pilha WebRTC (`setRemoteDescription`
 * devolve erro claro para SDP inválido); exigir `m=` aqui recusava SDP legítimo
 * antes de chegar nela e quebrava a interop com a camada nativa.
 */
function isValidSdp(sdp: string): boolean {
  if (!sdp || sdp.length < 10 || sdp.length > 65536) return false
  if (!sdp.startsWith('v=0')) return false
  return true
}

export function parseWireCandidate(raw: unknown, mid?: string): RTCIceCandidateInit | null {
  if (typeof raw !== 'string') return null
  const t = raw.trimStart()
  if (t.startsWith('{')) {
    try {
      const j = JSON.parse(t)
      if (j && typeof j === 'object' && typeof j.candidate === 'string') {
        const out = j as RTCIceCandidateInit
        if (!out.sdpMid && !(typeof out.sdpMLineIndex === 'number')) {
          if (mid) out.sdpMid = mid
        }
        return out
      }
      return null
    } catch {
      return null
    }
  }
  if (t.startsWith('candidate:') || t === '') {
    const numeric = mid !== undefined && /^\d+$/.test(mid)
    return {
      candidate: raw,
      ...(numeric ? { sdpMLineIndex: Number(mid) } : { sdpMLineIndex: 0, ...(mid ? { sdpMid: mid } : {}) }),
    }
  }
  return null
}
