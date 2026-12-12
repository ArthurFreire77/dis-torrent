// Comandos Tauri: apps P2P (manifesto, permissões, limites e pacote .zip).
// Irmão de lib.rs; o generate_handler! continua lá.
//
// HONESTO: o registro verificado vive em `app_data_dir/apps`, com escrita
// atômica, mas nada aqui executa código de app — `entry` é validado e os
// arquivos ficam guardados para um runtime isolado futuro. Um app é um
// contrato de capacidades, não um sandbox de SO.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use distorrent_core::bots::{
    verify_file, AppLimits, AppRegistry, InstalledApp, PublisherDirectory, SignedAppManifest,
    UsageLedger, VerifiedApp, KNOWN_PERMISSIONS,
};
use distorrent_core::identity::FINGERPRINT_LEN;
use tauri::{AppHandle, Manager};

use crate::appzip::{self, StagedApp};

const STATE_VERSION: u32 = 1;
const STATE_FILE: &str = "state.json";
const STATE_MAX_BYTES: u64 = 8 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedState {
    version: u32,
    apps: BTreeMap<String, InstalledApp>,
    publishers: Vec<String>,
}

struct AppsState {
    registry: AppRegistry,
    publishers: PublisherDirectory,
    ledger: UsageLedger,
    dir: PathBuf,
}

fn apps_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("pasta de dados do app indisponível: {e}"))?;
    let dir = base.join("apps");
    std::fs::create_dir_all(&dir).map_err(|e| format!("não consegui criar {dir:?}: {e}"))?;
    Ok(dir)
}

fn apps_state(app: &AppHandle) -> Result<&'static Mutex<AppsState>, String> {
    let dir = apps_dir(app)?;
    static CELL: OnceLock<Mutex<AppsState>> = OnceLock::new();
    if let Some(cell) = CELL.get() {
        return Ok(cell);
    }
    let loaded = load_state(&dir);
    let _ = CELL.set(Mutex::new(loaded));
    Ok(CELL.get().expect("estado de apps inicializado"))
}

fn load_state(dir: &Path) -> AppsState {
    let vazio = || AppsState {
        registry: AppRegistry::default(),
        publishers: PublisherDirectory::default(),
        ledger: UsageLedger::default(),
        dir: dir.to_path_buf(),
    };
    let path = dir.join(STATE_FILE);
    if !path.is_file() {
        return vazio();
    }
    let parsed = (|| -> Result<(AppRegistry, Vec<String>), String> {
        let meta = std::fs::metadata(&path).map_err(|e| format!("state.json ilegível: {e}"))?;
        if meta.len() > STATE_MAX_BYTES {
            return Err("state.json grande demais".into());
        }
        let raw = std::fs::read(&path).map_err(|e| format!("state.json ilegível: {e}"))?;
        let st: PersistedState = serde_json::from_slice(&raw)
            .map_err(|e| format!("state.json não é JSON válido: {e}"))?;
        if st.version != STATE_VERSION {
            return Err(format!("state.json na versão {}", st.version));
        }
        for fp in &st.publishers {
            if fp.len() != FINGERPRINT_LEN
                || !fp
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            {
                return Err(format!("publisher persistido inválido: {fp}"));
            }
        }
        Ok((AppRegistry::load(st.apps)?, st.publishers))
    })();
    match parsed {
        Ok((registry, publishers)) => AppsState {
            registry,
            publishers: PublisherDirectory::from_fps(&publishers),
            ledger: UsageLedger::default(),
            dir: dir.to_path_buf(),
        },
        Err(e) => {
            // Estado corrompido não vira confiança: sai do caminho e começa
            // vazio; o usuário reinstala. Nada é executado automaticamente.
            eprintln!("apps: estado descartado ({e})");
            let backup = dir.join(format!("state.corrupt-{}.json", unique_suffix()));
            let _ = std::fs::rename(&path, backup);
            vazio()
        }
    }
}

fn save_state(st: &AppsState) -> Result<(), String> {
    let persisted = PersistedState {
        version: STATE_VERSION,
        apps: st.registry.snapshot(),
        publishers: st.publishers.list(),
    };
    let raw = serde_json::to_vec(&persisted).map_err(|e| format!("serializar apps: {e}"))?;
    if raw.len() as u64 > STATE_MAX_BYTES {
        return Err("estado de apps grande demais para persistir".into());
    }
    let path = st.dir.join(STATE_FILE);
    let tmp = st.dir.join(format!("{STATE_FILE}.tmp-{}", unique_suffix()));
    std::fs::write(&tmp, &raw).map_err(|e| format!("gravar estado de apps: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("persistir estado de apps: {e}")
    })
}

fn locked(app: &AppHandle) -> Result<std::sync::MutexGuard<'static, AppsState>, String> {
    apps_state(app)?
        .lock()
        .map_err(|_| "lock de apps envenenado".to_string())
}

