//! Migração de identidade entre dois aparelhos da mesma rede local.
//!
//! Leva a chave privada (dentro do cofre cifrado por senha) e o perfil para um
//! aparelho novo, sem servidor: código de uso único com PSK de 32 bytes, X25519
//! efêmero, HKDF-SHA256 e ChaCha20-Poly1305. Não existe revogação remota — a
//! única garantia contra duas cópias é apagar o aparelho antigo depois.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Duration;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::identity::{fingerprint_matches, now_ms, Identity, Keypair};
use crate::{DistorrentError, Result};

pub const CODE_PREFIX: &str = "distorrent://migrate?code=";
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
pub const SESSION_TIMEOUT: Duration = Duration::from_secs(5 * 60);
pub const AUTH_NONCE_LEN: usize = 16;
/// ACK significa "recebido e validado": a importação real depende da
/// confirmação do usuário no aparelho novo (migration_host_confirm).
pub const ACK_MEANING: &str = "recebido e validado (nao garante importacao)";

const CODE_VERSION: &str = "DTMIG1";
const CODE_MAX_LEN: usize = 1024;
const CODE_RAW_MAX_LEN: usize = 512;
const CODE_TTL_MS: i64 = 10 * 60 * 1000;
// O listener da sessão morre em 5 min (SESSION_TIMEOUT); o código expira junto
// para a UI não prometer uma janela maior do que a real.
const HOST_CODE_TTL_MS: i64 = 5 * 60 * 1000;
const HANDSHAKE_LEN: usize = 48;
const NONCE_LEN: usize = 16;
const TAG_LEN: usize = 16;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const SEND_TIMEOUT: Duration = Duration::from_secs(60);
const MIN_VAULT_BLOB_LEN: usize = 88;
const MAX_VAULT_BLOB_LEN: usize = 64 * 1024;
const HKDF_INFO: &[u8] = b"distorrent/v1/migration";

fn protocol_err(msg: &str) -> DistorrentError {
    DistorrentError::Protocol(msg.to_string())
}

fn crypto_err(msg: &str) -> DistorrentError {
    DistorrentError::Crypto(msg.to_string())
}

/// Código que o aparelho novo mostra (e o antigo cola). O `secret` nunca deve
/// ser logado nem exibido separado do código.
#[derive(Clone)]
pub struct PairingCode {
    addr: SocketAddr,
    eph_pub: [u8; 32],
    secret: [u8; 32],
    exp_ms: i64,
}

impl std::fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingCode")
            .field("addr", &self.addr)
            .field("exp_ms", &self.exp_ms)
            .field("secret", &"[oculto]")
            .finish()
    }
}

