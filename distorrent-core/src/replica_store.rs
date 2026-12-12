// Plano de dados de réplicas (Parte 7.5): envelopes cifrados em disco ao lado
// do banco e a chave de conteúdo embrulhada na tabela. O host que guarda uma
// réplica de outra conta recebe só ciphertext e não consegue abrir; o dono abre
// com o segredo de réplica e confere o hash blake3 do conteúdo original.

use std::path::PathBuf;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::rngs::OsRng;
use rand::RngCore as _;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};

use super::replica_crypto::{
    open_replica, random_content_key, replica_secret_from_identity, seal_replica,
    unwrap_content_key, validate_sealed, wrap_content_key, ReplicaEnvelope, WrappedReplicaKey,
};
use super::Store;
use crate::{DistorrentError, Result};

const KV_REPLICA_SECRET: &str = "replica.secret.hex";
const KV_REPLICA_ACCEPT: &str = "replica.accept.enabled";
const REPLICA_BLOB_DIR: &str = "replicas";
const REPLICA_HASH_HEX_LEN: usize = 64;

/// Metadados de uma réplica cifrada guardada neste dispositivo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredReplica {
    pub content_id: String,
    pub key_id: String,
    pub size: i64,
    pub plaintext_hash: String,
    pub stored_at: i64,
}

/// Réplica pronta para transporte: o destinatário recebe o ciphertext e a
/// chave embrulhada, mas não consegue abrir sem o segredo do dono.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplicaExport {
    pub envelope: ReplicaEnvelope,
    pub wrapped: WrappedReplicaKey,
    pub size: i64,
    pub plaintext_hash: String,
}

/// Uso do plano de dados de réplicas dentro do orçamento do Storage Guard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplicaStoreStats {
    pub count: i64,
    pub bytes: i64,
    /// Orçamento de contribuição configurado? Sem configuração vale o teto
    /// legado, mas nada entra automaticamente.
    pub configured: bool,
    pub budget_bytes: i64,
}

fn validate_hash(hash: &str) -> Result<String> {
    let clean = hash.trim().to_ascii_lowercase();
    if clean.len() != REPLICA_HASH_HEX_LEN || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(DistorrentError::Protocol(
            "hash blake3 inválido para réplica".into(),
        ));
    }
    Ok(clean)
}

