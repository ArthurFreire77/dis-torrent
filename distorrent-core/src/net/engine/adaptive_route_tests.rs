// Testes do Adaptive Delivery: ordenação, empate e recusa de rota insegura.

use super::*;

use super::adaptive_route::{
    classify_endpoint, classify_ip, decide_direct_first, required_privacy, score_candidate,
    select_route, DirectFirstInput, EndpointClass, PrivacyTier, RouteCandidate, RouteKind,
    RouteMetrics, RoutePhase, DIRECT_FALLBACK_MIN_FAILURES, RELAY_FALLBACK_MIN_STALL_MS,
};
use crate::net::relay::MemRelay;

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

// --- Política direto-primeiro (pura) ---

fn base_input() -> DirectFirstInput {
    DirectFirstInput {
        endpoint: EndpointClass::Public,
        direct_candidate: true,
        direct_online: false,
        relay_online: false,
        direct_failures: 0,
        failure_span_ms: 0,
        relay_available: true,
        required: PrivacyTier::Direct,
    }
}

#[test]
fn classificacao_de_endpoint_separa_lan_cgnat_e_publico() {
    assert_eq!(classify_endpoint(None), EndpointClass::Unknown);
    assert_eq!(
        classify_endpoint(Some("127.0.0.1:7000".parse().unwrap())),
        EndpointClass::Loopback
    );
    assert_eq!(
        classify_endpoint(Some("192.168.0.5:7000".parse().unwrap())),
        EndpointClass::Lan
    );
    assert_eq!(
        classify_endpoint(Some("10.1.2.3:7000".parse().unwrap())),
        EndpointClass::Lan
    );
    assert_eq!(
        classify_endpoint(Some("172.16.5.5:7000".parse().unwrap())),
        EndpointClass::Lan
    );
    assert_eq!(
        classify_endpoint(Some("172.32.5.5:7000".parse().unwrap())),
        EndpointClass::Public
    );
    assert_eq!(
        classify_endpoint(Some("100.64.0.1:7000".parse().unwrap())),
        EndpointClass::Cgnat
    );
    assert_eq!(
        classify_endpoint(Some("100.127.255.254:7000".parse().unwrap())),
        EndpointClass::Cgnat
    );
    assert_eq!(
        classify_endpoint(Some("100.128.0.1:7000".parse().unwrap())),
        EndpointClass::Public
    );
    assert_eq!(
        classify_endpoint(Some("169.254.10.10:7000".parse().unwrap())),
        EndpointClass::Lan
    );
    assert_eq!(
        classify_endpoint(Some("8.8.8.8:7000".parse().unwrap())),
        EndpointClass::Public
    );
    assert_eq!(
        classify_endpoint(Some("[::1]:7000".parse().unwrap())),
        EndpointClass::Loopback
    );
    assert_eq!(
        classify_endpoint(Some("[fd00::1]:7000".parse().unwrap())),
        EndpointClass::Lan
    );
    assert_eq!(
        classify_endpoint(Some("[fe80::1]:7000".parse().unwrap())),
        EndpointClass::Lan
    );
    assert_eq!(
        classify_endpoint(Some("[::ffff:192.168.1.9]:7000".parse().unwrap())),
        EndpointClass::Lan
    );
    // Porta 0 não é discável, mesmo com IP válido.
    assert_eq!(
        classify_endpoint(Some("8.8.8.8:0".parse().unwrap())),
        EndpointClass::Unknown
    );
    assert_eq!(
        classify_ip("::ffff:100.64.0.1".parse().unwrap()),
        EndpointClass::Cgnat
    );
}

#[test]
fn sem_falha_direta_o_relay_fica_fechado() {
    let d = decide_direct_first(&base_input());
    assert_eq!(d.phase, RoutePhase::DirectFirst);
    assert!(d.allow_direct);
    assert!(!d.allow_relay);
}

#[test]
fn falha_curta_ainda_espera_o_direto() {
    // 2 falhas não bastam, mesmo com janela longa.
    let mut i = base_input();
    i.direct_failures = DIRECT_FALLBACK_MIN_FAILURES - 1;
    i.failure_span_ms = 600_000;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::DirectRetry);
    assert!(d.allow_direct && !d.allow_relay);

    // 3 falhas em 5 s podem ser DNS/porta errada: ainda não é evidência.
    let mut i = base_input();
    i.direct_failures = DIRECT_FALLBACK_MIN_FAILURES;
    i.failure_span_ms = 5_000;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::DirectRetry);
    assert!(!d.allow_relay);
}

