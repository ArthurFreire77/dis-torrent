//! Testes do registro de dispositivos: pareamento de uso único, revogação,
//! sessão, export assinado e sincronização entre dois stores da mesma conta.

use distorrent_core::device_registry::{
    self, SignedDeviceRegistry, SyncEvent, SYNC_KIND_CONVERSATION, SYNC_KIND_MESSAGE,
    SYNC_STATUS_SYNCED,
};
use distorrent_core::identity::Keypair;
use distorrent_core::protocol::MessageEnvelope;
use distorrent_core::storage::Store;

fn store() -> Store {
    Store::open_in_memory().unwrap()
}

fn device_key() -> String {
    Keypair::generate().public_hex()
}

#[test]
fn device_id_is_stable_and_bound_to_pubkey() {
    let s = store();
    let d1 = s
        .device_register("fp-conta", "PC", "11".repeat(32).as_str())
        .unwrap();
    let d2 = s
        .device_register("fp-conta", "PC renomeado", "11".repeat(32).as_str())
        .unwrap();
    assert_eq!(
        d1.device_id, d2.device_id,
        "mesmo par (dono, chave) = mesmo id"
    );
    assert_eq!(d2.name, "PC renomeado");
    let outro = s
        .device_register("fp-conta", "Celular", "22".repeat(32).as_str())
        .unwrap();
    assert_ne!(d1.device_id, outro.device_id);
    assert!(s.device_register("fp-conta", "ruim", "zz").is_err());
}

#[test]
fn revoked_device_cannot_reenter_without_explicit_removal() {
    let s = store();
    let d = s
        .device_register("fp-conta", "PC", device_key().as_str())
        .unwrap();
    s.device_revoke(&d.device_id, "perdido").unwrap();
    assert!(s.device_is_revoked(&d.device_id));
    assert!(s
        .device_register("fp-conta", "PC", d.device_pubkey_hex.as_str())
        .is_err());
    s.device_remove(&d.device_id).unwrap();
    let d2 = s
        .device_register("fp-conta", "PC", d.device_pubkey_hex.as_str())
        .unwrap();
    assert!(!s.device_is_revoked(&d2.device_id));
}

#[test]
fn registry_caps_active_devices() {
    let s = store();
    for i in 0..device_registry::MAX_DEVICES {
        s.device_register("fp-conta", &format!("dev-{i}"), device_key().as_str())
            .unwrap();
    }
    assert!(s
        .device_register("fp-conta", "um a mais", device_key().as_str())
        .is_err());
}

#[test]
fn pairing_code_single_use_replay_and_wrong_code() {
    let s = store();
    let (device, _grant, code) = s
        .device_pairing_grant("fp-conta", "Celular", device_key().as_str())
        .unwrap();
    // Código errado não queima o código certo.
    let wrong = format!("{}.{:0<48}", code.split_once('.').unwrap().0, "ff");
    assert!(s.device_pairing_consume(&wrong).is_err());
    let consumed = s.device_pairing_consume(&code).unwrap();
    assert_eq!(consumed.device_id, device.device_id);
    // Replay: segundo consumo do mesmo código falha.
    assert!(s.device_pairing_consume(&code).is_err());
}

#[test]
fn pairing_code_expires() {
    let s = store();
    let (_device, grant, code) = s
        .device_pairing_grant("fp-conta", "Celular", device_key().as_str())
        .unwrap();
    let key = format!("devices.grant.{}", grant.grant_id);
    let mut g = grant.clone();
    g.exp_ms = distorrent_core::identity::now_ms() - 1;
    s.kv_set(&key, &serde_json::to_string(&g).unwrap()).unwrap();
    assert!(s.device_pairing_consume(&code).is_err());
}

#[test]
fn pairing_refuses_revoked_device() {
    let s = store();
    let (device, _grant, code) = s
        .device_pairing_grant("fp-conta", "Celular", device_key().as_str())
        .unwrap();
    s.device_revoke(&device.device_id, "roubo").unwrap();
    assert!(s.device_pairing_consume(&code).is_err());
}

