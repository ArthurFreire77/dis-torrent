use super::*;
use crate::storage::Store;
use std::sync::Arc;

fn mk_engine(nick: &str) -> (Arc<NetworkEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = Keypair::generate();
    let e = NetworkEngine::new(store, kp, nick.to_string(), dir.path().to_path_buf());
    (e, dir)
}

fn instala_link_online(engine: &Arc<NetworkEngine>, peer: &str) {
    engine.links.lock().unwrap().insert(
        peer.to_string(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: None,
            drop_notify: Notify::new(),
            via_relay: true,
            initiator: false,
            since_ms: std::sync::atomic::AtomicI64::new(crate::identity::now_ms()),
        }),
    );
}

#[test]
fn sem_linha_de_presenca_o_quadro_local_e_online() {
    let (e, _d) = mk_engine("presenca-nova");
    let p = e.self_presence_view();
    assert_eq!(
        p.status, "online",
        "app recém-aberto não pode se anunciar offline"
    );
    assert_eq!(p.fp, e.identity.fingerprint);
}

#[test]
fn announce_publica_online_para_amigo_com_link() {
    let (e, _d) = mk_engine("presenca-anuncio");
    let peer = "peer-amigo";
    e.store.set_friend(peer, "Amigo", "accepted").unwrap();
    instala_link_online(&e, peer);
    let mut cmd_rx = e.cmd_rx.lock().unwrap().take().unwrap();

    e.announce_presence();

    match cmd_rx.try_recv() {
        Ok(EngineCmd::SendToPeer(fp, SecureFrame::PresenceSet { status, .. })) => {
            assert_eq!(fp, peer);
            assert_eq!(status, "online");
        }
        _ => panic!("anúncio ausente/errado"),
    }
}

#[test]
fn query_presence_so_age_em_contato_social() {
    let (e, _d) = mk_engine("presenca-pull");
    let peer = "peer-pull";
    let mut cmd_rx = e.cmd_rx.lock().unwrap().take().unwrap();

    e.query_presence(&e.identity.fingerprint);
    e.query_presence("peer-estranho");
    assert!(cmd_rx.try_recv().is_err(), "self/estranho não recebem ping");

    e.store.set_friend(peer, "Pull", "accepted").unwrap();
    e.query_presence(peer);
    match cmd_rx.try_recv() {
        Ok(EngineCmd::SendToPeer(fp, SecureFrame::PresencePing)) => assert_eq!(fp, peer),
        _ => panic!("PresencePing esperado"),
    }

    e.store.set_friend(peer, "Pull", "blocked").unwrap();
    e.query_presence(peer);
    assert!(cmd_rx.try_recv().is_err(), "bloqueado não é consultado");
}

#[test]
fn presenca_velha_ou_ausente_exige_novo_pedido() {
    let agora = crate::identity::now_ms();
    assert!(presence_record_stale(0, agora), "sem linha precisa de pull");
    assert!(!presence_record_stale(agora - 30_000, agora));
    assert!(presence_record_stale(
        agora - PRESENCE_PULL_STALE_MS - 1,
        agora
    ));
}
