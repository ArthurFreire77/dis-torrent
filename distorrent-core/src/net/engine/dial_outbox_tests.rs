use super::super::f_message;
use super::*;
use crate::storage::Store;

fn engine() -> (Arc<NetworkEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let engine = NetworkEngine::new(
        store,
        Keypair::generate(),
        "outbox-test".to_string(),
        dir.path().to_path_buf(),
    );
    (engine, dir)
}

fn instala_link(
    engine: &Arc<NetworkEngine>,
    peer: &str,
) -> mpsc::UnboundedReceiver<(u8, SecureFrame)> {
    instala_link_desde(engine, peer, crate::identity::now_ms())
}

fn instala_link_desde(
    engine: &Arc<NetworkEngine>,
    peer: &str,
    since_ms: i64,
) -> mpsc::UnboundedReceiver<(u8, SecureFrame)> {
    let (tx, rx) = mpsc::unbounded_channel();
    let link = Arc::new(PeerLink {
        state: StdMutex::new(PeerLinkState::Online),
        tx: Some(tx),
        drop_notify: Notify::new(),
        via_relay: false,
        initiator: false,
        since_ms: std::sync::atomic::AtomicI64::new(since_ms),
    });
    engine
        .links
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(peer.to_string(), link);
    rx
}

fn inicia_command_loop(engine: &Arc<NetworkEngine>) -> JoinHandle<()> {
    let commands = engine
        .cmd_rx
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .unwrap();
    tokio::spawn(command_loop(engine.clone(), commands))
}

fn status_de(engine: &NetworkEngine, id: &str) -> String {
    engine
        .store
        .message_by_id(id)
        .ok()
        .flatten()
        .map(|m| m.status)
        .unwrap_or_default()
}

async fn esperar<F: Fn() -> bool>(f: F, ms: u64) -> bool {
    let t0 = std::time::Instant::now();
    while (t0.elapsed().as_millis() as u64) < ms {
        if f() {
            return true;
        }
        sleep(Duration::from_millis(20)).await;
    }
    f()
}

