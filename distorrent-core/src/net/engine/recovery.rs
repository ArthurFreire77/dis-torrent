// Planejador de recuperação (DI 7.8): cruza os blocos ausentes informados pelo
// chamador com as réplicas verificadas e o dono do anúncio. Só manda pedido a
// quem provou ter o conteúdo ou a quem o anunciou; o resto é indisponível.

use super::*;
use crate::recovery::{
    recovery_ranges, RecoveryHolder, RecoveryPlan, RECOVERY_MAX_BLOCKS_PER_PLAN,
    RECOVERY_MAX_BLOCKS_PER_REQUEST,
};

impl NetworkEngine {
    /// Registra metadados de um arquivo citado numa mensagem antiga sob o autor
    /// autenticado da mensagem. Não anuncia, não baixa e nunca sobrescreve um
    /// arquivo já conhecido; serve só para o plano localizar as fontes.
    pub fn file_recovery_register(
        &self,
        file_id: &str,
        name: &str,
        size: u64,
        chunks: u32,
        hash: &str,
        owner_fp: &str,
    ) -> Result<bool> {
        if file_id.trim().is_empty() || file_id.len() > 128 {
            return Err(DistorrentError::Protocol(
                "file_id inválido no registro de recuperação".into(),
            ));
        }
        let name = name.trim();
        if name.is_empty() || name.len() > 255 || name.contains(['/', '\\']) {
            return Err(DistorrentError::Protocol(
                "nome inválido no registro de recuperação".into(),
            ));
        }
        if hash.trim().is_empty() || hash.len() > 128 {
            return Err(DistorrentError::Protocol(
                "hash inválido no registro de recuperação".into(),
            ));
        }
        if owner_fp.trim().is_empty() || owner_fp.len() > 128 {
            return Err(DistorrentError::Protocol(
                "autor inválido no registro de recuperação".into(),
            ));
        }
        if size > MAX_ANNOUNCED_FILE_BYTES {
            return Err(DistorrentError::Protocol(
                "tamanho acima do teto no registro de recuperação".into(),
            ));
        }
        const CHUNK_BYTES: u64 = 256 * 1024;
        let expected_chunks = std::cmp::max(1, size.div_ceil(CHUNK_BYTES));
        if chunks as u64 != expected_chunks || chunks > 2_200_000 {
            return Err(DistorrentError::Protocol(
                "blocos incompatíveis com o tamanho no registro de recuperação".into(),
            ));
        }
        // Arquivo do próprio usuário não entra na tabela `files`: o anúncio
        // periódico passaria a prometer bytes que este aparelho não tem.
        if owner_fp == self.identity.fingerprint {
            return Ok(false);
        }
        if self.store.get_file(file_id)?.is_some() {
            return Ok(false);
        }
        let accepted = self.store.announce_file(
            file_id,
            name,
            size as i64,
            chunks as i64,
            hash,
            owner_fp,
            &self.identity.fingerprint,
        )?;
        if !accepted {
            return Err(DistorrentError::Protocol(
                "catálogo recusou o registro de recuperação (dono divergente ou quota)".into(),
            ));
        }
        Ok(true)
    }