#[test]
fn falhas_persistentes_liberam_o_relay() {
    let mut i = base_input();
    i.direct_failures = DIRECT_FALLBACK_MIN_FAILURES;
    i.failure_span_ms = RELAY_FALLBACK_MIN_STALL_MS;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::RelayFallback);
    assert!(!d.allow_direct);
    assert!(d.allow_relay);
}

#[test]
fn par_local_nunca_usa_relay_como_fallback() {
    for endpoint in [EndpointClass::Lan, EndpointClass::Loopback] {
        let mut i = base_input();
        i.endpoint = endpoint;
        i.direct_failures = 50;
        i.failure_span_ms = 600_000;
        let d = decide_direct_first(&i);
        assert_eq!(d.phase, RoutePhase::LanDirectOnly, "{endpoint:?}");
        assert!(d.allow_direct);
        assert!(!d.allow_relay, "tráfego local não pode sair pelo relay");
    }
}

#[test]
fn modo_somente_direto_ignora_falhas() {
    let mut i = base_input();
    i.relay_available = false;
    i.direct_failures = 50;
    i.failure_span_ms = 600_000;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::RelayDisabled);
    assert!(d.allow_direct);
    assert!(!d.allow_relay);
}

#[test]
fn privacidade_exige_transito() {
    let mut i = base_input();
    i.required = PrivacyTier::Relayed;
    i.endpoint = EndpointClass::Lan;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::PrivacyRequired);
    assert!(!d.allow_direct);
    assert!(d.allow_relay);

    // Sem relay anônimo disponível a política falha fechada: nenhuma rota.
    i.relay_available = false;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::PrivacyRequired);
    assert!(!d.allow_direct);
    assert!(!d.allow_relay);
}

#[test]
fn sessao_direta_ativa_nao_abre_relay() {
    let mut i = base_input();
    i.direct_online = true;
    i.direct_failures = 50;
    i.failure_span_ms = 600_000;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::DirectOnline);
    assert!(d.allow_direct);
    assert!(!d.allow_relay);
}

#[test]
fn relay_ativo_mantem_rota_ate_direto_subir() {
    let mut i = base_input();
    i.relay_online = true;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::RelayActive);
    assert!(d.allow_direct);
    assert!(d.allow_relay);
}

#[test]
fn sem_endpoint_direto_o_relay_e_a_unica_rota() {
    let mut i = base_input();
    i.endpoint = EndpointClass::Unknown;
    i.direct_candidate = false;
    let d = decide_direct_first(&i);
    assert_eq!(d.phase, RoutePhase::NoDirectCandidate);
    assert!(!d.allow_direct);
    assert!(d.allow_relay);
}

// --- Integração com o motor (store, links e contadores reais) ---