#[test]
fn session_renewal_refuses_revoked_device() {
    let s = store();
    let d = s
        .device_register("fp-conta", "PC", device_key().as_str())
        .unwrap();
    s.device_session_renew(&d.device_id).unwrap();
    assert!(s.device_get(&d.device_id).unwrap().last_seen > 0);
    s.device_revoke(&d.device_id, "revogado").unwrap();
    assert!(s.device_session_renew(&d.device_id).is_err());
    assert!(s.device_session_renew("nao-existe").is_err());
}

#[test]
fn pairing_code_is_never_persisted_in_clear() {
    let s = store();
    let (_d, _g, code) = s
        .device_pairing_grant("fp-conta", "Celular", device_key().as_str())
        .unwrap();
    let secret = code.split_once('.').unwrap().1;
    for (_key, value) in s.kv_list_prefix("").unwrap() {
        assert!(
            !value.contains(&secret),
            "segredo do código não pode estar no KV"
        );
    }
}

#[test]
fn signed_registry_roundtrip_and_tamper() {
    let s = store();
    let account = Keypair::generate();
    s.device_register(&account.fingerprint(), "PC", device_key().as_str())
        .unwrap();
    s.device_register(&account.fingerprint(), "Celular", device_key().as_str())
        .unwrap();
    let blob = s.device_registry_sign(&account).unwrap();
    let verified = Store::device_registry_signed_verify(&blob).unwrap();
    assert_eq!(verified.len(), 2);
    assert!(verified.iter().all(|d| d.owner_fp == account.fingerprint()));

    let mut tampered = blob.clone();
    tampered.registry_json = tampered.registry_json.replace("PC", "PC2");
    assert!(Store::device_registry_signed_verify(&tampered).is_err());

    let mut other_key = blob.clone();
    other_key.sig_hex = Keypair::generate().sign(b"outro").to_string();
    assert!(Store::device_registry_signed_verify(&other_key).is_err());

    // Registro com dispositivo de outra identidade não pode ser assinado.
    let s2 = store();
    s2.device_register("outro-dono", "intruso", device_key().as_str())
        .unwrap();
    assert!(s2.device_registry_sign(&account).is_err());
}

#[test]
fn signed_registry_rejects_mixed_owners() {
    let s = store();
    let account = Keypair::generate();
    let d = s
        .device_register(&account.fingerprint(), "PC", device_key().as_str())
        .unwrap();
    let blob = s.device_registry_sign(&account).unwrap();
    let mut devices: Vec<_> =
        serde_json::from_str::<Vec<device_registry::DeviceInfo>>(&blob.registry_json).unwrap();
    devices[0].owner_fp = "outro-dono".into();
    let forged = SignedDeviceRegistry {
        registry_json: serde_json::to_string(&devices).unwrap(),
        ..blob
    };
    assert!(Store::device_registry_signed_verify(&forged).is_err());
    let _ = d;
}

// ---- Sincronização dispositivo-a-dispositivo ----

struct Rig {
    account: Keypair,
    pc: Store,
    phone: Store,
    pc_dev: device_registry::DeviceInfo,
    phone_dev: device_registry::DeviceInfo,
    conv_id: String,
    peer_fp: String,
}

/// Dois stores da MESMA conta (identidade migrada), cada um com seu registro
/// de dispositivos e uma conversa DM com uma terceira pessoa.
fn rig() -> Rig {
    let account = Keypair::generate();
    let peer = Keypair::generate();
    let pc = store();
    let phone = store();
    let pc_dev = pc
        .device_register(&account.fingerprint(), "PC", device_key().as_str())
        .unwrap();
    let phone_dev = pc
        .device_register(&account.fingerprint(), "Celular", device_key().as_str())
        .unwrap();
    // O registro acompanha o cofre na migração: os dois lados veem os dois.
    phone
        .device_register(
            &account.fingerprint(),
            "PC",
            pc_dev.device_pubkey_hex.as_str(),
        )
        .unwrap();
    let phone_copy = phone
        .device_register(
            &account.fingerprint(),
            "Celular",
            phone_dev.device_pubkey_hex.as_str(),
        )
        .unwrap();
    let pc_fp = account.fingerprint();
    let peer_fp = peer.fingerprint();
    let conv_id = Store::dm_conversation_id(&pc_fp, &peer_fp);
    pc.ensure_dm_conversation(&pc_fp, &peer_fp, "teste")
        .unwrap();
    phone
        .ensure_dm_conversation(&pc_fp, &peer_fp, "teste")
        .unwrap();
    Rig {
        account,
        pc,
        phone,
        pc_dev,
        phone_dev: phone_copy,
        conv_id,
        peer_fp,
    }
}

