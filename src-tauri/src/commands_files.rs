// Comandos Tauri: files.
// Irmão de lib.rs; o generate_handler! continua lá.

use super::*;

#[tauri::command]
pub(crate) fn save_public_copy(
    app: AppHandle,
    path: String,
    name: String,
) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<tauri::plugin::PluginHandle<tauri::Wry>>()
            .ok_or_else(|| {
                "o plugin de downloads não está registrado neste aparelho — \
             o arquivo continua na área do app"
                    .to_string()
            })?;
        #[derive(serde::Deserialize)]
        struct Res {
            path: String,
        }
        let r: Res = handle
            .run_mobile_plugin("save", serde_json::json!({ "path": path, "name": name }))
            .map_err(|e| format!("não foi possível gravar em Downloads do celular: {e}"))?;
        if r.path.trim().is_empty() {
            return Err("o Android devolveu caminho vazio ao salvar em Downloads".into());
        }
        Ok(r.path)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (&app, &name);
        Ok(path)
    }
}

#[tauri::command]
pub(crate) fn vault_status(state: State<AppState>) -> Result<VaultStatus, String> {
    let store = open_store(&state)?;
    let stored = store.load_secret_hex().unwrap_or_default();
    let has_vault = store.kv_get("vault.on").as_deref() == Some("1") && stored.len() >= 88;
    let has_identity = store.load_identity().is_some();
    // Sem cofre e sem segredo legível = keyring sumiu (ou nunca houve). A UI
    // precisa saber disso para pedir a senha em vez de oferecer "criar conta".
    let secret_available = has_vault || plaintext_secret(&store).is_some();
    Ok(VaultStatus {
        has_identity,
        has_vault,
        locked: has_identity && !secret_available,
    })
}

#[tauri::command]
pub(crate) fn vault_unlock(
    app: AppHandle,
    password: String,
    state: State<AppState>,
) -> Result<Identity, String> {
    let store = open_store(&state)?;
    let key = auth_key(&store, "unlock");
    auth_guard(&state, &key)?;

    let mut identity = store.load_identity().ok_or("sem identidade")?;
    let Some(stored) = store.load_secret_hex().filter(|s| s.len() >= 88) else {
        return Err(
            "esta conta não tem senha de cofre e o keyring do sistema não respondeu — \
             importe um .stormvault com senha para recuperar"
                .into(),
        );
    };
    let blob = hex::decode(&stored).map_err(|_| "cofre corrompido".to_string())?;

    let secret = match distorrent_core::vault::open_sealed(&blob, &password) {
        Ok(s) => s,
        Err(e) => {
            return Err(auth_fail(&state, &key, &e.to_string()));
        }
    };

    auth_ok(&state, &key);

    if identity.pubkey_hex.is_empty() {
        if let Ok(kp) = Keypair::from_secret_hex(&secret) {
            identity.pubkey_hex = kp.public_hex();
            identity.fingerprint = kp.fingerprint();
            // Metadados apenas: o blob selado já está em `identity.secret`.
            let _ = store.save_identity_meta(&identity);
        }
    }
    *state.unlocked.lock().unwrap_or_else(|e| e.into_inner()) = true;
    boot_engine_with_secret(&app, &state, &store, secret)?;
    Ok(identity)
}

#[tauri::command]
pub(crate) fn vault_change(old: String, new: String, state: State<AppState>) -> Result<(), String> {
    let store = open_store(&state)?;
    let key = auth_key(&store, "change");
    auth_guard(&state, &key)?;

    let stored = store.load_secret_hex().ok_or("sem cofre")?;
    let blob = hex::decode(&stored).map_err(|_| "cofre corrompido".to_string())?;
    let secret = match distorrent_core::vault::open_sealed(&blob, &old) {
        Ok(s) => s,
        Err(e) => return Err(auth_fail(&state, &key, &e.to_string())),
    };
    let newblob = match distorrent_core::vault::seal_secret(&secret, &new) {
        Ok(b) => b,
        Err(e) => return Err(e.to_string()),
    };
    store
        .save_secret_blob(&hex::encode(&newblob))
        .map_err(err)?;
    // Depois que existe senha do cofre, o texto claro da chave no keyring não
    // pode continuar valendo: seria um segundo caminho sem senha para a conta.
    store.kv_set("vault.on", "1").map_err(err)?;
    #[cfg(not(target_os = "android"))]
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        let _ = entry.delete_password();
    }
    auth_ok(&state, &key);
    Ok(())
}

/// Cria a senha do cofre numa conta que ainda usa o keyring. Depois disso o
/// app só abre com essa senha; o texto claro no keyring é apagado.
#[tauri::command]
pub(crate) fn vault_setup(new: String, state: State<AppState>) -> Result<(), String> {
    let store = open_store(&state)?;
    if store.kv_get("vault.on").as_deref() == Some("1") {
        return Err("o cofre já tem senha — use trocar senha".into());
    }
    let key = auth_key(&store, "change");
    auth_guard(&state, &key)?;
    let secret = plaintext_secret(&store).ok_or(
        "segredo da identidade indisponível — importe o .stormvault da conta para criar a senha",
    )?;
    let blob = distorrent_core::vault::seal_secret(&secret, &new).map_err(|e| e.to_string())?;
    store.save_secret_blob(&hex::encode(&blob)).map_err(err)?;
    store.kv_set("vault.on", "1").map_err(err)?;
    #[cfg(not(target_os = "android"))]
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        let _ = entry.delete_password();
    }
    auth_ok(&state, &key);
    Ok(())
}

