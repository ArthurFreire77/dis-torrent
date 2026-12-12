//! Apps P2P: manifesto versionado, assinatura, permissões e limites de recurso.
//!
//! Contrato honesto: isto é um modelo de CAPACIDADES no core, não um sandbox
//! de sistema operacional. Nada aqui executa código de app — a verificação
//! valida manifesto, assinatura Ed25519, hashes e orçamento de recursos. A
//! execução isolada de verdade depende de um runtime externo (ex.: WebView
//! dedicado/WASM) que ainda não existe; essa lacuna está registrada em
//! DEVELOPMENT_STATUS.md e nenhum caminho desta API dispara `entry`.
//!
//! Igual ao resto de `bots.rs`: puro, sem rede e sem banco, para poder ser
//! testado sem motor.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::identity::{fingerprint_matches, Keypair};

pub const APP_MANIFEST_MAX: usize = 64 * 1024;
pub const APP_MAX_FILES: usize = 256;
pub const APP_ID_MAX: usize = 48;
pub const APP_NAME_MAX: usize = 64;
pub const APP_PATH_MAX: usize = 256;
pub const APP_DESCRIPTION_MAX: usize = 280;
pub const APP_FILE_BYTES_MAX: u64 = 8 * 1024 * 1024;
pub const APP_STORAGE_MAX_BYTES: u64 = 16 * 1024 * 1024;
pub const APP_NET_DAILY_MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Teto de CPU declarado: no máximo um núcleo inteiro por minuto.
pub const APP_CPU_MS_PER_MIN_MAX: u64 = 60_000;
/// Teto de memória residente declarada por app.
pub const APP_MEMORY_MAX_BYTES: u64 = 256 * 1024 * 1024;
/// Janela deslizante do orçamento de CPU.
pub const APP_CPU_WINDOW_MS: i64 = 60_000;
/// Teto de eventos de CPU guardados por app antes de colapsar.
pub const APP_CPU_EVENTS_MAX: usize = 512;

/// API exposta aos apps hoje: 1.0. Apps pedem `api_version` compatível
/// (mesma major, minor não maior que a suportada).
pub const APP_API_SUPPORTED: (u64, u64) = (1, 0);
pub const APP_FORMAT: &str = "distorrent-app/v1";

/// Janela do orçamento de rede por app (24h, como no rate limit do relay).
pub const APP_NET_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;
/// Teto de eventos de rede guardados por app antes de colapsar em um bucket.
pub const APP_NET_EVENTS_MAX: usize = 4096;

/// Capacidades conhecidas. NEGAÇÃO POR PADRÃO: qualquer coisa fora desta
/// lista é rejeitada, e um app instalado não recebe nenhuma delas sem
/// concessão explícita do usuário.
///
/// Não existe (e não deve existir) capacidade de ler conversas privadas:
/// DMs e grupos 1:1 ficam fora do modelo de apps por construção — instalar
/// um app num servidor nunca abre acesso a conversa alheia.
pub const KNOWN_PERMISSIONS: &[(&str, &str)] = &[
    (
        "identity.read",
        "lê o próprio apelido e fingerprint do usuário local",
    ),
    (
        "channels.read",
        "lista canais das comunidades onde o app está instalado",
    ),
    (
        "channels.write",
        "escreve nos canais das comunidades onde está instalado",
    ),
    (
        "messages.read.channel",
        "lê mensagens dos canais onde está instalado",
    ),
    (
        "messages.send",
        "envia mensagens nos canais onde está instalado",
    ),
    (
        "events.subscribe",
        "recebe eventos públicos das comunidades onde está instalado",
    ),
    ("storage.kv", "armazenamento próprio com cota em bytes"),
    (
        "net.p2p",
        "tráfego de rede próprio com orçamento diário em bytes",
    ),
    ("ui.panel", "renderiza um painel na interface da comunidade"),
];

pub fn is_known_permission(p: &str) -> bool {
    KNOWN_PERMISSIONS.iter().any(|(name, _)| *name == p)
}

pub fn permission_description(p: &str) -> Option<&'static str> {
    KNOWN_PERMISSIONS
        .iter()
        .find(|(name, _)| *name == p)
        .map(|(_, d)| *d)
}

// ---------------- semver ----------------