impl PairingCode {
    pub fn new(addr: SocketAddr, eph_pub: [u8; 32], secret: [u8; 32], exp_ms: i64) -> Result<Self> {
        let code = Self {
            addr,
            eph_pub,
            secret,
            exp_ms,
        };
        code.validate_at(now_ms())?;
        Ok(code)
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn exp_ms(&self) -> i64 {
        self.exp_ms
    }

    pub fn is_expired(&self) -> bool {
        self.exp_ms <= now_ms()
    }

    fn validate_at(&self, now: i64) -> Result<()> {
        if self.addr.port() == 0 {
            return Err(protocol_err("código sem porta"));
        }
        let IpAddr::V4(ip) = self.addr.ip() else {
            return Err(protocol_err("código com endereço não suportado"));
        };
        let local = ip.is_private() || ip.is_loopback() || ip.is_link_local();
        let invalido = ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast();
        if !local || invalido {
            return Err(protocol_err("código fora da rede local"));
        }
        if self.eph_pub == [0u8; 32] {
            return Err(protocol_err("código sem chave efêmera válida"));
        }
        if self.secret == [0u8; 32] {
            return Err(protocol_err("código sem segredo válido"));
        }
        if self.exp_ms <= now {
            return Err(protocol_err("código de pareamento expirado"));
        }
        if self.exp_ms - now > CODE_TTL_MS {
            return Err(protocol_err("código com validade acima do permitido"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let raw = format!(
            "{CODE_VERSION}|{}|{}|{}|{}",
            self.addr,
            hex::encode(self.eph_pub),
            hex::encode(self.secret),
            self.exp_ms
        );
        format!("{CODE_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw))
    }

    pub fn decode(input: &str) -> Result<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(protocol_err("cole o código de pareamento"));
        }
        if trimmed.len() > CODE_MAX_LEN {
            return Err(protocol_err("código de pareamento grande demais"));
        }
        let body = trimmed.strip_prefix(CODE_PREFIX).unwrap_or(trimmed);
        let raw = URL_SAFE_NO_PAD
            .decode(body)
            .map_err(|_| protocol_err("código de pareamento ilegível"))?;
        if raw.is_empty() || raw.len() > CODE_RAW_MAX_LEN {
            return Err(protocol_err("código de pareamento inválido"));
        }
        let text =
            std::str::from_utf8(&raw).map_err(|_| protocol_err("código de pareamento inválido"))?;
        let parts: Vec<&str> = text.split('|').collect();
        if parts.len() != 5 || parts[0] != CODE_VERSION {
            return Err(protocol_err("versão de código não suportada"));
        }
        let addr: SocketAddr = parts[1]
            .parse()
            .map_err(|_| protocol_err("endereço inválido no código"))?;
        let eph_pub = decode_hex32(parts[2])?;
        let secret = decode_hex32(parts[3])?;
        let exp_ms: i64 = parts[4]
            .parse()
            .map_err(|_| protocol_err("validade inválida no código"))?;
        let code = Self {
            addr,
            eph_pub,
            secret,
            exp_ms,
        };
        code.validate_at(now_ms())?;
        Ok(code)
    }
}

fn decode_hex32(s: &str) -> Result<[u8; 32]> {
    if s.len() != 64 {
        return Err(protocol_err("chave inválida no código"));
    }
    let bytes = hex::decode(s).map_err(|_| protocol_err("chave inválida no código"))?;
    bytes
        .try_into()
        .map_err(|_| protocol_err("chave inválida no código"))
}

pub fn random_secret() -> [u8; 32] {
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    secret
}

pub fn ephemeral_keypair() -> (x25519_dalek::StaticSecret, [u8; 32]) {
    let secret = x25519_dalek::StaticSecret::random_from_rng(OsRng);
    let public = x25519_dalek::PublicKey::from(&secret).to_bytes();
    (secret, public)
}

pub fn random_host_id() -> String {
    let mut id = [0u8; 16];
    OsRng.fill_bytes(&mut id);
    hex::encode(id)
}

fn random_nonce() -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    nonce
}

/// IP da interface que o sistema usaria para sair para a internet — o mesmo
/// truque de rota do `local_ipv4_addresses`, sem enviar pacote.
pub fn best_local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
        _ => None,
    }
}

/// Papel no handshake: define qual metade da chave HKDF cifra e qual decifra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionRole {
    Source,
    Host,
}

/// Cifra de sessão com chaves e contadores independentes por direção: reusar
/// (chave, nonce) em ChaCha20-Poly1305 destrói o AEAD, então cada sentido tem
/// sua própria chave e cada frame consome um contador monotônico.
pub struct SessionCipher {
    send_cipher: ChaCha20Poly1305,
    recv_cipher: ChaCha20Poly1305,
    send_counter: u64,
    recv_counter: u64,
}

impl SessionCipher {
    pub fn derive(
        secret: &[u8; 32],
        shared: &[u8],
        nonce_source: &[u8; NONCE_LEN],
        nonce_host: &[u8; NONCE_LEN],
        role: SessionRole,
    ) -> Result<Self> {
        if shared.len() != 32 || shared.iter().all(|b| *b == 0) {
            return Err(crypto_err("chave compartilhada inválida"));
        }
        let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(secret), shared);
        let mut info = Vec::with_capacity(HKDF_INFO.len() + NONCE_LEN * 2);
        info.extend_from_slice(HKDF_INFO);
        info.extend_from_slice(nonce_source);
        info.extend_from_slice(nonce_host);
        let mut okm = [0u8; 64];
        hk.expand(&info, &mut okm)
            .map_err(|e| crypto_err(&format!("hkdf: {e}")))?;
        let (send_key, recv_key) = match role {
            SessionRole::Source => (&okm[..32], &okm[32..]),
            SessionRole::Host => (&okm[32..], &okm[..32]),
        };
        Ok(Self {
            send_cipher: ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(send_key)),
            recv_cipher: ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(recv_key)),
            send_counter: 0,
            recv_counter: 0,
        })
    }

    fn nonce_for(counter: u64) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        nonce[4..].copy_from_slice(&counter.to_be_bytes());
        nonce
    }

    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        if plaintext.len() > MAX_FRAME_BYTES {
            return Err(protocol_err("payload grande demais para migrar"));
        }
        let nonce = Self::nonce_for(self.send_counter);
        self.send_counter = self
            .send_counter
            .checked_add(1)
            .ok_or_else(|| crypto_err("contador de frames esgotado"))?;
        self.send_cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext,
                    aad: HKDF_INFO,
                },
            )
            .map_err(|_| crypto_err("falha ao cifrar o frame"))
    }

    pub fn open(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        if ciphertext.len() < TAG_LEN || ciphertext.len() > MAX_FRAME_BYTES + TAG_LEN {
            return Err(protocol_err("frame com tamanho inválido"));
        }
        let nonce = Self::nonce_for(self.recv_counter);
        self.recv_counter = self
            .recv_counter
            .checked_add(1)
            .ok_or_else(|| crypto_err("contador de frames esgotado"))?;
        self.recv_cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: ciphertext,
                    aad: HKDF_INFO,
                },
            )
            .map_err(|_| crypto_err("frame não decifrou"))
    }
}