#[tauri::command]
pub(crate) fn vault_export(state: State<AppState>) -> Result<VaultExport, String> {
    let store = open_store(&state)?;
    let identity = store.load_identity().ok_or("sem identidade")?;
    if store.kv_get("vault.on").as_deref() != Some("1") {
        return Err("sem cofre cifrado — defina uma senha (vault) antes de exportar".into());
    }
    let vault_blob = store.load_secret_hex().ok_or("sem cofre para exportar")?;
    if vault_blob.is_empty() {
        return Err("vault vazio — não há identidade para exportar".into());
    }
    Ok(VaultExport {
        identity,
        vault_blob,
    })
}

#[tauri::command]
pub(crate) fn vault_import(
    identity_json: String,
    vault_blob: String,
    state: State<AppState>,
) -> Result<Identity, String> {
    let store = open_store(&state)?;

    if store.load_identity().is_some() {
        return Err(
            "já existe uma identidade neste device — exporte ou apague antes de importar".into(),
        );
    }

    let identity: Identity =
        serde_json::from_str(&identity_json).map_err(|e| format!("identity inválida: {e}"))?;

    if identity.fingerprint.is_empty() {
        return Err("fingerprint vazio na identidade importada".into());
    }

    if vault_blob.len() < 88 {
        return Err("vault blob inválido (muito curto)".into());
    }
    // A identidade tem de ser coerente com o blob: sem isso um JSON arbitrário
    // vira "conta" na UI até a senha falhar.
    if !distorrent_core::identity::fingerprint_matches(&identity.fingerprint, &identity.pubkey_hex)
    {
        return Err("identity inválida: fingerprint não corresponde à pubkey".into());
    }

    store.save_identity(&identity, &vault_blob).map_err(err)?;
    store.kv_set("vault.on", "1").map_err(err)?;

    Ok(identity)
}

#[tauri::command]
pub(crate) fn accounts_list(state: State<AppState>) -> Result<Vec<SavedAccount>, String> {
    let store = open_store(&state)?;
    let mut out = Vec::new();
    if let Some(id) = store.load_identity() {
        out.push(SavedAccount {
            nickname: id.nickname,
            fingerprint: id.fingerprint,
        });
    }
    if store.kv_get(&format!("imported.0.blob")).is_some() {
        for i in 0..20 {
            if let Some(fp) = store.kv_get(&format!("imported.{i}.fp")) {
                if let Some(nick) = store.kv_get(&format!("imported.{i}.nick")) {
                    if !out.iter().any(|a| a.fingerprint == fp) {
                        out.push(SavedAccount {
                            nickname: nick,
                            fingerprint: fp,
                        });
                    }
                }
            }
        }
    }
    Ok(out)
}

#[tauri::command]
pub(crate) fn account_save_imported(
    identity_json: String,
    vault_blob: String,
    state: State<AppState>,
) -> Result<(), String> {
    let identity: Identity =
        serde_json::from_str(&identity_json).map_err(|e| format!("identity inválida: {e}"))?;
    if identity.fingerprint.is_empty() {
        return Err("fingerprint vazio na identidade importada".into());
    }
    if vault_blob.len() < 88 {
        return Err("vault blob inválido (muito curto)".into());
    }
    if !distorrent_core::identity::fingerprint_matches(&identity.fingerprint, &identity.pubkey_hex)
    {
        return Err("identity inválida: fingerprint não corresponde à pubkey".into());
    }

    let store = open_store(&state)?;
    for i in 0..20 {
        if store.kv_get(&format!("imported.{i}.fp")).is_none() {
            store
                .kv_set(&format!("imported.{i}.nick"), &identity.nickname)
                .map_err(err)?;
            store
                .kv_set(&format!("imported.{i}.fp"), &identity.fingerprint)
                .map_err(err)?;
            store
                .kv_set(&format!("imported.{i}.pubkey"), &identity.pubkey_hex)
                .map_err(err)?;
            store
                .kv_set(&format!("imported.{i}.blob"), &vault_blob)
                .map_err(err)?;
            return Ok(());
        }
    }
    Err("máximo de contas importadas atingido (20)".into())
}