/// Versão `MAJOR.MINOR.PATCH[-pre]` sem dependência nova. Semver proíbe
/// zeros à esquerda; pré-release (`-pre`) ordena antes da versão final.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Result<SemVer, String> {
        if raw.is_empty() || raw.len() > 32 {
            return Err("versão fora do formato".into());
        }
        let (core, pre) = match raw.split_once('-') {
            Some((c, p)) => {
                if p.is_empty()
                    || p.len() > 16
                    || !p
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                {
                    return Err("pré-release inválido".into());
                }
                (c, Some(p.to_string()))
            }
            None => (raw, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err("versão precisa ser MAJOR.MINOR.PATCH".into());
        }
        let mut nums = [0u64; 3];
        for (i, p) in parts.iter().enumerate() {
            if p.is_empty()
                || p.len() > 10
                || (p.len() > 1 && p.starts_with('0'))
                || !p.chars().all(|c| c.is_ascii_digit())
            {
                return Err(format!("componente de versão inválido: {p}"));
            }
            nums[i] = p.parse().map_err(|_| format!("versão muito grande: {p}"))?;
        }
        Ok(SemVer {
            major: nums[0],
            minor: nums[1],
            patch: nums[2],
            pre,
        })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let core =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        }
    }
}

/// `MAJOR.MINOR` da API; falha se não for exatamente dois números.
pub fn parse_api_version(raw: &str) -> Result<(u64, u64), String> {
    let parts: Vec<&str> = raw.split('.').collect();
    if parts.len() != 2 {
        return Err("api_version precisa ser MAJOR.MINOR".into());
    }
    let major = parts[0]
        .parse::<u64>()
        .map_err(|_| "api_version major inválida")?;
    let minor = parts[1]
        .parse::<u64>()
        .map_err(|_| "api_version minor inválida")?;
    Ok((major, minor))
}

/// Compatível = mesma major e minor não maior que a suportada (a API só cresce
/// para trás com novas features; apps antigos continuam funcionando).
pub fn api_version_compatible(raw: &str) -> Result<(), String> {
    let (major, minor) = parse_api_version(raw)?;
    if major != APP_API_SUPPORTED.0 || minor > APP_API_SUPPORTED.1 {
        return Err(format!(
            "api_version {major}.{minor} incompatível com {}.{}, atualize o app",
            APP_API_SUPPORTED.0, APP_API_SUPPORTED.1
        ));
    }
    Ok(())
}

// ---------------- limites ----------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppLimits {
    /// Cota de armazenamento próprio do app em bytes.
    pub storage_bytes: u64,
    /// Orçamento de tráfego por janela de 24h em bytes.
    pub net_daily_bytes: u64,
    /// Orçamento de CPU em milissegundos por minuto.
    #[serde(default = "default_cpu_ms_per_min")]
    pub cpu_ms_per_min: u64,
    /// Memória residente máxima em bytes.
    #[serde(default = "default_memory_bytes")]
    pub memory_bytes: u64,
}

fn default_cpu_ms_per_min() -> u64 {
    30_000
}

fn default_memory_bytes() -> u64 {
    64 * 1024 * 1024
}

impl AppLimits {
    fn validate(&self) -> Result<(), String> {
        if self.storage_bytes == 0 || self.storage_bytes > APP_STORAGE_MAX_BYTES {
            return Err(format!(
                "storage_bytes fora da faixa (1..={APP_STORAGE_MAX_BYTES})"
            ));
        }
        if self.net_daily_bytes == 0 || self.net_daily_bytes > APP_NET_DAILY_MAX_BYTES {
            return Err(format!(
                "net_daily_bytes fora da faixa (1..={APP_NET_DAILY_MAX_BYTES})"
            ));
        }
        if self.cpu_ms_per_min == 0 || self.cpu_ms_per_min > APP_CPU_MS_PER_MIN_MAX {
            return Err(format!(
                "cpu_ms_per_min fora da faixa (1..={APP_CPU_MS_PER_MIN_MAX})"
            ));
        }
        if self.memory_bytes == 0 || self.memory_bytes > APP_MEMORY_MAX_BYTES {
            return Err(format!(
                "memory_bytes fora da faixa (1..={APP_MEMORY_MAX_BYTES})"
            ));
        }
        Ok(())
    }
}

// ---------------- manifesto ----------------

