export interface RelayFallbackInput {
  relayActive: boolean
  relaySupported: boolean
  phase: string
  relayManual: boolean
}

// Relay só é ligado pelo comando explícito do usuário; ICE ruim dispara reparo P2P.
export function shouldFallbackToRelay(_input: RelayFallbackInput): boolean {
  return false
}

export function shouldDropRelayAfterIceRecovered(input: {
  relayActive: boolean
  relayManual: boolean
}): boolean {
  return input.relayActive && !input.relayManual
}

export function relayCoversVideo(): boolean {
  return false
}