#[tauri::command]
pub(crate) fn account_switch(
    fingerprint: String,
    state: State<AppState>,
) -> Result<Identity, String> {
    let store = open_store(&state)?;

    if let Some(id) = store.load_identity() {
        if id.fingerprint == fingerprint {
            return Ok(id);
        }
    }

    for i in 0..20 {
        if store.kv_get(&format!("imported.{i}.fp")).as_deref() == Some(&fingerprint) {
            let blob = store
                .kv_get(&format!("imported.{i}.blob"))
                .ok_or("vault da conta não encontrado")?;
            let nick = store
                .kv_get(&format!("imported.{i}.nick"))
                .unwrap_or_default();
            let pubkey_hex = store
                .kv_get(&format!("imported.{i}.pubkey"))
                .unwrap_or_default();

            if let Some(current_id) = store.load_identity() {
                if let Some(current_blob) = store.load_secret_hex() {
                    if !current_blob.is_empty() {
                        for j in 0..20 {
                            if store.kv_get(&format!("imported.{j}.fp")).as_deref()
                                != Some(&current_id.fingerprint)
                            {
                                if store.kv_get(&format!("imported.{j}.fp")).is_none() {
                                    store
                                        .kv_set(&format!("imported.{j}.nick"), &current_id.nickname)
                                        .map_err(err)?;
                                    store
                                        .kv_set(
                                            &format!("imported.{j}.fp"),
                                            &current_id.fingerprint,
                                        )
                                        .map_err(err)?;
                                    store
                                        .kv_set(
                                            &format!("imported.{j}.pubkey"),
                                            &current_id.pubkey_hex,
                                        )
                                        .map_err(err)?;
                                    store
                                        .kv_set(&format!("imported.{j}.blob"), &current_blob)
                                        .map_err(err)?;
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            let imported_identity = Identity {
                fingerprint: fingerprint.clone(),
                pubkey_hex: if pubkey_hex.is_empty() {
                    String::new()
                } else {
                    pubkey_hex
                },
                nickname: nick,
                created_at: distorrent_core::identity::now_ms(),
            };
            if !imported_identity.pubkey_hex.is_empty()
                && !distorrent_core::identity::fingerprint_matches(
                    &imported_identity.fingerprint,
                    &imported_identity.pubkey_hex,
                )
            {
                return Err("conta importada corrompida: fingerprint não bate com a pubkey".into());
            }
            // Blob selado no slot ativo; o texto claro anterior (keyring) não
            // pode continuar valendo para OUTRA conta.
            store
                .save_identity(&imported_identity, &blob)
                .map_err(err)?;
            store.kv_set("vault.on", "1").map_err(err)?;
            #[cfg(not(target_os = "android"))]
            if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
                let _ = entry.delete_password();
            }

            {
                let guard = state.engine.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(e) = guard.as_ref() {
                    e.shutdown();
                }
            }
            *state.engine.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *state.unlocked.lock().unwrap_or_else(|e| e.into_inner()) = false;

            return Ok(imported_identity);
        }
    }

    Err("conta não encontrada".into())
}

#[tauri::command]
pub(crate) fn account_remove_imported(
    fingerprint: String,
    state: State<AppState>,
) -> Result<(), String> {
    let store = open_store(&state)?;
    for i in 0..20 {
        if store.kv_get(&format!("imported.{i}.fp")).as_deref() == Some(&fingerprint) {
            store
                .kv_delete(&format!("imported.{i}.nick"))
                .map_err(err)?;
            store.kv_delete(&format!("imported.{i}.fp")).map_err(err)?;
            store
                .kv_delete(&format!("imported.{i}.blob"))
                .map_err(err)?;
            return Ok(());
        }
    }
    Err("conta não encontrada".into())
}

#[tauri::command]
pub(crate) fn file_announce(
    file_id: String,
    name: String,
    size: u64,
    chunks: u32,
    hash: String,
    state: State<AppState>,
    chunk_hashes: Option<Vec<String>>,
    community_id: Option<String>,
) -> Result<(), String> {
    let community = community_id.unwrap_or_default();
    if let Some(hs) = chunk_hashes {
        engine(&state)?
            .file_announce_in_community_with_chunks(
                &file_id, &name, size, chunks, &hash, hs, &community,
            )
            .map_err(err)
    } else {
        engine(&state)?
            .file_announce_in_community(&file_id, &name, size, chunks, &hash, &community)
            .map_err(err)
    }
}

#[tauri::command]
pub(crate) fn file_request_chunk(
    file_id: String,
    index: u32,
    holder_fp: String,
    state: State<AppState>,
) -> Result<(), String> {
    engine(&state)?
        .file_request_chunk(&file_id, index, &holder_fp)
        .map_err(err)
}

#[tauri::command]
pub(crate) fn file_send_chunk(
    target_fp: String,
    file_id: String,
    index: u32,
    data_b64: String,
    state: State<AppState>,
) -> Result<(), String> {
    engine(&state)?
        .file_send_chunk(&target_fp, &file_id, index, &data_b64)
        .map_err(err)
}

/// Registro de metadados de mensagem antiga (DI 7.8) para o plano achar o
/// autor e as réplicas. Não anuncia e não baixa nada.
#[tauri::command]
pub(crate) fn file_recovery_register(
    file_id: String,
    name: String,
    size: u64,
    chunks: u32,
    hash: String,
    owner_fp: String,
    state: State<AppState>,
) -> Result<bool, String> {
    engine(&state)?
        .file_recovery_register(&file_id, &name, size, chunks, &hash, &owner_fp)
        .map_err(err)
}

/// Plano de recuperação (DI 7.8): blocos ausentes do lado local + fontes
/// verificadas online. Não baixa nada sozinho; só declara o que é possível.
#[tauri::command]
pub(crate) fn file_recovery_plan(
    file_id: String,
    missing: Vec<u32>,
    state: State<AppState>,
) -> Result<distorrent_core::recovery::RecoveryPlan, String> {
    engine(&state)?
        .file_recovery_plan(&file_id, &missing)
        .map_err(err)
}

#[tauri::command]
pub(crate) fn file_recovery_request(
    file_id: String,
    holder_fp: String,
    indices: Vec<u32>,
    state: State<AppState>,
) -> Result<usize, String> {
    engine(&state)?
        .file_recovery_request(&file_id, &holder_fp, &indices)
        .map_err(err)
}

const STREAM_EXIF_STRIP_MAX: u64 = 32 * 1024 * 1024;

fn hash_stream_file(path: &std::path::Path) -> Result<String, String> {
    let f = std::fs::File::open(path)
        .map_err(|e| format!("save_file_stream: não consegui reler para conferir o hash: {e}"))?;
    let mut reader = std::io::BufReader::with_capacity(256 * 1024, f);
    let mut hasher = distorrent_core::blake3::Hasher::new();
    hasher
        .update_reader(&mut reader)
        .map_err(|e| format!("save_file_stream: não consegui reler para conferir o hash: {e}"))?;
    Ok(hasher.finalize().to_hex().to_string())
}

/// Ponte do fluxo de download com o Guardian/Replica Intelligence. Só age
/// quando o chamador informa o conteúdo e a origem; nunca inventa uma réplica.
fn guardian_after_stream(
    store: &Store,
    content_id: Option<&str>,
    peer_fp: Option<&str>,
    result: &Result<String, String>,
    flush: bool,
) {
    let (Some(content_id), Some(peer_fp)) = (content_id.map(str::trim), peer_fp.map(str::trim))
    else {
        return;
    };
    if content_id.is_empty() || peer_fp.is_empty() {
        return;
    }
    match result {
        Ok(_) if flush => {
            let _ = store.replica_record(
                content_id,
                peer_fp,
                distorrent_core::identity::now_ms(),
                true,
            );
        }
        Err(e) if e.contains("arquivo corrompido") => {
            let _ = store.integrity_record_failure(
                content_id,
                peer_fp,
                "blob_hash",
                "hash do arquivo não confere após o download",
            );
            let _ = store.replica_mark_corrupted(content_id, peer_fp);
        }
        _ => {}
    }
}

fn strip_stream_exif(path: &std::path::Path) {
    use std::io::Read;

    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if metadata.len() > STREAM_EXIF_STRIP_MAX {
        return;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return;
    };
    let mut head = [0u8; 512];
    let n = f.read(&mut head).unwrap_or(0);
    let sniffed = distorrent_core::media::sniff_mime(&head[..n]);
    let is_image = matches!(
        sniffed,
        distorrent_core::media::SniffedMime::Jpeg
            | distorrent_core::media::SniffedMime::Png
            | distorrent_core::media::SniffedMime::Gif
            | distorrent_core::media::SniffedMime::Webp
    );
    if is_image {
        if let Ok(all) = std::fs::read(path) {
            if let Ok(clean) = distorrent_core::media::strip_metadata(&all) {
                let _ = std::fs::write(path, &clean);
            }
        }
    }
}

fn save_stream_to_dir(
    downloads: &std::path::Path,
    safe: &str,
    job_id: &str,
    bytes: &[u8],
    flush: bool,
    total_bytes: u64,
    expect_blake3: Option<&str>,
    load_safety: impl FnOnce() -> MediaSafetyView,
) -> Result<String, String> {
    use std::fs::{self, OpenOptions};
    use std::io::Write;

    fs::create_dir_all(downloads).map_err(|e| format!("save_file_stream travou em mkdir: {e}"))?;
    let tmp = downloads.join(format!(".{safe}.{job_id}.distorrent-part"));
    let primeiro_lote = fs::metadata(&tmp).map(|m| m.len() == 0).unwrap_or(true);
    let safety = (primeiro_lote || flush).then(load_safety);

    if safety.as_ref().is_some_and(|s| s.block_executables)
        && distorrent_core::media::extension_is_blocked(safe)
    {
        return Err("save_file_stream bloqueou: extensão de executável/script recebida por P2P — risco de malware. Desligue o bloqueio em Configurações → Cofre & Backup → Mídia se tiver certeza.".into());
    }
    if primeiro_lote && safety.as_ref().is_some_and(|s| s.block_executables) && !bytes.is_empty() {
        let sniffed = distorrent_core::media::sniff_mime(bytes);
        if sniffed.is_executable() {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "save_file_stream bloqueou: executável recebido por P2P (tipo real: {}) — risco de malware. Desligue o bloqueio em Configurações → Cofre & Backup → Mídia se você confia na origem.",
                sniffed.as_str()
            ));
        }
    }

    if !bytes.is_empty() {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&tmp)
            .map_err(|e| format!("save_file_stream travou em open {}: {e}", tmp.display()))?;
        f.write_all(bytes)
            .map_err(|e| format!("save_file_stream travou em write: {e}"))?;
        if flush {
            f.sync_all().ok();
        }
    } else if flush {
        if let Ok(f) = OpenOptions::new().write(true).open(&tmp) {
            f.sync_all().ok();
        }
    }

    if total_bytes > 0 {
        if let Ok(m) = fs::metadata(&tmp) {
            if m.len() > total_bytes {
                let _ = fs::remove_file(&tmp);
                return Err(
                    "save_file_stream: o peer enviou mais bytes que o tamanho anunciado".into(),
                );
            }
        }
    }

    if flush {
        if let Some(esperado) = expect_blake3.map(str::trim).filter(|s| !s.is_empty()) {
            let real = hash_stream_file(&tmp)?;
            if !real.eq_ignore_ascii_case(esperado) {
                let _ = fs::remove_file(&tmp);
                return Err(format!(
                    "arquivo corrompido: o hash não bate (esperado {esperado}, recebido {real}). Baixe de novo."
                ));
            }
        }
        if safety.as_ref().is_some_and(|s| s.strip_exif) {
            strip_stream_exif(&tmp);
        }
        let dest = unique_download_path(downloads, safe);
        if let Err(e) = fs::rename(&tmp, &dest) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("save_file_stream travou em rename: {e}"));
        }
        return Ok(dest.to_string_lossy().to_string());
    }

    Ok(tmp.to_string_lossy().to_string())
}