fn frame_len_ok(len: usize) -> bool {
    (TAG_LEN..=MAX_FRAME_BYTES + TAG_LEN).contains(&len)
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    cipher: &mut SessionCipher,
    plaintext: &[u8],
) -> Result<()> {
    let ciphertext = cipher.seal(plaintext)?;
    let len = u32::try_from(ciphertext.len())
        .map_err(|_| protocol_err("payload grande demais para migrar"))?;
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(&ciphertext).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
    cipher: &mut SessionCipher,
) -> Result<Vec<u8>> {
    let mut head = [0u8; 4];
    reader.read_exact(&mut head).await?;
    let len = u32::from_be_bytes(head) as usize;
    if !frame_len_ok(len) {
        return Err(protocol_err("frame com tamanho inválido"));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await?;
    cipher.open(&buf)
}

/// O que atravessa o canal: identidade pública + cofre JÁ cifrado pela senha.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MigrationPayload {
    pub identity: Identity,
    pub vault_blob_hex: String,
    pub created_ms: i64,
    #[serde(default)]
    pub auth: Option<MigrationAuthorization>,
}

pub const AUTH_DOMAIN: &[u8] = b"distorrent/migration/v1/authorize";

/// Autorização explícita do dono: assinada pela chave da identidade que está
/// sendo migrada, vinculada às duas chaves efêmeras da sessão. Um interceptador
/// do código não consegue migrar identidade alheia sem a chave privada.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MigrationAuthorization {
    pub host_eph_hex: String,
    pub source_eph_hex: String,
    pub nonce_hex: String,
    pub sig_hex: String,
}

impl MigrationAuthorization {
    fn message(&self, created_ms: i64) -> Result<Vec<u8>> {
        let host = hex::decode(&self.host_eph_hex).map_err(|_| crypto_err("host eph inválido"))?;
        let source =
            hex::decode(&self.source_eph_hex).map_err(|_| crypto_err("source eph inválido"))?;
        let nonce = hex::decode(&self.nonce_hex).map_err(|_| crypto_err("nonce inválido"))?;
        if host.len() != 32 || source.len() != 32 || nonce.len() != AUTH_NONCE_LEN {
            return Err(crypto_err("campos da autorização com tamanho errado"));
        }
        let mut msg = Vec::with_capacity(AUTH_DOMAIN.len() + 32 + 32 + AUTH_NONCE_LEN + 8);
        msg.extend_from_slice(AUTH_DOMAIN);
        msg.extend_from_slice(&host);
        msg.extend_from_slice(&source);
        msg.extend_from_slice(&nonce);
        msg.extend_from_slice(&created_ms.to_be_bytes());
        Ok(msg)
    }

    pub fn sign(
        kp: &Keypair,
        host_eph: &[u8; 32],
        source_eph: &[u8; 32],
        nonce: &[u8; AUTH_NONCE_LEN],
        created_ms: i64,
    ) -> Result<Self> {
        let auth = Self {
            host_eph_hex: hex::encode(host_eph),
            source_eph_hex: hex::encode(source_eph),
            nonce_hex: hex::encode(nonce),
            sig_hex: String::new(),
        };
        let msg = auth.message(created_ms)?;
        Ok(Self {
            sig_hex: kp.sign(&msg),
            ..auth
        })
    }

    pub fn verify(&self, pubkey_hex: &str, created_ms: i64) -> Result<()> {
        let msg = self.message(created_ms)?;
        if !Keypair::verify(pubkey_hex, &msg, &self.sig_hex)? {
            return Err(protocol_err(
                "assinatura de autorização da migração não confere",
            ));
        }
        Ok(())
    }
}

