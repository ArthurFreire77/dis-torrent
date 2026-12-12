//! Registro de dispositivos da identidade local: lista de aparelhos, código de
//! pareamento de uso único, revogação, renovação de sessão e presença por
//! dispositivo. Persiste no KV existente (kv_get/kv_set), sem schema novo.
//!
//! O transporte do código (QR/manual) é da casca: aqui o código só é criado,
//! verificado e queimado. O segredo do código nunca é persistido em claro.

use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::identity::{fingerprint_matches, now_ms, Keypair};
use crate::storage::Store;
use crate::{DistorrentError, Result};

/// Sessão de dispositivo vale o mesmo prazo da presença por identidade.
pub const DEVICE_SESSION_TTL_MS: i64 = 90_000;
/// Presença entre aparelhos: precisa renovar antes do TTL de 90 s para uma
/// sessão viva não sumir, mas sem gravar um evento a cada heartbeat de 30 s.
pub const DEVICE_PRESENCE_SYNC_MIN_INTERVAL_MS: i64 = 60_000;
pub const PAIRING_GRANT_TTL_MS: i64 = 10 * 60 * 1000;
pub const MAX_DEVICES: usize = 16;
pub const PRESENCE_STATUSES: [&str; 4] = ["online", "idle", "dnd", "offline"];
pub const REGISTRY_SIGN_DOMAIN: &[u8] = b"distorrent/device-registry/v1";

const KV_REGISTRY: &str = "devices.registry";
const KV_GRANT_PREFIX: &str = "devices.grant.";
const KV_PRESENCE_PREFIX: &str = "devices.presence.";
const KV_PRESENCE_SYNC: &str = "devices.presence.sync.";
const KV_PRESENCE_APPLIED: &str = "devices.presence.applied.";
const KV_PRESENCE_LOG: &str = "devices.presence.log.";
const GRANT_ID_BYTES: usize = 8;
const CODE_SECRET_BYTES: usize = 24;
const NAME_MAX: usize = 64;
const SESSION_ID_MAX: usize = 128;
const REASON_MAX: usize = 200;

