// Storage Guard (Parte 7.1/7.2/7.7): contribuição configurável, quotas,
// visão de capacidade e IMR (evicção segura de anúncios remotos).
// Irmão de storage.rs; o impl é o mesmo tipo (Store), então o campo conn
// continua acessível via self.locked().

use super::*;
use rusqlite::params;

/// Contribuição declarada pelo usuário. É ORÇAMENTO (teto de aceitação de
/// réplicas), não alocação real de disco.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StorageContribution {
    /// Configuração presente no KV? Sem ela vale o padrão de 1 GiB.
    pub configured: bool,
    pub bytes: i64,
    pub gb: f64,
    pub min_bytes: i64,
    pub max_bytes: i64,
}

/// Visão consolidada do Storage Guard.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StorageGuardView {
    pub contribution_bytes: i64,
    pub contribution_configured: bool,
    pub per_owner_cap_bytes: i64,
    pub per_server_cap_bytes: i64,
    pub reserved_bytes: i64,
    /// Soma dos anúncios remotos aceitos (catálogo, não bytes em disco).
    pub remote_used_bytes: i64,
    /// Soma dos arquivos do próprio usuário no catálogo.
    pub own_used_bytes: i64,
    /// Livre para réplicas remotas dentro do orçamento.
    pub free_bytes: i64,
    /// Taxa de uso do orçamento (0.0–1.0+); sem orçamento configurado, é -1.
    pub utilization: f64,
    pub per_owner: Vec<OwnerUsage>,
    /// Alocação declarada por servidor.
    pub server_allocations: Vec<(String, i64)>,
    /// Uso remoto medido por servidor, a partir de `files.community_id`.
    pub server_usage: Vec<ServerUsage>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OwnerUsage {
    pub owner_fp: String,
    pub bytes: i64,
    pub files: i64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ServerUsage {
    pub community_id: String,
    pub bytes: i64,
    pub files: i64,
    /// Teto declarado, quando houver. `None` = só a quota global se aplica.
    pub cap_bytes: Option<i64>,
}

/// Configuração da pontuação de evicção do IMR. Tudo configurável porque a
/// tabela da Parte 7.7 é ilustrativa, não regra fixa.
#[derive(Debug, Clone, PartialEq)]
pub struct ImrConfig {
    /// Idade a partir da qual o candidato atinge o peso máximo de idade.
    pub max_age_ms: i64,
    pub weight_age: f64,
    pub weight_replicas: f64,
    pub weight_availability: f64,
    /// Réplicas VERIFICADAS mínimas para a cópia não ser a última conhecida.
    pub min_verified_replicas: i64,
}

impl Default for ImrConfig {
    fn default() -> Self {
        Self {
            max_age_ms: 30 * 24 * 60 * 60 * 1000,
            weight_age: 0.5,
            weight_replicas: 0.3,
            weight_availability: 0.2,
            min_verified_replicas: 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ImrCandidate {
    pub file_id: String,
    pub owner_fp: String,
    pub size: i64,
    pub age_ms: i64,
    pub verified_replicas: i64,
    pub availability: f64,
    /// Maior = evicta primeiro. Protegidos não aparecem na lista.
    pub score: f64,
}

fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// Pontuação de evicção do IMR: idade (velha evicta antes), réplicas
/// verificadas (muitas cópias válidas evictam antes) e disponibilidade
/// observada (réplicas online evictam antes). Nunca é chamada para conteúdo
/// protegido — o filtro de cópias acontece antes da pontuação.
pub fn imr_score(age_ms: i64, verified_replicas: i64, availability: f64, cfg: &ImrConfig) -> f64 {
    let age_ratio = if cfg.max_age_ms <= 0 {
        1.0
    } else {
        clamp01(age_ms as f64 / cfg.max_age_ms as f64)
    };
    let replica_ratio = clamp01(verified_replicas.max(0) as f64 / 10.0);
    let availability = clamp01(availability);
    cfg.weight_age * age_ratio
        + cfg.weight_replicas * replica_ratio
        + cfg.weight_availability * availability
}

impl Store {
    // -------------------- contribuição (Parte 7.1) --------------------

    pub fn storage_contribution(&self) -> StorageContribution {
        match self.kv_get(Store::KV_STORAGE_CONTRIBUTION) {
            Some(raw) => match raw.trim().parse::<i64>() {
                Ok(bytes) if Self::contribution_valid(bytes) => StorageContribution {
                    configured: true,
                    bytes,
                    gb: bytes as f64 / (1 << 30) as f64,
                    min_bytes: Self::CONTRIBUTION_MIN_BYTES,
                    max_bytes: Self::CONTRIBUTION_MAX_BYTES,
                },
                // Valor corrompido no KV não vira quota: volta ao padrão de 1 GiB.
                _ => Self::contribution_default(),
            },
            None => Self::contribution_default(),
        }
    }

    /// Sem escolha explícita a contribuição é 1 GiB; nunca fica "não configurada".
    fn contribution_default() -> StorageContribution {
        StorageContribution {
            configured: true,
            bytes: Self::CONTRIBUTION_MIN_BYTES,
            gb: 1.0,
            min_bytes: Self::CONTRIBUTION_MIN_BYTES,
            max_bytes: Self::CONTRIBUTION_MAX_BYTES,
        }
    }

    fn contribution_valid(bytes: i64) -> bool {
        (Self::CONTRIBUTION_MIN_BYTES..=Self::CONTRIBUTION_MAX_BYTES).contains(&bytes)
    }

    /// Define a contribuição em bytes. Rejeita fora da faixa 1–10 GB.
    pub fn storage_contribution_set_bytes(&self, bytes: i64) -> Result<i64> {
        if !Self::contribution_valid(bytes) {
            return Err(DistorrentError::Protocol(format!(
                "contribuição fora da faixa: {} bytes (permitido {}–{})",
                bytes,
                Self::CONTRIBUTION_MIN_BYTES,
                Self::CONTRIBUTION_MAX_BYTES
            )));
        }
        self.kv_set(Store::KV_STORAGE_CONTRIBUTION, &bytes.to_string())?;
        Ok(bytes)
    }

    /// Define em GB. NaN, infinito e valor fora de 1.0–10.0 são recusados.
    pub fn storage_contribution_set_gb(&self, gb: f64) -> Result<i64> {
        if !gb.is_finite() {
            return Err(DistorrentError::Protocol(
                "contribuição inválida: valor não é um número finito".into(),
            ));
        }
        if !(1.0..=10.0).contains(&gb) {
            return Err(DistorrentError::Protocol(format!(
                "contribuição fora da faixa: {gb} GB (permitido 1–10 GB)"
            )));
        }
        let bytes = (gb * (1 << 30) as f64).round() as i64;
        self.storage_contribution_set_bytes(bytes)
    }

    /// Define a partir de texto (número em GB, com ou sem sufixo "GB").
    /// Texto inválido é recusado com erro explícito.
    pub fn storage_contribution_set_text(&self, text: &str) -> Result<i64> {
        let clean = text
            .trim()
            .trim_end_matches(|c: char| c == 'G' || c == 'B' || c == 'b' || c == 'g' || c == ' ')
            .trim();
        let gb: f64 = clean
            .parse()
            .map_err(|_| DistorrentError::Protocol(format!("contribuição inválida: {text:?}")))?;
        self.storage_contribution_set_gb(gb)
    }

    // -------------------- quotas do Storage Guard --------------------

    /// Teto global de réplicas remotas: a contribuição efetiva (1 GiB por
    /// padrão quando o usuário nunca escolheu).
    pub fn storage_quota_global_bytes(&self) -> i64 {
        self.storage_contribution().bytes
    }

    /// Teto por dono remoto: configurável no KV, padrão legado.
    pub fn storage_quota_owner_bytes(&self) -> i64 {
        self.kv_get(Store::KV_GUARD_OWNER_BYTES)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|b| *b > 0)
            .unwrap_or(Self::MAX_REMOTE_BYTES_PER_PEER)
    }

    pub fn storage_guard_owner_quota_set(&self, bytes: i64) -> Result<i64> {
        if bytes <= 0 || bytes > Self::CONTRIBUTION_MAX_BYTES {
            return Err(DistorrentError::Protocol(format!(
                "quota por dono inválida: {bytes}"
            )));
        }
        self.kv_set(Store::KV_GUARD_OWNER_BYTES, &bytes.to_string())?;
        Ok(bytes)
    }

    pub fn storage_guard_reserved_bytes(&self) -> i64 {
        self.kv_get(Store::KV_GUARD_RESERVED_BYTES)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|b| *b >= 0)
            .unwrap_or(0)
    }

    pub fn storage_guard_reserved_set(&self, bytes: i64) -> Result<i64> {
        if bytes < 0 || bytes > Self::CONTRIBUTION_MAX_BYTES {
            return Err(DistorrentError::Protocol(format!(
                "reserva inválida: {bytes}"
            )));
        }
        self.kv_set(Store::KV_GUARD_RESERVED_BYTES, &bytes.to_string())?;
        Ok(bytes)
    }

    /// O anúncio remoto cabe na quota por dono e na global? O arquivo do
    /// próprio usuário nunca passa por aqui (nunca é recusado nem podado).
    /// As quotas são lidas ANTES do lock: kv_get travaria o Mutex de novo.
    pub(crate) fn guard_admit_remote(
        &self,
        owner_fp: &str,
        local_fp: &str,
        size: i64,
        community_id: &str,
    ) -> bool {
        let size = size.max(0);
        let owner_cap = self.storage_quota_owner_bytes();
        let global_cap = self.storage_quota_global_bytes();
        let community = community_id.trim();
        let server_cap = if community.is_empty() {
            None
        } else {
            self.server_allocations()
                .ok()
                .and_then(|a| a.into_iter().find(|(id, _)| id == community))
                .map(|(_, bytes)| bytes)
        };
        let conn = self.locked();
        let owner_used: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(MAX(size,0)),0) FROM files WHERE owner_fp=?1",
                params![owner_fp],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let global_used: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(MAX(size,0)),0) FROM files WHERE owner_fp<>?1",
                params![local_fp],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let server_used: i64 = if server_cap.is_some() {
            conn.query_row(
                "SELECT COALESCE(SUM(MAX(size,0)),0) FROM files
                  WHERE community_id=?1 AND owner_fp<>?2",
                params![community, local_fp],
                |r| r.get(0),
            )
            .unwrap_or(0)
        } else {
            0
        };
        drop(conn);
        owner_used + size <= owner_cap
            && global_used + size <= global_cap
            && server_cap
                .map(|cap| server_used + size <= cap)
                .unwrap_or(true)
    }

    pub fn storage_guard_view(&self, local_fp: &str) -> Result<StorageGuardView> {
        let conn = self.locked();
        let own_used: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(MAX(size,0)),0) FROM files WHERE owner_fp=?1",
                params![local_fp],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut per_owner = conn
            .prepare(
                "SELECT owner_fp, COALESCE(SUM(MAX(size,0)),0), COUNT(*)
                 FROM files GROUP BY owner_fp ORDER BY 2 DESC LIMIT 200",
            )?
            .query_map([], |r| {
                Ok(OwnerUsage {
                    owner_fp: r.get(0)?,
                    bytes: r.get(1)?,
                    files: r.get(2)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        per_owner.retain(|u| !u.owner_fp.is_empty() && u.owner_fp != local_fp);
        let usage_rows = conn
            .prepare(
                "SELECT community_id, COALESCE(SUM(MAX(size,0)),0), COUNT(*)
                   FROM files
                  WHERE owner_fp<>?1 AND community_id<>''
                  GROUP BY community_id ORDER BY 2 DESC LIMIT 256",
            )?
            .query_map(params![local_fp], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(conn);
        let allocations = self.server_allocations()?;
        let server_usage = usage_rows
            .into_iter()
            .map(|(community_id, bytes, files)| ServerUsage {
                cap_bytes: allocations
                    .iter()
                    .find(|(id, _)| id == &community_id)
                    .map(|(_, b)| *b),
                community_id,
                bytes,
                files,
            })
            .collect();
        let remote_only: i64 = per_owner.iter().map(|u| u.bytes).sum();
        let contribution = self.storage_contribution();
        let cap = if contribution.configured {
            contribution.bytes
        } else {
            Self::MAX_REMOTE_BYTES_GLOBAL
        };
        let reserved = self.storage_guard_reserved_bytes();
        let free = (cap - reserved - remote_only).max(0);
        let utilization = if contribution.configured {
            if cap > 0 {
                (remote_only as f64 / cap.max(1) as f64).min(f64::MAX)
            } else {
                1.0
            }
        } else {
            -1.0
        };
        Ok(StorageGuardView {
            contribution_bytes: if contribution.configured {
                contribution.bytes
            } else {
                0
            },
            contribution_configured: contribution.configured,
            per_owner_cap_bytes: self.storage_quota_owner_bytes(),
            per_server_cap_bytes: self.server_allocation_default_per_server(),
            reserved_bytes: reserved,
            remote_used_bytes: remote_only,
            own_used_bytes: own_used,
            free_bytes: free,
            utilization,
            per_owner,
            server_allocations: allocations,
            server_usage,
        })
    }

    // -------------------- alocação por servidor (Parte 7.1) --------------------

    /// Alocação por servidor é um teto real: anúncios remotos com
    /// `community_id` são medidos em `files` e recusados ao ultrapassar.
    pub fn server_allocation_set(&self, community_id: &str, bytes: i64) -> Result<i64> {
        let id = community_id.trim();
        if id.is_empty() || id.len() > 128 {
            return Err(DistorrentError::Protocol(
                "alocação por servidor: id de comunidade inválido".into(),
            ));
        }
        if bytes < 0 || bytes > Self::CONTRIBUTION_MAX_BYTES {
            return Err(DistorrentError::Protocol(format!(
                "alocação por servidor inválida: {bytes}"
            )));
        }
        let contribution = self.storage_contribution();
        let budget = if contribution.configured {
            contribution.bytes
        } else {
            Self::CONTRIBUTION_MAX_BYTES
        };
        let others: i64 = self
            .server_allocations()?
            .into_iter()
            .filter(|(cid, _)| cid != id)
            .map(|(_, b)| b)
            .sum();
        if others + bytes > budget {
            return Err(DistorrentError::Protocol(format!(
                "alocação por servidor excede o orçamento: {} + {} > {}",
                others, bytes, budget
            )));
        }
        self.kv_set(
            &format!("{}{}", Store::KV_GUARD_SERVER_ALLOC_PREFIX, id),
            &bytes.to_string(),
        )?;
        Ok(bytes)
    }

    pub fn server_allocations(&self) -> Result<Vec<(String, i64)>> {
        let mut out = Vec::new();
        for (key, value) in self.kv_list_prefix(Store::KV_GUARD_SERVER_ALLOC_PREFIX)? {
            let cid = key
                .strip_prefix(Store::KV_GUARD_SERVER_ALLOC_PREFIX)
                .unwrap_or("")
                .to_string();
            if let Ok(bytes) = value.trim().parse::<i64>() {
                out.push((cid, bytes));
            }
        }
        out.sort();
        Ok(out)
    }

    /// Divisão ilustrativa da Parte 7.1: contribuição dividida igualmente
    /// entre N servidores. Retorna erro se não há contribuição configurada —
    /// não inventa orçamento.
    pub fn server_allocation_divide(&self, servers: i64) -> Result<Vec<(String, i64)>> {
        if servers <= 0 || servers > 256 {
            return Err(DistorrentError::Protocol(format!(
                "divisão inválida de servidores: {servers}"
            )));
        }
        let contribution = self.storage_contribution();
        if !contribution.configured {
            return Err(DistorrentError::Protocol(
                "configure a contribuição (1–10 GB) antes de dividir por servidor".into(),
            ));
        }
        let per = contribution.bytes / servers;
        Ok((0..servers).map(|i| (format!("server-{i}"), per)).collect())
    }

    fn server_allocation_default_per_server(&self) -> i64 {
        let allocations = self.server_allocations().unwrap_or_default();
        if allocations.is_empty() {
            return 0;
        }
        allocations.iter().map(|(_, b)| *b).min().unwrap_or(0)
    }

    // -------------------- IMR (Parte 7.7) --------------------

    /// Candidatos à evicção no catálogo remoto, do maior para o menor score.
    /// REGRA DA ÚLTIMA CÓPIA: só entra quem tem ≥ `min_verified_replicas`
    /// réplicas VERIFICADAS registradas — sem registro, o conteúdo pode ser
    /// a única cópia conhecida e fica protegido (fail-safe).
    pub fn imr_candidates(
        &self,
        local_fp: &str,
        now_ms: i64,
        cfg: &ImrConfig,
    ) -> Result<Vec<ImrCandidate>> {
        let conn = self.locked();
        let mut st = conn.prepare(
            "SELECT f.file_id, f.owner_fp, MAX(f.size,0), f.created_at,
                    (SELECT COUNT(*) FROM file_replicas r
                      WHERE r.content_id = f.file_id AND r.available = 1)
               FROM files f
              WHERE f.owner_fp <> ?1
              ORDER BY f.created_at ASC, f.rowid ASC",
        )?;
        let rows = st
            .query_map(params![local_fp], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(st);
        drop(conn);
        let mut out = Vec::new();
        for (file_id, owner_fp, size, created_at, available) in rows {
            let total = self.replica_verified_count(&file_id)?;
            if total < cfg.min_verified_replicas.max(1) {
                continue;
            }
            let availability = if total > 0 {
                clamp01(available as f64 / total as f64)
            } else {
                0.0
            };
            let age_ms = (now_ms - created_at).max(0);
            out.push(ImrCandidate {
                file_id,
                owner_fp,
                size,
                age_ms,
                verified_replicas: total,
                availability,
                score: imr_score(age_ms, total, availability, cfg),
            });
        }
        out.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(out)
    }

    /// Evicta candidatos seguros até liberar `needed_bytes`. Devolve os ids
    /// removidos. Nunca toca no catálogo do usuário local e nunca remove a
    /// última cópia conhecida (o filtro acontece em `imr_candidates`).
    pub fn imr_evict_for_space(
        &self,
        local_fp: &str,
        needed_bytes: i64,
        now_ms: i64,
        cfg: &ImrConfig,
    ) -> Result<Vec<String>> {
        let mut freed = 0i64;
        let mut evicted = Vec::new();
        if needed_bytes <= 0 {
            return Ok(evicted);
        }
        for cand in self.imr_candidates(local_fp, now_ms, cfg)? {
            if freed >= needed_bytes {
                break;
            }
            let removed = self.locked().execute(
                "DELETE FROM files WHERE file_id=?1 AND owner_fp<>?2",
                params![cand.file_id, local_fp],
            )?;
            if removed > 0 {
                freed += cand.size.max(0);
                evicted.push(cand.file_id);
            }
        }
        Ok(evicted)
    }

    /// Passo de manutenção: se o catálogo remoto passou do orçamento
    /// configurado, evicta apenas candidatos seguros. Sem contribuição
    /// configurada, não faz nada (os tetos legados seguem no prune).
    pub fn imr_prune_over_budget(
        &self,
        local_fp: &str,
        now_ms: i64,
        cfg: &ImrConfig,
    ) -> Result<usize> {
        let contribution = self.storage_contribution();
        if !contribution.configured {
            return Ok(0);
        }
        let conn = self.locked();
        let used: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(MAX(size,0)),0) FROM files WHERE owner_fp<>?1",
                params![local_fp],
                |r| r.get(0),
            )
            .unwrap_or(0);
        drop(conn);
        let over = used - contribution.bytes;
        if over <= 0 {
            return Ok(0);
        }
        Ok(self.imr_evict_for_space(local_fp, over, now_ms, cfg)?.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contribuicao_padrao_comeca_em_1_gib_e_customizada_sobrevive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("contrib.db");
        {
            let store = Store::open(&path).unwrap();
            let padrao = store.storage_contribution();
            assert!(padrao.configured, "nunca fica sem contribuição");
            assert_eq!(padrao.bytes, Store::CONTRIBUTION_MIN_BYTES);
            assert_eq!(padrao.gb, 1.0);
            assert_eq!(
                store.storage_quota_global_bytes(),
                Store::CONTRIBUTION_MIN_BYTES
            );
            store.storage_contribution_set_gb(5.0).unwrap();
        }
        let store = Store::open(&path).unwrap();
        let custom = store.storage_contribution();
        assert_eq!(
            custom.bytes,
            5 << 30,
            "customização existente não é sobrescrita"
        );
        assert_eq!(custom.gb, 5.0);
    }
}