fn parse_secret(raw: &str) -> Result<StaticSecret> {
    let bytes = hex::decode(raw.trim())
        .map_err(|_| DistorrentError::Protocol("segredo de réplica inválido".into()))?;
    if bytes.len() != 32 {
        return Err(DistorrentError::Protocol(
            "segredo de réplica com tamanho errado".into(),
        ));
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    Ok(StaticSecret::from(arr))
}

impl Store {
    /// Deriva e grava a chave de réplica a partir do segredo da identidade.
    /// Não sobrescreve uma chave existente: trocar a chave tornaria as réplicas
    /// antigas ilegíveis. Chamado no boot, quando o segredo está disponível.
    pub fn replica_store_ensure_secret(&self, identity_secret_hex: &str) -> Result<()> {
        if self.kv_get(KV_REPLICA_SECRET).is_some() {
            return Ok(());
        }
        let secret = replica_secret_from_identity(identity_secret_hex)?;
        self.kv_set(KV_REPLICA_SECRET, &hex::encode(secret.to_bytes()))
    }

    /// Segredo X25519 do plano de réplicas. Separado da assinatura por HKDF.
    /// Instalações sem identidade (testes) ganham uma chave aleatória própria.
    pub fn replica_store_secret(&self) -> Result<StaticSecret> {
        if let Some(raw) = self.kv_get(KV_REPLICA_SECRET) {
            return parse_secret(&raw);
        }
        if let Some(identity) = self.load_secret_hex() {
            self.replica_store_ensure_secret(&identity)?;
            if let Some(raw) = self.kv_get(KV_REPLICA_SECRET) {
                return parse_secret(&raw);
            }
        }
        let secret = StaticSecret::random_from_rng(OsRng);
        self.kv_set(KV_REPLICA_SECRET, &hex::encode(secret.to_bytes()))?;
        Ok(secret)
    }

    /// Chave pública de réplica (base64 url-safe), usada para embrulhar a
    /// chave de conteúdo destinada a este perfil.
    pub fn replica_store_public_b64(&self) -> Result<String> {
        let secret = self.replica_store_secret()?;
        Ok(URL_SAFE_NO_PAD.encode(PublicKey::from(&secret).as_bytes()))
    }

    fn replica_blob_dir(&self) -> Result<PathBuf> {
        let base = self.dir.as_ref().ok_or_else(|| {
            DistorrentError::Protocol(
                "plano de dados de réplicas exige banco em disco (ciphertext não fica só em memória)"
                    .into(),
            )
        })?;
        let dir = base.join(REPLICA_BLOB_DIR);
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn replica_budget(&self) -> (bool, i64) {
        let c = self.storage_contribution();
        let budget = if c.configured {
            c.bytes
        } else {
            Self::MAX_REMOTE_BYTES_GLOBAL
        };
        let free = budget.saturating_sub(self.storage_guard_reserved_bytes());
        (c.configured, free.max(0))
    }

    /// Uso atual do plano de dados e orçamento disponível.
    pub fn replica_store_stats(&self) -> Result<ReplicaStoreStats> {
        let (configured, budget) = self.replica_budget();
        let (count, bytes) = self.locked().query_row(
            "SELECT COUNT(*), COALESCE(SUM(size),0) FROM replica_objects",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(ReplicaStoreStats {
            count,
            bytes,
            configured,
            budget_bytes: budget,
        })
    }

    /// Consentimento para hospedar réplicas de outros perfis. Desligado por
    /// padrão: nada remoto entra sem escolha explícita do dono do aparelho.
    pub fn replica_transfer_accept_enabled(&self) -> bool {
        self.kv_get(KV_REPLICA_ACCEPT).as_deref() == Some("1")
    }

    pub fn replica_transfer_accept_set(&self, enabled: bool) -> Result<()> {
        self.kv_set(KV_REPLICA_ACCEPT, if enabled { "1" } else { "0" })
    }

    /// Lê o envelope e a chave embrulhada para enviar a outro aparelho/peer.
    /// Não abre o conteúdo: só quem tem o segredo de réplica consegue.
    pub fn replica_store_export(&self, content_id: &str) -> Result<ReplicaExport> {
        let (meta, blob_name, wrapped_json) = self.replica_store_row(content_id)?;
        let dir = self.replica_blob_dir()?;
        let raw = std::fs::read(dir.join(&blob_name)).map_err(|e| {
            DistorrentError::Protocol(format!("envelope de réplica ausente no disco: {e}"))
        })?;
        let envelope: ReplicaEnvelope = serde_json::from_slice(&raw)
            .map_err(|_| DistorrentError::Protocol("envelope de réplica inválido".into()))?;
        let wrapped: WrappedReplicaKey = serde_json::from_str(&wrapped_json)
            .map_err(|_| DistorrentError::Protocol("chave embrulhada inválida".into()))?;
        validate_sealed(&envelope, &wrapped)?;
        Ok(ReplicaExport {
            envelope,
            wrapped,
            size: meta.size,
            plaintext_hash: meta.plaintext_hash,
        })
    }

    /// Cifra o conteúdo e guarda uma réplica neste dispositivo. O hash é
    /// conferido contra `expected_blake3` (prefixo aceito, como no spool)
    /// antes de gravar; depois de abrir, o hash é conferido de novo.
    pub fn replica_store_put(
        &self,
        content_id: &str,
        plaintext: &[u8],
        expected_blake3: Option<&str>,
    ) -> Result<StoredReplica> {
        let hash = blake3::hash(plaintext).to_hex().to_string();
        if let Some(exp) = expected_blake3.map(str::trim).filter(|s| !s.is_empty()) {
            if !exp.is_ascii()
                || exp.len() > hash.len()
                || !hash[..exp.len()].eq_ignore_ascii_case(exp)
            {
                return Err(DistorrentError::Protocol(
                    "hash do conteúdo não confere: réplica cifrada recusada".into(),
                ));
            }
        }
        let secret = self.replica_store_secret()?;
        let recipient = PublicKey::from(&secret);
        let key = random_content_key();
        let envelope = seal_replica(&key, content_id, plaintext)?;
        let wrapped = wrap_content_key(&recipient, &key, content_id)?;
        self.replica_store_insert(&envelope, &wrapped, plaintext.len() as i64, &hash)
    }

    /// Guarda um envelope já cifrado por outra conta. O host valida a forma e
    /// o orçamento, mas NÃO consegue abrir: não tem o segredo do destinatário.
    pub fn replica_store_put_sealed(
        &self,
        envelope: &ReplicaEnvelope,
        wrapped: &WrappedReplicaKey,
        size: i64,
        plaintext_hash: &str,
    ) -> Result<StoredReplica> {
        validate_sealed(envelope, wrapped)?;
        if size < 0 {
            return Err(DistorrentError::Protocol(
                "tamanho de réplica inválido".into(),
            ));
        }
        // Tamanho declarado tem que casar com o ciphertext (plaintext + tag):
        // impede o host de ter a quota consumida por um tamanho inventado.
        let ct_len = URL_SAFE_NO_PAD
            .decode(&envelope.ciphertext_b64)
            .map_err(|_| DistorrentError::Protocol("réplica cifrada inválida".into()))?
            .len();
        let esperado = usize::try_from(size).ok().and_then(|s| s.checked_add(16));
        if esperado != Some(ct_len) {
            return Err(DistorrentError::Protocol(
                "tamanho da réplica não corresponde ao ciphertext".into(),
            ));
        }
        let hash = validate_hash(plaintext_hash)?;
        self.replica_store_insert(envelope, wrapped, size, &hash)
    }

    fn replica_store_insert(
        &self,
        envelope: &ReplicaEnvelope,
        wrapped: &WrappedReplicaKey,
        size: i64,
        plaintext_hash: &str,
    ) -> Result<StoredReplica> {
        let (_, budget) = self.replica_budget();
        let dir = self.replica_blob_dir()?;
        let content_id = envelope.content_id.clone();
        let mut nonce = [0u8; 8];
        OsRng.fill_bytes(&mut nonce);
        let blob_name = format!(
            "{}-{}.json",
            hex::encode(&blake3::hash(content_id.as_bytes()).as_bytes()[..16]),
            hex::encode(nonce)
        );
        let raw = serde_json::to_vec(envelope)
            .map_err(|e| DistorrentError::Protocol(format!("serializar envelope: {e}")))?;
        let tmp = dir.join(format!(".{blob_name}.tmp"));
        std::fs::write(&tmp, &raw)?;
        let blob_path = dir.join(&blob_name);
        if let Err(e) = std::fs::rename(&tmp, &blob_path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        let wrapped_json = serde_json::to_string(wrapped)
            .map_err(|e| DistorrentError::Protocol(format!("serializar chave: {e}")))?;
        let stored_at = crate::identity::now_ms();

        let conn = self.locked();
        let old: Option<(i64, String)> = conn
            .query_row(
                "SELECT size, blob_name FROM replica_objects WHERE content_id=?1",
                params![content_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let old_size = old.as_ref().map(|(s, _)| *s).unwrap_or(0);
        let used: i64 = conn.query_row(
            "SELECT COALESCE(SUM(size),0) FROM replica_objects",
            [],
            |r| r.get(0),
        )?;
        let total = used.saturating_sub(old_size).saturating_add(size);
        if size > 0 && total > budget {
            drop(conn);
            let _ = std::fs::remove_file(&blob_path);
            return Err(DistorrentError::Protocol(format!(
                "sem espaço para réplica cifrada: {total} bytes excedem o orçamento de {budget}"
            )));
        }
        let inserted = conn.execute(
            "INSERT INTO replica_objects(content_id,key_id,size,plaintext_hash,blob_name,wrapped_json,stored_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(content_id) DO UPDATE SET
               key_id=excluded.key_id, size=excluded.size,
               plaintext_hash=excluded.plaintext_hash, blob_name=excluded.blob_name,
               wrapped_json=excluded.wrapped_json, stored_at=excluded.stored_at",
            params![
                content_id,
                envelope.key_id,
                size,
                plaintext_hash,
                blob_name,
                wrapped_json,
                stored_at
            ],
        );
        drop(conn);
        if let Err(e) = inserted {
            let _ = std::fs::remove_file(&blob_path);
            return Err(e.into());
        }
        if let Some((_, old_blob)) = old {
            if old_blob != blob_name {
                let _ = std::fs::remove_file(dir.join(old_blob));
            }
        }
        Ok(StoredReplica {
            content_id,
            key_id: envelope.key_id.clone(),
            size,
            plaintext_hash: plaintext_hash.to_string(),
            stored_at,
        })
    }

    fn replica_store_row(&self, content_id: &str) -> Result<(StoredReplica, String, String)> {
        self.locked()
            .query_row(
                "SELECT content_id,key_id,size,plaintext_hash,stored_at,blob_name,wrapped_json
                   FROM replica_objects WHERE content_id=?1",
                params![content_id],
                |r| {
                    Ok((
                        StoredReplica {
                            content_id: r.get(0)?,
                            key_id: r.get(1)?,
                            size: r.get(2)?,
                            plaintext_hash: r.get(3)?,
                            stored_at: r.get(4)?,
                        },
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| {
                DistorrentError::Protocol(format!("réplica cifrada ausente: {content_id}"))
            })
    }

    /// Abre a réplica com o segredo do perfil e confere tamanho e hash do
    /// conteúdo original. Hash divergente NUNCA é devolvido como válido.
    pub fn replica_store_open(&self, content_id: &str) -> Result<Vec<u8>> {
        let secret = self.replica_store_secret()?;
        self.replica_store_open_with(&secret, content_id)
    }

    /// Abre com um segredo explícito; usado por outro aparelho da conta que
    /// recebeu envelope + chave embrulhada fora deste banco.
    pub fn replica_store_open_with(
        &self,
        secret: &StaticSecret,
        content_id: &str,
    ) -> Result<Vec<u8>> {
        let (meta, blob_name, wrapped_json) = self.replica_store_row(content_id)?;
        let dir = self.replica_blob_dir()?;
        let raw = std::fs::read(dir.join(&blob_name)).map_err(|e| {
            DistorrentError::Protocol(format!("envelope de réplica ausente no disco: {e}"))
        })?;
        let envelope: ReplicaEnvelope = serde_json::from_slice(&raw)
            .map_err(|_| DistorrentError::Protocol("envelope de réplica inválido".into()))?;
        let wrapped: WrappedReplicaKey = serde_json::from_str(&wrapped_json)
            .map_err(|_| DistorrentError::Protocol("chave embrulhada inválida".into()))?;
        validate_sealed(&envelope, &wrapped)?;
        let key = unwrap_content_key(secret, &wrapped, content_id)?;
        let plain = open_replica(&key, &envelope)?;
        if plain.len() as i64 != meta.size {
            return Err(DistorrentError::Protocol(
                "réplica aberta com tamanho diferente do registrado".into(),
            ));
        }
        let real = blake3::hash(&plain).to_hex().to_string();
        if real != meta.plaintext_hash {
            return Err(DistorrentError::Protocol(
                "hash da réplica não confere após abrir: conteúdo descartado".into(),
            ));
        }
        Ok(plain)
    }

    pub fn replica_store_list(&self) -> Result<Vec<StoredReplica>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT content_id,key_id,size,plaintext_hash,stored_at
               FROM replica_objects ORDER BY stored_at DESC",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(StoredReplica {
                    content_id: r.get(0)?,
                    key_id: r.get(1)?,
                    size: r.get(2)?,
                    plaintext_hash: r.get(3)?,
                    stored_at: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Rewrap: a chave de conteúdo passa a abrir com outro destinatário. O
    /// envelope não muda e o conteúdo não é re-cifrado.
    pub fn replica_store_rewrap(
        &self,
        content_id: &str,
        recipient: &PublicKey,
    ) -> Result<StoredReplica> {
        let secret = self.replica_store_secret()?;
        self.replica_store_rewrap_with(&secret, content_id, recipient)
    }

    pub fn replica_store_rewrap_with(
        &self,
        secret: &StaticSecret,
        content_id: &str,
        recipient: &PublicKey,
    ) -> Result<StoredReplica> {
        let (meta, _, wrapped_json) = self.replica_store_row(content_id)?;
        let wrapped: WrappedReplicaKey = serde_json::from_str(&wrapped_json)
            .map_err(|_| DistorrentError::Protocol("chave embrulhada inválida".into()))?;
        let key = unwrap_content_key(secret, &wrapped, content_id)?;
        let novo = wrap_content_key(recipient, &key, content_id)?;
        let raw = serde_json::to_string(&novo)
            .map_err(|e| DistorrentError::Protocol(format!("serializar chave: {e}")))?;
        self.locked().execute(
            "UPDATE replica_objects SET wrapped_json=?2, key_id=?3 WHERE content_id=?1",
            params![content_id, raw, novo.key_id],
        )?;
        Ok(meta)
    }

    /// Revoga/descarta a réplica: remove o registro e o envelope. Sem a chave
    /// embrulhada o ciphertext restante seria inútil de qualquer forma.
    pub fn replica_store_remove(&self, content_id: &str) -> Result<bool> {
        let old: Option<String> = self
            .locked()
            .query_row(
                "SELECT blob_name FROM replica_objects WHERE content_id=?1",
                params![content_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(blob_name) = old else {
            return Ok(false);
        };
        self.locked().execute(
            "DELETE FROM replica_objects WHERE content_id=?1",
            params![content_id],
        )?;
        if let Ok(dir) = self.replica_blob_dir() {
            let _ = std::fs::remove_file(dir.join(blob_name));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::replica_crypto::{random_content_key, seal_replica, wrap_content_key};

    fn temp_store(label: &str) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("{label}.db"));
        let store = Store::open(&path).unwrap();
        (dir, store)
    }

    fn sealed_for(
        recipient: &PublicKey,
        content_id: &str,
        plaintext: &[u8],
    ) -> (ReplicaEnvelope, WrappedReplicaKey, i64, String) {
        let key = random_content_key();
        let envelope = seal_replica(&key, content_id, plaintext).unwrap();
        let wrapped = wrap_content_key(recipient, &key, content_id).unwrap();
        (
            envelope,
            wrapped,
            plaintext.len() as i64,
            blake3::hash(plaintext).to_hex().to_string(),
        )
    }

    #[test]
    fn exporta_para_transporte_e_hospeda_sem_a_chave_do_dono() {
        let (_dir_owner, owner) = temp_store("replica-export-owner");
        let (_dir_host, host) = temp_store("replica-export-host");
        owner
            .replica_store_put("file-exp", b"conteudo transportado", None)
            .unwrap();
        let export = owner.replica_store_export("file-exp").unwrap();
        assert_eq!(export.size, b"conteudo transportado".len() as i64);
        assert_eq!(export.envelope.content_id, "file-exp");
        assert_eq!(export.wrapped.content_id, "file-exp");
        let meta = host
            .replica_store_put_sealed(
                &export.envelope,
                &export.wrapped,
                export.size,
                &export.plaintext_hash,
            )
            .unwrap();
        assert_eq!(meta.content_id, "file-exp");
        // O host não abre com a própria chave; o dono abre com a dele.
        assert!(host.replica_store_open("file-exp").is_err());
        let segredo = owner.replica_store_secret().unwrap();
        assert_eq!(
            host.replica_store_open_with(&segredo, "file-exp").unwrap(),
            b"conteudo transportado".to_vec()
        );
    }

    #[test]
    fn consentimento_de_hospedagem_e_desligado_por_padrao() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("consent.db");
        {
            let store = Store::open(&path).unwrap();
            assert!(!store.replica_transfer_accept_enabled());
            store.replica_transfer_accept_set(true).unwrap();
            assert!(store.replica_transfer_accept_enabled());
        }
        let store = Store::open(&path).unwrap();
        assert!(store.replica_transfer_accept_enabled());
        store.replica_transfer_accept_set(false).unwrap();
        assert!(!store.replica_transfer_accept_enabled());
    }

    #[test]
    fn grava_cifrado_abre_e_confere_o_hash() {
        let (_dir, store) = temp_store("replica-put");
        let plain = b"conteudo original que nao pode vazar";
        let meta = store.replica_store_put("file-1", plain, None).unwrap();
        assert_eq!(meta.size, plain.len() as i64);
        assert_eq!(store.replica_store_open("file-1").unwrap(), plain.to_vec());
        assert_eq!(store.replica_store_list().unwrap().len(), 1);
        assert_eq!(store.replica_store_stats().unwrap().count, 1);
    }

    #[test]
    fn ciphertext_no_disco_nao_contem_o_plaintext() {
        let (dir, store) = temp_store("replica-cifra");
        let plain = b"segredo unico de replica";
        store.replica_store_put("file-2", plain, None).unwrap();
        let mut encontrado = 0;
        for entry in std::fs::read_dir(dir.path().join("replicas"))
            .unwrap()
            .flatten()
        {
            encontrado += 1;
            let bytes = std::fs::read(entry.path()).unwrap();
            assert!(bytes.windows(plain.len()).all(|w| w != plain));
        }
        assert_eq!(encontrado, 1);
    }

    #[test]
    fn hash_esperado_errado_recusa_antes_de_gravar() {
        let (_dir, store) = temp_store("replica-hash");
        let err = store
            .replica_store_put("file-3", b"abc", Some("00"))
            .unwrap_err();
        assert!(err.to_string().contains("hash"));
        assert!(store.replica_store_list().unwrap().is_empty());
    }

    #[test]
    fn host_guarda_sem_conseguir_ler() {
        let (_dir, host) = temp_store("replica-host");
        let owner_secret = StaticSecret::random_from_rng(OsRng);
        let owner_pub = PublicKey::from(&owner_secret);
        let (envelope, wrapped, size, hash) = sealed_for(&owner_pub, "file-4", b"so o dono le");
        host.replica_store_put_sealed(&envelope, &wrapped, size, &hash)
            .unwrap();
        // O host tem outra chave: não abre.
        assert!(host.replica_store_open("file-4").is_err());
        // O dono abre com o segredo dele e o hash confere.
        assert_eq!(
            host.replica_store_open_with(&owner_secret, "file-4")
                .unwrap(),
            b"so o dono le".to_vec()
        );
    }

    #[test]
    fn envelope_adulterado_ou_chave_trocada_nao_abre() {
        let (dir, store) = temp_store("replica-adultera");
        store.replica_store_put("file-5", b"integro", None).unwrap();
        let blob = std::fs::read_dir(dir.path().join("replicas"))
            .unwrap()
            .flatten()
            .next()
            .unwrap()
            .path();
        let mut envelope: ReplicaEnvelope =
            serde_json::from_slice(&std::fs::read(&blob).unwrap()).unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(&envelope.ciphertext_b64).unwrap();
        bytes[0] ^= 1;
        envelope.ciphertext_b64 = URL_SAFE_NO_PAD.encode(bytes);
        std::fs::write(&blob, serde_json::to_vec(&envelope).unwrap()).unwrap();
        assert!(store.replica_store_open("file-5").is_err());
    }

    #[test]
    fn rewrap_troca_o_destinatario_sem_tocar_no_conteudo() {
        let (_dir, store) = temp_store("replica-rewrap");
        store
            .replica_store_put("file-6", b"troca de chave", None)
            .unwrap();
        let bob = StaticSecret::random_from_rng(OsRng);
        let bob_pub = PublicKey::from(&bob);
        store.replica_store_rewrap("file-6", &bob_pub).unwrap();
        assert!(store.replica_store_open("file-6").is_err());
        assert_eq!(
            store.replica_store_open_with(&bob, "file-6").unwrap(),
            b"troca de chave".to_vec()
        );
    }

    #[test]
    fn remove_apaga_registro_e_envelope() {
        let (dir, store) = temp_store("replica-remove");
        store.replica_store_put("file-7", b"x", None).unwrap();
        assert!(store.replica_store_remove("file-7").unwrap());
        assert!(!store.replica_store_remove("file-7").unwrap());
        assert!(store.replica_store_list().unwrap().is_empty());
        assert_eq!(
            std::fs::read_dir(dir.path().join("replicas"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn quota_do_storage_guard_recusa_replica_grande() {
        let (_dir, store) = temp_store("replica-quota");
        store.storage_contribution_set_bytes(1_073_741_824).unwrap();
        // Reserva quase todo o orçamento: sobra 1 byte para réplicas.
        store.storage_guard_reserved_set(1_073_741_823).unwrap();
        let err = store
            .replica_store_put("file-8", b"nao cabe", None)
            .unwrap_err();
        assert!(err.to_string().contains("orçamento"));
        assert!(store.replica_store_list().unwrap().is_empty());
    }

    #[test]
    fn versao_ou_id_divergente_e_recusado_pelo_host() {
        let (_dir, store) = temp_store("replica-forma");
        let owner = PublicKey::from(&StaticSecret::random_from_rng(OsRng));
        let (mut envelope, wrapped, size, hash) = sealed_for(&owner, "file-9", b"x");
        envelope.version = 9;
        assert!(store
            .replica_store_put_sealed(&envelope, &wrapped, size, &hash)
            .is_err());

        let (envelope, mut wrapped, size, hash) = sealed_for(&owner, "file-10", b"x");
        wrapped.content_id = "file-11".into();
        assert!(store
            .replica_store_put_sealed(&envelope, &wrapped, size, &hash)
            .is_err());
    }

    #[test]
    fn tamanho_inventado_nao_consome_quota() {
        let (_dir, store) = temp_store("replica-tamanho");
        let owner = PublicKey::from(&StaticSecret::random_from_rng(OsRng));
        let (envelope, wrapped, size, hash) = sealed_for(&owner, "file-14", b"x");
        assert!(store
            .replica_store_put_sealed(&envelope, &wrapped, size + 1, &hash)
            .is_err());
        assert!(store.replica_store_list().unwrap().is_empty());
    }

    #[test]
    fn persiste_entre_reaberturas_do_banco() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("persist.db");
        {
            let store = Store::open(&path).unwrap();
            store
                .replica_store_put("file-12", b"sobrevive", None)
                .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.replica_store_open("file-12").unwrap(),
            b"sobrevive".to_vec()
        );
    }

    #[test]
    fn banco_em_memoria_nao_finge_plano_de_dados() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.replica_store_put("file-13", b"x", None).is_err());
    }
}
