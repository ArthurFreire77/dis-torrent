// Transporte de réplicas cifradas (DI 7.5). O dono envia envelope + chave
// embrulhada em chunks; o host valida forma/quota e grava sem conseguir abrir.
// O consentimento é persistido e desligado por padrão.

use super::*;
use crate::storage::replica_crypto::{validate_replica_offer, ReplicaEnvelope, WrappedReplicaKey};
use base64::Engine as _;

pub(crate) const REPLICA_CHUNK_BYTES: usize = 64 * 1024;
pub(crate) const REPLICA_TRANSFER_MAX_BYTES: i64 = 32 * 1024 * 1024;
pub(crate) const REPLICA_TRANSFER_TTL_MS: i64 = 120_000;
pub(crate) const REPLICA_MAX_INBOUND: usize = 2;
pub(crate) const REPLICA_MAX_OUTBOUND: usize = 8;
const TRANSFER_ID_HEX_LEN: usize = 32;

fn transfer_id_valido(id: &str) -> bool {
    id.len() == TRANSFER_ID_HEX_LEN && id.chars().all(|c| c.is_ascii_hexdigit())
}

pub(crate) fn ct_len_para(size: i64) -> Option<usize> {
    if !(0..=REPLICA_TRANSFER_MAX_BYTES).contains(&size) {
        return None;
    }
    usize::try_from(size).ok()?.checked_add(16)
}

pub(crate) fn chunks_para(ct_len: usize) -> u32 {
    u32::try_from(ct_len.div_ceil(REPLICA_CHUNK_BYTES)).unwrap_or(u32::MAX)
}

pub(crate) struct IncomingReplica {
    pub from_fp: String,
    pub content_id: String,
    pub key_id: String,
    pub size: i64,
    pub chunks: u32,
    pub plaintext_hash: String,
    pub nonce_b64: String,
    pub wrapped: WrappedReplicaKey,
    pub received: Vec<bool>,
    pub received_count: u32,
    pub bytes: Vec<u8>,
    pub started_at: i64,
}

impl IncomingReplica {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn novo(
        from_fp: &str,
        transfer_id: &str,
        content_id: &str,
        key_id: &str,
        size: i64,
        chunks: u32,
        plaintext_hash: &str,
        nonce_b64: &str,
        wrapped: WrappedReplicaKey,
    ) -> Result<Self> {
        if !transfer_id_valido(transfer_id) {
            return Err(DistorrentError::Protocol(
                "transfer_id inválido na oferta de réplica".into(),
            ));
        }
        validate_replica_offer(content_id, key_id, nonce_b64, &wrapped)?;
        let ct_len = ct_len_para(size).ok_or_else(|| {
            DistorrentError::Protocol("tamanho de réplica fora do teto de transporte".into())
        })?;
        if chunks == 0 || chunks != chunks_para(ct_len) {
            return Err(DistorrentError::Protocol(
                "chunks incompatíveis com o tamanho da réplica".into(),
            ));
        }
        let hash = plaintext_hash.trim().to_ascii_lowercase();
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(DistorrentError::Protocol(
                "hash blake3 inválido na oferta de réplica".into(),
            ));
        }
        Ok(Self {
            from_fp: from_fp.to_string(),
            content_id: content_id.to_string(),
            key_id: key_id.to_string(),
            size,
            chunks,
            plaintext_hash: hash,
            nonce_b64: nonce_b64.to_string(),
            wrapped,
            received: vec![false; chunks as usize],
            received_count: 0,
            bytes: vec![0u8; ct_len],
            started_at: crate::identity::now_ms(),
        })
    }

    pub(crate) fn expirado(&self, now: i64) -> bool {
        now.saturating_sub(self.started_at) > REPLICA_TRANSFER_TTL_MS
    }

    pub(crate) fn push_chunk(&mut self, index: u32, data: &[u8]) -> Result<()> {
        if index >= self.chunks {
            return Err(DistorrentError::Protocol(
                "índice de chunk de réplica fora da faixa".into(),
            ));
        }
        if self.received[index as usize] {
            return Err(DistorrentError::Protocol(
                "chunk de réplica repetido".into(),
            ));
        }
        let inicio = index as usize * REPLICA_CHUNK_BYTES;
        let fim = std::cmp::min(inicio + REPLICA_CHUNK_BYTES, self.bytes.len());
        if data.len() != fim.saturating_sub(inicio) {
            return Err(DistorrentError::Protocol(
                "chunk de réplica com tamanho errado".into(),
            ));
        }
        self.bytes[inicio..fim].copy_from_slice(data);
        self.received[index as usize] = true;
        self.received_count = self.received_count.saturating_add(1);
        Ok(())
    }

    pub(crate) fn completo(&self) -> bool {
        self.received_count == self.chunks
    }

    pub(crate) fn envelope(&self) -> ReplicaEnvelope {
        ReplicaEnvelope {
            version: crate::storage::replica_crypto::REPLICA_ENVELOPE_VERSION,
            content_id: self.content_id.clone(),
            key_id: self.key_id.clone(),
            nonce_b64: self.nonce_b64.clone(),
            ciphertext_b64: base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&self.bytes),
        }
    }
}

