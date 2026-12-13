import { useEffect, useMemo, useState } from 'react'
import { services } from '../services'
import { callManager, diagnoseCallsSupport, type CallDiagnostics } from '../services/callManager'
import { buildDiagReport, shortFp, stateLabel } from '../services/connectionDiagnostics'
import { getIceConfigSummary, type IceConfigSummary } from '../services/callIce'
import { buildNetworkMap } from '../services/networkMap'
import { useRelayMode } from '../services/useRelayMode'
import { isDirectOnlyState } from '../services/relayMode'
import NetworkMap from './NetworkMap'
import type { NetworkState, PeerView, RelayLegStatus, NetDiag, FirewallStatus, StorageReplicaReport } from '../services/models'

import { themedPalette } from '../shared/theme'

const t = themedPalette({
  sidebar: '#2b2d31', main: '#313338', input: '#1e1f22', border: '#26272b',
  panel: '#2b2d31', accent: '#5865f2', green: '#23a559', yellow: '#f0b232',
  red: '#f23f42', text: '#dbdee1', heading: '#f2f3f5', muted: '#949ba4',
})

export default function ConnectionDiagnostics({ onClose, initialShowMap = false }: { onClose?: () => void; initialShowMap?: boolean }) {
  const [redactSensitive, setRedactSensitive] = useState(true)
  const [version, setVersion] = useState('')
  const [fp, setFp] = useState('')
  const [nickname, setNickname] = useState('')
  const [state, setState] = useState<NetworkState | null>(null)
  const [onlinePeers, setOnlinePeers] = useState(0)
  const [listenPort, setListenPort] = useState(0)
  const [peers, setPeers] = useState<PeerView[]>([])
  const [legs, setLegs] = useState<RelayLegStatus[]>([])
  const [legsError, setLegsError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const [copyError, setCopyError] = useState<string | null>(null)
  const [netDiag, setNetDiag] = useState<NetDiag | null>(null)
  const [fw, setFw] = useState<FirewallStatus | null>(null)
  const [fwBusy, setFwBusy] = useState(false)
  const [showMap, setShowMap] = useState(initialShowMap)
  const [replicas, setReplicas] = useState<StorageReplicaReport | null>(null)
  const [calls, setCalls] = useState<CallDiagnostics[]>([])
  const [iceSummary, setIceSummary] = useState<IceConfigSummary | null>(null)
  const relay = useRelayMode()
  const relayDirectOnly = isDirectOnlyState(relay)
  // Seed por montagem: labels do mapa não se correlacionam entre sessões.
  const [mapSeed] = useState(() => Math.floor(Math.random() * 0x7fffffff) || 1)

  useEffect(() => {
    let alive = true
    async function load() {
      setLoading(true)
      setLoadError(null)
      try {
        const [v, id, net, peerList, nd, fws] = await Promise.all([
          services.version().catch(() => '?'),
          services.identityGet().catch(() => null),
          services.networkStatus().catch(() => null),
          services.peersList().catch(() => [] as PeerView[]),
          services.netDiag().catch(() => null),
          services.firewallStatus().catch(() => null),
        ])
        if (!alive) return
        setVersion(typeof v === 'string' ? v : '?')
        setFp(id?.fingerprint ?? '')
        setNickname(id?.nickname ?? '')
        setNetDiag(nd)
        setFw(fws)
        if (net) {
          setState(net.state)
          setOnlinePeers(net.online_peers)
          setListenPort(net.listen_port)
        } else {
          setState('DISCONNECTED')
        }
        setPeers(Array.isArray(peerList) ? peerList : [])
        if (relayDirectOnly) {
          setLegs([])
          setLegsError(null)
        } else {
          try {
            const r = await services.relayStatus()
            if (!alive) return
            setLegs(Array.isArray(r) ? r : [])
            setLegsError(null)
          } catch (e: unknown) {
            if (!alive) return
            setLegs([])
            setLegsError(e instanceof Error ? e.message : String(e ?? 'indisponível'))
          }
        }
        if (services.storageReplicaReport) {
          services
            .storageReplicaReport()
            .then((r) => { if (alive) setReplicas(r) })
            .catch(() => { if (alive) setReplicas(null) })
        }
        try {
          const liveCalls = await callManager.getCallDiagnostics()
          if (alive) setCalls(Array.isArray(liveCalls) ? liveCalls : [])
        } catch { if (alive) setCalls([]) }
        try { if (alive) setIceSummary(getIceConfigSummary()) } catch { if (alive) setIceSummary(null) }
      } catch (e: unknown) {
        if (!alive) return
        setLoadError(e instanceof Error ? e.message : String(e ?? 'falha ao carregar'))
      } finally {
        if (alive) setLoading(false)
      }
    }
    void load()
    return () => { alive = false }
  }, [relayDirectOnly])

  // ICE muda a cada segundo (gathering/checking): o painel precisa acompanhar.
  useEffect(() => {
    let alive = true
    const timer = setInterval(() => {
      void callManager.getCallDiagnostics().then((rows) => {
        if (alive) setCalls(Array.isArray(rows) ? rows : [])
      }).catch(() => {  })
      try { if (alive) setIceSummary(getIceConfigSummary()) } catch {  }
    }, 5000)
    return () => {
      alive = false
      try { clearInterval(timer) } catch {  }
    }
  }, [])

  const report = useMemo(
    () => buildDiagReport({ version, fp, nickname, state, onlinePeers, listenPort, peers, legs, legsError, netDiag, kind: services.kind, redactSensitive, relayMode: relay, calls }),
    [version, fp, nickname, state, onlinePeers, listenPort, peers, legs, legsError, netDiag, redactSensitive, relay, calls],
  )

  const callsDiag = useMemo(() => {
    try { return diagnoseCallsSupport() } catch {
      return { hasRTC: false, hasGetUserMedia: false, isWebViewLike: false, level: 'none' as const, missing: ['diagnóstico indisponível'] }
    }
  }, [])

  // Mapa reusa o estado já carregado; só as contagens de réplicas entram aqui.
  const mapModel = useMemo(
    () => buildNetworkMap({
      peers,
      legs,
      legsError,
      state,
      netDiag,
      sessionSeed: mapSeed,
      replicas: replicas ? { scarce: replicas.escassos.length, records: replicas.distribuicao.length } : null,
    }),
    [peers, legs, legsError, state, netDiag, mapSeed, replicas],
  )
  const uaLine = useMemo(() => {
    try { return String((navigator as any)?.userAgent ?? 'user-agent desconhecido') } catch { return 'user-agent desconhecido' }
  }, [])

  async function liberarFirewall() {
    setFwBusy(true)
    try {
      const r = await services.firewallAllow()
      setFw(r)
    } catch (e: unknown) {
      setFw({
        allowed: false,
        profile: fw?.profile ?? 'unknown',
        program: fw?.program ?? '',
        reason: e instanceof Error ? e.message : String(e ?? 'falha ao liberar'),
      })
    } finally {
      setFwBusy(false)
    }
  }

  async function abrirFirewall() {
    setFwBusy(true)
    try {
      const r = await services.openFirewallConsole()
      setFw(r)
    } catch (e: unknown) {
      setFw({
        allowed: false,
        profile: fw?.profile ?? 'unknown',
        program: fw?.program ?? '',
        reason: e instanceof Error ? e.message : String(e ?? 'falha ao abrir o firewall'),
      })
    } finally {
      setFwBusy(false)
    }
  }

  async function copyReport() {
    setCopyError(null)
    setCopied(false)
    try {
      const text = report
      const nav = navigator as Navigator & { clipboard?: { writeText?: (s: string) => Promise<void> } }
      if (nav.clipboard?.writeText) {
        await nav.clipboard.writeText(text)
      } else {
        const ta = document.createElement('textarea')
        ta.value = text
        ta.setAttribute('readonly', '')
        ta.style.position = 'fixed'
        ta.style.opacity = '0'
        document.body.appendChild(ta)
        ta.select()
        document.execCommand('copy')
        document.body.removeChild(ta)
      }
      setCopied(true)
    } catch (e: unknown) {
      setCopyError(e instanceof Error ? e.message : 'falha ao copiar')
    }
  }

  return (
    <div data-testid="diag-panel" style={{ fontFamily: "Inter, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif", color: t.text }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 14 }}>
        <h3 style={{ fontWeight: 900, color: t.heading, margin: 0, fontSize: 17, flex: 1 }}>Diagnóstico de conexão</h3>
        <button
          onClick={() => setShowMap((v) => !v)}
          aria-label={showMap ? 'Ver relatório de diagnóstico' : 'Ver mapa da rede'}
          style={{ background: showMap ? t.accent : 'transparent', color: showMap ? '#fff' : t.heading, border: `1px solid ${t.border}`, borderRadius: 8, padding: '6px 12px', fontWeight: 800, fontSize: 12, cursor: 'pointer' }}
        >
          {showMap ? 'Ver relatório' : 'Mapa da rede'}
        </button>
        {onClose && (
          <button onClick={onClose} aria-label="Fechar diagnóstico" style={{ background: 'transparent', border: 'none', color: t.muted, cursor: 'pointer', fontSize: 16 }}>x</button>
        )}
      </div>

      {showMap && <NetworkMap model={mapModel} />}

      {loading && <div style={{ fontSize: 12, color: t.muted }}>carregando diagnóstico…</div>}
      {loadError && <div style={{ fontSize: 12, color: '#ff9c9c', background: '#2a1518', border: `1px solid ${t.red}55`, borderRadius: 8, padding: '8px 12px', marginBottom: 12 }}>{loadError}</div>}

      {!loading && (
        <>
          <div style={{ display: 'flex', gap: 8, marginBottom: 12, flexWrap: 'wrap' }}>
            <div style={{ flex: '1 1 140px', background: t.input, border: `1px solid ${t.border}`, borderRadius: 10, padding: '10px 12px' }}>
              <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted }}>VERSÃO</div>
              <div data-testid="diag-version" style={{ fontSize: 14, fontWeight: 800, color: t.heading, marginTop: 2, fontFamily: "'JetBrains Mono', monospace" }}>{version || '?'}</div>
            </div>
            <div style={{ flex: '1 1 140px', background: t.input, border: `1px solid ${t.border}`, borderRadius: 10, padding: '10px 12px' }}>
              <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted }}>ESTADO</div>
              <div data-testid="diag-state" style={{ fontSize: 14, fontWeight: 800, color: t.heading, marginTop: 2 }}>{state ? stateLabel[state] : '?'} • {onlinePeers} online • :{listenPort}</div>
            </div>
          </div>

          <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted, marginBottom: 6 }}>FINGERPRINT PRÓPRIO</div>
          <div data-testid="diag-fp" style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 10, padding: '10px 12px', fontFamily: "'JetBrains Mono', monospace", fontSize: 13, color: t.heading, wordBreak: 'break-all', marginBottom: 14 }}>{fp || '(sem identidade)'}</div>

          <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted, marginBottom: 6 }}>PEERS ({peers.length})</div>
          <div data-testid="diag-peers" style={{ display: 'flex', flexDirection: 'column', gap: 6, marginBottom: 14 }}>
            {peers.length === 0 && <div style={{ fontSize: 12, color: t.muted }}>nenhum peer conhecido — adicione um amigo pelo fingerprint.</div>}
            {peers.map((p) => (
              <div key={p.fp} style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 8, padding: '8px 10px' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <span style={{ width: 8, height: 8, borderRadius: '50%', background: p.state === 'CONNECTED' ? t.green : p.state === 'DISCONNECTED' ? '#80848e' : t.yellow, flexShrink: 0 }} />
                  <span style={{ fontFamily: "'JetBrains Mono', monospace", fontSize: 12, color: t.heading, fontWeight: 700 }}>{shortFp(p.fp)}</span>
                  <span style={{ fontSize: 11, color: t.muted, flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{p.nickname || ''}</span>
                  <span style={{ fontSize: 10, fontWeight: 800, letterSpacing: 0.4, color: t.muted }}>{p.state ? stateLabel[p.state] : '?'}</span>
                  <span style={{ fontSize: 10, fontWeight: 800, color: p.via_relay ? t.accent : t.green, border: `1px solid ${t.border}`, borderRadius: 99, padding: '2px 8px', whiteSpace: 'nowrap' }}>{p.via_relay ? 'via relay' : 'direta'}</span>
                </div>
                {(p.state !== 'CONNECTED') && (p.last_direct_error || p.last_relay_error) && (
                  <div data-testid="diag-peer-error" style={{ fontSize: 10.5, color: t.muted, marginTop: 5, lineHeight: 1.5, fontFamily: "'JetBrains Mono', monospace" }}>
                    {p.last_direct_error && <div>direto: {p.last_direct_error} · {p.direct_attempts ?? 0}x</div>}
                    {p.last_relay_error && <div>relay: {p.last_relay_error} · {p.relay_attempts ?? 0}x</div>}
                  </div>
                )}
                {
}
                {(p.last_reject || (p.send_gave_up ?? 0) > 0) && (
                  <div data-testid="diag-peer-reject" style={{ fontSize: 10.5, color: t.yellow, marginTop: 5, lineHeight: 1.5, fontFamily: "'JetBrains Mono', monospace" }}>
                    {p.last_reject && <div>recusado pelo peer: {p.last_reject}</div>}
                    {(p.send_gave_up ?? 0) > 0 && <div>{p.send_gave_up} mensagem(ns) nossa(s) não saíram</div>}
                  </div>
                )}
              </div>
            ))}
          </div>

          <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted, marginBottom: 6 }}>REDE</div>
          <div data-testid="diag-net" style={{ display: 'flex', flexDirection: 'column', gap: 6, marginBottom: 14 }}>
            <div style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 8, padding: '8px 10px', fontSize: 11, color: t.muted, lineHeight: 1.5 }}>
              {netDiag == null && 'diagnóstico de rede indisponível neste modo'}
              {netDiag != null && netDiag.stun_ok === null && 'STUN: ainda não testado (aguarde o próximo ciclo de descoberta)'}
              {netDiag?.stun_ok === true && <span>STUN: <span style={{ color: t.green, fontWeight: 800 }}>ok</span> ({netDiag.stun_addr ?? '?'})</span>}
              {netDiag?.stun_ok === false && <span>STUN: <span style={{ color: t.yellow, fontWeight: 800 }}>falhou</span> — sem binding NAT; conexão direta só se o par puder receber</span>}
              {netDiag?.announce_addr
                ? <div>anúncio: {netDiag.announce_addr}{netDiag.nat_source ? ` (via ${netDiag.nat_source === 'upnp' ? 'UPnP/NAT-PMP local, sem servidor' : netDiag.nat_source === 'public-ip' ? 'IP público direto' : 'STUN público'})` : ''}</div>
                : netDiag != null && <div>anúncio: não anunciado — STUN é UDP e não comprova que a porta TCP aceita conexões. Relay ou túnel só ficam confirmados após o handshake real com outro peer.</div>}
              {netDiag?.dht_ok === true && <div>DHT BitTorrent: <span style={{ color: t.green, fontWeight: 800 }}>ok</span> — descoberta descentralizada ativa</div>}
              {netDiag != null && netDiag.dht_ok === null && <div>DHT BitTorrent: estado ainda não informado</div>}
              {netDiag?.dht_ok === false && <div>DHT BitTorrent: <span style={{ color: t.yellow, fontWeight: 800 }}>off/falhou</span> — (DISTORRENT_NO_DHT, UDP bloqueado ou modo proxy/Tor)</div>}
            </div>
            {/* Firewall é a causa nº1 de "mesma rede e não conecta": sem regra
                de entrada o Windows descarta a conexão do outro PC. */}
            <div data-testid="diag-firewall" style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 8, padding: '8px 10px', fontSize: 11, color: t.muted, lineHeight: 1.5 }}>
              {fw == null && 'firewall: não foi possível consultar neste modo'}
              {fw != null && fw.allowed && (
                <span>firewall: <span style={{ color: t.green, fontWeight: 800 }}>liberado</span> para este app ({fw.profile})</span>
              )}
              {fw != null && !fw.allowed && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <span>
                    firewall: <span style={{ color: t.yellow, fontWeight: 800 }}>fechado</span> para este app
                    {fw.profile !== 'unknown' ? ` (perfil ${fw.profile})` : ''} — conexões de ENTRADA são
                    descartadas e os outros PCs não conseguem falar com este, mesmo na mesma rede.
                  </span>
                  {fw.reason && <span style={{ color: '#ff9c9c' }}>{fw.reason}</span>}
                  <button
                    onClick={() => void liberarFirewall()}
                    disabled={fwBusy}
                    style={{ alignSelf: 'flex-start', background: t.accent, color: '#fff', border: 'none', borderRadius: 8, padding: '8px 14px', fontWeight: 800, fontSize: 12, cursor: fwBusy ? 'progress' : 'pointer', opacity: fwBusy ? 0.7 : 1 }}
                  >
                    {fwBusy ? 'liberando…' : 'Liberar no firewall'}
                  </button>
                  <button
                    onClick={() => void abrirFirewall()}
                    disabled={fwBusy}
                    style={{ alignSelf: 'flex-start', background: 'transparent', color: t.heading, border: `1px solid ${t.border}`, borderRadius: 8, padding: '8px 14px', fontWeight: 800, fontSize: 12, cursor: 'pointer' }}
                  >
                    Abrir Firewall do Windows
                  </button>
                  <span style={{ fontSize: 10.5 }}>
                    o Windows pede administrador para criar a regra; se o botão acima falhar, use
                    «Abrir Firewall do Windows» → Permitir um aplicativo → marque o DisTorrent.
                  </span>
                </div>
              )}
            </div>
          </div>

          <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted, marginBottom: 6 }}>RELAY{relayDirectOnly ? ' (DESLIGADO)' : ` (${legs.length})`}</div>
          <div data-testid="diag-relay" style={{ display: 'flex', flexDirection: 'column', gap: 6, marginBottom: 14 }}>
            <div style={{ fontSize: 11, color: t.muted }}>
              {relayDirectOnly
                ? 'Modo somente direto: broker e TURN desligados pelo motor. A descoberta segue por LAN/mDNS, DHT, UPnP e IP manual; mensagens para offline ficam pendentes até abrir rota direta.'
                : '“Broker alcançável” verifica o endpoint MQTT. Só uma sessão peer a peer estabelecida confirma encaminhamento real.'}
            </div>
            {relayDirectOnly && (
              <div data-testid="diag-relay-direct" style={{ fontSize: 12, color: t.green, background: `${t.green}14`, border: `1px solid ${t.green}55`, borderRadius: 8, padding: '8px 12px' }}>
                relay desligado — nenhuma perna de broker é sondada neste modo.
              </div>
            )}
            {!relayDirectOnly && legsError && <div style={{ fontSize: 12, color: t.yellow, background: '#2a1f0a', border: `1px solid ${t.yellow}55`, borderRadius: 8, padding: '8px 12px' }}>{legsError}</div>}
            {!relayDirectOnly && !legsError && legs.map((l) => (
              <div key={l.name} style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 8, padding: '8px 10px' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <span style={{ width: 8, height: 8, borderRadius: '50%', background: l.ok ? t.green : t.red, flexShrink: 0 }} />
                  <span style={{ fontSize: 12, fontWeight: 800, color: t.heading, flex: 1 }}>{l.name}</span>
                  <span style={{ fontSize: 10, fontWeight: 800, letterSpacing: 0.5, color: l.ok ? t.green : t.red }}>{l.ok ? `OK${l.latency_ms != null ? ` • ${l.latency_ms} ms` : ''}` : 'FALHA'}</span>
                </div>
                {!l.ok && l.last_error && <div style={{ fontSize: 11, color: t.muted, marginTop: 4, lineHeight: 1.5 }}>{l.last_error}</div>}
              </div>
            ))}
          </div>

          <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted, marginBottom: 6 }}>ROTA ICE DAS CHAMADAS</div>
          <div data-testid="diag-calls-ice" style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 8, padding: '8px 10px', fontSize: 11, color: t.muted, lineHeight: 1.6, marginBottom: 14 }}>
            <div>
              configuração: STUN <span style={{ color: t.heading, fontWeight: 700 }}>{iceSummary?.stun ?? '?'}</span>
              {' · '}TURN <span style={{ color: iceSummary?.turn ? t.green : t.heading, fontWeight: 700 }}>{iceSummary?.turn ?? '?'}</span>
              {' · '}política <span style={{ color: t.heading, fontWeight: 700 }}>{iceSummary?.policy ?? 'all'}</span>
            </div>
            {iceSummary?.notes.map((note) => (
              <div key={note} style={{ color: t.yellow }}>{note}</div>
            ))}
            {calls.length === 0 && <div style={{ marginTop: 4 }}>sem conexão de mídia WebRTC ativa — os candidatos aparecem durante a chamada.</div>}
            {calls.map((c) => (
              <div key={c.fp} style={{ borderTop: `1px solid ${t.border}`, marginTop: 6, paddingTop: 6 }}>
                <div style={{ fontFamily: "'JetBrains Mono', monospace", color: t.heading, fontWeight: 700 }}>{shortFp(c.fp)}</div>
                <div>ice: {c.iceConnectionState ?? '?'} · conexão: {c.connectionState ?? '?'} · coleta: {c.iceGatheringState || '?'}</div>
                <div>candidatos locais: {c.localCandidateTypes ?? 'nenhum'} ({c.localCandidateCount ?? 0}) · remotos: {c.remoteCandidateTypes ?? 'nenhum'} ({c.remoteCandidateCount ?? 0})</div>
                {c.pairStates && <div>pares: {c.pairStates}</div>}
                <div>par: {c.selectedPair ?? 'nenhum'}{c.selectedPairAddress ? ` · ${c.selectedPairAddress}` : ''}{c.selectedPairProtocol ? ` · ${c.selectedPairProtocol}` : ''}</div>
                {c.routeHint && <div style={{ color: t.yellow }}>{c.routeHint}</div>}
              </div>
            ))}
          </div>

          <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted, marginBottom: 6 }}>CHAMADAS NESTE APARELHO</div>
          <div data-testid="diag-calls" style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 8, padding: '8px 10px', fontSize: 11, color: t.muted, lineHeight: 1.6, marginBottom: 14 }}>
            <div>
              modo:{' '}
              <span style={{ color: callsDiag.level === 'full' ? t.green : t.red, fontWeight: 800 }}>
                {callsDiag.level === 'full' ? 'WebRTC direto' : 'indisponível'}
              </span>
            </div>
            <div>WebRTC: {callsDiag.hasRTC ? 'ok' : 'ausente (WebView sem RTCPeerConnection)'} · microfone: {callsDiag.hasGetUserMedia ? 'ok' : 'sem getUserMedia'}{callsDiag.isWebViewLike ? ' · WebView' : ''}</div>
            {callsDiag.level === 'none' && <div style={{ color: t.red }}>Falta: {callsDiag.missing.join('; ')}</div>}
            <div style={{ color: t.muted }}>Rota: ICE host/STUN/TURN. Sem áudio-via-relay: se a rota não fechar, a chamada encerra com aviso.</div>
            <div style={{ opacity: 0.7, marginTop: 4, wordBreak: 'break-all' }}>{uaLine}</div>
          </div>

          <div style={{ fontSize: 10, fontWeight: 700, letterSpacing: 1, color: t.muted, marginBottom: 6 }}>RELATÓRIO P/ SUPORTE</div>
          <pre data-testid="diag-report-text" style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 8, padding: '10px 12px', fontSize: 11, lineHeight: 1.6, color: t.text, whiteSpace: 'pre-wrap', wordBreak: 'break-word', maxHeight: 180, overflowY: 'auto', margin: 0, fontFamily: "'JetBrains Mono', monospace" }}>{report}</pre>

          <label style={{ display: 'flex', gap: 8, alignItems: 'center', fontSize: 12, color: t.text, marginTop: 10, cursor: 'pointer' }}>
            <input type="checkbox" checked={redactSensitive} onChange={(event) => setRedactSensitive(event.target.checked)} />
            Ocultar IPs, fingerprints, apelidos e portas no relatório
          </label>
          <button onClick={copyReport} style={{ width: '100%', marginTop: 10, background: t.accent, color: '#fff', border: 'none', padding: 12, borderRadius: 8, fontWeight: 800, cursor: 'pointer', fontSize: 14 }}>Copiar relatório</button>
          {copied && <div style={{ marginTop: 8, fontSize: 12, color: '#8cf5b8', background: '#1a3329', border: `1px solid ${t.green}55`, borderRadius: 8, padding: '8px 12px' }}>Relatório copiado!</div>}
          {copyError && <div style={{ marginTop: 8, fontSize: 12, color: '#ff9c9c' }}>{copyError}</div>}
          <div style={{ fontSize: 11, color: t.muted, marginTop: 8, lineHeight: 1.5 }}>Se o relay não conecta no 4G, copie e cole no suporte com o nome da operadora.</div>
        </>
      )}
    </div>
  )
}
