// Criptografia de réplicas (DI Parte 7.5).
// O peer que guarda a réplica recebe só ciphertext; a chave de conteúdo é
// embrulhada para o destinatário autorizado com X25519 + HKDF + XChaCha20-Poly1305.
// Não há algoritmo caseiro: ECDH e AEAD vêm de crates consolidados.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};

use super::DistorrentError;

pub const REPLICA_ENVELOPE_VERSION: u8 = 1;
pub const REPLICA_KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const CONTENT_ID_MAX: usize = 128;
const SEAL_AAD_DOMAIN: &[u8] = b"distorrent/replica-seal/v1";
const WRAP_AAD_DOMAIN: &[u8] = b"distorrent/replica-key/v1";
const WRAP_INFO: &[u8] = b"distorrent/replica-wrap/v1";

/// Chave simétrica de um conteúdo. Zeroizada ao sair de escopo.
pub struct ContentKey([u8; REPLICA_KEY_LEN]);

impl ContentKey {
    pub fn from_bytes(bytes: [u8; REPLICA_KEY_LEN]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; REPLICA_KEY_LEN] {
        &self.0
    }

    /// Identificador público da chave (não permite derivar a chave).
    pub fn key_id(&self) -> String {
        hex::encode(&blake3::hash(&self.0).as_bytes()[..8])
    }
}

impl Clone for ContentKey {
    fn clone(&self) -> Self {
        Self(self.0)
    }
}

impl Drop for ContentKey {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

/// Réplica cifrada em repouso. `content_id` e `key_id` viajam em claro para
/// permitir seleção/rotação; o conteúdo em si só abre com a chave certa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplicaEnvelope {
    pub version: u8,
    pub content_id: String,
    pub key_id: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

/// Chave de conteúdo embrulhada para um destinatário (sealed box).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WrappedReplicaKey {
    pub version: u8,
    pub content_id: String,
    pub key_id: String,
    pub ephemeral_public_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

pub fn random_content_key() -> ContentKey {
    let mut key = [0u8; REPLICA_KEY_LEN];
    OsRng.fill_bytes(&mut key);
    ContentKey(key)
}

pub(crate) fn valid_content_id(content_id: &str) -> Result<&str, DistorrentError> {
    let id = content_id.trim();
    if id.is_empty() || id.len() > CONTENT_ID_MAX || id.chars().any(|c| c.is_control()) {
        return Err(DistorrentError::Protocol(
            "content_id inválido para réplica cifrada".into(),
        ));
    }
    Ok(id)
}

fn seal_aad(content_id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(SEAL_AAD_DOMAIN.len() + 4 + content_id.len());
    aad.extend_from_slice(SEAL_AAD_DOMAIN);
    aad.extend_from_slice(&(content_id.len() as u32).to_be_bytes());
    aad.extend_from_slice(content_id.as_bytes());
    aad
}

fn wrap_aad(content_id: &str, ephemeral_pub: &[u8; 32], recipient_pub: &[u8; 32]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(WRAP_AAD_DOMAIN.len() + 4 + content_id.len() + 64);
    aad.extend_from_slice(WRAP_AAD_DOMAIN);
    aad.extend_from_slice(&(content_id.len() as u32).to_be_bytes());
    aad.extend_from_slice(content_id.as_bytes());
    aad.extend_from_slice(ephemeral_pub);
    aad.extend_from_slice(recipient_pub);
    aad
}

fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(key))
}

/// Cifra a réplica para armazenamento. O AAD amarra versão e content_id:
/// trocar o id ou rebaixar a versão faz a abertura falhar.
pub fn seal_replica(
    key: &ContentKey,
    content_id: &str,
    plaintext: &[u8],
) -> Result<ReplicaEnvelope, DistorrentError> {
    let content_id = valid_content_id(content_id)?;
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let aad = seal_aad(content_id);
    let ciphertext = cipher(key.as_bytes())
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| DistorrentError::Protocol("falha ao cifrar réplica".into()))?;
    Ok(ReplicaEnvelope {
        version: REPLICA_ENVELOPE_VERSION,
        content_id: content_id.to_string(),
        key_id: key.key_id(),
        nonce_b64: URL_SAFE_NO_PAD.encode(nonce),
        ciphertext_b64: URL_SAFE_NO_PAD.encode(ciphertext),
    })
}

