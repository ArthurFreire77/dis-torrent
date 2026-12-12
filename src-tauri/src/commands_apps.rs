// Comandos Tauri: apps P2P (manifesto, permissões, limites).
// Irmão de lib.rs; o generate_handler! continua lá.
//
// REGISTRO PENDENTE em lib.rs (não editado por este arquivo):
//   mod commands_apps;                    // junto dos demais `mod commands_*;`
//   commands_apps::apps_manifest_verify,  // dentro do generate_handler![...]
//   commands_apps::apps_install,
//   commands_apps::apps_list,
//   commands_apps::apps_grant,
//   commands_apps::apps_revoke,
//   commands_apps::apps_uninstall,
//   commands_apps::apps_authorize,
//   commands_apps::apps_check_file,
//
// HONESTO: o registro de apps vive em memória (OnceLock + Mutex), não em
// SQLite, e nada aqui executa código de app — `entry` é apenas validado e
// guardado. Persistência e runtime isolado de execução são lacunas
// registradas em DEVELOPMENT_STATUS.md.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use distorrent_core::bots::{
    verify_file, AppRegistry, PublisherDirectory, SignedAppManifest, UsageLedger,
};

/// Estado compartilhado dos apps. Persistência (SQLite) fica para a etapa de
/// integração com o storage; hoje o reinício do app limpa a lista, e o
/// usuário reinstala — não há execução automática que dependa disso.
struct AppsState {
    registry: AppRegistry,
    publishers: PublisherDirectory,
    ledger: UsageLedger,
}

fn apps_state() -> &'static Mutex<AppsState> {
    static CELL: OnceLock<Mutex<AppsState>> = OnceLock::new();
    CELL.get_or_init(|| {
        Mutex::new(AppsState {
            registry: AppRegistry::default(),
            publishers: PublisherDirectory::default(),
            ledger: UsageLedger::default(),
        })
    })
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
    installed_at: i64,
}

fn view(app: &distorrent_core::bots::InstalledApp) -> AppView {
    AppView {
        id: app.id.clone(),
        name: app.name.clone(),
        version: app.version.clone(),
        publisher_fp: app.publisher_fp.clone(),
        declared: app.declared.clone(),
        granted: app.granted.clone(),
        entry: app.entry.clone(),
        files: app.files.clone(),
        installed_at: app.installed_at,
    }
}

/// Valida um manifesto sem instalar: o frontend mostra permissões e origem
/// ao usuário antes de qualquer concessão.
#[tauri::command]
pub(crate) fn apps_manifest_verify(
    manifest_json: String,
) -> Result<distorrent_core::bots::VerifiedApp, String> {
    let m = SignedAppManifest::from_json(&manifest_json)?;
    m.verify()
}

/// Instala um app verificado. `grant` é a lista que o usuário marcou; nada é
/// executado e nenhuma permissão nasce ativa além das marcadas. O relógio é
/// do SISTEMA, nunca do frontend — timestamp mentiroso não renova cota.
#[tauri::command]
pub(crate) fn apps_install(manifest_json: String, grant: Vec<String>) -> Result<AppView, String> {
    let m = SignedAppManifest::from_json(&manifest_json)?;
    let verified = m.verify()?;
    let now_ms = now_ms();
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    st.registry
        .install(&verified, &st.publishers, &grant, now_ms)
        .map(|a| view(&a))
}

/// Relógio do host: o frontend não participa da medição de tempo das cotas.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[tauri::command]
pub(crate) fn apps_list() -> Result<Vec<AppView>, String> {
    let st = &*apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    Ok(st.registry.list().iter().map(|a| view(a)).collect())
}

/// Confia em um publisher (fingerprint); assinatura válida de origem
/// desconhecida não basta para instalar.
#[tauri::command]
pub(crate) fn apps_trust_publisher(publisher_fp: String) -> Result<(), String> {
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    st.publishers.trust(publisher_fp.trim());
    Ok(())
}

/// Remove um publisher da lista de confiança; apps já instalados continuam
/// com as permissões que tinham (revogação individual segue em apps_revoke).
#[tauri::command]
pub(crate) fn apps_untrust_publisher(publisher_fp: String) -> Result<bool, String> {
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    Ok(st.publishers.untrust(publisher_fp.trim()))
}

#[tauri::command]
pub(crate) fn apps_grant(app_id: String, permission: String) -> Result<(), String> {
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    st.registry.grant(&app_id, &permission)
}

#[tauri::command]
pub(crate) fn apps_revoke(app_id: String, permission: String) -> Result<(), String> {
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    st.registry.revoke(&app_id, &permission)
}

#[tauri::command]
pub(crate) fn apps_uninstall(app_id: String) -> Result<(), String> {
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    st.registry.uninstall(&app_id).map(|_| ())
}

/// Pergunta única de autorização usada pelo host antes de servir o app:
/// revogação vale na hora, sem cache.
#[tauri::command]
pub(crate) fn apps_authorize(app_id: String, permission: String) -> Result<bool, String> {
    let st = &*apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    Ok(st.registry.authorize(&app_id, &permission))
}

/// Confere o hash blake3 de um arquivo recebido via P2P contra o manifesto
/// instalado. Arquivo divergente NUNCA é entregue ao app.
#[tauri::command]
pub(crate) fn apps_check_file(
    app_id: String,
    path: String,
    content: Vec<u8>,
) -> Result<(), String> {
    let st = &*apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    let app = st.registry.get(&app_id).ok_or("app não está instalado")?;
    let v = distorrent_core::bots::VerifiedApp {
        id: app.id.clone(),
        name: app.name.clone(),
        version: app.version.clone(),
        semver: app.semver.clone(),
        entry: app.entry.clone(),
        permissions: app.declared.clone(),
        files: app.files.clone(),
        publisher_fp: app.publisher_fp.clone(),
        limits: app.limits,
    };
    verify_file(&v, &path, &content)
}

/// Consome orçamento de rede do app (24h). O host chama antes de qualquer
/// tráfego gerado pelo app; recusa quando a cota do manifesto estoura. O
/// tempo vem do sistema: frontend não pode pular nem rebobinar o relógio.
#[tauri::command]
pub(crate) fn apps_consume_net(app_id: String, bytes: u64) -> Result<(), String> {
    let now_ms = now_ms();
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    let app = st.registry.get(&app_id).ok_or("app não está instalado")?;
    let budget = app.limits.net_daily_bytes;
    st.ledger.try_consume_net(&app_id, budget, bytes, now_ms)
}

/// Crédito/débito no armazenamento do app; recusa acima da cota declarada.
#[tauri::command]
pub(crate) fn apps_storage_delta(app_id: String, delta: i64) -> Result<u64, String> {
    let st = &mut *apps_state().lock().map_err(|_| "lock de apps envenenado")?;
    let app = st.registry.get(&app_id).ok_or("app não está instalado")?;
    let cap = app.limits.storage_bytes;
    st.ledger.storage_delta(&app_id, cap, delta)
}
