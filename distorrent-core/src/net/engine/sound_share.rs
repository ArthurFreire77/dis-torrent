use super::*;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

const SOUND_CHUNK_BYTES: usize = 49_152;
const SOUND_CHUNK_BASE64_CHARS: usize = 65_536;
const SOUND_MAX_BYTES: u64 = 2 * 1024 * 1024;
const SOUND_MAX_SECONDS: f64 = 10.0;
const SOUND_MAX_CHUNKS: u32 = 43;

fn invalid(message: impl Into<String>) -> DistorrentError {
    DistorrentError::Protocol(message.into())
}

fn validate_common(call_id: &str, transfer_id: &str) -> Result<()> {
    if call_id.trim().is_empty() {
        return Err(invalid("soundboard: call_id vazio"));
    }
    if !(8..=80).contains(&transfer_id.len())
        || !transfer_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(invalid(
            "soundboard: transfer_id deve ter 8..80 caracteres ASCII alfanuméricos ou hífen",
        ));
    }
    Ok(())
}

fn validate_offer(
    name: &str,
    ext: &str,
    size: u64,
    seconds: f64,
    hash: &str,
    chunks: u32,
) -> Result<()> {
    if name.trim().is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(invalid("soundboard: nome deve ter 1..40 caracteres"));
    }
    if !matches!(ext, "wav" | "ogg" | "flac" | "m4a" | "mp3") {
        return Err(invalid("soundboard: extensão de áudio inválida"));
    }
    if size == 0 || size > SOUND_MAX_BYTES {
        return Err(invalid("soundboard: som deve ter entre 1 byte e 2 MiB"));
    }
    if !seconds.is_finite() || seconds < 0.0 || seconds > SOUND_MAX_SECONDS + 0.25 {
        return Err(invalid(
            "soundboard: duração deve estar entre 0 e 10 segundos",
        ));
    }
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("soundboard: hash BLAKE3 deve ter 64 hex"));
    }
    let expected = ((size + SOUND_CHUNK_BYTES as u64 - 1) / SOUND_CHUNK_BYTES as u64) as u32;
    if chunks != expected || !(1..=SOUND_MAX_CHUNKS).contains(&chunks) {
        return Err(invalid("soundboard: quantidade de chunks inconsistente"));
    }
    Ok(())
}

fn validate_chunk(index: u32, data_b64: &str) -> Result<()> {
    if index >= SOUND_MAX_CHUNKS {
        return Err(invalid("soundboard: índice de chunk inválido"));
    }
    if data_b64.len() > SOUND_CHUNK_BASE64_CHARS {
        return Err(invalid(
            "soundboard: chunk base64 acima de 65.536 caracteres",
        ));
    }
    let decoded = B64
        .decode(data_b64)
        .map_err(|_| invalid("soundboard: chunk não está em base64 válido"))?;
    if decoded.is_empty() || decoded.len() > SOUND_CHUNK_BYTES {
        return Err(invalid("soundboard: chunk cru deve ter 1..49.152 bytes"));
    }
    Ok(())
}