#[tauri::command]
pub(crate) fn save_file_stream(
    app: AppHandle,
    job_id: String,
    name: String,
    data_b64: String,
    flush: bool,
    total_bytes: u64,
    expect_blake3: Option<String>,
    file_id: Option<String>,
    source_fp: Option<String>,
    state: State<AppState>,
) -> Result<String, String> {
    if job_id.is_empty()
        || job_id.len() > 64
        || !job_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("save_file_stream: job_id inválido".into());
    }

    let safe = std::path::Path::new(&name)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "save_file_stream: nome de arquivo inválido".to_string())?
        .to_string();
    if safe.is_empty()
        || safe.starts_with('.')
        || safe.contains('\\')
        || safe.contains('/')
        || safe.contains('\0')
        || safe.len() > 255
    {
        return Err("save_file_stream: nome de arquivo inválido (traversal bloqueado)".into());
    }

    let bytes = decode_b64_batches(&data_b64)
        .map_err(|e| format!("save_file_stream travou em decode base64: {e}"))?;

    if bytes.len() > 32 * 1024 * 1024 {
        return Err("save_file_stream: lote acima de 32 MB".into());
    }
    if total_bytes > MAX_STREAM_FILE_BYTES {
        return Err(format!(
            "arquivo grande demais para salvar (máx {})",
            crate::fmt_mb(MAX_STREAM_FILE_BYTES)
        ));
    }

    // Reutiliza o Store do motor para não rodar migrações em cada lote.
    let engine = state
        .engine
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let downloads = {
        #[cfg(target_os = "android")]
        {
            android_private_download_dir(&app)?
        }
        #[cfg(not(target_os = "android"))]
        {
            if let Some(engine) = engine.as_ref() {
                crate::download_target::target_dir_with_store(&app, engine.store_ref())?
            } else {
                crate::download_target::target_dir(&app, &state)?
            }
        }
    };
    let resultado = save_stream_to_dir(
        &downloads,
        &safe,
        &job_id,
        &bytes,
        flush,
        total_bytes,
        expect_blake3.as_deref(),
        || {
            if let Some(engine) = engine.as_ref() {
                media_safety_read(engine.store_ref())
            } else {
                open_store(&state)
                    .map(|s| media_safety_read(&s))
                    .unwrap_or(MediaSafetyView {
                        strip_exif: true,
                        block_executables: true,
                    })
            }
        },
    );

    let fallback_store = if engine.is_none() {
        open_store(&state).ok()
    } else {
        None
    };
    let guardian_store: Option<&Store> = match engine.as_ref() {
        Some(e) => Some(e.store_ref()),
        None => fallback_store.as_ref(),
    };
    if let Some(store) = guardian_store {
        guardian_after_stream(
            store,
            file_id.as_deref(),
            source_fp.as_deref(),
            &resultado,
            flush,
        );
    }
    resultado
}

