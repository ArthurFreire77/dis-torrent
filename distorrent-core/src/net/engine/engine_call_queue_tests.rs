use super::*;
use crate::protocol::SecureFrame;

fn offer(n: usize) -> SecureFrame {
    SecureFrame::CallOffer {
        call_id: format!("c{n}"),
        sdp: format!("sdp{n}"),
    }
}
fn answer(n: usize) -> SecureFrame {
    SecureFrame::CallAnswer {
        call_id: format!("c{n}"),
        sdp: format!("sdp{n}"),
    }
}
fn ice(n: usize) -> SecureFrame {
    SecureFrame::CallIce {
        call_id: "c".into(),
        candidate: format!("cand{n}"),
        mid: "0".into(),
    }
}
fn is_ice(f: &SecureFrame) -> bool {
    matches!(f, SecureFrame::CallIce { .. })
}

pub(super) fn mk(nick: &str) -> (Arc<NetworkEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = Keypair::generate();
    let e = NetworkEngine::new(store, kp, nick.to_string(), dir.path().to_path_buf());
    (e, dir)
}

#[test]
fn invite_reenviado_nao_reacende_o_ring() {
    let (e, _d) = mk("ring-dedup");
    assert!(e.ring_is_new("call-x", "peer-a"), "primeiro invite toca");
    assert!(
        !e.ring_is_new("call-x", "peer-a"),
        "reenvio do MESMO invite nao pode tocar de novo"
    );
    assert!(
        e.ring_is_new("call-y", "peer-a"),
        "chamada nova precisa tocar mesmo com o mesmo peer"
    );
    assert!(
        e.ring_is_new("call-x", "peer-b"),
        "o mesmo id em outro peer e' outro convite"
    );
}

#[tokio::test]
async fn invite_repetido_reemite_incoming_ate_o_aceite() {
    let (e, _d) = mk("ring-event-retry");
    let me = e.identity.fingerprint.clone();
    let peer = "peer-a";
    // A política de chamadas só toca para amizade aceita (padrão).
    e.store.set_friend(peer, "A", "accepted").unwrap();
    let invite = SecureFrame::CallInvite {
        call_id: "call-lost-event".into(),
        kind: "voice".into(),
        target_fp: me.clone(),
        group: false,
    };
    f_calls::handle_calls(&e, peer, "", "", invite.clone())
        .await
        .unwrap();

    let mut events = e.subscribe();
    f_calls::handle_calls(&e, peer, "", "", invite.clone())
        .await
        .unwrap();
    let event = timeout(Duration::from_secs(1), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        event,
        EngineEvent::CallIncoming { call_id, from_fp, .. }
            if call_id == "call-lost-event" && from_fp == peer
    ));

    e.store.join_call("call-lost-event", &me).unwrap();
    f_calls::handle_calls(&e, peer, "", "", invite)
        .await
        .unwrap();
    assert!(matches!(
        events.try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    ));
}

#[test]
fn call_frame_enfileirado_sobrevive_sem_link() {
    let (e, _d) = mk("call-queue-offline");
    e.enqueue_call_frame("peer-b", offer(1));
    {
        let mapa = e.pending_calls.lock().unwrap();
        let q = mapa.get("peer-b").expect("fila do peer precisa existir");
        assert!(
            q.iter().any(NetworkEngine::is_offer_frame),
            "offer enfileirada nao pode sumir"
        );
    }
    e.flush_pending_calls("peer-b");
    let mapa = e.pending_calls.lock().unwrap();
    assert!(
        mapa.get("peer-b").map(|q| q.is_empty()).unwrap_or(true),
        "o flush precisa drenar a fila da chamada"
    );
}

#[test]
fn peer_offline_nao_apaga_presenca_de_quem_nao_esta_no_canal() {
    let (e, _d) = mk("voice-presence");
    assert!(e
        .store
        .peer_voice_states("peer-sem-voz")
        .unwrap()
        .is_empty());
    e.drop_voice_presence_of("peer-sem-voz");
    assert!(e
        .store
        .peer_voice_states("peer-sem-voz")
        .unwrap()
        .is_empty());
}

