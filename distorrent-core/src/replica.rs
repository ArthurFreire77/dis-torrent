// Replica Intelligence (Parte 8): registro de réplicas por conteúdo,
// detecção de conteúdos com poucas cópias, réplicas corrompidas e
// distribuição. NÃO faz download automático nem replica por conta própria —
// só registra, mede e prioriza.

use super::*;
use rusqlite::params;

/// Uma réplica registrada de um conteúdo.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReplicaRow {
    pub content_id: String,
    pub peer_fp: String,
    /// Última verificação (hash conferido) em ms.
    pub verified_at: i64,
    /// 1 = réplica íntegra/útil; 0 = marcada corrompida ou indisponível.
    pub available: bool,
}

/// Prioridade de um conteúdo vulnerável: menos cópias verificadas e menos
/// disponibilidade sobem a prioridade; conteúdo maior dentro da quota pesa
/// um pouco mais. NÃO autoriza replicação automática — é fila para decisão
/// humana/da camada de cima.
pub fn scarce_priority(verified: i64, availability: f64, size: i64, quota_bytes: i64) -> f64 {
    let copies_ratio = 1.0 / (verified.max(0) as f64 + 1.0);
    let availability = availability.clamp(0.0, 1.0);
    let size_ratio = if quota_bytes > 0 {
        ((size.max(0) as f64 / quota_bytes as f64) * 0.1).min(0.1)
    } else {
        0.0
    };
    copies_ratio + (1.0 - availability) + size_ratio
}

impl Store {
    /// Registra/atualiza uma réplica. `verified_at` só avança (nunca regride);
    /// `available` reflete a última observação.
    pub fn replica_record(
        &self,
        content_id: &str,
        peer_fp: &str,
        verified_at: i64,
        available: bool,
    ) -> Result<()> {
        if content_id.trim().is_empty() || peer_fp.trim().is_empty() {
            return Err(DistorrentError::Protocol(
                "registro de réplica exige content_id e peer_fp".into(),
            ));
        }
        self.locked().execute(
            "INSERT INTO file_replicas(content_id,peer_fp,verified_at,available)
             VALUES(?1,?2,?3,?4)
             ON CONFLICT(content_id,peer_fp) DO UPDATE SET
               verified_at=MAX(file_replicas.verified_at, excluded.verified_at),
               available=excluded.available",
            params![content_id, peer_fp, verified_at, available as i64],
        )?;
        Ok(())
    }

    pub fn replicas_of(&self, content_id: &str) -> Result<Vec<ReplicaRow>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT content_id,peer_fp,verified_at,available
             FROM file_replicas WHERE content_id=?1 ORDER BY verified_at DESC",
        )?;
        let rows = st
            .query_map(params![content_id], Self::replica_row_map)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn replica_row_map(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReplicaRow> {
        Ok(ReplicaRow {
            content_id: r.get(0)?,
            peer_fp: r.get(1)?,
            verified_at: r.get(2)?,
            available: r.get::<_, i64>(3)? != 0,
        })
    }

    /// Réplicas verificadas e disponíveis (a contagem que protege a última
    /// cópia no IMR).
    pub fn replica_verified_count(&self, content_id: &str) -> Result<i64> {
        self.locked()
            .query_row(
                "SELECT COUNT(*) FROM file_replicas WHERE content_id=?1 AND available=1",
                params![content_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
    }

    /// Marca uma réplica como corrompida/indisponível (com validação de hash
    /// ou falha de transferência). O registro permanece para auditoria.
    pub fn replica_mark_corrupted(&self, content_id: &str, peer_fp: &str) -> Result<()> {
        self.locked().execute(
            "UPDATE file_replicas SET available=0 WHERE content_id=?1 AND peer_fp=?2",
            params![content_id, peer_fp],
        )?;
        Ok(())
    }

    /// Distribuição observada: todos os pares que já provaram guardar cada
    /// conteúdo, mais recentes primeiro.
    pub fn replica_distribution(&self, limit: i64) -> Result<Vec<ReplicaRow>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT content_id,peer_fp,verified_at,available
             FROM file_replicas ORDER BY verified_at DESC LIMIT ?1",
        )?;
        let rows = st
            .query_map(params![limit.max(0)], Self::replica_row_map)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Conteúdos com menos de `min_verified` réplicas verificadas — a fila de
    /// conteúdos vulneráveis. Sem registro de réplicas, o conteúdo aparece
    /// como desconhecido (count 0) e nunca é tratado como seguro.
    pub fn replica_scarce_contents(
        &self,
        min_verified: i64,
        limit: i64,
    ) -> Result<Vec<(String, i64)>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT f.file_id,
                    (SELECT COUNT(*) FROM file_replicas r
                      WHERE r.content_id = f.file_id AND r.available = 1) AS copies
               FROM files f
              WHERE f.owner_fp <> ''
              GROUP BY f.file_id
             HAVING copies < ?1
              ORDER BY copies ASC, f.created_at ASC
              LIMIT ?2",
        )?;
        let rows = st
            .query_map(params![min_verified.max(0), limit.max(0)], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Fração de réplicas disponíveis E verificadas recentemente
    /// (`freshness_ms`). Réplica velha demais conta como indisponível —
    /// disponibilidade é observada, não prometida.
    pub fn replica_availability(&self, content_id: &str, now_ms: i64, freshness_ms: i64) -> f64 {
        let conn = self.locked();
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_replicas WHERE content_id=?1",
                params![content_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if total == 0 {
            return 0.0;
        }
        let fresh: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_replicas
                  WHERE content_id=?1 AND available=1 AND verified_at>=?2",
                params![content_id, now_ms.saturating_sub(freshness_ms.max(0))],
                |r| r.get(0),
            )
            .unwrap_or(0);
        (fresh as f64 / total as f64).clamp(0.0, 1.0)
    }
}
