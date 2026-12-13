use super::*;
use crate::net::vtunnel::LinkHealth;
use crate::storage::Store;
use std::sync::Arc;

pub(super) fn mk_engine(nick: &str) -> (Arc<NetworkEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = Keypair::generate();
    let e = NetworkEngine::new(store, kp, nick.to_string(), dir.path().to_path_buf());
    (e, dir)
}

fn instala_link(e: &Arc<NetworkEngine>, peer: &str, via_relay: bool, since_ms: i64) {
    e.links.lock().unwrap().insert(
        peer.to_string(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: None,
            drop_notify: Notify::new(),
            via_relay,
            initiator: false,
            since_ms: std::sync::atomic::AtomicI64::new(since_ms),
        }),
    );
}

fn estado_do_link(e: &Arc<NetworkEngine>, peer: &str) -> Option<PeerLinkState> {
    e.links.lock().unwrap().get(peer).map(|l| l.get_state())
}

#[test]
fn peer_sem_registro_nao_conta_como_vivo() {
    let (e, _d) = mk_engine("vida-novo");
    assert!(!e.peer_alive("peer-sem-diag"));
}

#[test]
fn link_recem_online_tem_graca_para_o_primeiro_frame() {
    let (e, _d) = mk_engine("vida-graca");
    let agora = crate::identity::now_ms();
    instala_link(&e, "peer-novo", false, agora);
    e.diag_update("peer-novo", |d| {
        d.last_rx_ms = 0;
        d.last_direct_ok_ms = agora;
    });
    assert!(e.peer_alive("peer-novo"), "recém-online dentro da carência");

    let velho = agora - (FIRST_FRAME_GRACE.as_millis() as i64) - 1_000;
    instala_link(&e, "peer-mudo", false, velho);
    e.diag_update("peer-mudo", |d| {
        d.last_rx_ms = 0;
        d.last_direct_ok_ms = velho;
    });
    assert!(
        !e.peer_alive("peer-mudo"),
        "passou a carência sem um frame: não está vivo"
    );
}

#[test]
fn frame_recente_mantem_vivo_e_frame_antigo_derruba() {
    let (e, _d) = mk_engine("vida-janela");
    let agora = crate::identity::now_ms();
    instala_link(&e, "peer-ok", true, agora - 600_000);
    e.diag_update("peer-ok", |d| d.last_rx_ms = agora);
    assert!(e.peer_alive("peer-ok"));

    // Três keepalives de relay (20 s) sem nada: aí sim é zumbi.
    let velho = agora - (RELAY_PING_INTERVAL.as_millis() as i64) * 3 - 1_000;
    instala_link(&e, "peer-zumbi", true, agora - 600_000);
    e.diag_update("peer-zumbi", |d| d.last_rx_ms = velho);
    assert!(!e.peer_alive("peer-zumbi"));
}

#[test]
fn peer_sem_link_nao_e_conectado() {
    let (e, _d) = mk_engine("vida-link");
    assert_eq!(e.peer_state("ninguem"), NetworkState::Disconnected);
}

#[test]
fn link_online_sem_ack_com_outbox_preso_e_derrubado() {
    let (e, _d) = mk_engine("vida-meio-aberto");
    let peer = "peer-meio-aberto";
    let agora = crate::identity::now_ms();

    let link = Arc::new(PeerLink {
        state: StdMutex::new(PeerLinkState::Online),
        tx: None,
        drop_notify: Notify::new(),
        via_relay: true,
        initiator: false,
        since_ms: std::sync::atomic::AtomicI64::new(crate::identity::now_ms()),
    });
    e.links.lock().unwrap().insert(peer.to_string(), link);

    let velho = agora - 600_000;
    e.diag_update(peer, |d| {
        d.last_rx_ms = agora;
        d.last_ack_ms = velho;
    });

    let conv = e
        .store
        .ensure_dm_conversation(&e.identity.fingerprint, peer, "MeioAberto")
        .unwrap();
    let env = MessageEnvelope::new(&e.keypair, &conv.id, "preso");
    e.store.insert_message(&env, "out", "sending").unwrap();
    e.store.enqueue_outbox(&env.id, peer).unwrap();
    assert_eq!(e.store.outbox_len_for_peer(peer), 1);

    e.reap_half_open_links();

    let estado = e.links.lock().unwrap().get(peer).map(|l| l.get_state());
    assert_ne!(
        estado,
        Some(PeerLinkState::Online),
        "link sem confirmação de dados não pode continuar Online"
    );
    assert_eq!(e.store.outbox_len_for_peer(peer), 1);
}

