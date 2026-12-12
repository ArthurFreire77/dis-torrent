// Importação de app P2P por `.zip` (Parte 16.3).
// O pacote traz `app.json` (manifesto assinado) + os arquivos declarados. Antes
// de qualquer arquivo tocar o disco de forma permanente, a assinatura e o hash
// de cada arquivo são conferidos; entrada fora do manifesto é recusada.
// Nada aqui executa código de app.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use distorrent_core::bots::{
    verify_file, SignedAppManifest, VerifiedApp, APP_FILE_BYTES_MAX, APP_MANIFEST_MAX,
    APP_MAX_FILES,
};

/// Entradas do ZIP: arquivos declarados + manifesto + pastas.
pub const MAX_ENTRIES: usize = APP_MAX_FILES + 16;
/// Teto do pacote descompactado; o manifesto declara no máximo 256 arquivos.
pub const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const MANIFEST_NAME: &str = "app.json";
const ZIP_MAGIC: [u8; 4] = [b'P', b'K', 3, 4];

#[derive(Debug)]
pub struct StagedApp {
    pub manifest: SignedAppManifest,
    pub verified: VerifiedApp,
    /// Pasta temporária com `app.json` + arquivos já verificados.
    pub dir: PathBuf,
}

/// Extrai e valida um pacote numa pasta de staging. Quem chama move a pasta
/// para o destino final só depois de o registro aceitar a instalação.
pub fn stage_app_zip(zip_path: &Path, staging_root: &Path) -> Result<StagedApp, String> {
    let file_name = zip_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !file_name.ends_with(".zip") {
        return Err("o pacote do app precisa terminar em .zip".into());
    }
    if std::fs::metadata(zip_path).map(|m| m.len()).unwrap_or(0) > MAX_TOTAL_BYTES + 1024 * 1024 {
        return Err("pacote grande demais".into());
    }
    let mut head =
        std::fs::File::open(zip_path).map_err(|e| format!("não consegui abrir o .zip: {e}"))?;
    let mut magic = [0u8; 4];
    head.read_exact(&mut magic)
        .map_err(|_| "arquivo vazio ou ilegível (não é um .zip)".to_string())?;
    if magic != ZIP_MAGIC {
        return Err("arquivo não é um ZIP (assinatura inválida)".into());
    }
    drop(head);

    std::fs::create_dir_all(staging_root)
        .map_err(|e| format!("não consegui criar a pasta de staging: {e}"))?;
    let root = staging_root
        .canonicalize()
        .map_err(|e| format!("pasta de staging inválida: {e}"))?;
    let dir = root.join(format!("app-{}", distorrent_core::bots::random_secret(8)));
    if dir.exists() {
        return Err("colisão de staging; tente de novo".into());
    }
    std::fs::create_dir(&dir).map_err(|e| format!("não consegui criar o staging: {e}"))?;

    match extract_and_verify(zip_path, &dir) {
        Ok(staged) => Ok(staged),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

fn extract_and_verify(zip_path: &Path, dir: &Path) -> Result<StagedApp, String> {
    let file =
        std::fs::File::open(zip_path).map_err(|e| format!("não consegui abrir o .zip: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("ZIP inválido ou corrompido: {e}"))?;
    if archive.len() > MAX_ENTRIES {
        return Err(format!("ZIP com arquivos demais (máx {MAX_ENTRIES})"));
    }

    // Primeiro passo: achatar uma eventual pasta raiz do GitHub e ler só o
    // manifesto, que ainda não foi verificado.
    let mut prefix: Option<String> = None;
    let mut manifest_bytes: Option<Vec<u8>> = None;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|e| format!("entrada {index} ilegível: {e}"))?;
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        let raw = entry.name().to_string();
        let name = raw.trim_start_matches("./");
        let rel = if name == MANIFEST_NAME {
            Some(name.to_string())
        } else if let Some((head, tail)) = name.split_once('/') {
            if tail == MANIFEST_NAME && !head.is_empty() && !head.contains('/') {
                Some(name.to_string())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(rel) = rel {
            if prefix.is_some() || manifest_bytes.is_some() {
                return Err("ZIP com mais de um app.json".into());
            }
            let p = &rel[..rel.len() - MANIFEST_NAME.len()];
            if !p.is_empty() {
                safe_relative(p.trim_end_matches('/'))?;
            }
            if entry.size() > APP_MANIFEST_MAX as u64 {
                return Err(format!(
                    "manifesto acima de {APP_MANIFEST_MAX} bytes no ZIP"
                ));
            }
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry
                .take(APP_MANIFEST_MAX as u64 + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("manifesto ilegível no ZIP: {e}"))?;
            if buf.len() > APP_MANIFEST_MAX {
                return Err(format!(
                    "manifesto acima de {APP_MANIFEST_MAX} bytes no ZIP"
                ));
            }
            prefix = Some(p.to_string());
            manifest_bytes = Some(buf);
        }
    }
    let prefix = prefix.ok_or("ZIP sem app.json na raiz ou em uma pasta")?;
    let manifest_bytes = manifest_bytes.ok_or("ZIP sem manifesto")?;
    let raw_manifest = std::str::from_utf8(&manifest_bytes)
        .map_err(|_| "manifesto não é UTF-8 válido".to_string())?;
    let manifest = SignedAppManifest::from_json(raw_manifest)?;
    let verified = manifest.verify()?;
    if verified.files.contains_key(MANIFEST_NAME) {
        return Err("o manifesto não pode declarar a si mesmo como arquivo".into());
    }

    // Segundo passo: só arquivos declarados entram, cada um com hash conferido
    // antes da gravação. Qualquer entrada extra é recusada.
    let declared = &verified.files;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("entrada {index} ilegível: {e}"))?;
        if entry.is_symlink() {
            return Err(format!(
                "ZIP contém link simbólico, recusado: {}",
                entry.name()
            ));
        }
        let raw = entry.name().to_string();
        if entry.is_dir() {
            let dir_name = raw.trim_end_matches('/');
            if dir_name == prefix.trim_end_matches('/') {
                continue;
            }
        }
        if !raw.starts_with(&prefix) {
            return Err(format!("entrada fora da pasta do app: {raw}"));
        }
        let stripped = &raw[prefix.len()..];
        if stripped.is_empty() || entry.is_dir() {
            continue;
        }
        let rel = safe_relative(stripped)?;
        let rel_text = rel
            .iter()
            .map(|c| c.to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if rel_text == MANIFEST_NAME {
            continue;
        }
        if !declared.contains_key(&rel_text) {
            return Err(format!("arquivo fora do manifesto assinado: {rel_text}"));
        }
        if !seen.insert(rel_text.clone()) {
            return Err(format!("ZIP com entradas duplicadas: {rel_text}"));
        }
        if entry.size() > APP_FILE_BYTES_MAX {
            return Err(format!("arquivo grande demais no ZIP: {rel_text}"));
        }
        let mut content = Vec::with_capacity(entry.size() as usize);
        entry
            .by_ref()
            .take(APP_FILE_BYTES_MAX + 1)
            .read_to_end(&mut content)
            .map_err(|e| format!("falha ao ler {rel_text}: {e}"))?;
        if content.len() as u64 > APP_FILE_BYTES_MAX {
            return Err(format!("arquivo grande demais no ZIP: {rel_text}"));
        }
        total = total.saturating_add(content.len() as u64);
        if total > MAX_TOTAL_BYTES {
            return Err(format!(
                "pacote descompactado grande demais (máx {} MB)",
                MAX_TOTAL_BYTES / (1024 * 1024)
            ));
        }
        verify_file(&verified, &rel_text, &content)?;
        let target = dir.join(&rel);
        let parent = target
            .parent()
            .ok_or_else(|| format!("caminho inválido no ZIP: {rel_text}"))?;
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("não consegui criar a pasta de {rel_text}: {e}"))?;
        std::fs::write(&target, &content)
            .map_err(|e| format!("não consegui gravar {rel_text}: {e}"))?;
    }
    for path in declared.keys() {
        if !seen.contains(path) {
            return Err(format!("arquivo do manifesto ausente no pacote: {path}"));
        }
    }
    std::fs::write(dir.join(MANIFEST_NAME), &manifest_bytes)
        .map_err(|e| format!("não consegui gravar o manifesto: {e}"))?;
    Ok(StagedApp {
        manifest,
        verified,
        dir: dir.to_path_buf(),
    })
}

/// Só aceita componentes normais: nada de `..`, absoluto, prefixo de unidade
/// ou nome vazio — é isto que impede a extração de escrever fora da pasta.
fn safe_relative(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.chars().count() > 300 {
        return Err("ZIP com nome de arquivo vazio ou longo demais".into());
    }
    if raw.contains('\0') || raw.contains('\\') || raw.contains(':') {
        return Err(format!("caminho inválido no ZIP: {raw}"));
    }
    let mut out = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("caminho fora da pasta de importação: {raw}"));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err("ZIP com nome de arquivo vazio".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use distorrent_core::bots::{file_hash_hex, AppLimits, AppManifestBody, APP_FORMAT};
    use distorrent_core::identity::Keypair;
    use std::collections::BTreeMap;
    use std::io::Write;

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tempdir(tag: &str) -> TempDir {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "distorrent-appzip-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("tmp");
        TempDir(dir)
    }

    fn manifest_json(files: &[(&str, &[u8])], entry: &str) -> String {
        let kp = Keypair::generate();
        let mut map = BTreeMap::new();
        for (path, content) in files {
            map.insert((*path).to_string(), file_hash_hex(content));
        }
        let body = AppManifestBody {
            format: APP_FORMAT.to_string(),
            id: "kanban".to_string(),
            name: "Kanban".to_string(),
            version: "1.0.0".to_string(),
            api_version: "1.0".to_string(),
            entry: entry.to_string(),
            permissions: vec!["channels.read".to_string()],
            files: map,
            publisher_fp: kp.fingerprint(),
            limits: AppLimits {
                storage_bytes: 1024 * 1024,
                net_daily_bytes: 1024 * 1024,
                cpu_ms_per_min: 30_000,
                memory_bytes: 64 * 1024 * 1024,
            },
            description: None,
        };
        let payload = body.canonical_bytes().unwrap();
        let signed = SignedAppManifest {
            body,
            publisher_pubkey: kp.public_hex(),
            signature: kp.sign(&payload),
        };
        serde_json::to_string(&signed).unwrap()
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, body) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(body).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn pacote_valido_extrai_manifesto_e_arquivos() {
        let tmp = tempdir("ok");
        let manifest = manifest_json(&[("main.js", b"// app")], "main.js");
        let zip = tmp.0.join("app.zip");
        write_zip(
            &zip,
            &[("app.json", manifest.as_bytes()), ("main.js", b"// app")],
        );
        let staged = stage_app_zip(&zip, &tmp.0.join("stage")).unwrap();
        assert_eq!(staged.verified.id, "kanban");
        assert!(staged.dir.join("app.json").is_file());
        assert_eq!(
            std::fs::read(staged.dir.join("main.js")).unwrap(),
            b"// app"
        );
    }

    #[test]
    fn pacote_aninhado_em_uma_pasta_e_aceito() {
        let tmp = tempdir("nested");
        let manifest = manifest_json(&[("main.js", b"// app")], "main.js");
        let zip = tmp.0.join("app.zip");
        write_zip(
            &zip,
            &[
                ("meu-app/app.json", manifest.as_bytes()),
                ("meu-app/main.js", b"// app"),
            ],
        );
        let staged = stage_app_zip(&zip, &tmp.0.join("stage")).unwrap();
        assert!(staged.dir.join("main.js").is_file());
    }

    #[test]
    fn hash_adulterado_ou_arquivo_extra_sao_recusados() {
        let tmp = tempdir("tamper");
        let manifest = manifest_json(&[("main.js", b"// app")], "main.js");
        let zip = tmp.0.join("app.zip");
        write_zip(
            &zip,
            &[("app.json", manifest.as_bytes()), ("main.js", b"// outro")],
        );
        let err = stage_app_zip(&zip, &tmp.0.join("stage")).unwrap_err();
        assert!(err.contains("hash divergente"), "{err}");

        let zip2 = tmp.0.join("extra.zip");
        write_zip(
            &zip2,
            &[
                ("app.json", manifest.as_bytes()),
                ("main.js", b"// app"),
                ("backdoor.js", b"x"),
            ],
        );
        let err = stage_app_zip(&zip2, &tmp.0.join("stage2")).unwrap_err();
        assert!(err.contains("fora do manifesto"), "{err}");
    }

    #[test]
    fn caminho_escapando_da_pasta_e_recusado_sem_extrair() {
        let tmp = tempdir("slip");
        let manifest = manifest_json(&[("main.js", b"// app")], "main.js");
        let zip = tmp.0.join("evil.zip");
        write_zip(
            &zip,
            &[("app.json", manifest.as_bytes()), ("../evil.js", b"pwned")],
        );
        let err = stage_app_zip(&zip, &tmp.0.join("stage")).unwrap_err();
        assert!(err.contains("fora da pasta"), "{err}");
        assert!(!tmp.0.join("evil.js").exists());
    }

    #[test]
    fn extensao_ou_assinatura_errada_e_recusada() {
        let tmp = tempdir("magic");
        let zip = tmp.0.join("app.zip");
        std::fs::write(&zip, b"nao e zip").unwrap();
        assert!(stage_app_zip(&zip, &tmp.0.join("stage")).is_err());

        let tar = tmp.0.join("app.tar");
        write_zip(&tar, &[("app.json", b"{}")]);
        let err = stage_app_zip(&tar, &tmp.0.join("stage2")).unwrap_err();
        assert!(err.contains(".zip"), "{err}");
    }
}
