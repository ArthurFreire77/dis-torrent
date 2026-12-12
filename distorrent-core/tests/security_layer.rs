use distorrent_core::{antispam, identity::Keypair, moderation, names, protocol::MessageEnvelope};
use std::sync::Arc;

#[test]
fn mitm_nao_forja_mensagem() {
    let alice = Keypair::generate();
    let mallory = Keypair::generate();
    let env = MessageEnvelope::new(&alice, "convX", "segredo");
    let mut forged = env.clone();
    forged.sig = mallory.sign(&distorrent_core::protocol::message_sign_bytes(
        &env.id,
        &env.conv_id,
        &env.author_fp,
        &env.body,
        env.ts,
    ));
    assert!(!forged.verify_with_pubkey(&alice.public_hex()));
    assert!(!distorrent_core::identity::fingerprint_matches(
        &env.author_fp,
        &mallory.public_hex()
    ));
    assert!(env.verify_with_pubkey(&alice.public_hex()));
}

#[test]
fn handshake_transcript_amarrado_a_nonces_e_chaves() {
    let t1 = distorrent_core::protocol::handshake_transcript(
        "aa", &[1u8; 32], &[1u8; 16], "bb", &[2u8; 32], &[2u8; 16],
    );
    let t2 = distorrent_core::protocol::handshake_transcript(
        "aa", &[1u8; 32], &[9u8; 16], "bb", &[2u8; 32], &[2u8; 16],
    );
    assert_ne!(t1, t2);
    let a = Keypair::generate();
    let sig = a.sign(&t1);
    assert!(Keypair::verify(&a.public_hex(), &t1, &sig).unwrap());
    assert!(!Keypair::verify(&a.public_hex(), &t2, &sig).unwrap());
}

#[test]
fn replay_e_duplicada_barrados() {
    let mut dup = antispam::DuplicateDetector::with_window_secs(60);
    assert!(!dup.check("fpA", "oi", 1000));
    assert!(dup.check("fpA", "oi", 2000));
    assert!(!dup.check("fpB", "oi", 3000));
}