#[test]
fn limpeza_de_presenca_e_por_canal() {
    let (e, _d) = mk("voice-presence-2");
    e.store
        .set_voice_state("c1", "canal-a", "peer-x", false, false)
        .unwrap();
    e.store
        .set_voice_state("c2", "canal-b", "peer-x", false, false)
        .unwrap();
    assert_eq!(e.store.peer_voice_states("peer-x").unwrap().len(), 2);
    e.store
        .drop_peer_voice_state("c1", "canal-a", "peer-x")
        .unwrap();
    let restou = e.store.peer_voice_states("peer-x").unwrap();
    assert_eq!(restou.len(), 1, "o outro canal precisa sobreviver");
    assert_eq!(restou[0], ("c2".to_string(), "canal-b".to_string()));
}

#[test]
fn descarte_nunca_derruba_offer_nem_answer() {
    let mut q: Vec<SecureFrame> = vec![offer(0), ice(0), answer(0), ice(1), ice(2), ice(3)];
    for _ in 0..10 {
        NetworkEngine::evict_call_frame(&mut q);
    }
    assert!(
        q.iter().any(NetworkEngine::is_offer_frame),
        "CallOffer jamais pode ser descartado"
    );
    assert!(
        q.iter().any(NetworkEngine::is_answer_frame),
        "CallAnswer jamais pode ser descartado"
    );
}

#[test]
fn descarte_prioriza_descartar_ice_mais_velho() {
    let mut q: Vec<SecureFrame> = vec![offer(0), ice(0), ice(1), ice(2)];
    NetworkEngine::evict_call_frame(&mut q);
    assert_eq!(q.len(), 3);
    assert!(!q
        .iter()
        .any(|f| matches!(f, SecureFrame::CallIce { candidate, .. } if candidate == "cand0")));
    assert!(q.iter().any(NetworkEngine::is_offer_frame));
}

#[test]
fn descarte_so_com_ice_nao_entra_em_panico() {
    let mut q: Vec<SecureFrame> = vec![ice(0), ice(1)];
    NetworkEngine::evict_call_frame(&mut q);
    NetworkEngine::evict_call_frame(&mut q);
    assert!(q.len() <= 1);
    let mut empty: Vec<SecureFrame> = Vec::new();
    NetworkEngine::evict_call_frame(&mut empty);
    assert!(empty.is_empty());
}

#[test]
fn fila_aclada_so_derruba_candidatos() {
    let mut q: Vec<SecureFrame> = vec![offer(0)];
    for i in 0..(NetworkEngine::PENDING_CALL_MAX * 2) {
        if q.len() >= NetworkEngine::PENDING_CALL_MAX {
            NetworkEngine::evict_call_frame(&mut q);
        }
        q.push(ice(i));
    }
    assert_eq!(q.len(), NetworkEngine::PENDING_CALL_MAX);
    assert!(
        q.iter().any(NetworkEngine::is_offer_frame),
        "a offer sobrevive a {} candidatos ICE acumulados",
        NetworkEngine::PENDING_CALL_MAX * 2
    );
}

#[test]
fn par_offer_answer_e_intocavel() {
    let mut q: Vec<SecureFrame> = vec![offer(0), answer(0)];
    for _ in 0..5 {
        NetworkEngine::evict_call_frame(&mut q);
    }
    assert_eq!(q.len(), 2, "par essencial nao pode ser reduzido");
    assert!(q.iter().any(NetworkEngine::is_offer_frame));
    assert!(q.iter().any(NetworkEngine::is_answer_frame));
    assert!(!q.iter().any(is_ice));
}

fn par_com_tunel() -> (
    Arc<NetworkEngine>,
    Arc<NetworkEngine>,
    tempfile::TempDir,
    tempfile::TempDir,
) {
    let (a, da) = mk("tunnel-call-a");
    let (b, db) = mk("tunnel-call-b");
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    let key = [19u8; 32];
    a.tunnel_sessions
        .lock()
        .unwrap()
        .insert(fp_b.clone(), TunnelSession::new(fp_b, key));
    b.tunnel_sessions
        .lock()
        .unwrap()
        .insert(fp_a.clone(), TunnelSession::new(fp_a, key));
    (a, b, da, db)
}

