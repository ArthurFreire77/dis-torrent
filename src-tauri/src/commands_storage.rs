// Comandos Tauri: Storage Guard (contribuição, quotas, réplicas, integridade).
// Irmão de lib.rs; o `mod` e o generate_handler! continuam lá.

use super::*;
use base64::Engine as _;

const REPLICA_JSON_MAX: usize = 64 * 1024 * 1024;

fn replica_content_id(raw: &str) -> Result<String, String> {
    let id = raw.trim();
    if id.is_empty() || id.len() > 128 || id.chars().any(|c| c.is_control()) {
        return Err(err("content_id inválido para réplica cifrada"));
    }
    Ok(id.to_string())
}

#[derive(serde::Serialize)]
pub(crate) struct StorageContributionView {
    pub configured: bool,
    pub gb: f64,
    pub bytes: i64,
    pub min_gb: f64,
    pub max_gb: f64,
}

fn contribution_view(
    c: distorrent_core::storage::storage_guard::StorageContribution,
) -> StorageContributionView {
    StorageContributionView {
        configured: c.configured,
        gb: c.gb,
        bytes: c.bytes,
        min_gb: c.min_bytes as f64 / (1 << 30) as f64,
        max_gb: c.max_bytes as f64 / (1 << 30) as f64,
    }
}

#[tauri::command]
pub(crate) fn storage_contribution_get(
    state: State<AppState>,
) -> Result<StorageContributionView, String> {
    Ok(contribution_view(
        open_store(&state)?.storage_contribution(),
    ))
}

#[tauri::command]
pub(crate) fn storage_contribution_set(
    state: State<AppState>,
    gb: f64,
) -> Result<StorageContributionView, String> {
    if !gb.is_finite() {
        return Err(err("contribuição inválida: valor não é um número finito"));
    }
    let store = open_store(&state)?;
    store.storage_contribution_set_gb(gb).map_err(err)?;
    Ok(contribution_view(store.storage_contribution()))
}

/// Valor em texto vindo de campo livre (onboarding): valida e persiste.
#[tauri::command]
pub(crate) fn storage_contribution_set_text(
    state: State<AppState>,
    texto: String,
) -> Result<StorageContributionView, String> {
    let store = open_store(&state)?;
    store.storage_contribution_set_text(&texto).map_err(err)?;
    Ok(contribution_view(store.storage_contribution()))
}

#[tauri::command]
pub(crate) fn storage_guard_status(state: State<AppState>) -> Result<serde_json::Value, String> {
    let store = open_store(&state)?;
    let local_fp = store
        .load_identity()
        .map(|i| i.fingerprint)
        .unwrap_or_default();
    let view = store.storage_guard_view(&local_fp).map_err(err)?;
    serde_json::to_value(view).map_err(|e| err(e))
}

#[tauri::command]
pub(crate) fn storage_replica_report(state: State<AppState>) -> Result<serde_json::Value, String> {
    let store = open_store(&state)?;
    let report = serde_json::json!({
        "escassos": store.replica_scarce_contents(2, 100).map_err(err)?,
        "distribuicao": store.replica_distribution(500).map_err(err)?,
        "cifradas": store.replica_store_stats().map_err(err)?,
    });
    Ok(report)
}

#[tauri::command]
pub(crate) fn storage_replica_store_list(
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let lista = open_store(&state)?.replica_store_list().map_err(err)?;
    serde_json::to_value(lista).map_err(err)
}

#[tauri::command]
pub(crate) fn storage_replica_store_stats(
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let stats = open_store(&state)?.replica_store_stats().map_err(err)?;
    serde_json::to_value(stats).map_err(err)
}

