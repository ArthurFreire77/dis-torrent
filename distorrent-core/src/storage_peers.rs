// Metodos de Store: peers/files.
// Irmão de storage.rs; o impl e o mesmo tipo (Store), entao o campo conn
// continua acessivel via self.locked().

use super::*;
use rusqlite::params;

impl Store {
    /// Grava/atualiza um peer. Uma vez que um fingerprint esteja ligado a uma
    /// pubkey, outra chave para o mesmo fp é RECUSADA: aceitar a troca deixaria
    /// alguém assumir um fingerprint já conhecido (colisão entre o esquema
    /// atual e o legado de fingerprint).
    pub fn upsert_peer(&self, p: &PeerRecord) -> Result<()> {
        let existing: Option<String> = self
            .locked()
            .query_row(
                "SELECT pubkey_hex FROM peers WHERE fp=?1",
                params![p.fp],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(bound) = existing {
            if !bound.is_empty()
                && !p.pubkey_hex.is_empty()
                && !bound.eq_ignore_ascii_case(&p.pubkey_hex)
            {
                return Err(DistorrentError::Protocol(format!(
                    "pubkey diferente para o fingerprint {} — recusado",
                    p.fp
                )));
            }
        }
        self.locked().execute(
            "INSERT INTO peers(fp,pubkey_hex,nickname,addr,last_seen,origin)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(fp) DO UPDATE SET
               pubkey_hex=CASE WHEN peers.pubkey_hex='' THEN excluded.pubkey_hex ELSE peers.pubkey_hex END,
               nickname=CASE WHEN excluded.nickname='' THEN peers.nickname ELSE excluded.nickname END,
               addr=COALESCE(excluded.addr, peers.addr),
               last_seen=excluded.last_seen,
               origin=excluded.origin",
            params![p.fp, p.pubkey_hex, p.nickname, p.addr, p.last_seen, p.origin],
        )?;
        Ok(())
    }

    pub fn list_peers(&self) -> Result<Vec<PeerRecord>> {
        let conn = self.locked();
        let mut st = conn
            .prepare("SELECT fp,pubkey_hex,nickname,addr,last_seen,origin FROM peers ORDER BY last_seen DESC")?;
        let rows = st
            .query_map([], |r| {
                Ok(PeerRecord {
                    fp: r.get(0)?,
                    pubkey_hex: r.get(1)?,
                    nickname: r.get(2)?,
                    addr: r.get(3)?,
                    last_seen: r.get(4)?,
                    origin: r.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_peer(&self, fp: &str) -> Result<Option<PeerRecord>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT fp,pubkey_hex,nickname,addr,last_seen,origin FROM peers WHERE fp=?1",
        )?;
        st.query_row(params![fp], |r| {
            Ok(PeerRecord {
                fp: r.get(0)?,
                pubkey_hex: r.get(1)?,
                nickname: r.get(2)?,
                addr: r.get(3)?,
                last_seen: r.get(4)?,
                origin: r.get(5)?,
            })
        })
        .optional()
        .map_err(Into::into)
    }

    pub fn set_peer_addr(&self, fp: &str, addr: &str) -> Result<()> {
        self.locked()
            .execute("UPDATE peers SET addr=?2 WHERE fp=?1", params![fp, addr])?;
        Ok(())
    }

    pub fn file_report(
        &self,
        id: &str,
        reporter_fp: &str,
        target_fp: &str,
        community_id: &str,
        reason: &str,
    ) -> Result<()> {
        let clean = crate::names::sanitize_text(reason, 280);
        self.locked().execute(
            "INSERT INTO reports(id,reporter_fp,target_fp,community_id,reason,status,created_at) VALUES(?1,?2,?3,?4,?5,'open',?6)",
            params![id, reporter_fp, target_fp, community_id, clean, crate::identity::now_ms()],
        )?;
        Ok(())
    }

    /// Anúncio de arquivo (local ou recebido). O `created_at` só é renovado
    /// quando o `file_id` pertence ao mesmo dono; outro peer não sequestra a
    /// linha nem o nome. Devolve `true` se o anúncio é do dono e foi aceito.
    ///
    /// Storage Guard: anúncio remoto NOVO (file_id inexistente) que estourar a
    /// quota por dono ou a global é recusado — primeiro o IMR tenta liberar
    /// espaço com evicção segura; sem candidato, a aceitação é interrompida e
    /// a falta de espaço é reportada (Parte 7.7). Renovação do mesmo file_id
    /// não cria bytes novos e não passa pela quota. O arquivo do próprio
    /// usuário nunca é recusado nem podado.
    pub fn announce_file(
        &self,
        file_id: &str,
        name: &str,
        size: i64,
        chunks: i64,
        hash: &str,
        owner_fp: &str,
        local_fp: &str,
    ) -> Result<bool> {
        self.announce_file_in_community(file_id, name, size, chunks, hash, owner_fp, local_fp, "")
    }

    /// Anúncio com servidor de origem (DI 7.2). O `community_id` só é aceito
    /// se o servidor for conhecido localmente; um peer não inventa um id para
    /// escapar da quota global nem para criar linhas de catálogo sem contexto.
    #[allow(clippy::too_many_arguments)]
    pub fn announce_file_in_community(
        &self,
        file_id: &str,
        name: &str,
        size: i64,
        chunks: i64,
        hash: &str,
        owner_fp: &str,
        local_fp: &str,
        community_id: &str,
    ) -> Result<bool> {
        let community = community_id.trim();
        if community.len() > 128 || community.chars().any(|c| c.is_control()) {
            return Err(DistorrentError::Protocol(
                "anúncio com servidor inválido".into(),
            ));
        }
        if !community.is_empty() && self.get_community(community)?.is_none() {
            return Err(DistorrentError::Protocol(
                "anúncio para servidor desconhecido".into(),
            ));
        }
        if owner_fp != local_fp {
            let novo: bool = self
                .locked()
                .query_row(
                    "SELECT COUNT(*) FROM files WHERE file_id=?1",
                    params![file_id],
                    |r| r.get::<_, i64>(0),
                )
                .map(|n| n == 0)
                .unwrap_or(true);
            if novo && !self.guard_admit_remote(owner_fp, local_fp, size, community) {
                let _ = self.imr_evict_for_space(
                    local_fp,
                    size.max(0),
                    crate::identity::now_ms(),
                    &Default::default(),
                );
                if !self.guard_admit_remote(owner_fp, local_fp, size, community) {
                    return Ok(false);
                }
            }
        }
        let changed = self.locked().execute(
            "INSERT INTO files(file_id,name,size,chunks,hash,owner_fp,created_at,community_id)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(file_id) DO UPDATE SET created_at=excluded.created_at
             WHERE files.owner_fp=excluded.owner_fp",
            params![
                file_id,
                name,
                size,
                chunks,
                hash,
                owner_fp,
                crate::identity::now_ms(),
                community
            ],
        )?;
        if changed > 0 && owner_fp != local_fp {
            // Podar a cada anúncio fazia uma varredura por evento; só passa do
            // teto quando realmente precisa.
            let over = self
                .count_files_owned_by(owner_fp)
                .map(|n| n > Self::MAX_REMOTE_FILES_PER_PEER)
                .unwrap_or(false);
            if over {
                let _ = self.prune_owner_files(owner_fp, local_fp);
            }
        }
        Ok(changed > 0)
    }

    /// Mantém no máximo `MAX_REMOTE_FILES_PER_PEER` linhas e
    /// `MAX_REMOTE_BYTES_PER_PEER` bytes por dono remoto, derrubando as mais
    /// antigas. Arquivos do próprio usuário nunca entram.
    pub fn prune_owner_files(&self, owner_fp: &str, local_fp: &str) -> Result<usize> {
        if owner_fp == local_fp {
            return Ok(0);
        }
        let mut conn = self.locked();
        let tx = conn.transaction()?;
        let mut removed = tx.execute(
            "DELETE FROM files WHERE owner_fp=?1 AND file_id IN (
               SELECT file_id FROM files WHERE owner_fp=?1
               ORDER BY created_at DESC, rowid DESC LIMIT -1 OFFSET ?2
             )",
            params![owner_fp, Self::MAX_REMOTE_FILES_PER_PEER],
        )?;
        removed += tx.execute(
            "DELETE FROM files WHERE owner_fp=?1 AND file_id IN (
               SELECT file_id FROM (
                 SELECT file_id,
                        SUM(MAX(size,0)) OVER (
                          ORDER BY created_at DESC, rowid DESC
                        ) AS total
                 FROM files WHERE owner_fp=?1
               ) WHERE total > ?2
             )",
            params![owner_fp, Self::MAX_REMOTE_BYTES_PER_PEER],
        )?;
        tx.commit()?;
        Ok(removed)
    }

    /// Poda periódica do catálogo remoto: expira anúncios sem renovação,
    /// aplica teto por dono e teto global de linhas e bytes, e limpa
    /// chunk-hashes órfãos. Nunca toca nas linhas de `local_fp`.
    pub fn prune_remote_files(
        &self,
        local_fp: &str,
        per_owner_cap: i64,
        global_cap: i64,
        per_owner_bytes_cap: i64,
        global_bytes_cap: i64,
        stale_before_ms: i64,
    ) -> Result<usize> {
        let mut conn = self.locked();
        let tx = conn.transaction()?;
        let mut removed = tx.execute(
            "DELETE FROM files WHERE owner_fp<>?1 AND created_at<?2",
            params![local_fp, stale_before_ms],
        )?;
        removed += tx.execute(
            "DELETE FROM files WHERE owner_fp<>?1 AND file_id IN (
               SELECT file_id FROM (
                 SELECT file_id,
                        ROW_NUMBER() OVER (
                          PARTITION BY owner_fp ORDER BY created_at DESC, rowid DESC
                        ) AS rn
                 FROM files WHERE owner_fp<>?1
               ) WHERE rn > ?2
             )",
            params![local_fp, per_owner_cap.max(1)],
        )?;
        removed += tx.execute(
            "DELETE FROM files WHERE owner_fp<>?1 AND file_id IN (
               SELECT file_id FROM (
                 SELECT file_id,
                        SUM(MAX(size,0)) OVER (
                          PARTITION BY owner_fp ORDER BY created_at DESC, rowid DESC
                        ) AS total
                 FROM files WHERE owner_fp<>?1
               ) WHERE total > ?2
             )",
            params![local_fp, per_owner_bytes_cap.max(1)],
        )?;
        removed += tx.execute(
            "DELETE FROM files WHERE owner_fp<>?1 AND file_id IN (
               SELECT file_id FROM files WHERE owner_fp<>?1
               ORDER BY created_at DESC, rowid DESC LIMIT -1 OFFSET ?2
             )",
            params![local_fp, global_cap.max(1)],
        )?;
        removed += tx.execute(
            "DELETE FROM files WHERE owner_fp<>?1 AND file_id IN (
               SELECT file_id FROM (
                 SELECT file_id,
                        SUM(MAX(size,0)) OVER (
                          ORDER BY created_at DESC, rowid DESC
                        ) AS total
                 FROM files WHERE owner_fp<>?1
               ) WHERE total > ?2
             )",
            params![local_fp, global_bytes_cap.max(1)],
        )?;
        // O Rust não lê mais esses hashes; restam apenas resíduos de versões
        // antigas para file_ids que já saíram do catálogo.
        tx.execute(
            "DELETE FROM kv WHERE key GLOB 'file:chunk_hashes:*'
             AND substr(key,19) NOT IN (SELECT file_id FROM files)",
            [],
        )?;
        tx.commit()?;
        Ok(removed)
    }

    #[allow(clippy::type_complexity)]
    pub fn get_file(&self, file_id: &str) -> Result<Option<(String, i64, i64, String, String)>> {
        let conn = self.locked();
        conn.query_row(
            "SELECT name,size,chunks,hash,owner_fp FROM files WHERE file_id=?1",
            params![file_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Lote de arquivos próprios elegíveis para anúncio, do mais antigo para o
    /// mais novo. `seeded_before_ms` corta quem foi anunciado recentemente;
    /// `i64::MAX` inclui todos. O `LIMIT` evita carregar a biblioteca inteira.
    #[allow(clippy::type_complexity)]
    pub fn my_seed_files_batch(
        &self,
        owner_fp: &str,
        limit: i64,
        seeded_before_ms: i64,
    ) -> Result<Vec<(String, String, i64, i64, String, i64, String)>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT file_id,name,size,chunks,hash,seeded_at,community_id FROM files
             WHERE owner_fp=?1 AND (seeded_at=0 OR seeded_at<=?2)
             ORDER BY seeded_at ASC, rowid ASC LIMIT ?3",
        )?;
        let rows = st
            .query_map(params![owner_fp, seeded_before_ms, limit.max(0)], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn touch_file_seeded(&self, file_id: &str, owner_fp: &str, at_ms: i64) -> Result<()> {
        self.locked().execute(
            "UPDATE files SET seeded_at=?3 WHERE file_id=?1 AND owner_fp=?2",
            params![file_id, owner_fp, at_ms],
        )?;
        Ok(())
    }

    pub fn count_files_owned_by(&self, owner_fp: &str) -> Result<i64> {
        self.locked()
            .query_row(
                "SELECT COUNT(*) FROM files WHERE owner_fp=?1",
                params![owner_fp],
                |r| r.get(0),
            )
            .map_err(Into::into)
    }
}