fn instala_link_relay(
    engine: &Arc<NetworkEngine>,
    peer_fp: &str,
    tx: mpsc::UnboundedSender<(u8, SecureFrame)>,
) {
    let agora = crate::identity::now_ms();
    engine.links.lock().unwrap().insert(
        peer_fp.to_string(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: Some(tx),
            drop_notify: Notify::new(),
            via_relay: true,
            initiator: true,
            since_ms: std::sync::atomic::AtomicI64::new(0),
        }),
    );
    engine.diag_update(peer_fp, |d| {
        d.last_rx_ms = agora;
        d.last_relay_ok_ms = agora;
        // Link de teste conta como provado: senão o frame só sairia no Pong.
        d.last_pong_ms = agora;
    });
}

fn frames_sinalizacao() -> Vec<SecureFrame> {
    vec![
        SecureFrame::CallRinging {
            call_id: "call-tunnel".into(),
        },
        SecureFrame::CallOffer {
            call_id: "call-tunnel".into(),
            sdp: "offer-tunnel".into(),
        },
        SecureFrame::CallAnswer {
            call_id: "call-tunnel".into(),
            sdp: "answer-tunnel".into(),
        },
        SecureFrame::CallIce {
            call_id: "call-tunnel".into(),
            candidate: "candidate-tunnel".into(),
            mid: "0".into(),
        },
    ]
}

