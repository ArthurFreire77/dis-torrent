import { services } from './index'
import { applyRelayModeInfo, getRelayModeSnapshot } from './relayMode'
import type { RelayMode } from './models'

/** Carrega a preferência do motor; sem resposta, assume o espelho local. */
let refreshing: Promise<void> | null = null

async function doRefreshRelayMode(): Promise<void> {
  try {
    applyRelayModeInfo(await services.relayModeGet())
  } catch {
    const cur = getRelayModeSnapshot()
    applyRelayModeInfo({
      mode: cur.mode,
      effective_mode: cur.effective_mode,
      relay_enabled: cur.relay_enabled,
      reason: cur.reason,
    })
  }
}

export function refreshRelayMode(): Promise<void> {
  if (!refreshing) {
    refreshing = doRefreshRelayMode().finally(() => {
      refreshing = null
    })
  }
  return refreshing
}

export async function setRelayModePreference(mode: RelayMode): Promise<void> {
  applyRelayModeInfo(await services.relayModeSet(mode))
}
