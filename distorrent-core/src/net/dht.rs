use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, info};

use crate::net::engine::NetworkEngine;
use crate::Result;

pub async fn spawn_pex(engine: Arc<NetworkEngine>) {
    // PEX troca contatos sociais entre amigos: a frequência segue o Adaptive
    // Resource Manager (DI 12) e some quando o fundo está pausado.
    const PEX_BASE_SECS: u64 = 20;
    let cancel = engine.cancel_subscribe();
    let mut first = true;
    loop {
        if engine.is_cancelled(&cancel) {
            return;
        }
        let policy = engine.resource_policy();
        if !first {
            let mult = policy.sync_interval_multiplier.max(1.0) as f64;
            tokio::time::sleep(Duration::from_secs_f64(PEX_BASE_SECS as f64 * mult)).await;
            if engine.is_cancelled(&cancel) {
                return;
            }
        }
        first = false;
        if !policy.discovery_enabled || policy.background_paused {
            continue;
        }
        let mode = engine.privacy_mode();
        if matches!(mode.as_str(), "proxy" | "full") {
            continue;
        }
        let known = engine.pex_peers(10);
        if known.is_empty() {
            continue;
        }
        let online = engine.online_friend_fps();
        if online.is_empty() {
            continue;
        }
        debug!(peers=%known.len(), online=%online.len(), "PEX: compartilhando {} peers com {} online", known.len(), online.len());
        for fp in online {
            let peers_clone = known.clone();
            let frame = crate::protocol::SecureFrame::PeerExchange { peers: peers_clone };
            engine.send_to_peer(fp, frame);
        }
    }
}

pub fn identity_infohash(fp: &str) -> mainline::Id {
    let h = blake3::hash(format!("distorrent-dht-v1:{fp}").as_bytes());
    let bytes: [u8; 20] = h.as_bytes()[..20].try_into().expect("blake3 gera 32B");
    mainline::Id::from_bytes(bytes).expect("Id aceita 20B")
}

/// De onde veio a decisão de ligar/desligar a DHT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DhtSource {
    /// Variáveis DISTORRENT_DHT / DISTORRENT_NO_DHT.
    Env,
    /// Preferência persistida do usuário (KV `dht.enabled`).
    Preference,
    /// Nem env nem preferência: padrão do core (desligada; o app liga por
    /// padrão via `apply_default_dht_env`, o que aqui aparece como Env).
    Default,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct DhtState {
    pub enabled: bool,
    pub source: DhtSource,
}

fn env_truthy(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn env_falsy(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "no" | "off"
    )
}

/// Precedência: DISTORRENT_NO_DHT > DISTORRENT_DHT > preferência > padrão.
pub fn dht_state_from(
    pref: Option<bool>,
    dht_env: Option<&str>,
    no_dht_env: Option<&str>,
) -> DhtState {
    if let Some(v) = no_dht_env {
        if env_truthy(v) {
            return DhtState {
                enabled: false,
                source: DhtSource::Env,
            };
        }
    }
    if let Some(v) = dht_env {
        if env_truthy(v) {
            return DhtState {
                enabled: true,
                source: DhtSource::Env,
            };
        }
        if env_falsy(v) {
            return DhtState {
                enabled: false,
                source: DhtSource::Env,
            };
        }
    }
    if let Some(p) = pref {
        return DhtState {
            enabled: p,
            source: DhtSource::Preference,
        };
    }
    DhtState {
        enabled: false,
        source: DhtSource::Default,
    }
}

pub const DHT_PREF_KEY: &str = "dht.enabled";

impl NetworkEngine {
    /// Estado efetivo da DHT com a origem da decisão, sem inventar valor.
    pub fn dht_state(&self) -> DhtState {
        let pref = self.store.kv_get(DHT_PREF_KEY).map(|v| v.trim() == "1");
        dht_state_from(
            pref,
            std::env::var("DISTORRENT_DHT").ok().as_deref(),
            std::env::var("DISTORRENT_NO_DHT").ok().as_deref(),
        )
    }

    /// Preferência persistida do usuário; não mexe na raiz de confiança.
    pub fn dht_set_preference(&self, enabled: bool) -> Result<()> {
        self.store
            .kv_set(DHT_PREF_KEY, if enabled { "1" } else { "0" })?;
        info!(enabled, "DHT: preferência do usuário persistida");
        Ok(())
    }
}