#[derive(serde::Serialize)]
pub(crate) struct AppView {
    id: String,
    name: String,
    version: String,
    publisher_fp: String,
    declared: Vec<String>,
    granted: Vec<String>,
    entry: String,
    files: BTreeMap<String, String>,
    limits: AppLimits,
    installed_at: i64,
}

fn view(app: &InstalledApp) -> AppView {
    AppView {
        id: app.id.clone(),
        name: app.name.clone(),
        version: app.version.clone(),
        publisher_fp: app.publisher_fp.clone(),
        declared: app.declared.clone(),
        granted: app.granted.clone(),
        entry: app.entry.clone(),
        files: app.files.clone(),
        limits: app.limits,
        installed_at: app.installed_at,
    }
}

/// Catálogo de capacidades conhecidas; o frontend só exibe o que o core
/// aceita, sem inventar permissões.
#[tauri::command]
pub(crate) fn apps_permission_catalog() -> Vec<PermissionView> {
    KNOWN_PERMISSIONS
        .iter()
        .map(|(name, description)| PermissionView {
            name: (*name).to_string(),
            description: (*description).to_string(),
        })
        .collect()
}

#[derive(serde::Serialize)]
pub(crate) struct PermissionView {
    name: String,
    description: String,
}

/// Valida um manifesto sem instalar: o frontend mostra permissões e origem
/// ao usuário antes de qualquer concessão.
#[tauri::command]
pub(crate) fn apps_manifest_verify(manifest_json: String) -> Result<VerifiedApp, String> {
    SignedAppManifest::from_json(&manifest_json)?.verify()
}

/// Valida um pacote `.zip` (assinatura + hash de cada arquivo) sem instalar.
/// A pasta de staging é apagada antes de retornar.
#[tauri::command]
pub(crate) fn apps_package_verify(
    app: AppHandle,
    package_path: String,
) -> Result<VerifiedApp, String> {
    let dir = apps_dir(&app)?;
    let staged = appzip::stage_app_zip(Path::new(package_path.trim()), &dir.join("staging"))?;
    let verified = staged.verified.clone();
    let _ = std::fs::remove_dir_all(&staged.dir);
    Ok(verified)
}

/// Mesma verificação, recebendo os bytes escolhidos pelo usuário na WebView
/// (o `<input type=file>` não expõe caminho). O nome no disco é gerado aqui.
#[tauri::command]
pub(crate) fn apps_package_verify_bytes(
    app: AppHandle,
    file_name: String,
    bytes_b64: String,
) -> Result<VerifiedApp, String> {
    let dir = apps_dir(&app)?.join("staging");
    let upload = save_upload(&dir, &file_name, &bytes_b64)?;
    let result = appzip::stage_app_zip(&upload, &dir).map(|staged| {
        let verified = staged.verified.clone();
        let _ = std::fs::remove_dir_all(&staged.dir);
        verified
    });
    let _ = std::fs::remove_file(&upload);
    result
}

