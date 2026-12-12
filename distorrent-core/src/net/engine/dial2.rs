// Manutenção de uma conexão de par (retry/backoff).

use super::*;

/// Teto de tentativas por janela (self-healing, DI 9.4): martelar um par
/// morto para sempre não é recuperação, é flooding. Estourou o teto, espera
/// a janela deslizar e volta — sem ciclo infinito de reconexão.
pub(super) const SELFHEAL_MAX_ATTEMPTS: u32 = 30;
pub(super) const SELFHEAL_WINDOW_MS: i64 = 10 * 60 * 1000;

pub(super) struct AttemptWindow {
    stamps: VecDeque<i64>,
    max: u32,
    window_ms: i64,
}

impl AttemptWindow {
    pub(super) fn new(max: u32, window_ms: i64) -> Self {
        Self {
            stamps: VecDeque::new(),
            max,
            window_ms,
        }
    }

    fn poda(&mut self, now_ms: i64) {
        while let Some(&t) = self.stamps.front() {
            if now_ms.saturating_sub(t) < self.window_ms {
                break;
            }
            self.stamps.pop_front();
        }
    }

    /// Falha registrada conta como tentativa.
    pub(super) fn record(&mut self, now_ms: i64) {
        self.poda(now_ms);
        self.stamps.push_back(now_ms);
        if self.stamps.len() > self.max as usize * 2 {
            self.stamps.clear();
        }
    }

    pub(super) fn allowed(&mut self, now_ms: i64) -> bool {
        self.poda(now_ms);
        (self.stamps.len() as u32) < self.max
    }

    /// Quanto falta para a janela liberar; nada a esperar devolve zero.
    pub(super) fn wait_ms(&self, now_ms: i64) -> i64 {
        let Some(oldest) = self.stamps.front().copied() else {
            return 0;
        };
        oldest + self.window_ms - now_ms
    }

    /// Sucesso limpa o orçamento: peer vivo não deve herdar punição.
    pub(super) fn clear(&mut self) {
        self.stamps.clear();
    }
}

/// Backoff com teto e jitter: evita que todo par reconecte em sincronia.
pub(super) fn backoff_with_jitter(base: Duration, cap: Duration) -> Duration {
    let capped = base.min(cap);
    let half = (capped / 2).max(Duration::from_millis(1));
    use rand::Rng;
    capped + Duration::from_millis(rand::thread_rng().gen_range(0..half.as_millis() as u64))
}

/// Espera honesta com orçamento esgotado: entre 15 s e 90 s por ciclo.
pub(super) fn budget_wait(wait_ms: i64) -> Duration {
    Duration::from_millis(wait_ms.clamp(15_000, 90_000) as u64)
}

