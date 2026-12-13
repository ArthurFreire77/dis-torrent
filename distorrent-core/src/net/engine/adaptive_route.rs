// Adaptive Delivery (DI 9.3): pontuação pura de rotas.
// Só métricas observadas: `None` é desconhecido e entra neutro — nunca como
// zero, que faria um dado faltoso parecer a melhor nota possível.
// Privacidade é PISO, não bônus: rota abaixo do piso exigido pelo modo vigente
// é recusada mesmo que seja a mais rápida do conjunto.
// Política direto-primeiro: o relay só entra como fallback com evidência de
// falha direta (ou sem endpoint direto); sessão direta saudável nunca abre relay.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use super::*;

/// Piso de privacidade que a rota precisa oferecer, do menos ao mais exigente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum PrivacyTier {
    /// Rota direta: o par vê meu IP.
    Direct = 0,
    /// Trânsito por outro par ou relay comunitário: o destino não vê meu IP.
    Relayed = 1,
    /// Trânsito anônimo (proxy/Tor): nem o ponto de trânsito vê meu IP.
    Anonymous = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum RouteKind {
    DirectP2P,
    ViaPeer,
    CommunityRelay,
    Alternate,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RouteMetrics {
    /// RTT observado (ping/pong da sessão vigente), se houver.
    pub latency_ms: Option<u64>,
    /// Perda observada, 0.0..100.0. Nenhuma sonda de perda existe hoje.
    pub loss_pct: Option<f32>,
    /// Estabilidade observada, 0.0..1.0. Desconhecida sem histórico real.
    pub stability: Option<f32>,
    /// Largura de banda observada. Não há medição hoje.
    pub bandwidth_kbps: Option<u64>,
    /// Custo de recursos observado, 0.0..1.0.
    pub resource_cost: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RouteCandidate {
    pub kind: RouteKind,
    pub privacy: PrivacyTier,
    pub metrics: RouteMetrics,
}

/// Nota final da rota. `known_ratio` é a fração de métricas realmente medidas.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct RouteScore {
    pub total: f32,
    pub known_ratio: f32,
}

/// Pesos das métricas observáveis. Privacidade não entra aqui: é filtro.
const W_LATENCY: f32 = 25.0;
const W_LOSS: f32 = 20.0;
const W_STABILITY: f32 = 20.0;
const W_BANDWIDTH: f32 = 15.0;
const W_COST: f32 = 10.0;
/// Bônus de privacidade: só existe quando o usuário EXIGIU piso acima do
/// direto; no modo normal não pode empurrar todo tráfego para relays.
const W_PRIVACY: f32 = 8.0;

/// Valor neutro de métrica desconhecida: meio da escala, nem bom nem ruim.
pub const UNKNOWN_NEUTRAL: f32 = 0.5;

fn norm_latency(ms: u64) -> f32 {
    (ms as f32 / 2_000.0).clamp(0.0, 1.0)
}

fn norm_loss(pct: f32) -> f32 {
    (pct / 100.0).clamp(0.0, 1.0)
}

fn norm_bandwidth(kbps: u64) -> f32 {
    // Mais banda, menos penalidade; 10 Mbps já satura a normalização.
    1.0 - (kbps as f32 / 10_000.0).clamp(0.0, 1.0)
}

/// Piso de privacidade derivado do modo de privacidade vigente.
pub fn required_privacy(mode: &str) -> PrivacyTier {
    match mode {
        "proxy" => PrivacyTier::Relayed,
        "full" => PrivacyTier::Anonymous,
        _ => PrivacyTier::Direct,
    }
}

/// Falhas diretas mínimas para liberar o relay como fallback. O chamador de
/// diagnóstico só declara "inalcançável" com 8 falhas/20 s; aqui o fallback
/// começa antes, para a sessão não ficar minutos sem rota.
pub const DIRECT_FALLBACK_MIN_FAILURES: u32 = 3;
/// Janela mínima de falhas diretas; 3 falhas em 2 s podem ser só DNS/porta má.
pub const RELAY_FALLBACK_MIN_STALL_MS: i64 = 15_000;

/// Classe do endereço observado do par. Decide se o relay pode servir de
/// fallback: tráfego local não deve sair para a internet só porque o TCP falhou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum EndpointClass {
    /// Sem endereço com porta: nada a discar diretamente.
    Unknown,
    /// Loopback: mesmo host.
    Loopback,
    /// RFC1918, link-local ou ULA IPv6.
    Lan,
    /// 100.64.0.0/10 (CGNAT do provedor); direto exige furo de NAT que não existe.
    Cgnat,
    /// Roteável na internet.
    Public,
}

