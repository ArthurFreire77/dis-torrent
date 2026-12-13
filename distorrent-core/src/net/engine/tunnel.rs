// Metodos de NetworkEngine: tunnel.
// Arquivo irmao de engine.rs; o impl e o mesmo tipo, entao campos privados
// continuam acessiveis. Declarado por #[path] para herdar o mesmo modulo.

use super::*;
use crate::net::vtunnel::{
    LinkHealth, LinkLiveness, TUNNEL_KEEPALIVE_DEAD_MS, TUNNEL_KEEPALIVE_MS,
};

impl NetworkEngine {
    /// Saúde real do link, sem consultar presença: só prova de tráfego.
    ///
    /// A janela é proporcional ao keepalive do transporte (relay pinga a cada
    /// 20 s, direto a cada 10 s). Um pong atrasado ou jitter não pode marcar
    /// offline: dois intervalos é suspeita, três é morte.
    pub fn link_liveness(&self, peer_fp: &str) -> LinkLiveness {
        let agora = crate::identity::now_ms();
        let (estado, via_relay, since_ms) = {
            let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
            match links.get(peer_fp) {
                Some(l) => (
                    Some(l.get_state()),
                    l.via_relay,
                    l.since_ms.load(Ordering::Relaxed),
                ),
                None => (None, false, 0),
            }
        };
        let diag = self.peer_diag(peer_fp);
        let last_rx_ms = diag.last_rx_ms;
        let last_pong_ms = diag.last_pong_ms;
        let rtt_ms = self.peer_rtt_ms(peer_fp);
        let health = match estado {
            None => LinkHealth::Dead,
            Some(PeerLinkState::Online) => {
                let passo_ms = if via_relay {
                    RELAY_PING_INTERVAL.as_millis() as i64
                } else {
                    PING_INTERVAL.as_millis() as i64
                };
                let suspeito_apos = passo_ms.saturating_mul(2);
                let morto_apos = passo_ms.saturating_mul(3);
                if last_rx_ms == 0 {
                    // Sessão recém-online: sem frame ainda é "não provado",
                    // não "morto" — a carência cobre o primeiro frame.
                    let carencia_ms = FIRST_FRAME_GRACE.as_millis() as i64;
                    if since_ms > 0 && agora.saturating_sub(since_ms) <= carencia_ms {
                        LinkHealth::Alive
                    } else {
                        LinkHealth::Dead
                    }
                } else if agora.saturating_sub(last_rx_ms) <= suspeito_apos {
                    LinkHealth::Alive
                } else if agora.saturating_sub(last_rx_ms) <= morto_apos {
                    LinkHealth::Suspect
                } else {
                    LinkHealth::Dead
                }
            }
            Some(PeerLinkState::Connecting) | Some(PeerLinkState::Reconnecting) => {
                LinkHealth::Suspect
            }
        };
        // Prova de SAÍDA: rx fresco só garante que o peer fala. Um uplink
        // morto parece saudável por rx, então o Pong é a prova de ida e volta.
        let outbound_proven = match estado {
            Some(PeerLinkState::Online) => {
                if last_pong_ms > 0 {
                    let janela_ms = if via_relay {
                        (RELAY_PING_TIMEOUT + RELAY_PING_INTERVAL).as_millis() as i64
                    } else {
                        (PING_TIMEOUT + PING_INTERVAL).as_millis() as i64
                    };
                    agora.saturating_sub(last_pong_ms) <= janela_ms
                } else {
                    // Sessão recém-aberta: ainda não deu tempo do primeiro Pong.
                    let desde = diag.last_direct_ok_ms.max(diag.last_relay_ok_ms);
                    desde > 0 && agora.saturating_sub(desde) <= FIRST_FRAME_GRACE.as_millis() as i64
                }
            }
            _ => false,
        };
        LinkLiveness {
            health,
            via_relay,
            last_rx_ms,
            last_pong_ms,
            outbound_proven,
            since_ms,
            rtt_ms,
        }
    }

    pub fn link_health(&self, peer_fp: &str) -> LinkHealth {
        self.link_liveness(peer_fp).health
    }