pub fn bit_dht_enabled() -> bool {
    if matches!(
        std::env::var("DISTORRENT_NO_DHT")
            .ok()
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref(),
        Some("1" | "true" | "yes" | "on")
    ) {
        return false;
    }
    matches!(
        std::env::var("DISTORRENT_DHT")
            .ok()
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

/// O app liga o DHT por padrão, mas nunca sobrescreve a escolha explícita.
pub fn should_apply_default_dht(
    dht: Option<&std::ffi::OsStr>,
    no_dht: Option<&std::ffi::OsStr>,
) -> bool {
    dht.is_none() && no_dht.is_none()
}

pub fn apply_default_dht_env() {
    if should_apply_default_dht(
        std::env::var_os("DISTORRENT_DHT").as_deref(),
        std::env::var_os("DISTORRENT_NO_DHT").as_deref(),
    ) {
        std::env::set_var("DISTORRENT_DHT", "1");
    }
}

pub async fn spawn_bit_dht(engine: Arc<NetworkEngine>) {
    let state = engine.dht_state();
    if !state.enabled {
        debug!(
            "DHT BitTorrent: desligada (origem: {:?}; DISTORRENT_DHT=1 liga, preferência do usuário decide quando sem env)",
            state.source
        );
        return;
    }
    let mut next_announce = 0i64;
    let cancel = engine.cancel_subscribe();
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        if engine.is_cancelled(&cancel) {
            return;
        }
        let mode = engine.privacy_mode();
        if matches!(mode.as_str(), "proxy" | "full") {
            engine.shutdown_bit_dht();
            engine.diag_record_net(|d| {
                d.dht_ok = Some(false);
                d.dht_ms = crate::identity::now_ms();
            });
            continue;
        }
        // Sobrecarga observada: anúncio e lookup são fundo, podem esperar.
        if engine.resource_policy().background_paused {
            continue;
        }
        if engine.ensure_bit_dht().is_err() {
            engine.diag_record_net(|d| {
                d.dht_ok = Some(false);
                d.dht_ms = crate::identity::now_ms();
            });
            continue;
        }
        engine.diag_record_net(|d| {
            if d.dht_ok.is_none() {
                d.dht_ok = Some(true);
                d.dht_ms = crate::identity::now_ms();
            }
        });

        let now = crate::identity::now_ms();
        if now >= next_announce {
            next_announce = now + 60_000;
            if let Some(port) = engine.dht_announce_port() {
                let eng = engine.clone();
                let own = identity_infohash(&engine.identity().fingerprint);
                let r = tokio::task::spawn_blocking(move || eng.bit_dht_announce(own, port)).await;
                if let Ok(Ok(())) = r {
                    engine.diag_record_net(|d| {
                        d.dht_ok = Some(true);
                        d.dht_ms = crate::identity::now_ms();
                    });
                }
            } else {
                debug!("DHT: sem endpoint externo confirmado — pulo o announce (lookup segue)");
            }
        }

        let mut targets = engine.dht_queue_pop(16);
        if targets.is_empty() {
            targets = engine.friends_without_session(8);
        }
        for fp in targets {
            if !engine.dht_lookup_due(&fp, 20_000) {
                continue;
            }
            let eng = engine.clone();
            let fp = fp.clone();
            tokio::task::spawn_blocking(move || eng.bit_dht_lookup_and_dial(fp));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{dht_state_from, should_apply_default_dht, DhtSource, DhtState};
    use std::ffi::OsStr;

    #[test]
    fn default_dht_respeita_escolha_explicita() {
        assert!(should_apply_default_dht(None, None));
        assert!(!should_apply_default_dht(Some(OsStr::new("0")), None));
        assert!(!should_apply_default_dht(Some(OsStr::new("1")), None));
        assert!(!should_apply_default_dht(None, Some(OsStr::new("1"))));
        assert!(!should_apply_default_dht(
            Some(OsStr::new("1")),
            Some(OsStr::new("0"))
        ));
    }

    fn st(enabled: bool, source: DhtSource) -> DhtState {
        DhtState { enabled, source }
    }

    #[test]
    fn sem_env_e_sem_preferencia_fica_no_padrao_desligado() {
        assert_eq!(
            dht_state_from(None, None, None),
            st(false, DhtSource::Default)
        );
        // Env vazia não é escolha: continua no padrão.
        assert_eq!(
            dht_state_from(None, Some(""), Some("")),
            st(false, DhtSource::Default)
        );
    }

    #[test]
    fn env_vence_preferencia() {
        assert_eq!(
            dht_state_from(Some(false), Some("1"), None),
            st(true, DhtSource::Env)
        );
        assert_eq!(
            dht_state_from(Some(true), None, Some("1")),
            st(false, DhtSource::Env)
        );
        // Env "0" explícito também é escolha do env.
        assert_eq!(
            dht_state_from(Some(true), Some("0"), None),
            st(false, DhtSource::Env)
        );
    }

    #[test]
    fn no_dht_prevalece_sobre_dht() {
        assert_eq!(
            dht_state_from(Some(true), Some("1"), Some("1")),
            st(false, DhtSource::Env)
        );
    }

    #[test]
    fn preferencia_vence_o_padrao() {
        assert_eq!(
            dht_state_from(Some(true), None, None),
            st(true, DhtSource::Preference)
        );
        assert_eq!(
            dht_state_from(Some(false), None, None),
            st(false, DhtSource::Preference)
        );
        // Env presente mas sem valor booleano não anula a preferência.
        assert_eq!(
            dht_state_from(Some(false), Some("x"), Some("y")),
            st(false, DhtSource::Preference)
        );
    }
}