#[test]
fn sync_two_stores_message_roundtrip_pc_to_phone_and_back() {
    let r = rig();
    let pc_pub = r.account.public_hex();

    // PC envia mensagem para a pessoa: registra evento de sincronização.
    let env_pc = MessageEnvelope::new(&r.account, &r.conv_id, "oi do PC");
    r.pc.insert_message(&env_pc, "out", "sent").unwrap();
    r.pc.sync_event_record(
        &r.account,
        SYNC_KIND_MESSAGE,
        &env_pc.id,
        env_pc.ts,
        &r.pc_dev.device_id,
        &env_pc,
    )
    .unwrap();

    // Manifesto do PC → celular.
    let manifest =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    assert_eq!(manifest.from_device_id, r.pc_dev.device_id);
    assert_eq!(manifest.events.len(), 1);
    let report = r.phone.sync_apply_manifest(&pc_pub, &manifest).unwrap();
    assert_eq!(report.accepted, 1, "celular aceita a mensagem do PC");
    let msgs = r.phone.list_messages(&r.conv_id, 10).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].id, env_pc.id);
    assert_eq!(msgs[0].body, "oi do PC");
    assert_eq!(msgs[0].direction, "out");
    // Cursor avançou e estado ficou sincronizado.
    let st = r.phone.sync_state_get(&r.pc_dev.device_id);
    assert_eq!(st.pull_cursor, manifest.cursor);
    assert_eq!(st.status, SYNC_STATUS_SYNCED);

    // Celular responde: volta para o PC, com ACK do que já aplicou.
    let env_phone = MessageEnvelope::new(&r.account, &r.conv_id, "oi do celular");
    r.phone.insert_message(&env_phone, "out", "sent").unwrap();
    r.phone
        .sync_event_record(
            &r.account,
            SYNC_KIND_MESSAGE,
            &env_phone.id,
            env_phone.ts,
            &r.phone_dev.device_id,
            &env_phone,
        )
        .unwrap();
    let back = r
        .phone
        .sync_manifest_out(&r.phone_dev.device_id, &r.pc_dev.device_id);
    assert_eq!(back.ack_cursor, manifest.cursor, "ACK real do que aplicou");
    let report_pc = r.pc.sync_apply_manifest(&pc_pub, &back).unwrap();
    assert_eq!(report_pc.accepted, 1);
    r.pc.sync_state_after_ack(&r.phone_dev.device_id, back.ack_cursor)
        .unwrap();
    assert_eq!(r.pc.list_messages(&r.conv_id, 10).unwrap().len(), 2);
    let pc_push = r.pc.sync_state_get(&r.phone_dev.device_id);
    assert_eq!(pc_push.push_cursor, manifest.cursor);
    assert_eq!(pc_push.status, SYNC_STATUS_SYNCED);
}

#[test]
fn sync_is_idempotent_on_redelivery() {
    let r = rig();
    let pc_pub = r.account.public_hex();
    let env = MessageEnvelope::new(&r.account, &r.conv_id, "una vez");
    r.pc.insert_message(&env, "out", "sent").unwrap();
    r.pc.sync_event_record(
        &r.account,
        SYNC_KIND_MESSAGE,
        &env.id,
        env.ts,
        &r.pc_dev.device_id,
        &env,
    )
    .unwrap();
    let manifest =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    let first = r.phone.sync_apply_manifest(&pc_pub, &manifest).unwrap();
    assert_eq!(first.accepted, 1);
    // Reconexão reenvia do cursor: o journal deduplica.
    let again =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    let second = r.phone.sync_apply_manifest(&pc_pub, &again).unwrap();
    assert_eq!(second.accepted, 0);
    assert!(second.duplicates >= 1);
    assert_eq!(r.phone.list_messages(&r.conv_id, 10).unwrap().len(), 1);
}