fn abre_frame_do_tunel(
    receptor: &Arc<NetworkEngine>,
    remetente_fp: &str,
    frame: SecureFrame,
) -> SecureFrame {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    let SecureFrame::TunnelData { nonce, ct_b64 } = frame else {
        panic!("o fio deveria conter TunnelData")
    };
    let ct = B64.decode(ct_b64).unwrap();
    let pt = receptor
        .tunnel_sessions
        .lock()
        .unwrap()
        .get(remetente_fp)
        .unwrap()
        .open(remetente_fp, &receptor.identity.fingerprint, nonce, &ct)
        .unwrap();
    let TunMsg::Full(payload) = decode_envelope(&pt) else {
        panic!("o frame pequeno não deveria fragmentar")
    };
    serde_json::from_slice(&payload).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tunel_preserva_prioridade_e_ordem_da_sinalizacao() {
    let (a, b, _da, _db) = par_com_tunel();
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    let (tx, mut rx) = mpsc::unbounded_channel();
    instala_link_relay(&a, &fp_b, tx);
    let commands = a.cmd_rx.lock().unwrap().take().unwrap();
    let esperados = frames_sinalizacao();
    for frame in &esperados {
        a.call_signal(&fp_b, frame.clone()).unwrap();
    }
    let task = tokio::spawn(dial::command_loop(a.clone(), commands));
    let mut recebidos = Vec::new();
    for esperado in &esperados {
        let (classe, wire) = timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            classe,
            frame_class(esperado),
            "encapsular não pode rebaixar a prioridade de {esperado:?}"
        );
        recebidos.push(abre_frame_do_tunel(&b, &fp_a, wire));
    }
    task.abort();
    assert_eq!(format!("{recebidos:?}"), format!("{esperados:?}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tunel_com_link_caido_entrega_sinalizacao_na_nova_sessao() {
    let (a, b, _da, _db) = par_com_tunel();
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    // O flush só entrega frame de chamada que ainda existe: sem isso a fila
    // seria descartada em silêncio e o teste não provaria nada.
    a.store
        .create_call("call-tunnel", "voice", &fp_b, &fp_a)
        .unwrap();
    let (tx, rx) = mpsc::unbounded_channel();
    drop(rx);
    instala_link_relay(&a, &fp_b, tx);
    let commands = a.cmd_rx.lock().unwrap().take().unwrap();
    let esperados = frames_sinalizacao();
    for frame in &esperados {
        a.call_signal(&fp_b, frame.clone()).unwrap();
    }
    let task = tokio::spawn(dial::command_loop(a.clone(), commands));
    timeout(Duration::from_secs(2), async {
        loop {
            let len = a
                .pending_calls
                .lock()
                .unwrap()
                .get(&fp_b)
                .map(Vec::len)
                .unwrap_or(0);
            if len == esperados.len() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("ringing, offer, answer e ICE precisam sobreviver à queda do link");
    let pendentes = a.pending_calls.lock().unwrap().get(&fp_b).cloned().unwrap();
    assert_eq!(format!("{pendentes:?}"), format!("{esperados:?}"));

    let (tx, mut rx) = mpsc::unbounded_channel();
    instala_link_relay(&a, &fp_b, tx);
    a.flush_pending_calls(&fp_b);
    let mut recebidos = Vec::new();
    for esperado in &esperados {
        let (classe, wire) = timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(classe, frame_class(esperado));
        recebidos.push(abre_frame_do_tunel(&b, &fp_a, wire));
    }
    task.abort();
    assert_eq!(format!("{recebidos:?}"), format!("{esperados:?}"));
}

#[test]
fn invite_repetido_na_fila_nao_duplica_e_mantem_a_ordem() {
    let (e, _d) = mk("queue-invite-dedup");
    let peer = "peer-b";
    let call_id = "call-q1";
    let invite = |group: bool| SecureFrame::CallInvite {
        call_id: call_id.into(),
        kind: "voice".into(),
        target_fp: peer.into(),
        group,
    };
    e.enqueue_call_frame(peer, invite(false));
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallOffer {
            call_id: call_id.into(),
            sdp: "sdp-q1".into(),
        },
    );
    // Retry do chamador a cada 6 s: substitui o invite no MESMO lugar.
    e.enqueue_call_frame(peer, invite(true));
    let mapa = e.pending_calls.lock().unwrap();
    let q = mapa.get(peer).expect("fila do peer");
    assert_eq!(q.len(), 2, "retry não pode empilhar convites: {q:?}");
    assert!(matches!(&q[0], SecureFrame::CallInvite { group: true, .. }));
    assert!(matches!(&q[1], SecureFrame::CallOffer { .. }));
}

#[test]
fn encerrar_e_recusar_limpam_so_a_chamada_certa_da_fila() {
    let (e, _d) = mk("queue-end-purge");
    let peer = "peer-b";
    let invite = |call_id: &str| SecureFrame::CallInvite {
        call_id: call_id.into(),
        kind: "voice".into(),
        target_fp: peer.into(),
        group: false,
    };
    e.enqueue_call_frame(peer, invite("call-a"));
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallOffer {
            call_id: "call-a".into(),
            sdp: "sdp-a".into(),
        },
    );
    e.enqueue_call_frame(peer, invite("call-b"));
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallEnd {
            call_id: "call-a".into(),
        },
    );
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallReject {
            call_id: "call-b".into(),
            reason: "agora não".into(),
        },
    );
    let mapa = e.pending_calls.lock().unwrap();
    let q = mapa.get(peer).expect("fila do peer");
    assert_eq!(
        q.len(),
        2,
        "só o encerramento e a recusa podem sobrar: {q:?}"
    );
    assert!(!q.iter().any(|f| matches!(
        f,
        SecureFrame::CallInvite { .. } | SecureFrame::CallOffer { .. }
    )));
    assert!(q
        .iter()
        .any(|f| matches!(f, SecureFrame::CallEnd { call_id } if call_id == "call-a")));
    assert!(q
        .iter()
        .any(|f| matches!(f, SecureFrame::CallReject { call_id, .. } if call_id == "call-b")));
}

#[test]
fn flush_descarta_offer_de_chamada_encerrada() {
    let (e, _d) = mk("flush-call-ended");
    let me = e.identity.fingerprint.clone();
    let peer = "peer-b";
    let call_id = format!("call-peer-b-{}", crate::identity::now_ms());
    e.store.create_call(&call_id, "voice", peer, &me).unwrap();
    e.store.join_call(&call_id, peer).unwrap();
    let mut rx = e.cmd_rx.lock().unwrap().take().unwrap();
    e.store.end_call(&call_id).unwrap();
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallOffer {
            call_id: call_id.clone(),
            sdp: "sdp-morto".into(),
        },
    );
    e.flush_pending_calls(peer);
    let mut saiu = false;
    while let Ok(cmd) = rx.try_recv() {
        if matches!(cmd, EngineCmd::SendToPeer(fp, _) if fp == peer) {
            saiu = true;
        }
    }
    assert!(
        !saiu,
        "offer de chamada já encerrada não pode sair no próximo link"
    );
}