/// Abre a réplica e devolve o conteúdo original. Qualquer adulteração,
/// chave errada, id trocado ou versão diferente retorna erro.
pub fn open_replica(
    key: &ContentKey,
    envelope: &ReplicaEnvelope,
) -> Result<Vec<u8>, DistorrentError> {
    if envelope.version != REPLICA_ENVELOPE_VERSION {
        return Err(DistorrentError::Protocol(
            "versão de réplica cifrada não suportada".into(),
        ));
    }
    let content_id = valid_content_id(&envelope.content_id)?;
    if envelope.key_id != key.key_id() {
        return Err(DistorrentError::Protocol(
            "réplica cifrada com chave diferente".into(),
        ));
    }
    let nonce = URL_SAFE_NO_PAD
        .decode(&envelope.nonce_b64)
        .map_err(|_| DistorrentError::Protocol("nonce de réplica inválido".into()))?;
    if nonce.len() != NONCE_LEN {
        return Err(DistorrentError::Protocol(
            "nonce de réplica inválido".into(),
        ));
    }
    let ciphertext = URL_SAFE_NO_PAD
        .decode(&envelope.ciphertext_b64)
        .map_err(|_| DistorrentError::Protocol("réplica cifrada inválida".into()))?;
    let aad = seal_aad(content_id);
    cipher(key.as_bytes())
        .decrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| DistorrentError::Protocol("réplica cifrada não abre".into()))
}

/// Deriva a chave X25519 de réplica do segredo da identidade. HKDF com
/// contexto próprio mantém a chave de réplica separada da chave de assinatura;
/// o mesmo segredo de conta gera a mesma chave em outro aparelho.
pub fn replica_secret_from_identity(
    identity_secret_hex: &str,
) -> Result<StaticSecret, DistorrentError> {
    let raw = hex::decode(identity_secret_hex.trim())
        .map_err(|_| DistorrentError::Protocol("segredo da identidade inválido".into()))?;
    if raw.len() != REPLICA_KEY_LEN {
        return Err(DistorrentError::Protocol(
            "segredo da identidade com tamanho errado".into(),
        ));
    }
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(b"distorrent/replica-key-salt/v1"), &raw);
    let mut out = [0u8; REPLICA_KEY_LEN];
    hk.expand(b"distorrent/replica-key/v1", &mut out)
        .map_err(|_| DistorrentError::Protocol("HKDF da chave de réplica falhou".into()))?;
    Ok(StaticSecret::from(out))
}