/// Abre uma réplica cifrada deste perfil e devolve o conteúdo em base64.
/// O hash blake3 é conferido no core antes de qualquer byte sair daqui.
#[tauri::command]
pub(crate) fn storage_replica_store_open(
    content_id: String,
    state: State<AppState>,
) -> Result<String, String> {
    let id = replica_content_id(&content_id)?;
    let bytes = open_store(&state)?.replica_store_open(&id).map_err(err)?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

#[tauri::command]
pub(crate) fn storage_replica_store_remove(
    content_id: String,
    state: State<AppState>,
) -> Result<bool, String> {
    let id = replica_content_id(&content_id)?;
    open_store(&state)?.replica_store_remove(&id).map_err(err)
}

/// Host aceitando uma réplica de outra conta: valida a forma e a quota, grava
/// ciphertext, mas não consegue abrir o conteúdo (sem o segredo do dono).
#[tauri::command]
pub(crate) fn storage_replica_store_put_sealed(
    content_id: String,
    envelope_json: String,
    wrapped_json: String,
    size: i64,
    plaintext_hash: String,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let id = replica_content_id(&content_id)?;
    if envelope_json.len() > REPLICA_JSON_MAX || wrapped_json.len() > REPLICA_JSON_MAX {
        return Err(err("envelope de réplica grande demais"));
    }
    let envelope: distorrent_core::storage::replica_crypto::ReplicaEnvelope =
        serde_json::from_str(&envelope_json)
            .map_err(|e| err(format!("envelope de réplica inválido: {e}")))?;
    let wrapped: distorrent_core::storage::replica_crypto::WrappedReplicaKey =
        serde_json::from_str(&wrapped_json)
            .map_err(|e| err(format!("chave embrulhada inválida: {e}")))?;
    if envelope.content_id != id || wrapped.content_id != id {
        return Err(err("réplica enviada para outro content_id"));
    }
    let meta = open_store(&state)?
        .replica_store_put_sealed(&envelope, &wrapped, size, &plaintext_hash)
        .map_err(err)?;
    serde_json::to_value(meta).map_err(err)
}

/// Consentimento persistido para hospedar réplicas cifradas de outros perfis.
#[tauri::command]
pub(crate) fn storage_replica_transfer_accept_get(state: State<AppState>) -> Result<bool, String> {
    Ok(open_store(&state)?.replica_transfer_accept_enabled())
}

#[tauri::command]
pub(crate) fn storage_replica_transfer_accept_set(
    enabled: bool,
    state: State<AppState>,
) -> Result<bool, String> {
    let store = open_store(&state)?;
    store.replica_transfer_accept_set(enabled).map_err(err)?;
    Ok(store.replica_transfer_accept_enabled())
}

/// Envia uma réplica cifrada para um amigo aceito. O host recebe só
/// ciphertext; a gravação é confirmada por evento/ack, não por presunção.
#[tauri::command]
pub(crate) fn storage_replica_transfer_send(
    peer_fp: String,
    content_id: String,
    state: State<AppState>,
) -> Result<String, String> {
    let peer = peer_fp.trim();
    if peer.is_empty() || peer.len() > 128 || peer.chars().any(|c| c.is_control()) {
        return Err(err("peer_fp inválido para transferência de réplica"));
    }
    let id = replica_content_id(&content_id)?;
    engine(&state)?
        .replica_transfer_send(peer, &id)
        .map_err(err)
}

#[tauri::command]
pub(crate) fn storage_integrity_failures(
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let falhas = open_store(&state)?
        .integrity_failures(None, 200)
        .map_err(err)?;
    serde_json::to_value(falhas).map_err(|e| err(e))
}

/// Guardian no fluxo real de download: um bloco recusado pelo hash é isolado,
/// o evento fica registrado e a UI recebe uma réplica substituta, se houver.
#[tauri::command]
pub(crate) fn storage_integrity_report(
    content_id: String,
    peer_fp: String,
    kind: String,
    detail: String,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let content_id = content_id.trim();
    let peer_fp = peer_fp.trim();
    if content_id.is_empty() || content_id.len() > 128 {
        return Err(err("content_id inválido para o Guardian"));
    }
    if peer_fp.is_empty() || peer_fp.len() > 128 {
        return Err(err("peer_fp inválido para o Guardian"));
    }
    let kind = match kind.trim() {
        "blob_hash" | "chunk_hash" | "transfer" | "restore" => kind.trim(),
        _ => "chunk_hash",
    };
    let store = open_store(&state)?;
    store
        .integrity_record_failure(content_id, peer_fp, kind, &detail)
        .map_err(err)?;
    store
        .replica_mark_corrupted(content_id, peer_fp)
        .map_err(err)?;
    let replacement = store
        .integrity_select_replica(content_id, peer_fp)
        .map_err(err)?;
    Ok(serde_json::json!({
        "content_id": content_id,
        "peer_fp": peer_fp,
        "replacement_peer": replacement,
    }))
}

/// Registro de réplica verificada após o hash do arquivo inteiro conferir.
/// Alimenta o IMR e a Replica Intelligence com observação real, não nominal.
#[tauri::command]
pub(crate) fn storage_replica_verified(
    content_id: String,
    peer_fp: String,
    state: State<AppState>,
) -> Result<(), String> {
    let content_id = content_id.trim();
    let peer_fp = peer_fp.trim();
    if content_id.is_empty() || content_id.len() > 128 {
        return Err(err("content_id inválido para réplica"));
    }
    if peer_fp.is_empty() || peer_fp.len() > 128 {
        return Err(err("peer_fp inválido para réplica"));
    }
    open_store(&state)?
        .replica_record(
            content_id,
            peer_fp,
            distorrent_core::identity::now_ms(),
            true,
        )
        .map_err(err)
}