pub(super) async fn connect_and_maintain(
    engine: Arc<NetworkEngine>,
    target: ConnTarget,
    expected_fp: Option<String>,
) {
    let mut backoff = Duration::from_secs(1);
    let mut budget = AttemptWindow::new(SELFHEAL_MAX_ATTEMPTS, SELFHEAL_WINDOW_MS);
    let cancel = engine.cancel_tx.subscribe();
    loop {
        if cancelled(&cancel) {
            return;
        }
        let now_ms = crate::identity::now_ms();
        if !budget.allowed(now_ms) {
            // Estado honesto: orçamento esgotado não é "conectando", é espera.
            if let Some(fp) = &expected_fp {
                engine.diag_update(fp, |d| {
                    d.last_direct_err = Some(format!(
                        "orçamento de {} tentativas/10 min esgotado — aguardando janela",
                        SELFHEAL_MAX_ATTEMPTS
                    ));
                });
            }
            let wait = budget_wait(budget.wait_ms(now_ms));
            debug!(target = ?target, wait_ms = wait.as_millis() as u64, "self-healing: orçamento de dial esgotado — esperando");
            sleep(wait).await;
            continue;
        }
        let dial_slot = match engine.netlimiter.try_dial_slot() {
            Some(g) => g,
            None => {
                sleep(Duration::from_millis(400)).await;
                continue;
            }
        };
        if let Some(fp) = &expected_fp {
            set_link_state(&engine, fp, PeerLinkState::Connecting);
        }

        let attempt = async {
            let privacy_mode = engine
                .store
                .kv_get("privacy.mode")
                .unwrap_or_else(|| "encrypted".to_string());
            let use_tor = privacy_mode == "full";
            let use_proxy = privacy_mode == "proxy" || use_tor;
            let socks_target = match &target {
                ConnTarget::Addr(sa) => SocksTarget::Addr(*sa),
                ConnTarget::Host(h, p) => SocksTarget::Host(h.clone(), *p),
            };
            let stream: TcpStream = if use_proxy {
                let proxy_addr = if use_tor {
                    std::env::var("DISTORRENT_TOR_ADDR")
                        .unwrap_or_else(|_| "127.0.0.1:9050".to_string())
                } else {
                    std::env::var("DISTORRENT_PROXY_ADDR")
                        .unwrap_or_else(|_| "127.0.0.1:1080".to_string())
                };
                match timeout(CONNECT_TIMEOUT, socks5_connect(&proxy_addr, &socks_target)).await {
                    Ok(Ok(s)) => s,
                    Ok(Err(e)) => {
                        debug!(
                            proxy = %proxy_addr,
                            "proxy falhou ({e}) — SEM fallback direto (modo anônimo fail-closed)"
                        );
                        return Err(e);
                    }
                    Err(_) => {
                        return Err(DistorrentError::Protocol("proxy connect timeout".into()))
                    }
                }
            } else {
                match &target {
                    ConnTarget::Addr(sa) => timeout(CONNECT_TIMEOUT, TcpStream::connect(*sa))
                        .await
                        .map_err(|_| DistorrentError::Protocol("connect timeout".into()))??,
                    ConnTarget::Host(h, p) => resolve_and_connect(h, *p).await?,
                }
            };
            let hs = crate::net::transport::handshake_with_fp(
                stream,
                engine.keypair.clone(),
                &engine.nickname,
                engine.listen_port(),
                true,
                Some(engine.identity.fingerprint.clone()),
            )
            .await?;
            if let Some(want) = &expected_fp {
                if &hs.peer_fp != want {
                    return Err(DistorrentError::Protocol(format!(
                        "peer apresentou {} mas esperávamos {want}",
                        hs.peer_fp
                    )));
                }
            }
            Ok::<_, DistorrentError>(hs)
        };

        match attempt.await {
            Ok(hs) => {
                backoff = Duration::from_secs(1);
                let fp = hs.peer_fp.clone();
                engine.diag_record_direct_ok(&fp);
                {
                    let mut m = engine
                        .tor_timeouts
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    m.remove(&fp);
                }
                let registered = session::register_and_run(
                    engine.clone(),
                    hs.session,
                    &fp,
                    &hs.peer_pubkey_hex,
                    &hs.peer_nickname,
                    true,
                    false,
                    hs.peer_proto_v,
                    hs.transcript_hash.clone(),
                )
                .await;
                if !registered {
                    sleep(Duration::from_secs(3)).await;
                    continue;
                }
                budget.clear();
                set_link_state(&engine, &fp, PeerLinkState::Reconnecting);
            }
            Err(e) => {
                debug!(target = ?target, "conexão falhou: {e}");
                budget.record(crate::identity::now_ms());
                if let Some(fp) = &expected_fp {
                    engine.diag_record_direct_err(
                        fp,
                        &match &e {
                            DistorrentError::Protocol(p) => p.clone(),
                            other => other.to_string(),
                        },
                    );
                }
                if let Some(fp) = &expected_fp {
                    engine.note_dial_failure(fp);
                    // Sem isto o peer ficava "CONECTANDO" para sempre no painel:
                    // o link era criado em Connecting e nenhum caminho de erro
                    // mudava o estado. Reconnecting diz a verdade e o backoff
                    // abaixo continua tentando.
                    set_link_state(&engine, fp, PeerLinkState::Reconnecting);
                }
                if let Some(fp) = &expected_fp {
                    let mode = engine
                        .store
                        .kv_get("privacy.mode")
                        .unwrap_or_else(|| "encrypted".to_string());
                    let err_s = match &e {
                        DistorrentError::Protocol(p) => p.clone(),
                        other => other.to_string(),
                    };
                    if mode == "full" && err_s.contains("timeout") {
                        let n = {
                            let mut m = engine
                                .tor_timeouts
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            if m.len() > 4096 {
                                m.clear();
                            }
                            let c = m.get(fp).copied().unwrap_or(0) + 1;
                            m.insert(fp.clone(), c);
                            c
                        };
                        if n >= 3 {
                            {
                                let mut m = engine
                                    .tor_timeouts
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                m.remove(fp);
                            }
                            debug!(fp, "tor: 3 timeouts seguidos — caindo para o túnel virtual");
                            engine.diag_record_direct_err(
                                fp,
                                "tor: 3 timeouts — tentando túnel virtual",
                            );
                            engine.tunnel_request(fp);
                        }
                    }
                }
            }
        }
        drop(dial_slot);
        sleep(backoff_with_jitter(backoff, RECONNECT_BACKOFF_MAX)).await;
        backoff = (backoff * 2).min(RECONNECT_BACKOFF_MAX);
    }
}