    /// Derruba a sessão de transporte sem mentir estado: marca Reconnecting,
    /// acorda o loop de leitura (que faz a limpeza e emite PeerOffline) e
    /// registra a falha para o backoff/relay fallback. O dial persistente do
    /// peer já existente reconecta; sem ele, o pedido de relay cobre o caso.
    pub fn force_link_reconnect(&self, peer_fp: &str, motivo: &str) {
        if peer_fp.is_empty() || peer_fp == self.identity.fingerprint {
            return;
        }
        let agora = crate::identity::now_ms();
        self.diag_update(peer_fp, |d| {
            d.last_reject = Some(motivo.to_string());
            d.last_reject_ms = agora;
        });
        self.tunnel_drop(peer_fp, motivo);
        let link = {
            let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
            links.get(peer_fp).cloned()
        };
        if let Some(l) = link {
            if l.get_state() == PeerLinkState::Online {
                l.set_state(PeerLinkState::Reconnecting);
            }
            l.drop_notify.notify_one();
        }
        self.note_dial_failure(peer_fp);
        self.emit_state();
        debug!(peer_fp, motivo, "link derrubado: sem prova de vida");
    }

    pub fn send_to_peer(&self, peer_fp: String, frame: SecureFrame) {
        if !matches!(
            frame,
            SecureFrame::TunnelOffer { .. }
                | SecureFrame::TunnelAnswer { .. }
                | SecureFrame::TunnelData { .. }
        ) && self.tunnel_should_carry(&peer_fp)
        {
            if self.tunnel_send_frame(&peer_fp, &frame) {
                return;
            }
        }
        self.cmd_tx.send(EngineCmd::SendToPeer(peer_fp, frame)).ok();
    }

    pub(super) fn tunnel_should_carry(&self, peer_fp: &str) -> bool {
        if !self.tunnel_enabled() || !self.tunnel_established(peer_fp) {
            return false;
        }
        if self.peer_state(peer_fp) != NetworkState::Connected || !self.is_peer_via_relay(peer_fp) {
            return false;
        }
        // Link sem prova viva ou sem prova de SAÍDA não carrega túnel: o
        // caminho normal da sessão (com ack) assume, em vez de selar mensagem
        // num peer que sumiu ou que não nos ouve.
        let saude = self.link_liveness(peer_fp);
        if saude.health.is_dead() || !saude.outbound_proven {
            return false;
        }
        // O túnel pode ser mais velho que a sessão de transporte: se o peer
        // reiniciou, ele perdeu a chave mas este lado continuaria selando
        // frames nele — Ack e mensagem sumiam em silêncio. Sessão mais nova
        // manda; o túnel só volta a valer depois de uma prova nova.
        if let Some(sessao_ms) = self.link_since_ms(peer_fp) {
            let tunnel_ms = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(peer_fp)
                .map(|s| s.created_ms)
                .unwrap_or(0);
            if tunnel_ms > 0 && sessao_ms > tunnel_ms {
                return false;
            }
        }
        let agora = crate::identity::now_ms();
        let map = self
            .tunnel_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match map.get(peer_fp) {
            Some(s) => s.is_proven(
                agora,
                TUNNEL_PROVE_GRACE_MS,
                TUNNEL_PROVE_TTL_MS,
                TUNNEL_PROVE_WINDOW_MS,
            ),
            None => false,
        }
    }

    pub(super) fn link_since_ms(&self, peer_fp: &str) -> Option<i64> {
        self.links
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(peer_fp)
            .map(|l| l.since_ms.load(Ordering::Relaxed))
    }

    pub(super) fn tunnel_created_ms(&self, peer_fp: &str) -> Option<i64> {
        self.tunnel_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(peer_fp)
            .map(|s| s.created_ms)
    }

    pub(super) fn tunnel_has_pending(&self, peer_fp: &str) -> bool {
        self.tunnel_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(peer_fp)
    }

    pub(super) fn tunnel_clear_pending(&self, peer_fp: &str) {
        self.tunnel_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(peer_fp);
    }

