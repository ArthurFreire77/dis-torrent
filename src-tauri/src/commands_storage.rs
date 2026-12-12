// Comandos Tauri: Storage Guard (contribuição, quotas, réplicas, integridade).
// Irmão de lib.rs; o `mod` e o generate_handler! continuam lá.
//
// REGISTRO PENDENTE em src-tauri/src/lib.rs (feito pelo dono/agente do shell):
//   1. junto aos outros `pub mod commands_*` (linha ~25):
//        pub mod commands_storage;
//   2. dentro do `tauri::generate_handler![...]` (linha ~1322):
//        commands_storage::storage_contribution_get,
//        commands_storage::storage_contribution_set,
//        commands_storage::storage_guard_status,
//        commands_storage::storage_replica_report,
//        commands_storage::storage_integrity_failures,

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
