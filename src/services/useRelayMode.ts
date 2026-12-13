import { useEffect, useSyncExternalStore } from 'react'
import { getRelayModeSnapshot, subscribeRelayMode, type RelayModeSnapshot } from './relayMode'
import { refreshRelayMode } from './relayModeService'

/** Estado reativo do modo de relay, igual no desktop e no celular. */
export function useRelayMode(): RelayModeSnapshot {
  const snapshot = useSyncExternalStore(subscribeRelayMode, getRelayModeSnapshot)
  useEffect(() => {
    void refreshRelayMode()
  }, [])
  return snapshot
}