#[test]
fn sync_never_duplicates_message_already_present() {
    let r = rig();
    let pc_pub = r.account.public_hex();
    let env = MessageEnvelope::new(&r.account, &r.conv_id, "chegou pela rede");
    // A mensagem já existe no celular (recebida pela rede P2P antes).
    r.phone.insert_message(&env, "out", "sent").unwrap();
    r.pc.insert_message(&env, "out", "sent").unwrap();
    r.pc.sync_event_record(
        &r.account,
        SYNC_KIND_MESSAGE,
        &env.id,
        env.ts,
        &r.pc_dev.device_id,
        &env,
    )
    .unwrap();
    let manifest =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    let report = r.phone.sync_apply_manifest(&pc_pub, &manifest).unwrap();
    assert_eq!(report.accepted, 0, "não duplica mensagem existente");
    assert_eq!(report.conflicts, 1);
    assert_eq!(r.phone.list_messages(&r.conv_id, 10).unwrap().len(), 1);
}

#[test]
fn sync_resumes_after_offline_device_returns() {
    let r = rig();
    let pc_pub = r.account.public_hex();
    // Celular offline: PC acumula três mensagens.
    for i in 0..3 {
        let env = MessageEnvelope::new(&r.account, &r.conv_id, &format!("msg {i}"));
        r.pc.insert_message(&env, "out", "sent").unwrap();
        r.pc.sync_event_record(
            &r.account,
            SYNC_KIND_MESSAGE,
            &env.id,
            env.ts,
            &r.pc_dev.device_id,
            &env,
        )
        .unwrap();
    }
    let first =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    assert_eq!(first.events.len(), 3);
    let report = r.phone.sync_apply_manifest(&pc_pub, &first).unwrap();
    assert_eq!(report.accepted, 3);
    assert_eq!(r.phone.list_messages(&r.conv_id, 10).unwrap().len(), 3);
    // PC fica sabendo (ACK) e o celular "volta": novo evento depois do sync.
    r.pc.sync_state_after_ack(&r.phone_dev.device_id, first.cursor)
        .unwrap();
    let env4 = MessageEnvelope::new(&r.account, &r.conv_id, "depois da volta");
    r.pc.insert_message(&env4, "out", "sent").unwrap();
    r.pc.sync_event_record(
        &r.account,
        SYNC_KIND_MESSAGE,
        &env4.id,
        env4.ts,
        &r.pc_dev.device_id,
        &env4,
    )
    .unwrap();
    let second =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    assert!(
        second.events.iter().any(|e| e.entity_id == env4.id),
        "evento novo precisa entrar no manifesto da reconexão"
    );
    let report2 = r.phone.sync_apply_manifest(&pc_pub, &second).unwrap();
    assert_eq!(report2.accepted, 1);
    assert!(
        report2.duplicates >= 1,
        "redelivery do último evento é deduzido"
    );
    assert_eq!(r.phone.list_messages(&r.conv_id, 10).unwrap().len(), 4);
}

#[test]
fn sync_rejects_events_from_revoked_or_unknown_device() {
    let r = rig();
    let pc_pub = r.account.public_hex();
    // PC revoga o celular (por perda): eventos do celular deixam de valer.
    r.pc.device_revoke(&r.phone_dev.device_id, "aparelho perdido")
        .unwrap();
    let env = MessageEnvelope::new(&r.account, &r.conv_id, "do celular revogado");
    r.phone.insert_message(&env, "out", "sent").unwrap();
    r.phone
        .sync_event_record(
            &r.account,
            SYNC_KIND_MESSAGE,
            &env.id,
            env.ts,
            &r.phone_dev.device_id,
            &env,
        )
        .unwrap();
    let manifest = r
        .phone
        .sync_manifest_out(&r.phone_dev.device_id, &r.pc_dev.device_id);
    let report = r.pc.sync_apply_manifest(&pc_pub, &manifest).unwrap();
    assert_eq!(report.rejected, 1);
    assert_eq!(report.accepted, 0);
    assert!(report.errors.iter().any(|e| e.contains("revogado")));
    // No receptor, estado do peer marca erro (nada de "sincronizado" falso).
    let st = r.pc.sync_state_get(&r.phone_dev.device_id);
    assert_eq!(st.status, "error");
    assert!(st.last_error.contains("revogado"));
    assert_eq!(r.pc.list_messages(&r.conv_id, 10).unwrap().len(), 0);
}

