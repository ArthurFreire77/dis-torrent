// Frames da Community Memory (DI 13): pedido de snapshot e aplicação de
// edições. O remetente precisa ser dono/moderador no estado local.

use super::*;

pub(super) async fn handle_memory(
    engine: &Arc<NetworkEngine>,
    peer_fp: &str,
    _peer_pubkey: &str,
    _peer_nick: &str,
    frame: SecureFrame,
) -> Result<()> {
    match frame {
        SecureFrame::CommunityMemoryRequest { community_id } => {
            if community_id.is_empty() || community_id.len() > 128 {
                return Err(DistorrentError::Protocol(
                    "comunidade inválida no pedido de memória".into(),
                ));
            }
            if engine.store.member_role(&community_id, peer_fp).is_none() {
                debug!(%peer_fp, "pedido de memória sem vínculo com a comunidade");
                return Ok(());
            }
            engine.memory_sync_community_to(peer_fp, &community_id);
            Ok(())
        }

        SecureFrame::CommunityMemorySync {
            community_id,
            items,
            tombstones,
        } => {
            if community_id.is_empty() || community_id.len() > 128 {
                return Err(DistorrentError::Protocol(
                    "comunidade inválida no sync de memória".into(),
                ));
            }
            if items.len() > 256 || tombstones.len() > 512 {
                return Err(DistorrentError::Protocol(
                    "lote de memória grande demais".into(),
                ));
            }
            if !engine.memory_peer_can_manage(&community_id, peer_fp) {
                debug!(%peer_fp, "sync de memória de quem não gerencia a comunidade");
                return Ok(());
            }
            let viewer = engine.identity.fingerprint.clone();
            let changed =
                engine.memory_apply_remote(&community_id, peer_fp, &viewer, &items, &tombstones)?;
            if changed > 0 {
                let _ = engine.events.send(EngineEvent::CommunityMemoryChanged {
                    community_id,
                    changed,
                });
            }
            Ok(())
        }

        _ => Ok(()),
    }
}
