//! Execução do CÓDIGO do bot como plugin isolado.
//!
//! O usuário escolhe uma pasta; o `bot.json` pode declarar `run` (ex.:
//! `node bot.js`). O app executa esse programa **como processo filho**, com:
//!
//! - ambiente mínimo (`DISTORRENT_BRIDGE_URL` + `DISTORRENT_BOT_TOKEN`);
//! - diretório de trabalho na própria pasta do bot;
//! - encerramento garantido do processo ao parar o bot ou fechar o app;
//! - saída capturada e mostrada no console do painel.
//!
//! O processo fala com o app **só** pela ponte 127.0.0.1, autenticada. Ele não
//! tem API de arquivo, de banco nem do motor: o que ele pode fazer é o que a
//! ponte expõe. Roda apenas na máquina do dono, como plugin do app.
//!
//! Limite honesto: um processo filho roda com as permissões do usuário do app.
//! A barreira é a API da ponte + o opt-in explícito do dono, não uma sandbox de
//! sistema operacional. No Android não há execução de processo.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;

pub const MAX_LINES: usize = 400;
const MAX_LINE: usize = 500;

#[derive(Debug, Clone, Serialize)]
pub struct PluginLine {
    pub at: i64,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginStatus {
    pub running: bool,
    pub pid: Option<u32>,
    pub command: String,
    pub dir: String,
    pub started_at: i64,
    pub exited_code: Option<i32>,
    pub lines: Vec<PluginLine>,
}

struct Running {
    child: Mutex<Option<Child>>,
    stop: AtomicBool,
    pid: u32,
    command: String,
    dir: String,
    started_at: i64,
    code: Mutex<Option<i32>>,
    lines: Mutex<Vec<PluginLine>>,
    /// Segredo do caminho da ponte, usado só para redigir a saída do plugin.
    secret: Option<String>,
}

#[derive(Default)]
pub struct Plugins {
    map: Mutex<HashMap<String, Arc<Running>>>,
}

/// `http://127.0.0.1:1234/b/segredo` → `/b/segredo` (só o segredo do caminho).
fn secret_of(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let slash = rest.find('/')?;
    let path = &rest[slash..];
    if path.len() > 4 {
        Some(path.to_string())
    } else {
        None
    }
}

/// Apaga o segredo da ponte de uma linha de log do plugin.
///
/// O criador costuma depurar com `console.log(process.env)`; sem isto a URL
/// autenticada inteira ia para o console do painel — e de lá para o banco, para
/// um print de tela ou para um relato de bug. O segredo não é para ser visto.
fn redact(line: &str, secret: Option<&String>) -> String {
    match secret {
        Some(s) if !s.is_empty() => line.replace(s.as_str(), "/b/<segredo>"),
        _ => line.to_string(),
    }
}

fn push_line(r: &Running, level: &str, message: &str) {
    let msg: String = redact(message, r.secret.as_ref())
        .chars()
        .take(MAX_LINE)
        .collect();
    let mut lines = r.lines.lock().unwrap_or_else(|e| e.into_inner());
    if lines.len() >= MAX_LINES {
        lines.remove(0);
    }
    lines.push(PluginLine {
        at: distorrent_core::identity::now_ms(),
        level: level.to_string(),
        message: msg,
    });
}

/// `http://127.0.0.1:1234/b/segredo` → `1234`.
fn port_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .and_then(|hp| hp.split(':').nth(1))
        .unwrap_or("0")
        .to_string()
}

