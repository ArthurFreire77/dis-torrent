import test from 'node:test'
import assert from 'node:assert/strict'
import {
  addressFamilyOf,
  candidateFromStats,
  candidateTypeCounts,
  classifyConnectivity,
  diagnoseNoPair,
  formatCandidateTypes,
  isCgnatIpv4,
  isPrivateIpv4,
  maskCandidateAddress,
  nextIceRestartDelay,
  parseIceCandidate,
  pickBestPair,
  rankCandidatePair,
  routeLabelFromTypes,
  type ConnectivityInput,
} from '../src/services/callConnectivity.ts'
import { buildDiagReport, type CallIceSummary } from '../src/services/connectionDiagnostics.ts'

const base: ConnectivityInput = {
  elapsedMs: 5_000,
  remoteAccepted: true,
  hasPc: true,
  hasLocalDescription: true,
  hasRemoteDescription: true,
  iceState: 'checking',
  connectionState: 'connecting',
  gatheringState: 'complete',
  localCandidates: 2,
  remoteCandidates: 2,
  selectedPair: false,
  localTypes: { host: 1, srflx: 1 },
  remoteTypes: { host: 1, srflx: 1 },
  relayConfigured: false,
}

test('parseIceCandidate entende host, srflx, relay, TCP e mDNS', () => {
  const host = parseIceCandidate('candidate:1 1 UDP 2122252543 192.168.1.5 51000 typ host')
  assert.equal(host?.type, 'host')
  assert.equal(host?.protocol, 'udp')
  assert.equal(host?.family, 'ipv4')
  assert.equal(host?.local, true)
  assert.equal(host?.port, 51000)

  const srflx = parseIceCandidate(
    'candidate:2 1 udp 1686052607 200.10.20.30 51000 typ srflx raddr 192.168.1.5 rport 51000',
  )
  assert.equal(srflx?.type, 'srflx')
  assert.equal(srflx?.local, false)

  const relay = parseIceCandidate('candidate:3 1 tcp 1518280447 203.0.113.9 443 typ relay tcptype passive')
  assert.equal(relay?.type, 'relay')
  assert.equal(relay?.protocol, 'tcp')
  assert.equal(relay?.tcpType, 'passive')

  const mdns = parseIceCandidate('candidate:4 1 udp 2122260223 abc123-def.local 51000 typ host')
  assert.equal(mdns?.family, 'mdns')
  assert.equal(mdns?.local, true)
})

test('parseIceCandidate recusa lixo sem inventar candidato', () => {
  assert.equal(parseIceCandidate(''), null)
  assert.equal(parseIceCandidate('candidate:tudo errado'), null)
  assert.equal(parseIceCandidate('candidate:1 1 udp 1 1.2.3.4 5000 typ'), null)
  assert.equal(parseIceCandidate(null), null)
})

test('endereços: privado, CGNAT, IPv6 e nomes .local', () => {
  assert.equal(isPrivateIpv4('192.168.0.2'), true)
  assert.equal(isPrivateIpv4('10.1.2.3'), true)
  assert.equal(isPrivateIpv4('172.20.0.1'), true)
  assert.equal(isPrivateIpv4('8.8.8.8'), false)
  assert.equal(isCgnatIpv4('100.64.0.1'), true)
  assert.equal(isCgnatIpv4('100.128.0.1'), false)
  assert.equal(addressFamilyOf('fe80::1'), 'ipv6')
  assert.equal(addressFamilyOf('host.local'), 'mdns')
  assert.equal(addressFamilyOf(''), 'unknown')
})

test('candidateFromStats lê o registro normalizado do getStats', () => {
  const c = candidateFromStats({ candidateType: 'srflx', protocol: 'udp', address: '200.1.2.3', port: 5000 })
  assert.equal(c?.type, 'srflx')
  assert.equal(c?.local, false)
  const cgnat = candidateFromStats({ candidateType: 'host', protocol: 'udp', address: '100.70.0.9', port: 5000 })
  assert.equal(cgnat?.cgnat, true)
})

test('prioridade de rota: LAN > srflx > prflx > relay', () => {
  const hostA = parseIceCandidate('candidate:1 1 udp 1 192.168.0.2 5000 typ host')!
  const hostB = parseIceCandidate('candidate:2 1 udp 1 192.168.0.3 5000 typ host')!
  const srflx = parseIceCandidate('candidate:3 1 udp 1 200.1.2.3 5000 typ srflx')!
  const relay = parseIceCandidate('candidate:4 1 udp 1 203.0.113.9 5000 typ relay')!
  const lan = rankCandidatePair(hostA, hostB)
  const nat = rankCandidatePair(hostA, srflx)
  const stunOnly = rankCandidatePair(srflx, srflx)
  const viaRelay = rankCandidatePair(hostA, relay)
  assert.ok(lan > nat, 'host+host (LAN) vale mais que host+srflx')
  assert.ok(nat > stunOnly, 'host+srflx vale mais que srflx+srflx')
  assert.ok(stunOnly > viaRelay, 'relay fica por último')
  assert.equal(rankCandidatePair(null, null), 0)
})

