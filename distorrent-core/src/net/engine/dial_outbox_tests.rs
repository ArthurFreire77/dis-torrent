use super::*;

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

#[test]
fn outbox_sem_mensagem_e_descartado_em_vez_de_travar_o_link() {
    let (engine, _dir) = engine();
    engine.store.enqueue_outbox("apagada", "peer-a").unwrap();
    assert_eq!(engine.store.outbox_len_for_peer("peer-a"), 1);

    assert!(outbox_frame(&engine, "apagada").is_none());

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

    assert!(outbox_frame(&engine, &env.id).is_none());

    assert_eq!(engine.store.outbox_len_for_peer("peer-a"), 0);
    assert!(engine.store.message_by_id(&env.id).unwrap().is_some());
}

#[test]
fn mensagem_valida_continua_na_fila_ate_o_ack() {
    let (engine, _dir) = engine();
    let peer = "peer-valido";
    let conv = engine
        .store
        .ensure_dm_conversation(&engine.identity.fingerprint, peer, "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&engine.keypair, &conv.id, "texto");
    engine.store.insert_message(&env, "out", "pending").unwrap();
    engine.store.enqueue_outbox(&env.id, peer).unwrap();

    let frame = outbox_frame(&engine, &env.id);

    assert!(matches!(frame, Some(SecureFrame::Msg(msg)) if msg.id == env.id));
    assert_eq!(engine.store.outbox_len_for_peer(peer), 1);
}