fn err(msg: &str) -> DistorrentError {
    DistorrentError::Protocol(msg.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    pub owner_fp: String,
    pub device_pubkey_hex: String,
    pub added_at: i64,
    pub last_seen: i64,
    pub revoked_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PairingGrant {
    pub grant_id: String,
    pub owner_fp: String,
    pub device_id: String,
    pub device_pubkey_hex: String,
    /// blake3 do código; o código em claro nunca é persistido.
    pub code_hash: String,
    pub created_ms: i64,
    pub exp_ms: i64,
    pub used_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignedDeviceRegistry {
    pub registry_json: String,
    pub identity_fingerprint: String,
    pub identity_pubkey_hex: String,
    pub sig_hex: String,
    pub exported_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DevicePresence {
    pub fp: String,
    pub device_id: String,
    pub session_id: String,
    pub status: String,
    pub updated_at: i64,
}

/// Último anúncio que virou evento de sincronização, para não gravar um
/// evento a cada heartbeat de 30 s.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PresenceSyncStamp {
    session_id: String,
    status: String,
    updated_at: i64,
}

/// Timestamp da origem do último evento aplicado. O carimbo exibido é o
/// recebimento local, então relógios diferentes não matam a sessão.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PresenceAppliedStamp {
    session_id: String,
    status: String,
    source_updated_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AggregatedPresence {
    pub fp: String,
    pub status: String,
    pub devices: Vec<DevicePresence>,
}

/// Id estável: deriva da identidade + chave pública do aparelho, não de contador.
pub fn device_id_for(owner_fp: &str, device_pubkey_hex: &str) -> String {
    let mut h = blake3::Hasher::new();
    h.update(owner_fp.as_bytes());
    h.update(device_pubkey_hex.as_bytes());
    hex::encode(h.finalize().as_bytes())[..16].to_string()
}

fn valid_id_part(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= SESSION_ID_MAX
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn valid_pubkey_hex(s: &str) -> bool {
    s.len() == 64 && hex::decode(s).map(|b| b.len() == 32).unwrap_or(false)
}

/// Comparação em tempo constante para hashes de código.
fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

fn status_rank(status: &str) -> i32 {
    match status {
        "dnd" => 3,
        "online" => 2,
        "idle" => 1,
        _ => 0,
    }
}

impl Store {
    fn registry_load(&self) -> Vec<DeviceInfo> {
        self.kv_get(KV_REGISTRY)
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn registry_save(&self, devices: &[DeviceInfo]) -> Result<()> {
        let json = serde_json::to_string(devices)
            .map_err(|e| err(&format!("serializar registro de dispositivos: {e}")))?;
        self.kv_set(KV_REGISTRY, &json)
    }

    pub fn device_list(&self) -> Vec<DeviceInfo> {
        self.registry_load()
    }

    pub fn device_get(&self, device_id: &str) -> Option<DeviceInfo> {
        self.registry_load()
            .into_iter()
            .find(|d| d.device_id == device_id)
    }

    pub fn device_is_revoked(&self, device_id: &str) -> bool {
        self.device_get(device_id)
            .map(|d| d.revoked_at.is_some())
            .unwrap_or(false)
    }

    /// Registra (ou atualiza) um aparelho. Aparelho revogado não reentra: é
    /// preciso removê-lo explicitamente antes de um novo pareamento.
    pub fn device_register(
        &self,
        owner_fp: &str,
        name: &str,
        device_pubkey_hex: &str,
    ) -> Result<DeviceInfo> {
        if owner_fp.is_empty() {
            return Err(err("identidade sem fingerprint"));
        }
        if !valid_pubkey_hex(device_pubkey_hex) {
            return Err(err("chave pública do dispositivo inválida"));
        }
        let name = name.trim();
        if name.is_empty() {
            return Err(err("dê um nome ao dispositivo"));
        }
        let name: String = name.chars().take(NAME_MAX).collect();
        let device_id = device_id_for(owner_fp, device_pubkey_hex);
        let mut devices = self.registry_load();
        if let Some(existing) = devices.iter_mut().find(|d| d.device_id == device_id) {
            if existing.revoked_at.is_some() {
                return Err(err("dispositivo revogado não pode concluir o pareamento"));
            }
            existing.name = name;
            existing.last_seen = now_ms();
            let out = existing.clone();
            self.registry_save(&devices)?;
            return Ok(out);
        }
        let active = devices.iter().filter(|d| d.revoked_at.is_none()).count();
        if active >= MAX_DEVICES {
            return Err(err("limite de dispositivos atingido — remova um antes"));
        }
        let now = now_ms();
        let info = DeviceInfo {
            device_id,
            name: name.to_string(),
            owner_fp: owner_fp.to_string(),
            device_pubkey_hex: device_pubkey_hex.to_string(),
            added_at: now,
            last_seen: now,
            revoked_at: None,
        };
        devices.push(info.clone());
        self.registry_save(&devices)?;
        Ok(info)
    }

    pub fn device_remove(&self, device_id: &str) -> Result<()> {
        let mut devices = self.registry_load();
        let before = devices.len();
        devices.retain(|d| d.device_id != device_id);
        if devices.len() == before {
            return Err(err("dispositivo não encontrado"));
        }
        self.registry_save(&devices)?;
        self.device_presence_drop_by_device(device_id)
    }

    pub fn device_revoke(&self, device_id: &str, reason: &str) -> Result<DeviceInfo> {
        let mut devices = self.registry_load();
        let Some(entry) = devices.iter_mut().find(|d| d.device_id == device_id) else {
            return Err(err("dispositivo não encontrado"));
        };
        if entry.revoked_at.is_none() {
            entry.revoked_at = Some(now_ms());
            let reason = reason.chars().take(REASON_MAX).collect::<String>();
            tracing::warn!(device_id = %device_id, motivo = %reason, "dispositivo revogado");
        }
        let out = entry.clone();
        self.registry_save(&devices)?;
        // Sessões do aparelho revogado morrem na hora.
        self.device_presence_drop_by_device(device_id)?;
        Ok(out)
    }

    /// Renovação de sessão: revogado não renova; desconhecido não toca last_seen.
    pub fn device_session_renew(&self, device_id: &str) -> Result<()> {
        let mut devices = self.registry_load();
        let Some(entry) = devices.iter_mut().find(|d| d.device_id == device_id) else {
            return Err(err("dispositivo não encontrado"));
        };
        if entry.revoked_at.is_some() {
            return Err(err("dispositivo revogado não pode renovar sessão"));
        }
        entry.last_seen = now_ms();
        self.registry_save(&devices)
    }

    fn grant_key(grant_id: &str) -> String {
        format!("{KV_GRANT_PREFIX}{grant_id}")
    }

    fn grant_save(&self, grant: &PairingGrant) -> Result<()> {
        let json =
            serde_json::to_string(grant).map_err(|e| err(&format!("serializar grant: {e}")))?;
        self.kv_set(&Self::grant_key(&grant.grant_id), &json)
    }

    fn grant_load(&self, grant_id: &str) -> Option<PairingGrant> {
        self.kv_get(&Self::grant_key(grant_id))
            .and_then(|raw| serde_json::from_str(&raw).ok())
    }

    /// Cria o código de pareamento de uso único para um aparelho. O código só
    /// existe aqui no retorno; no banco vai apenas o hash.
    pub fn device_pairing_grant(
        &self,
        owner_fp: &str,
        name: &str,
        device_pubkey_hex: &str,
    ) -> Result<(DeviceInfo, PairingGrant, String)> {
        self.device_purge_grants(now_ms());
        let device = self.device_register(owner_fp, name, device_pubkey_hex)?;
        let mut secret = [0u8; CODE_SECRET_BYTES];
        OsRng.fill_bytes(&mut secret);
        let code = hex::encode(secret);
        let mut grant_id = [0u8; GRANT_ID_BYTES];
        OsRng.fill_bytes(&mut grant_id);
        let now = now_ms();
        let grant = PairingGrant {
            grant_id: hex::encode(grant_id),
            owner_fp: owner_fp.to_string(),
            device_id: device.device_id.clone(),
            device_pubkey_hex: device.device_pubkey_hex.clone(),
            code_hash: blake3::hash(code.as_bytes()).to_hex().to_string(),
            created_ms: now,
            exp_ms: now + PAIRING_GRANT_TTL_MS,
            used_at: None,
        };
        self.grant_save(&grant)?;
        let full_code = format!("{}.{}", grant.grant_id, code);
        Ok((device, grant, full_code))
    }

    /// Consome o código: valida existência, uso único, validade, código e
    /// revogação. Qualquer falha fecha a porta; sucesso marca used_at.
    pub fn device_pairing_consume(&self, code: &str) -> Result<DeviceInfo> {
        let code = code.trim();
        let Some((grant_id, secret)) = code.split_once('.') else {
            return Err(err("código de pareamento inválido"));
        };
        if grant_id.len() != GRANT_ID_BYTES * 2
            || secret.len() != CODE_SECRET_BYTES * 2
            || !grant_id.chars().all(|c| c.is_ascii_hexdigit())
            || !secret.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Err(err("código de pareamento inválido"));
        }
        let Some(grant) = self.grant_load(grant_id) else {
            return Err(err("código de pareamento inválido"));
        };
        if grant.used_at.is_some() {
            return Err(err("código de pareamento já foi usado"));
        }
        if grant.exp_ms <= now_ms() {
            return Err(err("código de pareamento expirado"));
        }
        if !ct_eq(
            &grant.code_hash,
            &blake3::hash(secret.as_bytes()).to_hex().to_string(),
        ) {
            return Err(err("código de pareamento inválido"));
        }
        let mut grant = grant;
        grant.used_at = Some(now_ms());
        self.grant_save(&grant)?;
        let mut devices = self.registry_load();
        let Some(entry) = devices.iter_mut().find(|d| d.device_id == grant.device_id) else {
            return Err(err("dispositivo do pareamento não encontrado"));
        };
        if entry.revoked_at.is_some() {
            return Err(err("dispositivo revogado não pode concluir o pareamento"));
        }
        entry.last_seen = now_ms();
        let out = entry.clone();
        self.registry_save(&devices)?;
        Ok(out)
    }

    fn device_purge_grants(&self, now: i64) {
        let Ok(grants) = self.kv_list_prefix(KV_GRANT_PREFIX) else {
            return;
        };
        for (key, raw) in grants {
            let Ok(grant) = serde_json::from_str::<PairingGrant>(&raw) else {
                continue;
            };
            if grant.exp_ms <= now || grant.used_at.is_some() {
                let _ = self.kv_delete(&key);
            }
        }
    }

    // ---- Presença por dispositivo/sessão ----

    pub fn device_presence_key(fp: &str, device_id: &str) -> String {
        format!("{KV_PRESENCE_PREFIX}{fp}.{device_id}")
    }

    pub fn device_presence_update_at(
        &self,
        fp: &str,
        device_id: &str,
        session_id: &str,
        status: &str,
        now: i64,
    ) -> Result<()> {
        if !valid_id_part(fp) || !valid_id_part(device_id) || !valid_id_part(session_id) {
            return Err(err("identificador de sessão/dispositivo inválido"));
        }
        if !PRESENCE_STATUSES.contains(&status) {
            return Err(err("status de presença desconhecido"));
        }
        if now <= 0 {
            return Err(err("carimbo de tempo inválido"));
        }
        let record = DevicePresence {
            fp: fp.to_string(),
            device_id: device_id.to_string(),
            session_id: session_id.to_string(),
            status: status.to_string(),
            updated_at: now,
        };
        let json = serde_json::to_string(&record)
            .map_err(|e| err(&format!("serializar presença: {e}")))?;
        self.kv_set(&Self::device_presence_key(fp, device_id), &json)
    }

    pub fn device_presence_update(
        &self,
        fp: &str,
        device_id: &str,
        session_id: &str,
        status: &str,
    ) -> Result<()> {
        self.device_presence_update_at(fp, device_id, session_id, status, now_ms())
    }

    /// Atualiza a presença local e replica a mudança entre os aparelhos da
    /// conta pelo mesmo log assinado do registro. O heartbeat de 30 s não
    /// gera evento: só mudança de status/sessão ou o intervalo mínimo.
    pub fn device_presence_update_and_sync(
        &self,
        kp: &Keypair,
        fp: &str,
        device_id: &str,
        session_id: &str,
        status: &str,
    ) -> Result<()> {
        let now = now_ms();
        self.device_presence_update_at(fp, device_id, session_id, status, now)?;
        let stamp_key = format!("{KV_PRESENCE_SYNC}{device_id}");
        let previous = self
            .kv_get(&stamp_key)
            .and_then(|raw| serde_json::from_str::<PresenceSyncStamp>(&raw).ok());
        let should_sync = previous
            .as_ref()
            .map(|p| {
                p.status != status
                    || p.session_id != session_id
                    || now - p.updated_at >= DEVICE_PRESENCE_SYNC_MIN_INTERVAL_MS
            })
            .unwrap_or(true);
        if !should_sync {
            return Ok(());
        }
        // Presença é estado atual; `sync_event_put` substitui o evento anterior.
        let record = DevicePresence {
            fp: fp.to_string(),
            device_id: device_id.to_string(),
            session_id: session_id.to_string(),
            status: status.to_string(),
            updated_at: now,
        };
        self.sync_event_record(kp, SYNC_KIND_PRESENCE, device_id, now, device_id, &record)?;
        let stamp = PresenceSyncStamp {
            session_id: session_id.to_string(),
            status: status.to_string(),
            updated_at: now,
        };
        let json =
            serde_json::to_string(&stamp).map_err(|e| err(&format!("serializar presença: {e}")))?;
        self.kv_set(&stamp_key, &json)
    }

    pub fn device_presence_drop_by_device(&self, device_id: &str) -> Result<()> {
        let Ok(rows) = self.kv_list_prefix(KV_PRESENCE_PREFIX) else {
            return Ok(());
        };
        for (key, raw) in rows {
            if let Ok(p) = serde_json::from_str::<DevicePresence>(&raw) {
                if p.device_id == device_id {
                    let _ = self.kv_delete(&key);
                }
            }
        }
        // Revogar/reparear apaga o carimbo de throttle e a ordenação antiga:
        // um aparelho re-adicionado não pode herdar o relógio do anterior.
        let log_map = format!("{KV_PRESENCE_LOG}{device_id}");
        if let Some(previous) = self.kv_get(&log_map) {
            let _ = self.kv_delete(&previous);
        }
        let _ = self.kv_delete(&log_map);
        let _ = self.kv_delete(&format!("{KV_PRESENCE_SYNC}{device_id}"));
        if let Ok(applied) = self.kv_list_prefix(KV_PRESENCE_APPLIED) {
            let suffix = format!(".{device_id}");
            for (key, _) in applied {
                if key.ends_with(&suffix) {
                    let _ = self.kv_delete(&key);
                }
            }
        }
        Ok(())
    }

    fn presence_load_all(&self, fp: &str) -> Result<Vec<DevicePresence>> {
        // fp entra na chave; um fp com '.' não pode enxergar o do vizinho.
        if !valid_id_part(fp) {
            return Err(err("fingerprint inválido"));
        }
        let prefix = format!("{KV_PRESENCE_PREFIX}{fp}.");
        Ok(self
            .kv_list_prefix(&prefix)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(_, raw)| serde_json::from_str::<DevicePresence>(&raw).ok())
            .collect())
    }

    /// Agrega presença por identidade. Sessão antiga não conta; status
    /// desconhecido não promove; precedência dnd > online > idle > offline.
    pub fn device_presence_aggregate_at(&self, fp: &str, now: i64) -> Result<AggregatedPresence> {
        let all = self.presence_load_all(fp)?;
        let cutoff = now - DEVICE_SESSION_TTL_MS;
        let mut live: Vec<DevicePresence> = all
            .into_iter()
            .filter(|p| {
                p.fp == fp
                    && p.updated_at >= cutoff
                    && p.updated_at <= now + DEVICE_SESSION_TTL_MS
                    && PRESENCE_STATUSES.contains(&p.status.as_str())
            })
            .collect();
        live.sort_by(|a, b| a.device_id.cmp(&b.device_id));
        let status = live
            .iter()
            .filter(|p| status_rank(&p.status) > 0)
            .max_by_key(|p| status_rank(&p.status))
            .map(|p| p.status.clone())
            .unwrap_or_else(|| "offline".to_string());
        Ok(AggregatedPresence {
            fp: fp.to_string(),
            status,
            devices: live,
        })
    }

    pub fn device_presence_aggregate(&self, fp: &str) -> Result<AggregatedPresence> {
        self.device_presence_aggregate_at(fp, now_ms())
    }

    // ---- Export assinado da lista ----

    /// Assina a lista com a chave da identidade: quem recebe confere
    /// fingerprint + assinatura antes de aceitar as entradas.
    pub fn device_registry_sign(&self, kp: &Keypair) -> Result<SignedDeviceRegistry> {
        let devices = self.registry_load();
        if devices.iter().any(|d| {
            d.owner_fp != kp.fingerprint() || !fingerprint_matches(&d.owner_fp, &kp.public_hex())
        }) {
            return Err(err("registro contém dispositivos de outra identidade"));
        }
        let registry_json = serde_json::to_string(&devices)
            .map_err(|e| err(&format!("serializar registro: {e}")))?;
        let mut msg = Vec::with_capacity(REGISTRY_SIGN_DOMAIN.len() + registry_json.len());
        msg.extend_from_slice(REGISTRY_SIGN_DOMAIN);
        msg.extend_from_slice(registry_json.as_bytes());
        Ok(SignedDeviceRegistry {
            registry_json,
            identity_fingerprint: kp.fingerprint(),
            identity_pubkey_hex: kp.public_hex(),
            sig_hex: kp.sign(&msg),
            exported_at: now_ms(),
        })
    }

    pub fn device_registry_signed_verify(blob: &SignedDeviceRegistry) -> Result<Vec<DeviceInfo>> {
        if !fingerprint_matches(&blob.identity_fingerprint, &blob.identity_pubkey_hex) {
            return Err(err("fingerprint do export não confere com a chave"));
        }
        let mut msg = Vec::with_capacity(REGISTRY_SIGN_DOMAIN.len() + blob.registry_json.len());
        msg.extend_from_slice(REGISTRY_SIGN_DOMAIN);
        msg.extend_from_slice(blob.registry_json.as_bytes());
        if !Keypair::verify(&blob.identity_pubkey_hex, &msg, &blob.sig_hex)? {
            return Err(err("assinatura do registro de dispositivos não confere"));
        }
        let devices: Vec<DeviceInfo> = serde_json::from_str(&blob.registry_json)
            .map_err(|_| err("registro de dispositivos ilegível"))?;
        if devices
            .iter()
            .any(|d| d.owner_fp != blob.identity_fingerprint)
        {
            return Err(err("export contém dispositivos de outra identidade"));
        }
        Ok(devices)
    }
}

// ---- Sincronização dispositivo-a-dispositivo (mesma conta) ----
//
// Eventos assinados pela identidade, com cursor e journal de idempotência.
// O transporte usa o canal da migração (SessionCipher + frames); a descoberta
// de rede e os comandos Tauri ficam na casca.

/// Versão 2 adiciona eventos de presença; o cliente antigo recusa o manifesto
/// inteiro em vez de travar o cursor num kind desconhecido.
pub const SYNC_PROTOCOL_VERSION: u32 = 2;
pub const SYNC_SIGN_DOMAIN: &[u8] = b"distorrent/device-sync/v1";
pub const SYNC_KIND_MESSAGE: &str = "message";
pub const SYNC_KIND_CONVERSATION: &str = "conversation";
pub const SYNC_KIND_COMMUNITY: &str = "community";
pub const SYNC_KIND_CALL_STATE: &str = "call_state";
pub const SYNC_KIND_UPSTREAM: &str = "upstream";
pub const SYNC_KIND_PRESENCE: &str = "presence";
pub const SYNC_MANIFEST_MAX_EVENTS: usize = 200;
pub const SYNC_JOURNAL_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;
pub const SYNC_STATUS_PENDING: &str = "pending";
pub const SYNC_STATUS_SYNCED: &str = "synced";
pub const SYNC_STATUS_ERROR: &str = "error";

const KV_SYNC_LOG: &str = "devices.sync.log.";
const KV_SYNC_APPLIED: &str = "devices.sync.applied.";
const KV_SYNC_STATE: &str = "devices.sync.state.";
const KV_SYNC_ENTITY: &str = "devices.sync.ent.";
const EVENT_ID_LEN: usize = 32;

/// Evento de sincronização: id estável, relógio por entidade e origem.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SyncEvent {
    pub version: u32,
    pub event_id: String,
    pub kind: String,
    pub entity_id: String,
    pub rev: i64,
    pub origin_device_id: String,
    pub created_ms: i64,
    pub payload_json: String,
    pub sig_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SyncManifest {
    pub version: u32,
    pub from_device_id: String,
    /// created_ms do fim do meu log no momento do envio (informativo).
    pub cursor: i64,
    /// último cursor do MANIFESTO DO PEER que eu já apliquei.
    pub ack_cursor: i64,
    pub events: Vec<SyncEvent>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct SyncApplyReport {
    pub accepted: usize,
    pub duplicates: usize,
    pub conflicts: usize,
    pub rejected: usize,
    pub new_cursor: i64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceSyncState {
    pub peer_device_id: String,
    /// eventos meus já confirmados pelo peer.
    pub push_cursor: i64,
    /// eventos do peer já aplicados por mim.
    pub pull_cursor: i64,
    pub status: String,
    pub last_error: String,
    pub updated_at: i64,
}

impl DeviceSyncState {
    fn pending(peer_device_id: &str) -> Self {
        Self {
            peer_device_id: peer_device_id.to_string(),
            push_cursor: 0,
            pull_cursor: 0,
            status: SYNC_STATUS_PENDING.to_string(),
            last_error: String::new(),
            updated_at: 0,
        }
    }
}

fn sync_event_sign_bytes(
    version: u32,
    kind: &str,
    entity_id: &str,
    rev: i64,
    origin_device_id: &str,
    created_ms: i64,
    payload_json: &str,
) -> Vec<u8> {
    let mut msg = Vec::new();
    msg.extend_from_slice(SYNC_SIGN_DOMAIN);
    msg.extend_from_slice(&version.to_be_bytes());
    msg.extend_from_slice(kind.as_bytes());
    msg.push(0);
    msg.extend_from_slice(entity_id.as_bytes());
    msg.push(0);
    msg.extend_from_slice(&rev.to_be_bytes());
    msg.extend_from_slice(origin_device_id.as_bytes());
    msg.push(0);
    msg.extend_from_slice(&created_ms.to_be_bytes());
    msg.extend_from_slice(payload_json.as_bytes());
    msg
}

impl SyncEvent {
    /// Cria e assina o evento. `event_id` deriva do conteúdo: o mesmo evento
    /// retransmitido mantém o id, e o journal zera redelivery.
    pub fn sign<T: Serialize>(
        kp: &Keypair,
        kind: &str,
        entity_id: &str,
        rev: i64,
        origin_device_id: &str,
        created_ms: i64,
        payload: &T,
    ) -> Result<Self> {
        if kind.is_empty() || entity_id.is_empty() || origin_device_id.is_empty() {
            return Err(err("evento de sincronização sem kind/entity/origem"));
        }
        if kind.len() > 32 {
            return Err(err("kind de sincronização grande demais"));
        }
        let payload_json = serde_json::to_string(payload)
            .map_err(|e| err(&format!("serializar payload do evento: {e}")))?;
        let version = SYNC_PROTOCOL_VERSION;
        let body = sync_event_sign_bytes(
            version,
            kind,
            entity_id,
            rev,
            origin_device_id,
            created_ms,
            &payload_json,
        );
        let event_id = hex::encode(blake3::hash(&body).as_bytes())[..EVENT_ID_LEN].to_string();
        Ok(Self {
            version,
            event_id,
            kind: kind.to_string(),
            entity_id: entity_id.to_string(),
            rev,
            origin_device_id: origin_device_id.to_string(),
            created_ms,
            payload_json,
            sig_hex: kp.sign(&body),
        })
    }

    pub fn verify(&self, pubkey_hex: &str) -> Result<()> {
        if self.version != SYNC_PROTOCOL_VERSION {
            return Err(err("versão de evento de sincronização não suportada"));
        }
        let body = sync_event_sign_bytes(
            self.version,
            &self.kind,
            &self.entity_id,
            self.rev,
            &self.origin_device_id,
            self.created_ms,
            &self.payload_json,
        );
        if hex::encode(blake3::hash(&body).as_bytes())[..EVENT_ID_LEN] != self.event_id {
            return Err(err("id do evento não confere com o conteúdo"));
        }
        if !Keypair::verify(pubkey_hex, &body, &self.sig_hex)? {
            return Err(err("assinatura do evento de sincronização não confere"));
        }
        Ok(())
    }

    fn log_key(&self) -> String {
        format!("{KV_SYNC_LOG}{:020}.{}", self.created_ms, self.event_id)
    }
}

impl Store {
    fn sync_state_key(peer_device_id: &str) -> String {
        format!("{KV_SYNC_STATE}{peer_device_id}")
    }

    pub fn sync_state_get(&self, peer_device_id: &str) -> DeviceSyncState {
        self.kv_get(&Self::sync_state_key(peer_device_id))
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_else(|| DeviceSyncState::pending(peer_device_id))
    }

    fn sync_state_save(&self, state: &DeviceSyncState) -> Result<()> {
        let json = serde_json::to_string(state)
            .map_err(|e| err(&format!("serializar estado de sincronização: {e}")))?;
        self.kv_set(&Self::sync_state_key(&state.peer_device_id), &json)
    }

    /// Registra evento no log local. A origem precisa ser um dispositivo
    /// registrado e não revogado; evento nunca carrega chave privada.
    pub fn sync_event_record<T: Serialize>(
        &self,
        kp: &Keypair,
        kind: &str,
        entity_id: &str,
        rev: i64,
        origin_device_id: &str,
        payload: &T,
    ) -> Result<SyncEvent> {
        let origin = self
            .device_get(origin_device_id)
            .ok_or_else(|| err("dispositivo de origem não registrado"))?;
        if origin.revoked_at.is_some() {
            return Err(err("dispositivo revogado não pode emitir sincronização"));
        }
        let event = SyncEvent::sign(
            kp,
            kind,
            entity_id,
            rev,
            origin_device_id,
            now_ms(),
            payload,
        )?;
        self.sync_event_put(&event)?;
        Ok(event)
    }

    /// O log guarda o evento inteiro (com assinatura), não só o payload.
    fn sync_log_key_value(event: &SyncEvent) -> Result<String> {
        serde_json::to_string(event).map_err(|e| err(&format!("serializar evento: {e}")))
    }

    fn sync_event_put(&self, event: &SyncEvent) -> Result<()> {
        self.kv_set(&event.log_key(), &Self::sync_log_key_value(event)?)?;
        if event.kind == SYNC_KIND_PRESENCE {
            self.sync_presence_log_replace(event)?;
        }
        Ok(())
    }

    /// O log guarda só o último evento de presença por aparelho, inclusive
    /// quando ele chega por relay. Presença é estado, não histórico.
    fn sync_presence_log_replace(&self, event: &SyncEvent) -> Result<()> {
        let map_key = format!("{KV_PRESENCE_LOG}{}", event.origin_device_id);
        let current = event.log_key();
        if let Some(previous) = self.kv_get(&map_key) {
            if previous != current {
                let _ = self.kv_delete(&previous);
            }
        }
        self.kv_set(&map_key, &current)
    }

    fn event_from_log(raw: &str) -> Option<SyncEvent> {
        serde_json::from_str(raw).ok()
    }

    pub fn sync_log_head(&self) -> i64 {
        self.kv_list_prefix(KV_SYNC_LOG)
            .unwrap_or_default()
            .iter()
            .filter_map(|(key, _)| {
                key.strip_prefix(KV_SYNC_LOG)
                    .and_then(|rest| rest.split('.').next())
                    .and_then(|ts| ts.parse::<i64>().ok())
            })
            .max()
            .unwrap_or(0)
    }

    /// Eventos do log com created_ms >= cursor, em ordem estável. O limite é
    /// inclusivo de propósito: redelivery do último evento é deduzido no peer.
    pub fn sync_log_since(&self, cursor: i64, limit: usize) -> Vec<SyncEvent> {
        let mut events: Vec<SyncEvent> = self
            .kv_list_prefix(KV_SYNC_LOG)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, raw)| {
                let ts = key
                    .strip_prefix(KV_SYNC_LOG)
                    .and_then(|rest| rest.split('.').next())
                    .and_then(|ts| ts.parse::<i64>().ok())
                    .unwrap_or(0);
                (ts >= cursor).then(|| Self::event_from_log(&raw)).flatten()
            })
            .collect();
        events.sort_by(|a, b| (a.created_ms, &a.event_id).cmp(&(b.created_ms, &b.event_id)));
        events.truncate(limit.max(1));
        events
    }

    /// Manifesto para o peer: tudo que ele ainda não confirmou. Precisa do id
    /// do próprio dispositivo porque a origem é assinada evento a evento.
    pub fn sync_manifest_out(&self, self_device_id: &str, peer_device_id: &str) -> SyncManifest {
        let state = self.sync_state_get(peer_device_id);
        SyncManifest {
            version: SYNC_PROTOCOL_VERSION,
            from_device_id: self_device_id.to_string(),
            cursor: self.sync_log_head(),
            ack_cursor: state.pull_cursor,
            events: self.sync_log_since(state.push_cursor, SYNC_MANIFEST_MAX_EVENTS),
        }
    }

    fn sync_journal_has(&self, event_id: &str) -> bool {
        self.kv_get(&format!("{KV_SYNC_APPLIED}{event_id}"))
            .is_some()
    }

    /// Público para a casca saber o que já passou por aqui (relay).
    pub fn sync_journal_has_event(&self, event_id: &str) -> bool {
        self.sync_journal_has(event_id)
    }

    fn sync_journal_put(&self, event: &SyncEvent) -> Result<()> {
        self.kv_set(
            &format!("{KV_SYNC_APPLIED}{}", event.event_id),
            &event.created_ms.to_string(),
        )
    }

    fn sync_journal_purge(&self, now: i64) {
        let Ok(rows) = self.kv_list_prefix(KV_SYNC_APPLIED) else {
            return;
        };
        for (key, raw) in rows {
            if raw.parse::<i64>().unwrap_or(i64::MAX) < now - SYNC_JOURNAL_TTL_MS {
                let _ = self.kv_delete(&key);
            }
        }
    }

    fn sync_entity_key(kind: &str, entity_id: &str) -> String {
        format!("{KV_SYNC_ENTITY}{kind}.{entity_id}")
    }

    /// Aplica manifesto recebido. Falha de um evento não derruba os outros;
    /// cursor só avança quando nada foi rejeitado (redelivery é seguro).
    pub fn sync_apply_manifest(
        &self,
        account_pubkey_hex: &str,
        manifest: &SyncManifest,
    ) -> Result<SyncApplyReport> {
        if manifest.version != SYNC_PROTOCOL_VERSION {
            return Err(err("versão de manifesto de sincronização não suportada"));
        }
        let mut report = SyncApplyReport::default();
        let account_fp = crate::identity::fingerprint_of_pubkey_hex(account_pubkey_hex);
        for event in &manifest.events {
            if self.sync_journal_has(&event.event_id) {
                report.duplicates += 1;
                continue;
            }
            let outcome = self.sync_apply_event(account_pubkey_hex, &account_fp, event);
            match outcome {
                Ok(true) => {
                    report.accepted += 1;
                    self.sync_journal_put(event)?;
                    // Relay: evento validado entra no log local para repassar
                    // aos demais dispositivos da conta (fan-out).
                    self.sync_event_put(event)?;
                }
                Ok(false) => report.conflicts += 1,
                Err(e) => {
                    report.rejected += 1;
                    report.errors.push(e.to_string());
                }
            }
        }
        if report.rejected == 0 {
            report.new_cursor = manifest.cursor;
            let mut state = self.sync_state_get(&manifest.from_device_id);
            state.pull_cursor = state.pull_cursor.max(manifest.cursor);
            state.status = SYNC_STATUS_SYNCED.into();
            state.last_error.clear();
            state.updated_at = now_ms();
            self.sync_state_save(&state)?;
        } else {
            let mut state = self.sync_state_get(&manifest.from_device_id);
            state.status = SYNC_STATUS_ERROR.into();
            state.last_error = report.errors.first().cloned().unwrap_or_default();
            state.updated_at = now_ms();
            self.sync_state_save(&state)?;
        }
        self.sync_journal_purge(now_ms());
        Ok(report)
    }

    /// Ok(true) = aplicado; Ok(false) = conflito determinístico (versão antiga
    /// não sobrescreve a nova); Err = rejeitado (assim, origem, formato).
    fn sync_apply_event(
        &self,
        account_pubkey_hex: &str,
        account_fp: &str,
        event: &SyncEvent,
    ) -> std::result::Result<bool, DistorrentError> {
        if !valid_id_part(&event.origin_device_id) {
            return Err(err("origem do evento inválida"));
        }
        event.verify(account_pubkey_hex)?;
        let origin = self
            .device_get(&event.origin_device_id)
            .ok_or_else(|| err("evento de dispositivo não registrado"))?;
        if origin.revoked_at.is_some() {
            return Err(err("evento de dispositivo revogado foi recusado"));
        }
        match event.kind.as_str() {
            SYNC_KIND_MESSAGE => self.sync_apply_message(account_pubkey_hex, account_fp, event),
            SYNC_KIND_CONVERSATION | SYNC_KIND_COMMUNITY | SYNC_KIND_CALL_STATE => {
                self.sync_apply_entity(event)
            }
            SYNC_KIND_UPSTREAM => self.sync_apply_upstream(event),
            SYNC_KIND_PRESENCE => self.sync_apply_presence(account_fp, event),
            _ => Err(err("kind de sincronização desconhecido")),
        }
    }

    fn sync_apply_message(
        &self,
        account_pubkey_hex: &str,
        account_fp: &str,
        event: &SyncEvent,
    ) -> std::result::Result<bool, DistorrentError> {
        let env: crate::protocol::MessageEnvelope = serde_json::from_str(&event.payload_json)
            .map_err(|_| err("mensagem no evento está ilegível"))?;
        if env.id != event.entity_id {
            return Err(err("mensagem não corresponde ao id do evento"));
        }
        if self.message_by_id(&env.id)?.is_some() {
            return Ok(false);
        }
        let (direction, status) = if env.author_fp == account_fp {
            // A própria conta já enviou por outro dispositivo.
            if !env.verify_with_pubkey(account_pubkey_hex) {
                return Err(err("mensagem da conta sem assinatura válida"));
            }
            ("out", "sent")
        } else {
            ("in", "ok")
        };
        self.insert_message(&env, direction, status)?;
        Ok(true)
    }

    /// Estados concorrentes: maior rev ganha; empate é resolvido pelo hash do
    /// payload (determinístico); rev menor nunca sobrescreve a local.
    fn sync_apply_entity(&self, event: &SyncEvent) -> std::result::Result<bool, DistorrentError> {
        let key = Self::sync_entity_key(&event.kind, &event.entity_id);
        let payload_hash = blake3::hash(event.payload_json.as_bytes())
            .to_hex()
            .to_string();
        if let Some(raw) = self.kv_get(&key) {
            #[derive(Deserialize)]
            struct EntityRev {
                rev: i64,
                hash: String,
            }
            let cur: EntityRev = serde_json::from_str(&raw)
                .map_err(|_| err("estado de entidade sincronizada ilegível"))?;
            if event.rev < cur.rev {
                return Ok(false);
            }
            if event.rev == cur.rev {
                if cur.hash == payload_hash {
                    return Ok(false);
                }
                if payload_hash < cur.hash {
                    return Ok(false);
                }
            }
        }
        let stored = serde_json::json!({
            "rev": event.rev,
            "hash": payload_hash,
            "payload_json": event.payload_json,
            "origin_device_id": event.origin_device_id,
            "updated_at": now_ms(),
        });
        self.kv_set(&key, &stored.to_string())?;
        Ok(true)
    }

    /// Presença replicada só vale para o próprio dispositivo de origem:
    /// um aparelho não pode declarar o status de outro. O carimbo local é o
    /// recebimento; a origem só serve para ordenar e recusar atraso excessivo.
    fn sync_apply_presence(
        &self,
        account_fp: &str,
        event: &SyncEvent,
    ) -> std::result::Result<bool, DistorrentError> {
        let presence: DevicePresence = serde_json::from_str(&event.payload_json)
            .map_err(|_| err("presença no evento está ilegível"))?;
        if presence.fp != account_fp {
            return Err(err("presença de outra conta foi recusada"));
        }
        if presence.device_id != event.origin_device_id {
            return Err(err("presença não corresponde ao dispositivo de origem"));
        }
        if !valid_id_part(&presence.device_id) || !valid_id_part(&presence.session_id) {
            return Err(err("identificador de sessão/dispositivo inválido"));
        }
        if !PRESENCE_STATUSES.contains(&presence.status.as_str()) {
            return Err(err("status de presença desconhecido"));
        }
        let now = now_ms();
        let max_skew = DEVICE_PRESENCE_SYNC_MIN_INTERVAL_MS * 2;
        if presence.updated_at <= 0
            || presence.updated_at > now + max_skew
            || presence.updated_at < now - max_skew
        {
            return Ok(false);
        }
        let applied_key = format!("{KV_PRESENCE_APPLIED}{account_fp}.{}", presence.device_id);
        if let Some(raw) = self.kv_get(&applied_key) {
            if let Ok(prev) = serde_json::from_str::<PresenceAppliedStamp>(&raw) {
                if prev.source_updated_at > presence.updated_at {
                    return Ok(false);
                }
                if prev.source_updated_at == presence.updated_at
                    && prev.session_id == presence.session_id
                    && prev.status == presence.status
                {
                    return Ok(false);
                }
            }
        }
        let key = Self::device_presence_key(account_fp, &presence.device_id);
        let stored = DevicePresence {
            updated_at: now,
            ..presence.clone()
        };
        let json = serde_json::to_string(&stored)
            .map_err(|e| err(&format!("serializar presença recebida: {e}")))?;
        self.kv_set(&key, &json)?;
        let stamp = PresenceAppliedStamp {
            session_id: presence.session_id,
            status: presence.status,
            source_updated_at: presence.updated_at,
        };
        let stamp_json = serde_json::to_string(&stamp)
            .map_err(|e| err(&format!("serializar presença aplicada: {e}")))?;
        self.kv_set(&applied_key, &stamp_json)?;
        Ok(true)
    }

    /// Estado do push: só fica "synced" com ACK real do peer.
    pub fn sync_state_after_ack(&self, peer_device_id: &str, ack_cursor: i64) -> Result<()> {
        let mut state = self.sync_state_get(peer_device_id);
        if ack_cursor > state.push_cursor {
            state.push_cursor = ack_cursor;
            state.status = SYNC_STATUS_SYNCED.into();
            state.last_error.clear();
            state.updated_at = now_ms();
            self.sync_state_save(&state)?;
        }
        Ok(())
    }

    /// Marca push pendente explicitamente (antes de transmitir).
    pub fn sync_state_mark_pending(&self, peer_device_id: &str) -> Result<()> {
        let mut state = self.sync_state_get(peer_device_id);
        if state.status != SYNC_STATUS_SYNCED || state.push_cursor < self.sync_log_head() {
            state.status = SYNC_STATUS_PENDING.into();
            state.updated_at = now_ms();
            self.sync_state_save(&state)?;
        }
        Ok(())
    }

    /// Guarda no log local um evento JÁ VALIDADO (assinatura conferida por
    /// sync_apply_manifest) para repassar a quem ainda não tem. O relay não
    /// re-assina: a assinatura original do remetente é o que vale no destino.
    pub fn sync_event_relay(&self, event: &SyncEvent) -> Result<()> {
        if event.version != SYNC_PROTOCOL_VERSION {
            return Err(err("versão de evento não suportada para relay"));
        }
        if event.event_id.is_empty() || event.origin_device_id.is_empty() {
            return Err(err("evento sem id/origem não pode ser repassado"));
        }
        self.sync_event_put(event)
    }

    /// Fan-out: um manifesto para CADA outro dispositivo autorizado da conta.
    /// Dispositivo revogado não recebe; cada um retoma do seu cursor, então
    /// quem estava offline pega tudo acumulado ao voltar.
    pub fn sync_fanout_manifests(&self, self_device_id: &str) -> Vec<(String, SyncManifest)> {
        self.device_list()
            .into_iter()
            .filter(|d| d.device_id != self_device_id && d.revoked_at.is_none())
            .map(|d| {
                let manifest = self.sync_manifest_out(self_device_id, &d.device_id);
                // Pendente até o ACK do peer: nada de "sincronizado" inventado.
                let _ = self.sync_state_mark_pending(&d.device_id);
                (d.device_id, manifest)
            })
            .collect()
    }

    /// Round-trip lógico (sem transporte): saída + entrada + ACK. O teste de
    /// dois stores usa isto; o transporte cifrado entra por sync_exchange.
    pub fn sync_roundtrip_step(
        &self,
        self_device_id: &str,
        account_pubkey_hex: &str,
        peer_device_id: &str,
        inbound: &SyncManifest,
    ) -> Result<(SyncManifest, SyncApplyReport)> {
        let out = self.sync_manifest_out(self_device_id, peer_device_id);
        let report = self.sync_apply_manifest(account_pubkey_hex, inbound)?;
        self.sync_state_after_ack(peer_device_id, inbound.ack_cursor)?;
        Ok((out, report))
    }
}

/// Troca de manifestos por canal já cifrado (SessionCipher da migração).
pub async fn sync_exchange_channel<S>(
    stream: &mut S,
    cipher: &mut crate::migration::SessionCipher,
    manifest: &SyncManifest,
) -> Result<SyncManifest>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let body =
        serde_json::to_vec(manifest).map_err(|e| err(&format!("serializar manifesto: {e}")))?;
    crate::migration::write_frame(stream, cipher, &body).await?;
    let reply = crate::migration::read_frame(stream, cipher).await?;
    serde_json::from_slice(&reply).map_err(|_| err("manifesto do peer ilegível"))
}

// ---- Coalescência de upstream: um pedido ao peer por conteúdo, por conta ----
//
// O primeiro dispositivo da conta que precisa do conteúdo vira seed e é a
// única fonte de pedidos ao peer externo; os demais recebem DELE (P2P da
// conta). Se o seed cair, outro dispositivo com cópia verificada assume —
// sem voltar ao peer. Para arquivos grandes, use por bloco: entity_id =
// "{hash}#block={n}".

pub const UPSTREAM_STATE_PEER_PENDING: &str = "baixando_do_peer";
pub const UPSTREAM_STATE_RELAYING: &str = "repassando_dispositivos";
pub const UPSTREAM_STATE_SYNCED: &str = "sincronizado";
pub const UPSTREAM_STATE_SEED_OFFLINE: &str = "seed_offline";
/// Seed sem sinal por este tempo pode ser substituído por quem tem a cópia.
pub const SEED_FAILOVER_TTL_MS: i64 = 60_000;

const KV_UPSTREAM: &str = "devices.sync.upstream.";

/// Decisão do dispositivo ao precisar de um conteúdo da conta.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum UpstreamDecision {
    /// Este dispositivo virou seed: só ele pergunta ao peer (uma vez).
    BecomeSeed,
    /// Já existe seed vivo: busque DELE, não do peer.
    UseSeed { seed_device_id: String },
    /// Seed caiu e este dispositivo tem cópia verificada: assume como fonte.
    TakeOverAsSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContentUpstream {
    pub kind: String,
    pub entity_id: String,
    pub hash: String,
    pub source_device_id: String,
    pub state: String,
    pub claimed_at: i64,
    pub updated_at: i64,
}

impl Store {
    /// Chave KV do upstream; pública para a casca inspecionar/limpar.
    pub fn upstream_key(kind: &str, entity_id: &str) -> String {
        format!("{KV_UPSTREAM}{kind}.{entity_id}")
    }

    pub fn sync_upstream_get(&self, kind: &str, entity_id: &str) -> Option<ContentUpstream> {
        self.kv_get(&Self::upstream_key(kind, entity_id))
            .and_then(|raw| serde_json::from_str(&raw).ok())
    }

    fn upstream_put(&self, entry: &ContentUpstream) -> Result<()> {
        let json =
            serde_json::to_string(entry).map_err(|e| err(&format!("serializar upstream: {e}")))?;
        self.kv_set(&Self::upstream_key(&entry.kind, &entry.entity_id), &json)
    }

    /// Toda mutação do ledger vira evento assinado: o estado do upstream se
    /// replica para os demais dispositivos pelo mesmo canal do sync.
    fn upstream_publish(
        &self,
        kp: &Keypair,
        origin_device_id: &str,
        entry: &ContentUpstream,
    ) -> Result<()> {
        self.sync_event_record(
            kp,
            SYNC_KIND_UPSTREAM,
            &entry.entity_id,
            entry.updated_at,
            origin_device_id,
            entry,
        )?;
        Ok(())
    }

    /// Aplica evento de upstream replicado: mais recente ganha; empate é
    /// resolvido pelo hash do payload (determinístico, sem oscilação).
    fn sync_apply_upstream(&self, event: &SyncEvent) -> std::result::Result<bool, DistorrentError> {
        let entry: ContentUpstream = serde_json::from_str(&event.payload_json)
            .map_err(|_| err("payload de upstream ilegível"))?;
        if entry.entity_id != event.entity_id {
            return Err(err("upstream não corresponde ao id do evento"));
        }
        if let Some(cur) = self.sync_upstream_get(&entry.kind, &entry.entity_id) {
            let new_hash = blake3::hash(event.payload_json.as_bytes())
                .to_hex()
                .to_string();
            let cur_hash = blake3::hash(
                &serde_json::to_vec(&cur).map_err(|e| err(&format!("hash do upstream: {e}")))?,
            )
            .to_hex()
            .to_string();
            if entry.updated_at < cur.updated_at {
                return Ok(false);
            }
            if entry.updated_at == cur.updated_at && new_hash <= cur_hash {
                return Ok(false);
            }
        }
        self.upstream_put(&entry)?;
        Ok(true)
    }

    /// Quem pode pedir ao peer? No máximo um dispositivo por conteúdo.
    /// `have_verified` diz se ESTE dispositivo já tem cópia com hash conferido.
    pub fn sync_upstream_claim(
        &self,
        kp: &Keypair,
        kind: &str,
        entity_id: &str,
        hash: &str,
        self_device_id: &str,
        have_verified: bool,
    ) -> Result<UpstreamDecision> {
        if kind.is_empty() || entity_id.is_empty() || hash.is_empty() || self_device_id.is_empty() {
            return Err(err("upstream sem kind/entity/hash/origem"));
        }
        let now = now_ms();
        let decision;
        let mut entry;
        match self.sync_upstream_get(kind, entity_id) {
            None => {
                entry = ContentUpstream {
                    kind: kind.to_string(),
                    entity_id: entity_id.to_string(),
                    hash: hash.to_string(),
                    source_device_id: self_device_id.to_string(),
                    state: UPSTREAM_STATE_PEER_PENDING.into(),
                    claimed_at: now,
                    updated_at: now,
                };
                decision = UpstreamDecision::BecomeSeed;
            }
            Some(existing) => {
                if existing.hash != hash {
                    return Err(err("hash do conteúdo diverge do upstream da conta"));
                }
                if existing.source_device_id == self_device_id {
                    // O próprio seed reivindica de novo (retry): segue pedindo.
                    return Ok(UpstreamDecision::BecomeSeed);
                }
                let seed_alive = existing.state != UPSTREAM_STATE_SEED_OFFLINE
                    && now - existing.updated_at <= SEED_FAILOVER_TTL_MS;
                if seed_alive {
                    return Ok(UpstreamDecision::UseSeed {
                        seed_device_id: existing.source_device_id,
                    });
                }
                // Seed morto: quem tem a cópia verificada assume; só se NINGUÉM
                // vivo tiver é que se volta ao peer (uma vez, novo seed).
                entry = existing;
                entry.source_device_id = self_device_id.to_string();
                entry.state = if have_verified {
                    UPSTREAM_STATE_RELAYING.into()
                } else {
                    UPSTREAM_STATE_PEER_PENDING.into()
                };
                entry.updated_at = now;
                decision = if have_verified {
                    UpstreamDecision::TakeOverAsSource
                } else {
                    UpstreamDecision::BecomeSeed
                };
            }
        }
        self.upstream_put(&entry)?;
        self.upstream_publish(kp, self_device_id, &entry)?;
        Ok(decision)
    }

    /// Seed terminou de baixar e conferiu o hash: vira fonte para os demais.
    pub fn sync_upstream_mark_completed(
        &self,
        kp: &Keypair,
        kind: &str,
        entity_id: &str,
        hash: &str,
        self_device_id: &str,
    ) -> Result<()> {
        let mut entry = self
            .sync_upstream_get(kind, entity_id)
            .ok_or_else(|| err("upstream inexistente para marcar conclusão"))?;
        if entry.source_device_id != self_device_id {
            return Err(err("só a fonte atual pode marcar a conclusão"));
        }
        if entry.hash != hash {
            return Err(err("hash do conteúdo não confere ao concluir upstream"));
        }
        entry.state = UPSTREAM_STATE_RELAYING.into();
        entry.updated_at = now_ms();
        self.upstream_put(&entry)?;
        self.upstream_publish(kp, self_device_id, &entry)
    }

    /// Casca informa que o seed saiu do ar (ou o TTL expira sozinho).
    pub fn sync_upstream_mark_source_offline(
        &self,
        kp: &Keypair,
        kind: &str,
        entity_id: &str,
        self_device_id: &str,
    ) -> Result<()> {
        let Some(mut entry) = self.sync_upstream_get(kind, entity_id) else {
            return Ok(());
        };
        entry.state = UPSTREAM_STATE_SEED_OFFLINE.into();
        entry.updated_at = now_ms();
        self.upstream_put(&entry)?;
        self.upstream_publish(kp, self_device_id, &entry)
    }

    /// Sincronizado só com confirmação: sem repasse confirmado, não marca.
    pub fn sync_upstream_mark_synced(
        &self,
        kp: &Keypair,
        kind: &str,
        entity_id: &str,
        self_device_id: &str,
    ) -> Result<()> {
        let Some(mut entry) = self.sync_upstream_get(kind, entity_id) else {
            return Ok(());
        };
        if entry.state != UPSTREAM_STATE_RELAYING {
            return Err(err("não se marca sincronizado sem repasse confirmado"));
        }
        entry.state = UPSTREAM_STATE_SYNCED.into();
        entry.updated_at = now_ms();
        self.upstream_put(&entry)?;
        self.upstream_publish(kp, self_device_id, &entry)
    }
}