/// Corpo do manifesto: é exatamente este encoding JSON (serde_json::to_vec,
/// campos na ordem da struct) que o publisher assina com Ed25519.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppManifestBody {
    pub format: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: String,
    pub entry: String,
    pub permissions: Vec<String>,
    /// caminho relativo -> blake3(content) em hex (64 chars).
    pub files: BTreeMap<String, String>,
    /// Fingerprint do publisher (blake3 da chave recortado no hex, 12 chars).
    pub publisher_fp: String,
    pub limits: AppLimits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl AppManifestBody {
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| format!("serialização do manifesto: {e}"))
    }
}

/// Manifesto como circula no fio: body + chave pública do publisher + assinatura.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedAppManifest {
    pub body: AppManifestBody,
    /// Chave pública Ed25519 em hex (64 chars); precisa bater com `publisher_fp`.
    pub publisher_pubkey: String,
    /// Ed25519 sobre os bytes canônicos do body, em hex (128 chars).
    pub signature: String,
}

/// Resultado de uma verificação bem-sucedida: o que o host pode usar sem
/// revalidar nada.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VerifiedApp {
    pub id: String,
    pub name: String,
    pub version: String,
    pub semver: SemVer,
    pub entry: String,
    pub permissions: Vec<String>,
    pub files: BTreeMap<String, String>,
    pub publisher_fp: String,
    pub limits: AppLimits,
}

fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() >= 2
        && b.len() <= APP_ID_MAX
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// Caminho relativo seguro: sem absoluto, sem `..`, sem `\\`, sem `:`.
/// O app nunca referencia arquivo fora do próprio pacote.
pub fn valid_rel_path(p: &str) -> bool {
    if p.is_empty() || p.len() > APP_PATH_MAX {
        return false;
    }
    if p.starts_with('/') || p.contains('\\') || p.contains(':') || p.contains('\0') {
        return false;
    }
    if !p
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
    {
        return false;
    }
    p.split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn valid_fp(fp: &str) -> bool {
    // FINGERPRINT_LEN = 12 recortado sobre o hex do blake3: 12 chars.
    fp.len() == crate::identity::FINGERPRINT_LEN
        && fp
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn valid_hash(h: &str) -> bool {
    h.len() == 64
        && h.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Hash canônico de um arquivo de app (blake3 em hex minúsculo). O mesmo
/// algoritmo usado na verificação e na geração do manifesto.
pub fn file_hash_hex(content: &[u8]) -> String {
    blake3::hash(content).to_hex().to_string()
}

/// Confere o hash blake3 de um arquivo entregue contra o manifesto. A
/// distribuição P2P chama isto antes de considerar o app utilizável; arquivo
/// divergente = pacote adulterado.
pub fn verify_file(app: &VerifiedApp, path: &str, content: &[u8]) -> Result<(), String> {
    if content.len() as u64 > APP_FILE_BYTES_MAX {
        return Err(format!(
            "arquivo {path} acima do limite de {APP_FILE_BYTES_MAX} bytes"
        ));
    }
    let expected = app
        .files
        .get(path)
        .ok_or_else(|| format!("arquivo {path} não está no manifesto"))?;
    let got = file_hash_hex(content);
    if constant_time_eq(got.as_bytes(), expected.as_bytes()) {
        Ok(())
    } else {
        Err(format!("hash divergente para {path}: pacote adulterado"))
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Confere um pacote inteiro antes de instalar: todo arquivo do manifesto
/// precisa estar presente com o hash certo e nenhum extra é aceito. Sem isso
/// um pacote poderia esconder payload fora do manifesto assinado.
pub fn verify_package(app: &VerifiedApp, files: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    for path in files.keys() {
        if !app.files.contains_key(path) {
            return Err(format!("arquivo fora do manifesto assinado: {path}"));
        }
    }
    for path in app.files.keys() {
        let content = files
            .get(path)
            .ok_or_else(|| format!("arquivo do manifesto ausente no pacote: {path}"))?;
        verify_file(app, path, content)?;
    }
    Ok(())
}

impl SignedAppManifest {
    /// Verifica forma, vínculo chave->fingerprint e assinatura Ed25519.
    /// Não decide confiança no publisher nem replay de versão: isso é
    /// `PublisherDirectory`/`AppRegistry`.
    pub fn verify(&self) -> Result<VerifiedApp, String> {
        let body = &self.body;
        if body.format != APP_FORMAT {
            return Err(format!("formato desconhecido: {}", body.format));
        }
        if !valid_id(&body.id) {
            return Err("id do app inválido (a-z, 0-9 e '-', 2..48 chars)".into());
        }
        let name = body.name.trim();
        if name.is_empty() || name.chars().count() > APP_NAME_MAX {
            return Err(format!("nome fora da faixa (1..={APP_NAME_MAX} chars)"));
        }
        let semver = SemVer::parse(&body.version)?;
        api_version_compatible(&body.api_version)?;
        if !valid_rel_path(&body.entry) {
            return Err("entry inválida (caminho relativo seguro obrigatório)".into());
        }
        if body.files.is_empty() || body.files.len() > APP_MAX_FILES {
            return Err(format!(
                "número de arquivos fora da faixa (1..={APP_MAX_FILES})"
            ));
        }
        if !body.files.contains_key(&body.entry) {
            return Err("entry precisa estar na lista de arquivos".into());
        }
        for (path, hash) in &body.files {
            if !valid_rel_path(path) {
                return Err(format!("caminho de arquivo inválido: {path}"));
            }
            if !valid_hash(hash) {
                return Err(format!("hash de {path} não é blake3 hex de 32 bytes"));
            }
        }
        if body.permissions.len() > KNOWN_PERMISSIONS.len() {
            return Err("lista de permissões maior que o catálogo".into());
        }
        let mut seen = BTreeSet::new();
        for p in &body.permissions {
            if !is_known_permission(p) {
                return Err(format!("permissão desconhecida: {p}"));
            }
            if !seen.insert(p.as_str()) {
                return Err(format!("permissão duplicada: {p}"));
            }
        }
        if !valid_fp(&body.publisher_fp) {
            return Err(format!(
                "publisher_fp inválido ({} hex minúsculas)",
                crate::identity::FINGERPRINT_LEN
            )
            .into());
        }
        let pubkey = self.publisher_pubkey.trim();
        let pubkey_32 = hex::decode(pubkey).map(|b| b.len() == 32).unwrap_or(false);
        if !pubkey_32 {
            return Err("publisher_pubkey precisa ser 32 bytes hex".into());
        }
        if !fingerprint_matches(&body.publisher_fp, pubkey) {
            return Err(
                "publisher_fp não corresponde à chave pública: manifesto de origem falsa".into(),
            );
        }
        if self.signature.len() != 128 || !self.signature.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("assinatura não é Ed25519 hex de 64 bytes".into());
        }
        body.limits.validate()?;
        if let Some(d) = &body.description {
            if d.chars().count() > APP_DESCRIPTION_MAX {
                return Err(format!("descrição acima de {APP_DESCRIPTION_MAX} chars"));
            }
        }
        let payload = body.canonical_bytes()?;
        match Keypair::verify(pubkey, &payload, &self.signature) {
            Ok(true) => {}
            Ok(false) => return Err("assinatura Ed25519 inválida: manifesto adulterado".into()),
            Err(e) => return Err(format!("assinatura ilegível: {e}")),
        }
        Ok(VerifiedApp {
            id: body.id.clone(),
            name: name.to_string(),
            version: body.version.clone(),
            semver,
            entry: body.entry.clone(),
            permissions: body.permissions.clone(),
            files: body.files.clone(),
            publisher_fp: body.publisher_fp.clone(),
            limits: body.limits,
        })
    }

    pub fn from_json(raw: &str) -> Result<SignedAppManifest, String> {
        if raw.len() > APP_MANIFEST_MAX {
            return Err(format!("manifesto acima de {APP_MANIFEST_MAX} bytes"));
        }
        serde_json::from_str(raw).map_err(|e| format!("manifesto não é JSON válido: {e}"))
    }
}

// ---------------- publisher ----------------

/// Publishers que o usuário aprovou explicitamente. Assinatura válida de
/// publisher desconhecido NÃO instala: a origem tem que ser aceita antes.
#[derive(Debug, Clone, Default)]
pub struct PublisherDirectory {
    trusted: BTreeSet<String>,
}

impl PublisherDirectory {
    pub fn from_fps(fps: &[String]) -> Self {
        Self {
            trusted: fps.iter().cloned().collect(),
        }
    }
    pub fn trust(&mut self, fp: &str) {
        self.trusted.insert(fp.to_string());
    }
    pub fn untrust(&mut self, fp: &str) -> bool {
        self.trusted.remove(fp)
    }
    pub fn is_trusted(&self, fp: &str) -> bool {
        self.trusted.contains(fp)
    }
    pub fn list(&self) -> Vec<String> {
        self.trusted.iter().cloned().collect()
    }
}

// ---------------- registro e permissões ----------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub version: String,
    pub semver: SemVer,
    pub entry: String,
    pub publisher_fp: String,
    /// O que o manifesto DECLARA (teto absoluto do app).
    pub declared: Vec<String>,
    /// O que o usuário CONCEDEU (sempre subconjunto de `declared`).
    pub granted: Vec<String>,
    pub limits: AppLimits,
    pub files: BTreeMap<String, String>,
    pub installed_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AppRegistry {
    apps: BTreeMap<String, InstalledApp>,
}

impl AppRegistry {
    /// Restaura um registro persistido sem confiar no disco: cada entrada é
    /// revalidada (id, versão, arquivos, permissões e limites) antes de entrar.
    pub fn load(apps: BTreeMap<String, InstalledApp>) -> Result<Self, String> {
        for (id, app) in &apps {
            if id != &app.id {
                return Err(format!("chave {id} não confere com o app {}", app.id));
            }
            validate_installed(app)?;
        }
        Ok(Self { apps })
    }

    /// Cópia pronta para serializar/persistir.
    pub fn snapshot(&self) -> BTreeMap<String, InstalledApp> {
        self.apps.clone()
    }

    /// Instala um app já verificado. O publisher precisa estar na lista de
    /// confiança (assinatura válida de origem desconhecida NÃO instala) e o
    /// UPDATE tem que vir do MESMO publisher do app instalado — dois
    /// publishers confiáveis não podem disputar o mesmo id. `grants` é o que
    /// o usuário marcou; qualquer permissão fora do manifesto é escalada e
    /// rejeitada. Nada é executado — `entry` fica registrado.
    pub fn install(
        &mut self,
        app: &VerifiedApp,
        publishers: &PublisherDirectory,
        grants: &[String],
        now_ms: i64,
    ) -> Result<InstalledApp, String> {
        if !publishers.is_trusted(&app.publisher_fp) {
            return Err(format!(
                "publisher {} desconhecido: aceite a origem antes de instalar",
                app.publisher_fp
            ));
        }
        if let Some(cur) = self.apps.get(&app.id) {
            if cur.publisher_fp != app.publisher_fp {
                return Err(format!(
                    "id {} já pertence ao publisher {}: sequestro de app recusado",
                    app.id, cur.publisher_fp
                ));
            }
            if app.semver <= cur.semver {
                return Err(format!(
                    "replay recusado: versão {} já coberta pela instalada {}",
                    app.version, cur.version
                ));
            }
        }
        let mut granted = Vec::new();
        for g in grants {
            if !app.permissions.iter().any(|p| p == g) {
                return Err(format!(
                    "escalada bloqueada: '{g}' não foi declarada no manifesto de {}",
                    app.id
                ));
            }
            if !granted.contains(g) {
                granted.push(g.clone());
            }
        }
        let installed = InstalledApp {
            id: app.id.clone(),
            name: app.name.clone(),
            version: app.version.clone(),
            semver: app.semver.clone(),
            entry: app.entry.clone(),
            publisher_fp: app.publisher_fp.clone(),
            declared: app.permissions.clone(),
            granted,
            limits: app.limits,
            files: app.files.clone(),
            installed_at: now_ms,
        };
        self.apps.insert(app.id.clone(), installed.clone());
        Ok(installed)
    }

    pub fn get(&self, app_id: &str) -> Option<&InstalledApp> {
        self.apps.get(app_id)
    }

    pub fn list(&self) -> Vec<&InstalledApp> {
        self.apps.values().collect()
    }

    pub fn uninstall(&mut self, app_id: &str) -> Result<InstalledApp, String> {
        self.apps
            .remove(app_id)
            .ok_or_else(|| format!("app {app_id} não está instalado"))
    }

    /// Concede uma permissão; só entra se for conhecida E declarada no
    /// manifesto. Negação por padrão vale para toda concessão nova.
    pub fn grant(&mut self, app_id: &str, perm: &str) -> Result<(), String> {
        let app = self
            .apps
            .get_mut(app_id)
            .ok_or_else(|| format!("app {app_id} não está instalado"))?;
        if !is_known_permission(perm) {
            return Err(format!("permissão desconhecida: {perm}"));
        }
        if !app.declared.iter().any(|p| p == perm) {
            return Err(format!(
                "escalada bloqueada: '{perm}' não foi declarada no manifesto de {app_id}"
            ));
        }
        if !app.granted.iter().any(|p| p == perm) {
            app.granted.push(perm.to_string());
        }
        Ok(())
    }

    /// Revoga; idempotente, falha só se o app não existe.
    pub fn revoke(&mut self, app_id: &str, perm: &str) -> Result<(), String> {
        let app = self
            .apps
            .get_mut(app_id)
            .ok_or_else(|| format!("app {app_id} não está instalado"))?;
        app.granted.retain(|p| p != perm);
        Ok(())
    }

    /// A decisão de autorização: concedida AGORA (revogável a qualquer momento).
    pub fn authorize(&self, app_id: &str, perm: &str) -> bool {
        self.apps
            .get(app_id)
            .map(|a| a.granted.iter().any(|p| p == perm))
            .unwrap_or(false)
    }
}

fn validate_installed(app: &InstalledApp) -> Result<(), String> {
    if !valid_id(&app.id) {
        return Err(format!("id persistido inválido: {}", app.id));
    }
    let name = app.name.trim();
    if name.is_empty() || name.chars().count() > APP_NAME_MAX {
        return Err(format!("nome persistido inválido para {}", app.id));
    }
    let semver = SemVer::parse(&app.version)?;
    if semver != app.semver {
        return Err(format!(
            "versão persistida de {} não confere com o semver gravado",
            app.id
        ));
    }
    if !valid_rel_path(&app.entry) {
        return Err(format!("entry persistida inválida em {}", app.id));
    }
    if app.files.is_empty() || app.files.len() > APP_MAX_FILES {
        return Err(format!(
            "número de arquivos persistidos fora da faixa em {}",
            app.id
        ));
    }
    if !app.files.contains_key(&app.entry) {
        return Err(format!("entry ausente dos arquivos de {}", app.id));
    }
    for (path, hash) in &app.files {
        if !valid_rel_path(path) || !valid_hash(hash) {
            return Err(format!("arquivo persistido inválido em {}: {path}", app.id));
        }
    }
    let mut declared = BTreeSet::new();
    for p in &app.declared {
        if !is_known_permission(p) {
            return Err(format!(
                "permissão persistida desconhecida em {}: {p}",
                app.id
            ));
        }
        if !declared.insert(p.as_str()) {
            return Err(format!("permissão declarada duplicada em {}: {p}", app.id));
        }
    }
    let mut granted = BTreeSet::new();
    for p in &app.granted {
        if !declared.contains(p.as_str()) {
            return Err(format!(
                "escalada persistida em {}: '{p}' não foi declarada",
                app.id
            ));
        }
        if !granted.insert(p.as_str()) {
            return Err(format!("permissão concedida duplicada em {}: {p}", app.id));
        }
    }
    if !valid_fp(&app.publisher_fp) {
        return Err(format!("publisher persistido inválido em {}", app.id));
    }
    app.limits.validate()?;
    if app.installed_at < 0 {
        return Err(format!("installed_at negativo em {}", app.id));
    }
    Ok(())
}

// ---------------- orçamento de recursos ----------------

/// Uso acumulado por app: rede em janela deslizante de 24h e armazenamento
/// como saldo. Puro — o host alimenta `now_ms`; nada de relógio escondido.
/// O relógio é MONOTÔNICO por app: `now_ms` menor que o último visto não
/// rebobina a janela — senão um frontend mentiroso renovaria a cota enviando
/// timestamp do passado, e um do futuro descartaria gastos à frente.
#[derive(Debug, Clone, Default)]
pub struct UsageLedger {
    net: BTreeMap<String, Vec<(i64, u64)>>,
    cpu: BTreeMap<String, Vec<(i64, u64)>>,
    storage_used: BTreeMap<String, u64>,
    memory_used: BTreeMap<String, u64>,
    last_now: BTreeMap<String, i64>,
}

impl UsageLedger {
    /// Consome `bytes` do orçamento diário; nega quando estoura a cota.
    pub fn try_consume_net(
        &mut self,
        app_id: &str,
        budget: u64,
        bytes: u64,
        now_ms: i64,
    ) -> Result<(), String> {
        if bytes > budget {
            return Err("pedido maior que o orçamento diário do app".into());
        }
        // Guarda de monotonicidade: só o tempo que avança conta.
        let last = self.last_now.get(app_id).copied();
        let now = match last {
            Some(t) if t > now_ms => t,
            _ => now_ms,
        };
        self.last_now.insert(app_id.to_string(), now);
        let window_start = now - APP_NET_WINDOW_MS;
        let events = self.net.entry(app_id.to_string()).or_default();
        events.retain(|(ts, _)| *ts >= window_start);
        let used: u64 = events.iter().map(|(_, b)| *b).sum();
        if used.saturating_add(bytes) > budget {
            return Err(format!(
                "orçamento de rede do app excedido: {used} bytes usados de {budget} em 24h"
            ));
        }
        events.push((now, bytes));
        if events.len() > APP_NET_EVENTS_MAX {
            // Colapsa os eventos mais antigos num único bucket para não crescer.
            let keep = events.split_off(events.len() - APP_NET_EVENTS_MAX / 2);
            let collapsed: u64 = events.iter().map(|(_, b)| *b).sum();
            let mut merged = vec![(window_start, collapsed)];
            merged.extend(keep);
            *events = merged;
        }
        Ok(())
    }

    /// Crédito/débito no armazenamento do app; delta negativo libera espaço.
    pub fn storage_delta(&mut self, app_id: &str, cap: u64, delta: i64) -> Result<u64, String> {
        let used = self.storage_used.get(app_id).copied().unwrap_or(0);
        let next = if delta >= 0 {
            used.saturating_add(delta as u64)
        } else {
            used.saturating_sub(delta.unsigned_abs())
        };
        if next > cap {
            return Err(format!(
                "cota de armazenamento do app excedida: {next} de {cap} bytes"
            ));
        }
        self.storage_used.insert(app_id.to_string(), next);
        Ok(next)
    }

    pub fn storage_used(&self, app_id: &str) -> u64 {
        self.storage_used.get(app_id).copied().unwrap_or(0)
    }

    /// Consome `ms` do orçamento de CPU por minuto. A janela deslizante usa o
    /// mesmo relógio monotônico da rede: recuar o timestamp não devolve cota.
    pub fn try_consume_cpu(
        &mut self,
        app_id: &str,
        budget_per_min: u64,
        ms: u64,
        now_ms: i64,
    ) -> Result<(), String> {
        if ms > budget_per_min {
            return Err("pedido maior que o orçamento de CPU do app".into());
        }
        let last = self.last_now.get(app_id).copied();
        let now = match last {
            Some(t) if t > now_ms => t,
            _ => now_ms,
        };
        self.last_now.insert(app_id.to_string(), now);
        let window_start = now - APP_CPU_WINDOW_MS;
        let events = self.cpu.entry(app_id.to_string()).or_default();
        events.retain(|(ts, _)| *ts >= window_start);
        let used: u64 = events.iter().map(|(_, b)| *b).sum();
        if used.saturating_add(ms) > budget_per_min {
            return Err(format!(
                "orçamento de CPU do app excedido: {used} ms de {budget_per_min} no último minuto"
            ));
        }
        events.push((now, ms));
        if events.len() > APP_CPU_EVENTS_MAX {
            let keep = events.split_off(events.len() - APP_CPU_EVENTS_MAX / 2);
            let collapsed: u64 = events.iter().map(|(_, b)| *b).sum();
            let mut merged = vec![(window_start, collapsed)];
            merged.extend(keep);
            *events = merged;
        }
        Ok(())
    }

    /// Reserva memória residente; nega acima do teto declarado no manifesto.
    pub fn memory_reserve(&mut self, app_id: &str, cap: u64, bytes: u64) -> Result<u64, String> {
        let used = self.memory_used.get(app_id).copied().unwrap_or(0);
        let next = used.saturating_add(bytes);
        if next > cap {
            return Err(format!("memória do app excedida: {next} de {cap} bytes"));
        }
        self.memory_used.insert(app_id.to_string(), next);
        Ok(next)
    }

    /// Libera memória; nunca deixa o saldo negativo.
    pub fn memory_release(&mut self, app_id: &str, bytes: u64) -> u64 {
        let used = self.memory_used.get(app_id).copied().unwrap_or(0);
        let next = used.saturating_sub(bytes);
        self.memory_used.insert(app_id.to_string(), next);
        next
    }

    pub fn memory_used(&self, app_id: &str) -> u64 {
        self.memory_used.get(app_id).copied().unwrap_or(0)
    }
}