#[test]
fn link_ocioso_sem_ack_nao_e_derrubado() {
    let (e, _d) = mk_engine("vida-ocioso");
    let peer = "peer-ocioso";
    let link = Arc::new(PeerLink {
        state: StdMutex::new(PeerLinkState::Online),
        tx: None,
        drop_notify: Notify::new(),
        via_relay: true,
        initiator: false,
        since_ms: std::sync::atomic::AtomicI64::new(crate::identity::now_ms()),
    });
    e.links.lock().unwrap().insert(peer.to_string(), link);
    // Recebendo keepalive (rx fresco), sem nenhum ack: não é link morto nem
    // meio-aberto — o reaper por ack não pode derrubar quem só está ocioso.
    e.diag_update(peer, |d| {
        d.last_rx_ms = crate::identity::now_ms();
        d.last_ack_ms = 0;
    });

    e.reap_half_open_links();

    let estado = e.links.lock().unwrap().get(peer).map(|l| l.get_state());
    assert_eq!(estado, Some(PeerLinkState::Online));
}

#[test]
fn sessao_nova_com_outbox_nao_e_derrubada_na_hora() {
    let (e, _d) = mk_engine("vida-nova-outbox");
    let peer = "peer-novo-outbox";
    let link = Arc::new(PeerLink {
        state: StdMutex::new(PeerLinkState::Online),
        tx: None,
        drop_notify: Notify::new(),
        via_relay: true,
        initiator: false,
        since_ms: std::sync::atomic::AtomicI64::new(crate::identity::now_ms()),
    });
    e.links.lock().unwrap().insert(peer.to_string(), link);
    e.diag_update(peer, |d| {
        d.last_rx_ms = 0;
        d.last_ack_ms = 0;
    });

    let conv = e
        .store
        .ensure_dm_conversation(&e.identity.fingerprint, peer, "Novo")
        .unwrap();
    let env = MessageEnvelope::new(&e.keypair, &conv.id, "recém-enviada");
    e.store.insert_message(&env, "out", "sent").unwrap();
    e.store.enqueue_outbox(&env.id, peer).unwrap();

    e.reap_half_open_links();

    let estado = e.links.lock().unwrap().get(peer).map(|l| l.get_state());
    assert_eq!(
        estado,
        Some(PeerLinkState::Online),
        "sessão nova precisa do prazo completo antes de ser acusada"
    );
}

#[test]
fn tunel_mais_velho_que_a_sessao_nao_carrega_frame() {
    // O peer reiniciou: a sessão de transporte é nova mas o túnel daqui ficou
    // do handshake antigo. Se ele carregar, o Ack é selado numa chave que
    // ninguém mais tem e a mensagem fica "pending" para sempre.
    let (e, _d) = mk_engine("tunel-orfao");
    let peer = "peer-tunel-orfao";
    let agora = crate::identity::now_ms();
    e.store.set_friend(peer, "Orfao", "accepted").unwrap();
    e.links.lock().unwrap().insert(
        peer.to_string(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: None,
            drop_notify: Notify::new(),
            via_relay: true,
            initiator: false,
            since_ms: std::sync::atomic::AtomicI64::new(agora + 1_000),
        }),
    );
    {
        let mut map = e.tunnel_sessions.lock().unwrap();
        map.insert(
            peer.to_string(),
            TunnelSession::new(peer.to_string(), [21u8; 32]),
        );
        // O túnel nasceu antes da sessão de transporte.
        map.get_mut(peer).unwrap().created_ms = agora - 5_000;
    }
    e.diag_update(peer, |d| {
        d.last_rx_ms = agora;
        d.tunnel_up = true;
    });

    assert!(
        !e.tunnel_should_carry(peer),
        "túnel mais velho que a sessão não pode carregar frame"
    );
    assert!(
        e.tunnel_is_stale(peer),
        "e precisa ser descartado na manutenção"
    );

    e.tunnel_maintain(peer);
    assert!(
        !e.tunnel_established(peer),
        "manutenção obrigatória: o túnel órfão tem de sair"
    );
}

#[test]
fn jitter_nao_derruba_link_vivo() {
    let (e, _d) = mk_engine("vida-jitter");
    let peer = "peer-jitter";
    let agora = crate::identity::now_ms();
    instala_link(&e, peer, false, agora - 60_000);
    // 18 s sem frame: dentro de dois keepalives diretos (10 s cada).
    e.diag_update(peer, |d| d.last_rx_ms = agora - 18_000);

    assert_eq!(e.link_health(peer), LinkHealth::Alive);
    e.reap_half_open_links();
    assert_eq!(
        estado_do_link(&e, peer),
        Some(PeerLinkState::Online),
        "jitter/pong atrasado não pode derrubar link vivo"
    );
}