fn save_upload(dir: &Path, file_name: &str, bytes_b64: &str) -> Result<PathBuf, String> {
    use base64::Engine as _;
    let base = file_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !base.ends_with(".zip") {
        return Err("o arquivo escolhido precisa ser um .zip".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(bytes_b64.as_bytes())
        .map_err(|_| "o arquivo não está em base64 válido".to_string())?;
    if bytes.is_empty() {
        return Err("arquivo vazio".into());
    }
    if bytes.len() as u64 > appzip::MAX_TOTAL_BYTES + 1024 * 1024 {
        return Err(format!(
            "pacote grande demais (máx {} MB)",
            appzip::MAX_TOTAL_BYTES / (1024 * 1024)
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("não consegui criar o staging: {e}"))?;
    let path = dir.join(format!("upload-{}.zip", unique_suffix()));
    std::fs::write(&path, &bytes).map_err(|e| format!("gravar o upload: {e}"))?;
    Ok(path)
}

/// Instala um app a partir de um pacote `.zip` já distribuído por P2P.
/// Ordem: verifica tudo -> registra -> move os arquivos -> persiste. Se o
/// registro recusar (publisher/versão/permissão), nada é gravado.
#[tauri::command]
pub(crate) fn apps_install_package(
    app: AppHandle,
    package_path: String,
    grant: Vec<String>,
) -> Result<AppView, String> {
    let staged: StagedApp = appzip::stage_app_zip(
        Path::new(package_path.trim()),
        &apps_dir(&app)?.join("staging"),
    )?;
    install_staged(&app, staged, &grant)
}

/// Instalação a partir dos bytes escolhidos na WebView; mesmo pipeline do
/// caminho em disco, com o upload temporário apagado em qualquer saída.
#[tauri::command]
pub(crate) fn apps_install_package_bytes(
    app: AppHandle,
    file_name: String,
    bytes_b64: String,
    grant: Vec<String>,
) -> Result<AppView, String> {
    let dir = apps_dir(&app)?.join("staging");
    let upload = save_upload(&dir, &file_name, &bytes_b64)?;
    let staged = match appzip::stage_app_zip(&upload, &dir) {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&upload);
            return Err(e);
        }
    };
    let _ = std::fs::remove_file(&upload);
    install_staged(&app, staged, &grant)
}

fn install_staged(app: &AppHandle, staged: StagedApp, grant: &[String]) -> Result<AppView, String> {
    let mut st = locked(app)?;
    // Falha de disco não pode apagar o registro anterior: guarda para restaurar.
    let before = st.registry.clone();
    let installed = {
        let state = &mut *st;
        match state
            .registry
            .install(&staged.verified, &state.publishers, grant, now_ms())
        {
            Ok(a) => a,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staged.dir);
                return Err(e);
            }
        }
    };
    let app_root = apps_dir(app)?.join(&installed.id);
    std::fs::create_dir_all(&app_root)
        .map_err(|e| format!("não consegui criar a pasta do app: {e}"))?;
    let final_dir = app_root.join(&installed.version);
    if final_dir.exists() {
        std::fs::remove_dir_all(&final_dir)
            .map_err(|e| format!("não consegui substituir a versão antiga: {e}"))?;
    }
    if let Err(e) = std::fs::rename(&staged.dir, &final_dir) {
        let _ = st.registry.uninstall(&installed.id);
        let _ = std::fs::remove_dir_all(&staged.dir);
        return Err(format!("não consegui guardar o pacote verificado: {e}"));
    }
    if let Err(e) = save_state(&st) {
        st.registry = before;
        let _ = std::fs::remove_dir_all(&final_dir);
        return Err(format!("instalação revertida: {e}"));
    }
    drop(st);
    // Atualização não deixa versões antigas executáveis no disco.
    if let Ok(entries) = std::fs::read_dir(&app_root) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy() != installed.version {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    Ok(view(&installed))
}

/// Instala só o manifesto verificado (sem arquivos), mantido para contratos
/// antigos. A instalação por pacote é `apps_install_package`.
#[tauri::command]
pub(crate) fn apps_install(
    app: AppHandle,
    manifest_json: String,
    grant: Vec<String>,
) -> Result<AppView, String> {
    let m = SignedAppManifest::from_json(&manifest_json)?;
    let verified = m.verify()?;
    let mut st = locked(&app)?;
    let before = st.registry.clone();
    let installed = {
        let state = &mut *st;
        state
            .registry
            .install(&verified, &state.publishers, &grant, now_ms())?
    };
    if let Err(e) = save_state(&st) {
        st.registry = before;
        return Err(format!("instalação revertida: {e}"));
    }
    Ok(view(&installed))
}

/// Relógio do host: o frontend não participa da medição de tempo das cotas.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Sufixo de arquivo temporário: relógio + processo + contador evita colisão
/// entre duas chamadas no mesmo milissegundo.
fn unique_suffix() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{seq}", now_ms(), std::process::id())
}

#[tauri::command]
pub(crate) fn apps_list(app: AppHandle) -> Result<Vec<AppView>, String> {
    let st = locked(&app)?;
    Ok(st.registry.list().iter().map(|a| view(a)).collect())
}

/// Confia em um publisher (fingerprint); assinatura válida de origem
/// desconhecida não basta para instalar.
#[tauri::command]
pub(crate) fn apps_trust_publisher(app: AppHandle, publisher_fp: String) -> Result<(), String> {
    let fp = publisher_fp.trim();
    if fp.len() != FINGERPRINT_LEN
        || !fp
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return Err("fingerprint de publisher inválido".into());
    }
    let mut st = locked(&app)?;
    let before = st.publishers.clone();
    st.publishers.trust(fp);
    if let Err(e) = save_state(&st) {
        st.publishers = before;
        return Err(e);
    }
    Ok(())
}

/// Remove um publisher da lista de confiança; apps já instalados continuam
/// com as permissões que tinham (revogação individual segue em apps_revoke).
#[tauri::command]
pub(crate) fn apps_untrust_publisher(app: AppHandle, publisher_fp: String) -> Result<bool, String> {
    let mut st = locked(&app)?;
    let removed = st.publishers.untrust(publisher_fp.trim());
    if removed {
        if let Err(e) = save_state(&st) {
            st.publishers.trust(publisher_fp.trim());
            return Err(e);
        }
    }
    Ok(removed)
}