test('pickBestPair escolhe o par de maior prioridade', () => {
  const host = parseIceCandidate('candidate:1 1 udp 1 192.168.0.2 5000 typ host')!
  const relay = parseIceCandidate('candidate:2 1 udp 1 203.0.113.9 5000 typ relay')!
  const best = pickBestPair(
    [{ id: 'relay', local: host, remote: relay }, { id: 'host', local: host, remote: host }],
    (p) => ({ local: p.local, remote: p.remote }),
  )
  assert.equal(best?.id, 'host')
})

test('routeLabelFromTypes é consistente com o selo (LAN/STUN/TURN/P2P)', () => {
  assert.equal(routeLabelFromTypes('host', 'host'), 'LAN')
  assert.equal(routeLabelFromTypes('host', 'srflx'), 'STUN')
  assert.equal(routeLabelFromTypes('relay', 'host'), 'TURN')
  assert.equal(routeLabelFromTypes('prflx', 'prflx'), 'P2P')
  assert.equal(routeLabelFromTypes(null, null), 'n/d')
})

test('contagem de candidatos resume tipos sem expor endereço', () => {
  const list = [
    parseIceCandidate('candidate:1 1 udp 1 192.168.0.2 5000 typ host')!,
    parseIceCandidate('candidate:2 1 udp 1 192.168.0.2 5001 typ host')!,
    parseIceCandidate('candidate:3 1 udp 1 200.1.2.3 5002 typ srflx')!,
  ]
  const counts = candidateTypeCounts(list)
  assert.equal(counts.host, 2)
  assert.equal(counts.srflx, 1)
  assert.equal(formatCandidateTypes(counts), 'host 2, srflx 1')
  assert.equal(formatCandidateTypes(null), 'nenhum')
})

test('backoff de ICE restart é progressivo e para depois do teto', () => {
  assert.equal(nextIceRestartDelay(0), 1_000)
  assert.equal(nextIceRestartDelay(1), 3_500)
  assert.equal(nextIceRestartDelay(2), 8_000)
  assert.equal(nextIceRestartDelay(3), 15_000)
  assert.equal(nextIceRestartDelay(4), null)
  assert.equal(nextIceRestartDelay(99), null)
  assert.equal(nextIceRestartDelay(-1), 1_000)
})

test('sem peer atendido NÃO declara "sem rota" (caso da chamada DM sozinho)', () => {
  const d = classifyConnectivity({ ...base, hasPc: false, remoteAccepted: false, elapsedMs: 40_000 })
  assert.equal(d.status, 'sem-peer')
  assert.equal(d.declareNoRoute, false, 'sem ninguém para negociar não existe rota perdida')
})

test('com peer na call mas sem PC, espera o prazo antes de acusar falha', () => {
  const cedo = classifyConnectivity({ ...base, hasPc: false, elapsedMs: 3_000 })
  assert.equal(cedo.status, 'negociando')
  assert.equal(cedo.declareNoRoute, false)
  const tarde = classifyConnectivity({ ...base, hasPc: false, elapsedMs: 20_000 })
  assert.equal(tarde.status, 'sem-rota')
  assert.equal(tarde.declareNoRoute, true)
})

test('sem SDP remoto o selo espera; passado o prazo acusa sinalização, não NAT', () => {
  const cedo = classifyConnectivity({ ...base, hasRemoteDescription: false, elapsedMs: 4_000 })
  assert.equal(cedo.status, 'negociando')
  assert.equal(cedo.declareNoRoute, false)
  const tarde = classifyConnectivity({ ...base, hasRemoteDescription: false, elapsedMs: 18_000 })
  assert.equal(tarde.status, 'sem-rota')
  assert.equal(tarde.declareNoRoute, true)
  assert.match(tarde.reason, /sinalização/)
})

test('gathering ainda em curso não vira "sem rota"', () => {
  const d = classifyConnectivity({
    ...base,
    gatheringState: 'gathering',
    localCandidates: 0,
    elapsedMs: 8_000,
    sinceRemoteMs: 4_000,
  })
  assert.equal(d.status, 'coletando')
  assert.equal(d.declareNoRoute, false)
})

test('checking dentro da janela honesta continua "checando"', () => {
  const d = classifyConnectivity({ ...base, elapsedMs: 19_000, sinceRemoteMs: 10_000 })
  assert.equal(d.status, 'checando')
  assert.equal(d.declareNoRoute, false)
  assert.deepEqual(d.waitingFor, ['par ICE respondendo'])
})

