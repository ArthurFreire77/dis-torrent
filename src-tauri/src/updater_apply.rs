// Updater apply: parte de updater.rs.
// Irmao do updater.rs; usa os tipos la declarados via super::*.

use super::*;

/// Revalida o instalador imediatamente antes de executar.
///
/// Cobre: arquivo trocado depois do download, symlink apontando para fora da
/// pasta, hash que não bate, manifesto que expirou (época) e caminho fora da
/// pasta de updates.
pub fn verify_before_apply(app: &tauri::AppHandle, path: &str) -> Result<PendingUpdate, String> {
    use sha2::{Digest as _, Sha256};

    let store = open_store(app)?;
    let raw = store
        .kv_get(KV_PENDING)
        .ok_or("nenhuma atualização verificada pendente")?;
    let pending: PendingUpdate =
        serde_json::from_str(&raw).map_err(|_| "registro de atualização corrompido".to_string())?;
    if pending.path.is_empty() || pending.path != path {
        return Err("o caminho não é o do download verificado".into());
    }
    let trust = load_trust(&store);
    if !trust.verification_available() {
        return Err("sem chaves de confiança: instalação recusada".into());
    }
    match trust.latest_verified() {
        Some(v) if v.manifest_hash == pending.manifest_hash => {}
        Some(_) => return Err("o manifesto verificado mudou — refaça a atualização".into()),
        None => return Err("manifesto verificado indisponível — instalação recusada".into()),
    }

    let dir = updates_dir(app)?;
    let dir_canon = std::fs::canonicalize(&dir).map_err(|e| format!("pasta de updates: {e}"))?;
    let p = PathBuf::from(path);
    // `symlink_metadata` antes do canonicalize: symlink é recusado por si só.
    let meta = std::fs::symlink_metadata(&p).map_err(|e| format!("instalador ausente: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("o instalador é um symlink — recusado".into());
    }
    if !meta.is_file() {
        return Err("o instalador não é um arquivo comum".into());
    }
    let canon = std::fs::canonicalize(&p).map_err(|e| format!("resolver caminho: {e}"))?;
    if !canon.starts_with(&dir_canon) {
        return Err("o instalador está fora da pasta de updates do app".into());
    }
    if meta.len() != pending.size {
        return Err(format!(
            "o instalador tem {} bytes, o manifesto diz {} — recusado",
            meta.len(),
            pending.size
        ));
    }
    let bytes = std::fs::read(&canon).map_err(|e| format!("ler instalador: {e}"))?;
    let got = hex::encode(Sha256::digest(&bytes));
    if !got.eq_ignore_ascii_case(&pending.sha256) {
        return Err(
            "o instalador mudou depois do download (hash não confere) — instalação recusada".into(),
        );
    }
    Ok(pending)
}

/// Caminho do marcador de rollback do AppImage: `<app>.anterior`.
fn caminho_anterior(destino: &std::path::Path) -> Option<PathBuf> {
    let nome = destino.file_name()?.to_str()?;
    if nome.is_empty() {
        return None;
    }
    Some(destino.with_file_name(format!("{nome}.anterior")))
}

/// Guarda o binário atual como `<app>.anterior` antes da troca. Só sobrescreve
/// o marcador anterior se a cópia nova terminar (cópia em `.tmp` + rename).
pub fn preservar_anterior(destino: &std::path::Path) -> Result<PathBuf, String> {
    let backup = caminho_anterior(destino).ok_or("caminho do AppImage inválido")?;
    let tmp = destino.with_file_name(format!(
        "{}.anterior.tmp-{}",
        destino
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app"),
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp);
    std::fs::copy(destino, &tmp).map_err(|e| format!("copiar AppImage anterior: {e}"))?;
    std::fs::rename(&tmp, &backup).map_err(|e| format!("finalizar backup: {e}"))?;
    Ok(backup)
}

/// Devolve o AppImage anterior ao lugar: o binário atual vai para `<app>.falha`
/// (evidência, não lixo) e o `.anterior` assume. Não apaga nada do usuário.
pub fn restaurar_appimage(destino: &std::path::Path) -> Result<Option<PathBuf>, String> {
    let Some(backup) = caminho_anterior(destino) else {
        return Ok(None);
    };
    if !backup.is_file() {
        return Ok(None);
    }
    let falha = destino.with_file_name(format!(
        "{}.falha",
        destino
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app")
    ));
    let _ = std::fs::remove_file(&falha);
    if destino.exists() {
        std::fs::rename(destino, &falha).map_err(|e| format!("afastar versão atual: {e}"))?;
    }
    std::fs::rename(&backup, destino).map_err(|e| {
        // Rollback do rollback: sem o .anterior no lugar, o app atual volta.
        let _ = std::fs::rename(&falha, destino);
        format!("restaurar AppImage anterior: {e}")
    })?;
    Ok(Some(destino.to_path_buf()))
}

/// Reabre o AppImage restaurado sem confundir com a execução do instalador.
fn reabrir_versao_restaurada(path: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(path)
        .arg("--atualizado")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("AppImage restaurado, mas não consegui reabrir: {e}"))
}

/// Rollback honesto e limitado: no Linux devolve o AppImage anterior (o
/// marcador `.anterior` só existe se uma substituição já aconteceu). No Windows
/// e no Android a volta é pela reinstalação da versão anterior — o binário é
/// gerido pelo instalador do SO, não pelo app.
#[tauri::command]
pub fn update_restore_previous(app: tauri::AppHandle) -> Result<String, String> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        let Some(destino) = super::appimage_alvo() else {
            return Err(
                "sem AppImage em execução (instalação .deb): atualize pelo gerenciador de pacotes"
                    .into(),
            );
        };
        match restaurar_appimage(&destino)? {
            Some(p) => {
                reabrir_versao_restaurada(&p)?;
                let app_sair = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    let _ = app_sair.exit(0);
                });
                Ok(p.to_string_lossy().to_string())
            }
            None => Err("nenhum AppImage anterior guardado — nada para restaurar".into()),
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        let _ = app;
        Err(
            "restauração automática não existe nesta plataforma: reinstale a versão anterior \
             pelo instalador oficial da release"
                .into(),
        )
    }
}