    /// `missing` vem do bitmap local (spool/memória). Índices fora do arquivo
    /// são descartados pelo agrupamento, nunca viram pedido.
    pub fn file_recovery_plan(&self, file_id: &str, missing: &[u32]) -> Result<RecoveryPlan> {
        if file_id.trim().is_empty() || file_id.len() > 128 {
            return Err(DistorrentError::Protocol(
                "file_id inválido no plano de recuperação".into(),
            ));
        }
        if missing.len() > RECOVERY_MAX_BLOCKS_PER_PLAN {
            return Err(DistorrentError::Protocol(
                "blocos ausentes acima do limite do plano".into(),
            ));
        }
        let (name, size, chunks, hash, owner_fp) = self
            .store
            .get_file(file_id)?
            .ok_or_else(|| DistorrentError::Protocol("arquivo desconhecido no catálogo".into()))?;
        if chunks < 0 {
            return Err(DistorrentError::Protocol(
                "arquivo com contagem de blocos inválida".into(),
            ));
        }
        let ranges = recovery_ranges(missing, chunks);
        let me = self.identity.fingerprint.as_str();
        let online: std::collections::HashSet<String> = self
            .online_peer_fps()
            .into_iter()
            .filter(|fp| fp != me)
            .collect();
        let verified = self.store.recovery_verified_holders(file_id)?;
        let known_verified = verified.len();
        let mut holders: Vec<RecoveryHolder> = verified
            .into_iter()
            .filter(|r| r.peer_fp != me && online.contains(&r.peer_fp))
            .map(|r| RecoveryHolder {
                peer_fp: r.peer_fp,
                verified: true,
                verified_at: r.verified_at,
            })
            .collect();
        if owner_fp != me
            && online.contains(&owner_fp)
            && !holders.iter().any(|h| h.peer_fp == owner_fp)
        {
            holders.push(RecoveryHolder {
                peer_fp: owner_fp.clone(),
                verified: false,
                verified_at: 0,
            });
        }
        let complete = chunks <= 0 || ranges.is_empty();
        let available = !complete && !holders.is_empty();
        let reason = if complete {
            Some("arquivo completo localmente".to_string())
        } else if available {
            None
        } else if known_verified > 0 {
            Some("as réplicas verificadas deste arquivo estão offline".to_string())
        } else {
            Some("nenhum peer online com réplica verificada ou anúncio deste arquivo".to_string())
        };
        Ok(RecoveryPlan {
            file_id: file_id.to_string(),
            name,
            size,
            chunks,
            hash,
            owner_fp,
            missing_count: missing.len(),
            next_cursor: ranges.first().map(|r| r.start),
            missing_ranges: ranges,
            holders,
            known_verified,
            checked_peers: online.len(),
            complete,
            available,
            reason,
        })
    }

    /// Pede blocos específicos a uma fonte já validada pelo plano. Recusa peer
    /// sem réplica verificada (e que não seja o dono), réplica corrompida,
    /// índice fora do arquivo e lote grande demais.
    pub fn file_recovery_request(
        &self,
        file_id: &str,
        holder_fp: &str,
        indices: &[u32],
    ) -> Result<usize> {
        if indices.is_empty() {
            return Ok(0);
        }
        if indices.len() > RECOVERY_MAX_BLOCKS_PER_REQUEST {
            return Err(DistorrentError::Protocol(
                "pedido de recuperação acima do limite por chamada".into(),
            ));
        }
        let (_, _, chunks, _, owner_fp) = self
            .store
            .get_file(file_id)?
            .ok_or_else(|| DistorrentError::Protocol("arquivo desconhecido no catálogo".into()))?;
        if holder_fp.trim().is_empty() || holder_fp == self.identity.fingerprint {
            return Err(DistorrentError::Protocol(
                "fonte de recuperação inválida".into(),
            ));
        }
        if self.link_tx(holder_fp).is_none() {
            return Err(DistorrentError::PeerNotConnected(holder_fp.into()));
        }
        let replica = self
            .store
            .replicas_of(file_id)?
            .into_iter()
            .find(|r| r.peer_fp == holder_fp);
        match replica {
            Some(r) if !r.available => {
                return Err(DistorrentError::Protocol(
                    "réplica marcada como corrompida ou indisponível".into(),
                ));
            }
            Some(_) => {}
            None if holder_fp == owner_fp => {}
            None => {
                return Err(DistorrentError::Protocol(
                    "peer não tem réplica verificada nem é o dono do anúncio".into(),
                ));
            }
        }
        if chunks <= 0 || indices.iter().any(|i| (*i as i64) >= chunks) {
            return Err(DistorrentError::Protocol(
                "pedido de recuperação com bloco fora da faixa".into(),
            ));
        }
        let mut alvos: Vec<u32> = indices.to_vec();
        alvos.sort_unstable();
        alvos.dedup();
        let mut enviados = 0usize;
        for index in alvos {
            self.file_request_chunk(file_id, index, holder_fp)?;
            enviados += 1;
        }
        Ok(enviados)
    }
}
