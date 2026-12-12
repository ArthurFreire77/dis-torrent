// Metodos de NetworkEngine: files.
// Arquivo irmao de engine.rs; o impl e o mesmo tipo, entao campos privados
// continuam acessiveis. Declarado por #[path] para herdar o mesmo modulo.

use super::*;

impl NetworkEngine {
    /// Enfileira o frame para todos os peers. Só considera entregue se o canal
    /// do motor aceitou o envio: com a fila fechada o anúncio precisa ser
    /// repetido no próximo ciclo.
    fn queue_announce(&self, peers: &[String], frame: &SecureFrame) -> bool {
        let mut enfileirado = false;
        for fp in peers {
            if self
                .cmd_tx
                .send(EngineCmd::SendToPeer(fp.clone(), frame.clone()))
                .is_ok()
            {
                enfileirado = true;
            } else {
                break;
            }
        }
        enfileirado
    }

    pub fn file_announce(
        &self,
        file_id: &str,
        name: &str,
        size: u64,
        chunks: u32,
        hash: &str,
    ) -> Result<()> {
        self.file_announce_scoped(file_id, name, size, chunks, hash, None, "")
    }

    pub fn file_announce_with_chunks(
        &self,
        file_id: &str,
        name: &str,
        size: u64,
        chunks: u32,
        hash: &str,
        chunk_hashes: Vec<String>,
    ) -> Result<()> {
        self.file_announce_scoped(file_id, name, size, chunks, hash, Some(chunk_hashes), "")
    }

    /// Anúncio dentro de um servidor, para o Storage Guard medir a quota por
    /// servidor (DI 7.2). Fora de servidor, `community_id` fica vazio.
    pub fn file_announce_in_community(
        &self,
        file_id: &str,
        name: &str,
        size: u64,
        chunks: u32,
        hash: &str,
        community_id: &str,
    ) -> Result<()> {
        self.file_announce_scoped(file_id, name, size, chunks, hash, None, community_id)
    }