/// Valida a oferta de transporte antes de aceitar chunks: o ciphertext chega
/// depois, então o host confere ids, nonce e chave embrulhada sem alocar bytes.
pub fn validate_replica_offer(
    content_id: &str,
    key_id: &str,
    nonce_b64: &str,
    wrapped: &WrappedReplicaKey,
) -> Result<(), DistorrentError> {
    let content_id = valid_content_id(content_id)?;
    if wrapped.version != REPLICA_ENVELOPE_VERSION {
        return Err(DistorrentError::Protocol(
            "versão de réplica cifrada não suportada".into(),
        ));
    }
    if key_id.len() != 16 || !key_id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(DistorrentError::Protocol(
            "key_id de réplica inválido".into(),
        ));
    }
    if wrapped.content_id != content_id || wrapped.key_id != key_id {
        return Err(DistorrentError::Protocol(
            "chave embrulhada não corresponde à oferta".into(),
        ));
    }
    let nonce = URL_SAFE_NO_PAD
        .decode(nonce_b64)
        .map_err(|_| DistorrentError::Protocol("nonce de réplica inválido".into()))?;
    if nonce.len() != NONCE_LEN {
        return Err(DistorrentError::Protocol(
            "nonce de réplica inválido".into(),
        ));
    }
    let ephemeral = URL_SAFE_NO_PAD
        .decode(&wrapped.ephemeral_public_b64)
        .map_err(|_| DistorrentError::Protocol("chave efêmera inválida".into()))?;
    if ephemeral.len() != 32 {
        return Err(DistorrentError::Protocol("chave efêmera inválida".into()));
    }
    let wrap_nonce = URL_SAFE_NO_PAD
        .decode(&wrapped.nonce_b64)
        .map_err(|_| DistorrentError::Protocol("nonce de chave inválido".into()))?;
    if wrap_nonce.len() != NONCE_LEN {
        return Err(DistorrentError::Protocol("nonce de chave inválido".into()));
    }
    let wrapped_key = URL_SAFE_NO_PAD
        .decode(&wrapped.ciphertext_b64)
        .map_err(|_| DistorrentError::Protocol("chave embrulhada inválida".into()))?;
    if wrapped_key.len() != REPLICA_KEY_LEN + 16 {
        return Err(DistorrentError::Protocol(
            "chave embrulhada com tamanho errado".into(),
        ));
    }
    Ok(())
}

/// Confere a forma do envelope e da chave embrulhada sem ter a chave. É o que
/// o host pode validar ao aceitar uma réplica de outra conta: ele guarda o
/// ciphertext e a chave embrulhada, mas não consegue abrir o conteúdo.
pub fn validate_sealed(
    envelope: &ReplicaEnvelope,
    wrapped: &WrappedReplicaKey,
) -> Result<(), DistorrentError> {
    if envelope.version != REPLICA_ENVELOPE_VERSION || wrapped.version != REPLICA_ENVELOPE_VERSION {
        return Err(DistorrentError::Protocol(
            "versão de réplica cifrada não suportada".into(),
        ));
    }
    let content_id = valid_content_id(&envelope.content_id)?;
    if wrapped.content_id != content_id {
        return Err(DistorrentError::Protocol(
            "chave embrulhada para outro conteúdo".into(),
        ));
    }
    if envelope.key_id != wrapped.key_id {
        return Err(DistorrentError::Protocol(
            "chave embrulhada não corresponde ao envelope".into(),
        ));
    }
    let nonce = URL_SAFE_NO_PAD
        .decode(&envelope.nonce_b64)
        .map_err(|_| DistorrentError::Protocol("nonce de réplica inválido".into()))?;
    if nonce.len() != NONCE_LEN {
        return Err(DistorrentError::Protocol(
            "nonce de réplica inválido".into(),
        ));
    }
    let ciphertext = URL_SAFE_NO_PAD
        .decode(&envelope.ciphertext_b64)
        .map_err(|_| DistorrentError::Protocol("réplica cifrada inválida".into()))?;
    if ciphertext.len() < 16 {
        return Err(DistorrentError::Protocol(
            "réplica cifrada sem tag de autenticação".into(),
        ));
    }
    let ephemeral = URL_SAFE_NO_PAD
        .decode(&wrapped.ephemeral_public_b64)
        .map_err(|_| DistorrentError::Protocol("chave efêmera inválida".into()))?;
    if ephemeral.len() != 32 {
        return Err(DistorrentError::Protocol("chave efêmera inválida".into()));
    }
    let wrap_nonce = URL_SAFE_NO_PAD
        .decode(&wrapped.nonce_b64)
        .map_err(|_| DistorrentError::Protocol("nonce de chave inválido".into()))?;
    if wrap_nonce.len() != NONCE_LEN {
        return Err(DistorrentError::Protocol("nonce de chave inválido".into()));
    }
    let wrapped_key = URL_SAFE_NO_PAD
        .decode(&wrapped.ciphertext_b64)
        .map_err(|_| DistorrentError::Protocol("chave embrulhada inválida".into()))?;
    if wrapped_key.len() != REPLICA_KEY_LEN + 16 {
        return Err(DistorrentError::Protocol(
            "chave embrulhada com tamanho errado".into(),
        ));
    }
    Ok(())
}