#[test]
fn sync_rejects_bad_signature_and_version() {
    let r = rig();
    let pc_pub = r.account.public_hex();
    let mut manifest =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    let env = MessageEnvelope::new(&r.account, &r.conv_id, "com assinatura alheia");
    let impostor = Keypair::generate();
    let event = SyncEvent::sign(
        &impostor,
        SYNC_KIND_MESSAGE,
        &env.id,
        env.ts,
        &r.pc_dev.device_id,
        1,
        &env,
    )
    .unwrap();
    manifest.events.push(event);
    let report = r.phone.sync_apply_manifest(&pc_pub, &manifest).unwrap();
    assert_eq!(report.rejected, 1);

    let mut bad_version =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    bad_version.version = 99;
    assert!(r.phone.sync_apply_manifest(&pc_pub, &bad_version).is_err());
}

#[test]
fn sync_entity_conflict_is_deterministic_and_never_downgrades() {
    let r = rig();
    let pc_pub = r.account.public_hex();
    let mut m1 =
        r.pc.sync_manifest_out(&r.pc_dev.device_id, &r.phone_dev.device_id);
    let newer = SyncEvent::sign(
        &r.account,
        SYNC_KIND_CONVERSATION,
        "conv-1",
        5,
        &r.pc_dev.device_id,
        1,
        &serde_json::json!({ "title": "novo" }),
    )
    .unwrap();
    let older = SyncEvent::sign(
        &r.account,
        SYNC_KIND_CONVERSATION,
        "conv-1",
        2,
        &r.pc_dev.device_id,
        2,
        &serde_json::json!({ "title": "velho" }),
    )
    .unwrap();
    m1.events = vec![newer, older];
    let report = r.phone.sync_apply_manifest(&pc_pub, &m1).unwrap();
    assert_eq!(report.accepted, 1, "mais novo entra");
    assert_eq!(report.conflicts, 1, "mais velho não sobrescreve");
    let stored = r
        .phone
        .kv_get(&entity_key(SYNC_KIND_CONVERSATION, "conv-1"))
        .unwrap();
    assert!(
        stored.contains("novo"),
        "estado local fica na versão mais nova"
    );
}

fn entity_key(kind: &str, entity_id: &str) -> String {
    format!("devices.sync.ent.{kind}.{entity_id}")
}

// ---- Fan-out: o dispositivo que recebe repassa a TODOS da conta ----

struct Rig3 {
    account: Keypair,
    a: Store,
    b: Store,
    c: Store,
    a_dev: device_registry::DeviceInfo,
    b_dev: device_registry::DeviceInfo,
    c_dev: device_registry::DeviceInfo,
    conv_id: String,
}

/// Três dispositivos da MESMA conta, cada um com o registro completo (o
/// registro viaja com o cofre na migração) e a mesma DM com uma pessoa.
fn rig3() -> Rig3 {
    let account = Keypair::generate();
    let peer = Keypair::generate();
    let mut stores = vec![store(), store(), store()];
    let keys: Vec<String> = (0..3).map(|_| device_key()).collect();
    for s in stores.iter() {
        for (i, name) in ["A", "B", "C"].iter().enumerate() {
            s.device_register(&account.fingerprint(), name, keys[i].as_str())
                .unwrap();
        }
        s.ensure_dm_conversation(&account.fingerprint(), &peer.fingerprint(), "dm")
            .unwrap();
    }
    let find = |s: &Store, pubkey: &str| {
        s.device_list()
            .into_iter()
            .find(|d| d.device_pubkey_hex == pubkey)
            .unwrap()
    };
    let a_dev = find(&stores[0], &keys[0]);
    let b_dev = find(&stores[0], &keys[1]);
    let c_dev = find(&stores[0], &keys[2]);
    let conv_id = Store::dm_conversation_id(&account.fingerprint(), &peer.fingerprint());
    Rig3 {
        account,
        a: stores.remove(0),
        b: stores.remove(0),
        c: stores.remove(0),
        a_dev,
        b_dev,
        c_dev,
        conv_id,
    }
}

