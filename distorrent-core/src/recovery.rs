// Recuperação de mensagens antigas (DI 7.8): liga blocos ausentes às cópias
// verificadas. O plano não baixa nem promete nada: só declara quem pode servir
// e por quê. Conteúdo sem fonte online continua indisponível.

use crate::storage::replica::ReplicaRow;
use crate::storage::Store;
use crate::Result;

/// Faixa inclusiva de blocos ausentes, para pedir em lote.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RecoveryRange {
    pub start: u32,
    pub end: u32,
}

/// Fonte candidata: réplica verificada (hash do arquivo já conferiu) ou o dono
/// do anúncio, que ainda não provou o conteúdo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RecoveryHolder {
    pub peer_fp: String,
    pub verified: bool,
    pub verified_at: i64,
}

/// Resultado observado do planejamento. `available` só é verdadeiro quando
/// existe pelo menos uma fonte online para os blocos que faltam.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RecoveryPlan {
    pub file_id: String,
    pub name: String,
    pub size: i64,
    pub chunks: i64,
    pub hash: String,
    pub owner_fp: String,
    pub missing_count: usize,
    pub missing_ranges: Vec<RecoveryRange>,
    pub next_cursor: Option<u32>,
    pub holders: Vec<RecoveryHolder>,
    pub known_verified: usize,
    pub checked_peers: usize,
    pub complete: bool,
    pub available: bool,
    pub reason: Option<String>,
}

pub const RECOVERY_MAX_BLOCKS_PER_PLAN: usize = 4096;
pub const RECOVERY_MAX_BLOCKS_PER_REQUEST: usize = 256;

/// Colapsa índices soltos em faixas e ignora o que está fora do arquivo.
pub fn recovery_ranges(missing: &[u32], chunks: i64) -> Vec<RecoveryRange> {
    let mut indices: Vec<u32> = missing
        .iter()
        .copied()
        .filter(|i| chunks > 0 && (*i as i64) < chunks)
        .collect();
    indices.sort_unstable();
    indices.dedup();
    let mut ranges: Vec<RecoveryRange> = Vec::new();
    for i in indices {
        match ranges.last_mut() {
            Some(r) if r.end.checked_add(1) == Some(i) => r.end = i,
            _ => ranges.push(RecoveryRange { start: i, end: i }),
        }
    }
    ranges
}

impl Store {
    /// Réplicas com hash de arquivo já conferido. Anúncio não entra aqui:
    /// disponibilidade declarada pelo remetente não é prova.
    pub fn recovery_verified_holders(&self, content_id: &str) -> Result<Vec<ReplicaRow>> {
        Ok(self
            .replicas_of(content_id)?
            .into_iter()
            .filter(|r| r.available && r.verified_at > 0)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faixas_colapsam_consecutivos_e_ignoram_fora_da_faixa() {
        let ranges = recovery_ranges(&[0, 1, 2, 5, 7, 8, 99], 9);
        assert_eq!(
            ranges,
            vec![
                RecoveryRange { start: 0, end: 2 },
                RecoveryRange { start: 5, end: 5 },
                RecoveryRange { start: 7, end: 8 },
            ]
        );
    }

    #[test]
    fn faixas_vazias_quando_o_arquivo_nao_tem_bloco_ausente() {
        assert!(recovery_ranges(&[], 4).is_empty());
        assert!(recovery_ranges(&[4], 4).is_empty());
        assert!(recovery_ranges(&[0], 0).is_empty());
    }

    #[test]
    fn faixas_deduplicam_indices_repetidos() {
        let ranges = recovery_ranges(&[3, 3, 4, 4], 10);
        assert_eq!(ranges, vec![RecoveryRange { start: 3, end: 4 }]);
    }
}
