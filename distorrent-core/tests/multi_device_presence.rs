//! Presença por dispositivo/sessão: precedência, expiração de sessão antiga,
//! status desconhecido nunca promove e offline explícito não vira online.

use distorrent_core::device_registry::{
    self, AggregatedPresence, DevicePresence, SYNC_KIND_PRESENCE,
};
use distorrent_core::identity::{now_ms, Keypair};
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

#[test]
fn visibility_fails_closed_and_controls_who_sees_status() {
    use distorrent_core::social::{
        presence_visibility_allows, PRESENCE_VISIBILITY_CONTACTS, PRESENCE_VISIBILITY_FRIENDS,
        PRESENCE_VISIBILITY_NOBODY,
    };
    assert!(presence_visibility_allows(
        PRESENCE_VISIBILITY_CONTACTS,
        false,
        true
    ));
    assert!(!presence_visibility_allows(
        PRESENCE_VISIBILITY_FRIENDS,
        false,
        true
    ));
    assert!(presence_visibility_allows(
        PRESENCE_VISIBILITY_FRIENDS,
        true,
        true
    ));
    assert!(!presence_visibility_allows(
        PRESENCE_VISIBILITY_NOBODY,
        true,
        true
    ));
    assert!(
        !presence_visibility_allows("todos", true, true),
        "valor desconhecido não libera"
    );

    let s = store();
    assert_eq!(s.presence_visibility(), "contacts", "padrão anterior");
    s.presence_visibility_set("friends").unwrap();
    assert_eq!(s.presence_visibility(), "friends");
    assert!(s.presence_visibility_set("todos").is_err());
    s.kv_set("presence.visibility", "todos").unwrap();
    assert_eq!(
        s.presence_visibility(),
        "contacts",
        "KV adulterado volta ao padrão seguro"
    );
}

fn presence_rig() -> (
    Keypair,
    String,
    Store,
    Store,
    device_registry::DeviceInfo,
    device_registry::DeviceInfo,
) {
    let account = Keypair::generate();
    let fp = account.fingerprint();
    let pc = store();
    let phone = store();
    let pc_dev = pc
        .device_register(&fp, "PC", Keypair::generate().public_hex().as_str())
        .unwrap();
    let phone_dev = pc
        .device_register(&fp, "Celular", Keypair::generate().public_hex().as_str())
        .unwrap();
    phone
        .device_register(&fp, "PC", pc_dev.device_pubkey_hex.as_str())
        .unwrap();
    let phone_copy = phone
        .device_register(&fp, "Celular", phone_dev.device_pubkey_hex.as_str())
        .unwrap();
    (account, fp, pc, phone, pc_dev, phone_copy)
}

#[test]
fn presence_replicates_between_devices_through_signed_sync() {
    let (account, fp, pc, phone, pc_dev, phone_dev) = presence_rig();
    pc.device_presence_update_and_sync(&account, &fp, &pc_dev.device_id, "sessao-pc", "online")
        .unwrap();
    // Heartbeat repetido não vira evento novo; mudança de status vira.
    pc.device_presence_update_and_sync(&account, &fp, &pc_dev.device_id, "sessao-pc", "online")
        .unwrap();
    let first = pc.sync_manifest_out(&pc_dev.device_id, &phone_dev.device_id);
    assert_eq!(first.events.len(), 1, "heartbeat não inunda o log");
    let report = phone
        .sync_apply_manifest(&account.public_hex(), &first)
        .unwrap();
    assert_eq!(report.accepted, 1);
    let agg = aggregate(&phone, &fp);
    assert_eq!(agg.status, "online");
    assert_eq!(agg.devices.len(), 1);
    assert_eq!(agg.devices[0].device_id, pc_dev.device_id);
    assert_eq!(agg.devices[0].session_id, "sessao-pc");

    pc.device_presence_update_and_sync(&account, &fp, &pc_dev.device_id, "sessao-pc", "dnd")
        .unwrap();
    let second = pc.sync_manifest_out(&pc_dev.device_id, &phone_dev.device_id);
    assert_eq!(
        second.events.len(),
        1,
        "nova presença substitui a anterior em vez de empilhar"
    );
    let latest: DevicePresence = serde_json::from_str(&second.events[0].payload_json).unwrap();
    assert_eq!(latest.status, "dnd");
    let report = phone
        .sync_apply_manifest(&account.public_hex(), &second)
        .unwrap();
    assert_eq!(report.accepted, 1);
    assert_eq!(aggregate(&phone, &fp).status, "dnd");
}

