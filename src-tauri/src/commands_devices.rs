// Comandos Tauri: registro, pareamento, revogação e sincronização de
// dispositivos. Filho de commands_migration (via #[path]).

use crate::{err, open_store, AppState};
use distorrent_core::device_registry::{
    AggregatedPresence, DeviceInfo, SignedDeviceRegistry, SyncApplyReport, SyncEvent,
};
use tauri::State;

fn owner_fp(store: &distorrent_core::storage::Store) -> Result<String, String> {
    store
        .load_identity()
        .map(|i| i.fingerprint)
        .ok_or_else(|| "sem identidade neste aparelho".to_string())
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct PairingGrantCreated {
    pub device: DeviceInfo,
    pub code: String,
    pub expires_ms: i64,
}

#[tauri::command]
pub(crate) fn devices_list(state: State<AppState>) -> Result<Vec<DeviceInfo>, String> {
    let store = open_store(&state)?;
    Ok(store.device_list())
}

/// Garante a identidade deste aparelho no registro. A chave é só de
/// instalação (não é a chave da conta) e fica no KV local.
#[tauri::command]
pub(crate) fn device_self_ensure(
    state: State<AppState>,
    name: Option<String>,
) -> Result<DeviceInfo, String> {
    let store = open_store(&state)?;
    let owner = owner_fp(&store)?;
    let secret_hex = match store.kv_get("device.self.secret_hex") {
        Some(s) => s,
        None => {
            let kp = distorrent_core::identity::Keypair::generate();
            let secret = kp.secret_hex();
            store
                .kv_set("device.self.secret_hex", &secret)
                .map_err(err)?;
            secret
        }
    };
    let kp = distorrent_core::identity::Keypair::from_secret_hex(&secret_hex).map_err(err)?;
    let name = name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("este aparelho");
    store
        .device_register(&owner, name, &kp.public_hex())
        .map_err(err)
}

#[tauri::command]
pub(crate) fn device_self_get(state: State<AppState>) -> Result<Option<DeviceInfo>, String> {
    let store = open_store(&state)?;
    let owner = owner_fp(&store)?;
    let Some(secret_hex) = store.kv_get("device.self.secret_hex") else {
        return Ok(None);
    };
    let kp = distorrent_core::identity::Keypair::from_secret_hex(&secret_hex).map_err(err)?;
    let id = distorrent_core::device_registry::device_id_for(&owner, &kp.public_hex());
    Ok(store.device_get(&id))
}

#[tauri::command]
pub(crate) fn device_revoke(
    state: State<AppState>,
    device_id: String,
    reason: Option<String>,
) -> Result<DeviceInfo, String> {
    let store = open_store(&state)?;
    store
        .device_revoke(&device_id, reason.as_deref().unwrap_or(""))
        .map_err(err)
}

#[tauri::command]
pub(crate) fn device_remove(state: State<AppState>, device_id: String) -> Result<(), String> {
    let store = open_store(&state)?;
    store.device_remove(&device_id).map_err(err)
}

#[tauri::command]
pub(crate) fn device_pairing_grant_create(
    state: State<AppState>,
    name: String,
    device_pubkey_hex: String,
) -> Result<PairingGrantCreated, String> {
    let store = open_store(&state)?;
    let owner = owner_fp(&store)?;
    let (device, grant, code) = store
        .device_pairing_grant(&owner, &name, &device_pubkey_hex)
        .map_err(err)?;
    Ok(PairingGrantCreated {
        device,
        code,
        expires_ms: grant.exp_ms,
    })
}

#[tauri::command]
pub(crate) fn device_pairing_consume(
    state: State<AppState>,
    code: String,
) -> Result<DeviceInfo, String> {
    let store = open_store(&state)?;
    store.device_pairing_consume(&code).map_err(err)
}

#[tauri::command]
pub(crate) fn device_session_renew(
    state: State<AppState>,
    device_id: String,
) -> Result<(), String> {
    let store = open_store(&state)?;
    store.device_session_renew(&device_id).map_err(err)
}

#[tauri::command]
pub(crate) fn device_self_presence_update(
    state: State<AppState>,
    device_id: String,
    session_id: String,
    status: String,
) -> Result<(), String> {
    let store = open_store(&state)?;
    let owner = owner_fp(&store)?;
    // A UI não escolhe por qual aparelho fala: a chave de instalação manda.
    let secret_hex = store
        .kv_get("device.self.secret_hex")
        .ok_or_else(|| "aparelho não registrado".to_string())?;
    let device_kp =
        distorrent_core::identity::Keypair::from_secret_hex(&secret_hex).map_err(err)?;
    let expected = distorrent_core::device_registry::device_id_for(&owner, &device_kp.public_hex());
    if expected != device_id {
        return Err("presença só pode ser publicada por este aparelho".into());
    }
    match crate::export_secret(&state, &store)
        .and_then(|hex| distorrent_core::identity::Keypair::from_secret_hex(&hex).map_err(err))
    {
        Ok(kp) => store
            .device_presence_update_and_sync(&kp, &owner, &device_id, &session_id, &status)
            .map_err(err),
        // Sem a chave da conta o heartbeat local continua; só a réplica falha.
        Err(_) => store
            .device_presence_update(&owner, &device_id, &session_id, &status)
            .map_err(err),
    }
}

#[tauri::command]
pub(crate) fn presence_aggregated(
    state: State<AppState>,
    fp: String,
) -> Result<AggregatedPresence, String> {
    let store = open_store(&state)?;
    store.device_presence_aggregate(&fp).map_err(err)
}

#[tauri::command]
pub(crate) fn devices_registry_export_signed(
    state: State<AppState>,
) -> Result<SignedDeviceRegistry, String> {
    let store = open_store(&state)?;
    let secret_hex = crate::export_secret(&state, &store)?;
    let kp = distorrent_core::identity::Keypair::from_secret_hex(&secret_hex).map_err(err)?;
    store.device_registry_sign(&kp).map_err(err)
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct SyncApplyOutcome {
    pub report: SyncApplyReport,
    /// Repasse para os outros dispositivos da conta (fan-out do recebedor).
    pub fanout: Vec<(String, distorrent_core::device_registry::SyncManifest)>,
    pub self_device_id: String,
}

/// Recebe eventos já transportados pela casca (LAN/canal seguro), aplica e
/// devolve o fan-out para a casca transmitir. Toda validação fica no core.
#[tauri::command]
pub(crate) fn devices_sync_apply(
    state: State<AppState>,
    self_device_id: String,
    manifest: distorrent_core::device_registry::SyncManifest,
) -> Result<SyncApplyOutcome, String> {
    let store = open_store(&state)?;
    let identity = store
        .load_identity()
        .ok_or("sem identidade neste aparelho")?;
    let report = store
        .sync_apply_manifest(&identity.pubkey_hex, &manifest)
        .map_err(err)?;
    // O core já guarda os eventos aceitos no log para repasse (relay).
    let fanout = store.sync_fanout_manifests(&self_device_id);
    Ok(SyncApplyOutcome {
        report,
        fanout,
        self_device_id,
    })
}

/// Eventos locais ainda não confirmados por um dispositivo.
#[tauri::command]
pub(crate) fn devices_sync_outbox(
    state: State<AppState>,
    self_device_id: String,
    peer_device_id: String,
) -> Result<distorrent_core::device_registry::SyncManifest, String> {
    let store = open_store(&state)?;
    store
        .sync_state_mark_pending(&peer_device_id)
        .map_err(err)?;
    Ok(store.sync_manifest_out(&self_device_id, &peer_device_id))
}

/// Registro de um evento local (mensagem enviada por este dispositivo).
#[tauri::command]
pub(crate) fn devices_sync_record_message(
    state: State<AppState>,
    self_device_id: String,
    envelope: distorrent_core::protocol::MessageEnvelope,
) -> Result<SyncEvent, String> {
    let store = open_store(&state)?;
    let secret_hex = crate::export_secret(&state, &store)?;
    let kp = distorrent_core::identity::Keypair::from_secret_hex(&secret_hex).map_err(err)?;
    store
        .sync_event_record(
            &kp,
            distorrent_core::device_registry::SYNC_KIND_MESSAGE,
            &envelope.id,
            envelope.ts,
            &self_device_id,
            &envelope,
        )
        .map_err(err)
}