    /// Túnel que não serve mais: a sessão de transporte é mais nova (o peer
    /// pode ter reiniciado e perdido a chave) ou ele ficou mudo no envio.
    pub(super) fn tunnel_is_stale(&self, peer_fp: &str) -> bool {
        let tunnel_ms = match self.tunnel_created_ms(peer_fp) {
            Some(v) => v,
            None => return false,
        };
        if self
            .link_since_ms(peer_fp)
            .map(|sessao_ms| sessao_ms > tunnel_ms)
            .unwrap_or(false)
        {
            return true;
        }
        let agora = crate::identity::now_ms();
        let map = self
            .tunnel_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match map.get(peer_fp) {
            Some(s) => s.is_dead(agora, TUNNEL_PROVE_GRACE_MS, TUNNEL_KEEPALIVE_DEAD_MS),
            None => false,
        }
    }

    /// Chamado quando uma sessão de transporte nova sobe. O túnel antigo não
    /// pode continuar valendo às cegas: descarta e pede um novo (oferta
    /// cruzada é resolvida pelo fingerprint menor).
    pub(super) fn tunnel_revalidate(&self, peer_fp: &str) {
        if !self.tunnel_established(peer_fp) || !self.tunnel_is_stale(peer_fp) {
            return;
        }
        self.tunnel_drop(peer_fp, "sessão de transporte mais nova que o túnel");
        self.tunnel_request(peer_fp);
    }

    /// Manutenção periódica: repõe o túnel perdido, prova o que parou de
    /// receber e descarta o obsoleto. Sem isso, o lado que reiniciou nunca
    /// pedia túnel novo e o outro selava mensagens num túnel que ninguém mais
    /// abria.
    pub(super) fn tunnel_maintain(&self, peer_fp: &str) {
        if !self.tunnel_enabled()
            || self.peer_state(peer_fp) != NetworkState::Connected
            || !self.is_peer_via_relay(peer_fp)
        {
            return;
        }
        if !self.tunnel_established(peer_fp) {
            // Oferta cruzada converge: o handler só aceita oferta de peer com
            // fingerprint menor (ou de túnel obsoleto), e a resposta sempre
            // vale. Deixar só um lado pedir travava quando era o outro que
            // tinha perdido a sessão.
            self.tunnel_request(peer_fp);
            return;
        }
        if self.tunnel_is_stale(peer_fp) {
            self.tunnel_drop(peer_fp, "túnel obsoleto (manutenção)");
            self.tunnel_request(peer_fp);
            return;
        }
        // Keepalive próprio, mesmo ocioso: sem uma sonda periódica o rx
        // congela e o outro lado não percebe que este túnel morreu
        // (NAT/CGNAT derruba o caminho em silêncio). A decisão é de prova do
        // TÚNEL; prova de saída fraca é assunto do link/sessão, não daqui.
        let agora = crate::identity::now_ms();
        let (sonda_devida, sem_prova) = {
            let map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match map.get(peer_fp) {
                Some(s) => (
                    s.keepalive_due(agora, TUNNEL_KEEPALIVE_MS),
                    !s.is_proven(
                        agora,
                        TUNNEL_PROVE_GRACE_MS,
                        TUNNEL_PROVE_TTL_MS,
                        TUNNEL_PROVE_WINDOW_MS,
                    ),
                ),
                None => (false, false),
            }
        };
        if sonda_devida || sem_prova {
            let _ = self.tunnel_ping(peer_fp);
        }
    }

    pub(super) fn tunnel_drop(&self, peer_fp: &str, motivo: &str) {
        let tinha = {
            let mut map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            map.remove(peer_fp).is_some()
        };
        if !tinha {
            return;
        }
        {
            let mut meta = self.tunnel_meta.lock().unwrap_or_else(|e| e.into_inner());
            meta.remove(peer_fp);
        }
        {
            let mut pend = self
                .tunnel_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            pend.remove(peer_fp);
        }
        self.diag_update(peer_fp, |d| {
            d.tunnel_up = false;
        });
        debug!(peer_fp, motivo, "tunel: sessão descartada");
    }

    pub fn tunnel_reap_stale(&self) {
        let agora = crate::identity::now_ms();
        let mortos: Vec<String> = {
            let map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            map.iter()
                .filter(|(_, s)| s.is_dead(agora, TUNNEL_PROVE_GRACE_MS, TUNNEL_KEEPALIVE_DEAD_MS))
                .map(|(fp, _)| fp.clone())
                .collect()
        };
        for fp in mortos {
            self.tunnel_drop(&fp, "sem prova de vida (varredura)");
            self.tunnel_request(&fp);
        }
    }