test('checking além do prazo vira "sem-rota" com restart agendado', () => {
  const d = classifyConnectivity({ ...base, elapsedMs: 30_000, sinceRemoteMs: 26_000, iceRestartsDone: 0 })
  assert.equal(d.status, 'sem-rota')
  assert.equal(d.declareNoRoute, true)
  assert.equal(d.restart, 'ice')
  assert.equal(d.retryInMs, 1_000)
})

test('ICE failed reinicia com backoff conforme tentativas já feitas', () => {
  const d = classifyConnectivity({
    ...base,
    iceState: 'failed',
    connectionState: 'failed',
    iceRestartsDone: 2,
  })
  assert.equal(d.status, 'falhou')
  assert.equal(d.declareNoRoute, true)
  assert.equal(d.restart, 'ice')
  assert.equal(d.retryInMs, 8_000)
  const esgotado = classifyConnectivity({ ...base, iceState: 'failed', iceRestartsDone: 4 })
  assert.equal(esgotado.restart, 'none')
  assert.equal(esgotado.retryInMs, null)
})

test('limite rígido encerra a espera mesmo com gathering eterno', () => {
  const d = classifyConnectivity({
    ...base,
    gatheringState: 'gathering',
    localCandidates: 0,
    elapsedMs: 61_000,
    sinceRemoteMs: 2_000,
  })
  assert.equal(d.status, 'sem-rota')
  assert.equal(d.declareNoRoute, true)
})

test('par selecionado sempre vence qualquer outro estado', () => {
  const d = classifyConnectivity({ ...base, selectedPair: true, iceState: 'failed', elapsedMs: 90_000 })
  assert.equal(d.status, 'conectado')
  assert.equal(d.declareNoRoute, false)
})

test('diagnóstico explica a falta de par conforme as evidências', () => {
  assert.match(diagnoseNoPair({ ...base, remoteCandidates: 0 }), /nenhum candidato ICE do outro lado/)
  assert.match(
    diagnoseNoPair({ ...base, turnConfigured: true, localTypes: { host: 1 }, remoteTypes: { host: 1 } }),
    /TURN configurado não gerou/,
  )
  assert.match(
    diagnoseNoPair({ ...base, localTypes: { host: 1 }, remoteTypes: { host: 1 }, localMdnsOnly: true }),
    /mDNS/,
  )
  assert.match(diagnoseNoPair(base), /NAT simétrico\/restritivo/)
})

test('maskCandidateAddress esconde IP real', () => {
  assert.equal(maskCandidateAddress('200.1.2.3'), 'IPv4 (oculto)')
  assert.equal(maskCandidateAddress('fe80::1'), 'IPv6 (oculto)')
  assert.equal(maskCandidateAddress('abc.local'), '(mDNS .local)')
  assert.equal(maskCandidateAddress(null), '(sem endereço)')
})

const callSummary: CallIceSummary = {
  fp: 'fp-remoto-1234567890',
  connectionState: 'connecting',
  iceConnectionState: 'checking',
  iceGatheringState: 'complete',
  localCandidateTypes: 'host 1, srflx 1',
  remoteCandidateTypes: 'host 1',
  localCandidateCount: 2,
  remoteCandidateCount: 1,
  pairStates: 'succeeded 1 · failed 2',
  selectedPair: 'host:udp ↔ srflx',
  selectedPairAddress: '200.10.20.30',
  routeHint: 'STUN respondeu; se o par não fecha, NAT simétrico/CGNAT exige TURN',
  iceConfig: 'STUN 4 · TURN 0 · política all — sem TURN próprio',
}

test('relatório de conexão inclui rota ICE sem vazar IP quando oculto', () => {
  const report = buildDiagReport({
    version: 'x', fp: 'fp', nickname: 'Eu', state: 'CONNECTED', onlinePeers: 1, listenPort: 1,
    peers: [], legs: [], legsError: null, netDiag: null, kind: 'norm', redactSensitive: true,
    calls: [callSummary],
  })
  assert.match(report, /chamadas \(ICE\):/)
  assert.match(report, /candidatos: locais host 1, srflx 1/)
  assert.match(report, /STUN respondeu/)
  assert.equal(report.includes('200.10.20.30'), false, 'IP do par não pode aparecer com ocultação ligada')
  const detalhado = buildDiagReport({
    version: 'x', fp: 'fp', nickname: 'Eu', state: 'CONNECTED', onlinePeers: 1, listenPort: 1,
    peers: [], legs: [], legsError: null, netDiag: null, kind: 'norm', redactSensitive: false,
    calls: [callSummary],
  })
  assert.match(detalhado, /200\.10\.20\.30/)
})