#[tauri::command]
pub(crate) async fn stormvault_export(
    app: AppHandle,
    password: String,
    include_secret: Option<bool>,
    max_messages: Option<u64>,
    state: State<'_, AppState>,
) -> Result<StormVaultExportView, String> {
    let store = open_store(&state)?;
    let identity = store
        .load_identity()
        .ok_or("sem identidade para exportar")?;
    let include_secret = include_secret.unwrap_or(true);
    let secret = if include_secret {
        Some(export_secret(&state, &store)?)
    } else {
        None
    };
    let max = max_messages.map(|m| m.min(5_000_000) as usize);
    let data = distorrent_core::stormvault::collect(&store, secret, max).map_err(err)?;
    let sealed = distorrent_core::stormvault::seal_with_password(&data, &password).map_err(err)?;
    let header = distorrent_core::stormvault::read_header(&sealed).map_err(err)?;

    let base = export_base_dir(&app)?;
    std::fs::create_dir_all(&base)
        .map_err(|e| format!("não consegui criar a pasta de export: {e}"))?;
    let fname = format!(
        "distorrent-cofre-{}-{}.stormvault",
        identity.fingerprint,
        distorrent_core::identity::now_ms()
    );
    let path = unique_download_path(&base, &fname);
    let tmp = path.with_extension("stormvault-part");
    if let Err(e) = std::fs::write(&tmp, &sealed) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("falha ao gravar o cofre: {e}"));
    }
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("falha ao gravar o cofre: {e}"));
    }
    distorrent_core::metrics::metrics().vault_op();
    drop(password);
    Ok(StormVaultExportView {
        path: path.to_string_lossy().to_string(),
        bytes: sealed.len() as u64,
        header,
    })
}

#[tauri::command]
pub(crate) async fn stormvault_import(
    content_b64: String,
    password: String,
    state: State<'_, AppState>,
) -> Result<distorrent_core::stormvault::ImportReport, String> {
    use base64::{engine::general_purpose, Engine as _};
    let bytes = general_purpose::STANDARD
        .decode(content_b64.trim())
        .map_err(|e| format!("arquivo inválido (base64): {e}"))?;
    if bytes.len() > 512 * 1024 * 1024 {
        return Err("arquivo grande demais (máx 512MB)".into());
    }
    let store = open_store(&state)?;

    let key = auth_key(&store, "stormvault");
    auth_guard(&state, &key)?;

    if store.load_identity().is_some() {
        engine(&state)?;
    }
    let report = match distorrent_core::stormvault::import_with_password(&store, &bytes, &password)
    {
        Ok(r) => r,
        Err(e) => return Err(auth_fail(&state, &key, &e.to_string())),
    };
    auth_ok(&state, &key);
    distorrent_core::metrics::metrics().vault_op();
    drop(password);
    Ok(report)
}

#[tauri::command]
pub(crate) fn stormvault_backups_list(state: State<AppState>) -> Result<Vec<BackupView>, String> {
    list_backup_files(&state)
}

#[tauri::command]
pub(crate) async fn stormvault_backup_now(
    state: State<'_, AppState>,
) -> Result<BackupView, String> {
    let eng = engine(&state)?;
    let secret = eng.secret_hex();
    let store = open_store(&state)?;
    let data =
        distorrent_core::stormvault::collect(&store, Some(secret.clone()), None).map_err(err)?;
    let key = distorrent_core::stormvault::backup_key_for(&secret);
    let sealed = distorrent_core::stormvault::seal_with_key(&data, &key).map_err(err)?;
    let dir = backups_dir(&state);
    std::fs::create_dir_all(&dir).map_err(|e| format!("pasta de backups: {e}"))?;
    let now = distorrent_core::identity::now_ms();
    let file = distorrent_core::stormvault::backup_file_name(now);
    std::fs::write(dir.join(&file), &sealed).map_err(|e| format!("gravar backup: {e}"))?;
    distorrent_core::metrics::metrics().vault_op();
    prune_backups(&state).map_err(err)?;
    Ok(BackupView {
        file,
        created_ms: now,
        bytes: sealed.len() as u64,
        problem: None,
    })
}