pub(crate) struct OutgoingReplica {
    pub content_id: String,
    pub peer_fp: String,
    pub chunks: u32,
    pub ciphertext: Vec<u8>,
    pub started_at: i64,
    pub enviado: bool,
}

impl NetworkEngine {
    pub fn replica_transfer_send(&self, peer_fp: &str, content_id: &str) -> Result<String> {
        if !self.is_accepted_friend(peer_fp) {
            return Err(DistorrentError::Protocol(
                "réplica só é enviada para amigo aceito".into(),
            ));
        }
        let export = self.store.replica_store_export(content_id)?;
        if export.envelope.content_id != export.wrapped.content_id {
            return Err(DistorrentError::Protocol(
                "réplica exportada com ids divergentes".into(),
            ));
        }
        let ct = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&export.envelope.ciphertext_b64)
            .map_err(|_| DistorrentError::Protocol("ciphertext de réplica inválido".into()))?;
        let ct_len = ct_len_para(export.size).ok_or_else(|| {
            DistorrentError::Protocol("réplica acima do teto de transporte".into())
        })?;
        if ct.len() != ct_len {
            return Err(DistorrentError::Protocol(
                "ciphertext de réplica com tamanho divergente".into(),
            ));
        }
        let chunks = chunks_para(ct_len);
        self.replica_purge_expirados();
        {
            let mut out = self.replica_out.lock().unwrap_or_else(|e| e.into_inner());
            if out.len() >= REPLICA_MAX_OUTBOUND {
                return Err(DistorrentError::Protocol(
                    "muitas transferências de réplica em andamento".into(),
                ));
            }
            let mut nonce = [0u8; 16];
            use rand::RngCore as _;
            rand::rngs::OsRng.fill_bytes(&mut nonce);
            let transfer_id = hex::encode(nonce);
            out.insert(
                transfer_id.clone(),
                OutgoingReplica {
                    content_id: export.envelope.content_id.clone(),
                    peer_fp: peer_fp.to_string(),
                    chunks,
                    ciphertext: ct,
                    started_at: crate::identity::now_ms(),
                    enviado: false,
                },
            );
            let frame = SecureFrame::ReplicaOffer {
                transfer_id: transfer_id.clone(),
                content_id: export.envelope.content_id,
                key_id: export.envelope.key_id,
                size: export.size,
                chunks,
                plaintext_hash: export.plaintext_hash,
                nonce_b64: export.envelope.nonce_b64,
                wrapped: export.wrapped,
            };
            let _ = self
                .cmd_tx
                .send(EngineCmd::SendToPeer(peer_fp.to_string(), frame));
            Ok(transfer_id)
        }
    }

    pub(crate) fn replica_purge_expirados(&self) {
        let now = crate::identity::now_ms();
        {
            let mut out = self.replica_out.lock().unwrap_or_else(|e| e.into_inner());
            out.retain(|_, v| now.saturating_sub(v.started_at) <= REPLICA_TRANSFER_TTL_MS);
        }
        {
            let mut inb = self.replica_in.lock().unwrap_or_else(|e| e.into_inner());
            inb.retain(|_, v| !v.expirado(now));
        }
    }

    pub(crate) fn replica_enviar_chunks(
        self: &Arc<Self>,
        peer_fp: &str,
        transfer_id: &str,
    ) -> bool {
        let dados = {
            let mut out = self.replica_out.lock().unwrap_or_else(|e| e.into_inner());
            let Some(t) = out.get_mut(transfer_id) else {
                return false;
            };
            if t.peer_fp != peer_fp || t.enviado {
                return false;
            }
            t.enviado = true;
            (t.ciphertext.clone(), t.chunks)
        };
        let engine = self.clone();
        let peer = peer_fp.to_string();
        let tid = transfer_id.to_string();
        tokio::spawn(async move {
            let (ct, chunks) = dados;
            for i in 0..chunks as usize {
                let inicio = i * REPLICA_CHUNK_BYTES;
                let fim = std::cmp::min(inicio + REPLICA_CHUNK_BYTES, ct.len());
                let frame = SecureFrame::ReplicaChunk {
                    transfer_id: tid.clone(),
                    index: i as u32,
                    data_b64: base64::engine::general_purpose::URL_SAFE_NO_PAD
                        .encode(&ct[inicio..fim]),
                };
                if engine
                    .cmd_tx
                    .send(EngineCmd::SendToPeer(peer.clone(), frame))
                    .is_err()
                {
                    return;
                }
                if i % 8 == 7 {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::replica_crypto::{random_content_key, seal_replica, wrap_content_key};
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use rand::rngs::OsRng;
    use x25519_dalek::{PublicKey, StaticSecret};

    fn oferta(
        plain: &[u8],
        content_id: &str,
        chunks_override: Option<u32>,
    ) -> (IncomingReplica, Vec<u8>, StaticSecret) {
        let secret = StaticSecret::random_from_rng(OsRng);
        let recipient = PublicKey::from(&secret);
        let key = random_content_key();
        let envelope = seal_replica(&key, content_id, plain).unwrap();
        let wrapped = wrap_content_key(&recipient, &key, content_id).unwrap();
        let ct = URL_SAFE_NO_PAD.decode(&envelope.ciphertext_b64).unwrap();
        let chunks = chunks_override.unwrap_or_else(|| chunks_para(ct.len()));
        let hash = blake3::hash(plain).to_hex().to_string();
        let inc = IncomingReplica::novo(
            "peer-test",
            &"ab".repeat(16),
            content_id,
            &envelope.key_id,
            plain.len() as i64,
            chunks,
            &hash,
            &envelope.nonce_b64,
            wrapped,
        )
        .unwrap();
        (inc, ct, secret)
    }

    #[test]
    fn monta_chunks_fora_de_ordem_e_grava_sem_abrir() {
        let plain = vec![7u8; REPLICA_CHUNK_BYTES * 2 + 123];
        let (mut inc, ct, secret) = oferta(&plain, "file-monta", None);
        for i in (0..inc.chunks).rev() {
            let inicio = i as usize * REPLICA_CHUNK_BYTES;
            let fim = std::cmp::min(inicio + REPLICA_CHUNK_BYTES, ct.len());
            inc.push_chunk(i, &ct[inicio..fim]).unwrap();
        }
        assert!(inc.completo());
        let envelope = inc.envelope();
        assert_eq!(
            URL_SAFE_NO_PAD.decode(&envelope.ciphertext_b64).unwrap(),
            ct
        );
        let dir = tempfile::tempdir().unwrap();
        let host = Store::open(&dir.path().join("host.db")).unwrap();
        host.replica_store_put_sealed(&envelope, &inc.wrapped, inc.size, &inc.plaintext_hash)
            .unwrap();
        assert_eq!(host.replica_store_open("file-monta").is_err(), true);
        assert_eq!(
            host.replica_store_open_with(&secret, "file-monta").unwrap(),
            plain
        );
    }

    #[test]
    fn recusa_chunk_repetido_tamanho_errado_e_chunks_incompativeis() {
        let plain = vec![1u8; REPLICA_CHUNK_BYTES + 5];
        let (mut inc, ct, _) = oferta(&plain, "file-recusa", None);
        inc.push_chunk(0, &ct[..REPLICA_CHUNK_BYTES]).unwrap();
        assert!(inc.push_chunk(0, &ct[..REPLICA_CHUNK_BYTES]).is_err());
        let inicio = REPLICA_CHUNK_BYTES;
        assert!(inc.push_chunk(1, &ct[inicio..inicio + 1]).is_err());
        assert!(!inc.completo());

        let secret = StaticSecret::random_from_rng(OsRng);
        let recipient = PublicKey::from(&secret);
        let key = random_content_key();
        let envelope = seal_replica(&key, "file-x", b"x").unwrap();
        let wrapped = wrap_content_key(&recipient, &key, "file-x").unwrap();
        let hash = blake3::hash(b"x").to_hex().to_string();
        assert!(IncomingReplica::novo(
            "peer",
            &"cd".repeat(16),
            "file-x",
            &envelope.key_id,
            1,
            99,
            &hash,
            &envelope.nonce_b64,
            wrapped.clone()
        )
        .is_err());
        assert!(IncomingReplica::novo(
            "peer",
            "curto",
            "file-x",
            &envelope.key_id,
            1,
            1,
            &hash,
            &envelope.nonce_b64,
            wrapped
        )
        .is_err());
    }

    #[test]
    fn teto_de_transporte_limita_tamanho() {
        assert!(ct_len_para(-1).is_none());
        assert!(ct_len_para(REPLICA_TRANSFER_MAX_BYTES + 1).is_none());
        assert_eq!(ct_len_para(0), Some(16));
        assert_eq!(chunks_para(16), 1);
        assert_eq!(chunks_para(REPLICA_CHUNK_BYTES + 1), 2);
    }
}
