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