impl MigrationPayload {
    pub fn validate(&self) -> Result<()> {
        let auth = self
            .auth
            .as_ref()
            .ok_or_else(|| protocol_err("migração sem autorização assinada da identidade"))?;
        auth.verify(&self.identity.pubkey_hex, self.created_ms)?;
        if self.identity.fingerprint.is_empty() {
            return Err(protocol_err("identidade sem fingerprint"));
        }
        if self.identity.pubkey_hex.is_empty() {
            return Err(protocol_err("identidade sem chave pública"));
        }
        if !fingerprint_matches(&self.identity.fingerprint, &self.identity.pubkey_hex) {
            return Err(protocol_err("fingerprint não corresponde à chave pública"));
        }
        let blob = hex::decode(self.vault_blob_hex.trim())
            .map_err(|_| protocol_err("cofre inválido no payload"))?;
        if blob.len() < MIN_VAULT_BLOB_LEN {
            return Err(protocol_err("cofre do payload é curto demais"));
        }
        if blob.len() > MAX_VAULT_BLOB_LEN {
            return Err(protocol_err("cofre do payload é grande demais"));
        }
        if self.created_ms <= 0 {
            return Err(protocol_err("payload sem data de criação"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationAck {
    pub ok: bool,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrationPreview {
    pub nickname: String,
    pub fingerprint: String,
}

impl From<&MigrationPayload> for MigrationPreview {
    fn from(payload: &MigrationPayload) -> Self {
        Self {
            nickname: payload.identity.nickname.clone(),
            fingerprint: payload.identity.fingerprint.clone(),
        }
    }
}

/// Listener + código + chaves de uma sessão de destino.
pub struct HostSetup {
    pub listener: TcpListener,
    pub code: PairingCode,
    pub host_pub: [u8; 32],
    secret: [u8; 32],
    host_eph: x25519_dalek::StaticSecret,
}

pub async fn host_setup(bind: Ipv4Addr, advertise: Ipv4Addr) -> Result<HostSetup> {
    let advert_is_local =
        advertise.is_private() || advertise.is_loopback() || advertise.is_link_local();
    if !advert_is_local || advertise.is_unspecified() || advertise.is_broadcast() {
        return Err(protocol_err("sem endereço de rede local para o código"));
    }
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(bind), 0))
        .await
        .map_err(|_| protocol_err("não consegui abrir a porta da migração"))?;
    let port = listener
        .local_addr()
        .map_err(|_| protocol_err("não consegui ler a porta da migração"))?
        .port();
    let (host_eph, host_pub) = ephemeral_keypair();
    let secret = random_secret();
    let addr = SocketAddr::new(IpAddr::V4(advertise), port);
    let code = PairingCode::new(addr, host_pub, secret, now_ms() + HOST_CODE_TTL_MS)?;
    Ok(HostSetup {
        listener,
        code,
        host_pub,
        secret,
        host_eph,
    })
}

impl HostSetup {
    /// Aceita UMA conexão e devolve o payload validado. O listener fecha quando
    /// esta future termina ou é descartada (cancelamento).
    pub async fn accept_once(self, timeout: Duration) -> Result<MigrationPayload> {
        let deadline = tokio::time::Instant::now() + timeout;
        let HostSetup {
            listener,
            secret,
            host_eph,
            host_pub,
            ..
        } = self;
        let (mut stream, _peer) = tokio::time::timeout(timeout, listener.accept())
            .await
            .map_err(|_| protocol_err("ninguém conectou a tempo"))??;
        stream.set_nodelay(true).ok();
        let remaining = deadline
            .saturating_duration_since(tokio::time::Instant::now())
            .min(HANDSHAKE_TIMEOUT);
        let handshake = async move {
            let mut hello = [0u8; HANDSHAKE_LEN];
            stream.read_exact(&mut hello).await?;
            let mut peer_eph = [0u8; 32];
            peer_eph.copy_from_slice(&hello[..32]);
            let mut nonce_source = [0u8; NONCE_LEN];
            nonce_source.copy_from_slice(&hello[32..]);
            let shared = host_eph.diffie_hellman(&x25519_dalek::PublicKey::from(peer_eph));
            if !shared.was_contributory() {
                return Err(crypto_err("chave efêmera do aparelho antigo é inválida"));
            }
            let nonce_host = random_nonce();
            stream.write_all(&nonce_host).await?;
            stream.flush().await?;
            let mut cipher = SessionCipher::derive(
                &secret,
                shared.as_bytes(),
                &nonce_source,
                &nonce_host,
                SessionRole::Host,
            )?;
            let frame = read_frame(&mut stream, &mut cipher).await?;
            let payload: MigrationPayload = serde_json::from_slice(&frame)
                .map_err(|_| protocol_err("payload da migração ilegível"))?;
            payload.validate()?;
            // A autorização tem que descrever ESTA sessão, não outra.
            let auth = payload
                .auth
                .as_ref()
                .ok_or_else(|| protocol_err("migração sem autorização assinada da identidade"))?;
            if auth.host_eph_hex != hex::encode(host_pub)
                || auth.source_eph_hex != hex::encode(peer_eph)
            {
                return Err(protocol_err(
                    "autorização da migração não corresponde a esta sessão",
                ));
            }
            let ack = MigrationAck {
                ok: true,
                fingerprint: payload.identity.fingerprint.clone(),
            };
            let ack_body =
                serde_json::to_vec(&ack).map_err(|_| protocol_err("falha ao montar o ACK"))?;
            write_frame(&mut stream, &mut cipher, &ack_body).await?;
            stream.shutdown().await.ok();
            Ok(payload)
        };
        tokio::time::timeout(remaining, handshake)
            .await
            .map_err(|_| protocol_err("handshake da migração demorou demais"))?
    }
}

/// Lado antigo: conecta, faz o handshake e envia identidade + cofre. Só retorna
/// depois do ACK cifrado do destino — que significa "recebido e validado", não
/// "importado": a gravação só acontece após a confirmação do usuário no destino.
/// A autorização é assinada pela chave da identidade: prova de quem envia é o
/// dono, sem transmitir a chave privada.
pub async fn source_send(
    code: &PairingCode,
    payload: &MigrationPayload,
    kp: &Keypair,
) -> Result<MigrationAck> {
    payload.validate()?;
    if code.is_expired() {
        return Err(protocol_err("código de pareamento expirado"));
    }
    let addr = code.addr;
    let host_pub = code.eph_pub;
    let secret = code.secret;
    let send = async move {
        let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr))
            .await
            .map_err(|_| protocol_err("não consegui conectar ao aparelho novo"))??;
        stream.set_nodelay(true).ok();
        let (source_eph, source_pub) = ephemeral_keypair();
        let nonce_source = random_nonce();
        // A mesma efêmera e o mesmo nonce que o hello anuncia entram na assinatura.
        let auth = MigrationAuthorization::sign(
            kp,
            &host_pub,
            &source_pub,
            &nonce_source,
            payload.created_ms,
        )?;
        let mut wire = payload.clone();
        wire.auth = Some(auth);
        wire.validate()?;
        let mut hello = [0u8; HANDSHAKE_LEN];
        hello[..32].copy_from_slice(&source_pub);
        hello[32..].copy_from_slice(&nonce_source);
        stream.write_all(&hello).await?;
        stream.flush().await?;
        let mut nonce_host = [0u8; NONCE_LEN];
        stream.read_exact(&mut nonce_host).await?;
        let shared = source_eph.diffie_hellman(&x25519_dalek::PublicKey::from(host_pub));
        if !shared.was_contributory() {
            return Err(crypto_err("chave efêmera do aparelho novo é inválida"));
        }
        let mut cipher = SessionCipher::derive(
            &secret,
            shared.as_bytes(),
            &nonce_source,
            &nonce_host,
            SessionRole::Source,
        )?;
        let body = serde_json::to_vec(&wire)
            .map_err(|_| protocol_err("falha ao montar o payload da migração"))?;
        write_frame(&mut stream, &mut cipher, &body).await?;
        let ack_frame = read_frame(&mut stream, &mut cipher).await?;
        let ack: MigrationAck = serde_json::from_slice(&ack_frame)
            .map_err(|_| protocol_err("ACK da migração ilegível"))?;
        if !ack.ok || ack.fingerprint != payload.identity.fingerprint {
            return Err(protocol_err("o aparelho novo não confirmou a identidade"));
        }
        stream.shutdown().await.ok();
        Ok(ack)
    };
    tokio::time::timeout(SEND_TIMEOUT, send)
        .await
        .map_err(|_| protocol_err("a migração demorou demais"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Keypair;
    use crate::vault::seal_secret;

    fn lan(ip: &str, port: u16) -> SocketAddr {
        SocketAddr::new(ip.parse().unwrap(), port)
    }

    fn sample_payload() -> MigrationPayload {
        sample_payload_with_kp(&Keypair::generate())
    }

    fn sample_payload_with_kp(kp: &Keypair) -> MigrationPayload {
        let blob = seal_secret(&kp.secret_hex(), "senha-migracao-123").unwrap();
        let mut payload = MigrationPayload {
            identity: kp.identity("aparelho-antigo"),
            vault_blob_hex: hex::encode(blob),
            created_ms: now_ms(),
            auth: None,
        };
        payload.auth = Some(
            MigrationAuthorization::sign(
                kp,
                &[1u8; 32],
                &[2u8; 32],
                &[3u8; AUTH_NONCE_LEN],
                payload.created_ms,
            )
            .unwrap(),
        );
        payload
    }

    #[test]
    fn code_roundtrip_and_redaction() {
        let code = PairingCode::new(
            lan("192.168.1.10", 45000),
            [7u8; 32],
            [9u8; 32],
            now_ms() + 60_000,
        )
        .unwrap();
        let encoded = code.encode();
        assert!(encoded.starts_with(CODE_PREFIX));
        let decoded = PairingCode::decode(&encoded).unwrap();
        assert_eq!(decoded.addr(), code.addr());
        assert_eq!(decoded.eph_pub, code.eph_pub);
        assert_eq!(decoded.secret, code.secret);
        assert_eq!(decoded.exp_ms(), code.exp_ms());

        let without_prefix = encoded.strip_prefix(CODE_PREFIX).unwrap();
        assert!(PairingCode::decode(without_prefix).is_ok());

        let debug = format!("{code:?}");
        assert!(debug.contains("[oculto]"));
        assert!(!debug.contains(&hex::encode(code.secret)));
    }

    #[test]
    fn code_rejects_public_ip_and_bad_port() {
        let fut = now_ms() + 60_000;
        assert!(PairingCode::new(lan("8.8.8.8", 4000), [1u8; 32], [2u8; 32], fut).is_err());
        assert!(PairingCode::new(lan("192.168.0.5", 0), [1u8; 32], [2u8; 32], fut).is_err());
        assert!(PairingCode::new(lan("0.0.0.0", 4000), [1u8; 32], [2u8; 32], fut).is_err());
        assert!(PairingCode::new(lan("255.255.255.255", 4000), [1u8; 32], [2u8; 32], fut).is_err());
        assert!(PairingCode::new(lan("127.0.0.1", 4000), [1u8; 32], [2u8; 32], fut).is_ok());
        assert!(PairingCode::new(lan("169.254.10.10", 4000), [1u8; 32], [2u8; 32], fut).is_ok());
    }

    #[test]
    fn code_rejects_expired_and_too_long_validity() {
        let now = now_ms();
        assert!(PairingCode::new(lan("192.168.1.2", 4000), [1u8; 32], [2u8; 32], now - 1).is_err());
        assert!(PairingCode::new(
            lan("192.168.1.2", 4000),
            [1u8; 32],
            [2u8; 32],
            now + CODE_TTL_MS + 60_000
        )
        .is_err());

        // Constrói à mão para testar o decode (o construtor já recusaria).
        let expired = PairingCode {
            addr: lan("192.168.1.2", 4000),
            eph_pub: [1u8; 32],
            secret: [2u8; 32],
            exp_ms: now - 5_000,
        };
        assert!(PairingCode::decode(&expired.encode()).is_err());
    }

    #[test]
    fn code_rejects_garbage_and_wrong_version() {
        assert!(PairingCode::decode("").is_err());
        assert!(PairingCode::decode("não é base64 !!!").is_err());
        assert!(PairingCode::decode(&"a".repeat(CODE_MAX_LEN + 1)).is_err());
        let raw = format!(
            "DTMIG2|192.168.1.2:4000|{}|{}|{}",
            "11".repeat(32),
            "22".repeat(32),
            now_ms() + 60_000
        );
        let encoded = format!("{CODE_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw));
        assert!(PairingCode::decode(&encoded).is_err());
    }

    #[test]
    fn cipher_rejects_wrong_secret_and_tampering() {
        let nonce_source = [3u8; NONCE_LEN];
        let nonce_host = [4u8; NONCE_LEN];
        let shared = [5u8; 32];
        let mut a = SessionCipher::derive(
            &[1u8; 32],
            &shared,
            &nonce_source,
            &nonce_host,
            SessionRole::Source,
        )
        .unwrap();
        let mut b = SessionCipher::derive(
            &[2u8; 32],
            &shared,
            &nonce_source,
            &nonce_host,
            SessionRole::Source,
        )
        .unwrap();
        let sealed = a.seal(b"identidade").unwrap();
        assert!(b.open(&sealed).is_err());

        let mut c = SessionCipher::derive(
            &[1u8; 32],
            &shared,
            &nonce_source,
            &nonce_host,
            SessionRole::Source,
        )
        .unwrap();
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        assert!(c.open(&tampered).is_err());
    }

    #[test]
    fn directional_keys_do_not_share_nonce_or_key() {
        let secret = [1u8; 32];
        let shared = [5u8; 32];
        let ns = [3u8; NONCE_LEN];
        let nh = [4u8; NONCE_LEN];
        let mut source =
            SessionCipher::derive(&secret, &shared, &ns, &nh, SessionRole::Source).unwrap();
        let mut host =
            SessionCipher::derive(&secret, &shared, &ns, &nh, SessionRole::Host).unwrap();
        let from_source = source.seal(b"mesmo-plaintext").unwrap();
        let from_host = host.seal(b"mesmo-plaintext").unwrap();
        assert_ne!(
            from_source, from_host,
            "sentidos não podem reutilizar (chave, nonce)"
        );

        let mut source_recv =
            SessionCipher::derive(&secret, &shared, &ns, &nh, SessionRole::Source).unwrap();
        let mut host_recv =
            SessionCipher::derive(&secret, &shared, &ns, &nh, SessionRole::Host).unwrap();
        assert_eq!(host_recv.open(&from_source).unwrap(), b"mesmo-plaintext");
        assert_eq!(source_recv.open(&from_host).unwrap(), b"mesmo-plaintext");

        let mut source_own =
            SessionCipher::derive(&secret, &shared, &ns, &nh, SessionRole::Source).unwrap();
        let mut host_own =
            SessionCipher::derive(&secret, &shared, &ns, &nh, SessionRole::Host).unwrap();
        assert!(
            source_own.open(&from_source).is_err(),
            "origem não decifra o próprio envio"
        );
        assert!(
            host_own.open(&from_host).is_err(),
            "destino não decifra o próprio envio"
        );
    }

    #[test]
    fn cipher_rejects_all_zero_shared() {
        let shared = [0u8; 32];
        assert!(SessionCipher::derive(
            &[1u8; 32],
            &shared,
            &[0u8; 16],
            &[0u8; 16],
            SessionRole::Source
        )
        .is_err());
        let (secret, _) = ephemeral_keypair();
        let shared = secret.diffie_hellman(&x25519_dalek::PublicKey::from([0u8; 32]));
        assert!(!shared.was_contributory());
    }

    #[tokio::test]
    async fn frame_above_limit_is_rejected_before_allocating() {
        let (mut tx, mut rx) = tokio::io::duplex(64);
        let oversized = (MAX_FRAME_BYTES as u32) + 100;
        tx.write_all(&oversized.to_be_bytes()).await.unwrap();
        let mut cipher = SessionCipher::derive(
            &[1u8; 32],
            &[5u8; 32],
            &[0u8; 16],
            &[0u8; 16],
            SessionRole::Source,
        )
        .unwrap();
        let err = read_frame(&mut rx, &mut cipher).await.unwrap_err();
        assert!(err.to_string().contains("tamanho"));
        let mut one = SessionCipher::derive(
            &[1u8; 32],
            &[5u8; 32],
            &[0u8; 16],
            &[0u8; 16],
            SessionRole::Source,
        )
        .unwrap();
        assert!(one.seal(&vec![0u8; MAX_FRAME_BYTES + 1]).is_err());
    }

    #[test]
    fn payload_validation_rejects_bad_identity_and_blob() {
        let good = sample_payload();
        assert!(good.validate().is_ok());

        let mut empty_fp = good.clone();
        empty_fp.identity.fingerprint.clear();
        assert!(empty_fp.validate().is_err());

        let mut mismatch = good.clone();
        mismatch.identity.fingerprint = "000000000000".into();
        assert!(mismatch.validate().is_err());

        let mut short_blob = good.clone();
        short_blob.vault_blob_hex = "aa".repeat(20);
        assert!(short_blob.validate().is_err());

        let mut bad_hex = good.clone();
        bad_hex.vault_blob_hex = "zz".repeat(100);
        assert!(bad_hex.validate().is_err());

        let mut huge_blob = good.clone();
        huge_blob.vault_blob_hex = "aa".repeat(MAX_VAULT_BLOB_LEN + 1);
        assert!(huge_blob.validate().is_err());

        let mut no_date = good;
        no_date.created_ms = 0;
        assert!(no_date.validate().is_err());
    }

    #[tokio::test]
    async fn loopback_host_receives_preview_and_payload() {
        let setup = host_setup(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)
            .await
            .unwrap();
        let code = setup.code.clone();
        let kp = Keypair::generate();
        let expected = sample_payload_with_kp(&kp);
        let host = tokio::spawn(async move {
            let received = setup.accept_once(Duration::from_secs(10)).await?;
            let preview = MigrationPreview::from(&received);
            Ok::<_, DistorrentError>((preview, received))
        });
        let ack = source_send(&code, &expected, &kp).await.unwrap();
        assert_eq!(ack.fingerprint, expected.identity.fingerprint);

        let (preview, received) = host.await.unwrap().unwrap();
        assert_eq!(preview.nickname, expected.identity.nickname);
        assert_eq!(preview.fingerprint, expected.identity.fingerprint);
        assert_eq!(received.identity, expected.identity);
        assert_eq!(received.vault_blob_hex, expected.vault_blob_hex);
        assert!(received.auth.is_some());
    }

    #[test]
    fn payload_without_authorization_is_rejected() {
        let kp = Keypair::generate();
        let blob = seal_secret(&kp.secret_hex(), "senha-migracao-123").unwrap();
        let payload = MigrationPayload {
            identity: kp.identity("aparelho"),
            vault_blob_hex: hex::encode(blob),
            created_ms: now_ms(),
            auth: None,
        };
        assert!(payload.validate().is_err());
    }

    #[test]
    fn authorization_covers_identity_session_and_nonce() {
        let kp = Keypair::generate();
        let auth = MigrationAuthorization::sign(
            &kp,
            &[7u8; 32],
            &[8u8; 32],
            &[9u8; AUTH_NONCE_LEN],
            12345,
        )
        .unwrap();
        assert!(auth.verify(&kp.public_hex(), 12345).is_ok());
        // Outro dono, outro nonce, outra sessão ou outro momento: tudo falha.
        assert!(auth
            .verify(&Keypair::generate().public_hex(), 12345)
            .is_err());
        let mut other_nonce = auth.clone();
        other_nonce.nonce_hex = hex::encode([1u8; AUTH_NONCE_LEN]);
        assert!(other_nonce.verify(&kp.public_hex(), 12345).is_err());
        assert!(auth.verify(&kp.public_hex(), 12346).is_err());
        let mut tampered = auth.clone();
        let last = tampered.sig_hex.len() - 1;
        tampered.sig_hex.replace_range(
            last..,
            if tampered.sig_hex.ends_with('0') {
                "1"
            } else {
                "0"
            },
        );
        assert!(tampered.verify(&kp.public_hex(), 12345).is_err());
    }

    #[tokio::test]
    async fn host_rejects_authorization_bound_to_other_session() {
        let setup = host_setup(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)
            .await
            .unwrap();
        let other_host_eph = host_setup(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)
            .await
            .unwrap()
            .host_pub;
        let addr = setup.code.addr();
        let host_pub = setup.host_pub;
        let secret = setup.code.secret;
        let kp = Keypair::generate();
        let payload = sample_payload_with_kp(&kp);
        let host = tokio::spawn(async move { setup.accept_once(Duration::from_secs(5)).await });
        let (source_eph, source_pub) = ephemeral_keypair();
        let nonce_source = random_nonce();
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let mut hello = [0u8; HANDSHAKE_LEN];
        hello[..32].copy_from_slice(&source_pub);
        hello[32..].copy_from_slice(&nonce_source);
        stream.write_all(&hello).await.unwrap();
        let mut nonce_host = [0u8; NONCE_LEN];
        stream.read_exact(&mut nonce_host).await.unwrap();
        let shared = source_eph.diffie_hellman(&x25519_dalek::PublicKey::from(host_pub));
        assert!(shared.was_contributory());
        let mut cipher = SessionCipher::derive(
            &secret,
            shared.as_bytes(),
            &nonce_source,
            &nonce_host,
            SessionRole::Source,
        )
        .unwrap();
        // Assinatura válida, mas para OUTRA sessão: o destino recusa.
        let mut wire = payload.clone();
        wire.auth = Some(
            MigrationAuthorization::sign(
                &kp,
                &other_host_eph,
                &source_pub,
                &nonce_source,
                payload.created_ms,
            )
            .unwrap(),
        );
        let body = serde_json::to_vec(&wire).unwrap();
        let _ = write_frame(&mut stream, &mut cipher, &body).await;
        let result = host.await.unwrap();
        assert!(matches!(
            result,
            Err(DistorrentError::Protocol(m)) if m.contains("sessão")
        ));
    }

    #[tokio::test]
    async fn host_rejects_all_zero_peer_key() {
        let setup = host_setup(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)
            .await
            .unwrap();
        let addr = setup.code.addr();
        let host = tokio::spawn(async move { setup.accept_once(Duration::from_secs(5)).await });
        let mut fake = TcpStream::connect(addr).await.unwrap();
        fake.write_all(&[0u8; HANDSHAKE_LEN]).await.unwrap();
        fake.flush().await.unwrap();
        let result = host.await.unwrap();
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn wrong_pairing_secret_fails_to_decrypt() {
        let setup = host_setup(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)
            .await
            .unwrap();
        let addr = setup.code.addr();
        let host_pub = setup.host_pub;
        let host = tokio::spawn(async move { setup.accept_once(Duration::from_secs(5)).await });
        let (source_eph, source_pub) = ephemeral_keypair();
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let nonce_source = [8u8; NONCE_LEN];
        let mut hello = [0u8; HANDSHAKE_LEN];
        hello[..32].copy_from_slice(&source_pub);
        hello[32..].copy_from_slice(&nonce_source);
        stream.write_all(&hello).await.unwrap();
        let mut nonce_host = [0u8; NONCE_LEN];
        stream.read_exact(&mut nonce_host).await.unwrap();
        let shared = source_eph.diffie_hellman(&x25519_dalek::PublicKey::from(host_pub));
        assert!(shared.was_contributory());
        let mut cipher = SessionCipher::derive(
            &[9u8; 32],
            shared.as_bytes(),
            &nonce_source,
            &nonce_host,
            SessionRole::Source,
        )
        .unwrap();
        let body = serde_json::to_vec(&sample_payload()).unwrap();
        let _ = write_frame(&mut stream, &mut cipher, &body).await;
        let result = host.await.unwrap();
        assert!(result.is_err());
    }
}
