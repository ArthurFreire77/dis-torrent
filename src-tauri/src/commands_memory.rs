// Comandos Tauri: memória de comunidade (DI Parte 13).
// Irmão de lib.rs; o generate_handler! continua lá.
// Os tipos do core vivem em módulo privado, então a fronteira devolve Value.

use super::*;

#[tauri::command]
pub(crate) fn community_memory_save(
    community_id: String,
    item_id: Option<String>,
    title: String,
    body: String,
    category: String,
    links: Option<Vec<String>>,
    is_public: Option<bool>,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let eng = engine(&state)?;
    let fp = identity_fp(&state);
    let item = eng
        .memory_item_save(
            community_id.trim(),
            &fp,
            item_id.as_deref().unwrap_or_default().trim(),
            &title,
            &body,
            &category,
            links.as_deref().unwrap_or(&[]),
            is_public.unwrap_or(true),
        )
        .map_err(err)?;
    serde_json::to_value(item).map_err(err)
}

#[tauri::command]
pub(crate) fn community_memory_delete(
    community_id: String,
    item_id: String,
    state: State<AppState>,
) -> Result<(), String> {
    let eng = engine(&state)?;
    let fp = identity_fp(&state);
    eng.memory_item_delete(community_id.trim(), &fp, item_id.trim())
        .map_err(err)
}

#[tauri::command]
pub(crate) fn community_memory_list(
    community_id: String,
    q: Option<String>,
    category: Option<String>,
    cursor_ts: Option<i64>,
    cursor_id: Option<String>,
    limit: Option<usize>,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let eng = engine(&state)?;
    let fp = identity_fp(&state);
    let page = eng
        .memory_list(
            community_id.trim(),
            &fp,
            q.as_deref().unwrap_or_default(),
            category.as_deref().unwrap_or_default(),
            cursor_ts,
            cursor_id.as_deref().unwrap_or_default(),
            limit.unwrap_or(50),
        )
        .map_err(err)?;
    serde_json::to_value(page).map_err(err)
}

#[tauri::command]
pub(crate) fn community_memory_get(
    community_id: String,
    item_id: String,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let eng = engine(&state)?;
    let fp = identity_fp(&state);
    let item = eng
        .memory_get(community_id.trim(), &fp, item_id.trim())
        .map_err(err)?;
    serde_json::to_value(item).map_err(err)
}

#[tauri::command]
pub(crate) fn community_memory_history(
    community_id: String,
    item_id: String,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let eng = engine(&state)?;
    let fp = identity_fp(&state);
    let hist = eng
        .memory_history(community_id.trim(), &fp, item_id.trim())
        .map_err(err)?;
    serde_json::to_value(hist).map_err(err)
}

#[tauri::command]
pub(crate) fn community_memory_categories(
    community_id: String,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let eng = engine(&state)?;
    let fp = identity_fp(&state);
    let cats = eng
        .memory_categories(community_id.trim(), &fp)
        .map_err(err)?;
    serde_json::to_value(cats).map_err(err)
}
