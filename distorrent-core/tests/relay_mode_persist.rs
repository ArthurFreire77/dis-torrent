use std::sync::Arc;

use distorrent_core::identity::Keypair;
use distorrent_core::net::engine::NetworkEngine;
use distorrent_core::storage::Store;

fn engine(dir: &std::path::Path, store: Arc<Store>, nick: &str) -> Arc<NetworkEngine> {
    NetworkEngine::new(
        store,
        Keypair::generate(),
        nick.to_string(),
        dir.to_path_buf(),
    )
}

#[tokio::test]
async fn modo_somente_direto_persiste_e_vale_no_boot() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("distorrent.db");
    let store = Arc::new(Store::open(&db).unwrap());
    let a = engine(dir.path(), store.clone(), "DiretoA");

    let info = a.set_relay_mode("direct").unwrap();
    assert_eq!(info.mode, "direct");
    assert_eq!(info.effective_mode, "direct");
    assert!(
        !info.relay_enabled,
        "modo direto não pode deixar relay ligado"
    );
    assert!(a.relay_is_disabled());
    assert_eq!(a.relay_mode(), "direct");

    // Um segundo motor com o mesmo banco precisa aplicar a preferência no start.
    let b = engine(dir.path(), store, "DiretoB");
    b.start_with_discovery(false).unwrap();
    assert!(
        b.relay_is_disabled(),
        "boot deve aplicar network.relay_mode"
    );
    b.shutdown();
}

#[test]
fn somente_direto_e_recusado_com_privacidade_anonima() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let e = engine(dir.path(), store, "DiretoC");

    e.privacy_set_mode("proxy").unwrap();
    let err = e.set_relay_mode("direct").unwrap_err().to_string();
    assert!(
        err.contains("proxy/Tor"),
        "mensagem precisa explicar o conflito: {err}"
    );
    assert_eq!(e.relay_mode(), "auto", "recusa não pode persistir o modo");
    assert!(
        !e.relay_is_disabled(),
        "proxy/Tor mantém o relay anônimo disponível"
    );
}