    pub fn file_announce_in_community_with_chunks(
        &self,
        file_id: &str,
        name: &str,
        size: u64,
        chunks: u32,
        hash: &str,
        chunk_hashes: Vec<String>,
        community_id: &str,
    ) -> Result<()> {
        self.file_announce_scoped(
            file_id,
            name,
            size,
            chunks,
            hash,
            Some(chunk_hashes),
            community_id,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn file_announce_scoped(
        &self,
        file_id: &str,
        name: &str,
        size: u64,
        chunks: u32,
        hash: &str,
        chunk_hashes: Option<Vec<String>>,
        community_id: &str,
    ) -> Result<()> {
        self.store.announce_file_in_community(
            file_id,
            name,
            size as i64,
            chunks as i64,
            hash,
            &self.identity.fingerprint,
            &self.identity.fingerprint,
            community_id,
        )?;
        let frame = SecureFrame::FileAnnounce {
            file_id: file_id.into(),
            name: name.into(),
            size,
            chunks,
            hash: hash.into(),
            chunk_hashes,
            community_id: community_id.trim().into(),
        };
        if self.queue_announce(&self.online_peer_fps(), &frame) {
            let _ = self.store.touch_file_seeded(
                file_id,
                &self.identity.fingerprint,
                crate::identity::now_ms(),
            );
        }
        Ok(())
    }

    /// Poda o catálogo remoto. Roda no tick periódico mesmo sem arquivos
    /// próprios: o lixo cresce por anúncios de terceiros.
    pub fn prune_storage_guard(&self) {
        let me = self.identity.fingerprint.as_str();
        let cutoff = crate::identity::now_ms() - Store::REMOTE_FILE_TTL_MS;
        match self.store.prune_remote_files(
            me,
            Store::MAX_REMOTE_FILES_PER_PEER,
            Store::MAX_REMOTE_FILES_GLOBAL,
            Store::MAX_REMOTE_BYTES_PER_PEER,
            Store::MAX_REMOTE_BYTES_GLOBAL,
            cutoff,
        ) {
            Ok(n) if n > 0 => debug!(removed = n, "storage guard podou anúncios remotos"),
            Ok(_) => {}
            Err(e) => debug!(error = %e, "storage guard: poda falhou"),
        }
        // IMR: só com contribuição configurada; evicta apenas candidatos com
        // réplicas verificadas suficientes (nunca a última cópia).
        match self
            .store
            .imr_prune_over_budget(me, crate::identity::now_ms(), &Default::default())
        {
            Ok(n) if n > 0 => debug!(evicted = n, "imr: evictou anúncios com réplicas sobrando"),
            Ok(_) => {}
            Err(e) => debug!(error = %e, "imr: evicção falhou"),
        }
    }

    pub fn reannounce_files(&self) {
        self.prune_storage_guard();
        self.netlimiter.prune_refilled();
        let me = self.identity.fingerprint.clone();
        let now = crate::identity::now_ms();
        let Ok(arquivos) = self.store.my_seed_files_batch(
            &me,
            REANNOUNCE_BATCH as i64,
            now - REANNOUNCE_MIN_AGE_MS,
        ) else {
            return;
        };
        if arquivos.is_empty() {
            return;
        }
        let online = self.online_peer_fps();
        if online.is_empty() {
            return;
        }
        for (file_id, name, size, chunks, hash, _, community_id) in arquivos {
            let frame = SecureFrame::FileAnnounce {
                file_id: file_id.clone(),
                name,
                size: size.max(0) as u64,
                chunks: chunks.max(0) as u32,
                hash,
                chunk_hashes: None,
                community_id,
            };
            if self.queue_announce(&online, &frame) {
                let _ = self.store.touch_file_seeded(&file_id, &me, now);
            }
        }
    }

    pub fn flush_files_to(&self, peer_fp: &str) {
        let me = self.identity.fingerprint.clone();
        let now = crate::identity::now_ms();
        let Ok(arquivos) =
            self.store
                .my_seed_files_batch(&me, FLUSH_BATCH as i64, now - REANNOUNCE_MIN_AGE_MS)
        else {
            return;
        };
        for (file_id, name, size, chunks, hash, _, community_id) in arquivos {
            let frame = SecureFrame::FileAnnounce {
                file_id: file_id.clone(),
                name,
                size: size.max(0) as u64,
                chunks: chunks.max(0) as u32,
                hash,
                chunk_hashes: None,
                community_id,
            };
            if self
                .cmd_tx
                .send(EngineCmd::SendToPeer(peer_fp.to_string(), frame))
                .is_err()
            {
                break;
            }
            let _ = self.store.touch_file_seeded(&file_id, &me, now);
        }
    }

    pub fn file_request_chunk(&self, file_id: &str, index: u32, holder_fp: &str) -> Result<()> {
        if self.link_tx(holder_fp).is_some() {
            self.cmd_tx
                .send(EngineCmd::SendToPeer(
                    holder_fp.into(),
                    SecureFrame::FileChunkRequest {
                        file_id: file_id.into(),
                        index,
                    },
                ))
                .ok();
            Ok(())
        } else {
            Err(DistorrentError::PeerNotConnected(holder_fp.into()))
        }
    }

    pub fn file_send_chunk(
        &self,
        target_fp: &str,
        file_id: &str,
        index: u32,
        data_b64: &str,
    ) -> Result<()> {
        if data_b64.len() > MAX_CHUNK_BYTES * 4 / 3 + 8 {
            return Err(DistorrentError::Protocol(
                "file_send_chunk: bloco acima do tamanho máximo".into(),
            ));
        }
        if self.link_tx(target_fp).is_some() {
            self.cmd_tx
                .send(EngineCmd::SendToPeer(
                    target_fp.into(),
                    SecureFrame::FileChunkData {
                        file_id: file_id.into(),
                        index,
                        data_b64: data_b64.into(),
                    },
                ))
                .ok();
            Ok(())
        } else {
            Err(DistorrentError::PeerNotConnected(target_fp.into()))
        }
    }
}