#[tauri::command]
pub(crate) async fn stormvault_backup_restore(
    file: String,
    state: State<'_, AppState>,
) -> Result<distorrent_core::stormvault::ImportReport, String> {
    let safe = std::path::Path::new(&file)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "nome de backup inválido".to_string())?;
    if safe != file.as_str()
        || !safe.starts_with("stormvault-")
        || !safe.ends_with(".stormvault")
        || safe.contains("..")
    {
        return Err("nome de backup inválido".into());
    }
    let bytes = std::fs::read(backups_dir(&state).join(safe))
        .map_err(|_| "backup não encontrado".to_string())?;
    let eng = engine(&state)?;
    let key = distorrent_core::stormvault::backup_key_for(&eng.secret_hex());
    let data = distorrent_core::stormvault::open_with_key(&bytes, &key)
        .map_err(|e| format!("não abriu como backup automático ({e}) — use Importar com senha"))?;
    if data.identity.fingerprint != eng.identity().fingerprint {
        return Err("backup de outra conta — restaure na conta certa".into());
    }
    let store = open_store(&state)?;
    let report = distorrent_core::stormvault::import_merge_only(&store, &data).map_err(err)?;
    distorrent_core::metrics::metrics().vault_op();
    Ok(report)
}

#[tauri::command]
pub(crate) fn stormvault_backup_set_retention(
    days: i64,
    state: State<AppState>,
) -> Result<(), String> {
    if !(1..=3650).contains(&days) {
        return Err("retenção inválida (1 a 3650 dias)".into());
    }
    let store = open_store(&state)?;
    store
        .kv_set("stormvault.backup_retention_days", &days.to_string())
        .map_err(err)?;
    prune_backups(&state).map_err(err)?;
    Ok(())
}

#[tauri::command]
pub(crate) fn stormvault_backup_get_retention(state: State<AppState>) -> Result<i64, String> {
    Ok(backup_retention_days(&open_store(&state)?))
}

#[tauri::command]
pub(crate) fn vault_wipe(
    app: AppHandle,
    confirm: String,
    state: State<AppState>,
) -> Result<WipeReport, String> {
    if confirm != "APAGAR" {
        return Err("confirmação inválida — digite APAGAR".into());
    }
    {
        let mut guard = state.engine.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = guard.as_ref() {
            e.shutdown();
        }
        *guard = None;
    }
    *state.unlocked.lock().unwrap_or_else(|e| e.into_inner()) = false;
    if let Ok(entry) = keyring::Entry::new("distorrent-app", "identity.secret") {
        let _ = entry.delete_password();
    }
    for f in ["distorrent.db", "distorrent.db-wal", "distorrent.db-shm"] {
        let _ = std::fs::remove_file(state.data_dir.join(f));
    }
    let _ = std::fs::remove_dir_all(backups_dir(&state));
    let _ = std::fs::remove_dir_all(state.data_dir.join("cache"));
    let _ = state.cache.clear();
    let mut leftovers = Vec::new();
    if let Ok(base) = export_base_dir(&app) {
        if let Ok(rd) = std::fs::read_dir(&base) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("distorrent-cofre-") && name.ends_with(".stormvault") {
                    leftovers.push(entry.path().to_string_lossy().to_string());
                }
            }
        }
    }
    leftovers.sort();
    let _ = &app;
    tracing::warn!("modo pânico executado: dados locais apagados");
    Ok(WipeReport { leftovers })
}

#[tauri::command]
pub(crate) fn metrics_snapshot() -> serde_json::Value {
    distorrent_core::metrics::metrics().snapshot()
}

#[tauri::command]
pub(crate) fn cache_get(key: String, state: State<AppState>) -> Result<Option<String>, String> {
    use base64::{engine::general_purpose, Engine as _};
    check_cache_key(&key)?;
    match state.cache.get(&key).map_err(err)? {
        Some(bytes) => {
            distorrent_core::metrics::metrics().cache_hit();
            Ok(Some(general_purpose::STANDARD.encode(&bytes)))
        }
        None => {
            distorrent_core::metrics::metrics().cache_miss();
            Ok(None)
        }
    }
}

#[tauri::command]
pub(crate) fn cache_put(
    key: String,
    data_b64: String,
    state: State<AppState>,
) -> Result<(), String> {
    use base64::{engine::general_purpose, Engine as _};
    check_cache_key(&key)?;
    let bytes = general_purpose::STANDARD
        .decode(&data_b64)
        .map_err(|e| format!("cache_put: base64 inválido: {e}"))?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("entrada de cache muito grande (máx 32MB)".into());
    }
    state.cache.put(&key, &bytes).map_err(err)
}

#[tauri::command]
pub(crate) fn cache_delete(key: String, state: State<AppState>) -> Result<(), String> {
    check_cache_key(&key)?;
    state.cache.delete(&key).map_err(err)
}

#[tauri::command]
pub(crate) fn cache_stats(state: State<AppState>) -> Result<CacheStatsView, String> {
    Ok(CacheStatsView {
        cap_mb: state.cache.cap() / (1024 * 1024),
        total_bytes: state.cache.total_bytes(),
        entries: state.cache.entries(),
    })
}

#[tauri::command]
pub(crate) fn cache_set_cap(cap_mb: u64, state: State<AppState>) -> Result<(), String> {
    let cap = cap_mb.clamp(16, 4096);
    let store = open_store(&state)?;
    store
        .kv_set("cache.cap_mb", &cap.to_string())
        .map_err(err)?;
    state.cache.set_cap(cap * 1024 * 1024).map_err(err)
}