#[test]
fn flush_descarta_invite_vencido_e_entrega_o_atual() {
    let (e, _d) = mk("flush-invite-ttl");
    let me = e.identity.fingerprint.clone();
    let peer = "peer-b";
    let velho = crate::identity::now_ms() - 600_000;
    let vencido = format!("call-peer-b-{velho}");
    e.store.create_call(&vencido, "voice", peer, &me).unwrap();
    let mut rx = e.cmd_rx.lock().unwrap().take().unwrap();
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallInvite {
            call_id: vencido,
            kind: "voice".into(),
            target_fp: peer.into(),
            group: false,
        },
    );
    e.flush_pending_calls(peer);
    let mut saiu_vencido = false;
    while let Ok(cmd) = rx.try_recv() {
        if matches!(cmd, EngineCmd::SendToPeer(fp, _) if fp == peer) {
            saiu_vencido = true;
        }
    }
    assert!(
        !saiu_vencido,
        "toque com mais de 2 min não pode chegar como chamada nova"
    );

    let atual = format!("call-peer-b-{}", crate::identity::now_ms());
    e.store.create_call(&atual, "voice", peer, &me).unwrap();
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallInvite {
            call_id: atual.clone(),
            kind: "voice".into(),
            target_fp: peer.into(),
            group: false,
        },
    );
    e.flush_pending_calls(peer);
    let mut entregue = false;
    while let Ok(cmd) = rx.try_recv() {
        if let EngineCmd::SendToPeer(fp, SecureFrame::CallInvite { call_id, .. }) = cmd {
            if fp == peer && call_id == atual {
                entregue = true;
            }
        }
    }
    assert!(entregue, "o convite dentro do prazo precisa sair");
}

#[test]
fn peer_sem_link_nao_recebe_pela_conexao_morta() {
    let (e, _d) = mk("queue-sem-link");
    let peer = "peer-off";
    let mut rx = e.cmd_rx.lock().unwrap().take().unwrap();
    while rx.try_recv().is_ok() {}
    e.queue_or_send_call_frame(
        peer,
        SecureFrame::CallRinging {
            call_id: "call-x".into(),
        },
    );
    let mut saiu_direto = false;
    let mut pediu_reconexao = false;
    while let Ok(cmd) = rx.try_recv() {
        match cmd {
            EngineCmd::SendToPeer(fp, _) if fp == peer => saiu_direto = true,
            EngineCmd::ConnectRelay(fp) if fp == peer => pediu_reconexao = true,
            _ => {}
        }
    }
    assert!(!saiu_direto, "sem link vivo o frame fica na fila");
    assert!(
        pediu_reconexao,
        "a chamada precisa tentar reconectar em vez de morrer parada"
    );
    let na_fila = e
        .pending_calls
        .lock()
        .unwrap()
        .get(peer)
        .map(Vec::len)
        .unwrap_or(0);
    assert_eq!(na_fila, 1);
}

