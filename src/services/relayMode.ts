import type { RelayMode, RelayModeInfo } from './models'

const RELAY_MODE_KEY = 'distorrent:relay_mode'
const listeners = new Set<() => void>()

export interface RelayModeSnapshot extends RelayModeInfo {
  loaded: boolean
}

function localMode(): RelayMode {
  try {
    return typeof localStorage !== 'undefined' && localStorage.getItem(RELAY_MODE_KEY) === 'direct'
      ? 'direct'
      : 'auto'
  } catch {
    return 'auto'
  }
}

const initialMode = localMode()
let snapshot: RelayModeSnapshot = {
  mode: initialMode,
  effective_mode: initialMode === 'direct' ? 'direct' : 'auto',
  relay_enabled: initialMode === 'auto',
  reason: null,
  loaded: false,
}

export function getRelayModeSnapshot(): RelayModeSnapshot {
  return snapshot
}

export function subscribeRelayMode(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function applyRelayModeInfo(info: RelayModeInfo, loaded = true): void {
  snapshot = { ...info, loaded }
  try {
    if (typeof localStorage !== 'undefined') localStorage.setItem(RELAY_MODE_KEY, info.mode)
  } catch {
    // localStorage indisponível: o estado em memória continua valendo.
  }
  for (const listener of listeners) {
    try {
      listener()
    } catch {
      // Um assinante com erro não pode derrubar os demais.
    }
  }
}

/** Somente direto = relay desligado de fato; anonymity usa relay pelo proxy. */
export function isDirectOnlyState(info: Pick<RelayModeInfo, 'mode' | 'effective_mode'> & { loaded?: boolean }): boolean {
  if (info.effective_mode === 'direct') return true
  return info.loaded === false && info.mode === 'direct'
}

export function isDirectOnlyMode(): boolean {
  return isDirectOnlyState(snapshot)
}

function isTurnServer(server: RTCIceServer): boolean {
  const urls = server.urls
  const all = Array.isArray(urls) ? urls.join(' ') : String(urls ?? '')
  return /(^|\s)turns?:/i.test(all)
}

export function filterRelayIceServers<T extends RTCIceServer>(servers: T[]): T[] {
  if (!isDirectOnlyMode()) return servers
  return servers.filter((server) => !isTurnServer(server))
}