/// Embrulha a chave de conteúdo para um destinatário. O remetente usa uma
/// chave efêmera; só o destinatário indicado consegue abrir.
pub fn wrap_content_key(
    recipient: &PublicKey,
    key: &ContentKey,
    content_id: &str,
) -> Result<WrappedReplicaKey, DistorrentError> {
    let content_id = valid_content_id(content_id)?;
    let ephemeral = StaticSecret::random_from_rng(OsRng);
    let ephemeral_pub = PublicKey::from(&ephemeral).to_bytes();
    let shared = ephemeral.diffie_hellman(recipient);
    if shared.as_bytes().iter().all(|b| *b == 0) {
        return Err(DistorrentError::Protocol(
            "chave pública de réplica inválida".into(),
        ));
    }
    let salt = {
        let mut s = Vec::with_capacity(64);
        s.extend_from_slice(&ephemeral_pub);
        s.extend_from_slice(recipient.as_bytes());
        s
    };
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(&salt), shared.as_bytes());
    let mut wrap_key = [0u8; REPLICA_KEY_LEN];
    hk.expand(WRAP_INFO, &mut wrap_key)
        .map_err(|_| DistorrentError::Protocol("HKDF da chave de réplica falhou".into()))?;

    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let aad = wrap_aad(content_id, &ephemeral_pub, recipient.as_bytes());
    let ciphertext = cipher(&wrap_key)
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: key.as_bytes(),
                aad: &aad,
            },
        )
        .map_err(|_| DistorrentError::Protocol("falha ao embrulhar chave de réplica".into()))?;
    wrap_key.fill(0);
    Ok(WrappedReplicaKey {
        version: REPLICA_ENVELOPE_VERSION,
        content_id: content_id.to_string(),
        key_id: key.key_id(),
        ephemeral_public_b64: URL_SAFE_NO_PAD.encode(ephemeral_pub),
        nonce_b64: URL_SAFE_NO_PAD.encode(nonce),
        ciphertext_b64: URL_SAFE_NO_PAD.encode(ciphertext),
    })
}