#[test]
fn suspeita_nao_basta_para_derrubar() {
    let (e, _d) = mk_engine("vida-suspeita");
    let peer = "peer-suspeita";
    let agora = crate::identity::now_ms();
    instala_link(&e, peer, false, agora - 60_000);
    e.diag_update(peer, |d| d.last_rx_ms = agora - 25_000);

    assert_eq!(e.link_health(peer), LinkHealth::Suspect);
    e.reap_half_open_links();
    assert_eq!(
        estado_do_link(&e, peer),
        Some(PeerLinkState::Online),
        "suspeita só vira morte depois de três keepalives"
    );
}

#[test]
fn link_direto_mudo_alem_de_tres_keepalives_e_derrubado() {
    let (e, _d) = mk_engine("vida-morto");
    let peer = "peer-morto";
    let agora = crate::identity::now_ms();
    instala_link(&e, peer, false, agora - 120_000);
    e.diag_update(peer, |d| d.last_rx_ms = agora - 35_000);

    assert_eq!(e.link_health(peer), LinkHealth::Dead);
    e.reap_half_open_links();

    assert_eq!(
        estado_do_link(&e, peer),
        Some(PeerLinkState::Reconnecting),
        "transporte sem prova de vida precisa cair para reconectar"
    );
    let diag = e.peer_diag(peer);
    assert!(
        diag.last_reject
            .as_deref()
            .unwrap_or_default()
            .contains("sem prova de vida"),
        "motivo honesto no diagnóstico"
    );
}

#[test]
fn link_relay_tolera_o_atraso_que_o_direto_nao_tolera() {
    let (e, _d) = mk_engine("vida-relay");
    let agora = crate::identity::now_ms();
    instala_link(&e, "peer-direto", false, agora - 60_000);
    instala_link(&e, "peer-relay", true, agora - 60_000);
    e.diag_update("peer-direto", |d| d.last_rx_ms = agora - 45_000);
    e.diag_update("peer-relay", |d| d.last_rx_ms = agora - 45_000);

    assert_eq!(e.link_health("peer-direto"), LinkHealth::Dead);
    assert_eq!(
        e.link_health("peer-relay"),
        LinkHealth::Suspect,
        "relay pinga a cada 20 s: 45 s é atraso, não morte"
    );

    e.reap_half_open_links();
    assert_eq!(
        estado_do_link(&e, "peer-relay"),
        Some(PeerLinkState::Online),
        "relay não pode cair no mesmo prazo do direto"
    );
}

#[test]
fn link_novo_sem_frame_respeita_a_carencia() {
    let (e, _d) = mk_engine("vida-carencia");
    let agora = crate::identity::now_ms();
    instala_link(&e, "peer-novo", false, agora - 1_000);
    instala_link(&e, "peer-velho", false, agora - 30_000);

    assert_eq!(
        e.link_health("peer-novo"),
        LinkHealth::Alive,
        "recém-online tem carência para o primeiro frame"
    );
    assert_eq!(
        e.link_health("peer-velho"),
        LinkHealth::Dead,
        "passou a carência sem um único frame: não prova vida"
    );
}

#[test]
fn transporte_morto_em_chamada_e_derrubado() {
    let (e, _d) = mk_engine("vida-chamada");
    let peer = "peer-na-chamada";
    let agora = crate::identity::now_ms();
    instala_link(&e, peer, true, agora - 5_000);
    e.store
        .create_call("call-vida", "dm", "conv-vida", &e.identity.fingerprint)
        .unwrap();
    e.store.join_call("call-vida", peer).unwrap();
    assert!(e.store.peer_in_active_call(peer));

    e.diag_update(peer, |d| d.last_rx_ms = agora - 90_000);
    assert_eq!(e.link_health(peer), LinkHealth::Dead);

    e.reap_half_open_links();
    assert_eq!(
        estado_do_link(&e, peer),
        Some(PeerLinkState::Reconnecting),
        "chamada ativa não pode esconder transporte morto para sempre"
    );
}

#[test]
fn tunel_ocioso_recebe_sonda_de_keepalive() {
    let (e, _d) = mk_engine("vida-tunel-sonda");
    let peer = "peer-tunel-sonda";
    let agora = crate::identity::now_ms();
    instala_link(&e, peer, true, agora - 1_000);
    e.tunnel_sessions.lock().unwrap().insert(
        peer.to_string(),
        TunnelSession::new(peer.to_string(), [31u8; 32]),
    );
    e.diag_update(peer, |d| {
        d.last_rx_ms = agora;
        d.last_pong_ms = agora;
    });

    assert!(e.tunnel_established(peer));
    e.tunnel_maintain(peer);

    let devida = e.tunnel_sessions.lock().unwrap().get(peer).map(|s| {
        s.keepalive_due(
            crate::identity::now_ms(),
            crate::net::vtunnel::TUNNEL_KEEPALIVE_MS,
        )
    });
    assert_eq!(
        devida,
        Some(false),
        "manutenção de túnel ocioso precisa enviar sonda (rx não congela)"
    );
}