#[test]
fn link_online_sem_prova_de_vida_nao_conta_como_entrega() {
    let (e, _d) = mk("queue-link-mudo");
    let peer = "peer-mudo";
    let (tx, mut wire) = mpsc::unbounded_channel();
    e.links.lock().unwrap().insert(
        peer.to_string(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: Some(tx),
            drop_notify: Notify::new(),
            via_relay: true,
            initiator: true,
            since_ms: std::sync::atomic::AtomicI64::new(0),
        }),
    );
    let mut rx = e.cmd_rx.lock().unwrap().take().unwrap();
    while rx.try_recv().is_ok() {}
    e.queue_or_send_call_frame(
        peer,
        SecureFrame::CallRinging {
            call_id: "call-mudo".into(),
        },
    );
    assert!(
        wire.try_recv().is_err(),
        "presença online sem tráfego recente não pode queimar o anúncio"
    );
    let mut pediu_reconexao = false;
    while let Ok(cmd) = rx.try_recv() {
        if matches!(cmd, EngineCmd::ConnectRelay(ref fp) if fp == peer) {
            pediu_reconexao = true;
        }
    }
    assert!(
        pediu_reconexao,
        "link mudo exige reconexão antes de gastar o toque"
    );
    assert_eq!(
        e.pending_calls.lock().unwrap().get(peer).map(Vec::len),
        Some(1)
    );
}

#[test]
fn pong_recente_prova_o_uplink_e_deixa_o_frame_sair() {
    let (e, _d) = mk("queue-pong-provado");
    let peer = "peer-vivo";
    let (tx, _wire) = mpsc::unbounded_channel();
    e.links.lock().unwrap().insert(
        peer.to_string(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: Some(tx),
            drop_notify: Notify::new(),
            via_relay: true,
            initiator: true,
            since_ms: std::sync::atomic::AtomicI64::new(0),
        }),
    );
    let agora = crate::identity::now_ms();
    e.diag_update(peer, |d| {
        d.last_rx_ms = agora;
        d.last_pong_ms = agora;
    });
    let mut rx = e.cmd_rx.lock().unwrap().take().unwrap();
    while rx.try_recv().is_ok() {}
    e.queue_or_send_call_frame(
        peer,
        SecureFrame::CallRinging {
            call_id: "call-vivo".into(),
        },
    );
    let mut saiu = false;
    while let Ok(cmd) = rx.try_recv() {
        if let EngineCmd::SendToPeer(fp, SecureFrame::CallRinging { call_id }) = cmd {
            if fp == peer && call_id == "call-vivo" {
                saiu = true;
            }
        }
    }
    assert!(saiu, "Pong recente libera o envio imediato");
    assert_eq!(
        e.pending_calls.lock().unwrap().get(peer).map(Vec::len),
        None,
        "frame entregue não pode ficar na fila"
    );
}

#[tokio::test]
async fn pong_vindo_pelo_tunel_prova_a_saida_e_solta_a_fila() {
    let (e, _d) = mk("queue-pong-tunel");
    let peer = "peer-tunel";
    let agora = crate::identity::now_ms();
    e.links.lock().unwrap().insert(
        peer.to_string(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: None,
            drop_notify: Notify::new(),
            via_relay: true,
            initiator: false,
            since_ms: std::sync::atomic::AtomicI64::new(agora),
        }),
    );
    e.diag_update(peer, |d| {
        d.last_rx_ms = agora;
        d.last_pong_ms = 0;
        d.last_relay_ok_ms = 0;
        d.last_direct_ok_ms = 0;
    });
    assert!(!e.link_liveness(peer).outbound_proven);
    e.enqueue_call_frame(
        peer,
        SecureFrame::CallAccept {
            call_id: "call-tunel".into(),
        },
    );

    // O túnel entrega o frame interno por handle_frame, fora do laço de
    // leitura da sessão, que é quem reconhecia o Pong antigamente.
    super::frames::handle_frame(&e, peer, "", "", SecureFrame::Pong { ts: agora })
        .await
        .unwrap();

    assert!(
        e.link_liveness(peer).outbound_proven,
        "Pong canalizado no túnel também prova o uplink"
    );
    assert_eq!(
        e.pending_calls.lock().unwrap().get(peer).map(Vec::len),
        None,
        "o Pong precisa acordar a fila que esperava prova de saída"
    );
}