#[test]
fn fingerprint_bind_and_pubkey_swap_rejected() {
    use distorrent_core::identity::{fingerprint_matches, fingerprint_of_pubkey_hex};
    use distorrent_core::storage::{PeerRecord, Store};

    // 1) Fingerprint é função determinística da pubkey e do esquema legado.
    let alice = Keypair::generate();
    let mallory = Keypair::generate();
    let fp = alice.fingerprint();
    assert_eq!(fp, fingerprint_of_pubkey_hex(&alice.public_hex()));
    assert!(fingerprint_matches(&fp, &alice.public_hex()));
    assert!(!fingerprint_matches(&fp, &mallory.public_hex()));

    // 2) O envelope assinado por Mallory não passa como Alice (auto-atestação
    //    não vale: o receptor verifica contra a pubkey da sessão).
    let env = MessageEnvelope::new(&alice, "c1", "oi");
    assert!(!env.verify_with_pubkey(&mallory.public_hex()));
    let mut forjado = env.clone();
    forjado.author_fp = mallory.fingerprint();
    forjado.sig = mallory.sign(&distorrent_core::protocol::message_sign_bytes(
        &forjado.id,
        &forjado.conv_id,
        &forjado.author_fp,
        &forjado.body,
        forjado.ts,
    ));
    assert!(!forjado.verify_with_pubkey(&alice.public_hex()));

    // 3) Um peer conhecido NÃO troca de pubkey para o mesmo fingerprint.
    let store = Store::open_in_memory().unwrap();
    let p = PeerRecord {
        fp: fp.clone(),
        pubkey_hex: alice.public_hex(),
        nickname: "alice".into(),
        addr: None,
        last_seen: 1,
        origin: "handshake".into(),
    };
    store.upsert_peer(&p).unwrap();
    let ataque = PeerRecord {
        pubkey_hex: mallory.public_hex(),
        ..p.clone()
    };
    let err = store.upsert_peer(&ataque).unwrap_err();
    assert!(err.to_string().contains("pubkey diferente"), "erro: {err}");
    assert_eq!(
        store.get_peer(&fp).unwrap().unwrap().pubkey_hex,
        alice.public_hex()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn handshake_recusa_pubkey_trocada_para_mesmo_fp() {
    use distorrent_core::net::transport::handshake_stream;
    use std::sync::Arc;

    let bob = Arc::new(Keypair::generate());
    let mallory = Arc::new(Keypair::generate());
    let fp_alice = Keypair::generate().fingerprint();
    let (client, server) = tokio::io::duplex(1 << 16);

    // O RESPONDENTE usa a chave de Mallory mas se anuncia como "Alice"
    // (fp_vítima). O iniciador tem de derrubar no `verify_hello` do HelloAck.
    let m = mallory.clone();
    let fp_forjado = fp_alice.clone();
    let servidor = tokio::spawn(async move {
        let _ = handshake_stream(server, m, "alice", 0, false, Some(fp_forjado)).await;
    });
    let res = handshake_stream(client, bob, "bob", 0, true, None).await;
    let err = match res {
        Ok(hs) => panic!(
            "handshake aceitou pubkey que não deriva o fingerprint anunciado (peer {})",
            hs.peer_fp
        ),
        Err(e) => e,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("identidade forjada") || msg.contains("fingerprint"),
        "erro inesperado (esperava rejeição de identidade): {msg}"
    );
    let _ = servidor.await;
}

#[test]
fn spoof_de_autoria_nao_passa_pelo_peer_da_sessao() {
    // Regra do motor: `author_fp` tem de ser o peer autenticado da conexão.
    // Aqui provamos que o par (author_fp, pubkey da sessão) não fecha quando
    // alguém tenta assinar por outro autor.
    let alice = Keypair::generate();
    let bob = Keypair::generate();
    let mallory = Keypair::generate();
    let mut env = MessageEnvelope::new(&alice, "conv", "sou o alice");
    env.author_fp = mallory.fingerprint();
    // Assinado pelo autor declarado (Mallory): fingerprint bate, mas quem
    // assinou não é o peer autenticado da sessão.
    env.sig = mallory.sign(&distorrent_core::protocol::message_sign_bytes(
        &env.id,
        &env.conv_id,
        &env.author_fp,
        &env.body,
        env.ts,
    ));
    assert!(env.verify_with_pubkey(&mallory.public_hex()));
    assert!(!env.verify_with_pubkey(&bob.public_hex()));
    assert_ne!(env.author_fp, bob.fingerprint());
}

#[test]
fn spoof_de_nome_barrado() {
    let p = names::NamePolicy::for_kind(names::NameKind::User);
    assert!(!names::validate_name(names::NameKind::User, "аdmin", &[], &p).ok);
    assert!(!names::validate_name(names::NameKind::User, "Moderador Storm", &[], &p).ok);
    assert!(!names::validate_name(names::NameKind::User, "ana\u{200B}", &["ana".into()], &p).ok);
    let r = names::validate_name(names::NameKind::User, "marc0s", &["marcos".into()], &p);
    assert!(!r.ok);
    let ok = names::validate_name(names::NameKind::User, "  Ana Souza  ", &[], &p);
    assert!(ok.ok);
    assert_eq!(ok.normalized, "Ana Souza");
}

#[test]
fn flood_gate_via_engine_state() {
    let mut r = antispam::RateLimiter::with_params(10, 10);
    for _ in 0..10 {
        assert!(r.check("peer").is_none());
    }
    assert!(r.check("peer").is_some());
}

#[test]
fn links_gate() {
    assert!(matches!(
        antispam::check_links("clica https://iplogger.org/x", &[]),
        antispam::LinkVerdict::Malicious(_)
    ));
    let ctx_med = antispam::InboundCtx {
        level: antispam::SpamLevel::Medium,
        trust: antispam::Trust::New,
        shadow_banned: false,
        extra_blocked_domains: &[],
        pow_required: false,
        pow_ok: true,
    };
    assert!(matches!(
        antispam::decide_inbound("veja https://bit.ly/x", &ctx_med),
        antispam::Verdict::Warn(_)
    ));
    let ctx_high = antispam::InboundCtx {
        level: antispam::SpamLevel::High,
        ..ctx_med
    };
    assert!(matches!(
        antispam::decide_inbound("veja https://bit.ly/x", &ctx_high),
        antispam::Verdict::Drop(_)
    ));
}

#[test]
fn regras_do_servidor_e_auditoria() {
    let mut rules = moderation::ServerRules::fresh("srv1");
    rules.spam_level = "high".into();
    rules.banned_words = vec!["vazou".into()];
    rules.blocked_domains = vec!["evil.gg".into()];
    assert!(moderation::check_text_against_rules("isso vazou ontem", &rules).is_some());
    assert!(moderation::check_text_against_rules("https://evil.gg/a", &rules).is_some());
    assert!(moderation::check_text_against_rules("https://bit.ly/a", &rules).is_some());
    assert!(moderation::check_text_against_rules("bom dia", &rules).is_none());

    assert!(moderation::can_ban(true, false, 0));
    assert!(!moderation::can_ban(false, false, 0));
    assert!(moderation::can_ban(false, false, moderation::PERM_BAN));

    let a = moderation::AuditEntry::new("srv1", "mod", "ban", "alvo", "<img src=x> flood");
    let b = moderation::AuditEntry::new("srv1", "mod", "ban", "alvo", "flood");
    assert!(!a.reason.contains('<'));
    assert_ne!(a.id, b.id);
}

#[test]
fn store_v5_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sec.db");
    let mk = || distorrent_core::storage::Store::open(&path).unwrap();
    {
        let s = mk();
        let mut rules = moderation::ServerRules::fresh("srv9");
        rules.banned_words = vec!["x".into()];
        rules.moderators = vec!["modfp".into()];
        s.set_server_rules(&rules).unwrap();
        s.append_audit(&moderation::AuditEntry::new(
            "srv9", "owner", "ban", "t", "spam",
        ))
        .unwrap();
        let (trust, score, _) = s.bump_reputation("fpZ", -50, true).unwrap();
        assert_eq!(trust, "banned");
        assert!(score < 0);
        s.file_report("r1", "rep", "fpZ", "srv9", "enchendo <b>o saco</b>")
            .unwrap();
        assert_eq!(s.open_reports_for("fpZ").unwrap().len(), 1);
        s.resolve_report("r1", "actioned").unwrap();
        assert!(s.open_reports_for("fpZ").unwrap().is_empty());
    }
    {
        let s = mk();
        let rules = s.get_server_rules("srv9").unwrap();
        assert_eq!(rules.banned_words, vec!["x".to_string()]);
        assert_eq!(s.list_audit("srv9", 10).unwrap().len(), 1);
        let (trust, _, reports) = s.get_reputation("fpZ").unwrap();
        assert_eq!(trust, "banned");
        assert_eq!(reports, 1);
    }
}

use distorrent_core::net::engine::{EngineEvent, NetworkEngine};
use distorrent_core::storage::Store;
use tempfile::TempDir;

fn spawn(nick: &str) -> (Arc<NetworkEngine>, Arc<Store>, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = Keypair::generate();
    let engine = NetworkEngine::new(
        store.clone(),
        kp,
        nick.to_string(),
        dir.path().to_path_buf(),
    );
    engine.start_with_discovery(false).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(150));
    (engine, store, dir)
}

