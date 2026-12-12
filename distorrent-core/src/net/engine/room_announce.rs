use std::sync::Arc;

use crate::protocol::SecureFrame;
use crate::{DistorrentError, Result};

use super::ownership::valid_fp;
use super::{EngineCmd, EngineEvent, NetworkEngine};

pub const ROOM_TTL_MS: i64 = 35_000;
/// Tolerância para relógio adiantado no anúncio; acima disso o frame é lixo.
const ROOM_FUTURE_SKEW_MS: i64 = 60_000;

/// Valida o roster recebido: só fingerprints, sem duplicatas e dentro do teto.
fn sanitize_participants(participants: &[String]) -> Option<Vec<String>> {
    if participants.len() > crate::storage::Store::MAX_CALL_PARTICIPANTS as usize {
        return None;
    }
    let mut out = Vec::with_capacity(participants.len());
    for fp in participants {
        if !valid_fp(fp) || out.iter().any(|p| p == fp) {
            continue;
        }
        out.push(fp.clone());
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Roster pronto para anunciar: saneado e com quem publica dentro.
fn prepare_participants(me: &str, participants: &[String]) -> Option<Vec<String>> {
    let mut out = sanitize_participants(participants)?;
    if !out.iter().any(|p| p == me) {
        if out.len() >= crate::storage::Store::MAX_CALL_PARTICIPANTS as usize {
            return None;
        }
        out.insert(0, me.to_string());
    }
    Some(out)
}

impl NetworkEngine {
    pub fn publish_room(
        &self,
        call_id: &str,
        conv_id: &str,
        kind: &str,
        participants: Vec<String>,
    ) {
        let me = self.identity.fingerprint.clone();
        let Some(participants) = prepare_participants(&me, &participants) else {
            return;
        };
        if self
            .room_open(call_id, conv_id, kind, participants.clone())
            .is_empty()
        {
            return;
        }
        self.room_announce(
            conv_id,
            SecureFrame::CallRoom {
                call_id: call_id.to_string(),
                conv_id: conv_id.to_string(),
                kind: kind.to_string(),
                state: "open".into(),
                participants,
                ts: crate::identity::now_ms(),
            },
        );
    }

    pub fn unpublish_room(&self, conv_id: &str) {
        if self.room_close(conv_id).is_empty() {
            return;
        }
        self.room_announce(
            conv_id,
            SecureFrame::CallRoom {
                call_id: String::new(),
                conv_id: conv_id.to_string(),
                kind: String::new(),
                state: "closed".into(),
                participants: Vec::new(),
                ts: crate::identity::now_ms(),
            },
        );
    }

    pub fn leave_room(&self, conv_id: &str) {
        let me = self.identity.fingerprint.clone();
        let Some(room) = ({
            let mut rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            rooms.remove_member(conv_id, &me)
        }) else {
            return;
        };
        if room.participants.is_empty() {
            let _ = self.events.send(EngineEvent::CallRoom {
                call_id: room.call_id,
                conv_id: room.conv_id,
                kind: room.kind,
                state: "closed".into(),
                participants: Vec::new(),
                host_fp: room.host_fp,
            });
            self.room_announce(
                conv_id,
                SecureFrame::CallRoom {
                    call_id: String::new(),
                    conv_id: conv_id.to_string(),
                    kind: String::new(),
                    state: "closed".into(),
                    participants: Vec::new(),
                    ts: crate::identity::now_ms(),
                },
            );
            return;
        }
        let atual = self
            .call_rooms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(conv_id)
            .cloned()
            .unwrap_or(room);
        let _ = self.events.send(EngineEvent::CallRoom {
            call_id: atual.call_id.clone(),
            conv_id: atual.conv_id.clone(),
            kind: atual.kind.clone(),
            state: "open".into(),
            participants: atual.participants.clone(),
            host_fp: atual.host_fp.clone(),
        });
        // Avisa os outros com a lista JÁ atualizada. Sem isto, quem ficou na
        // sala continuava vendo o participante que acabou de sair.
        self.room_announce(
            conv_id,
            SecureFrame::CallRoom {
                call_id: atual.call_id,
                conv_id: atual.conv_id,
                kind: atual.kind,
                state: "open".into(),
                participants: atual.participants,
                ts: crate::identity::now_ms(),
            },
        );
    }

    pub fn room_join(self: &Arc<Self>, conv_id: &str, kind: &str) -> Result<(String, Vec<String>)> {
        let room = {
            let rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            rooms.get(conv_id).cloned()
        };
        let Some(room) = room else {
            return Err(DistorrentError::Protocol(
                "a chamada encerrou ou ainda não foi anunciada".into(),
            ));
        };
        let cap = crate::storage::Store::MAX_CALL_PARTICIPANTS as usize;
        let eu = self.identity.fingerprint.clone();
        if !self.store.is_in_call(&room.call_id, &eu) && room.participants.len() >= cap {
            return Err(DistorrentError::Protocol(format!(
                "sala cheia: limite de {cap} participantes"
            )));
        }
        let host = room.host_fp.clone();
        let mut alvos: Vec<String> = room
            .participants
            .iter()
            .filter(|fp| *fp != &self.identity.fingerprint)
            .cloned()
            .collect();
        if alvos.is_empty() && !host.is_empty() && host != self.identity.fingerprint {
            alvos.push(host);
        }
        if alvos.is_empty() {
            return Err(DistorrentError::Protocol(
                "ninguém na sala para entrar".into(),
            ));
        }
        self.store.reopen_call(&room.call_id, conv_id)?;
        let _ = kind;
        // Entra primeiro: se o teto do store recusar, nenhum convite saiu.
        self.store.join_call(&room.call_id, &eu)?;
        #[cfg(target_os = "linux")]
        for fp in &alvos {
            self.native_pair_begin(&room.call_id, fp);
        }
        for fp in &alvos {
            let _ = self.store.join_call(&room.call_id, fp);
            self.queue_or_send_call_frame(
                fp,
                SecureFrame::CallAddParticipant {
                    call_id: room.call_id.clone(),
                    fp: eu.clone(),
                    kind: String::new(),
                },
            );
        }
        // Entra também na SALA ANUNCIADA: sem isto quem já estava nunca via o
        // recém-chegado (o roster local só recebia o anúncio do host).
        let (kind_atual, participantes) = {
            let mut rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            let mut lista = rooms
                .get(conv_id)
                .map(|r| r.participants.clone())
                .unwrap_or_else(|| room.participants.clone());
            if !lista.iter().any(|p| p == &self.identity.fingerprint) {
                lista.push(self.identity.fingerprint.clone());
                rooms.set_participants(conv_id, lista.clone());
            }
            (
                rooms
                    .get(conv_id)
                    .map(|r| r.kind.clone())
                    .unwrap_or_else(|| room.kind.clone()),
                lista,
            )
        };
        self.room_announce(
            conv_id,
            SecureFrame::CallRoom {
                call_id: room.call_id.clone(),
                conv_id: conv_id.to_string(),
                kind: kind_atual,
                state: "open".into(),
                participants: participantes.clone(),
                ts: crate::identity::now_ms(),
            },
        );
        Ok((room.call_id, alvos))
    }

    fn room_dm_matches(&self, conv_id: &str, peer_fp: &str) -> bool {
        peer_fp != self.identity.fingerprint
            && crate::storage::Store::dm_conversation_id(&self.identity.fingerprint, peer_fp)
                == conv_id
    }

    pub fn room_open(
        &self,
        call_id: &str,
        conv_id: &str,
        kind: &str,
        participants: Vec<String>,
    ) -> Vec<String> {
        if call_id.is_empty() || conv_id.is_empty() {
            return Vec::new();
        }
        let me = self.identity.fingerprint.clone();
        let Some(participants) = prepare_participants(&me, &participants) else {
            return Vec::new();
        };
        let room = {
            let mut rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            rooms.open(
                call_id,
                conv_id,
                kind,
                &me,
                participants,
                crate::identity::now_ms(),
            )
        };
        let _ = self.events.send(EngineEvent::CallRoom {
            call_id: room.call_id,
            conv_id: room.conv_id,
            kind: room.kind,
            state: "open".into(),
            participants: room.participants,
            host_fp: room.host_fp,
        });
        self.room_targets(conv_id)
    }

    pub fn room_close(&self, conv_id: &str) -> Vec<String> {
        let fechada = {
            let mut rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            rooms.close(conv_id)
        };
        let Some(room) = fechada else {
            return Vec::new();
        };
        let _ = self.events.send(EngineEvent::CallRoom {
            call_id: room.call_id,
            conv_id: room.conv_id,
            kind: room.kind,
            state: "closed".into(),
            participants: Vec::new(),
            host_fp: room.host_fp,
        });
        self.room_targets(conv_id)
    }

    pub fn rooms_snapshot(&self) -> Vec<EngineEvent> {
        let rooms = self
            .call_rooms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .all();
        rooms
            .into_iter()
            .map(|r| EngineEvent::CallRoom {
                call_id: r.call_id,
                conv_id: r.conv_id,
                kind: r.kind,
                state: "open".into(),
                participants: r.participants,
                host_fp: r.host_fp,
            })
            .collect()
    }

    pub fn room_tick(&self) {
        let me = self.identity.fingerprint.clone();
        let now = crate::identity::now_ms();
        let mine: Vec<(String, String, String, Vec<String>)> = {
            let mut rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            for morta in rooms.reap(ROOM_TTL_MS, now) {
                let _ = self.events.send(EngineEvent::CallRoom {
                    call_id: morta.call_id,
                    conv_id: morta.conv_id,
                    kind: morta.kind,
                    state: "closed".into(),
                    participants: Vec::new(),
                    host_fp: morta.host_fp,
                });
            }
            rooms
                .all()
                .into_iter()
                .filter(|r| r.host_fp == me)
                .map(|r| (r.call_id, r.conv_id, r.kind, r.participants))
                .collect()
        };
        for (call_id, conv_id, kind, participants) in mine {
            self.publish_room(&call_id, &conv_id, &kind, participants);
        }
    }

    pub fn room_targets(&self, conv_id: &str) -> Vec<String> {
        let me = &self.identity.fingerprint;
        let mut out: Vec<String> = self
            .store
            .list_group_members(conv_id)
            .unwrap_or_default()
            .into_iter()
            .map(|(fp, _)| fp)
            .filter(|fp| fp != me)
            .collect();
        if out.is_empty() {
            if let Ok(Some(conv)) = self.store.get_conversation(conv_id) {
                if !conv.peer_fp.is_empty() && &conv.peer_fp != me {
                    out.push(conv.peer_fp);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    pub fn room_announce(&self, _conv_id: &str, frame: SecureFrame) {
        let conv_id = match &frame {
            SecureFrame::CallRoom { conv_id, .. } => conv_id.clone(),
            _ => return,
        };
        for fp in self.room_targets(&conv_id) {
            self.cmd_tx
                .send(EngineCmd::SendToPeer(fp, frame.clone()))
                .ok();
        }
    }

    pub fn room_receive(
        &self,
        peer_fp: &str,
        call_id: &str,
        conv_id: &str,
        kind: &str,
        state: &str,
        participants: Vec<String>,
    ) {
        self.room_receive_at(
            peer_fp,
            call_id,
            conv_id,
            kind,
            state,
            participants,
            crate::identity::now_ms(),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn room_receive_at(
        &self,
        peer_fp: &str,
        call_id: &str,
        conv_id: &str,
        kind: &str,
        state: &str,
        participants: Vec<String>,
        snapshot_ms: i64,
    ) {
        if conv_id.is_empty() {
            return;
        }
        let membro = self
            .store
            .list_group_members(conv_id)
            .map(|m| m.iter().any(|(fp, _)| fp == peer_fp))
            .unwrap_or(false)
            || self
                .store
                .get_conversation(conv_id)
                .ok()
                .flatten()
                .map(|c| c.kind == "dm" && (c.peer_fp == peer_fp || c.peer_fp.is_empty()))
                .unwrap_or(false)
            || self.room_dm_matches(conv_id, peer_fp);
        if !membro {
            return;
        }
        if state != "open" && state != "closed" {
            // Estado desconhecido não abre sala (antes qualquer string abria).
            return;
        }
        let (desatualizado, mesmo_call) = {
            let rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            match rooms.get(conv_id) {
                Some(r) => (snapshot_ms < r.snapshot_ms, r.call_id == call_id),
                None => (false, false),
            }
        };
        if desatualizado {
            return;
        }
        if snapshot_ms > crate::identity::now_ms() + ROOM_FUTURE_SKEW_MS {
            // Relógio absurdamente adiantado travaria updates legítimos.
            return;
        }
        let _ = self
            .store
            .ensure_dm_conversation(&self.identity.fingerprint, peer_fp, "");
        if state == "closed" {
            let existe = {
                let rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
                rooms.get(conv_id).is_some()
            };
            if existe {
                let pode_fechar = {
                    let rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
                    rooms
                        .get(conv_id)
                        .map(|r| {
                            r.host_fp == peer_fp || r.participants.iter().any(|f| f == peer_fp)
                        })
                        .unwrap_or(false)
                };
                if !pode_fechar {
                    return;
                }
            }
            let fechada = {
                let mut rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
                rooms.close(conv_id)
            };
            if let Some(room) = fechada {
                let _ = self.events.send(EngineEvent::CallRoom {
                    call_id: room.call_id,
                    conv_id: room.conv_id,
                    kind: room.kind,
                    state: "closed".into(),
                    participants: Vec::new(),
                    host_fp: room.host_fp,
                });
            }
            return;
        }
        if state == "open" && participants.is_empty() {
            // Sala vazia não é sala: aceitar criaria um room fantasma em que
            // `room_join` promete entrada sem ninguém do outro lado.
            return;
        }
        let Some(participants) = sanitize_participants(&participants) else {
            return;
        };
        if !mesmo_call && !participants.iter().any(|p| p == peer_fp) {
            // Anúncio novo precisa incluir quem anuncia: impede usar a sala
            // para expor terceiros que nunca entraram nela.
            return;
        }
        let room = {
            let mut rooms = self.call_rooms.lock().unwrap_or_else(|e| e.into_inner());
            // O publisher aqui é o PEER que anunciou (host ou convidado). A
            // lista de participantes é a fonte da verdade; a regra antiga só
            // aceitava atualização de quem era host, então a entrada de um
            // convidado nunca entrava no roster de quem já estava.
            let existente = rooms.get(conv_id).cloned();
            match existente {
                Some(atual) if atual.call_id == call_id => {
                    // Aceitar a atualização quando o publisher está na lista
                    // nova (entrou) OU estava na antiga (saiu). Recusar quem
                    // não é nem uma coisa nem outra impede um peer de reescrever
                    // o roster de terceiros.
                    let entrou = participants.iter().any(|p| p == peer_fp);
                    let saiu = atual.participants.iter().any(|p| p == peer_fp);
                    if !entrou && !saiu {
                        atual
                    } else {
                        rooms.set_participants_at(
                            conv_id,
                            participants.clone(),
                            crate::identity::now_ms(),
                            snapshot_ms,
                        );
                        let mut r = atual;
                        r.participants = participants;
                        r.snapshot_ms = snapshot_ms;
                        r.kind = if kind.is_empty() {
                            r.kind
                        } else {
                            kind.to_string()
                        };
                        if !r.participants.iter().any(|p| p == &r.host_fp) {
                            r.host_fp = r.participants.first().cloned().unwrap_or_default();
                        }
                        r
                    }
                }
                _ => rooms.open_at(
                    call_id,
                    conv_id,
                    kind,
                    peer_fp,
                    participants,
                    crate::identity::now_ms(),
                    snapshot_ms,
                ),
            }
        };
        let _ = self.events.send(EngineEvent::CallRoom {
            call_id: room.call_id,
            conv_id: room.conv_id,
            kind: room.kind,
            state: "open".into(),
            participants: room.participants,
            host_fp: room.host_fp,
        });
    }

    pub fn flush_rooms_to(&self, peer_fp: &str) {
        for room in self
            .call_rooms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .all()
        {
            let meu = self
                .room_targets(&room.conv_id)
                .iter()
                .any(|fp| fp == peer_fp);
            if !meu {
                continue;
            }
            self.cmd_tx
                .send(EngineCmd::SendToPeer(
                    peer_fp.to_string(),
                    SecureFrame::CallRoom {
                        call_id: room.call_id,
                        conv_id: room.conv_id,
                        kind: room.kind,
                        state: "open".into(),
                        participants: room.participants,
                        ts: crate::identity::now_ms(),
                    },
                ))
                .ok();
        }
    }

    pub fn room_tick_arc(self: &Arc<Self>) {
        self.room_tick();
    }
}
