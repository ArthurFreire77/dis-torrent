// Comandos Tauri: migração de identidade por pareamento na LAN.
// Irmão de lib.rs; o generate_handler! continua lá.
// commands_devices fica aqui dentro para não mexer em lib.rs sem autorização.

#[path = "commands_devices.rs"]
pub mod commands_devices;

use super::*;

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, OnceLock};

use distorrent_core::identity::now_ms;
use distorrent_core::migration::{
    self, MigrationPayload, MigrationPreview, PairingCode, SESSION_TIMEOUT,
};
use distorrent_core::DistorrentError;
use serde::Serialize;
use tokio::sync::oneshot;

#[derive(Debug, Serialize)]
pub(crate) struct MigrationHostStart {
    code: String,
    expires_ms: i64,
    host_id: String,
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum MigrationHostStatus {
    Waiting,
    Preview {
        nickname: String,
        fingerprint: String,
    },
    Imported {
        identity: Identity,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct MigrationSendResult {
    fingerprint: String,
}

enum HostPhase {
    Waiting,
    Preview(MigrationPayload),
    Imported(Identity),
    Error(String),
}

struct HostEntry {
    cancel: Option<oneshot::Sender<()>>,
    phase: Arc<Mutex<HostPhase>>,
    expires_ms: i64,
}

fn hosts() -> &'static Mutex<HashMap<String, HostEntry>> {
    static HOSTS: OnceLock<Mutex<HashMap<String, HostEntry>>> = OnceLock::new();
    HOSTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_hosts() -> std::sync::MutexGuard<'static, HashMap<String, HostEntry>> {
    hosts().lock().unwrap_or_else(|e| e.into_inner())
}

fn phase_of(entry: &HostEntry) -> std::sync::MutexGuard<'_, HostPhase> {
    entry.phase.lock().unwrap_or_else(|e| e.into_inner())
}

/// Mensagens curtas e sem chave/segredo: nada de `Debug` de erro no fio.
fn migration_msg(e: DistorrentError) -> String {
    match e {
        DistorrentError::Protocol(m) | DistorrentError::Crypto(m) => m,
        DistorrentError::Io(_) => "falha de rede durante a migração".into(),
        _ => "falha na migração de identidade".into(),
    }
}

#[tauri::command]
pub(crate) async fn migration_host_start(
    state: State<'_, AppState>,
) -> Result<MigrationHostStart, String> {
    {
        let store = open_store(&state)?;
        if store.load_identity().is_some() {
            return Err(
                "este aparelho já tem uma identidade — a migração é para um aparelho novo".into(),
            );
        }
    }
    let advertised = migration::best_local_ipv4().ok_or(
        "sem endereço IPv4 na rede local — conecte os dois aparelhos no mesmo Wi-Fi ou cabo",
    )?;
    let setup = migration::host_setup(Ipv4Addr::UNSPECIFIED, advertised)
        .await
        .map_err(migration_msg)?;
    let code = setup.code.encode();
    let expires_ms = setup.code.exp_ms();
    let host_id = migration::random_host_id();
    let phase = Arc::new(Mutex::new(HostPhase::Waiting));
    let (cancel_tx, cancel_rx) = oneshot::channel();
    {
        let mut map = lock_hosts();
        for (_, mut old) in map.drain() {
            if let Some(tx) = old.cancel.take() {
                let _ = tx.send(());
            }
        }
        map.insert(
            host_id.clone(),
            HostEntry {
                cancel: Some(cancel_tx),
                phase: phase.clone(),
                expires_ms,
            },
        );
    }
    let task_host_id = host_id.clone();
    tauri::async_runtime::spawn(async move {
        let result = tokio::select! {
            r = setup.accept_once(SESSION_TIMEOUT) => r,
            _ = cancel_rx => Err(DistorrentError::Protocol("migração cancelada".into())),
        };
        let mut guard = phase.lock().unwrap_or_else(|e| e.into_inner());
        match result {
            Ok(payload) => {
                if !matches!(*guard, HostPhase::Waiting) {
                    return;
                }
                let preview = MigrationPreview::from(&payload);
                tracing::info!(
                    host_id = %task_host_id,
                    nickname = %preview.nickname,
                    "migração: identidade recebida, aguardando confirmação"
                );
                *guard = HostPhase::Preview(payload);
            }
            Err(e) => {
                if let HostPhase::Preview(_) | HostPhase::Imported(_) = *guard {
                    return;
                }
                tracing::warn!(host_id = %task_host_id, "migração: sessão encerrada sem payload");
                *guard = HostPhase::Error(migration_msg(e));
            }
        }
    });
    Ok(MigrationHostStart {
        code,
        expires_ms,
        host_id,
    })
}

#[tauri::command]
pub(crate) fn migration_host_status(host_id: String) -> MigrationHostStatus {
    let map = lock_hosts();
    let Some(entry) = map.get(&host_id) else {
        return MigrationHostStatus::Error {
            message: "migração não encontrada".into(),
        };
    };
    let phase = phase_of(entry);
    match &*phase {
        HostPhase::Waiting if now_ms() > entry.expires_ms => MigrationHostStatus::Error {
            message: "o código de pareamento expirou — gere outro".into(),
        },
        HostPhase::Waiting => MigrationHostStatus::Waiting,
        HostPhase::Preview(payload) => MigrationHostStatus::Preview {
            nickname: payload.identity.nickname.clone(),
            fingerprint: payload.identity.fingerprint.clone(),
        },
        HostPhase::Imported(identity) => MigrationHostStatus::Imported {
            identity: identity.clone(),
        },
        HostPhase::Error(message) => MigrationHostStatus::Error {
            message: message.clone(),
        },
    }
}

#[tauri::command]
pub(crate) fn migration_host_confirm(
    host_id: String,
    state: State<AppState>,
) -> Result<Identity, String> {
    let payload = {
        let map = lock_hosts();
        let Some(entry) = map.get(&host_id) else {
            return Err("migração não encontrada".into());
        };
        let phase = phase_of(entry);
        match &*phase {
            HostPhase::Preview(payload) => payload.clone(),
            HostPhase::Imported(identity) => return Ok(identity.clone()),
            _ => return Err("nenhuma identidade recebida para importar".into()),
        }
    };
    payload.validate().map_err(migration_msg)?;
    let store = open_store(&state)?;
    if store.load_identity().is_some() {
        return Err("este aparelho ganhou uma identidade durante a migração".into());
    }
    store
        .save_identity(&payload.identity, &payload.vault_blob_hex)
        .map_err(err)?;
    store.kv_set("vault.on", "1").map_err(err)?;
    // Entra bloqueado: a senha do cofre é a única forma de destravar a chave.
    *state.unlocked.lock().unwrap_or_else(|e| e.into_inner()) = false;
    if let Some(entry) = lock_hosts().get_mut(&host_id) {
        *phase_of(entry) = HostPhase::Imported(payload.identity.clone());
    }
    tracing::info!(
        fingerprint = %payload.identity.fingerprint,
        "migração: identidade importada e aguardando desbloqueio"
    );
    Ok(payload.identity)
}

#[tauri::command]
pub(crate) fn migration_host_cancel(host_id: String) {
    let mut map = lock_hosts();
    if let Some(entry) = map.get_mut(&host_id) {
        if let Some(tx) = entry.cancel.take() {
            let _ = tx.send(());
        }
        *phase_of(entry) = HostPhase::Error("migração cancelada".into());
    }
}

#[tauri::command]
pub(crate) async fn migration_source_send(
    code: String,
    _host_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<MigrationSendResult, String> {
    let parsed = PairingCode::decode(&code).map_err(migration_msg)?;
    let store = open_store(&state)?;
    let identity = store
        .load_identity()
        .ok_or("não há identidade neste aparelho para enviar")?;
    if store.kv_get("vault.on").as_deref() != Some("1") {
        return Err(
            "defina uma senha do cofre antes de migrar — a chave precisa ir cifrada".into(),
        );
    }
    let vault_blob_hex = store
        .load_secret_hex()
        .filter(|blob| blob.len() >= 88)
        .ok_or("o cofre deste aparelho está vazio — não há chave para migrar")?;
    // Autorização assinada pela identidade: precisa da chave em claro. Sem
    // engine destravado nem keyring, a migração para com pedido honesto.
    let secret_hex = match state
        .engine
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        Some(eng) => eng.secret_hex(),
        None => plaintext_secret(&store)
            .ok_or("app bloqueado — desbloqueie com sua senha antes de autorizar a migração")?,
    };
    let kp = Keypair::from_secret_hex(&secret_hex).map_err(err)?;
    if kp.fingerprint() != identity.fingerprint {
        return Err("a chave destravada não corresponde à identidade deste aparelho".into());
    }
    let payload = MigrationPayload {
        identity,
        vault_blob_hex,
        created_ms: now_ms(),
        auth: None,
    };
    payload.validate().map_err(migration_msg)?;
    let ack = migration::source_send(&parsed, &payload, &kp)
        .await
        .map_err(migration_msg)?;
    tracing::info!(
        fingerprint = %ack.fingerprint,
        "migração: identidade enviada e confirmada pelo aparelho novo"
    );
    Ok(MigrationSendResult {
        fingerprint: ack.fingerprint,
    })
}