#[test]
fn relay_keeps_only_the_latest_presence_event_per_device() {
    let (account, fp, pc, phone, pc_dev, phone_dev) = presence_rig();
    pc.device_presence_update_and_sync(&account, &fp, &pc_dev.device_id, "sessao-pc", "online")
        .unwrap();
    let first = pc.sync_manifest_out(&pc_dev.device_id, &phone_dev.device_id);
    phone
        .sync_apply_manifest(&account.public_hex(), &first)
        .unwrap();

    pc.device_presence_update_and_sync(&account, &fp, &pc_dev.device_id, "sessao-pc", "dnd")
        .unwrap();
    let second = pc.sync_manifest_out(&pc_dev.device_id, &phone_dev.device_id);
    phone
        .sync_apply_manifest(&account.public_hex(), &second)
        .unwrap();

    // O relay também substitui: o tablet recebe só o estado mais recente.
    let relayed = phone.sync_manifest_out(&phone_dev.device_id, "tablet");
    assert_eq!(relayed.events.len(), 1, "relay não empilha presença");
    let latest: DevicePresence = serde_json::from_str(&relayed.events[0].payload_json).unwrap();
    assert_eq!(latest.status, "dnd");
}

#[test]
fn stale_or_forged_presence_never_reanimates_a_device() {
    let (account, fp, pc, phone, pc_dev, phone_dev) = presence_rig();
    // Evento atrasado além da janela de relógio: ignorado, sem prender o cursor.
    let old = now_ms() - device_registry::DEVICE_PRESENCE_SYNC_MIN_INTERVAL_MS * 2 - 5_000;
    let stale = DevicePresence {
        fp: fp.clone(),
        device_id: pc_dev.device_id.clone(),
        session_id: "sessao-velha".into(),
        status: "online".into(),
        updated_at: old,
    };
    pc.sync_event_record(
        &account,
        SYNC_KIND_PRESENCE,
        &pc_dev.device_id,
        old,
        &pc_dev.device_id,
        &stale,
    )
    .unwrap();
    let manifest = pc.sync_manifest_out(&pc_dev.device_id, &phone_dev.device_id);
    let report = phone
        .sync_apply_manifest(&account.public_hex(), &manifest)
        .unwrap();
    assert_eq!(report.accepted, 0);
    assert_eq!(report.rejected, 0, "atraso é conflito, não erro");
    assert_eq!(aggregate(&phone, &fp).status, "offline");

    // Um PC não pode anunciar a sessão do celular.
    let forged = DevicePresence {
        fp: fp.clone(),
        device_id: phone_dev.device_id.clone(),
        session_id: "sessao-phone".into(),
        status: "online".into(),
        updated_at: now_ms(),
    };
    let pc_forged = store();
    pc_forged
        .device_register(&fp, "PC", pc_dev.device_pubkey_hex.as_str())
        .unwrap();
    pc_forged
        .device_register(&fp, "Celular", phone_dev.device_pubkey_hex.as_str())
        .unwrap();
    pc_forged
        .sync_event_record(
            &account,
            SYNC_KIND_PRESENCE,
            &pc_dev.device_id,
            now_ms(),
            &pc_dev.device_id,
            &forged,
        )
        .unwrap();
    let phone_copy = store();
    phone_copy
        .device_register(&fp, "PC", pc_dev.device_pubkey_hex.as_str())
        .unwrap();
    phone_copy
        .device_register(&fp, "Celular", phone_dev.device_pubkey_hex.as_str())
        .unwrap();
    let manifest = pc_forged.sync_manifest_out(&pc_dev.device_id, &phone_dev.device_id);
    let report = phone_copy
        .sync_apply_manifest(&account.public_hex(), &manifest)
        .unwrap();
    assert_eq!(report.accepted, 0);
    assert_eq!(
        report.rejected, 1,
        "origem não pode falar pelo outro aparelho"
    );
    assert_eq!(aggregate(&phone_copy, &fp).status, "offline");
}