/// `run` vira argv direto, sem shell: `;`, `&&` e `|` não são interpretados.
fn split_command(run: &str) -> Result<(String, Vec<String>), String> {
    let parts: Vec<String> = run
        .split_whitespace()
        .map(|s| s.trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let Some((prog, args)) = parts.split_first() else {
        return Err("`run` vazio no bot.json".into());
    };
    Ok((prog.clone(), args.to_vec()))
}

impl Plugins {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn status(&self, key: &str) -> Option<PluginStatus> {
        let r = self
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()?;
        let code = *r.code.lock().unwrap_or_else(|e| e.into_inner());
        let lines = r.lines.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let running = !r.stop.load(Ordering::Relaxed);
        let (pid, command, dir, started_at) =
            (r.pid, r.command.clone(), r.dir.clone(), r.started_at);
        Some(PluginStatus {
            running,
            pid: Some(pid),
            command,
            dir,
            started_at,
            exited_code: code,
            lines,
        })
    }
    pub fn list(&self) -> Vec<(String, PluginStatus)> {
        let keys: Vec<String> = self
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|k| self.status(&k).map(|s| (k, s)))
            .collect()
    }

    pub fn start(
        &self,
        key: &str,
        dir: &str,
        run: &str,
        bridge_url: &str,
    ) -> Result<PluginStatus, String> {
        if cfg!(target_os = "android") {
            return Err(
                "executar código de bot não existe no Android — use comandos/DSL, que rodam no app"
                    .into(),
            );
        }
        if self
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(key)
        {
            return Err("este bot já está rodando como plugin".into());
        }
        let path = std::path::Path::new(dir);
        if !path.is_dir() {
            return Err(format!("pasta do bot não existe: {dir}"));
        }
        let (prog, args) = split_command(run)?;
        let canon_dir = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

        // Se `prog` existe na pasta do bot ou é caminho absoluto na pasta, executa diretamente.
        // Se for um interpretador de sistema (ex.: `node`, `python`, `deno`, `bun`), valida se o primeiro argumento
        // (o script) está localizado dentro da pasta do bot e não tenta escapar.
        let local_candidate = path.join(&prog);
        let (exec_prog, exec_args) = if local_candidate.exists()
            || std::path::Path::new(&prog).is_absolute()
        {
            let resolved = if std::path::Path::new(&prog).is_absolute() {
                prog.clone()
            } else {
                local_candidate.display().to_string()
            };
            let canon_prog = std::fs::canonicalize(&resolved)
                .map_err(|_| format!("programa `{prog}` não encontrado na pasta do bot"))?;
            if !canon_prog.starts_with(&canon_dir) {
                return Err("o programa do bot precisa estar dentro da pasta importada".into());
            }
            (canon_prog.display().to_string(), args)
        } else {
            // Interpretador do sistema (ex.: node bot.js / python bot.py)
            let is_known_runtime = matches!(
                prog.to_ascii_lowercase().as_str(),
                "node"
                    | "python"
                    | "python3"
                    | "py"
                    | "deno"
                    | "bun"
                    | "ruby"
                    | "php"
                    | "bash"
                    | "sh"
            );
            if !is_known_runtime {
                return Err(format!(
                    "programa `{prog}` não encontrado na pasta do bot (use executável local ou interpretador como node/python)"
                ));
            }
            if let Some(script_arg) = args.first() {
                if !script_arg.starts_with('-') {
                    let script_path = path.join(script_arg);
                    if let Ok(canon_script) = std::fs::canonicalize(&script_path) {
                        if !canon_script.starts_with(&canon_dir) {
                            return Err(
                                "o script do bot precisa estar dentro da pasta importada".into()
                            );
                        }
                    }
                }
            }
            (prog.clone(), args)
        };

        let mut cmd = Command::new(&exec_prog);
        cmd.args(&exec_args)
            .current_dir(path)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("DISTORRENT_BOT_URL", bridge_url)
            .env("DISTORRENT_BOT_PORT", port_of(bridge_url))
            .env("DISTORRENT_API", "distorrent-bot/1");
        // Sem `SystemRoot` o Node aborta no arranque (ncrypto::CSPRNG falha e o
        // processo sai com 134), então o plugin morria sem executar uma linha.
        // O env_clear() é proposital: só repassa o que um runtime precisa.
        for chave in ["SystemRoot", "SystemDrive", "WINDIR"] {
            if let Ok(v) = std::env::var(chave) {
                cmd.env(chave, v);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Sem janela de console piscando a cada bot iniciado.
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("não foi possível executar `{prog}`: {e}"))?;
        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let running = Arc::new(Running {
            child: Mutex::new(Some(child)),
            stop: AtomicBool::new(false),
            pid,
            command: run.to_string(),
            dir: dir.to_string(),
            started_at: distorrent_core::identity::now_ms(),
            code: Mutex::new(None),
            lines: Mutex::new(Vec::new()),
            secret: secret_of(bridge_url),
        });
        push_line(
            &running,
            "info",
            &format!("plugin iniciado: {run} (pid {pid})"),
        );

        if let Some(out) = stdout {
            let r = running.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    push_line(&r, "info", &line);
                }
            });
        }
        if let Some(err) = stderr {
            let r = running.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    push_line(&r, "warn", &line);
                }
            });
        }

        // Monitor de saída: sem isto o painel mostraria "rodando" para sempre.
        let mon = running.clone();
        std::thread::spawn(move || loop {
            if mon.stop.load(Ordering::Relaxed) {
                let mut guard = mon.child.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(mut c) = guard.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                push_line(&mon, "info", "plugin encerrado");
                break;
            }
            let mut done = false;
            {
                let mut guard = mon.child.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(c) = guard.as_mut() {
                    match c.try_wait() {
                        Ok(Some(status)) => {
                            let code = status.code();
                            *mon.code.lock().unwrap_or_else(|e| e.into_inner()) = code;
                            push_line(
                                &mon,
                                "warn",
                                &format!(
                                    "plugin terminou (código {})",
                                    code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())
                                ),
                            );
                            *guard = None;
                            mon.stop.store(true, Ordering::SeqCst);
                            done = true;
                        }
                        Ok(None) => {}
                        Err(e) => {
                            push_line(&mon, "error", &format!("monitor: {e}"));
                            done = true;
                        }
                    }
                } else {
                    done = true;
                }
            }
            if done {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        });

        self.map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string(), running);
        self.status(key)
            .ok_or_else(|| "plugin não iniciou".to_string())
    }

    pub fn stop(&self, key: &str) -> bool {
        let running = self
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
        let Some(r) = running else {
            return false;
        };
        r.stop.store(true, Ordering::SeqCst);
        let mut guard = r.child.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut c) = guard.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        true
    }

    pub fn stop_all(&self) {
        let keys: Vec<String> = self
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        for k in keys {
            self.stop(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Sem `tempfile` (o Cargo.toml proíbe dev-dependencies).
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tempdir() -> TempDir {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "distorrent-plugintest-{}-{}-{n}",
            std::process::id(),
            distorrent_core::identity::now_ms()
        ));
        std::fs::create_dir_all(&dir).expect("tmp");
        TempDir(dir)
    }

    #[test]
    fn run_vazio_e_recusado() {
        assert!(split_command("").is_err());
        assert!(split_command("   ").is_err());
    }

    #[test]
    fn run_nao_interpreta_shell() {
        let (prog, args) = split_command("node bot.js; rm -rf /").unwrap();
        assert_eq!(prog, "node");
        assert_eq!(args, vec!["bot.js;", "rm", "-rf", "/"]);
    }

    #[test]
    fn programa_inexistente_nao_inicia() {
        let p = Plugins::new();
        let dir = tempdir();
        let erro = p
            .start(
                "k",
                &dir.path().display().to_string(),
                "nao-existe.js",
                "http://127.0.0.1:1/b/segredo",
            )
            .unwrap_err();
        assert!(erro.contains("não encontrado"), "{erro}");
    }

    #[test]
    fn saida_do_plugin_nunca_mostra_o_segredo_da_ponte() {
        let url = "http://127.0.0.1:41234/b/9f2c0d3e4b5a69788796a5b4c3d2e1f0";
        let secret = secret_of(url).expect("segredo");
        assert_eq!(secret, "/b/9f2c0d3e4b5a69788796a5b4c3d2e1f0");
        let linha = format!("DISTORRENT_BOT_URL={url}");
        let limpa = redact(&linha, Some(&secret));
        assert!(
            !limpa.contains("9f2c0d3e4b5a69788796a5b4c3d2e1f0"),
            "{limpa}"
        );
        assert!(limpa.contains("/b/<segredo>"), "{limpa}");
        assert!(
            limpa.contains("127.0.0.1:41234"),
            "a porta pode aparecer: {limpa}"
        );
        // Linha sem segredo passa intacta.
        assert_eq!(redact("plugin iniciado", Some(&secret)), "plugin iniciado");
    }

    /// Regressão real: com `env_clear` e só `PATH`, o Node morria no arranque
    /// (saída 134) e o plugin nunca executava. `SystemRoot` é obrigatório no
    /// Windows para o CSPRNG inicializar — não remova essa repassagem.
    ///
    /// Usa o `node` do PATH e sai sem falhar quando ele não existe: o teste de
    /// unidade não pode depender de runtime instalado na máquina.
    #[test]
    fn repassa_systemroot_para_o_runtime() {
        if std::process::Command::new("node")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_err()
        {
            eprintln!("node ausente: teste de ambiente pulado");
            return;
        }
        let p = Plugins::new();
        let dir = tempdir();
        let script = dir.path().join("env.js");
        // Sem `SystemRoot` o Node aborta com 134 antes de rodar a primeira linha,
        // então o próprio código só chega aqui se a variável foi repassada.
        std::fs::write(&script, "process.exit(process.env.SystemRoot ? 0 : 42)\n").unwrap();
        let _serial = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let anterior = std::env::var_os("SystemRoot");
        std::env::set_var("SystemRoot", r"C:\Windows");
        let iniciado = p.start(
            "sr",
            &dir.path().display().to_string(),
            "node env.js",
            "http://127.0.0.1:1/b/segredo",
        );
        match anterior {
            Some(v) => std::env::set_var("SystemRoot", v),
            None => std::env::remove_var("SystemRoot"),
        }
        iniciado.expect("o plugin precisa iniciar");
        for _ in 0..80 {
            if let Some(Some(code)) = p.status("sr").map(|s| s.exited_code) {
                assert_eq!(code, 0, "o runtime não recebeu SystemRoot");
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        p.stop("sr");
        panic!("o plugin não terminou a tempo");
    }

    #[test]
    fn programa_fora_da_pasta_nao_inicia() {
        let p = Plugins::new();
        let dir = tempdir();
        let outside = tempdir();
        let script = outside.path().join("evil.js");
        std::fs::write(&script, "// x").unwrap();
        let run = script.display().to_string();
        let erro = p
            .start(
                "k",
                &dir.path().display().to_string(),
                &run,
                "http://127.0.0.1:1/b/segredo",
            )
            .unwrap_err();
        assert!(erro.contains("dentro da pasta"), "{erro}");
    }

    #[test]
    fn interpretador_sistema_valida_script_dentro_da_pasta() {
        let p = Plugins::new();
        let dir = tempdir();
        let outside = tempdir();
        let script = outside.path().join("evil.js");
        std::fs::write(&script, "// x").unwrap();
        let run = format!("node {}", script.display());
        let erro = p
            .start(
                "k2",
                &dir.path().display().to_string(),
                &run,
                "http://127.0.0.1:1/b/segredo",
            )
            .unwrap_err();
        assert!(erro.contains("dentro da pasta"), "{erro}");
    }
}