/// Abre a chave embrulhada com a chave estática do destinatário.
pub fn unwrap_content_key(
    recipient_secret: &StaticSecret,
    wrapped: &WrappedReplicaKey,
    content_id: &str,
) -> Result<ContentKey, DistorrentError> {
    if wrapped.version != REPLICA_ENVELOPE_VERSION {
        return Err(DistorrentError::Protocol(
            "versão de chave de réplica não suportada".into(),
        ));
    }
    let expected_id = valid_content_id(content_id)?;
    if wrapped.content_id != expected_id {
        return Err(DistorrentError::Protocol(
            "chave embrulhada para outro conteúdo".into(),
        ));
    }
    let ephemeral_pub: [u8; 32] = URL_SAFE_NO_PAD
        .decode(&wrapped.ephemeral_public_b64)
        .map_err(|_| DistorrentError::Protocol("chave efêmera inválida".into()))?
        .try_into()
        .map_err(|_| DistorrentError::Protocol("chave efêmera inválida".into()))?;
    let recipient_pub = PublicKey::from(recipient_secret).to_bytes();
    let shared = recipient_secret.diffie_hellman(&PublicKey::from(ephemeral_pub));
    if shared.as_bytes().iter().all(|b| *b == 0) {
        return Err(DistorrentError::Protocol(
            "chave pública de réplica inválida".into(),
        ));
    }
    let salt = {
        let mut s = Vec::with_capacity(64);
        s.extend_from_slice(&ephemeral_pub);
        s.extend_from_slice(&recipient_pub);
        s
    };
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(&salt), shared.as_bytes());
    let mut wrap_key = [0u8; REPLICA_KEY_LEN];
    hk.expand(WRAP_INFO, &mut wrap_key)
        .map_err(|_| DistorrentError::Protocol("HKDF da chave de réplica falhou".into()))?;

    let nonce = URL_SAFE_NO_PAD
        .decode(&wrapped.nonce_b64)
        .map_err(|_| DistorrentError::Protocol("nonce de chave inválido".into()))?;
    if nonce.len() != NONCE_LEN {
        return Err(DistorrentError::Protocol("nonce de chave inválido".into()));
    }
    let ciphertext = URL_SAFE_NO_PAD
        .decode(&wrapped.ciphertext_b64)
        .map_err(|_| DistorrentError::Protocol("chave embrulhada inválida".into()))?;
    let aad = wrap_aad(expected_id, &ephemeral_pub, &recipient_pub);
    let plain = cipher(&wrap_key)
        .decrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| DistorrentError::Protocol("chave de réplica não abre".into()))?;
    wrap_key.fill(0);
    let bytes: [u8; REPLICA_KEY_LEN] = plain
        .try_into()
        .map_err(|_| DistorrentError::Protocol("chave de réplica com tamanho errado".into()))?;
    let key = ContentKey::from_bytes(bytes);
    if key.key_id() != wrapped.key_id {
        return Err(DistorrentError::Protocol(
            "chave de réplica não corresponde ao id".into(),
        ));
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keypair() -> (StaticSecret, PublicKey) {
        let secret = StaticSecret::random_from_rng(OsRng);
        let public = PublicKey::from(&secret);
        (secret, public)
    }

    #[test]
    fn replica_cifrada_abre_com_a_chave_certa() {
        let key = random_content_key();
        let envelope = seal_replica(&key, "file-1", b"conteudo original").unwrap();
        assert_ne!(
            URL_SAFE_NO_PAD.decode(&envelope.ciphertext_b64).unwrap(),
            b"conteudo original"
        );
        assert_eq!(open_replica(&key, &envelope).unwrap(), b"conteudo original");
    }

    #[test]
    fn chave_errada_e_adulteracao_nao_abrem() {
        let key = random_content_key();
        let outra = random_content_key();
        let envelope = seal_replica(&key, "file-1", b"segredo").unwrap();
        assert!(open_replica(&outra, &envelope).is_err());

        let mut adulterado = envelope.clone();
        let mut bytes = URL_SAFE_NO_PAD.decode(&adulterado.ciphertext_b64).unwrap();
        bytes[0] ^= 1;
        adulterado.ciphertext_b64 = URL_SAFE_NO_PAD.encode(bytes);
        assert!(open_replica(&key, &adulterado).is_err());

        let mut trocado = envelope.clone();
        trocado.content_id = "file-2".into();
        assert!(open_replica(&key, &trocado).is_err());

        let mut versao = envelope;
        versao.version = 2;
        assert!(open_replica(&key, &versao).is_err());
    }

    #[test]
    fn chave_embrulhada_so_abre_para_o_destinatario() {
        let (alice, alice_pub) = keypair();
        let (bob, bob_pub) = keypair();
        let key = random_content_key();
        let wrapped = wrap_content_key(&bob_pub, &key, "file-9").unwrap();

        let aberta = unwrap_content_key(&bob, &wrapped, "file-9").unwrap();
        assert_eq!(aberta.as_bytes(), key.as_bytes());
        assert!(unwrap_content_key(&alice, &wrapped, "file-9").is_err());
        assert!(unwrap_content_key(&bob, &wrapped, "outro").is_err());

        let mut adulterada = wrapped;
        adulterada.ephemeral_public_b64 = URL_SAFE_NO_PAD.encode(alice_pub.to_bytes());
        assert!(unwrap_content_key(&bob, &adulterada, "file-9").is_err());
    }

    #[test]
    fn id_de_chave_nao_revela_a_chave() {
        let key = random_content_key();
        let id = key.key_id();
        assert_eq!(id.len(), 16);
        assert!(!id.contains(&hex::encode(key.as_bytes())));
        assert_ne!(id, random_content_key().key_id());
    }

    #[test]
    fn content_id_invalido_e_recusado() {
        let key = random_content_key();
        assert!(seal_replica(&key, "  ", b"x").is_err());
        assert!(seal_replica(&key, &"a".repeat(CONTENT_ID_MAX + 1), b"x").is_err());
        assert!(wrap_content_key(
            &PublicKey::from(&StaticSecret::random_from_rng(OsRng)),
            &key,
            ""
        )
        .is_err());
    }

    #[test]
    fn ciphertext_nao_contem_plaintext_variado() {
        let key = random_content_key();
        let mut vistos = std::collections::HashSet::new();
        for _ in 0..16 {
            let envelope = seal_replica(&key, "file-x", b"mesmo conteudo").unwrap();
            assert!(vistos.insert(envelope.ciphertext_b64));
        }
    }

    #[test]
    fn chave_de_replica_deriva_do_segredo_da_identidade() {
        let identidade = "11".repeat(32);
        let a = replica_secret_from_identity(&identidade).unwrap();
        let b = replica_secret_from_identity(&identidade).unwrap();
        assert_eq!(a.to_bytes(), b.to_bytes());
        let outra = replica_secret_from_identity(&"22".repeat(32)).unwrap();
        assert_ne!(a.to_bytes(), outra.to_bytes());
        assert!(replica_secret_from_identity("xyz").is_err());
        assert!(replica_secret_from_identity(&"11".repeat(31)).is_err());
    }

    #[test]
    fn oferta_de_transporte_recusa_id_nonce_e_chave_trocados() {
        let (_, recipient) = keypair();
        let key = random_content_key();
        let envelope = seal_replica(&key, "file-offer", b"conteudo").unwrap();
        let wrapped = wrap_content_key(&recipient, &key, "file-offer").unwrap();
        assert!(validate_replica_offer(
            &envelope.content_id,
            &envelope.key_id,
            &envelope.nonce_b64,
            &wrapped
        )
        .is_ok());

        assert!(validate_replica_offer(
            "file-offer",
            &envelope.key_id,
            &URL_SAFE_NO_PAD.encode([0u8; 23]),
            &wrapped
        )
        .is_err());
        assert!(validate_replica_offer(
            "file-offer",
            &random_content_key().key_id(),
            &envelope.nonce_b64,
            &wrapped
        )
        .is_err());
        assert!(validate_replica_offer(
            "outro-id",
            &envelope.key_id,
            &envelope.nonce_b64,
            &wrapped
        )
        .is_err());
    }

    #[test]
    fn validacao_do_host_aceita_par_correto_e_recusa_troca() {
        let (_, recipient) = keypair();
        let key = random_content_key();
        let envelope = seal_replica(&key, "file-valid", b"conteudo").unwrap();
        let wrapped = wrap_content_key(&recipient, &key, "file-valid").unwrap();
        assert!(validate_sealed(&envelope, &wrapped).is_ok());

        let mut outro_id = wrapped.clone();
        outro_id.content_id = "file-outro".into();
        assert!(validate_sealed(&envelope, &outro_id).is_err());

        let mut outra_chave = wrapped.clone();
        outra_chave.key_id = random_content_key().key_id();
        assert!(validate_sealed(&envelope, &outra_chave).is_err());

        let mut versao = envelope.clone();
        versao.version = 7;
        assert!(validate_sealed(&versao, &wrapped).is_err());
    }
}