#[tokio::test]
async fn timeout_de_toque_avisa_sem_resposta_e_bloqueia_o_retry() {
    let (e, _d) = mk("ring-timeout");
    let alvo = "peer-alvo";
    e.store.set_friend(alvo, "Alvo", "accepted").unwrap();
    let call_id = e.call_invite(alvo, "voice").unwrap();
    let mut events = e.subscribe();
    NetworkEngine::ring_timeout_wait(e.clone(), call_id.clone(), alvo.to_string(), 10).await;
    let evento = timeout(Duration::from_secs(1), events.recv())
        .await
        .unwrap()
        .unwrap();
    match evento {
        EngineEvent::CallRejected {
            call_id: cid,
            from_fp,
            reason,
        } => {
            assert_eq!(cid, call_id);
            assert_eq!(from_fp, alvo);
            assert!(
                reason.contains("sem resposta"),
                "motivo precisa dizer que o toque não foi atendido: {reason}"
            );
        }
        outro => panic!("esperava CallRejected, veio {outro:?}"),
    }
    assert!(
        !e.call_target_is_pending(&call_id, alvo),
        "alvo expirado não pode seguir pendente"
    );
    let na_fila = e
        .pending_calls
        .lock()
        .unwrap()
        .get(alvo)
        .cloned()
        .unwrap_or_default();
    let tem_invite = na_fila
        .iter()
        .any(|f| matches!(f, SecureFrame::CallInvite { call_id: c, .. } if c == &call_id));
    assert!(!tem_invite, "o invite expirado precisa sair da fila");
    // O callee continua tocando se ninguém avisar: recusa/fim ficam na fila
    // até o link voltar, mesmo com o invite já removido.
    assert!(
        na_fila.iter().any(|f| matches!(
            f,
            SecureFrame::CallReject { call_id: c, .. }
                | SecureFrame::CallEnd { call_id: c }
                if c == &call_id
        )),
        "o alvo precisa ser avisado de que o toque acabou"
    );
    e.call_ring_retry(&call_id, alvo, "voice").unwrap();
    let voltou = e
        .pending_calls
        .lock()
        .unwrap()
        .get(alvo)
        .map(|q| {
            q.iter()
                .any(|f| matches!(f, SecureFrame::CallInvite { call_id: c, .. } if c == &call_id))
        })
        .unwrap_or(false);
    assert!(
        !voltou,
        "retry depois do timeout não pode reacender o toque"
    );
    assert!(
        e.store.is_in_call(&call_id, &e.identity.fingerprint),
        "quem ligou segue na chamada até desistir"
    );
}

#[tokio::test]
async fn timeout_de_toque_nao_dispara_depois_do_aceite() {
    let (e, _d) = mk("ring-timeout-accepted");
    let alvo = "peer-alvo";
    e.store.set_friend(alvo, "Alvo", "accepted").unwrap();
    let call_id = e.call_invite(alvo, "voice").unwrap();
    e.forget_call_target(&call_id, alvo);
    e.enqueue_call_frame(
        alvo,
        SecureFrame::CallOffer {
            call_id: call_id.clone(),
            sdp: "sdp-aceite".into(),
        },
    );
    let mut events = e.subscribe();
    NetworkEngine::ring_timeout_wait(e.clone(), call_id.clone(), alvo.to_string(), 5).await;
    assert!(
        events.try_recv().is_err(),
        "aceite cancela o aviso de sem resposta"
    );
    let na_fila = e
        .pending_calls
        .lock()
        .unwrap()
        .get(alvo)
        .map(Vec::len)
        .unwrap_or(0);
    assert!(
        na_fila >= 1,
        "o timeout não pode limpar a fila de quem já aceitou"
    );
}