/// Procura um executável no PATH (sem crate externo).
pub fn encontrar_no_path(nome: &str) -> Option<PathBuf> {
    let caminhos = std::env::var_os("PATH")?;
    let com_ext = if cfg!(windows) && !nome.to_ascii_lowercase().ends_with(".exe") {
        format!("{nome}.exe")
    } else {
        nome.to_string()
    };
    std::env::split_paths(&caminhos)
        .map(|d| d.join(&com_ext))
        .find(|c| c.is_file())
}

/// Instala o .deb pelo gerenciador de pacotes OFICIAL.
///
/// 1º caminho: `pkexec apt-get install -y <arquivo>` — o polkit pede a
/// autorização do sistema (senha/admin) e o apt resolve dependências.
/// Sem pkexec/apt-get, abre o instalador gráfico com `xdg-open` e devolve
/// estado honesto: a conclusão depende do usuário na janela do sistema.
/// Sai com `--atualizado` e encerra para o novo binário assumir (só depois do
/// apt terminar com sucesso — nunca marca "atualizado" sem confirmação real).
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn instalar_deb(app: &tauri::AppHandle, p: &std::path::Path) -> Result<(), String> {
    let abs = std::fs::canonicalize(p).map_err(|e| format!("resolver .deb: {e}"))?;
    if encontrar_no_path("pkexec").is_some() && encontrar_no_path("apt-get").is_some() {
        let status = std::process::Command::new("pkexec")
            .arg("apt-get")
            .args(["install", "-y"])
            .arg(&abs)
            .status()
            .map_err(|e| format!("não consegui chamar o apt: {e}"))?;
        if status.success() {
            // Confirmação real: exit 0 do apt. Reabre o binário novo (o arquivo
            // em /usr/bin já foi substituído) e encerra este processo antigo.
            let exe = std::env::current_exe().map_err(|e| format!("executável atual: {e}"))?;
            if let Err(e) = std::process::Command::new(&exe).arg("--atualizado").spawn() {
                eprintln!("update: .deb instalado, mas não reabri o app ({e})");
            }
            let app_sair = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                let _ = app_sair.exit(0);
            });
            return Ok(());
        }
        // polkit negado ou apt falhou: sem alteração. Não fingir sucesso.
        if status.code() == Some(126) || status.code() == Some(127) {
            eprintln!("update: autorização do sistema negada — usando instalador gráfico");
        } else {
            eprintln!(
                "update: apt terminou com {} — usando instalador gráfico",
                status
            );
        }
    }
    std::process::Command::new("xdg-open")
        .arg(&abs)
        .spawn()
        .map_err(|e| format!("não consegui abrir o instalador do sistema: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn update_apply(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let pending = verify_before_apply(&app, &path)?;
    let _ = &pending;
    let p = PathBuf::from(&path);
    let lower = path.to_ascii_lowercase();
    #[allow(unused_variables)]
    let store = open_store(&app)?;

    #[cfg(target_os = "windows")]
    {
        if !lower.ends_with(".exe") {
            return Err("só instalador .exe é executado no Windows".into());
        }
        match pre_update_snapshot(&app) {
            Ok(Some(arquivo)) => {
                tracing::info!(?arquivo, "backup pré-atualização criado")
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!(
                    "update: backup pré-atualização falhou ({e}) — seguindo com a atualização"
                );
            }
        }
        // Instalação em Program Files precisa de elevação. Antes o app RECUSAVA
        // e mandava baixar o instalador do GitHub na mão — era isso que prendia
        // quem tinha instalado "para todos os usuários" na versão antiga.
        // `runas` mostra o UAC e, negado, devolve erro claro (não trava).
        if instalação_por_usuario()? {
            std::process::Command::new(&p)
                .args(["/SILENT", "/SUPPRESSMSGBOXES", "/CLOSEAPPLICATIONS"])
                .current_dir(p.parent().unwrap_or(std::path::Path::new(".")))
                .spawn()
                .map_err(|e| format!("não consegui iniciar o instalador: {e}"))?;
        } else {
            run_elevated(&p)?;
        }
        // O Inno precisa do .exe livre para substituir; quem reabre é o [Code].
        let app_quit = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let _ = app_quit.exit(0);
        });
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        if !(lower.ends_with(".deb") || lower.ends_with(".appimage")) {
            return Err("instalador inesperado para Linux".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if lower.ends_with(".appimage") {
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
            }
        }
        if lower.ends_with(".appimage") {
            if let Some(destino) = appimage_alvo() {
                if substituir_e_reiniciar(&p, &destino)? {
                    return Err(REINICIAR_SINAL.into());
                }
            }
        }
        if lower.ends_with(".deb") {
            return instalar_deb(&app, &p);
        }
        std::process::Command::new("xdg-open")
            .arg(&p)
            .spawn()
            .map_err(|e| format!("não consegui abrir o instalador: {e}"))?;
    }
    #[cfg(target_os = "android")]
    {
        if !lower.ends_with(".apk") {
            return Err("esperava um APK para atualizar no Android".into());
        }
        let _ = pending;
        return Err(INSTALAR_APK_SINAL.into());
    }
    #[cfg(not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "freebsd",
        target_os = "android"
    )))]
    {
        let _ = (&p, &lower, &pending);
        return Err("atualização automática não disponível nesta plataforma".into());
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        let _ = pending;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn run_elevated(installer: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }
    let op = wide(std::ffi::OsStr::new("runas"));
    let file = wide(installer.as_os_str());
    let params = wide(std::ffi::OsStr::new(
        "/SILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS",
    ));
    let dir = installer.parent().unwrap_or(std::path::Path::new("."));
    let cwd = wide(dir.as_os_str());
    // SAFETY: as quatro strings são NUL-terminadas e vivem até o fim da chamada;
    // hwnd e show são valores documentados para uso interativo.
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            cwd.as_ptr(),
            SW_SHOWNORMAL,
        )
    };
    // <= 32 é erro (a API não usa GetLastError). 5 = acesso negado = UAC negado.
    if (rc as isize) <= 32 {
        let code = rc as isize;
        return Err(if code == 5 {
            "a atualização precisa de administrador e o pedido do Windows foi negado — \
             abra o instalador e permita a elevação"
                .into()
        } else {
            format!("não consegui abrir o instalador com elevação (código {code})")
        });
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn pre_update_snapshot(app: &tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    use tauri::Manager;

    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("pasta de dados: {e}"))?;
    let store = distorrent_core::storage::Store::open(&dir.join("distorrent.db"))
        .map_err(|e| e.to_string())?;
    let Some(_identity) = store.load_identity() else {
        return Ok(None);
    };
    // Só dá para selar o snapshot com a chave de backup quando o segredo está
    // recuperável SEM senha (keyring). Conta protegida por senha não gera
    // snapshot aqui — não há como derivar a chave do blob selado.
    let secret = match crate::recover_plaintext_secret(&store) {
        Some(s) => s,
        None => return Ok(None),
    };

    let data = distorrent_core::stormvault::collect(&store, None, Some(20_000))
        .map_err(|e| e.to_string())?;
    let backup_key = distorrent_core::stormvault::backup_key_for(&secret);
    let blob = distorrent_core::stormvault::seal_with_key(&data, &backup_key)
        .map_err(|e| e.to_string())?;

    let backups = dir.join("backups");
    std::fs::create_dir_all(&backups).map_err(|e| format!("criar pasta de backups: {e}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let version = app
        .config()
        .version
        .clone()
        .unwrap_or_else(|| "0.0.0".to_string());
    let nome = format!("pre-update-{version}-{stamp}.stormvault");
    let destino = backups.join(&nome);
    let part = backups.join(format!("{nome}.part"));
    std::fs::write(&part, &blob).map_err(|e| format!("gravar snapshot: {e}"))?;
    std::fs::rename(&part, &destino).map_err(|e| format!("finalizar snapshot: {e}"))?;

    if let Ok(entries) = std::fs::read_dir(&backups) {
        let mut pre: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("pre-update-") && n.ends_with(".stormvault"))
                    .unwrap_or(false)
            })
            .collect();
        pre.sort();
        while pre.len() > 5 {
            let velho = pre.remove(0);
            let _ = std::fs::remove_file(velho);
        }
    }
    Ok(Some(destino))
}