#[tauri::command]
pub(crate) fn cache_get_ttl(state: State<AppState>) -> Result<u64, String> {
    Ok(state.cache.ttl_secs())
}

#[tauri::command]
pub(crate) fn cache_set_ttl(days: u64, state: State<AppState>) -> Result<(), String> {
    let days = days.clamp(1, 30);
    let store = open_store(&state)?;
    store
        .kv_set("cache.ttl_days", &days.to_string())
        .map_err(err)?;
    state.cache.set_ttl(days * 24 * 60 * 60).map_err(err)
}

#[tauri::command]
pub(crate) fn media_safety_get(state: State<AppState>) -> Result<MediaSafetyView, String> {
    Ok(media_safety_read(&open_store(&state)?))
}

#[tauri::command]
pub(crate) fn media_safety_set(
    strip_exif: bool,
    block_executables: bool,
    state: State<AppState>,
) -> Result<(), String> {
    let store = open_store(&state)?;
    store
        .kv_set("media.strip_exif", if strip_exif { "1" } else { "0" })
        .map_err(err)?;
    store
        .kv_set(
            "media.block_executables",
            if block_executables { "1" } else { "0" },
        )
        .map_err(err)?;
    Ok(())
}

#[tauri::command]
pub(crate) fn retention_get(state: State<AppState>) -> Result<RetentionSettings, String> {
    Ok(retention_read(&open_store(&state)?))
}

#[tauri::command]
pub(crate) fn retention_set(
    days: u32,
    servers: bool,
    groups: bool,
    dms: bool,
    state: State<AppState>,
) -> Result<RetentionSettings, String> {
    let store = open_store(&state)?;
    let days = if days == 0 { 0 } else { days.clamp(1, 3650) };
    store
        .kv_set("privacy.retention_days", &days.to_string())
        .map_err(err)?;
    store
        .kv_set("privacy.retention_servers", if servers { "1" } else { "0" })
        .map_err(err)?;
    store
        .kv_set("privacy.retention_groups", if groups { "1" } else { "0" })
        .map_err(err)?;
    store
        .kv_set("privacy.retention_dms", if dms { "1" } else { "0" })
        .map_err(err)?;
    retention_apply(&store)?;
    Ok(retention_read(&store))
}

#[tauri::command]
pub(crate) fn retention_run(state: State<AppState>) -> Result<usize, String> {
    retention_apply(&open_store(&state)?)
}

#[tauri::command]
pub(crate) fn retention_server_get(
    state: State<AppState>,
) -> Result<Vec<RetentionServerOverride>, String> {
    Ok(retention_server_overrides(&open_store(&state)?))
}

#[tauri::command]
pub(crate) fn retention_server_set(
    community_id: String,
    days: Option<u32>,
    state: State<AppState>,
) -> Result<Vec<RetentionServerOverride>, String> {
    let store = open_store(&state)?;
    let overrides = retention_server_override_set(&store, &community_id, days)?;
    retention_apply(&store)?;
    Ok(overrides)
}