#[tokio::test]
async fn invite_repetido_apos_recusa_nao_faz_a_campainha_tocar_de_novo() {
    let (e, _d) = mk("invite-after-reject");
    let me = e.identity.fingerprint.clone();
    let peer = "peer-a";
    e.store.set_friend(peer, "A", "accepted").unwrap();
    let call_id = format!("call-peer-a-{}", crate::identity::now_ms());
    e.store.create_call(&call_id, "voice", peer, peer).unwrap();
    e.call_reject(&call_id, peer, "agora não").unwrap();
    assert!(e.call_was_abandoned(&call_id));
    let mut events = e.subscribe();
    f_calls::handle_calls(
        &e,
        peer,
        "",
        "",
        SecureFrame::CallInvite {
            call_id: call_id.clone(),
            kind: "voice".into(),
            target_fp: me.clone(),
            group: false,
        },
    )
    .await
    .unwrap();
    assert!(
        events.try_recv().is_err(),
        "retry do invite depois da recusa não pode tocar de novo"
    );
    assert!(
        !e.store.is_in_call(&call_id, &me),
        "a chamada recusada não pode voltar a ter participante"
    );
    let respostas = e
        .pending_calls
        .lock()
        .unwrap()
        .get(peer)
        .map(|q| {
            q.iter()
                .filter(|f| matches!(f, SecureFrame::CallReject { .. }))
                .count()
        })
        .unwrap_or(0);
    assert!(
        respostas >= 1,
        "o retry precisa receber recusa para o chamador parar"
    );
}

#[tokio::test]
async fn call_end_de_terceiro_nao_derruba_a_chamada() {
    let (e, _d) = mk("callend-terceiro");
    let me = e.identity.fingerprint.clone();
    let alvo = "peer-a";
    let call_id = format!("call-peer-a-{}", crate::identity::now_ms());
    e.store.create_call(&call_id, "voice", alvo, &me).unwrap();
    e.store.join_call(&call_id, alvo).unwrap();
    let r = f_calls::handle_calls(
        &e,
        "peer-z",
        "",
        "",
        SecureFrame::CallEnd {
            call_id: call_id.clone(),
        },
    )
    .await;
    assert!(r.is_err(), "terceiro não encerra chamada alheia");
    assert!(e.store.is_in_call(&call_id, &me));
    assert!(e.store.is_in_call(&call_id, alvo));
}

#[tokio::test]
async fn invite_sem_call_id_e_recusado() {
    let (e, _d) = mk("invite-vazio");
    e.store.set_friend("peer-a", "A", "accepted").unwrap();
    let r = f_calls::handle_calls(
        &e,
        "peer-a",
        "",
        "",
        SecureFrame::CallInvite {
            call_id: String::new(),
            kind: "voice".into(),
            target_fp: e.identity.fingerprint.clone(),
            group: false,
        },
    )
    .await;
    assert!(r.is_err(), "call_id vazio não pode entrar no store");
}

#[test]
fn boot_encerra_chamadas_abertas_de_execucao_anterior() {
    let (e, _d) = mk("boot-calls");
    let me = e.identity.fingerprint.clone();
    let peer = "peer-b";
    e.store
        .create_call("call-velha", "voice", peer, &me)
        .unwrap();
    e.store.join_call("call-velha", peer).unwrap();
    assert!(e.store.peer_in_active_call(&me));

    let encerradas = e.store.end_stale_calls(0).unwrap();
    assert_eq!(encerradas, vec!["call-velha".to_string()]);
    assert!(!e.store.peer_in_active_call(&me));
    assert!(!e.store.peer_in_active_call(peer));
    assert!(e.store.call_participants("call-velha").unwrap().is_empty());
    assert!(
        e.store.end_stale_calls(0).unwrap().is_empty(),
        "já encerradas não voltam na varredura"
    );
}

#[test]
fn manutencao_encerra_apenas_chamada_mais_velha_que_o_corte() {
    let (e, _d) = mk("stale-calls-cutoff");
    let me = e.identity.fingerprint.clone();
    let peer = "peer-b";
    e.store
        .create_call("call-antiga", "voice", peer, &me)
        .unwrap();
    e.store
        .envelhecer_call_para_teste("call-antiga", 25 * 60 * 60 * 1000);
    e.store
        .create_call("call-nova", "voice", peer, &me)
        .unwrap();

    let ids = e.store.end_stale_calls(24 * 60 * 60 * 1000).unwrap();
    assert_eq!(ids, vec!["call-antiga".to_string()]);
    assert!(!e.store.is_in_call("call-antiga", &me));
    assert!(e.store.is_in_call("call-nova", &me));
    assert!(e.store.peer_in_active_call(&me));
}