impl NetworkEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn sound_share_offer(
        &self,
        target_fp: &str,
        call_id: &str,
        transfer_id: &str,
        name: &str,
        ext: &str,
        size: u64,
        seconds: f64,
        hash: &str,
        chunks: u32,
    ) -> Result<()> {
        self.send_sound_share(
            target_fp,
            SecureFrame::SoundShareOffer {
                call_id: call_id.into(),
                transfer_id: transfer_id.into(),
                name: name.into(),
                ext: ext.into(),
                size,
                seconds,
                hash: hash.into(),
                chunks,
            },
        )
    }

    pub fn sound_share_respond(
        &self,
        target_fp: &str,
        call_id: &str,
        transfer_id: &str,
        accepted: bool,
    ) -> Result<()> {
        self.send_sound_share(
            target_fp,
            SecureFrame::SoundShareResponse {
                call_id: call_id.into(),
                transfer_id: transfer_id.into(),
                accepted,
            },
        )
    }

    pub fn sound_share_chunk(
        &self,
        target_fp: &str,
        call_id: &str,
        transfer_id: &str,
        index: u32,
        data_b64: &str,
    ) -> Result<()> {
        self.send_sound_share(
            target_fp,
            SecureFrame::SoundShareChunk {
                call_id: call_id.into(),
                transfer_id: transfer_id.into(),
                index,
                data_b64: data_b64.into(),
            },
        )
    }

    fn validate_sound_share(&self, peer_fp: &str, frame: &SecureFrame) -> Result<()> {
        let (call_id, transfer_id) = match frame {
            SecureFrame::SoundShareOffer {
                call_id,
                transfer_id,
                ..
            }
            | SecureFrame::SoundShareResponse {
                call_id,
                transfer_id,
                ..
            }
            | SecureFrame::SoundShareChunk {
                call_id,
                transfer_id,
                ..
            } => (call_id, transfer_id),
            _ => return Err(invalid("soundboard: frame inválido")),
        };
        validate_common(call_id, transfer_id)?;
        if peer_fp == self.identity.fingerprint {
            return Err(invalid("soundboard: peer não pode ser o próprio usuário"));
        }
        if self.store.get_call_host(call_id)?.is_none()
            || !self.store.is_in_call(call_id, &self.identity.fingerprint)
            || !self.store.is_in_call(call_id, peer_fp)
        {
            return Err(invalid(
                "soundboard: chamada inexistente ou peer fora dos participantes",
            ));
        }
        match frame {
            SecureFrame::SoundShareOffer {
                name,
                ext,
                size,
                seconds,
                hash,
                chunks,
                ..
            } => validate_offer(name, ext, *size, *seconds, hash, *chunks),
            SecureFrame::SoundShareChunk {
                index, data_b64, ..
            } => validate_chunk(*index, data_b64),
            SecureFrame::SoundShareResponse { .. } => Ok(()),
            _ => unreachable!(),
        }
    }

    fn send_sound_share(&self, target_fp: &str, frame: SecureFrame) -> Result<()> {
        self.validate_sound_share(target_fp, &frame)?;
        if self.link_tx(target_fp).is_none() {
            return Err(DistorrentError::PeerNotConnected(target_fp.into()));
        }
        // Soundboard é efêmero: não entra na fila de calls nem é reanunciado.
        self.send_to_peer(target_fp.into(), frame);
        Ok(())
    }

    pub(super) fn sound_share_event(
        &self,
        peer_fp: &str,
        frame: SecureFrame,
    ) -> Result<EngineEvent> {
        self.validate_sound_share(peer_fp, &frame)?;
        let from_fp = peer_fp.to_string();
        Ok(match frame {
            SecureFrame::SoundShareOffer {
                call_id,
                transfer_id,
                name,
                ext,
                size,
                seconds,
                hash,
                chunks,
            } => EngineEvent::SoundShareOffer {
                call_id,
                transfer_id,
                name,
                ext,
                size,
                seconds,
                hash,
                chunks,
                from_fp,
            },
            SecureFrame::SoundShareResponse {
                call_id,
                transfer_id,
                accepted,
            } => EngineEvent::SoundShareResponse {
                call_id,
                transfer_id,
                accepted,
                from_fp,
            },
            SecureFrame::SoundShareChunk {
                call_id,
                transfer_id,
                index,
                data_b64,
            } => EngineEvent::SoundShareChunk {
                call_id,
                transfer_id,
                index,
                data_b64,
                from_fp,
            },
            _ => unreachable!(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEER: &str = "peer-sound";
    const CALL: &str = "call-sound";

    fn engine_com_call() -> (Arc<NetworkEngine>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
        let engine = NetworkEngine::new(
            store,
            Keypair::generate(),
            "sound-test".into(),
            dir.path().to_path_buf(),
        );
        engine
            .store
            .create_call(CALL, "voice", PEER, &engine.identity.fingerprint)
            .unwrap();
        engine.store.join_call(CALL, PEER).unwrap();
        (engine, dir)
    }

    fn offer() -> SecureFrame {
        SecureFrame::SoundShareOffer {
            call_id: CALL.into(),
            transfer_id: "transfer-1".into(),
            name: "Alerta".into(),
            ext: "ogg".into(),
            size: 50_000,
            seconds: 1.5,
            hash: "a".repeat(64),
            chunks: 2,
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn valida_limites_da_oferta_e_do_chunk() {
        assert!(validate_offer("Alerta", "ogg", 50_000, 1.5, &"a".repeat(64), 2).is_ok());
        assert!(
            validate_offer("Alerta", "mp3", SOUND_MAX_BYTES, 10.0, &"f".repeat(64), 43).is_ok()
        );
        assert!(validate_offer(&"x".repeat(41), "ogg", 50_000, 1.5, &"a".repeat(64), 2).is_err());
        assert!(validate_offer("Alerta", "exe", 50_000, 1.5, &"a".repeat(64), 2).is_err());
        assert!(validate_offer("Alerta", "ogg", 0, 1.5, &"a".repeat(64), 0).is_err());
        assert!(validate_offer(
            "Alerta",
            "ogg",
            SOUND_MAX_BYTES + 1,
            1.5,
            &"a".repeat(64),
            44
        )
        .is_err());
        assert!(validate_offer("Alerta", "ogg", 50_000, 0.0, &"a".repeat(64), 2).is_ok());
        assert!(validate_offer("Alerta", "ogg", 50_000, f64::NAN, &"a".repeat(64), 2).is_err());
        assert!(validate_offer("Alerta", "ogg", 50_000, -0.1, &"a".repeat(64), 2).is_err());
        assert!(validate_offer("Alerta", "ogg", 50_000, 10.25, &"a".repeat(64), 2).is_ok());
        assert!(validate_offer("Alerta", "ogg", 50_000, 10.26, &"a".repeat(64), 2).is_err());
        assert!(validate_offer("Alerta", "ogg", 50_000, 1.5, "xyz", 2).is_err());
        assert!(validate_offer("Alerta", "ogg", 50_000, 1.5, &"a".repeat(64), 1).is_err());
        assert!(validate_common(CALL, "curto").is_err());
        assert!(validate_common(CALL, "id_com_underscore").is_err());
        assert!(validate_chunk(0, &B64.encode(vec![1; SOUND_CHUNK_BYTES])).is_ok());
        assert!(validate_chunk(43, &B64.encode([1])).is_err());
        assert!(validate_chunk(0, "not base64!").is_err());
        assert!(validate_chunk(0, &B64.encode(Vec::<u8>::new())).is_err());
        assert!(validate_chunk(0, &B64.encode(vec![1; SOUND_CHUNK_BYTES + 1])).is_err());
        assert!(validate_chunk(0, &"A".repeat(SOUND_CHUNK_BASE64_CHARS + 1)).is_err());
    }

    #[test]
    fn envio_exige_chamada_participantes_e_outro_peer() {
        let (engine, _dir) = engine_com_call();
        let me = engine.identity.fingerprint.clone();
        assert!(engine
            .sound_share_offer(
                &me,
                CALL,
                "transfer-1",
                "Alerta",
                "ogg",
                50_000,
                1.5,
                &"a".repeat(64),
                2
            )
            .is_err());
        engine.store.leave_call(CALL, PEER).unwrap();
        assert!(engine
            .sound_share_offer(
                PEER,
                CALL,
                "transfer-1",
                "Alerta",
                "ogg",
                50_000,
                1.5,
                &"a".repeat(64),
                2
            )
            .is_err());
        assert!(engine
            .sound_share_respond(PEER, "call-inexistente", "transfer-1", true)
            .is_err());
    }

    #[test]
    fn envia_os_tres_sinais_sem_enfileirar_para_reenvio() {
        let (engine, _dir) = engine_com_call();
        let (link_tx, _link_rx) = mpsc::unbounded_channel();
        engine.links.lock().unwrap().insert(
            PEER.into(),
            Arc::new(PeerLink {
                state: StdMutex::new(PeerLinkState::Online),
                tx: Some(link_tx),
                drop_notify: Notify::new(),
                via_relay: false,
                initiator: true,
                since_ms: std::sync::atomic::AtomicI64::new(0),
            }),
        );
        let mut commands = engine.cmd_rx.lock().unwrap().take().unwrap();
        engine
            .sound_share_offer(
                PEER,
                CALL,
                "transfer-1",
                "Alerta",
                "ogg",
                50_000,
                1.5,
                &"a".repeat(64),
                2,
            )
            .unwrap();
        engine
            .sound_share_respond(PEER, CALL, "transfer-1", true)
            .unwrap();
        engine
            .sound_share_chunk(PEER, CALL, "transfer-1", 0, &B64.encode([1, 2, 3]))
            .unwrap();
        assert!(matches!(
            commands.try_recv(),
            Ok(EngineCmd::SendToPeer(
                _,
                SecureFrame::SoundShareOffer { .. }
            ))
        ));
        assert!(matches!(
            commands.try_recv(),
            Ok(EngineCmd::SendToPeer(
                _,
                SecureFrame::SoundShareResponse { accepted: true, .. }
            ))
        ));
        assert!(matches!(
            commands.try_recv(),
            Ok(EngineCmd::SendToPeer(
                _,
                SecureFrame::SoundShareChunk { index: 0, .. }
            ))
        ));
        assert!(engine.pending_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn recebe_e_serializa_eventos_somente_apos_validar() {
        let (engine, _dir) = engine_com_call();
        let mut events = engine.subscribe();
        block_on(frames::handle_frame(&engine, PEER, "pk", "Peer", offer())).unwrap();
        let event = events.try_recv().unwrap();
        assert!(matches!(
            &event,
            EngineEvent::SoundShareOffer { from_fp, .. } if from_fp == PEER
        ));
        assert_eq!(
            serde_json::to_value(event).unwrap()["type"],
            "sound_share_offer"
        );

        block_on(frames::handle_frame(
            &engine,
            PEER,
            "pk",
            "Peer",
            SecureFrame::SoundShareResponse {
                call_id: CALL.into(),
                transfer_id: "transfer-1".into(),
                accepted: false,
            },
        ))
        .unwrap();
        let event = events.try_recv().unwrap();
        assert_eq!(
            serde_json::to_value(event).unwrap()["type"],
            "sound_share_response"
        );

        block_on(frames::handle_frame(
            &engine,
            PEER,
            "pk",
            "Peer",
            SecureFrame::SoundShareChunk {
                call_id: CALL.into(),
                transfer_id: "transfer-1".into(),
                index: 0,
                data_b64: B64.encode([1, 2, 3]),
            },
        ))
        .unwrap();
        let event = events.try_recv().unwrap();
        assert!(matches!(
            &event,
            EngineEvent::SoundShareChunk { from_fp, data_b64, .. }
                if from_fp == PEER && data_b64 == "AQID"
        ));
        assert_eq!(
            serde_json::to_value(event).unwrap()["type"],
            "sound_share_chunk"
        );
    }

    #[test]
    fn recebimento_recusa_peer_fora_da_call_e_dados_invalidos() {
        let (engine, _dir) = engine_com_call();
        engine.store.set_friend(PEER, "Peer", "accepted").unwrap();
        let mut events = engine.subscribe();
        engine.store.leave_call(CALL, PEER).unwrap();
        assert!(block_on(frames::handle_frame(&engine, PEER, "pk", "Peer", offer())).is_err());
        assert!(matches!(
            events.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        ));
        engine.store.join_call(CALL, PEER).unwrap();

        let mut bad_hash = offer();
        if let SecureFrame::SoundShareOffer { hash, .. } = &mut bad_hash {
            *hash = "hash-invalido".into();
        }
        assert!(block_on(frames::handle_frame(&engine, PEER, "pk", "Peer", bad_hash)).is_err());
        let bad_chunk = SecureFrame::SoundShareChunk {
            call_id: CALL.into(),
            transfer_id: "transfer-1".into(),
            index: 0,
            data_b64: "%%%".into(),
        };
        assert!(block_on(frames::handle_frame(&engine, PEER, "pk", "Peer", bad_chunk)).is_err());
        assert!(matches!(
            events.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        ));
    }
}