#[cfg(test)]
mod selfheal_tests {
    use super::{
        backoff_with_jitter, budget_wait, AttemptWindow, SELFHEAL_MAX_ATTEMPTS, SELFHEAL_WINDOW_MS,
    };

    #[test]
    fn teto_de_tentativas_bloqueia_e_janela_libera_de_novo() {
        let mut w = AttemptWindow::new(3, 10_000);
        assert!(w.allowed(0));
        for t in [1_000, 2_000, 3_000] {
            w.record(t);
        }
        assert!(!w.allowed(4_000));
        // Janela desliza: a primeira tentativa sai da conta.
        assert!(w.allowed(11_001));
        w.record(11_001);
        assert!(!w.allowed(11_500));
    }

    #[test]
    fn constante_de_fabrica_respeita_teto_por_janela() {
        let mut w = AttemptWindow::new(SELFHEAL_MAX_ATTEMPTS, SELFHEAL_WINDOW_MS);
        let base = crate::identity::now_ms();
        for i in 0..SELFHEAL_MAX_ATTEMPTS {
            assert!(w.allowed(base + i as i64 * 1000));
            w.record(base + i as i64 * 1000);
        }
        assert!(!w.allowed(base + SELFHEAL_MAX_ATTEMPTS as i64 * 1000));
    }

    #[test]
    fn sucesso_limpa_o_orcamento() {
        let mut w = AttemptWindow::new(2, 10_000);
        w.record(0);
        w.record(100);
        assert!(!w.allowed(200));
        w.clear();
        assert!(w.allowed(200));
        assert_eq!(w.wait_ms(200), 0);
    }

    #[test]
    fn espera_do_orcamento_fica_no_clamp() {
        assert_eq!(budget_wait(0), std::time::Duration::from_millis(15_000));
        assert_eq!(
            budget_wait(500_000),
            std::time::Duration::from_millis(90_000)
        );
        assert_eq!(
            budget_wait(40_000),
            std::time::Duration::from_millis(40_000)
        );
    }

    #[test]
    fn backoff_tem_teto_e_nunca_encolhe_abaixo_da_base() {
        let cap = std::time::Duration::from_secs(15);
        let d = backoff_with_jitter(std::time::Duration::from_secs(3600), cap);
        assert!(d >= cap && d <= cap * 3 / 2);
        let pequeno = backoff_with_jitter(std::time::Duration::from_secs(1), cap);
        assert!(pequeno >= std::time::Duration::from_secs(1));
    }
}
