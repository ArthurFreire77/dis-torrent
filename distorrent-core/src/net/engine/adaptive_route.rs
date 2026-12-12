// Adaptive Delivery (DI 9.3): pontuação pura de rotas.
// Só métricas observadas: `None` é desconhecido e entra neutro — nunca como
// zero, que faria um dado faltoso parecer a melhor nota possível.
// Privacidade é PISO, não bônus: rota abaixo do piso exigido pelo modo vigente
// é recusada mesmo que seja a mais rápida do conjunto.

use super::*;

/// Piso de privacidade que a rota precisa oferecer, do menos ao mais exigente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PrivacyTier {
    /// Rota direta: o par vê meu IP.
    Direct = 0,
    /// Trânsito por outro par ou relay comunitário: o destino não vê meu IP.
    Relayed = 1,
    /// Trânsito anônimo (proxy/Tor): nem o ponto de trânsito vê meu IP.
    Anonymous = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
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

impl NetworkEngine {
    /// Trânsito de túnel/relay: anônimo quando passa por SOCKS, senão relayado.
    fn transit_privacy(&self) -> PrivacyTier {
        if self.relay_is_proxied() {
            PrivacyTier::Anonymous
        } else {
            PrivacyTier::Relayed
        }
    }

    /// Candidatas construídas só com o que foi observado; rota indisponível
    /// nem entra na lista — e métrica sem medição fica `None`.
    pub fn adaptive_route_candidates(&self, peer_fp: &str) -> Vec<RouteCandidate> {
        let mut out = Vec::new();
        let rtt = self.peer_rtt_ms(peer_fp);
        let via_relay_now = self.is_peer_via_relay(peer_fp);

        // RTT medido vale para a rota em uso, não para as outras.
        let (direct_latency, relay_latency) = if via_relay_now {
            (None, rtt)
        } else {
            (rtt, None)
        };
        out.push(RouteCandidate {
            kind: RouteKind::DirectP2P,
            privacy: PrivacyTier::Direct,
            metrics: RouteMetrics {
                latency_ms: direct_latency,
                ..Default::default()
            },
        });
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

    /// Rota escolhida pelo Adaptive Delivery para o par, se houver candidata.
    pub fn adaptive_route_pick(&self, peer_fp: &str) -> Option<(RouteKind, RouteScore)> {
        let floor = required_privacy(&self.privacy_mode());
        let cands = self.adaptive_route_candidates(peer_fp);
        select_route(&cands, floor)
            .chosen
            .map(|c| (c.kind, score_candidate(c, floor)))
    }
}
