// Adaptive Resource Manager (DI 12): orçamento de recursos do dispositivo.
// Só sensores observados entram aqui: campo `None` é sensor indisponível e
// NÃO vira zero — zero de CPU/bateria faria o app reduzir tarefas com base
// em leitura que nunca existiu. Não há leitura real de CPU/RAM/bateria no
// core hoje: quem tiver sensor observa via `resource_observe`.

use super::*;

/// Leitura observada de recursos. `None` = sensor indisponível.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize)]
pub struct ResourceSample {
    /// 0.0..100.0.
    pub cpu_pct: Option<f32>,
    /// 0.0..100.0.
    pub ram_pct: Option<f32>,
    /// 0.0..100.0.
    pub battery_pct: Option<f32>,
    pub battery_charging: Option<bool>,
    /// Rede observada. Sem medição hoje.
    pub net_kbps: Option<u64>,
    pub online: Option<bool>,
    /// Operações simultâneas observadas (links em aberto, dials).
    pub concurrent_ops: Option<u32>,
    /// Espaço livre/total do volume de dados. `None` = sem leitura.
    pub storage_free_bytes: Option<u64>,
    pub storage_total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadLevel {
    Normal,
    Elevated,
    Saturated,
}

/// Limites manuais do usuário. `None` = sem teto manual.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize)]
pub struct ResourceLimits {
    pub max_concurrent_ops: Option<u32>,
    pub pause_background: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct ResourceStatus {
    pub sample: Option<ResourceSample>,
    pub limits: ResourceLimits,
    pub policy: ResourcePolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct ResourcePolicy {
    pub load: LoadLevel,
    /// Multiplicador do intervalo entre sincronizações (>= 1.0).
    pub sync_interval_multiplier: f32,
    pub max_transfers: u32,
    pub discovery_enabled: bool,
    pub background_paused: bool,
}

pub const DEFAULT_MAX_TRANSFERS: u32 = 4;

fn policy_for(level: LoadLevel) -> ResourcePolicy {
    match level {
        LoadLevel::Normal => ResourcePolicy {
            load: level,
            sync_interval_multiplier: 1.0,
            max_transfers: DEFAULT_MAX_TRANSFERS,
            discovery_enabled: true,
            background_paused: false,
        },
        LoadLevel::Elevated => ResourcePolicy {
            load: level,
            sync_interval_multiplier: 2.0,
            max_transfers: 2,
            discovery_enabled: true,
            background_paused: false,
        },
        LoadLevel::Saturated => ResourcePolicy {
            load: level,
            sync_interval_multiplier: 4.0,
            max_transfers: 1,
            discovery_enabled: false,
            background_paused: true,
        },
    }
}

/// Nível de carga a partir do que FOI observado. Sensor ausente não pune.
fn level_of(s: &ResourceSample, limits: &ResourceLimits) -> LoadLevel {
    let mut level = LoadLevel::Normal;
    let raise = |cur: &mut LoadLevel, next: LoadLevel| {
        if next > *cur {
            *cur = next;
        }
    };
    if let Some(cpu) = s.cpu_pct {
        if cpu >= 90.0 {
            raise(&mut level, LoadLevel::Saturated);
        } else if cpu >= 70.0 {
            raise(&mut level, LoadLevel::Elevated);
        }
    }
    if let Some(ram) = s.ram_pct {
        if ram >= 92.0 {
            raise(&mut level, LoadLevel::Saturated);
        } else if ram >= 80.0 {
            raise(&mut level, LoadLevel::Elevated);
        }
    }
    // Bateria só pesa quando há leitura E ela não está carregando: sem saber
    // se está na tomada, poupar bateria seria decisão sem dado.
    if s.battery_charging == Some(false) {
        if let Some(bat) = s.battery_pct {
            if bat <= 15.0 {
                raise(&mut level, LoadLevel::Saturated);
            } else if bat <= 30.0 {
                raise(&mut level, LoadLevel::Elevated);
            }
        }
    }
    if let Some(ops) = s.concurrent_ops {
        if let Some(max_ops) = limits.max_concurrent_ops {
            if ops >= max_ops {
                raise(&mut level, LoadLevel::Saturated);
            }
        }
    }
    // Disco quase cheio é pressão real: replicação/verificação param antes de
    // encher o volume. Só decide quando há livre E total observados.
    if let (Some(free), Some(total)) = (s.storage_free_bytes, s.storage_total_bytes) {
        if total > 0 {
            let free_pct = free as f32 * 100.0 / total as f32;
            if free < 256 * 1024 * 1024 || free_pct < 2.0 {
                raise(&mut level, LoadLevel::Saturated);
            } else if free < 1024 * 1024 * 1024 || free_pct < 5.0 {
                raise(&mut level, LoadLevel::Elevated);
            }
        }
    }
    if s.online == Some(false) {
        raise(&mut level, LoadLevel::Elevated);
    }
    level
}

#[derive(Debug, Clone, Default)]
pub struct ResourceManager {
    limits: ResourceLimits,
    last: Option<ResourceSample>,
}

impl ResourceManager {
    /// Observa uma leitura real e devolve a política vigente.
    pub fn observe(&mut self, sample: ResourceSample) -> ResourcePolicy {
        self.last = Some(sample);
        self.policy()
    }

    pub fn set_limits(&mut self, limits: ResourceLimits) -> ResourcePolicy {
        self.limits = limits;
        self.policy()
    }

    pub fn policy(&self) -> ResourcePolicy {
        // Sem leitura alguma, a política é a de descanso: nada de reduzir
        // tarefas com base em silêncio de sensor.
        let Some(sample) = self.last else {
            return Self::with_manual(policy_for(LoadLevel::Normal), &self.limits);
        };
        let level = level_of(&sample, &self.limits);
        Self::with_manual(policy_for(level), &self.limits)
    }

    pub fn status(&self) -> ResourceStatus {
        ResourceStatus {
            sample: self.last,
            limits: self.limits,
            policy: self.policy(),
        }
    }

    fn with_manual(mut policy: ResourcePolicy, limits: &ResourceLimits) -> ResourcePolicy {
        if let Some(max_ops) = limits.max_concurrent_ops {
            policy.max_transfers = policy.max_transfers.min(max_ops);
        }
        if limits.pause_background == Some(true) {
            policy.background_paused = true;
            policy.discovery_enabled = false;
        }
        policy
    }
}

impl NetworkEngine {
    /// Alimenta o gerenciador com leitura observada (sensor real do app).
    pub fn resource_observe(&self, sample: ResourceSample) -> ResourcePolicy {
        self.resources
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .observe(sample)
    }

    /// Teto manual do usuário sobre os recursos.
    pub fn resource_set_limits(&self, limits: ResourceLimits) -> ResourcePolicy {
        self.resources
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_limits(limits)
    }

    /// Política vigente; sem sensor ativo, devolve política normal honesta.
    pub fn resource_policy(&self) -> ResourcePolicy {
        self.resources
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .policy()
    }

    /// Última leitura observada, limites manuais e política vigente.
    pub fn resource_status(&self) -> ResourceStatus {
        self.resources
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status()
    }
}
