// Comandos Tauri: Storage Guard (contribuição, quotas, réplicas, integridade).
// Irmão de lib.rs; o `mod` e o generate_handler! continuam lá.

use super::*;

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
    });
    Ok(report)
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