#[test]
fn fanout_receiver_relays_to_all_account_devices() {
    let r = rig3();
    let pub_hex = r.account.public_hex();

    // 1) A recebe a mensagem do peer e persiste.
    let env = MessageEnvelope::new(&r.account, &r.conv_id, "chegou pelo A");
    r.a.insert_message(&env, "out", "sent").unwrap();
    r.a.sync_event_record(
        &r.account,
        SYNC_KIND_MESSAGE,
        &env.id,
        env.ts,
        &r.a_dev.device_id,
        &env,
    )
    .unwrap();

    // 2) A repassa para TODOS os dispositivos autorizados (B e C).
    let fan = r.a.sync_fanout_manifests(&r.a_dev.device_id);
    assert_eq!(fan.len(), 2, "fan-out alcança B e C");
    let to_b = fan
        .iter()
        .find(|(d, _)| d == &r.b_dev.device_id)
        .unwrap()
        .1
        .clone();
    let to_c = fan
        .iter()
        .find(|(d, _)| d == &r.c_dev.device_id)
        .unwrap()
        .1
        .clone();

    // 3) C aplica direto do A; B estava offline.
    let rep_c = r.c.sync_apply_manifest(&pub_hex, &to_c).unwrap();
    assert_eq!(rep_c.accepted, 1);
    assert_eq!(r.c.list_messages(&r.conv_id, 10).unwrap().len(), 1);

    // 4) B volta e aplica com cursor próprio: recebe o evento de A.
    let rep_b = r.b.sync_apply_manifest(&pub_hex, &to_b).unwrap();
    assert_eq!(rep_b.accepted, 1);
    assert_eq!(r.b.list_messages(&r.conv_id, 10).unwrap().len(), 1);

    // 5) B é relay do que recebeu de A: repassa para A e C.
    let fan_b = r.b.sync_fanout_manifests(&r.b_dev.device_id);
    assert_eq!(fan_b.len(), 2);
    let b_to_c = fan_b
        .iter()
        .find(|(d, _)| d == &r.c_dev.device_id)
        .unwrap()
        .1
        .clone();
    let rep_c2 = r.c.sync_apply_manifest(&pub_hex, &b_to_c).unwrap();
    assert_eq!(rep_c2.accepted, 0, "C já tinha via A");
    assert_eq!(
        rep_c2.duplicates, 1,
        "mesma mensagem não duplica por outro caminho"
    );
    assert_eq!(r.c.list_messages(&r.conv_id, 10).unwrap().len(), 1);
}

#[test]
fn fanout_offline_device_catches_up_by_cursor() {
    let r = rig3();
    let pub_hex = r.account.public_hex();
    let env1 = MessageEnvelope::new(&r.account, &r.conv_id, "primeira");
    r.a.insert_message(&env1, "out", "sent").unwrap();
    r.a.sync_event_record(
        &r.account,
        SYNC_KIND_MESSAGE,
        &env1.id,
        env1.ts,
        &r.a_dev.device_id,
        &env1,
    )
    .unwrap();
    let fan1 = r.a.sync_fanout_manifests(&r.a_dev.device_id);
    let to_b1 = fan1
        .iter()
        .find(|(d, _)| d == &r.b_dev.device_id)
        .unwrap()
        .1
        .clone();
    let rep = r.b.sync_apply_manifest(&pub_hex, &to_b1).unwrap();
    assert_eq!(rep.accepted, 1);
    r.a.sync_state_after_ack(&r.b_dev.device_id, to_b1.cursor)
        .unwrap();

    // B sai; A acumula duas mensagens novas.
    for body in ["segunda", "terceira"] {
        let env = MessageEnvelope::new(&r.account, &r.conv_id, body);
        r.a.insert_message(&env, "out", "sent").unwrap();
        r.a.sync_event_record(
            &r.account,
            SYNC_KIND_MESSAGE,
            &env.id,
            env.ts,
            &r.a_dev.device_id,
            &env,
        )
        .unwrap();
    }
    // B reconecta: o fan-out do A retoma do cursor de B.
    let fan2 = r.a.sync_fanout_manifests(&r.a_dev.device_id);
    let to_b2 = fan2
        .iter()
        .find(|(d, _)| d == &r.b_dev.device_id)
        .unwrap()
        .1
        .clone();
    let rep2 = r.b.sync_apply_manifest(&pub_hex, &to_b2).unwrap();
    assert_eq!(
        rep2.accepted, 2,
        "as duas mensagens do período offline chegam"
    );
    assert_eq!(r.b.list_messages(&r.conv_id, 10).unwrap().len(), 3);
}