fn is_cgnat(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

/// Classificação pura; nenhum dado do par é aceito como prova de topologia.
pub fn classify_ip(ip: IpAddr) -> EndpointClass {
    if ip.is_unspecified() {
        return EndpointClass::Unknown;
    }
    if ip.is_loopback() {
        return EndpointClass::Loopback;
    }
    match ip {
        IpAddr::V4(v4) => {
            if v4.is_private() || v4.is_link_local() {
                EndpointClass::Lan
            } else if is_cgnat(v4) {
                EndpointClass::Cgnat
            } else {
                EndpointClass::Public
            }
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return classify_ip(IpAddr::V4(v4));
            }
            let o = v6.octets();
            let ula = o[0] & 0xfe == 0xfc;
            let link_local = o[0] == 0xfe && o[1] & 0xc0 == 0x80;
            if ula || link_local {
                EndpointClass::Lan
            } else {
                EndpointClass::Public
            }
        }
    }
}

/// Porta 0 não é endpoint discável; sem endereço é `Unknown`.
pub fn classify_endpoint(addr: Option<SocketAddr>) -> EndpointClass {
    match addr {
        Some(a) if a.port() != 0 => classify_ip(a.ip()),
        _ => EndpointClass::Unknown,
    }
}

/// Fase da política direto-primeiro, exposta para diagnóstico honesto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum RoutePhase {
    /// Sessão direta ativa: relay não é aberto.
    DirectOnline,
    /// Nenhuma falha ainda: continua tentando direto.
    DirectFirst,
    /// Algumas falhas, mas sem evidência suficiente para desistir do direto.
    DirectRetry,
    /// Sem endpoint direto conhecido: relay é a única rota endereçável.
    NoDirectCandidate,
    /// Falhas persistentes: relay liberado como fallback.
    RelayFallback,
    /// Sessão via relay ativa e direto ainda não subiu; mantém o que funciona.
    RelayActive,
    /// Privacidade proxy/Tor exige trânsito.
    PrivacyRequired,
    /// Relay desligado (modo somente direto ou sem backend).
    RelayDisabled,
    /// Par local: relay não é usado como fallback.
    LanDirectOnly,
}

/// Tudo o que a política precisa saber; tudo observado pelo receptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct DirectFirstInput {
    pub endpoint: EndpointClass,
    pub direct_candidate: bool,
    pub direct_online: bool,
    pub relay_online: bool,
    pub direct_failures: u32,
    pub failure_span_ms: i64,
    pub relay_available: bool,
    pub required: PrivacyTier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct DirectFirstDecision {
    pub phase: RoutePhase,
    pub allow_direct: bool,
    pub allow_relay: bool,
}

/// Ordem da política. O relay NUNCA substitui um direto saudável; ele só é
/// liberado quando o direto não é endereçável, acumulou falhas ou a privacidade
/// exige trânsito.
pub fn decide_direct_first(input: &DirectFirstInput) -> DirectFirstDecision {
    let d = |phase, allow_direct, allow_relay| DirectFirstDecision {
        phase,
        allow_direct,
        allow_relay,
    };
    if input.required > PrivacyTier::Direct {
        return d(RoutePhase::PrivacyRequired, false, input.relay_available);
    }
    if !input.relay_available {
        return d(RoutePhase::RelayDisabled, true, false);
    }
    if input.direct_online {
        return d(RoutePhase::DirectOnline, true, false);
    }
    if input.relay_online {
        return d(RoutePhase::RelayActive, true, true);
    }
    if matches!(input.endpoint, EndpointClass::Lan | EndpointClass::Loopback) {
        return d(RoutePhase::LanDirectOnly, true, false);
    }
    if !input.direct_candidate {
        return d(RoutePhase::NoDirectCandidate, false, true);
    }
    if input.direct_failures >= DIRECT_FALLBACK_MIN_FAILURES
        && input.failure_span_ms >= RELAY_FALLBACK_MIN_STALL_MS
    {
        return d(RoutePhase::RelayFallback, false, true);
    }
    if input.direct_failures > 0 {
        return d(RoutePhase::DirectRetry, true, false);
    }
    d(RoutePhase::DirectFirst, true, false)
}

