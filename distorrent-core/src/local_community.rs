// Local Community Mode (DI 9.5): log de eventos replicado entre pares da LAN.
// O evento local entra com ID determinístico; ao reconectar, cada peer troca a
// fila ainda não confirmada, o merge resolve conflitos pela mesma regra em
// todos os lados e o ACK libera o evento para não reenviar. O payload é opaco
// para o transporte: aplicar o evento à UI/estado é papel de quem o consome.

use crate::storage::Store;
use rusqlite::{params, OptionalExtension};

/// Limites de entrada: um frame de sync não pode virar despejo de memória.
pub const LOCAL_EVENT_MAX_PAYLOAD: usize = 16 * 1024;
pub const LOCAL_EVENT_MAX_BATCH: usize = 32;
pub const LOCAL_EVENT_MAX_ID: usize = 64;
pub const LOCAL_EVENT_MAX_AUTHOR: usize = 128;
const LOCAL_EVENT_KEEP: i64 = 5_000;
const LOCAL_EVENT_RETENTION_MS: i64 = 30 * 24 * 60 * 60 * 1_000;

/// Evento local canônico. `payload` é o corpo já serializado pelo chamador.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LocalEvent {
    pub id: String,
    pub ts: i64,
    pub author_fp: String,
    pub payload: String,
}

impl LocalEvent {
    pub fn new(id: &str, ts: i64, author_fp: &str, payload: &str) -> Self {
        Self {
            id: id.to_string(),
            ts,
            author_fp: author_fp.to_string(),
            payload: payload.to_string(),
        }
    }

    /// Regra determinística e independente de ordem: vence o evento mais
    /// novo; empate vai para o autor de fingerprint menor; último empate,
    /// payload menor. Os dois lados aplicam a mesma regra e convergem.
    fn beats(&self, other: &Self) -> bool {
        self.ts > other.ts
            || (self.ts == other.ts
                && (self.author_fp < other.author_fp
                    || (self.author_fp == other.author_fp && self.payload < other.payload)))
    }

    pub fn is_valid(&self) -> bool {
        !self.id.is_empty()
            && self.id.len() <= LOCAL_EVENT_MAX_ID
            && self.id.starts_with("le_")
            && self.ts > 0
            && !self.author_fp.is_empty()
            && self.author_fp.len() <= LOCAL_EVENT_MAX_AUTHOR
            && !self.payload.is_empty()
            && self.payload.len() <= LOCAL_EVENT_MAX_PAYLOAD
            && !self.payload.chars().any(|c| c == '\0')
    }

    /// ID derivado do conteúdo: reenvio/replay do mesmo evento converge para
    /// a mesma linha em vez de duplicar.
    fn content_id(author_fp: &str, ts: i64, payload: &str) -> String {
        let mut buf = Vec::with_capacity(author_fp.len() + payload.len() + 16);
        buf.extend_from_slice(author_fp.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&ts.to_be_bytes());
        buf.push(0);
        buf.extend_from_slice(payload.as_bytes());
        format!("le_{}", &blake3::hash(&buf).to_hex()[..32])
    }
}

/// Fila de eventos construída enquanto nenhum peer estava alcançável.
#[derive(Debug, Default)]
pub struct OfflineQueue {
    events: Vec<LocalEvent>,
}

