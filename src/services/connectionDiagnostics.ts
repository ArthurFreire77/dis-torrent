import type { NetDiag, NetworkState, PeerView, RelayLegStatus, RelayModeInfo } from './models'
import { maskCandidateAddress } from './callConnectivity.ts'

/** Resumo estrutural de uma conexão de mídia; evita importar o callManager aqui. */
export interface CallIceSummary {
  fp: string
  connectionState?: string
  iceConnectionState?: string
  iceGatheringState?: string
  localCandidateTypes?: string
  remoteCandidateTypes?: string
  localCandidateCount?: number
  remoteCandidateCount?: number
  pairStates?: string
  selectedPair?: string | null
  selectedPairAddress?: string | null
  routeHint?: string | null
  iceConfig?: string | null
}

export const stateLabel: Record<NetworkState, string> = {
  CONNECTED: 'CONECTADO',
  CONNECTING: 'CONECTANDO',
  RECONNECTING: 'RECONECTANDO',
  DISCONNECTED: 'OFFLINE',
}

export function shortFp(fp: string): string {
  const clean = (fp ?? '').trim()
  if (clean.length <= 12) return clean
  return `${clean.slice(0, 6)}…${clean.slice(-4)}`
}

export function buildDiagReport(args: {
  version: string
  fp: string
  nickname: string
  state: NetworkState | null
  onlinePeers: number
  listenPort: number
  peers: PeerView[]
  legs: RelayLegStatus[]
  legsError: string | null
  netDiag: NetDiag | null
  kind: string
  redactSensitive?: boolean
  relayMode?: Pick<RelayModeInfo, 'mode' | 'effective_mode' | 'relay_enabled'> | null
  calls?: CallIceSummary[]
}): string {
  const redact = args.redactSensitive === true
  const lines: string[] = []
  lines.push('DisTorrent — relatório de conexão (colar no suporte)')
  lines.push(`versão: ${args.version || '?'}`)
  lines.push(`fingerprint: ${redact ? '(ocultado)' : args.fp || '?'}`)
  lines.push(`apelido: ${redact ? '(ocultado)' : args.nickname || '?'}`)
  lines.push(`modo: ${args.kind}`)
  if (args.relayMode) {
    const rm = args.relayMode
    lines.push(`relay: ${rm.effective_mode}${rm.relay_enabled ? '' : ' (desligado)'}`)
  }
  lines.push(`estado: ${args.state ? stateLabel[args.state] : '?'} (${args.onlinePeers} online, porta ${redact ? '(ocultada)' : `:${args.listenPort}`})`)
  const nd = args.netDiag
  if (nd) {
    if (nd.stun_ok === null) lines.push('STUN: ainda não testado')
    else if (nd.stun_ok) lines.push(`STUN: ok (${redact ? 'endereço oculto' : nd.stun_addr ?? '?'})`)
    else lines.push('STUN: falhou (sem binding NAT; conectividade direta não comprovada)')
    if (nd.dht_ok === null) lines.push('DHT BitTorrent: não informado (estado ainda desconhecido)')
    else if (nd.dht_ok) lines.push('DHT BitTorrent: ok — nó anunciando na rede BitTorrent')
    else lines.push('DHT BitTorrent: falhou (UDP bloqueado?)')
    if (nd.announce_addr) lines.push(`anúncio: ${redact ? 'endereço oculto' : nd.announce_addr}${nd.nat_source ? ` (via ${nd.nat_source === 'upnp' ? 'UPnP/NAT-PMP local, sem servidor' : nd.nat_source === 'public-ip' ? 'IP público direto' : 'STUN público'})` : ''}`)
    else lines.push('anúncio: não anunciado; STUN usa UDP e não comprova que a porta TCP aceita conexões')
  }
  lines.push(`peers (${args.peers.length}):`)
  if (args.peers.length === 0) {
    lines.push('- (nenhum peer conhecido)')
  } else {
    for (const [index, p] of args.peers.entries()) {
      const via = p.via_relay ? 'via relay' : 'direta'
      const stuck = p.state === 'CONNECTING' && (p.direct_attempts ?? 0) >= 6
      const state = stuck ? 'SEM ROTA DIRETA' : (p.state ? stateLabel[p.state] : '?')
      lines.push(`- ${redact ? `peer ${index + 1}` : shortFp(p.fp)} (${redact ? 'identificador oculto' : p.nickname || '?'}, ${state}, ${via})`)
      if (p.last_direct_error) lines.push(`  direto: ${redact ? 'falha observada (detalhe de rede ocultado)' : p.last_direct_error} (${p.direct_attempts ?? 0} tentativas)`)
      if (stuck) lines.push('  → rota direta ainda não estabelecida; firewall, NAT ou endpoint indisponível podem explicar as falhas')
      if (p.last_relay_error) lines.push(`  relay: ${redact ? 'falha observada (detalhe de rede ocultado)' : p.last_relay_error} (${p.relay_attempts ?? 0} tentativas)`)
      if (p.announce_seen_ms && Date.now() - p.announce_seen_ms < 10 * 60 * 1000) lines.push('  announce do peer visto há pouco')
    }
  }
  lines.push('chamadas (ICE):')
  const calls = args.calls ?? []
  if (calls.length === 0) {
    lines.push('- (nenhuma conexão de mídia WebRTC ativa)')
  } else {
    for (const [index, c] of calls.entries()) {
      const name = redact ? `peer ${index + 1}` : shortFp(c.fp)
      lines.push(`- ${name}: ice=${c.iceConnectionState ?? '?'} · conexão=${c.connectionState ?? '?'} · coleta=${c.iceGatheringState || '?'}`)
      const locais = c.localCandidateTypes ?? 'nenhum'
      const remotos = c.remoteCandidateTypes ?? 'nenhum'
      lines.push(`  candidatos: locais ${locais} (${c.localCandidateCount ?? 0}) · remotos ${remotos} (${c.remoteCandidateCount ?? 0})`)
      if (c.pairStates) lines.push(`  pares ICE: ${c.pairStates}`)
      if (c.selectedPair) {
        const endereco = c.selectedPairAddress
          ? ` (${redact ? maskCandidateAddress(c.selectedPairAddress) : c.selectedPairAddress})`
          : ''
        lines.push(`  par selecionado: ${c.selectedPair}${endereco}`)
      } else {
        lines.push('  par selecionado: nenhum')
      }
      if (c.iceConfig) lines.push(`  configuração ICE: ${c.iceConfig}`)
      if (c.routeHint) lines.push(`  diagnóstico: ${c.routeHint}`)
    }
  }
  lines.push(`relay (${args.legs.length}):`)
  if (args.legsError) {
    lines.push(`- indisponível: ${redact ? 'detalhe de rede ocultado' : args.legsError}`)
  } else if (args.legs.length === 0) {
    lines.push('- (sem pernas)')
  } else {
    for (const [index, l] of args.legs.entries()) {
      const name = redact ? `perna ${index + 1}` : l.name
      if (l.ok) lines.push(`- ${name}: broker alcançável (${l.latency_ms ?? '?'} ms)`)
      else lines.push(`- ${name}: falha (${redact ? 'detalhe de rede ocultado' : l.last_error ?? 'erro desconhecido'})`)
    }
  }
  if (redact) lines.push('privacidade: fingerprints, apelidos, portas e endereços de rede foram ocultados')
  lines.push('nota: broker alcançável não comprova que um relay encaminhou sessão entre peers')
  lines.push(`gerado em: ${new Date().toISOString()}`)
  return lines.join('\n')
}