    /// Varredura de vínculo: primeiro o link que não prova vida (inclusive em
    /// chamada, onde antes o reaper era ignorado e o transporte morto ficava
    /// "Conectado"), depois o link online que acumula outbox sem ack.
    pub fn reap_half_open_links(&self) {
        self.reap_dead_links();
        self.reap_stuck_outbox_links();
    }

    fn reap_dead_links(&self) {
        let agora = crate::identity::now_ms();
        let candidatos: Vec<String> = {
            let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
            links
                .iter()
                .filter(|(_, l)| l.get_state() == PeerLinkState::Online)
                .map(|(fp, _)| fp.clone())
                .collect()
        };
        for fp in candidatos {
            let saude = self.link_liveness(&fp);
            if !saude.health.is_dead() {
                continue;
            }
            let idade_s = if saude.last_rx_ms > 0 {
                agora.saturating_sub(saude.last_rx_ms) / 1000
            } else {
                agora.saturating_sub(saude.since_ms) / 1000
            };
            let em_chamada = self.store.peer_in_active_call(&fp);
            warn!(
                peer_fp = %fp,
                via_relay = saude.via_relay,
                em_chamada,
                sem_frame_s = idade_s,
                "link sem prova de vida — derrubando transporte para reconectar"
            );
            self.force_link_reconnect(
                &fp,
                &format!("sem prova de vida há {idade_s}s — transporte derrubado"),
            );
        }
    }

    fn reap_stuck_outbox_links(&self) {
        const SEM_ACK_MS: i64 = 120_000;
        let agora = crate::identity::now_ms();
        let candidatos: Vec<String> = {
            let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
            links
                .iter()
                .filter(|(_, l)| l.get_state() == PeerLinkState::Online)
                .map(|(fp, _)| fp.clone())
                .collect()
        };
        for fp in candidatos {
            // Durante chamada o tráfego de mídia ocupa o peer; só o link sem
            // prova viva (tratado acima) deve ser derrubado nesse estado.
            if self.store.peer_in_active_call(&fp) {
                continue;
            }
            let presas = self.store.outbox_len_for_peer(&fp);
            if presas == 0 {
                continue;
            }
            let (last_ack, last_rx) = {
                let diag = self.peer_diag.lock().unwrap_or_else(|e| e.into_inner());
                match diag.get(&fp) {
                    Some(d) => (d.last_ack_ms, d.last_rx_ms),
                    None => continue,
                }
            };
            let referencia = if last_ack > 0 { last_ack } else { last_rx };
            if referencia == 0 || agora.saturating_sub(referencia) < SEM_ACK_MS {
                continue;
            }
            warn!(
                peer_fp = %fp,
                presas,
                sem_ack_ms = agora.saturating_sub(last_ack),
                "link meio-vivo: online sem confirmação de dados — refazendo sessão"
            );
            self.force_link_reconnect(
                &fp,
                &format!(
                    "link online porém sem confirmação há {}s — sessão refeita",
                    agora.saturating_sub(referencia) / 1000
                ),
            );
        }
    }