#[cfg(test)]
mod save_stream_tests {
    use super::{save_stream_to_dir, MediaSafetyView, STREAM_EXIF_STRIP_MAX};
    use std::cell::Cell;
    use std::io::Read;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "distorrent-save-stream-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn policy(strip_exif: bool) -> MediaSafetyView {
        MediaSafetyView {
            strip_exif,
            block_executables: true,
        }
    }

    fn jpeg_with_exif() -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x04, 0x4A, 0x46]);
        jpeg.extend_from_slice(&[0xFF, 0xE1, 0x00, 0x06, b'E', b'x', b'i', 0x00]);
        jpeg.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x04, 0x01, 0x02]);
        jpeg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x04, 0xAA, 0xBB]);
        jpeg.extend_from_slice(&[0x11, 0x22, 0x33, 0xFF, 0xD9]);
        jpeg
    }

    #[test]
    fn lotes_intermediarios_evitam_preferencias_e_flush_inclui_ultimos_bytes() {
        let dir = TempDir::new("lotes");
        let chunks: &[&[u8]] = &[b"primeiro|", b"segundo|", b"terceiro|", b"ultimo"];
        let expected = chunks.concat();
        let expected_hash = distorrent_core::blake3::hash(&expected)
            .to_hex()
            .to_string();
        let preference_reads = Cell::new(0);
        let mut saved = String::new();

        for (index, chunk) in chunks.iter().enumerate() {
            let flush = index + 1 == chunks.len();
            saved = save_stream_to_dir(
                &dir.0,
                "arquivo.txt",
                "job-lotes",
                chunk,
                flush,
                expected.len() as u64,
                flush.then_some(expected_hash.as_str()),
                || {
                    preference_reads.set(preference_reads.get() + 1);
                    policy(false)
                },
            )
            .unwrap();
        }

        assert_eq!(preference_reads.get(), 2);
        assert!(PathBuf::from(&saved).is_absolute());
        assert_eq!(std::fs::read(&saved).unwrap(), expected);
        assert!(!dir
            .0
            .join(".arquivo.txt.job-lotes.distorrent-part")
            .exists());
    }

    #[test]
    fn hash_incorreto_e_excesso_de_bytes_removem_part() {
        let dir = TempDir::new("negativos");
        let wrong_hash = "0".repeat(64);
        let hash_err = save_stream_to_dir(
            &dir.0,
            "corrompido.txt",
            "job-hash",
            b"conteudo",
            true,
            8,
            Some(&wrong_hash),
            || policy(false),
        )
        .unwrap_err();
        assert!(hash_err.contains("hash não bate"));
        assert!(!dir
            .0
            .join(".corrompido.txt.job-hash.distorrent-part")
            .exists());
        assert!(!dir.0.join("corrompido.txt").exists());

        let size_err = save_stream_to_dir(
            &dir.0,
            "excesso.txt",
            "job-tamanho",
            b"12345",
            false,
            4,
            None,
            || policy(false),
        )
        .unwrap_err();
        assert!(size_err.contains("mais bytes que o tamanho anunciado"));
        assert!(!dir
            .0
            .join(".excesso.txt.job-tamanho.distorrent-part")
            .exists());
    }

    #[test]
    fn extensao_e_magic_bytes_executaveis_continuam_bloqueados() {
        let dir = TempDir::new("safety");
        let extension_err = save_stream_to_dir(
            &dir.0,
            "setup.exe",
            "job-extensao",
            b"texto",
            false,
            5,
            None,
            || policy(false),
        )
        .unwrap_err();
        assert!(extension_err.contains("extensão de executável/script"));

        let magic_err = save_stream_to_dir(
            &dir.0,
            "nota.txt",
            "job-magic",
            b"MZ\x90\x00conteudo",
            false,
            11,
            None,
            || policy(false),
        )
        .unwrap_err();
        assert!(magic_err.contains("tipo real: application/x-msdownload"));
        assert!(!dir.0.join(".nota.txt.job-magic.distorrent-part").exists());
    }

    #[test]
    fn exif_pequeno_e_removido_e_falha_preserva_original() {
        let dir = TempDir::new("exif");
        let original = jpeg_with_exif();
        let clean = distorrent_core::media::strip_metadata(&original).unwrap();
        assert!(clean.len() < original.len());
        let hash = distorrent_core::blake3::hash(&original)
            .to_hex()
            .to_string();
        let saved = save_stream_to_dir(
            &dir.0,
            "foto.jpg",
            "job-exif",
            &original,
            true,
            original.len() as u64,
            Some(&hash),
            || policy(true),
        )
        .unwrap();
        assert_eq!(std::fs::read(saved).unwrap(), clean);

        let malformed = [0xFF, 0xD8, 0xFF, 0x00];
        let malformed_hash = distorrent_core::blake3::hash(&malformed)
            .to_hex()
            .to_string();
        let saved = save_stream_to_dir(
            &dir.0,
            "invalido.jpg",
            "job-exif-invalido",
            &malformed,
            true,
            malformed.len() as u64,
            Some(&malformed_hash),
            || policy(true),
        )
        .unwrap();
        assert_eq!(std::fs::read(saved).unwrap(), malformed);
    }

    #[test]
    fn imagem_acima_do_limite_nao_passa_por_strip() {
        let dir = TempDir::new("exif-grande");
        let original = jpeg_with_exif();
        let part = dir.0.join(".grande.jpg.job-grande.distorrent-part");
        std::fs::write(&part, &original).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&part)
            .unwrap()
            .set_len(STREAM_EXIF_STRIP_MAX + 1)
            .unwrap();

        let saved = save_stream_to_dir(
            &dir.0,
            "grande.jpg",
            "job-grande",
            &[],
            true,
            STREAM_EXIF_STRIP_MAX + 1,
            None,
            || policy(true),
        )
        .unwrap();
        assert_eq!(
            std::fs::metadata(&saved).unwrap().len(),
            STREAM_EXIF_STRIP_MAX + 1
        );
        let mut prefix = vec![0u8; original.len()];
        std::fs::File::open(saved)
            .unwrap()
            .read_exact(&mut prefix)
            .unwrap();
        assert_eq!(prefix, original);
    }

    #[test]
    fn guardian_registra_replica_verificada_e_isola_origem_corrompida() {
        use distorrent_core::storage::Store;

        let dir = TempDir::new("guardian");
        let store = Store::open(&dir.0.join("guardian.db")).unwrap();

        let ok: Result<String, String> = Ok("arquivo.bin".into());
        super::guardian_after_stream(&store, Some("f-guardian"), Some("peer-a"), &ok, true);
        assert_eq!(store.replica_verified_count("f-guardian").unwrap(), 1);

        let falha: Result<String, String> =
            Err("arquivo corrompido: o hash não bate (esperado aa, recebido bb)".into());
        super::guardian_after_stream(&store, Some("f-guardian"), Some("peer-a"), &falha, true);
        assert_eq!(store.replica_verified_count("f-guardian").unwrap(), 0);
        let falhas = store.integrity_failures(Some("f-guardian"), 10).unwrap();
        assert_eq!(falhas.len(), 1);
        assert_eq!(falhas[0].peer_fp, "peer-a");
        assert_eq!(falhas[0].kind, "blob_hash");

        let substituta: Result<String, String> = Ok("arquivo.bin".into());
        super::guardian_after_stream(
            &store,
            Some("f-guardian"),
            Some("peer-b"),
            &substituta,
            true,
        );
        assert_eq!(store.replica_verified_count("f-guardian").unwrap(), 1);
        assert_eq!(
            store
                .integrity_select_replica("f-guardian", "peer-a")
                .unwrap()
                .as_deref(),
            Some("peer-b")
        );
    }

    #[test]
    fn guardian_sem_contexto_nao_grava_nada() {
        use distorrent_core::storage::Store;

        let dir = TempDir::new("guardian-vazio");
        let store = Store::open(&dir.0.join("guardian.db")).unwrap();
        let ok: Result<String, String> = Ok("arquivo.bin".into());
        super::guardian_after_stream(&store, None, Some("peer-a"), &ok, true);
        super::guardian_after_stream(&store, Some("  "), Some("peer-a"), &ok, true);
        super::guardian_after_stream(&store, Some("f"), None, &ok, true);
        assert_eq!(store.replica_verified_count("f").unwrap(), 0);
        assert!(store.integrity_failures(None, 10).unwrap().is_empty());
    }
}
