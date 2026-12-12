// Local Community Mode (DI 9.5): enfileirar, enviar por peer e listar eventos.
// A autorização é do motor: só membro da comunidade grava, e o merge remoto
// só aceita autoria do peer autenticado.

use super::*;
use crate::local_community::{LocalEvent, LOCAL_EVENT_MAX_BATCH};
use crate::protocol::LocalEventWire;

/// Um frame não leva o lote inteiro quando os payloads são grandes.
const LOCAL_EVENT_FRAME_BUDGET: usize = 128 * 1024;

impl NetworkEngine {
    /// Ação local explícita. Não é derivada de mensagem comum.
    pub fn local_event_record(&self, community_id: &str, payload: &str) -> Result<LocalEvent> {
        let me = self.identity.fingerprint.as_str();
        if self.store.member_role(community_id, me).is_none() {
            return Err(DistorrentError::Protocol(
                "sem vínculo com esta comunidade".into(),
            ));
        }
        let ev = self.store.local_event_record(community_id, me, payload)?;
        for peer in self.online_peer_fps() {
            self.flush_local_events_to(&peer);
        }
        Ok(ev)
    }

    pub fn local_events_list(&self, community_id: &str, limit: usize) -> Result<Vec<LocalEvent>> {
        let me = self.identity.fingerprint.as_str();
        if self.store.member_role(community_id, me).is_none() {
            return Err(DistorrentError::Protocol(
                "sem vínculo com esta comunidade".into(),
            ));
        }
        self.store.local_events_list(community_id, limit)
    }

    /// Envia a fila ainda não confirmada. Sem ACK o evento continua elegível,
    /// então uma reconexão posterior não perde o que ficou pendente.
    pub fn flush_local_events_to(&self, peer_fp: &str) {
        // Aparelhos da mesma conta compartilham o fingerprint; o vínculo é
        // validado pelo handshake e pela lista de membros abaixo.
        if peer_fp.is_empty() {
            return;
        }
        let Ok(mine) = self
            .store
            .community_ids_for_member(&self.identity.fingerprint)
        else {
            return;
        };
        let Ok(shared) = self.store.community_ids_for_member(peer_fp) else {
            return;
        };
        for cid in shared {
            if !mine.iter().any(|c| c == &cid) {
                continue;
            }
            let Ok(events) = self
                .store
                .local_events_unsynced(&cid, peer_fp, LOCAL_EVENT_MAX_BATCH)
            else {
                continue;
            };
            let mut chunk: Vec<LocalEventWire> = Vec::new();
            let mut bytes = 0usize;
            for ev in events {
                if !chunk.is_empty() && bytes + ev.payload.len() > LOCAL_EVENT_FRAME_BUDGET {
                    self.send_local_chunk(peer_fp, &cid, std::mem::take(&mut chunk));
                    bytes = 0;
                }
                bytes += ev.payload.len();
                chunk.push(LocalEventWire {
                    id: ev.id,
                    ts: ev.ts,
                    author_fp: ev.author_fp,
                    payload: ev.payload,
                });
            }
            if !chunk.is_empty() {
                self.send_local_chunk(peer_fp, &cid, chunk);
            }
        }
    }

    fn send_local_chunk(&self, peer_fp: &str, community_id: &str, events: Vec<LocalEventWire>) {
        self.cmd_tx
            .send(EngineCmd::SendToPeer(
                peer_fp.to_string(),
                SecureFrame::LocalCommunitySync {
                    community_id: community_id.to_string(),
                    events,
                },
            ))
            .ok();
    }

    /// Reenvia para todos os peers online; o ACK de um não apaga a pendência
    /// para os demais.
    pub fn flush_local_events(&self) {
        for peer in self.online_peer_fps() {
            self.flush_local_events_to(&peer);
        }
    }
}
