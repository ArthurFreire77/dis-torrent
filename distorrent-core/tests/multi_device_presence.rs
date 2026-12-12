//! Presença por dispositivo/sessão: precedência, expiração de sessão antiga,
//! status desconhecido nunca promove e offline explícito não vira online.

use distorrent_core::device_registry::{self, AggregatedPresence};
use distorrent_core::identity::now_ms;
use distorrent_core::storage::Store;

fn store() -> Store {
    Store::open_in_memory().unwrap()
}

fn aggregate(s: &Store, fp: &str) -> AggregatedPresence {
    s.device_presence_aggregate(fp).unwrap()
}

fn update(s: &Store, fp: &str, device: &str, session: &str, status: &str) {
    s.device_presence_update(fp, device, session, status)
        .unwrap();
}

fn update_at(s: &Store, fp: &str, device: &str, session: &str, status: &str, age_ms: i64) {
    s.device_presence_update_at(fp, device, session, status, now_ms() - age_ms)
        .unwrap();
}

#[test]
fn precedence_dnd_beats_online_beats_idle() {
    let s = store();
    let fp = "fpconta123456";
    update(&s, fp, "pc", "sessao-pc", "online");
    update(&s, fp, "phone", "sessao-phone", "idle");
    assert_eq!(aggregate(&s, fp).status, "online");
    update(&s, fp, "phone", "sessao-phone", "dnd");
    assert_eq!(aggregate(&s, fp).status, "dnd");
    // Tirando o dnd, volta para online, não para idle.
    update(&s, fp, "phone", "sessao-phone", "offline");
    assert_eq!(aggregate(&s, fp).status, "online");
}

#[test]
fn explicit_offline_never_promotes() {
    let s = store();
    let fp = "fpconta123456";
    update(&s, fp, "pc", "sessao-pc", "offline");
    let agg = aggregate(&s, fp);
    assert_eq!(agg.status, "offline");
    assert_eq!(agg.devices.len(), 1, "dispositivo offline segue na lista");
    update(&s, fp, "phone", "sessao-phone", "online");
    assert_eq!(aggregate(&s, fp).status, "online");
}

#[test]
fn stale_session_is_ignored_and_drops_out() {
    let s = store();
    let fp = "fpconta123456";
    // Sessão do PC com carimbo velho (além do TTL).
    update_at(
        &s,
        fp,
        "pc",
        "sessao-pc",
        "online",
        device_registry::DEVICE_SESSION_TTL_MS + 5_000,
    );
    update(&s, fp, "phone", "sessao-phone", "online");
    let agg = aggregate(&s, fp);
    assert_eq!(agg.status, "online", "sessão fresca mantém presença");
    assert_eq!(agg.devices.len(), 1, "sessão antiga sai da lista");
    assert_eq!(agg.devices[0].device_id, "phone");
    // Sem nenhuma sessão fresca: offline, nunca "online" fantasma.
    update(&s, fp, "phone", "sessao-phone", "offline");
    assert_eq!(aggregate(&s, fp).status, "offline");
}

#[test]
fn unknown_status_is_refused_and_never_promotes() {
    let s = store();
    let fp = "fpconta123456";
    assert!(s
        .device_presence_update(fp, "pc", "sessao", "away")
        .is_err());
    assert!(s
        .device_presence_update(fp, "pc", "sessao", "unknown")
        .is_err());
    // Registro corrompido/legado com status desconhecido não promove nada.
    let raw = serde_json::json!({
        "fp": fp, "device_id": "pc", "session_id": "sessao",
        "status": "galáctico", "updated_at": now_ms()
    });
    s.kv_set(&Store::device_presence_key(fp, "pc"), &raw.to_string())
        .unwrap();
    assert_eq!(aggregate(&s, fp).status, "offline");
    // Com um dispositivo real ao lado, o desconhecido não interfere.
    update(&s, fp, "phone", "sessao-phone", "idle");
    assert_eq!(aggregate(&s, fp).status, "idle");
}

#[test]
fn absurd_future_timestamp_is_not_trusted() {
    let s = store();
    let fp = "fpconta123456";
    // Carimbo no futuro distante: não pode parecer "acabado de ver" para sempre.
    let far = now_ms() + device_registry::DEVICE_SESSION_TTL_MS * 10;
    s.device_presence_update_at(fp, "pc", "sessao", "online", far)
        .unwrap();
    let agg = aggregate(&s, fp);
    assert_eq!(
        agg.status, "offline",
        "carimbo impossível não é presença viva"
    );
}

#[test]
fn session_identifiers_are_validated() {
    let s = store();
    let fp = "fpconta123456";
    assert!(s.device_presence_update(fp, "pc", "", "online").is_err());
    assert!(s
        .device_presence_update(fp, "", "sessao", "online")
        .is_err());
    assert!(s
        .device_presence_update(fp, "pc", "a".repeat(200).as_str(), "online")
        .is_err());
    assert!(s
        .device_presence_update(fp, "ponto.c", "sessao", "online")
        .is_err());
    assert!(s
        .device_presence_update(fp, "pc", "sessao-valida-1", "online")
        .is_ok());
}

#[test]
fn revoking_device_kills_its_presence() {
    use distorrent_core::identity::Keypair;
    let s = store();
    let fp = Keypair::generate().fingerprint();
    let d = s
        .device_register(&fp, "Celular", "aa".repeat(32).as_str())
        .unwrap();
    update(&s, &fp, &d.device_id, "sessao", "dnd");
    assert_eq!(aggregate(&s, &fp).status, "dnd");
    s.device_revoke(&d.device_id, "perda").unwrap();
    assert_eq!(aggregate(&s, &fp).status, "offline", "revogado sai do ar");
}