    pub(super) fn tunnel_send_frame(&self, peer_fp: &str, frame: &SecureFrame) -> bool {
        let json = match serde_json::to_vec(frame) {
            Ok(v) if v.len() <= TUN_FRAME_MAX => v,
            _ => return false,
        };
        // Sinal no túnel mantém sua classe e pode voltar à fila se o escritor caiu.
        let call_tx = if Self::is_call_frame(frame) {
            let Some(tx) = self.link_tx(peer_fp) else {
                return false;
            };
            Some((tx, frame_class(frame)))
        } else {
            None
        };
        static FRAG_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let (nonce_list, sealed) = {
            let map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let sess = match map.get(peer_fp) {
                Some(s) => s,
                None => return false,
            };
            let my_fp = self.identity.fingerprint.clone();
            if json.len() <= TUN_FRAG_MAX {
                let pt = encode_full(&json);
                match sess.seal(&my_fp, peer_fp, &pt) {
                    Ok((n, ct)) => (vec![n], vec![ct]),
                    Err(_) => return false,
                }
            } else {
                let id = FRAG_ID.fetch_add(1, Ordering::SeqCst);
                let chunks: Vec<&[u8]> = json.chunks(TUN_FRAG_MAX).collect();
                let total = chunks.len() as u16;
                let mut out = Vec::with_capacity(chunks.len());
                for (i, ch) in chunks.iter().enumerate() {
                    let pt = encode_frag(id, i as u16, total, ch);
                    match sess.seal(&my_fp, peer_fp, &pt) {
                        Ok((n, ct)) => out.push((n, ct)),
                        Err(_) => return false,
                    }
                }
                let (ns, cts): (Vec<u64>, Vec<Vec<u8>>) = out.into_iter().unzip();
                (ns, cts)
            }
        };
        use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
        let wire_frames =
            nonce_list
                .into_iter()
                .zip(sealed)
                .map(|(nonce, ct)| SecureFrame::TunnelData {
                    nonce,
                    ct_b64: B64.encode(&ct),
                });
        if let Some((tx, class)) = call_tx {
            for wire in wire_frames {
                if tx.send((class, wire)).is_err() {
                    return false;
                }
            }
        } else {
            for wire in wire_frames {
                self.cmd_tx
                    .send(EngineCmd::SendToPeer(peer_fp.to_string(), wire))
                    .ok();
            }
        }
        self.diag_update(peer_fp, |d| {
            d.tunnel_tx_frames = d.tunnel_tx_frames.saturating_add(1);
        });
        self.tunnel_housekeep(peer_fp);
        true
    }

    pub(super) fn tunnel_housekeep(&self, peer_fp: &str) {
        const REKEY_BYTES: u64 = 256 * 1024 * 1024;
        const REKEY_AGE_MS: i64 = 24 * 60 * 60 * 1000;
        let stale = {
            let map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match map.get(peer_fp) {
                Some(s) => {
                    s.tx_bytes.load(Ordering::SeqCst) >= REKEY_BYTES
                        || crate::identity::now_ms() - s.created_ms >= REKEY_AGE_MS
                }
                None => false,
            }
        };
        if stale {
            debug!(peer_fp, "tunel: rekey por volume/idade");
            self.tunnel_rotate(peer_fp);
        }
    }

    pub fn tunnel_rotate(&self, peer_fp: &str) {
        {
            let mut map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            map.remove(peer_fp);
        }
        {
            let mut pend = self
                .tunnel_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            pend.remove(peer_fp);
        }
        self.diag_update(peer_fp, |d| {
            d.tunnel_up = false;
        });
        self.tunnel_request(peer_fp);
    }

    pub fn tunnel_enabled(&self) -> bool {
        !self.tunnel_disabled.load(Ordering::Relaxed)
    }

    pub fn peer_proto_v(&self, fp: &str) -> u32 {
        self.peer_protos
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(fp)
            .copied()
            .unwrap_or(0)
    }

    pub fn tunnel_established(&self, fp: &str) -> bool {
        self.tunnel_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(fp)
    }

    pub fn tunnel_virtual_ip(fp: &str) -> String {
        virtual_ipv6(fp).to_string()
    }

