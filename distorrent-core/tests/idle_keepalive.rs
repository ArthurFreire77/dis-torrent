use std::sync::Arc;
use std::time::Duration;

use distorrent_core::net::engine::{EngineEvent, NetworkEngine, NetworkState};
use distorrent_core::net::relay::MemRelay;
use distorrent_core::storage::Store;

fn spawn_user(nick: &str, hub: MemRelay) -> (Arc<NetworkEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = distorrent_core::identity::Keypair::generate();
    let engine = NetworkEngine::new(store, kp, nick.to_string(), dir.path().to_path_buf());
    engine.set_relay_backend(Arc::new(hub));
    engine.start_with_discovery(false).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    (engine, dir)
}

async fn wait_online(a: &Arc<NetworkEngine>, b: &Arc<NetworkEngine>, fp_a: &str, fp_b: &str) {
    tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            if a.peer_state(fp_b) == NetworkState::Connected
                && b.peer_state(fp_a) == NetworkState::Connected
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("pares não ficaram online");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn relay_ocioso_nao_desconecta_depois_de_um_minuto() {
    std::env::set_var("DISTORRENT_NO_ANNOUNCE", "1");
    let hub = MemRelay::new();
    let (a, _da) = spawn_user("IdleA", hub.clone());
    let (b, _db) = spawn_user("IdleB", hub);
    let fp_a = a.identity().fingerprint.clone();
    let fp_b = b.identity().fingerprint.clone();
    let mut ev_a = a.subscribe();
    let mut ev_b = b.subscribe();

    a.friend_request(&fp_b).unwrap();
    wait_online(&a, &b, &fp_a, &fp_b).await;
    b.friend_respond(&fp_a, true).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;

    let inicio = tokio::time::Instant::now();
    let inicio_ms = distorrent_core::identity::now_ms();
    let mut offline_a = 0;
    let mut offline_b = 0;
    while inicio.elapsed() < Duration::from_secs(70) {
        tokio::select! {
            ev = ev_a.recv() => {
                if matches!(ev, Ok(EngineEvent::PeerOffline { ref fp }) if fp == &fp_b) {
                    offline_a += 1;
                }
            }
            ev = ev_b.recv() => {
                if matches!(ev, Ok(EngineEvent::PeerOffline { ref fp }) if fp == &fp_a) {
                    offline_b += 1;
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
    }

    assert_eq!(offline_a, 0, "A derrubou um relay ocioso e saudável");
    assert_eq!(offline_b, 0, "B derrubou um relay ocioso e saudável");
    assert_eq!(a.peer_state(&fp_b), NetworkState::Connected);
    assert_eq!(b.peer_state(&fp_a), NetworkState::Connected);
    let agora = distorrent_core::identity::now_ms();
    let pong_a = a.peer_diag(&fp_b).last_pong_ms;
    let pong_b = b.peer_diag(&fp_a).last_pong_ms;
    assert!(
        pong_a >= inicio_ms && agora - pong_a < 65_000,
        "Pong de A não renovou"
    );
    assert!(
        pong_b >= inicio_ms && agora - pong_b < 65_000,
        "Pong de B não renovou"
    );
    a.shutdown();
    b.shutdown();
}