pub fn score_candidate(c: &RouteCandidate, min_privacy: PrivacyTier) -> RouteScore {
    let m = &c.metrics;
    let mut penalty = 0.0;
    let mut known = 0.0f32;
    for (value, weight) in [
        (m.latency_ms.map(norm_latency), W_LATENCY),
        (m.loss_pct.map(norm_loss), W_LOSS),
        (m.stability.map(|s| 1.0 - s.clamp(0.0, 1.0)), W_STABILITY),
        (m.bandwidth_kbps.map(norm_bandwidth), W_BANDWIDTH),
        (m.resource_cost.map(|v| v.clamp(0.0, 1.0)), W_COST),
    ] {
        penalty += weight * value.unwrap_or(UNKNOWN_NEUTRAL);
        if value.is_some() {
            known += 1.0;
        }
    }
    let bonus = if min_privacy > PrivacyTier::Direct {
        W_PRIVACY * (c.privacy as u8 as f32 / PrivacyTier::Anonymous as u8 as f32)
    } else {
        0.0
    };
    RouteScore {
        total: (100.0 - penalty + bonus).clamp(0.0, 100.0),
        known_ratio: known / 5.0,
    }
}

#[derive(Debug)]
pub struct RouteDecision<'a> {
    pub chosen: Option<&'a RouteCandidate>,
    /// Quantas rotas qualificadas foram recusadas por ficarem abaixo do piso.
    pub rejected_unsafe: usize,
}