    pub fn tunnel_request(&self, peer_fp: &str) {
        if !self.tunnel_enabled() || peer_fp.is_empty() {
            return;
        }
        if peer_fp == self.identity.fingerprint {
            return;
        }
        if self.tunnel_established(peer_fp) {
            return;
        }
        if self.peer_proto_v(peer_fp) < 2 {
            return;
        }
        {
            let pend = self
                .tunnel_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(p) = pend.get(peer_fp) {
                // Retry curto: se a resposta do handshake se perder no relay,
                // 60 s de espera deixavam a mensagem pendurada. Oferta velha é
                // substituída por uma nova (novo secret/nonce).
                if crate::identity::now_ms() - p.created_ms < TUNNEL_PENDING_RETRY_MS {
                    return;
                }
            }
        }
        let secret = x25519_dalek::StaticSecret::random_from_rng(rand::thread_rng());
        let eph_pub = x25519_dalek::PublicKey::from(&secret).to_bytes();
        let mut nonce = [0u8; 16];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut nonce);
        let my_fp = self.identity.fingerprint.clone();
        let transcript =
            tunnel_transcript(&my_fp, &eph_pub, &nonce, peer_fp, &[0u8; 32], &[0u8; 16]);
        let sig = self.keypair.sign(&transcript);
        {
            let mut pend = self
                .tunnel_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if pend.len() > 256 {
                pend.clear();
            }
            pend.insert(
                peer_fp.to_string(),
                TunnelPending {
                    secret,
                    nonce,
                    created_ms: crate::identity::now_ms(),
                },
            );
        }
        debug!(peer_fp, "tunel: oferta enviada");
        self.send_to_peer(
            peer_fp.to_string(),
            SecureFrame::TunnelOffer {
                eph_pub_hex: hex::encode(eph_pub),
                nonce_hex: hex::encode(nonce),
                sig,
            },
        );
    }

    pub fn tunnel_ping(&self, peer_fp: &str) -> Result<u64> {
        static PING_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = PING_ID.fetch_add(1, Ordering::SeqCst);
        let msg = format!("ping:{id}");
        let agora = crate::identity::now_ms();
        let sealed = {
            let map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let sess = map
                .get(peer_fp)
                .ok_or_else(|| DistorrentError::Protocol("tunel: sem sessão com o peer".into()))?;
            // A sonda marca o relógio do keepalive: sem isso, o túnel ocioso
            // nunca era provado e ficava "vivo" sem rx nenhum.
            sess.note_probe(agora);
            sess.seal(
                &self.identity.fingerprint,
                peer_fp,
                &encode_full(msg.as_bytes()),
            )?
        };
        let (nonce, ct) = sealed;
        {
            let mut p = self.tunnel_pings.lock().unwrap_or_else(|e| e.into_inner());
            if p.len() > 256 {
                p.clear();
            }
            p.insert((peer_fp.to_string(), id), agora);
        }
        use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
        self.send_to_peer(
            peer_fp.to_string(),
            SecureFrame::TunnelData {
                nonce,
                ct_b64: B64.encode(ct),
            },
        );
        Ok(id)
    }

    pub(super) fn tunnel_store_session(&self, peer_fp: &str, key: [u8; 32]) {
        {
            let mut map = self
                .tunnel_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if map.len() > 512 {
                map.clear();
            }
            map.insert(
                peer_fp.to_string(),
                TunnelSession::new(peer_fp.to_string(), key),
            );
        }
        self.diag_update(peer_fp, |d| {
            d.tunnel_up = true;
            d.virtual_ip = Some(Self::tunnel_virtual_ip(peer_fp));
        });
        let _ = self.events.send(EngineEvent::TunnelUp {
            fp: peer_fp.to_string(),
            virtual_ip: Self::tunnel_virtual_ip(peer_fp),
        });
        info!(
            peer_fp,
            "tunel: sessão ESTABELECIDA (via relay; UDP direto na Fase 2)"
        );
    }

    pub(super) fn tunnel_peer_nick(&self, peer_fp: &str) -> String {
        if let Some(p) = self
            .store
            .list_peers()
            .unwrap_or_default()
            .into_iter()
            .find(|p| p.fp == peer_fp)
        {
            if !p.nickname.is_empty() {
                return p.nickname;
            }
        }
        peer_fp.chars().take(8).collect()
    }

    pub(super) fn parse_tunnel_hs(eph_hex: &str, nonce_hex: &str) -> Option<([u8; 32], [u8; 16])> {
        let eph: [u8; 32] = hex::decode(eph_hex).ok()?.try_into().ok()?;
        let nonce: [u8; 16] = hex::decode(nonce_hex).ok()?.try_into().ok()?;
        if eph == [0u8; 32] {
            return None;
        }
        Some((eph, nonce))
    }

    pub fn pex_peers(&self, limit: usize) -> Vec<PeerRecord> {
        let mut v = self.peers();
        v.retain(|p| p.fp != self.identity.fingerprint && p.addr.is_some());
        v.truncate(limit);
        v
    }
}
