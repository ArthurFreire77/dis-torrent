// Frames do Local Community Mode (DI 9.5). O motor só confia no peer
// autenticado: autoria de evento tem que bater com ele, e o vínculo de membro
// é rechecado no banco local antes de qualquer merge.

use super::*;
use crate::local_community::{LocalEvent, LOCAL_EVENT_MAX_BATCH, LOCAL_EVENT_MAX_PAYLOAD};

const LOCAL_EVENT_FRAME_BUDGET: usize = 128 * 1024;

pub(super) async fn handle_local(
    engine: &Arc<NetworkEngine>,
    peer_fp: &str,
    _peer_pubkey: &str,
    _peer_nick: &str,
    frame: SecureFrame,
) -> Result<()> {
    match frame {
        SecureFrame::LocalCommunitySync {
            community_id,
            events,
        } => {
            if community_id.is_empty() || community_id.len() > 128 {
                return Err(DistorrentError::Protocol(
                    "comunidade inválida no sync local".into(),
                ));
            }
            if engine.store.member_role(&community_id, peer_fp).is_none() {
                debug!(%peer_fp, "sync local de peer sem vínculo com a comunidade");
                return Ok(());
            }
            if events.len() > LOCAL_EVENT_MAX_BATCH {
                return Err(DistorrentError::Protocol(
                    "lote de sync local grande demais".into(),
                ));
            }
            let mut aceitos = Vec::new();
            let mut bytes = 0usize;
            for w in events {
                let ev = LocalEvent::new(&w.id, w.ts, &w.author_fp, &w.payload);
                if ev.author_fp != peer_fp {
                    debug!(%peer_fp, "evento local com autoria divergente ignorado");
                    continue;
                }
                bytes = bytes.saturating_add(ev.payload.len());
                if bytes > LOCAL_EVENT_FRAME_BUDGET || ev.payload.len() > LOCAL_EVENT_MAX_PAYLOAD {
                    break;
                }
                if !ev.is_valid() {
                    continue;
                }
                aceitos.push(ev);
            }
            let outcome = engine
                .store
                .local_events_merge(&community_id, &aceitos, peer_fp)?;
            let ids: Vec<String> = aceitos.into_iter().map(|e| e.id).collect();
            if !ids.is_empty() {
                engine
                    .cmd_tx
                    .send(EngineCmd::SendToPeer(
                        peer_fp.to_string(),
                        SecureFrame::LocalCommunityAck {
                            community_id: community_id.clone(),
                            ids,
                        },
                    ))
                    .ok();
            }
            let _ = engine.events.send(EngineEvent::LocalCommunityMerged {
                community_id,
                accepted: outcome.accepted,
                duplicates: outcome.duplicates,
                conflicts: outcome.conflicts,
            });
            Ok(())
        }

        SecureFrame::LocalCommunityAck { community_id, ids } => {
            if community_id.is_empty() || community_id.len() > 128 {
                return Err(DistorrentError::Protocol(
                    "comunidade inválida no ACK local".into(),
                ));
            }
            if engine.store.member_role(&community_id, peer_fp).is_none() {
                debug!(%peer_fp, "ACK local de peer sem vínculo com a comunidade");
                return Ok(());
            }
            engine
                .store
                .local_events_mark_synced(&community_id, peer_fp, &ids)?;
            Ok(())
        }

        _ => Ok(()),
    }
}
