use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::storage::Store;
use crate::{DistorrentError, Result};

pub const MAGIC: [u8; 4] = *b"DSVT";
/// Versão do CONTAINER (magic + framing + AAD). Fica em 1: alterar aqui muda o
/// AAD e faria todo cofre antigo falhar ao abrir. A evolução do conteúdo é
/// versionada em `StormVaultMeta::data_version`.
pub const FORMAT_VERSION: u16 = 1;
/// Versão do CONTEÚDO. v1 não tinha perfis/reações/pins/read states; o leitor
/// novo aceita v1 porque todos os campos novos têm `serde(default)`.
pub const DATA_VERSION: u16 = 2;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const HKDF_INFO: &[u8] = b"distorrent/stormvault/v1";
const COMPRESS_MIN_GAIN: f64 = 0.15;
pub const DEFAULT_MAX_MESSAGES: usize = 200_000;

/// Chaves que pertencem à CONTA (não ao aparelho). Ficam de fora: `vault.on`,
/// `identity.*`, `imported.*` (slots locais), `notify.ui_alive`, `ui.autostart_*`
/// e `update.*` — todos descrevem ESTE aparelho, não a pessoa.
const SETTINGS_WHITELIST: &[&str] = &[
    "privacy.mode",
    "privacy.proxy_addr",
    "privacy.tor_addr",
    "privacy.encryption",
    "privacy.tor",
    "privacy.udp_discovery",
    "privacy.padding",
    "privacy.obfuscation",
    "privacy.retention_days",
    "privacy.retention_servers",
    "privacy.retention_groups",
    "privacy.retention_dms",
    "media.strip_exif",
    "media.block_executables",
    "cache.cap_mb",
    "stormvault.backup_retention_days",
    "notify.system",
    "notify.preview",
    "notify.policy",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StormVaultHeader {
    pub v: u16,
    pub app: String,
    pub created_ms: i64,
    pub fp: String,
    pub nickname: String,
    pub msg_count: usize,
    pub kdf: String,
    #[serde(default)]
    pub kdf_params: serde_json::Value,
    pub cipher: String,
    pub compressed: bool,
    pub payload_len: u64,
    pub payload_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StormVaultMeta {
    pub app_version: Option<String>,
    pub messages_truncated: bool,
    /// Versão do CONTEÚDO. Ausente em cofres v1 (lidos como 1).
    #[serde(default = "data_version_v1")]
    pub data_version: u16,
}

fn data_version_v1() -> u16 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendRow {
    pub fp: String,
    pub nickname: String,
    pub status: String,
    pub added_at: i64,
    /// Campos de relacionamento entraram no conteúdo v2; v1 lê vazio/zero.
    #[serde(default)]
    pub requested_by: String,
    #[serde(default)]
    pub requested_at: i64,
    #[serde(default)]
    pub blocked_at: i64,
}

/// Estado de leitura por membro. `read_cursors` (legado) entra com `fp` vazio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadStateRow {
    pub conv_id: String,
    #[serde(default)]
    pub fp: String,
    pub last_read_ts: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkRow {
    pub conv_id: String,
    pub name: String,
    pub payload: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PollVoteRow {
    pub poll_id: String,
    pub voter_fp: String,
    pub option_idx: i64,
    pub voted_at: i64,
}

/// Ban e timeout têm a mesma forma; `until_ms` distingue (0 = permanente).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunitySanctionRow {
    pub community_id: String,
    pub fp: String,
    pub reason: String,
    pub actor_fp: String,
    pub created_at: i64,
    #[serde(default)]
    pub until_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelCfgRow {
    pub channel_id: String,
    #[serde(default)]
    pub slowmode_secs: i64,
    #[serde(default)]
    pub nsfw: bool,
    #[serde(default)]
    pub topic_locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerNicknameRow {
    pub community_id: String,
    pub fp: String,
    pub nickname: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupOwnerRow {
    pub conv_id: String,
    pub owner_fp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MentionRow {
    pub msg_id: String,
    pub conv_id: String,
    pub target_fp: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HiddenRow {
    pub msg_id: String,
    pub conv_id: String,
    pub hidden_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityExport {
    pub id: String,
    pub name: String,
    pub owner_fp: String,
    pub created_at: i64,
    pub description: String,
    pub category: String,
    pub icon: String,
    pub channels: Vec<crate::storage::ChannelMetaRow>,
    pub roles: Vec<crate::storage::RoleRow>,
    pub bots: Vec<crate::storage::BotRow>,
    pub members: Vec<(String, String, String)>,
    pub member_roles: Vec<(String, Vec<String>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReputationRow {
    pub fp: String,
    pub trust: String,
    pub score: i32,
    pub reports: u32,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportRow {
    pub id: String,
    pub reporter_fp: String,
    pub target_fp: String,
    pub community_id: String,
    pub reason: String,
    pub status: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupExport {
    pub conv: crate::storage::Conversation,
    pub members: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StormVaultData {
    pub identity: crate::identity::Identity,
    pub secret_hex: Option<String>,
    pub conversations: Vec<crate::storage::Conversation>,
    pub messages: Vec<crate::storage::StoredMessage>,
    pub friends: Vec<FriendRow>,
    pub peers: Vec<crate::storage::PeerRecord>,
    pub communities: Vec<CommunityExport>,
    pub rules: Vec<crate::moderation::ServerRules>,
    pub reputations: Vec<ReputationRow>,
    pub audit: Vec<crate::moderation::AuditEntry>,
    pub reports: Vec<ReportRow>,
    pub groups: Vec<GroupExport>,
    pub settings: Vec<(String, String)>,
    pub meta: StormVaultMeta,
    // ---- conteúdo v2 (todos com `default`: cofre v1 continua abrindo) ----
    /// Perfis sociais (avatar/banner/status/sobre). O DO PRÓPRIO usuário é o
    /// que importa para migrar a conta; os de terceiros são cache e também
    /// viajam porque são inofensivos (vieram do próprio peer assinados).
    #[serde(default)]
    pub profiles: Vec<crate::social::ProfileView>,
    #[serde(default)]
    pub presence: Vec<crate::social::PresenceView>,
    #[serde(default)]
    pub reactions: Vec<crate::social::ReactionRow>,
    #[serde(default)]
    pub message_meta: Vec<crate::social::MsgMetaView>,
    #[serde(default)]
    pub read_states: Vec<ReadStateRow>,
    #[serde(default)]
    pub bookmarks: Vec<BookmarkRow>,
    #[serde(default)]
    pub threads: Vec<crate::social::ThreadRow>,
    #[serde(default)]
    pub polls: Vec<crate::social::PollRow>,
    #[serde(default)]
    pub poll_votes: Vec<PollVoteRow>,
    #[serde(default)]
    pub events: Vec<crate::social::EventRow>,
    #[serde(default)]
    pub emojis: Vec<crate::social::EmojiRow>,
    #[serde(default)]
    pub bans: Vec<CommunitySanctionRow>,
    #[serde(default)]
    pub timeouts: Vec<CommunitySanctionRow>,
    #[serde(default)]
    pub channel_cfg: Vec<ChannelCfgRow>,
    #[serde(default)]
    pub server_nicknames: Vec<ServerNicknameRow>,
    #[serde(default)]
    pub group_owners: Vec<GroupOwnerRow>,
    #[serde(default)]
    pub mentions: Vec<MentionRow>,
    /// Mensagens escondidas SÓ deste usuário ("apagar para mim").
    #[serde(default)]
    pub hidden: Vec<HiddenRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportReport {
    pub fp: String,
    pub nickname: String,
    pub created_ms: i64,
    pub identity_installed: bool,
    pub messages_merged: usize,
    pub message_conflicts: usize,
    pub conversations_added: usize,
    pub friends_merged: usize,
    pub peers_merged: usize,
    pub communities_merged: usize,
    pub rules_merged: usize,
    pub reputations_merged: usize,
    pub audit_merged: usize,
    pub reports_merged: usize,
    pub groups_merged: usize,
    pub settings_imported: usize,
    pub messages_truncated: bool,
    // Contadores do conteúdo v2 (somam no relatório sem quebrar a UI antiga).
    pub profiles_merged: usize,
    pub social_merged: usize,
    pub data_version: u16,
}

pub fn backup_key_for(secret_hex: &str) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"distorrent/stormvault/backup-key/v1");
    h.update(secret_hex.to_lowercase().as_bytes());
    let out = *h.finalize().as_bytes();
    out
}

pub fn collect(
    store: &Store,
    secret_hex: Option<String>,
    max_messages: Option<usize>,
) -> Result<StormVaultData> {
    store.stormvault_collect(secret_hex, max_messages, SETTINGS_WHITELIST)
}

pub fn seal_with_password(data: &StormVaultData, password: &str) -> Result<Vec<u8>> {
    if password.chars().count() < 8 {
        return Err(DistorrentError::Crypto(
            "senha muito curta (mínimo 8 caracteres)".into(),
        ));
    }
    let mut salt = [0u8; SALT_LEN];
    rand::thread_rng().fill_bytes(&mut salt);
    let master = derive_password_key(password, &salt)?;
    let key = hkdf_expand(&master, &salt);
    seal_container(
        data,
        &key,
        &salt,
        "argon2id",
        serde_json::json!({"m": 19_456, "t": 2, "p": 1}),
    )
}

pub fn seal_with_key(data: &StormVaultData, key: &[u8; 32]) -> Result<Vec<u8>> {
    let mut salt = [0u8; SALT_LEN];
    rand::thread_rng().fill_bytes(&mut salt);
    let derived = hkdf_expand(key, &salt);
    seal_container(data, &derived, &salt, "key", serde_json::Value::Null)
}

fn seal_container(
    data: &StormVaultData,
    key: &[u8; 32],
    salt: &[u8; SALT_LEN],
    kdf: &str,
    kdf_params: serde_json::Value,
) -> Result<Vec<u8>> {
    let plain = serde_json::to_vec(data)
        .map_err(|e| DistorrentError::Protocol(format!("serializar cofre: {e}")))?;
    let (body, compressed) = {
        let z = zstd::stream::encode_all(plain.as_slice(), 3).map_err(DistorrentError::Io)?;
        if plain.len() > 4096 && (z.len() as f64) < plain.len() as f64 * (1.0 - COMPRESS_MIN_GAIN) {
            (z, true)
        } else {
            (plain, false)
        }
    };
    let mut nonce = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce);

    let header = StormVaultHeader {
        v: FORMAT_VERSION,
        app: "distorrent".into(),
        created_ms: crate::identity::now_ms(),
        fp: data.identity.fingerprint.clone(),
        nickname: data.identity.nickname.clone(),
        msg_count: data.messages.len(),
        kdf: kdf.into(),
        kdf_params,
        cipher: "chacha20poly1305".into(),
        compressed,
        payload_len: (SALT_LEN + NONCE_LEN + body.len() + 16) as u64,
        payload_hash: blake3_hex(&body),
    };
    let header_json = serde_json::to_vec(&header)
        .map_err(|e| DistorrentError::Protocol(format!("serializar header: {e}")))?;

    let cipher = ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(key));
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &body,
                aad: &aad_bytes(&header_json),
            },
        )
        .map_err(|_| DistorrentError::Crypto("falha ao cifrar cofre".into()))?;

    let payload = [salt.as_ref(), nonce.as_ref(), ct.as_slice()].concat();
    let mut out = Vec::with_capacity(4 + 2 + 4 + header_json.len() + payload.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_be_bytes());
    out.extend_from_slice(&(header_json.len() as u32).to_be_bytes());
    out.extend_from_slice(&header_json);
    out.extend_from_slice(&payload);
    Ok(out)
}

fn aad_bytes(header_json: &[u8]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(10 + header_json.len());
    aad.extend_from_slice(&MAGIC);
    aad.extend_from_slice(&FORMAT_VERSION.to_be_bytes());
    aad.extend_from_slice(&(header_json.len() as u32).to_be_bytes());
    aad.extend_from_slice(header_json);
    aad
}

pub fn read_header(bytes: &[u8]) -> Result<StormVaultHeader> {
    let (header_json, _payload) = split_container(bytes)?;
    serde_json::from_slice(&header_json)
        .map_err(|e| DistorrentError::Protocol(format!("header inválido: {e}")))
}

fn split_container(bytes: &[u8]) -> Result<(&[u8], &[u8])> {
    if bytes.len() < 4 + 2 + 4 || bytes[..4] != MAGIC {
        return Err(DistorrentError::Protocol(
            "não é um cofre .stormvault".into(),
        ));
    }
    let version = u16::from_be_bytes([bytes[4], bytes[5]]);
    if version > FORMAT_VERSION {
        return Err(DistorrentError::Protocol(format!(
            "cofre versão {version} — atualize o app (formato mais novo)"
        )));
    }
    let hdr_len = u32::from_be_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
    let hdr_end = 10usize
        .checked_add(hdr_len)
        .ok_or_else(|| DistorrentError::Protocol("cofre corrompido (header gigante)".into()))?;
    if bytes.len() < hdr_end + SALT_LEN + NONCE_LEN + 16 {
        return Err(DistorrentError::Protocol(
            "cofre corrompido (truncado)".into(),
        ));
    }
    Ok((&bytes[10..hdr_end], &bytes[hdr_end..]))
}

pub fn open_with_password(bytes: &[u8], password: &str) -> Result<StormVaultData> {
    let (header_json, payload) = split_container(bytes)?;
    let header: StormVaultHeader = serde_json::from_slice(&header_json)
        .map_err(|e| DistorrentError::Protocol(format!("header inválido: {e}")))?;
    verify_container_shape(&header, &payload)?;
    if header.kdf != "argon2id" {
        return Err(DistorrentError::Crypto(
            "cofre foi selado com chave de backup — restaure pelo app já desbloqueado".into(),
        ));
    }
    let (salt, rest) = payload.split_at(SALT_LEN);
    let (m, t, p) = kdf_params_from(&header)?;
    let master = derive_password_key_with_params(password, salt, m, t, p)?;
    let key = hkdf_expand(&master, salt);
    open_payload(&header, &key, rest, &header_json)
}

pub fn open_with_key(bytes: &[u8], key: &[u8; 32]) -> Result<StormVaultData> {
    let (header_json, payload) = split_container(bytes)?;
    let header: StormVaultHeader = serde_json::from_slice(&header_json)
        .map_err(|e| DistorrentError::Protocol(format!("header inválido: {e}")))?;
    verify_container_shape(&header, &payload)?;
    if header.kdf != "key" {
        return Err(DistorrentError::Crypto(
            "cofre protegido por senha — informe a senha".into(),
        ));
    }
    let (salt, rest) = payload.split_at(SALT_LEN);
    let derived = hkdf_expand(key, salt);
    open_payload(&header, &derived, rest, &header_json)
}

fn open_payload(
    header: &StormVaultHeader,
    key: &[u8; 32],
    nonce_and_ct: &[u8],
    header_json: &[u8],
) -> Result<StormVaultData> {
    let (nonce, ct) = nonce_and_ct.split_at(NONCE_LEN);
    let cipher = ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(key));
    let body = cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ct,
                aad: &aad_bytes(header_json),
            },
        )
        .map_err(|_| DistorrentError::Crypto("senha incorreta ou cofre adulterado".into()))?;
    if header.payload_hash != blake3_hex(&body) {
        return Err(DistorrentError::Protocol(
            "cofre adulterado (hash do conteúdo não confere)".into(),
        ));
    }
    let plain = if header.compressed {
        zstd::stream::decode_all(body.as_slice()).map_err(DistorrentError::Io)?
    } else {
        body
    };
    let data: StormVaultData = serde_json::from_slice(&plain)
        .map_err(|e| DistorrentError::Protocol(format!("conteúdo do cofre inválido: {e}")))?;
    validate_identity_binding(header, &data)?;
    Ok(data)
}

/// Fecha a falha da "identidade vitrine": um arquivo com senha conhecida podia
/// trazer a pubkey de outra pessoa e fingerprint inventado. Aqui a pubkey tem de
/// derivar o MESMO fingerprint do header e do payload, e o segredo (quando
/// presente) tem de derivar a mesma pubkey. Recusar aqui vale para senha e para
/// chave de backup.
fn validate_identity_binding(header: &StormVaultHeader, data: &StormVaultData) -> Result<()> {
    validate_identity_binding_inner(&header.fp, data)
}

fn validate_identity_binding_inner(header_fp: &str, data: &StormVaultData) -> Result<()> {
    let id = &data.identity;
    if header_fp != id.fingerprint {
        return Err(DistorrentError::Protocol(
            "cofre adulterado: header descreve outra identidade".into(),
        ));
    }
    if !id.pubkey_hex.trim().is_empty() {
        let fp_da_pubkey = crate::identity::fingerprint_of_pubkey_hex(&id.pubkey_hex);
        if fp_da_pubkey != id.fingerprint {
            return Err(DistorrentError::Protocol(
                "cofre adulterado: fingerprint não corresponde à pubkey da identidade".into(),
            ));
        }
    }
    if let Some(secret) = data.secret_hex.as_deref() {
        let kp = crate::identity::Keypair::from_secret_hex(secret)?;
        // A chave privada não pode "apontar" para outra pubkey/fingerprint —
        // era assim que um cofre com senha montava identidade vitrine.
        if kp.fingerprint() != id.fingerprint
            || (!id.pubkey_hex.trim().is_empty()
                && !kp.public_hex().eq_ignore_ascii_case(&id.pubkey_hex))
        {
            return Err(DistorrentError::Protocol(
                "cofre adulterado: chave privada não corresponde à identidade".into(),
            ));
        }
    }
    Ok(())
}

fn verify_container_shape(header: &StormVaultHeader, payload: &[u8]) -> Result<()> {
    if header.payload_len != payload.len() as u64 {
        return Err(DistorrentError::Protocol(
            "cofre truncado ou colado (tamanho não confere com o header)".into(),
        ));
    }
    Ok(())
}

pub fn import_with_password(store: &Store, bytes: &[u8], password: &str) -> Result<ImportReport> {
    let data = open_with_password(bytes, password)?;
    let installing = store.load_identity().is_none();
    if installing {
        let secret = data.secret_hex.clone().ok_or_else(|| {
            DistorrentError::Protocol(
                "cofre sem chave privada — não dá para instalar a identidade".into(),
            )
        })?;
        let blob = crate::vault::seal_secret(&secret, password)?;
        store.save_identity(&data.identity, &hex::encode(&blob))?;
        store.kv_set("vault.on", "1")?;
    }
    let mut report = import_merge_only(store, &data)?;
    if installing {
        report.identity_installed = true;
    }
    Ok(report)
}

pub fn import_merge_only(store: &Store, data: &StormVaultData) -> Result<ImportReport> {
    // Defesa em profundidade: `open_payload` já checou contra o header, mas
    // `import_merge_only` também é chamado com dados já abertos e a identidade
    // tem de estar internamente coerente de qualquer forma.
    validate_identity_binding_inner(&data.identity.fingerprint, data)?;
    let mut report = ImportReport {
        fp: data.identity.fingerprint.clone(),
        nickname: data.identity.nickname.clone(),
        created_ms: crate::identity::now_ms(),
        identity_installed: false,
        messages_merged: 0,
        message_conflicts: 0,
        conversations_added: 0,
        friends_merged: 0,
        peers_merged: 0,
        communities_merged: 0,
        rules_merged: 0,
        reputations_merged: 0,
        audit_merged: 0,
        reports_merged: 0,
        groups_merged: 0,
        settings_imported: 0,
        messages_truncated: data.meta.messages_truncated,
        profiles_merged: 0,
        social_merged: 0,
        data_version: data.meta.data_version,
    };
    let Some(local) = store.load_identity() else {
        return Err(DistorrentError::Protocol(
            "nenhuma conta neste device — importe o cofre completo (com identidade)".into(),
        ));
    };
    if local.fingerprint != data.identity.fingerprint {
        return Err(DistorrentError::Protocol(format!(
            "cofre de outra conta ({}) — este device usa {}",
            data.identity.fingerprint, local.fingerprint
        )));
    }
    store.stormvault_merge(data, &mut report)?;
    Ok(report)
}

fn derive_password_key(password: &str, salt: &[u8]) -> Result<[u8; 32]> {
    derive_password_key_with_params(password, salt, 19_456, 2, 1)
}

fn kdf_params_from(header: &StormVaultHeader) -> Result<(u32, u32, u32)> {
    let v = &header.kdf_params;
    let m = v.get("m").and_then(|x| x.as_u64()).unwrap_or(19_456) as u32;
    let t = v.get("t").and_then(|x| x.as_u64()).unwrap_or(2) as u32;
    let p = v.get("p").and_then(|x| x.as_u64()).unwrap_or(1) as u32;
    if !(1_024..=262_144).contains(&m) || !(1..=10).contains(&t) || !(1..=8).contains(&p) {
        return Err(DistorrentError::Crypto(
            "cofre com parâmetros KDF fora do suportado — atualize o app".into(),
        ));
    }
    Ok((m, t, p))
}

fn derive_password_key_with_params(
    password: &str,
    salt: &[u8],
    m: u32,
    t: u32,
    p: u32,
) -> Result<[u8; 32]> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let params = Params::new(m, t, p, Some(32))
        .map_err(|e| DistorrentError::Crypto(format!("argon2 params: {e}")))?;
    let a2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut okm = [0u8; 32];
    a2.hash_password_into(password.as_bytes(), salt, &mut okm)
        .map_err(|e| DistorrentError::Crypto(format!("argon2: {e}")))?;
    Ok(okm)
}

fn hkdf_expand(master: &[u8; 32], salt: &[u8]) -> [u8; 32] {
    use hkdf::Hkdf;
    use sha2::Sha256;
    let hk = Hkdf::<Sha256>::new(Some(salt), master);
    let mut okm = [0u8; 32];
    let _ = hk.expand(HKDF_INFO, &mut okm);
    okm
}

fn blake3_hex(bytes: &[u8]) -> String {
    hex::encode(blake3::hash(bytes).as_bytes())
}

pub fn backup_file_name(unix_ms: i64) -> String {
    format!("stormvault-{unix_ms}.stormvault")
}

/// Teto do cabeçalho JSON; evita alocar um tamanho absurdo vindo do arquivo.
const MAX_HEADER_LEN: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFileInfo {
    pub name: String,
    pub created_ms: i64,
    pub bytes: u64,
    /// Motivo curto quando o container não passa na checagem estrutural.
    pub problem: Option<String>,
}

/// Confere o container sem a chave: magic, versão, cabeçalho e tamanho exato.
/// O hash autenticado do conteúdo só pode ser verificado na restauração.
pub fn inspect_backup_file(path: &std::path::Path) -> Result<StormVaultHeader> {
    use std::io::Read;
    let bytes = std::fs::metadata(path)?.len();
    let mut f = std::fs::File::open(path)?;
    let mut head = [0u8; 10];
    f.read_exact(&mut head)
        .map_err(|_| DistorrentError::Protocol("cofre truncado (cabeçalho incompleto)".into()))?;
    if head[..4] != MAGIC {
        return Err(DistorrentError::Protocol(
            "não é um cofre .stormvault".into(),
        ));
    }
    let version = u16::from_be_bytes([head[4], head[5]]);
    if version > FORMAT_VERSION {
        return Err(DistorrentError::Protocol(format!(
            "cofre versão {version} — atualize o app (formato mais novo)"
        )));
    }
    let hdr_len = u32::from_be_bytes([head[6], head[7], head[8], head[9]]) as usize;
    if hdr_len == 0 || hdr_len > MAX_HEADER_LEN {
        return Err(DistorrentError::Protocol(
            "cabeçalho inválido (tamanho)".into(),
        ));
    }
    let mut header_json = vec![0u8; hdr_len];
    f.read_exact(&mut header_json)
        .map_err(|_| DistorrentError::Protocol("cofre truncado (cabeçalho incompleto)".into()))?;
    let header: StormVaultHeader = serde_json::from_slice(&header_json)
        .map_err(|e| DistorrentError::Protocol(format!("header inválido: {e}")))?;
    validate_header_for_listing(&header)?;
    let expected = 10u64
        .checked_add(hdr_len as u64)
        .and_then(|n| n.checked_add(header.payload_len))
        .ok_or_else(|| DistorrentError::Protocol("cabeçalho inválido (tamanho)".into()))?;
    if expected != bytes {
        return Err(DistorrentError::Protocol(
            "cofre truncado ou colado (tamanho não confere com o header)".into(),
        ));
    }
    Ok(header)
}

fn validate_header_for_listing(header: &StormVaultHeader) -> Result<()> {
    if header.app != "distorrent" {
        return Err(DistorrentError::Protocol(
            "cabeçalho de outro aplicativo".into(),
        ));
    }
    if header.cipher != "chacha20poly1305" {
        return Err(DistorrentError::Protocol("cifra desconhecida".into()));
    }
    if !matches!(header.kdf.as_str(), "argon2id" | "key") {
        return Err(DistorrentError::Protocol("KDF desconhecida".into()));
    }
    if header.payload_len < (SALT_LEN + NONCE_LEN + 16) as u64 {
        return Err(DistorrentError::Protocol("carga menor que o mínimo".into()));
    }
    let hash_ok = header.payload_hash.len() == 64
        && header.payload_hash.bytes().all(|b| b.is_ascii_hexdigit());
    if !hash_ok {
        return Err(DistorrentError::Protocol(
            "hash do conteúdo ausente ou inválido".into(),
        ));
    }
    Ok(())
}

pub fn list_backup_files(dir: &std::path::Path) -> Vec<BackupFileInfo> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("stormvault-") || !name.ends_with(".stormvault") {
            continue;
        }
        let Ok(ts): std::result::Result<i64, std::num::ParseIntError> = name
            .trim_start_matches("stormvault-")
            .trim_end_matches(".stormvault")
            .parse()
        else {
            continue;
        };
        let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let problem = inspect_backup_file(&entry.path())
            .err()
            .map(|e| e.to_string());
        out.push(BackupFileInfo {
            name,
            created_ms: ts,
            bytes,
            problem,
        });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.created_ms));
    out
}

pub fn prune_backup_files(
    dir: &std::path::Path,
    retention_days: i64,
    now_ms: i64,
) -> Result<usize> {
    let days = retention_days.clamp(1, 3650);
    let cutoff = now_ms - days * 86_400_000;
    let files = list_backup_files(dir);
    let mut removed = 0;
    for (i, info) in files.iter().enumerate() {
        if i < 2 {
            continue;
        }
        if info.created_ms < cutoff && std::fs::remove_file(dir.join(&info.name)).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Digest do arquivo de backup inteiro (blake3). Detecção incremental: dois
/// cofres com o mesmo digest têm o MESMO conteúdo byte-a-byte — a criação de
/// um novo backup pode pular a cópia sem reescrever o formato do container.
pub fn backup_file_digest(path: &std::path::Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(hex::encode(blake3::hash(&bytes).as_bytes()))
}

/// Procura um backup existente no diretório com o mesmo digest, ignorando o
/// arquivo de origem. Devolve o nome do gêmeo, se houver.
pub fn find_identical_backup(
    dir: &std::path::Path,
    digest: &str,
    exclude_name: &str,
) -> Option<String> {
    let rd = std::fs::read_dir(dir).ok()?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == exclude_name
            || !name.starts_with("stormvault-")
            || !name.ends_with(".stormvault")
        {
            continue;
        }
        if let Ok(d) = backup_file_digest(&entry.path()) {
            if d.eq_ignore_ascii_case(digest) {
                return Some(name);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Store;

    fn sample_data(store: &Store) -> StormVaultData {
        // A chave privada TEM de ser a da identidade: o cofre recusa um segredo
        // que não derive a pubkey do payload (identidade vitrine).
        let secret = store.load_secret_hex();
        collect(store, secret, None).unwrap()
    }

    fn seeded_store() -> Store {
        let store = Store::open_in_memory().unwrap();
        let kp = crate::identity::Keypair::generate();
        let identity = kp.identity("tester");
        store.save_identity(&identity, &kp.secret_hex()).unwrap();
        let conv = store
            .ensure_dm_conversation(&identity.fingerprint, "aabbccddeeff", "amigo")
            .unwrap();
        let env = crate::protocol::MessageEnvelope::new(&kp, &conv.id, "histórico portável");
        store.insert_message(&env, "out", "sent").unwrap();
        store
            .set_friend("aabbccddeeff", "amigo", "accepted")
            .unwrap();
        store
    }

    #[test]
    fn roundtrip_com_senha() {
        let store = seeded_store();
        let secret = store.load_secret_hex().unwrap();
        let data = sample_data(&store);
        let sealed = seal_with_password(&data, "senha-forte-123").unwrap();
        assert_eq!(&sealed[..4], &MAGIC[..]);
        assert_eq!(u16::from_be_bytes([sealed[4], sealed[5]]), 1);
        let opened = open_with_password(&sealed, "senha-forte-123").unwrap();
        assert_eq!(opened.identity.fingerprint, data.identity.fingerprint);
        assert_eq!(opened.messages.len(), 1);
        assert_eq!(opened.messages[0].body, "histórico portável");
        assert_eq!(opened.secret_hex.as_deref(), Some(secret.as_str()));
        assert!(!sealed.windows(16).any(|w| w == [0xabu8; 16]));
    }

    #[test]
    fn header_legivel_sem_senha() {
        let store = seeded_store();
        let data = sample_data(&store);
        let sealed = seal_with_password(&data, "senha-forte-123").unwrap();
        let h = read_header(&sealed).unwrap();
        assert_eq!(h.fp, data.identity.fingerprint);
        assert_eq!(h.nickname, "tester");
        assert_eq!(h.msg_count, 1);
        assert_eq!(h.v, 1);
    }

    #[test]
    fn senha_errada_falha() {
        let store = seeded_store();
        let sealed = seal_with_password(&sample_data(&store), "correta123").unwrap();
        assert!(open_with_password(&sealed, "errada123").is_err());
    }

    #[test]
    fn tamper_no_payload_e_no_header_falham() {
        let store = seeded_store();
        let sealed = seal_with_password(&sample_data(&store), "senha12345").unwrap();
        let mut bad = sealed.clone();
        let mid = bad.len() / 2;
        bad[mid] ^= 0xFF;
        assert!(open_with_password(&bad, "senha12345").is_err());
        let mut bad2 = sealed;
        bad2[12] ^= 0x01;
        assert!(open_with_password(&bad2, "senha12345").is_err());
    }

    #[test]
    fn arquivo_truncado_ou_lixo_falha_rapido() {
        let store = seeded_store();
        let sealed = seal_with_password(&sample_data(&store), "senha12345").unwrap();
        assert!(open_with_password(&sealed[..sealed.len() - 10], "senha12345").is_err());
        let mut junk = vec![0u8; 200];
        junk[..4].copy_from_slice(&MAGIC);
        assert!(read_header(&junk).is_err());
        assert!(open_with_password(b"nao e um cofre", "senha12345").is_err());
    }

    #[test]
    fn listagem_sinaliza_container_truncado_sem_esconder_arquivo() {
        let store = seeded_store();
        let key = backup_key_for(&"ab".repeat(32));
        let sealed = seal_with_key(&sample_data(&store), &key).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let ok = backup_file_name(1_800_000_000_000);
        let truncated = backup_file_name(1_800_000_000_001);
        std::fs::write(dir.path().join(&ok), &sealed).unwrap();
        std::fs::write(dir.path().join(&truncated), &sealed[..sealed.len() - 10]).unwrap();

        let files = list_backup_files(dir.path());
        assert_eq!(files.len(), 2, "arquivo inválido continua visível");
        let ok_info = files.iter().find(|f| f.name == ok).unwrap();
        assert_eq!(ok_info.problem, None);
        let bad_info = files.iter().find(|f| f.name == truncated).unwrap();
        assert!(bad_info
            .problem
            .as_deref()
            .unwrap_or("")
            .contains("truncado"));
        assert!(open_with_key(&sealed[..sealed.len() - 10], &key).is_err());

        // Sem a chave a listagem valida o container, não o ciphertext. Um byte
        // trocado no payload passa na lista e é recusado na restauração.
        let mut tampered = sealed.clone();
        let mid = tampered.len() / 2;
        tampered[mid] ^= 0xFF;
        let name = backup_file_name(1_800_000_000_002);
        std::fs::write(dir.path().join(&name), &tampered).unwrap();
        let files = list_backup_files(dir.path());
        assert!(files
            .iter()
            .find(|f| f.name == name)
            .unwrap()
            .problem
            .is_none());
        assert!(open_with_key(&tampered, &key).is_err());
    }

    #[test]
    fn versao_futura_rejeitada() {
        let store = seeded_store();
        let mut sealed = seal_with_password(&sample_data(&store), "senha12345").unwrap();
        sealed[5] = 0x63;
        assert!(open_with_password(&sealed, "senha12345")
            .unwrap_err()
            .to_string()
            .contains("atualize"));
    }

    #[test]
    fn modo_key_backup_roundtrip_e_dominio_separado() {
        let store = seeded_store();
        let data = sample_data(&store);
        let key = backup_key_for(&"ab".repeat(32));
        let sealed = seal_with_key(&data, &key).unwrap();
        let opened = open_with_key(&sealed, &key).unwrap();
        assert_eq!(opened.identity.fingerprint, data.identity.fingerprint);
        let wrong = backup_key_for("outra");
        assert!(open_with_key(&sealed, &wrong).is_err());
        let pass_sealed = seal_with_password(&data, "senha12345").unwrap();
        assert!(open_with_key(&pass_sealed, &key).is_err());
        assert!(open_with_password(&sealed, "senha12345").is_err());
    }

    #[test]
    fn import_mescla_sem_perder_recentes() {
        let a = seeded_store();
        let data = sample_data(&a);
        let b = Store::open_in_memory().unwrap();
        b.save_identity(&data.identity, "x").unwrap();
        let kp = crate::identity::Keypair::from_secret_hex("cd".repeat(32).as_str()).unwrap();
        let conv_b = b
            .ensure_dm_conversation(&data.identity.fingerprint, "aabbccddeeff", "amigo")
            .unwrap();
        let env_local = crate::protocol::MessageEnvelope::new(&kp, &conv_b.id, "msg local nova");
        b.insert_message(&env_local, "out", "sent").unwrap();
        let mut clash = crate::protocol::MessageEnvelope::new(&kp, &conv_b.id, "versão local de B");
        clash.id = data.messages[0].id.clone();
        b.insert_message(&clash, "out", "sent").unwrap();

        let report = import_merge_only(&b, &data).unwrap();
        assert_eq!(report.messages_merged, 0);
        assert_eq!(report.message_conflicts, 1);
        let msgs = b.list_messages(&conv_b.id, 100).unwrap();
        assert_eq!(msgs.len(), 2);
        assert!(msgs.iter().any(|m| m.body == "msg local nova"));
        assert!(msgs.iter().any(|m| m.body == "versão local de B"));
        assert!(!msgs.iter().any(|m| m.body == "histórico portável"));
    }

    #[test]
    fn import_em_device_limpo_instala_identidade() {
        let a = seeded_store();
        let data = sample_data(&a);
        let sealed = seal_with_password(&data, "senha-forte-123").unwrap();

        let b = Store::open_in_memory().unwrap();
        let report = import_with_password(&b, &sealed, "senha-forte-123").unwrap();
        assert!(report.identity_installed);
        assert_eq!(report.messages_merged, 1);
        assert_eq!(b.kv_get("vault.on").as_deref(), Some("1"));
        let blob_hex = b.load_secret_hex().unwrap();
        let secret =
            crate::vault::open_sealed(&hex::decode(&blob_hex).unwrap(), "senha-forte-123").unwrap();
        assert_eq!(secret, data.secret_hex.unwrap());
        let identity = b.load_identity().unwrap();
        let convs = b.list_conversations().unwrap();
        assert_eq!(convs.len(), 1);
        let msgs = b.list_messages(&convs[0].id, 100).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].body, "histórico portável");
        let _ = identity;
    }

    #[test]
    fn import_conta_diferente_recusado() {
        let a = seeded_store();
        let mut data = sample_data(&a);
        data.identity.fingerprint = "00000000ffff".into();
        let b = seeded_store();
        assert!(import_merge_only(&b, &data).is_err());
    }

    #[test]
    fn export_sem_chave_nao_instala_em_device_limpo() {
        let a = seeded_store();
        let data = collect(&a, None, None).unwrap();
        let b = Store::open_in_memory().unwrap();
        assert!(import_merge_only(&b, &data).is_err());
    }

    #[test]
    fn compressao_reduz_historico_grande() {
        let store = Store::open_in_memory().unwrap();
        let kp = crate::identity::Keypair::generate();
        let identity = kp.identity("bulk");
        store.save_identity(&identity, &kp.secret_hex()).unwrap();
        let conv = store
            .ensure_dm_conversation(&identity.fingerprint, "aabbccddeeff", "amigo")
            .unwrap();
        for i in 0..200 {
            let env = crate::protocol::MessageEnvelope::new(
                &kp,
                &conv.id,
                &format!("mensagem repetitiva número {i} do histórico para comprimir"),
            );
            store.insert_message(&env, "in", "ok").unwrap();
        }
        let data = collect(&store, None, None).unwrap();
        let sealed = seal_with_password(&data, "senha12345").unwrap();
        let h = read_header(&sealed).unwrap();
        assert!(h.compressed, "histórico grande deve comprimir");
        let plain = serde_json::to_vec(&data).unwrap();
        assert!(sealed.len() < plain.len());
        let opened = open_with_password(&sealed, "senha12345").unwrap();
        assert_eq!(opened.messages.len(), 200);
    }

    #[test]
    fn backup_file_name_formatavel() {
        assert!(backup_file_name(123).ends_with("123.stormvault"));
    }

    #[test]
    fn digest_incremental_detecta_cofres_iguais_e_diferentes() {
        let store = seeded_store();
        let key = backup_key_for(&"cd".repeat(32));
        let sealed = seal_with_key(&sample_data(&store), &key).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let a = backup_file_name(1_800_000_000_010);
        let b = backup_file_name(1_800_000_000_011);
        std::fs::write(dir.path().join(&a), &sealed).unwrap();
        // Mesmo conteúdo com nome diferente: digest igual e gêmeo encontrado.
        std::fs::write(dir.path().join(&b), &sealed).unwrap();
        let digest = backup_file_digest(&dir.path().join(&a)).unwrap();
        assert_eq!(
            find_identical_backup(dir.path(), &digest, &a).as_deref(),
            Some(b.as_str())
        );
        // Conteúdo alterado: nenhum gêmeo.
        let mut tampered = sealed.clone();
        let mid = tampered.len() / 2;
        tampered[mid] ^= 0xFF;
        let c = backup_file_name(1_800_000_000_012);
        std::fs::write(dir.path().join(&c), &tampered).unwrap();
        let digest_c = backup_file_digest(&dir.path().join(&c)).unwrap();
        assert_ne!(digest_c, digest);
        assert_eq!(find_identical_backup(dir.path(), &digest_c, &c), None);
        // "a" é gêmeo legítimo de "b" (mesmo conteúdo); a exclusão de "b"
        // não pode achar "b" a si mesmo, mas acha "a".
        assert_eq!(
            find_identical_backup(dir.path(), &digest, &b).as_deref(),
            Some(a.as_str())
        );
        // Com só "a" no diretório e ele mesmo excluído, nada é achado.
        std::fs::remove_file(dir.path().join(&b)).unwrap();
        std::fs::remove_file(dir.path().join(&c)).unwrap();
        assert_eq!(find_identical_backup(dir.path(), &digest, &a), None);
    }
}