#[tauri::command]
pub(crate) fn apps_grant(app: AppHandle, app_id: String, permission: String) -> Result<(), String> {
    let mut st = locked(&app)?;
    let before = st.registry.clone();
    st.registry.grant(&app_id, &permission)?;
    if let Err(e) = save_state(&st) {
        st.registry = before;
        return Err(e);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn apps_revoke(
    app: AppHandle,
    app_id: String,
    permission: String,
) -> Result<(), String> {
    let mut st = locked(&app)?;
    let before = st.registry.clone();
    st.registry.revoke(&app_id, &permission)?;
    if let Err(e) = save_state(&st) {
        st.registry = before;
        return Err(e);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn apps_uninstall(app: AppHandle, app_id: String) -> Result<(), String> {
    let mut st = locked(&app)?;
    let before = st.registry.clone();
    st.registry.uninstall(&app_id)?;
    if let Err(e) = save_state(&st) {
        st.registry = before;
        return Err(e);
    }
    drop(st);
    let dir = apps_dir(&app)?.join(&app_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("remover arquivos do app: {e}"))?;
    }
    Ok(())
}

/// Pergunta única de autorização usada pelo host antes de servir o app:
/// revogação vale na hora, sem cache.
#[tauri::command]
pub(crate) fn apps_authorize(
    app: AppHandle,
    app_id: String,
    permission: String,
) -> Result<bool, String> {
    let st = locked(&app)?;
    Ok(st.registry.authorize(&app_id, &permission))
}

/// Confere o hash blake3 de um arquivo recebido via P2P contra o manifesto
/// instalado. Arquivo divergente NUNCA é entregue ao app.
#[tauri::command]
pub(crate) fn apps_check_file(
    app: AppHandle,
    app_id: String,
    path: String,
    content: Vec<u8>,
) -> Result<(), String> {
    let st = locked(&app)?;
    let installed = st.registry.get(&app_id).ok_or("app não está instalado")?;
    let v = VerifiedApp {
        id: installed.id.clone(),
        name: installed.name.clone(),
        version: installed.version.clone(),
        semver: installed.semver.clone(),
        entry: installed.entry.clone(),
        permissions: installed.declared.clone(),
        files: installed.files.clone(),
        publisher_fp: installed.publisher_fp.clone(),
        limits: installed.limits,
    };
    verify_file(&v, &path, &content)
}

/// Consome orçamento de rede do app (24h). O host chama antes de qualquer
/// tráfego gerado pelo app; recusa quando a cota do manifesto estoura. O
/// tempo vem do sistema: frontend não pode pular nem rebobinar o relógio.
#[tauri::command]
pub(crate) fn apps_consume_net(app: AppHandle, app_id: String, bytes: u64) -> Result<(), String> {
    let now_ms = now_ms();
    let mut st = locked(&app)?;
    let budget = st
        .registry
        .get(&app_id)
        .ok_or("app não está instalado")?
        .limits
        .net_daily_bytes;
    st.ledger.try_consume_net(&app_id, budget, bytes, now_ms)
}

/// Consome orçamento de CPU (janela deslizante de 1 minuto), limitado pelo
/// teto declarado no manifesto. Sem runtime não há chamadas reais; a API fica
/// pronta e testada para o host que executar o app.
#[tauri::command]
pub(crate) fn apps_consume_cpu(app: AppHandle, app_id: String, ms: u64) -> Result<(), String> {
    let now_ms = now_ms();
    let mut st = locked(&app)?;
    let budget = st
        .registry
        .get(&app_id)
        .ok_or("app não está instalado")?
        .limits
        .cpu_ms_per_min;
    st.ledger.try_consume_cpu(&app_id, budget, ms, now_ms)
}

/// Crédito/débito no armazenamento do app; recusa acima da cota declarada.
#[tauri::command]
pub(crate) fn apps_storage_delta(
    app: AppHandle,
    app_id: String,
    delta: i64,
) -> Result<u64, String> {
    let mut st = locked(&app)?;
    let cap = st
        .registry
        .get(&app_id)
        .ok_or("app não está instalado")?
        .limits
        .storage_bytes;
    st.ledger.storage_delta(&app_id, cap, delta)
}

/// Reserva memória residente do app até o teto do manifesto.
#[tauri::command]
pub(crate) fn apps_memory_reserve(
    app: AppHandle,
    app_id: String,
    bytes: u64,
) -> Result<u64, String> {
    let mut st = locked(&app)?;
    let cap = st
        .registry
        .get(&app_id)
        .ok_or("app não está instalado")?
        .limits
        .memory_bytes;
    st.ledger.memory_reserve(&app_id, cap, bytes)
}

/// Libera memória reservada pelo app; saldo nunca fica negativo.
#[tauri::command]
pub(crate) fn apps_memory_release(
    app: AppHandle,
    app_id: String,
    bytes: u64,
) -> Result<u64, String> {
    let mut st = locked(&app)?;
    Ok(st.ledger.memory_release(&app_id, bytes))
}