/// Escolhe entre candidatas: recusa as que violam o piso de privacidade e,
/// entre as válidas, ordena por nota; desempate fica com a primeira da lista.
pub fn select_route<'a>(
    candidates: &'a [RouteCandidate],
    min_privacy: PrivacyTier,
) -> RouteDecision<'a> {
    let mut best: Option<(&RouteCandidate, RouteScore)> = None;
    let mut rejected_unsafe = 0usize;
    for c in candidates {
        if c.privacy < min_privacy {
            rejected_unsafe += 1;
            continue;
        }
        let score = score_candidate(c, min_privacy);
        let better = match &best {
            None => true,
            Some((_, s)) => score.total > s.total,
        };
        if better {
            best = Some((c, score));
        }
    }
    RouteDecision {
        chosen: best.map(|(c, _)| c),
        rejected_unsafe,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RouteReport {
    pub input: DirectFirstInput,
    pub decision: DirectFirstDecision,
    pub chosen: Option<(RouteKind, RouteScore)>,
    pub rejected_unsafe: usize,
}

impl NetworkEngine {
    /// Trânsito de túnel/relay: anônimo quando passa por SOCKS, senão relayado.
    fn transit_privacy(&self) -> PrivacyTier {
        if self.relay_is_proxied() {
            PrivacyTier::Anonymous
        } else {
            PrivacyTier::Relayed
        }
    }

    /// Classe do último endpoint conhecido no store; nada vem do peer.
    pub fn peer_endpoint_class(&self, peer_fp: &str) -> EndpointClass {
        let addr = self
            .store
            .get_peer(peer_fp)
            .ok()
            .flatten()
            .and_then(|p| p.addr)
            .and_then(|a| a.parse::<SocketAddr>().ok());
        classify_endpoint(addr)
    }

    /// Fatos observados que alimentam a política direto-primeiro.
    pub fn adaptive_route_input(&self, peer_fp: &str) -> DirectFirstInput {
        let peer_addr = self
            .store
            .get_peer(peer_fp)
            .ok()
            .flatten()
            .and_then(|p| p.addr);
        let parsed = peer_addr
            .as_deref()
            .and_then(|a| a.parse::<SocketAddr>().ok());
        let (direct_online, relay_online) = {
            let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
            match links.get(peer_fp) {
                Some(l) if l.get_state() == PeerLinkState::Online => (!l.via_relay, l.via_relay),
                _ => (false, false),
            }
        };
        let (direct_failures, failure_span_ms) = {
            let map = self.dial_failures.lock().unwrap_or_else(|e| e.into_inner());
            let (count, first_ms) = map.get(peer_fp).copied().unwrap_or((0, 0));
            let span = if first_ms > 0 {
                crate::identity::now_ms().saturating_sub(first_ms)
            } else {
                0
            };
            (count, span)
        };
        let announce_seen = self.peer_diag(peer_fp).announce_seen_ms > 0;
        let addr_known = parsed.map(|a| a.port() != 0).unwrap_or(false);
        DirectFirstInput {
            endpoint: classify_endpoint(parsed),
            direct_candidate: direct_online || addr_known || announce_seen,
            direct_online,
            relay_online,
            direct_failures,
            failure_span_ms,
            relay_available: relay_allowed(self) || self.peer_relay_enabled(),
            required: required_privacy(&self.privacy_mode()),
        }
    }

    pub fn direct_first_decision(&self, peer_fp: &str) -> DirectFirstDecision {
        decide_direct_first(&self.adaptive_route_input(peer_fp))
    }

    /// `true` quando abrir relay é permitido agora. Runtime e discagem devem
    /// consultar isto antes de `ConnectRelay`; a política não disca sozinha.
    pub fn relay_fallback_ready(&self, peer_fp: &str) -> bool {
        self.direct_first_decision(peer_fp).allow_relay
    }

    fn adaptive_route_candidates_with(
        &self,
        peer_fp: &str,
        policy: DirectFirstDecision,
    ) -> Vec<RouteCandidate> {
        let mut out = Vec::new();
        let rtt = self.peer_rtt_ms(peer_fp);
        let via_relay_now = self.is_peer_via_relay(peer_fp);

        // RTT medido vale para a rota em uso, não para as outras.
        let (direct_latency, relay_latency) = if via_relay_now {
            (None, rtt)
        } else {
            (rtt, None)
        };
        if policy.allow_direct {
            out.push(RouteCandidate {
                kind: RouteKind::DirectP2P,
                privacy: PrivacyTier::Direct,
                metrics: RouteMetrics {
                    latency_ms: direct_latency,
                    ..Default::default()
                },
            });
        }
        if !policy.allow_relay {
            return out;
        }
        if self.peer_relay_enabled()
            && self
                .online_peer_fps()
                .iter()
                .any(|fp| fp != peer_fp && !self.is_peer_via_relay(fp))
        {
            out.push(RouteCandidate {
                kind: RouteKind::ViaPeer,
                privacy: PrivacyTier::Relayed,
                metrics: RouteMetrics::default(),
            });
        }
        if !self.relay_is_disabled() && relay_allowed(self) {
            out.push(RouteCandidate {
                kind: RouteKind::CommunityRelay,
                privacy: self.transit_privacy(),
                metrics: RouteMetrics {
                    latency_ms: relay_latency,
                    ..Default::default()
                },
            });
        }
        if self.tunnel_enabled() && self.peer_proto_v(peer_fp) >= 2 {
            out.push(RouteCandidate {
                kind: RouteKind::Alternate,
                privacy: self.transit_privacy(),
                metrics: RouteMetrics {
                    latency_ms: relay_latency,
                    ..Default::default()
                },
            });
        }
        out
    }

    /// Candidatas construídas só com o que foi observado; rota indisponível
    /// nem entra na lista — e métrica sem medição fica `None`.
    pub fn adaptive_route_candidates(&self, peer_fp: &str) -> Vec<RouteCandidate> {
        let policy = self.direct_first_decision(peer_fp);
        self.adaptive_route_candidates_with(peer_fp, policy)
    }

    /// Rota escolhida pelo Adaptive Delivery para o par, se houver candidata.
    pub fn adaptive_route_pick(&self, peer_fp: &str) -> Option<(RouteKind, RouteScore)> {
        let floor = required_privacy(&self.privacy_mode());
        let cands = self.adaptive_route_candidates(peer_fp);
        select_route(&cands, floor)
            .chosen
            .map(|c| (c.kind, score_candidate(c, floor)))
    }

    /// Retrato completo da decisão para diagnóstico; não abre rota.
    pub fn adaptive_route_report(&self, peer_fp: &str) -> RouteReport {
        let input = self.adaptive_route_input(peer_fp);
        let decision = decide_direct_first(&input);
        let floor = required_privacy(&self.privacy_mode());
        let cands = self.adaptive_route_candidates_with(peer_fp, decision);
        let selected = select_route(&cands, floor);
        RouteReport {
            input,
            decision,
            chosen: selected.chosen.map(|c| (c.kind, score_candidate(c, floor))),
            rejected_unsafe: selected.rejected_unsafe,
        }
    }
}
