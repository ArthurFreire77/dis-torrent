// Community Memory distribuída (DI 13): snapshot ao reconectar e difusão das
// edições. O receptor reaplica permissão e merge determinístico; nada aqui
// confia no remetente para autorizar.

use super::*;
use crate::protocol::{CommunityMemoryItemWire, CommunityMemoryTombstoneWire};

const MEMORY_SYNC_FRAME_BUDGET: usize = 128 * 1024;
const MEMORY_SYNC_MAX_ITEMS: usize = 16;
const MEMORY_SYNC_MAX_TOMBSTONES: usize = 64;

impl NetworkEngine {
    fn shared_communities(&self, peer_fp: &str) -> Vec<String> {
        let Ok(mine) = self
            .store
            .community_ids_for_member(&self.identity.fingerprint)
        else {
            return Vec::new();
        };
        let Ok(theirs) = self.store.community_ids_for_member(peer_fp) else {
            return Vec::new();
        };
        mine.into_iter().filter(|c| theirs.contains(c)).collect()
    }

    /// Pede o estado ao peer; o pedido é idempotente e o merge descarta o que
    /// já é conhecido.
    pub fn memory_sync_request(&self, peer_fp: &str) {
        for cid in self.shared_communities(peer_fp) {
            self.cmd_tx
                .send(EngineCmd::SendToPeer(
                    peer_fp.to_string(),
                    SecureFrame::CommunityMemoryRequest { community_id: cid },
                ))
                .ok();
        }
    }

    /// Responde a um pedido com o que o solicitante pode ver.
    pub fn memory_sync_community_to(&self, peer_fp: &str, community_id: &str) {
        let Ok((items, tombstones)) = self.memory_snapshot_for(community_id, peer_fp) else {
            return;
        };
        self.send_memory_chunks(peer_fp, community_id, items, tombstones);
    }

    pub fn memory_sync_all_to(&self, peer_fp: &str) {
        for cid in self.shared_communities(peer_fp) {
            self.memory_sync_community_to(peer_fp, &cid);
        }
    }

    /// Difusão de uma edição local para quem pode ler aquele item.
    pub(crate) fn memory_broadcast_item(
        &self,
        community_id: &str,
        item: &crate::social::MemoryItem,
    ) {
        let Ok(members) = self.store.list_members(community_id) else {
            return;
        };
        let wire = Self::memory_item_wire(item);
        for peer in self.online_peer_fps() {
            if peer == self.identity.fingerprint {
                continue;
            }
            if !members.iter().any(|(fp, _, _)| fp == &peer) {
                continue;
            }
            if !self.memory_item_visible_to(community_id, &peer, item) {
                continue;
            }
            self.send_memory_chunks(&peer, community_id, vec![wire.clone()], Vec::new());
        }
    }

    pub(crate) fn memory_broadcast_tombstone(
        &self,
        community_id: &str,
        tombstone: &crate::social::MemoryTombstone,
    ) {
        let Ok(members) = self.store.list_members(community_id) else {
            return;
        };
        let wire = Self::memory_tombstone_wire(tombstone);
        for peer in self.online_peer_fps() {
            if peer == self.identity.fingerprint {
                continue;
            }
            if !members.iter().any(|(fp, _, _)| fp == &peer) {
                continue;
            }
            let can_manage = self.memory_peer_can_manage(community_id, &peer);
            if !wire.public && !can_manage {
                continue;
            }
            self.send_memory_chunks(&peer, community_id, Vec::new(), vec![wire.clone()]);
        }
    }

    fn send_memory_chunks(
        &self,
        peer_fp: &str,
        community_id: &str,
        items: Vec<CommunityMemoryItemWire>,
        tombstones: Vec<CommunityMemoryTombstoneWire>,
    ) {
        let chunk_bytes = |it: &CommunityMemoryItemWire| {
            it.title.len()
                + it.body.len()
                + it.category.len()
                + it.links.iter().map(String::len).sum::<usize>()
                + 256
        };
        let mut chunk: Vec<CommunityMemoryItemWire> = Vec::new();
        let mut bytes = 0usize;
        for item in items {
            let sz = chunk_bytes(&item);
            if !chunk.is_empty()
                && (bytes + sz > MEMORY_SYNC_FRAME_BUDGET || chunk.len() >= MEMORY_SYNC_MAX_ITEMS)
            {
                self.send_memory_frame(
                    peer_fp,
                    community_id,
                    std::mem::take(&mut chunk),
                    Vec::new(),
                );
                bytes = 0;
            }
            bytes += sz;
            chunk.push(item);
        }
        let mut tomb_chunk: Vec<CommunityMemoryTombstoneWire> = Vec::new();
        for t in tombstones {
            tomb_chunk.push(t);
            if tomb_chunk.len() >= MEMORY_SYNC_MAX_TOMBSTONES {
                let items = std::mem::take(&mut chunk);
                self.send_memory_frame(
                    peer_fp,
                    community_id,
                    items,
                    std::mem::take(&mut tomb_chunk),
                );
                bytes = 0;
            }
        }
        if !chunk.is_empty() || !tomb_chunk.is_empty() {
            self.send_memory_frame(peer_fp, community_id, chunk, tomb_chunk);
        }
    }

    fn send_memory_frame(
        &self,
        peer_fp: &str,
        community_id: &str,
        items: Vec<CommunityMemoryItemWire>,
        tombstones: Vec<CommunityMemoryTombstoneWire>,
    ) {
        self.cmd_tx
            .send(EngineCmd::SendToPeer(
                peer_fp.to_string(),
                SecureFrame::CommunityMemorySync {
                    community_id: community_id.to_string(),
                    items,
                    tombstones,
                },
            ))
            .ok();
    }
}