#[test]
fn fanout_skips_revoked_device() {
    let r = rig3();
    r.a.device_revoke(&r.c_dev.device_id, "roubado").unwrap();
    // Registro do A tem C revogado; B e C ainda não sabem (sync pending).
    let fan = r.a.sync_fanout_manifests(&r.a_dev.device_id);
    assert_eq!(fan.len(), 1, "revogado não recebe fan-out");
    assert_eq!(fan[0].0, r.b_dev.device_id);
}

// ---- Upstream coalescido: o peer original é consultado UMA vez ----

/// Replica todos os eventos pendentes de `from` para `to` (via fan-out do
/// log): é assim que o ledger de upstream chega nos outros dispositivos.
fn replicate(from: &Store, from_dev: &str, to: &Store, to_dev: &str, pub_hex: &str) -> usize {
    let manifest = from.sync_manifest_out(from_dev, to_dev);
    let n = manifest.events.len();
    let report = to.sync_apply_manifest(pub_hex, &manifest).unwrap();
    assert_eq!(report.rejected, 0, "replicação limpa: {:?}", report.errors);
    n
}

#[test]
fn single_upstream_per_content_with_seed_failover() {
    use device_registry::{UpstreamDecision, UPSTREAM_STATE_RELAYING};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let r = rig3();
    let pub_hex = r.account.public_hex();
    let peer_requests = Arc::new(AtomicUsize::new(0));
    let content_hash = blake3_str("conteudo-da-mensagem");

    // O peer manda o conteúdo para A: A vira seed e pede UMA vez.
    let ask = |s: &Store,
               kp: &Keypair,
               dev: &str,
               have: bool,
               counter: &AtomicUsize|
     -> UpstreamDecision {
        let d = s
            .sync_upstream_claim(kp, SYNC_KIND_MESSAGE, "msg-1", &content_hash, dev, have)
            .unwrap();
        if d == UpstreamDecision::BecomeSeed {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        d
    };
    let d = ask(&r.a, &r.account, &r.a_dev.device_id, false, &peer_requests);
    assert_eq!(d, UpstreamDecision::BecomeSeed);
    assert_eq!(
        peer_requests.load(Ordering::SeqCst),
        1,
        "peer recebe UM pedido"
    );
    r.a.sync_upstream_mark_completed(
        &r.account,
        SYNC_KIND_MESSAGE,
        "msg-1",
        &content_hash,
        &r.a_dev.device_id,
    )
    .unwrap();
    assert_eq!(
        r.a.sync_upstream_get(SYNC_KIND_MESSAGE, "msg-1")
            .unwrap()
            .state,
        UPSTREAM_STATE_RELAYING
    );

    // O ledger de A se replica para B e C pelo canal da conta.
    assert!(replicate(&r.a, &r.a_dev.device_id, &r.b, &r.b_dev.device_id, &pub_hex) >= 1);
    assert!(replicate(&r.a, &r.a_dev.device_id, &r.c, &r.c_dev.device_id, &pub_hex) >= 1);

    // B e C não pedem ao peer: recebem de A.
    assert_eq!(
        ask(&r.b, &r.account, &r.b_dev.device_id, false, &peer_requests),
        UpstreamDecision::UseSeed {
            seed_device_id: r.a_dev.device_id.clone()
        }
    );
    assert_eq!(
        ask(&r.c, &r.account, &r.c_dev.device_id, false, &peer_requests),
        UpstreamDecision::UseSeed {
            seed_device_id: r.a_dev.device_id.clone()
        }
    );
    assert_eq!(
        peer_requests.load(Ordering::SeqCst),
        1,
        "peer NÃO é consultado de novo"
    );

    // A confirma o repasse e marca sincronizado (evento replica junto).
    r.a.sync_upstream_mark_synced(&r.account, SYNC_KIND_MESSAGE, "msg-1", &r.a_dev.device_id)
        .unwrap();
    assert_eq!(
        r.a.sync_upstream_get(SYNC_KIND_MESSAGE, "msg-1")
            .unwrap()
            .state,
        "sincronizado"
    );

    // A cai. Depois do TTL, B — que tem a cópia verificada — assume a fonte.
    r.a.sync_upstream_mark_source_offline(
        &r.account,
        SYNC_KIND_MESSAGE,
        "msg-1",
        &r.a_dev.device_id,
    )
    .unwrap();
    // Replicar a queda e envelhecer (TTL do seed expirado) em B e C.
    replicate(&r.a, &r.a_dev.device_id, &r.b, &r.b_dev.device_id, &pub_hex);
    replicate(&r.a, &r.a_dev.device_id, &r.c, &r.c_dev.device_id, &pub_hex);
    for s in [&r.b, &r.c] {
        let mut stale = s.sync_upstream_get(SYNC_KIND_MESSAGE, "msg-1").unwrap();
        stale.state = "seed_offline".into();
        stale.updated_at -= device_registry::SEED_FAILOVER_TTL_MS * 2;
        s.kv_set(
            &Store::upstream_key(SYNC_KIND_MESSAGE, "msg-1"),
            &serde_json::to_string(&stale).unwrap(),
        )
        .unwrap();
    }
    // B assume como fonte: a cópia local verificada evita voltar ao peer.
    let d = ask(&r.b, &r.account, &r.b_dev.device_id, true, &peer_requests);
    assert_eq!(d, UpstreamDecision::TakeOverAsSource);
    assert_eq!(
        peer_requests.load(Ordering::SeqCst),
        1,
        "failover não fala com o peer"
    );
    // O novo seed se replica para C; C recebe DE B, não do peer.
    replicate(&r.b, &r.b_dev.device_id, &r.c, &r.c_dev.device_id, &pub_hex);
    let d = ask(&r.c, &r.account, &r.c_dev.device_id, false, &peer_requests);
    assert_eq!(
        d,
        UpstreamDecision::UseSeed {
            seed_device_id: r.b_dev.device_id.clone()
        }
    );
    assert_eq!(
        peer_requests.load(Ordering::SeqCst),
        1,
        "peer continua em UM pedido"
    );
}

#[test]
fn upstream_blocks_are_coalesced_per_block() {
    use device_registry::UpstreamDecision;
    let r = rig3();
    let pub_hex = r.account.public_hex();
    let file_hash = blake3_str("arquivo-grande");
    for block in 0..2 {
        let entity = format!("{file_hash}#block={block}");
        let d =
            r.a.sync_upstream_claim(
                &r.account,
                "content",
                &entity,
                &file_hash,
                &r.a_dev.device_id,
                false,
            )
            .unwrap();
        assert_eq!(d, UpstreamDecision::BecomeSeed);
        // Replica o ledger do A para B e C: um upstream por bloco.
        replicate(&r.a, &r.a_dev.device_id, &r.b, &r.b_dev.device_id, &pub_hex);
        replicate(&r.a, &r.a_dev.device_id, &r.c, &r.c_dev.device_id, &pub_hex);
        for s in [&r.b, &r.c] {
            let d = s
                .sync_upstream_claim(
                    &r.account,
                    "content",
                    &entity,
                    &file_hash,
                    &r.b_dev.device_id,
                    false,
                )
                .unwrap();
            assert!(matches!(d, UpstreamDecision::UseSeed { .. }));
        }
    }
}

#[test]
fn upstream_rejects_hash_mismatch() {
    let r = rig3();
    let pub_hex = r.account.public_hex();
    r.a.sync_upstream_claim(
        &r.account,
        SYNC_KIND_MESSAGE,
        "msg-2",
        "hash-a",
        &r.a_dev.device_id,
        false,
    )
    .unwrap();
    replicate(&r.a, &r.a_dev.device_id, &r.b, &r.b_dev.device_id, &pub_hex);
    assert!(r
        .b
        .sync_upstream_claim(
            &r.account,
            SYNC_KIND_MESSAGE,
            "msg-2",
            "hash-b",
            &r.b_dev.device_id,
            false
        )
        .is_err());
}

fn blake3_str(s: &str) -> String {
    // Hash opaco para o API: 64 caracteres hexadecimais estáveis.
    format!("{s:064}")
}