impl OfflineQueue {
    /// Insere sem duplicar: mesmo `id` já enfileirado é ignorado.
    /// Retorna `false` quando era duplicado.
    pub fn push(&mut self, ev: LocalEvent) -> bool {
        if self.events.iter().any(|e| e.id == ev.id) {
            return false;
        }
        self.events.push(ev);
        true
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Entrega a fila para sincronização sem consumi-la: o estado local só é
    /// descartado depois de a reconciliação confirmar o merge.
    pub fn snapshot(&self) -> Vec<LocalEvent> {
        self.events.clone()
    }

    /// Só depois de reconciliado: limpa o que o outro lado já confirmou.
    pub fn retain_unconfirmed(&mut self, confirmed_ids: &[String]) {
        self.events
            .retain(|e| !confirmed_ids.iter().any(|id| id == &e.id));
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    /// IDs remotos aceitos no estado (novos ou vencedores de conflito).
    pub accepted_remote: Vec<String>,
    /// Recepções repetidas do mesmo evento, descartadas sem duplicar.
    pub duplicates: usize,
    /// Mesmo ID com conteúdo divergente: resolvido pela regra determinística.
    pub conflicts: usize,
    /// Eventos locais preservados no estado final.
    pub kept_local: usize,
}

/// Mescla fila local e fila remota num estado único e igual nos dois lados.
pub fn reconcile(
    local: Vec<LocalEvent>,
    remote: Vec<LocalEvent>,
) -> (Vec<LocalEvent>, ReconcileReport) {
    let mut merged: Vec<LocalEvent> = Vec::with_capacity(local.len() + remote.len());
    let mut report = ReconcileReport::default();

    for ev in local.iter() {
        push_merged(&mut merged, &mut report, ev.clone(), true);
    }
    for ev in remote {
        push_merged(&mut merged, &mut report, ev, false);
    }
    report.kept_local = merged
        .iter()
        .filter(|e| {
            local
                .iter()
                .any(|l| l.id == e.id && l.payload == e.payload && l.ts == e.ts)
        })
        .count();
    (merged, report)
}

fn push_merged(
    merged: &mut Vec<LocalEvent>,
    report: &mut ReconcileReport,
    ev: LocalEvent,
    from_local: bool,
) {
    if let Some(cur) = merged.iter_mut().find(|e| e.id == ev.id) {
        if *cur == ev {
            // Evento idêntico já conhecido: dedupe, nunca duplica.
            if !from_local {
                report.duplicates += 1;
            }
            return;
        }
        if ev.beats(cur) {
            // Conflito real: mesmo ID, conteúdo divergente. A regra decide
            // dos dois lados, então ambos acabam com o mesmo vencedor.
            report.conflicts += 1;
            if !from_local {
                report.accepted_remote.push(ev.id.clone());
            }
            *cur = ev;
        } else if !from_local {
            // Local mais novo ou vencedor do desempate: estado local preservado.
            report.conflicts += 1;
        }
        return;
    }
    if !from_local {
        report.accepted_remote.push(ev.id.clone());
    }
    merged.push(ev);
}

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MergeOutcome {
    pub accepted: usize,
    pub duplicates: usize,
    pub conflicts: usize,
}

impl Store {
    /// Registra uma ação local do próprio usuário. A autorização de membro é
    /// feita no motor, que conhece o vínculo; aqui só se valida a forma.
    pub fn local_event_record(
        &self,
        community_id: &str,
        author_fp: &str,
        payload: &str,
    ) -> crate::Result<LocalEvent> {
        if community_id.is_empty() || community_id.len() > 128 {
            return Err(crate::DistorrentError::Protocol(
                "comunidade inválida para evento local".into(),
            ));
        }
        if self.get_community(community_id)?.is_none() {
            return Err(crate::DistorrentError::Protocol(
                "comunidade não encontrada".into(),
            ));
        }
        let payload = payload.trim();
        if payload.is_empty() || payload.len() > LOCAL_EVENT_MAX_PAYLOAD {
            return Err(crate::DistorrentError::Protocol(format!(
                "evento local precisa ter 1..={LOCAL_EVENT_MAX_PAYLOAD} bytes"
            )));
        }
        if author_fp.is_empty() || author_fp.len() > LOCAL_EVENT_MAX_AUTHOR {
            return Err(crate::DistorrentError::Protocol(
                "autor inválido para evento local".into(),
            ));
        }
        let ts = crate::identity::now_ms();
        let id = LocalEvent::content_id(author_fp, ts, payload);
        let ev = LocalEvent::new(&id, ts, author_fp, payload);
        let conn = self.locked();
        conn.execute(
            "INSERT OR IGNORE INTO local_events(community_id,id,ts,author_fp,payload,created_at)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![community_id, ev.id, ev.ts, ev.author_fp, ev.payload, ts],
        )?;
        drop(conn);
        self.local_events_prune()?;
        Ok(ev)
    }

    /// Eventos ainda não confirmados pelo peer. A confirmação é por peer para
    /// que um membro novo receba o histórico mesmo depois do ACK de outro.
    pub fn local_events_unsynced(
        &self,
        community_id: &str,
        peer_fp: &str,
        limit: usize,
    ) -> crate::Result<Vec<LocalEvent>> {
        let limit = limit.clamp(1, LOCAL_EVENT_MAX_BATCH as usize) as i64;
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT e.id,e.ts,e.author_fp,e.payload FROM local_events e
             WHERE e.community_id=?1
               AND NOT EXISTS (
                 SELECT 1 FROM local_event_syncs s
                 WHERE s.community_id=e.community_id AND s.event_id=e.id AND s.peer_fp=?2
               )
             ORDER BY e.ts ASC, e.id ASC LIMIT ?3",
        )?;
        let rows = st
            .query_map(params![community_id, peer_fp, limit], |r| {
                Ok(LocalEvent {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    author_fp: r.get(2)?,
                    payload: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Aplica eventos remotos autenticados. `from_peer` já foi autorizado como
    /// membro pelo motor e só pode assinar os próprios eventos.
    pub fn local_events_merge(
        &self,
        community_id: &str,
        events: &[LocalEvent],
        from_peer: &str,
    ) -> crate::Result<MergeOutcome> {
        if events.len() > LOCAL_EVENT_MAX_BATCH {
            return Err(crate::DistorrentError::Protocol(
                "lote de eventos locais grande demais".into(),
            ));
        }
        let mut outcome = MergeOutcome::default();
        let conn = self.locked();
        for ev in events {
            if !ev.is_valid() || ev.author_fp != from_peer {
                continue;
            }
            let existing = conn
                .query_row(
                    "SELECT id,ts,author_fp,payload FROM local_events
                     WHERE community_id=?1 AND id=?2",
                    params![community_id, ev.id],
                    |r| {
                        Ok(LocalEvent {
                            id: r.get(0)?,
                            ts: r.get(1)?,
                            author_fp: r.get(2)?,
                            payload: r.get(3)?,
                        })
                    },
                )
                .optional()?;
            match existing {
                None => {
                    conn.execute(
                        "INSERT OR IGNORE INTO local_events(community_id,id,ts,author_fp,payload,created_at)
                         VALUES(?1,?2,?3,?4,?5,?6)",
                        params![
                            community_id,
                            ev.id,
                            ev.ts,
                            ev.author_fp,
                            ev.payload,
                            crate::identity::now_ms()
                        ],
                    )?;
                    outcome.accepted += 1;
                }
                Some(cur) if cur == *ev => outcome.duplicates += 1,
                Some(cur) if ev.beats(&cur) => {
                    conn.execute(
                        "UPDATE local_events SET ts=?3,author_fp=?4,payload=?5
                         WHERE community_id=?1 AND id=?2",
                        params![community_id, ev.id, ev.ts, ev.author_fp, ev.payload],
                    )?;
                    outcome.accepted += 1;
                    outcome.conflicts += 1;
                }
                Some(_) => outcome.conflicts += 1,
            }
        }
        Ok(outcome)
    }

    /// ACK do peer: marca os IDs confirmados para não reenviar a ele. IDs
    /// desconhecidos são ignorados (ACK não cria evento nem prova conteúdo).
    pub fn local_events_mark_synced(
        &self,
        community_id: &str,
        peer_fp: &str,
        ids: &[String],
    ) -> crate::Result<usize> {
        if ids.len() > LOCAL_EVENT_MAX_BATCH * 8 {
            return Err(crate::DistorrentError::Protocol(
                "ACK de eventos grande demais".into(),
            ));
        }
        let now = crate::identity::now_ms();
        let mut marked = 0;
        let conn = self.locked();
        for id in ids {
            if id.is_empty() || id.len() > LOCAL_EVENT_MAX_ID {
                continue;
            }
            let exists: bool = conn
                .query_row(
                    "SELECT 1 FROM local_events WHERE community_id=?1 AND id=?2",
                    params![community_id, id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if !exists {
                continue;
            }
            marked += conn.execute(
                "INSERT OR IGNORE INTO local_event_syncs(community_id,event_id,peer_fp,synced_at)
                 VALUES(?1,?2,?3,?4)",
                params![community_id, id, peer_fp, now],
            )?;
        }
        Ok(marked)
    }

    pub fn local_events_list(
        &self,
        community_id: &str,
        limit: usize,
    ) -> crate::Result<Vec<LocalEvent>> {
        let limit = limit.clamp(1, 500) as i64;
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT id,ts,author_fp,payload FROM local_events
             WHERE community_id=?1 ORDER BY ts DESC, id DESC LIMIT ?2",
        )?;
        let rows = st
            .query_map(params![community_id, limit], |r| {
                Ok(LocalEvent {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    author_fp: r.get(2)?,
                    payload: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Poda por idade e por teto. Evento ainda sem nenhum ACK é preservado
    /// dentro do teto: apagar a única cópia local não é reconciliar.
    pub fn local_events_prune(&self) -> crate::Result<usize> {
        let conn = self.locked();
        let cutoff = crate::identity::now_ms() - LOCAL_EVENT_RETENTION_MS;
        let mut removed = conn.execute(
            "DELETE FROM local_events
             WHERE created_at < ?1
               AND EXISTS (SELECT 1 FROM local_event_syncs s
                           WHERE s.community_id=local_events.community_id
                             AND s.event_id=local_events.id)",
            params![cutoff],
        )?;
        removed += conn.execute(
            "DELETE FROM local_events WHERE rowid IN (
               SELECT e.rowid FROM local_events e
               ORDER BY e.ts ASC, e.id ASC
               LIMIT MAX(0, (SELECT COUNT(*) FROM local_events) - ?1)
             )",
            params![LOCAL_EVENT_KEEP],
        )?;
        conn.execute(
            "DELETE FROM local_event_syncs
             WHERE NOT EXISTS (SELECT 1 FROM local_events e
                               WHERE e.community_id=local_event_syncs.community_id
                                 AND e.id=local_event_syncs.event_id)",
            [],
        )?;
        Ok(removed)
    }
}

#[cfg(test)]
mod store_tests {
    use super::*;

    fn store_com_comunidade() -> Store {
        let s = Store::open_in_memory().unwrap();
        s.create_community("c1", "C1", "dono", &[]).unwrap();
        s.join_community("c1", "C1", "dono", "peer", "Peer", &[])
            .unwrap();
        s
    }

    #[test]
    fn evento_local_fica_pendente_por_peer_ate_o_ack() {
        let s = store_com_comunidade();
        let ev = s.local_event_record("c1", "dono", "{\"a\":1}").unwrap();
        assert!(ev.id.starts_with("le_"));
        assert_eq!(s.local_events_unsynced("c1", "peer", 10).unwrap().len(), 1);
        assert_eq!(
            s.local_events_mark_synced("c1", "peer", &[ev.id.clone()])
                .unwrap(),
            1
        );
        assert!(s
            .local_events_unsynced("c1", "peer", 10)
            .unwrap()
            .is_empty());
        // Outro peer ainda recebe: o ACK é por peer, não global.
        assert_eq!(s.local_events_unsynced("c1", "outro", 10).unwrap().len(), 1);
        assert_eq!(s.local_events_list("c1", 10).unwrap().len(), 1);
    }

    #[test]
    fn replay_e_duplicado_e_conflito_converge_pela_regra() {
        let s = store_com_comunidade();
        let a = LocalEvent::new("le_mesmo", 100, "peer", "a");
        let b = LocalEvent::new("le_mesmo", 200, "peer", "b");
        let r1 = s.local_events_merge("c1", &[a.clone()], "peer").unwrap();
        assert_eq!(r1.accepted, 1);
        let r2 = s.local_events_merge("c1", &[a.clone()], "peer").unwrap();
        assert_eq!((r2.accepted, r2.duplicates), (0, 1));
        let r3 = s.local_events_merge("c1", &[b.clone()], "peer").unwrap();
        assert_eq!((r3.accepted, r3.conflicts), (1, 1));
        let r4 = s.local_events_merge("c1", &[a], "peer").unwrap();
        assert_eq!((r4.accepted, r4.conflicts), (0, 1));

        let s2 = store_com_comunidade();
        s2.local_events_merge("c1", &[b.clone()], "peer").unwrap();
        s2.local_events_merge(
            "c1",
            &[LocalEvent::new("le_mesmo", 100, "peer", "a")],
            "peer",
        )
        .unwrap();
        assert_eq!(
            s.local_events_list("c1", 10).unwrap(),
            s2.local_events_list("c1", 10).unwrap(),
            "ordem de chegada não muda o vencedor"
        );
        assert_eq!(s.local_events_list("c1", 10).unwrap()[0].payload, "b");
    }

    #[test]
    fn merge_nao_aceita_autoria_de_outro_peer() {
        let s = store_com_comunidade();
        let forjado = LocalEvent::new("le_x", 100, "outra", "x");
        let r = s.local_events_merge("c1", &[forjado], "peer").unwrap();
        assert_eq!(r.accepted, 0);
        assert!(s.local_events_list("c1", 10).unwrap().is_empty());
    }

    #[test]
    fn evento_local_valida_tamanho_e_conteudo() {
        let s = store_com_comunidade();
        assert!(s.local_event_record("c1", "dono", "").is_err());
        let grande = "x".repeat(LOCAL_EVENT_MAX_PAYLOAD + 1);
        assert!(s.local_event_record("c1", "dono", &grande).is_err());
        assert!(s.local_event_record("nao-existe", "dono", "x").is_err());
        let com_nul = LocalEvent::new("le_nul", 10, "peer", "a\0b");
        assert!(!com_nul.is_valid());
        assert!(!LocalEvent::new("curto", 10, "peer", "a").is_valid());
    }
}
