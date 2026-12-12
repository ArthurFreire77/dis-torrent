// Testes do Adaptive Delivery: ordenação, empate e recusa de rota insegura.

use super::adaptive_route::{
    required_privacy, score_candidate, select_route, PrivacyTier, RouteCandidate, RouteKind,
    RouteMetrics,
};

fn cand(kind: RouteKind, privacy: PrivacyTier, latency_ms: Option<u64>) -> RouteCandidate {
    RouteCandidate {
        kind,
        privacy,
        metrics: RouteMetrics {
            latency_ms,
            ..Default::default()
        },
    }
}

fn tier_u(c: &PrivacyTier) -> u8 {
    *c as u8
}

#[test]
fn menor_latencia_vence_quando_privacidade_empata() {
    let cands = [
        cand(RouteKind::DirectP2P, PrivacyTier::Direct, Some(900)),
        cand(RouteKind::CommunityRelay, PrivacyTier::Direct, Some(40)),
    ];
    let d = select_route(&cands, PrivacyTier::Direct);
    assert_eq!(d.chosen.unwrap().kind, RouteKind::CommunityRelay);
    assert_eq!(d.rejected_unsafe, 0);
}

#[test]
fn rota_que_viola_piso_de_privacidade_e_recusada_mesmo_mais_rapida() {
    let cands = [
        cand(RouteKind::DirectP2P, PrivacyTier::Direct, Some(5)),
        cand(RouteKind::CommunityRelay, PrivacyTier::Relayed, Some(900)),
        cand(RouteKind::Alternate, PrivacyTier::Anonymous, Some(1_500)),
    ];
    // Modo full: só rota anônima vale, nem que seja a mais lenta.
    let d = select_route(&cands, PrivacyTier::Anonymous);
    assert_eq!(d.chosen.unwrap().kind, RouteKind::Alternate);
    assert_eq!(d.rejected_unsafe, 2);

    // Modo proxy: direto sai, o resto compete.
    let d = select_route(&cands, PrivacyTier::Relayed);
    assert_eq!(d.chosen.unwrap().kind, RouteKind::CommunityRelay);
    assert_eq!(d.rejected_unsafe, 1);
}

#[test]
fn pisos_do_modo_de_privacidade() {
    assert_eq!(required_privacy("normal"), PrivacyTier::Direct);
    assert_eq!(required_privacy("encrypted"), PrivacyTier::Direct);
    assert_eq!(required_privacy("proxy"), PrivacyTier::Relayed);
    assert_eq!(required_privacy("full"), PrivacyTier::Anonymous);
    assert!(tier_u(&required_privacy("full")) > tier_u(&required_privacy("proxy")));
}

#[test]
fn empate_total_fica_com_a_primeira_candidata() {
    // Sem nenhuma métrica observada: ambas neutras, nota igual.
    let cands = [
        cand(RouteKind::DirectP2P, PrivacyTier::Direct, None),
        cand(RouteKind::CommunityRelay, PrivacyTier::Direct, None),
    ];
    let d = select_route(&cands, PrivacyTier::Direct);
    assert_eq!(d.chosen.unwrap().kind, RouteKind::DirectP2P);
    assert_eq!(
        score_candidate(&cands[0], PrivacyTier::Direct),
        score_candidate(&cands[1], PrivacyTier::Direct)
    );
}

#[test]
fn sem_candidata_valida_devolve_nada() {
    let cands = [cand(RouteKind::DirectP2P, PrivacyTier::Direct, Some(10))];
    let d = select_route(&cands, PrivacyTier::Anonymous);
    assert!(d.chosen.is_none());
    assert_eq!(d.rejected_unsafe, 1);
}

#[test]
fn dado_desconhecido_nao_vira_zero() {
    // A rota sem dado de latência NÃO pode parecer melhor que a medida ruim:
    // desconhecido entra neutro e perde da latência boa medida.
    let medida_boa = cand(RouteKind::DirectP2P, PrivacyTier::Direct, Some(10));
    let desconhecida = cand(RouteKind::ViaPeer, PrivacyTier::Direct, None);
    assert!(
        score_candidate(&medida_boa, PrivacyTier::Direct).total
            > score_candidate(&desconhecida, PrivacyTier::Direct).total
    );
}

#[test]
fn bonus_de_privacidade_so_quando_piso_exigido() {
    // Modo normal: relay não ganha da direta só por "ser mais privado".
    let normal = [
        cand(RouteKind::DirectP2P, PrivacyTier::Direct, None),
        cand(RouteKind::CommunityRelay, PrivacyTier::Relayed, None),
    ];
    assert_eq!(
        score_candidate(&normal[0], PrivacyTier::Direct).total,
        score_candidate(&normal[1], PrivacyTier::Direct).total
    );
    // Modo anônimo: entre duas rotas que passam no piso, a mais privada leva.
    let anon = [
        cand(RouteKind::CommunityRelay, PrivacyTier::Relayed, None),
        cand(RouteKind::Alternate, PrivacyTier::Anonymous, None),
    ];
    assert!(
        score_candidate(&anon[1], PrivacyTier::Anonymous).total
            > score_candidate(&anon[0], PrivacyTier::Anonymous).total
    );
}