fn mk_engine() -> (Arc<NetworkEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(crate::storage::Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = crate::identity::Keypair::generate();
    let engine = NetworkEngine::new(store, kp, "Teste".to_string(), dir.path().to_path_buf());
    engine.set_relay_backend(Arc::new(MemRelay::new()));
    (engine, dir)
}

fn add_peer(engine: &NetworkEngine, fp: &str, addr: Option<&str>) {
    engine
        .store
        .upsert_peer(&crate::storage::PeerRecord {
            fp: fp.to_string(),
            pubkey_hex: String::new(),
            nickname: "Par".to_string(),
            addr: addr.map(str::to_string),
            last_seen: crate::identity::now_ms(),
            origin: "teste".to_string(),
        })
        .unwrap();
}

fn force_failures(engine: &NetworkEngine, fp: &str, count: u32, span_ms: i64) {
    let first = crate::identity::now_ms() - span_ms;
    engine
        .dial_failures
        .lock()
        .unwrap()
        .insert(fp.to_string(), (count, first));
}

fn online_link(via_relay: bool) -> Arc<super::PeerLink> {
    Arc::new(super::PeerLink {
        state: std::sync::Mutex::new(super::PeerLinkState::Online),
        tx: None,
        drop_notify: tokio::sync::Notify::new(),
        via_relay,
        initiator: false,
        since_ms: std::sync::atomic::AtomicI64::new(crate::identity::now_ms()),
    })
}

#[test]
fn motor_libera_relay_so_com_falha_direta_persistente() {
    let (e, _dir) = mk_engine();
    add_peer(&e, "par-publico", Some("203.0.113.9:47000"));
    assert!(!e.relay_fallback_ready("par-publico"));
    assert_eq!(
        e.adaptive_route_pick("par-publico").unwrap().0,
        RouteKind::DirectP2P
    );

    force_failures(&e, "par-publico", 3, RELAY_FALLBACK_MIN_STALL_MS);
    assert!(e.relay_fallback_ready("par-publico"));
    let report = e.adaptive_route_report("par-publico");
    assert_eq!(report.decision.phase, RoutePhase::RelayFallback);
    assert_eq!(report.chosen.unwrap().0, RouteKind::CommunityRelay);
}

#[test]
fn motor_nao_manda_par_lan_para_o_relay() {
    let (e, _dir) = mk_engine();
    add_peer(&e, "par-lan", Some("192.168.0.20:47000"));
    force_failures(&e, "par-lan", 50, 600_000);
    assert!(!e.relay_fallback_ready("par-lan"));
    let report = e.adaptive_route_report("par-lan");
    assert_eq!(report.decision.phase, RoutePhase::LanDirectOnly);
    assert_eq!(report.chosen.unwrap().0, RouteKind::DirectP2P);
}

#[test]
fn motor_usa_relay_quando_nao_ha_endpoint_direto() {
    let (e, _dir) = mk_engine();
    add_peer(&e, "par-sem-endereco", None);
    assert!(!e.adaptive_route_input("par-sem-endereco").direct_candidate);
    assert!(e.relay_fallback_ready("par-sem-endereco"));
    assert_eq!(
        e.adaptive_route_pick("par-sem-endereco").unwrap().0,
        RouteKind::CommunityRelay
    );
}

#[test]
fn anuncio_visto_conta_como_endpoint_direto() {
    let (e, _dir) = mk_engine();
    e.diag_update("par-anunciado", |d| {
        d.announce_seen_ms = crate::identity::now_ms()
    });
    assert!(e.adaptive_route_input("par-anunciado").direct_candidate);
    assert!(!e.relay_fallback_ready("par-anunciado"));
}

#[test]
fn sessao_direta_ativa_bloqueia_relay_mesmo_com_falhas() {
    let (e, _dir) = mk_engine();
    add_peer(&e, "par-online", Some("203.0.113.9:47000"));
    force_failures(&e, "par-online", 50, 600_000);
    e.links
        .lock()
        .unwrap()
        .insert("par-online".to_string(), online_link(false));
    assert_eq!(
        e.direct_first_decision("par-online").phase,
        RoutePhase::DirectOnline
    );
    assert!(!e.relay_fallback_ready("par-online"));
}

#[test]
fn modo_somente_direto_nao_abre_relay_com_falhas() {
    let (e, _dir) = mk_engine();
    add_peer(&e, "par-publico", Some("203.0.113.9:47000"));
    force_failures(&e, "par-publico", 50, 600_000);
    e.relay_disabled
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(!e.relay_fallback_ready("par-publico"));
    assert_eq!(
        e.adaptive_route_pick("par-publico").unwrap().0,
        RouteKind::DirectP2P
    );
}

#[test]
fn privacidade_proxy_exige_relay_e_falha_fechado_sem_proxy() {
    let (e, _dir) = mk_engine();
    add_peer(&e, "par-publico", Some("203.0.113.9:47000"));
    e.store.kv_set("privacy.mode", "proxy").unwrap();
    assert!(!e.relay_fallback_ready("par-publico"));
    assert!(e.adaptive_route_pick("par-publico").is_none());

    e.relay_proxied
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(e.relay_fallback_ready("par-publico"));
    assert_eq!(
        e.adaptive_route_pick("par-publico").unwrap().0,
        RouteKind::CommunityRelay
    );
}

#[test]
fn relay_ativo_continua_enquanto_o_direto_nao_sobe() {
    let (e, _dir) = mk_engine();
    add_peer(&e, "par-relay", Some("203.0.113.9:47000"));
    e.links
        .lock()
        .unwrap()
        .insert("par-relay".to_string(), online_link(true));
    let d = e.direct_first_decision("par-relay");
    assert_eq!(d.phase, RoutePhase::RelayActive);
    assert!(d.allow_direct);
    assert!(d.allow_relay);
}