#[test]
fn tunel_sem_prova_nao_carrega_e_o_caminho_da_sessao_assume() {
    let (e, _d) = mk_engine("vida-tunel-prova");
    let peer = "peer-tunel-prova";
    let agora = crate::identity::now_ms();
    // Sessão antiga (não dispara a regra de "túnel órfão").
    instala_link(&e, peer, true, agora - 120_000);
    e.tunnel_sessions.lock().unwrap().insert(
        peer.to_string(),
        TunnelSession::new(peer.to_string(), [32u8; 32]),
    );
    {
        let mut map = e.tunnel_sessions.lock().unwrap();
        map.get_mut(peer).unwrap().created_ms = agora - 60_000;
    }
    e.diag_update(peer, |d| {
        d.last_rx_ms = agora;
        d.last_pong_ms = agora;
    });
    assert_eq!(e.link_health(peer), LinkHealth::Alive);

    assert!(
        !e.tunnel_should_carry(peer),
        "túnel sem rx/prova não pode engolir a mensagem; o caminho com ack assume"
    );

    {
        let map = e.tunnel_sessions.lock().unwrap();
        let sess = map.get(peer).unwrap();
        let (n, ct) = sess.seal("remetente", "destinatario", b"prova").unwrap();
        sess.open("remetente", "destinatario", n, &ct).unwrap();
    }
    assert!(
        e.tunnel_should_carry(peer),
        "com prova recente o túnel volta a valer"
    );
}

#[test]
fn uplink_morto_nao_carrega_tunel_mesmo_com_rx_fresco() {
    let (e, _d) = mk_engine("vida-uplink-morto");
    let peer = "peer-uplink-morto";
    let agora = crate::identity::now_ms();
    instala_link(&e, peer, true, agora - 120_000);
    {
        let mut map = e.tunnel_sessions.lock().unwrap();
        let mut sess = TunnelSession::new(peer.to_string(), [33u8; 32]);
        sess.created_ms = agora - 60_000;
        let (n, ct) = sess.seal("eu", "peer", b"prova").unwrap();
        sess.open("eu", "peer", n, &ct).unwrap();
        map.insert(peer.to_string(), sess);
    }
    // O peer nos fala (rx fresco) mas nunca respondeu Pong: link de mão única.
    e.diag_update(peer, |d| {
        d.last_rx_ms = agora;
        d.last_pong_ms = 0;
        d.last_relay_ok_ms = agora - 120_000;
        d.last_direct_ok_ms = 0;
    });

    let saude = e.link_liveness(peer);
    assert_eq!(
        saude.health,
        LinkHealth::Alive,
        "rx fresco mantém o link vivo"
    );
    assert!(!saude.outbound_proven, "sem Pong o uplink não está provado");
    assert!(
        !e.tunnel_should_carry(peer),
        "não selar frame num link que só recebe: o caminho com ack assume"
    );

    e.diag_update(peer, |d| d.last_pong_ms = crate::identity::now_ms());
    assert!(e.link_liveness(peer).outbound_proven);
    assert!(
        e.tunnel_should_carry(peer),
        "Pong recente prova a ida e volta e devolve o tráfego ao túnel"
    );
}

#[test]
fn prova_de_saida_segue_o_passo_do_transporte() {
    let (e, _d) = mk_engine("vida-pong");
    let agora = crate::identity::now_ms();
    instala_link(&e, "peer-direto", false, agora - 120_000);
    instala_link(&e, "peer-relay", true, agora - 120_000);
    let pong = agora - 24_000;
    e.diag_update("peer-direto", |d| {
        d.last_rx_ms = agora;
        d.last_pong_ms = pong;
    });
    e.diag_update("peer-relay", |d| {
        d.last_rx_ms = agora;
        d.last_pong_ms = pong;
    });

    assert_eq!(e.link_health("peer-direto"), LinkHealth::Alive);
    assert_eq!(e.link_health("peer-relay"), LinkHealth::Alive);
    assert!(
        !e.link_liveness("peer-direto").outbound_proven,
        "direto pinga a cada 10 s: 24 s sem Pong é uplink suspeito"
    );
    assert!(
        e.link_liveness("peer-relay").outbound_proven,
        "relay pinga a cada 20 s: 24 s ainda está dentro do ciclo"
    );
}