async fn wait_event(
    rx: &mut tokio::sync::broadcast::Receiver<EngineEvent>,
    matches: impl Fn(&EngineEvent) -> bool,
    timeout: std::time::Duration,
) -> EngineEvent {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(!remaining.is_zero(), "timeout esperando evento");
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Ok(ev)) if matches(&ev) => return ev,
            Ok(Ok(_)) => continue,
            Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => continue,
            Ok(Err(e)) => panic!("erro no canal de eventos: {e}"),
            Err(_) => panic!("timeout esperando evento"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e2e_mensagem_valida_entrega_e_flood_nao_mata_sessao() {
    let (a, _sa, _da) = spawn("alice");
    let (b, sb, _db) = spawn("bob");
    let mut ev_a = a.subscribe();
    let mut ev_b = b.subscribe();

    let fpa = a.identity().fingerprint.clone();
    let fpb = b.identity().fingerprint.clone();
    let addr_b: std::net::SocketAddr = format!("127.0.0.1:{}", b.listen_port()).parse().unwrap();
    a.add_manual_peer(addr_b, Some(fpb.clone()));
    wait_event(
        &mut ev_a,
        |e| matches!(e, EngineEvent::PeerOnline { .. }),
        std::time::Duration::from_secs(10),
    )
    .await;
    wait_event(
        &mut ev_b,
        |e| matches!(e, EngineEvent::PeerOnline { .. }),
        std::time::Duration::from_secs(10),
    )
    .await;

    a.friend_request(&fpb).unwrap();
    wait_event(
        &mut ev_b,
        |e| matches!(e, EngineEvent::FriendRequestIn { fp, .. } if fp == &fpa),
        std::time::Duration::from_secs(10),
    )
    .await;
    b.friend_respond(&fpa, true).unwrap();
    wait_event(
        &mut ev_a,
        |e| matches!(e, EngineEvent::FriendAccepted { fp, .. } if fp == &fpb),
        std::time::Duration::from_secs(10),
    )
    .await;

    let conv = a.open_dm(&fpb, "bob").unwrap();
    let stored = a.send_dm(&conv.id, "olá, mensagem legítima").unwrap();
    assert_eq!(stored.status, "sent");
    let got = wait_event(
        &mut ev_b,
        |e| matches!(e, EngineEvent::MessageNew(m) if m.body == "olá, mensagem legítima"),
        std::time::Duration::from_secs(10),
    )
    .await;
    assert!(matches!(got, EngineEvent::MessageNew(_)));

    // Amigos têm teto de 40/10s; estranhos, 10/10s. Passar do teto de amigo
    // prova que o flood derruba reputação sem matar a sessão.
    for i in 0..45 {
        let _ = a
            .send_dm(&conv.id, &format!("flood-msg-{i}-conteudo-unico-{i}"))
            .ok();
    }
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let (_trust, score, _) = sb.get_reputation(&fpa).unwrap();
    assert!(score < 0, "flood deve derrubar reputação, score={score}");

    tokio::time::sleep(std::time::Duration::from_millis(9500)).await;
    let conv_b = b.open_dm(&fpa, "alice").unwrap();
    let _ = b.send_dm(&conv_b.id, "sessão viva após flood").unwrap();
    let got2 = wait_event(
        &mut ev_a,
        |e| matches!(e, EngineEvent::MessageNew(m) if m.body == "sessão viva após flood"),
        std::time::Duration::from_secs(10),
    )
    .await;
    assert!(matches!(got2, EngineEvent::MessageNew(_)));

    let _ = a.send_dm(&conv.id, "clica https://grabify.link/xyz").ok();
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let inbox_b = b.messages(&conv_b.id);
    assert!(
        inbox_b.iter().all(|m| !m.body.contains("grabify")),
        "link malicioso não pode chegar ao receptor"
    );
    let _ = b.send_dm(&conv_b.id, "ping final").unwrap();
    let got3 = wait_event(
        &mut ev_a,
        |e| matches!(e, EngineEvent::MessageNew(m) if m.body == "ping final"),
        std::time::Duration::from_secs(10),
    )
    .await;
    assert!(matches!(got3, EngineEvent::MessageNew(_)));
}

#[test]
fn auditoria_exige_dono_ou_moderador_e_pagina_por_cursor() {
    use std::sync::Arc as StdArc;

    let dir = tempfile::tempdir().unwrap();
    let store = StdArc::new(Store::open(&dir.path().join("audit.db")).unwrap());
    let owner = NetworkEngine::new(
        store.clone(),
        Keypair::generate(),
        "dono".into(),
        dir.path().to_path_buf(),
    );
    let cid = owner
        .create_community("srv-auditoria", &["geral".into()])
        .unwrap();

    for i in 0..5 {
        store
            .append_audit(&moderation::AuditEntry::new(
                &cid,
                &owner.identity().fingerprint,
                "ban",
                &format!("alvo{i}"),
                "spam",
            ))
            .unwrap();
    }

    // Dono lê com limite aplicado.
    let p1 = owner.audit_list(&cid, 2, None, None).unwrap();
    assert_eq!(p1.len(), 2);

    // Ordenação determinística: created_at DESC, id DESC.
    for w in p1.windows(2) {
        assert!(
            (w[0].created_at, &w[0].id) > (w[1].created_at, &w[1].id),
            "ordem esperada created_at DESC, id DESC"
        );
    }

    // Cursor exclusivo: paginar até o fim não pula nem duplica.
    let full = owner.audit_list(&cid, 500, None, None).unwrap();
    assert_eq!(full.len(), 5);
    let mut seen: Vec<moderation::AuditEntry> = Vec::new();
    let mut cursor: Option<(i64, String)> = None;
    loop {
        let page = match &cursor {
            Some((ts, id)) => owner.audit_list(&cid, 2, Some(*ts), Some(id)).unwrap(),
            None => owner.audit_list(&cid, 2, None, None).unwrap(),
        };
        let fim = page.len() < 2;
        seen.extend(page);
        if fim {
            break;
        }
        let last = seen.last().unwrap().clone();
        cursor = Some((last.created_at, last.id));
    }
    let ids_vistos: Vec<&str> = seen.iter().map(|e| e.id.as_str()).collect();
    let ids_completos: Vec<&str> = full.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids_vistos, ids_completos,
        "paginação deve reproduzir a lista inteira"
    );

    // Cursor incompleto é recusado na fronteira de dados.
    assert!(store.list_audit_page(&cid, 10, Some(1), None).is_err());

    // Moderador listado em server_rules lê.
    let dir_mod = tempfile::tempdir().unwrap();
    let kp_mod = Keypair::generate();
    let fp_mod = kp_mod.fingerprint();
    let moderator = NetworkEngine::new(
        store.clone(),
        kp_mod,
        "moderador".into(),
        dir_mod.path().to_path_buf(),
    );
    let mut rules = owner.server_rules_get(&cid).unwrap();
    rules.moderators.push(fp_mod);
    owner.server_rules_set(rules).unwrap();
    assert!(moderator.audit_list(&cid, 10, None, None).is_ok());

    // Membro comum/estranho recebe erro honesto, mesmo com comunidade conhecida.
    let dir_out = tempfile::tempdir().unwrap();
    let outsider = NetworkEngine::new(
        store,
        Keypair::generate(),
        "comum".into(),
        dir_out.path().to_path_buf(),
    );
    let err = outsider.audit_list(&cid, 10, None, None).unwrap_err();
    assert!(
        err.to_string().contains("sem permissão"),
        "erro real: {err}"
    );
    assert!(outsider
        .audit_list("comunidade-inexistente", 10, None, None)
        .is_err());
}
