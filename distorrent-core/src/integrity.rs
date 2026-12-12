// Data Integrity Guardian (Parte 11): verificação de hash de bloco/arquivo,
// detecção de corrupção, registro de falhas e seleção de outra réplica.
// Nenhuma origem é confiável por si: todo conteúdo é validado por hash.

use super::*;
use rusqlite::params;

/// Resultado da verificação de um bloco/arquivo.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IntegrityVerdict {
    pub ok: bool,
    pub content_id: String,
    /// Réplica substituta sugerida quando a verificada falhou.
    pub replacement_peer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IntegrityFailure {
    pub id: i64,
    pub content_id: String,
    pub peer_fp: String,
    /// `blob_hash` | `chunk_hash` | `transfer` | `restore` ...
    pub kind: String,
    pub detail: String,
    pub created_at: i64,
}

/// blake3 do conteúdo confere com o hash esperado? Hash em hex, case-insensitive.
pub fn verify_blob(expected_hash_hex: &str, data: &[u8]) -> bool {
    let expected = expected_hash_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    hex::encode(blake3::hash(data).as_bytes()) == expected
}

/// Verificação de bloco individual (mesma função; nome explícito para o
/// fluxo de blocos).
pub fn verify_chunk(expected_hash_hex: &str, chunk: &[u8]) -> bool {
    verify_blob(expected_hash_hex, chunk)
}

impl Store {
    /// Registra uma falha de integridade e mantém o log dentro do teto.
    pub fn integrity_record_failure(
        &self,
        content_id: &str,
        peer_fp: &str,
        kind: &str,
        detail: &str,
    ) -> Result<()> {
        let conn = self.locked();
        conn.execute(
            "INSERT INTO integrity_failures(content_id,peer_fp,kind,detail,created_at)
             VALUES(?1,?2,?3,?4,?5)",
            params![
                content_id,
                peer_fp,
                kind,
                crate::names::sanitize_text(detail, 280),
                crate::identity::now_ms()
            ],
        )?;
        conn.execute(
            "DELETE FROM integrity_failures WHERE id NOT IN (
               SELECT id FROM integrity_failures ORDER BY id DESC LIMIT ?1
             )",
            params![Store::INTEGRITY_FAILURES_MAX],
        )?;
        Ok(())
    }

    pub fn integrity_failures(
        &self,
        content_id: Option<&str>,
        limit: i64,
    ) -> Result<Vec<IntegrityFailure>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT id,content_id,peer_fp,kind,detail,created_at
             FROM integrity_failures
             WHERE (?1 IS NULL OR content_id=?1)
             ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = st
            .query_map(params![content_id, limit.max(0)], |r| {
                Ok(IntegrityFailure {
                    id: r.get(0)?,
                    content_id: r.get(1)?,
                    peer_fp: r.get(2)?,
                    kind: r.get(3)?,
                    detail: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Escolhe outra réplica disponível, excluindo a que falhou. Mais
    /// recentemente verificada primeiro. `None` = não há alternativa conhecida
    /// (não há promessa de réplica sem registro verificado).
    pub fn integrity_select_replica(
        &self,
        content_id: &str,
        exclude_peer: &str,
    ) -> Result<Option<String>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT peer_fp FROM file_replicas
              WHERE content_id=?1 AND available=1 AND peer_fp<>?2
              ORDER BY verified_at DESC LIMIT 1",
        )?;
        let row = st
            .query_row(params![content_id, exclude_peer], |r| r.get::<_, String>(0))
            .optional()?;
        Ok(row)
    }

    /// Fluxo completo da Parte 11 para um bloco/arquivo recebido:
    /// verifica o hash; se falhar, registra o evento, isola a réplica ruim
    /// (marca corrompida) e sugere outra réplica verificada.
    pub fn integrity_check_block(
        &self,
        content_id: &str,
        peer_fp: &str,
        expected_hash_hex: &str,
        data: &[u8],
    ) -> Result<IntegrityVerdict> {
        if verify_chunk(expected_hash_hex, data) {
            return Ok(IntegrityVerdict {
                ok: true,
                content_id: content_id.into(),
                replacement_peer: None,
            });
        }
        self.integrity_record_failure(
            content_id,
            peer_fp,
            "chunk_hash",
            "bloco corrompido: hash não confere",
        )?;
        self.replica_mark_corrupted(content_id, peer_fp)?;
        let replacement = self.integrity_select_replica(content_id, peer_fp)?;
        Ok(IntegrityVerdict {
            ok: false,
            content_id: content_id.into(),
            replacement_peer: replacement,
        })
    }
}