fn dm_com_mensagem(
    engine: &Arc<NetworkEngine>,
    peer: &str,
    status: &str,
) -> (String, MessageEnvelope) {
    let conv = engine
        .store
        .ensure_dm_conversation(&engine.identity.fingerprint, peer, "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&engine.keypair, &conv.id, "texto");
    engine.store.insert_message(&env, "out", status).unwrap();
    (conv.id, env)
}

#[test]
fn outbox_sem_mensagem_e_descartado_em_vez_de_travar_o_link() {
    let (engine, _dir) = engine();
    engine.store.enqueue_outbox("apagada", "peer-a").unwrap();
    assert_eq!(engine.store.outbox_len_for_peer("peer-a"), 1);

    assert!(outbox_frame(&engine, "peer-a", "apagada").is_none());

    assert_eq!(engine.store.outbox_len_for_peer("peer-a"), 0);
}

#[test]
fn canal_apagado_remove_so_a_fila_e_preserva_a_mensagem() {
    let (engine, _dir) = engine();
    let env = MessageEnvelope::new(&engine.keypair, "canal-apagado", "texto");
    engine.store.insert_message(&env, "out", "pending").unwrap();
    engine
        .store
        .enqueue_outbox_kind(&env.id, "peer-a", "channel")
        .unwrap();

    assert!(outbox_frame(&engine, "peer-a", &env.id).is_none());

    assert_eq!(engine.store.outbox_len_for_peer("peer-a"), 0);
    assert!(engine.store.message_by_id(&env.id).unwrap().is_some());
}

#[test]
fn mensagem_valida_continua_na_fila_ate_o_ack() {
    let (engine, _dir) = engine();
    let peer = "peer-valido";
    let (_conv, env) = dm_com_mensagem(&engine, peer, "pending");
    engine.store.enqueue_outbox(&env.id, peer).unwrap();

    let frame = outbox_frame(&engine, peer, &env.id);

    assert!(matches!(frame, Some(SecureFrame::Msg(msg)) if msg.id == env.id));
    assert_eq!(engine.store.outbox_len_for_peer(peer), 1);
}

#[test]
fn mensagem_confirmada_sai_da_fila_sem_voltar_ao_fio() {
    let (engine, _dir) = engine();
    let peer = "peer-ja-entregue";
    let (_conv, env) = dm_com_mensagem(&engine, peer, "delivered");
    engine.store.enqueue_outbox(&env.id, peer).unwrap();

    assert!(outbox_frame(&engine, peer, &env.id).is_none());
    assert_eq!(engine.store.outbox_len_for_peer(peer), 0);
    assert!(engine.store.message_by_id(&env.id).unwrap().is_some());
}

#[test]
fn linha_de_outbox_nao_vaza_mensagem_para_outro_peer() {
    let (engine, _dir) = engine();
    let (conv_id, env) = dm_com_mensagem(&engine, "peer-dono", "pending");
    engine.store.enqueue_outbox(&env.id, "peer-errado").unwrap();

    assert!(
        outbox_frame(&engine, "peer-errado", &env.id).is_none(),
        "conversa é do peer-dono; enviar para peer-errado seria vazamento"
    );
    assert_eq!(engine.store.outbox_len_for_peer("peer-errado"), 0);
    // A mensagem em si não é apagada; só a linha errada da fila.
    assert!(engine.store.message_by_id(&env.id).unwrap().is_some());
    assert!(engine.store.get_conversation(&conv_id).unwrap().is_some());
}

#[test]
fn sent_so_depois_de_entregar_ao_writer_e_nao_regride() {
    let (engine, _dir) = engine();
    let peer = "peer-status";
    let (_conv, env) = dm_com_mensagem(&engine, peer, "pending");

    assert!(engine.store.mark_message_sent_if_unacked(&env.id).unwrap());
    assert_eq!(status_de(&engine, &env.id), "sent");
    assert!(!engine.store.mark_message_sent_if_unacked(&env.id).unwrap());
    assert_eq!(status_de(&engine, &env.id), "sent");

    engine
        .store
        .set_message_status(&env.id, "delivered")
        .unwrap();
    assert!(!engine.store.mark_message_sent_if_unacked(&env.id).unwrap());
    assert_eq!(status_de(&engine, &env.id), "delivered");
}

#[test]
fn reset_do_backoff_libera_a_fila_no_reconnect() {
    let (engine, _dir) = engine();
    let peer = "peer-backoff";
    let (_conv, env) = dm_com_mensagem(&engine, peer, "pending");
    engine.store.enqueue_outbox(&env.id, peer).unwrap();
    for _ in 0..3 {
        engine.store.bump_outbox(&env.id).unwrap();
    }
    assert!(engine.store.pending_outbox(peer).unwrap().is_empty());

    engine.store.reset_outbox_backoff(peer).unwrap();

    assert_eq!(engine.store.pending_outbox(peer).unwrap(), vec![env.id]);
    assert!(engine.store.give_up_outbox(peer).unwrap().is_empty());
}

#[test]
fn orfa_pendente_e_adotada_sem_duplicar_nem_tocar_em_oculta() {
    let (engine, _dir) = engine();
    let peer = "peer-orfa";
    let me = engine.identity.fingerprint.clone();

    let (_conv, orfa) = dm_com_mensagem(&engine, peer, "pending");
    let (_conv2, oculta) = dm_com_mensagem(&engine, peer, "pending");
    engine
        .store
        .hide_messages_local(&[oculta.id.clone()])
        .unwrap();
    let (_conv3, ja_enfileirada) = dm_com_mensagem(&engine, peer, "pending");
    engine
        .store
        .enqueue_outbox(&ja_enfileirada.id, peer)
        .unwrap();
    let (_conv4, entregue) = dm_com_mensagem(&engine, peer, "delivered");

    let adotadas = engine.store.adopt_orphan_pending_dms(&me, peer).unwrap();

    assert_eq!(adotadas, vec![orfa.id.clone()]);
    assert_eq!(engine.store.outbox_len_for_peer(peer), 2);
    assert!(!engine.store.is_message_hidden(&orfa.id));
    assert!(engine.store.is_message_hidden(&oculta.id));
    assert!(engine.store.message_by_id(&entregue.id).unwrap().is_some());
}

#[tokio::test]
async fn reconnect_zera_backoff_e_reenvia_na_hora() {
    let (engine, _dir) = engine();
    let peer = "peer-reconectado";
    let (_conv, env) = dm_com_mensagem(&engine, peer, "pending");
    engine.store.enqueue_outbox(&env.id, peer).unwrap();
    for _ in 0..3 {
        engine.store.bump_outbox(&env.id).unwrap();
    }
    assert!(
        engine.store.pending_outbox(peer).unwrap().is_empty(),
        "cenário: backoff antigo ainda impediria o envio"
    );

    let mut rx = instala_link(&engine, peer);
    let task = inicia_command_loop(&engine);
    engine
        .cmd_tx
        .send(EngineCmd::FlushOutbox(peer.into()))
        .unwrap();

    let (_, frame) = timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("flush no reconnect não pode ser engolido pelo backoff")
        .unwrap();
    assert!(matches!(frame, SecureFrame::Msg(m) if m.id == env.id));
    assert!(
        esperar(|| status_de(&engine, &env.id) == "sent", 2_000).await,
        "status precisa ir a sent quando o frame entra na fila do link"
    );
    task.abort();
}

#[tokio::test]
async fn reconnect_nao_marca_failed_antes_de_tentar() {
    let (engine, _dir) = engine();
    let peer = "peer-teto";
    let (_conv, env) = dm_com_mensagem(&engine, peer, "sent");
    engine.store.enqueue_outbox(&env.id, peer).unwrap();
    for _ in 0..Store::OUTBOX_MAX_ATTEMPTS {
        engine.store.bump_outbox(&env.id).unwrap();
    }

    let mut rx = instala_link(&engine, peer);
    let task = inicia_command_loop(&engine);
    engine
        .cmd_tx
        .send(EngineCmd::FlushOutbox(peer.into()))
        .unwrap();

    let (_, frame) = timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("peer que voltou merece uma tentativa nova")
        .unwrap();
    assert!(matches!(frame, SecureFrame::Msg(m) if m.id == env.id));
    assert_ne!(
        status_de(&engine, &env.id),
        "failed",
        "teto de tentativas de um link morto não pode virar failed logo após reconectar"
    );
    task.abort();
}

#[tokio::test]
async fn teto_de_tentativas_com_link_vivo_ainda_marca_failed() {
    let (engine, _dir) = engine();
    let peer = "peer-sem-ack";
    let (_conv, env) = dm_com_mensagem(&engine, peer, "sent");
    engine.store.enqueue_outbox(&env.id, peer).unwrap();
    for _ in 0..Store::OUTBOX_MAX_ATTEMPTS {
        engine.store.bump_outbox(&env.id).unwrap();
    }

    // Link online, mas antigo o bastante para não ser tratado como reconexão:
    // tentativas contra um link vivo que não confirma devem terminar em failed.
    let mut rx = instala_link_desde(&engine, peer, crate::identity::now_ms() - 120_000);
    let task = inicia_command_loop(&engine);
    engine
        .cmd_tx
        .send(EngineCmd::FlushOutbox(peer.into()))
        .unwrap();

    assert!(
        esperar(|| status_de(&engine, &env.id) == "failed", 2_000).await,
        "sem ack depois do teto, o status honesto é failed"
    );
    assert!(timeout(Duration::from_millis(200), rx.recv())
        .await
        .is_err());
    assert_eq!(engine.store.outbox_len_for_peer(peer), 0);
    task.abort();
}

#[tokio::test]
async fn ack_autorizado_marca_delivered_e_limpa_o_outbox() {
    let (a, _da) = engine();
    let (b, _db) = engine();
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    a.store.set_friend(&fp_b, "B", "accepted").unwrap();
    b.store.set_friend(&fp_a, "A", "accepted").unwrap();

    let conv = a.open_dm(&fp_b, "B").unwrap();
    let env = MessageEnvelope::new(&a.keypair, &conv.id, "oi");
    a.store.insert_message(&env, "out", "sent").unwrap();
    a.store.enqueue_outbox(&env.id, &fp_b).unwrap();

    f_message::handle_message(
        &b,
        &fp_a,
        &a.identity.pubkey_hex,
        "A",
        SecureFrame::Msg(env.clone()),
    )
    .await
    .unwrap();
    assert!(
        b.store.message_by_id(&env.id).unwrap().is_some(),
        "B precisa guardar antes de confirmar"
    );

    let mut crx = b
        .cmd_rx
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .unwrap();
    let ack = timeout(Duration::from_secs(2), crx.recv())
        .await
        .unwrap()
        .unwrap();
    let EngineCmd::SendToPeer(destino, SecureFrame::Ack { msg_id }) = ack else {
        panic!("B deveria responder Ack a A");
    };
    assert_eq!(destino, fp_a);
    assert_eq!(msg_id, env.id);

    f_message::handle_message(
        &a,
        &fp_b,
        &b.identity.pubkey_hex,
        "B",
        SecureFrame::Ack {
            msg_id: env.id.clone(),
        },
    )
    .await
    .unwrap();

    assert_eq!(status_de(&a, &env.id), "delivered");
    assert_eq!(a.store.outbox_len_for_peer(&fp_b), 0);
}

#[tokio::test]
async fn ack_de_peer_nao_autorizado_nao_entrega() {
    let (a, _da) = engine();
    let intruso = Keypair::generate();
    let fp_b = "peer-destino";
    let (_conv, env) = dm_com_mensagem(&a, fp_b, "sent");
    a.store.enqueue_outbox(&env.id, fp_b).unwrap();

    let err = f_message::handle_message(
        &a,
        &intruso.fingerprint(),
        &intruso.public_hex(),
        "X",
        SecureFrame::Ack {
            msg_id: env.id.clone(),
        },
    )
    .await
    .unwrap_err();

    assert!(err.to_string().contains("não autorizado"));
    assert_eq!(status_de(&a, &env.id), "sent");
    assert_eq!(a.store.outbox_len_for_peer(fp_b), 1);
}

#[tokio::test]
async fn ack_atrasado_apos_failed_ainda_entrega_e_nao_regride_read() {
    let (a, _da) = engine();
    let fp_b = "peer-late";
    let (_conv, env) = dm_com_mensagem(&a, fp_b, "failed");
    a.store.enqueue_outbox(&env.id, fp_b).unwrap();

    f_message::handle_message(
        &a,
        fp_b,
        &Keypair::generate().public_hex(),
        "B",
        SecureFrame::Ack {
            msg_id: env.id.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(status_de(&a, &env.id), "delivered");

    let (_conv2, lida) = dm_com_mensagem(&a, fp_b, "read");
    a.store.enqueue_outbox(&lida.id, fp_b).unwrap();
    f_message::handle_message(
        &a,
        fp_b,
        &Keypair::generate().public_hex(),
        "B",
        SecureFrame::Ack {
            msg_id: lida.id.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        status_de(&a, &lida.id),
        "read",
        "Ack duplicado não pode regredir read para delivered"
    );
    assert_eq!(a.store.outbox_len_for_peer(fp_b), 0);
}

#[tokio::test]
async fn reenvio_idempotente_nao_duplica_e_responde_ack() {
    let (a, _da) = engine();
    let (b, _db) = engine();
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    a.store.set_friend(&fp_b, "B", "accepted").unwrap();
    b.store.set_friend(&fp_a, "A", "accepted").unwrap();

    let conv = a.open_dm(&fp_b, "B").unwrap();
    let env = MessageEnvelope::new(&a.keypair, &conv.id, "reenvio");
    a.store.insert_message(&env, "out", "sent").unwrap();
    a.store.enqueue_outbox(&env.id, &fp_b).unwrap();

    for _ in 0..3 {
        f_message::handle_message(
            &b,
            &fp_a,
            &a.identity.pubkey_hex,
            "A",
            SecureFrame::Msg(env.clone()),
        )
        .await
        .unwrap();
    }

    let total = b.store.list_messages_window(&conv.id, None, 50).unwrap();
    assert_eq!(
        total.len(),
        1,
        "o mesmo msg_id não pode duplicar no receptor"
    );
    assert_eq!(total[0].id, env.id);
}

#[tokio::test]
async fn id_reaproveitado_em_outra_conversa_nao_recebe_ack() {
    let (a, _da) = engine();
    let (b, _db) = engine();
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    a.store.set_friend(&fp_b, "B", "accepted").unwrap();
    b.store.set_friend(&fp_a, "A", "accepted").unwrap();

    let conv = a.open_dm(&fp_b, "B").unwrap();
    let env = MessageEnvelope::new(&a.keypair, &conv.id, "original");
    f_message::handle_message(
        &b,
        &fp_a,
        &a.identity.pubkey_hex,
        "A",
        SecureFrame::Msg(env.clone()),
    )
    .await
    .unwrap();

    // Mesmo id, outra conversa, assinatura válida: o receptor não pode
    // confirmar entrega de uma mensagem que não guardou nessa conversa.
    let mut forjada = env.clone();
    forjada.conv_id = "outra-conversa".into();
    forjada.sig = a.keypair.sign(&crate::protocol::message_sign_bytes(
        &forjada.id,
        &forjada.conv_id,
        &forjada.author_fp,
        &forjada.body,
        forjada.ts,
    ));

    let err = f_message::handle_message(
        &b,
        &fp_a,
        &a.identity.pubkey_hex,
        "A",
        SecureFrame::Msg(forjada),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("id de mensagem reutilizado"));
}

#[tokio::test]
async fn mensagem_apagada_na_tela_nao_volta_nem_consome_intro() {
    let (a, _da) = engine();
    let (b, _db) = engine();
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();

    // Sem amizade: entra no caminho de introdução, que tem crédito limitado.
    let conv = a.open_dm(&fp_b, "B").unwrap();
    let env = MessageEnvelope::new(&a.keypair, &conv.id, "apagada");
    f_message::handle_message(
        &b,
        &fp_a,
        &a.identity.pubkey_hex,
        "A",
        SecureFrame::Msg(env.clone()),
    )
    .await
    .unwrap();
    b.store.hide_messages_local(&[env.id.clone()]).unwrap();

    for _ in 0..3 {
        f_message::handle_message(
            &b,
            &fp_a,
            &a.identity.pubkey_hex,
            "A",
            SecureFrame::Msg(env.clone()),
        )
        .await
        .unwrap();
    }

    assert!(b.store.message_by_id(&env.id).unwrap().is_none());
    assert!(b.store.is_message_hidden(&env.id));
}

#[test]
fn canal_enfileirado_sem_kind_sai_como_channelmsg() {
    let (engine, _dir) = engine();
    let host = "host-do-canal";
    let me = engine.identity.fingerprint.clone();
    engine
        .store
        .create_community("comm-1", "Comunidade", &me, &[("canal-1", "geral")])
        .unwrap();
    let env = MessageEnvelope::new(&engine.keypair, "canal-1", "oi no canal");
    engine.store.insert_message(&env, "out", "pending").unwrap();
    // Caminho real do `send_channel_message`: enfileira sem `kind`.
    engine.store.enqueue_outbox(&env.id, host).unwrap();

    let frame = outbox_frame(&engine, host, &env.id);

    match frame {
        Some(SecureFrame::ChannelMsg {
            community_id,
            channel_id,
            env: enviada,
            ..
        }) => {
            assert_eq!(community_id, "comm-1");
            assert_eq!(channel_id, "canal-1");
            assert_eq!(enviada.id, env.id);
        }
        other => panic!("canal deve sair como ChannelMsg, veio {other:?}"),
    }
    assert_eq!(engine.store.outbox_len_for_peer(host), 1);
}

#[tokio::test]
async fn channel_ack_de_quem_nao_e_host_nao_entrega() {
    let (a, _da) = engine();
    let host = "host-canal";
    let intruso = Keypair::generate();
    a.store
        .create_community("comm-a", "Comunidade", host, &[("canal-a", "geral")])
        .unwrap();
    let env = MessageEnvelope::new(&a.keypair, "canal-a", "oi");
    a.store.insert_message(&env, "out", "sent").unwrap();
    a.store.enqueue_outbox(&env.id, host).unwrap();

    let err = f_message::handle_message(
        &a,
        &intruso.fingerprint(),
        &intruso.public_hex(),
        "X",
        SecureFrame::ChannelAck {
            env_id: env.id.clone(),
        },
    )
    .await
    .unwrap_err();

    assert!(err.to_string().contains("fora do host"));
    assert_eq!(status_de(&a, &env.id), "sent");
    assert_eq!(a.store.outbox_len_for_peer(host), 1);
}

#[tokio::test]
async fn channel_ack_nao_regride_read() {
    let (a, _da) = engine();
    let host = "host-canal";
    a.store
        .create_community("comm-b", "Comunidade", host, &[("canal-b", "geral")])
        .unwrap();
    let env = MessageEnvelope::new(&a.keypair, "canal-b", "lida");
    a.store.insert_message(&env, "out", "read").unwrap();
    a.store.enqueue_outbox(&env.id, host).unwrap();

    f_message::handle_message(
        &a,
        host,
        &Keypair::generate().public_hex(),
        "Host",
        SecureFrame::ChannelAck {
            env_id: env.id.clone(),
        },
    )
    .await
    .unwrap();

    assert_eq!(
        status_de(&a, &env.id),
        "read",
        "ChannelAck duplicado não pode regredir read para delivered"
    );
    assert_eq!(a.store.outbox_len_for_peer(host), 0);
}

#[tokio::test]
async fn id_reaproveitado_com_corpo_diferente_nao_recebe_ack() {
    let (a, _da) = engine();
    let (b, _db) = engine();
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    a.store.set_friend(&fp_b, "B", "accepted").unwrap();
    b.store.set_friend(&fp_a, "A", "accepted").unwrap();

    let conv = a.open_dm(&fp_b, "B").unwrap();
    let env = MessageEnvelope::new(&a.keypair, &conv.id, "original");
    f_message::handle_message(
        &b,
        &fp_a,
        &a.identity.pubkey_hex,
        "A",
        SecureFrame::Msg(env.clone()),
    )
    .await
    .unwrap();

    let mut forjada = env.clone();
    forjada.body = "outro corpo".into();
    forjada.sig = a.keypair.sign(&crate::protocol::message_sign_bytes(
        &forjada.id,
        &forjada.conv_id,
        &forjada.author_fp,
        &forjada.body,
        forjada.ts,
    ));

    let err = f_message::handle_message(
        &b,
        &fp_a,
        &a.identity.pubkey_hex,
        "A",
        SecureFrame::Msg(forjada),
    )
    .await
    .unwrap_err();

    assert!(err.to_string().contains("id de mensagem reutilizado"));
    let salvas = b.store.list_messages_window(&conv.id, None, 50).unwrap();
    assert_eq!(salvas.len(), 1);
    assert_eq!(salvas[0].body, "original");
}
