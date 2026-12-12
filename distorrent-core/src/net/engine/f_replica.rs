// Frames de réplica cifrada (DI 7.5): oferta, chunks e ack. O host nunca
// recebe plaintext; o dono só envia para amigo aceito com espaço no orçamento.

use super::replica_transfer::{
    ct_len_para, IncomingReplica, REPLICA_CHUNK_BYTES, REPLICA_MAX_INBOUND,
};
use super::*;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;

fn replica_ack(
    engine: &NetworkEngine,
    peer_fp: &str,
    transfer_id: &str,
    accepted: bool,
    stage: &str,
    reason: &str,
) {
    let reason: String = reason.chars().take(180).collect();
    let _ = engine.cmd_tx.send(EngineCmd::SendToPeer(
        peer_fp.to_string(),
        SecureFrame::ReplicaAck {
            transfer_id: transfer_id.to_string(),
            accepted,
            stage: stage.to_string(),
            reason,
        },
    ));
}

pub(super) async fn handle_replica(
    engine: &Arc<NetworkEngine>,
    peer_fp: &str,
    _peer_pubkey: &str,
    _peer_nick: &str,
    frame: SecureFrame,
) -> Result<()> {
    match frame {
        SecureFrame::ReplicaOffer {
            transfer_id,
            content_id,
            key_id,
            size,
            chunks,
            plaintext_hash,
            nonce_b64,
            wrapped,
        } => {
            engine.replica_purge_expirados();
            if !transfer_id.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(DistorrentError::Protocol(
                    "transfer_id inválido na oferta de réplica".into(),
                ));
            }
            if !engine.store.replica_transfer_accept_enabled() {
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    false,
                    "final",
                    "hospedagem de réplicas desligada neste aparelho",
                );
                return Ok(());
            }
            if engine.is_blocked(peer_fp) || !engine.is_accepted_friend(peer_fp) {
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    false,
                    "final",
                    "remetente sem amizade aceita para hospedar réplica",
                );
                return Ok(());
            }
            let Some(ct_len) = ct_len_para(size) else {
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    false,
                    "final",
                    "tamanho de réplica fora do teto",
                );
                return Ok(());
            };
            if chunks as usize != ct_len.div_ceil(REPLICA_CHUNK_BYTES) {
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    false,
                    "final",
                    "chunks incompatíveis com o tamanho",
                );
                return Ok(());
            }
            let stats = engine.store.replica_store_stats()?;
            let total = stats.bytes.saturating_add(size.max(0));
            if size > 0 && total > stats.budget_bytes {
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    false,
                    "final",
                    "sem espaço no orçamento de réplicas",
                );
                return Ok(());
            }
            let ja_existe = engine
                .store
                .replica_store_list()?
                .iter()
                .any(|r| r.content_id == content_id);
            if ja_existe {
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    true,
                    "final",
                    "réplica já armazenada",
                );
                return Ok(());
            }
            let estado = IncomingReplica::novo(
                peer_fp,
                &transfer_id,
                &content_id,
                &key_id,
                size,
                chunks,
                &plaintext_hash,
                &nonce_b64,
                wrapped,
            );
            let estado = match estado {
                Ok(e) => e,
                Err(e) => {
                    replica_ack(
                        engine,
                        peer_fp,
                        &transfer_id,
                        false,
                        "final",
                        &e.to_string(),
                    );
                    return Ok(());
                }
            };
            let chave = format!("{peer_fp}:{transfer_id}");
            {
                let mut inb = engine.replica_in.lock().unwrap_or_else(|e| e.into_inner());
                let do_peer = inb.values().filter(|v| v.from_fp == peer_fp).count();
                if inb.len() >= REPLICA_MAX_INBOUND || do_peer >= 1 {
                    drop(inb);
                    replica_ack(
                        engine,
                        peer_fp,
                        &transfer_id,
                        false,
                        "final",
                        "muitas transferências de réplica em andamento",
                    );
                    return Ok(());
                }
                inb.insert(chave, estado);
            }
            replica_ack(engine, peer_fp, &transfer_id, true, "offer", "");
        }

        SecureFrame::ReplicaChunk {
            transfer_id,
            index,
            data_b64,
        } => {
            if data_b64.len() > REPLICA_CHUNK_BYTES * 4 / 3 + 8 {
                return Err(DistorrentError::Protocol(
                    "chunk de réplica acima do tamanho permitido".into(),
                ));
            }
            let chave = format!("{peer_fp}:{transfer_id}");
            let agora = crate::identity::now_ms();
            let bytes = match URL_SAFE_NO_PAD.decode(data_b64.as_bytes()) {
                Ok(b) => b,
                Err(_) => {
                    engine
                        .replica_in
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&chave);
                    replica_ack(
                        engine,
                        peer_fp,
                        &transfer_id,
                        false,
                        "final",
                        "chunk de réplica com base64 inválido",
                    );
                    return Ok(());
                }
            };
            let mut inb = engine.replica_in.lock().unwrap_or_else(|e| e.into_inner());
            let Some(estado) = inb.get_mut(&chave) else {
                drop(inb);
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    false,
                    "final",
                    "transferência de réplica desconhecida ou expirada",
                );
                return Ok(());
            };
            if estado.expirado(agora) || estado.push_chunk(index, &bytes).is_err() {
                inb.remove(&chave);
                drop(inb);
                replica_ack(
                    engine,
                    peer_fp,
                    &transfer_id,
                    false,
                    "final",
                    "chunk de réplica inválido",
                );
                return Ok(());
            }
            if !estado.completo() {
                return Ok(());
            }
            let estado = inb.remove(&chave).expect("estado presente");
            drop(inb);
            let envelope = estado.envelope();
            match engine.store.replica_store_put_sealed(
                &envelope,
                &estado.wrapped,
                estado.size,
                &estado.plaintext_hash,
            ) {
                Ok(meta) => {
                    replica_ack(
                        engine,
                        peer_fp,
                        &transfer_id,
                        true,
                        "final",
                        "réplica armazenada",
                    );
                    let _ = engine.events.send(EngineEvent::ReplicaStored {
                        transfer_id,
                        content_id: meta.content_id,
                        from_fp: peer_fp.to_string(),
                        size: meta.size,
                    });
                }
                Err(e) => {
                    replica_ack(
                        engine,
                        peer_fp,
                        &transfer_id,
                        false,
                        "final",
                        &e.to_string(),
                    );
                }
            }
        }

        SecureFrame::ReplicaAck {
            transfer_id,
            accepted,
            stage,
            reason,
        } => {
            if stage == "offer" {
                if accepted {
                    engine.replica_enviar_chunks(peer_fp, &transfer_id);
                    return Ok(());
                }
            }
            let rem = engine
                .replica_out
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&transfer_id);
            if let Some(t) = rem {
                if t.peer_fp == peer_fp {
                    let _ = engine.events.send(EngineEvent::ReplicaTransferAck {
                        transfer_id,
                        content_id: t.content_id,
                        peer_fp: peer_fp.to_string(),
                        stored: accepted,
                        reason,
                    });
                }
            }
        }

        _ => {}
    }
    Ok(())
}