#[cfg(test)]
mod tests_rollback {
    use super::{caminho_anterior, encontrar_no_path, preservar_anterior, restaurar_appimage};
    use std::fs;
    use std::path::PathBuf;

    fn dir_tmp(nome: &str) -> PathBuf {
        let base =
            std::env::temp_dir().join(format!("distorrent-rollback-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn app_em(dir: &PathBuf, conteudo: &str) -> PathBuf {
        let p = dir.join("DisTorrent.AppImage");
        fs::write(&p, conteudo).unwrap();
        p
    }

    #[test]
    fn marcador_fica_ao_lado_do_app() {
        let dir = dir_tmp("marcador");
        let app = app_em(&dir, "v-atual");
        let backup = caminho_anterior(&app).unwrap();
        assert_eq!(backup, dir.join("DisTorrent.AppImage.anterior"));
        assert!(backup.starts_with(&dir));
    }

    #[test]
    fn preservar_guarda_o_binario_atual() {
        let dir = dir_tmp("preservar");
        let app = app_em(&dir, "v-atual");
        let backup = preservar_anterior(&app).unwrap();
        assert!(backup.is_file());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "v-atual");
        assert_eq!(fs::read_to_string(&app).unwrap(), "v-atual");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn preservar_sobrescreve_o_marcador_por_cima() {
        let dir = dir_tmp("preservar2");
        let app = app_em(&dir, "v1");
        preservar_anterior(&app).unwrap();
        fs::write(&app, "v2").unwrap();
        preservar_anterior(&app).unwrap();
        let backup = caminho_anterior(&app).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), "v2");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn restaurar_sem_marcador_nao_faz_nada() {
        let dir = dir_tmp("restaurar-vazio");
        let app = app_em(&dir, "v-atual");
        assert!(restaurar_appimage(&app).unwrap().is_none());
        assert_eq!(fs::read_to_string(&app).unwrap(), "v-atual");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn restaurar_devolve_a_versao_anterior_ao_lugar() {
        let dir = dir_tmp("restaurar");
        let app = app_em(&dir, "v-nova");
        fs::write(dir.join("DisTorrent.AppImage.anterior"), "v-velha").unwrap();
        let volto = restaurar_appimage(&app).unwrap().unwrap();
        assert_eq!(volto, app);
        assert_eq!(fs::read_to_string(&app).unwrap(), "v-velha");
        // A versão que falhou fica como evidência, não é apagada.
        let falha = dir.join("DisTorrent.AppImage.falha");
        assert_eq!(fs::read_to_string(&falha).unwrap(), "v-nova");
        assert!(!caminho_anterior(&app).unwrap().exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn restaurar_sem_app_atual_ainda_funciona() {
        let dir = dir_tmp("restaurar-sem-atual");
        let app = app_em(&dir, "v-nova");
        fs::write(dir.join("DisTorrent.AppImage.anterior"), "v-velha").unwrap();
        fs::remove_file(&app).unwrap();
        restaurar_appimage(&app).unwrap();
        assert_eq!(fs::read_to_string(&app).unwrap(), "v-velha");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn path_encontra_executavel_conhecido_e_recusa_inexistente() {
        let conhecido = if cfg!(windows) { "cmd" } else { "sh" };
        assert!(encontrar_no_path(conhecido).is_some());
        assert!(encontrar_no_path("distorrent-inexistente-xyz").is_none());
    }
}
