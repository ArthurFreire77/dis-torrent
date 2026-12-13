// Metodos de NetworkEngine: calls.
// Arquivo irmao de engine.rs; o impl e o mesmo tipo, entao campos privados
// continuam acessiveis. Declarado por #[path] para herdar o mesmo modulo.

use super::*;

/// Sem nenhum aceite em 65 s o chamador recebe um evento honesto de
/// "sem resposta" (a UI espera 45 s e prorroga até 65 s reabrindo o link;
/// o core não pode desistir antes dela).
const CALL_RING_TIMEOUT_MS: u64 = 65_000;

/// Chamadas encerradas por mim ficam marcadas: um invite repetido (retry do
/// outro lado ou frame atrasado) não pode voltar a tocar.
const CALL_ABANDONED_PREFIX: &str = "call.abandoned.";
const CALL_ABANDONED_MAX: usize = 64;

impl NetworkEngine {
    fn remember_call_target(&self, call_id: &str, fp: &str) {
        if call_id.is_empty() || fp.is_empty() {
            return;
        }
        let mut map = self.call_targets.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 512 {
            map.clear();
        }
        let alvos = map.entry(call_id.to_string()).or_default();
        if !alvos.iter().any(|f| f == fp) {
            alvos.push(fp.to_string());
        }
    }

    pub(super) fn remembered_call_targets(&self, call_id: &str) -> Vec<String> {
        self.call_targets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(call_id)
            .cloned()
            .unwrap_or_default()
    }

    fn forget_call_targets(&self, call_id: &str) {
        self.call_targets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(call_id);
    }

    /// O alvo do toque ainda não confirmou (aceite) nem desistiu.
    pub(super) fn call_target_is_pending(&self, call_id: &str, fp: &str) -> bool {
        self.remembered_call_targets(call_id)
            .iter()
            .any(|f| f == fp)
    }

    /// Aceite/recusa encerram a espera daquele alvo; sem isto o timeout de
    /// toque dispararia depois de a chamada já estar andando.
    pub(super) fn forget_call_target(&self, call_id: &str, fp: &str) {
        let mut map = self.call_targets.lock().unwrap_or_else(|e| e.into_inner());
        let vazio = match map.get_mut(call_id) {
            Some(alvos) => {
                alvos.retain(|f| f != fp);
                alvos.is_empty()
            }
            None => false,
        };
        if vazio {
            map.remove(call_id);
        }
    }

    /// Registra que esta chamada acabou aqui: um toque repetido do outro lado
    /// recebe recusa em vez de fazer a campainha tocar de novo.
    fn remember_abandoned_call(&self, call_id: &str) {
        if call_id.is_empty() {
            return;
        }
        let chave = format!("{CALL_ABANDONED_PREFIX}{call_id}");
        let _ = self
            .store
            .kv_set(&chave, &crate::identity::now_ms().to_string());
        let Ok(mut lista) = self.store.kv_list_prefix(CALL_ABANDONED_PREFIX) else {
            return;
        };
        if lista.len() <= CALL_ABANDONED_MAX {
            return;
        }
        lista.sort_by_key(|(_, v)| v.parse::<i64>().unwrap_or(0));
        let sobra = lista.len() - CALL_ABANDONED_MAX;
        for (k, _) in lista.into_iter().take(sobra) {
            let _ = self.store.kv_delete(&k);
        }
    }

    pub(super) fn call_was_abandoned(&self, call_id: &str) -> bool {
        !call_id.is_empty()
            && self
                .store
                .kv_get(&format!("{CALL_ABANDONED_PREFIX}{call_id}"))
                .is_some()
    }

    /// O peer pode falar por esta chamada? Vale participante, host, o alvo do
    /// toque (memória ou `conv_id` da chamada que abri) e canal/voz autorizados.
    /// Um terceiro não injeta SDP nem derruba a chamada dos outros.
    pub(super) fn call_signal_authorized(&self, call_id: &str, peer_fp: &str) -> bool {
        if self.voice_signal_allowed(call_id, peer_fp) {
            return true;
        }
        #[cfg(target_os = "linux")]
        if self.voice_is_native(call_id, peer_fp) {
            return true;
        }
        if self.store.is_in_call(call_id, peer_fp) {
            return true;
        }
        let host = match self.store.get_call_host(call_id) {
            Ok(host) => host,
            Err(_) => return false,
        };
        if self.store.is_in_call(call_id, &self.identity.fingerprint) {
            if self
                .remembered_call_targets(call_id)
                .iter()
                .any(|f| f == peer_fp)
            {
                return true;
            }
            // Chamada criada por mim para este peer (`conv_id`): o convidado
            // pode responder antes de entrar na lista de participantes.
            return self
                .store
                .open_calls_targeting(&self.identity.fingerprint, peer_fp)
                .map(|ids| ids.iter().any(|id| id == call_id))
                .unwrap_or(false);
        }
        match host {
            Some(host) => host == peer_fp,
            // Sem linha de chamada não há estado a proteger: offer/ICE
            // pré-aceite e sessão nativa antiga seguem para a mídia.
            None => true,
        }
    }

    /// Timeout de toque: se o alvo não aceitou (nem recusou) em N segundos,
    /// avisa o chamador local e tira o invite da fila para não tocar depois.
    fn spawn_call_ring_timeout(self: &Arc<Self>, call_id: &str, target_fp: &str) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let engine = Arc::clone(self);
        let call_id = call_id.to_string();
        let target_fp = target_fp.to_string();
        handle.spawn(async move {
            Self::ring_timeout_wait(engine, call_id, target_fp, CALL_RING_TIMEOUT_MS).await;
        });
    }

    pub(super) async fn ring_timeout_wait(
        engine: Arc<Self>,
        call_id: String,
        target_fp: String,
        espera_ms: u64,
    ) {
        tokio::time::sleep(std::time::Duration::from_millis(espera_ms)).await;
        if !engine
            .store
            .is_in_call(&call_id, &engine.identity.fingerprint)
        {
            return;
        }
        if !engine.call_target_is_pending(&call_id, &target_fp) {
            return;
        }
        // O callee ainda está tocando: avisa ANTES de esquecer o alvo. Sem
        // isto o CallEnd do leave() não tinha destinatário e ele tocava até
        // o próprio timeout, descartando um aceite tardio em silêncio.
        engine.purge_pending_call(&target_fp, &call_id);
        engine.remember_abandoned_call(&call_id);
        engine.queue_or_send_call_frame(
            &target_fp,
            SecureFrame::CallReject {
                call_id: call_id.clone(),
                reason: "sem resposta".into(),
            },
        );
        engine.queue_or_send_call_frame(
            &target_fp,
            SecureFrame::CallEnd {
                call_id: call_id.clone(),
            },
        );
        engine.forget_call_target(&call_id, &target_fp);
        let _ = engine.events.send(EngineEvent::CallRejected {
            call_id,
            from_fp: target_fp,
            reason: format!(
                "sem resposta em {}s — o toque não foi atendido",
                espera_ms / 1000
            ),
        });
    }

    pub fn call_invite(self: &Arc<Self>, target_fp: &str, kind: &str) -> Result<String> {
        self.call_invite_ctx(target_fp, kind, false)
    }

    /// `group = true` é chamada de grupo/canal (o alvo já está no grupo). Em
    /// 1:1 a regra é dura: sem amizade ACEITA não sai convite — a UI desabilita
    /// o botão, mas a barreira de verdade fica aqui.
    pub fn call_invite_ctx(
        self: &Arc<Self>,
        target_fp: &str,
        kind: &str,
        group: bool,
    ) -> Result<String> {
        if !group && !self.is_accepted_friend(target_fp) {
            return Err(DistorrentError::Protocol(
                "só amigos aceitos podem ligar — envie uma solicitação de amizade primeiro".into(),
            ));
        }
        let short = self
            .identity
            .fingerprint
            .get(..6)
            .unwrap_or(&self.identity.fingerprint)
            .to_string();
        let call_id = format!("call-{short}-{}", crate::identity::now_ms());
        self.store
            .create_call(&call_id, kind, target_fp, &self.identity.fingerprint)?;
        let _ = self.store.join_call(&call_id, &self.identity.fingerprint);
        self.remember_call_target(&call_id, target_fp);
        self.queue_or_send_call_frame(
            target_fp,
            SecureFrame::CallInvite {
                call_id: call_id.clone(),
                kind: kind.into(),
                target_fp: target_fp.into(),
                group,
            },
        );
        #[cfg(target_os = "linux")]
        {
            self.voice_rearm();
            self.voice_retry_mic();
        }
        #[cfg(target_os = "linux")]
        if let Some(sdp) = self.voice_begin_offer(&call_id, target_fp)? {
            self.call_signal(
                target_fp,
                SecureFrame::CallOffer {
                    call_id: call_id.clone(),
                    sdp,
                },
            )?;
        }
        self.spawn_call_ring_timeout(&call_id, target_fp);
        Ok(call_id)
    }

    /// Amizade efetivamente aceita (não vale pendente, recusada nem bloqueada).
    pub fn is_accepted_friend(&self, peer_fp: &str) -> bool {
        matches!(
            self.store.get_friend(peer_fp).ok().flatten(),
            Some((_, s)) if s == "accepted"
        )
    }

    /// Chamada 1:1 de quem não é amigo aceito. Desligado por padrão: um cliente
    /// modificado não pode tocar a campainha de quem nunca aceitou a amizade.
    pub fn calls_from_strangers_allowed(&self) -> bool {
        self.store.kv_get("calls.strangers_allowed").as_deref() == Some("1")
    }

    pub fn set_calls_from_strangers_allowed(&self, allowed: bool) -> Result<()> {
        self.store
            .kv_set("calls.strangers_allowed", if allowed { "1" } else { "0" })
    }

    /// Autorização de ENTRADA. Grupo/canal vale pela participação social;
    /// 1:1 exige amizade aceita ou a liberação explícita nas configurações.
    pub fn incoming_call_allowed(&self, peer_fp: &str, group: bool) -> bool {
        if self.is_blocked(peer_fp) {
            return false;
        }
        if group {
            return self.is_social_contact(peer_fp);
        }
        self.is_accepted_friend(peer_fp) || self.calls_from_strangers_allowed()
    }

    /// SDP/ICE não alteram o roster; exigem vínculo social (ou participação)
    /// para barrar injeção de terceiros, mas toleram o roster defasado do
    /// mesh em grupo quando um membro novo recebe offer de quem já estava.
    pub(super) fn call_media_signal_allowed(&self, call_id: &str, peer_fp: &str) -> bool {
        if self.call_signal_authorized(call_id, peer_fp) {
            return true;
        }
        !self.is_blocked(peer_fp) && self.is_social_contact(peer_fp)
    }

    pub fn call_ring_retry(&self, call_id: &str, target_fp: &str, kind: &str) -> Result<()> {
        self.call_ring_retry_ctx(call_id, target_fp, kind, false)
    }

    pub fn call_ring_retry_ctx(
        &self,
        call_id: &str,
        target_fp: &str,
        kind: &str,
        group: bool,
    ) -> Result<()> {
        if call_id.trim().is_empty() || target_fp.trim().is_empty() {
            return Err(DistorrentError::Protocol("call_id/alvo vazios".into()));
        }
        if group {
            if !self.store.is_in_call(call_id, &self.identity.fingerprint)
                || !self.is_social_contact(target_fp)
            {
                return Err(DistorrentError::Protocol(
                    "retry de grupo exige chamada e contato válidos".into(),
                ));
            }
        } else if !self.is_accepted_friend(target_fp) && !self.store.is_in_call(call_id, target_fp)
        {
            return Err(DistorrentError::Protocol(
                "só amigos aceitos podem ligar".into(),
            ));
        }
        // Alvo que já aceitou (ou cuja espera expirou) não pode voltar a tocar.
        if !self.call_target_is_pending(call_id, target_fp) {
            return Ok(());
        }
        self.remember_call_target(call_id, target_fp);
        self.queue_or_send_call_frame(
            target_fp,
            SecureFrame::CallInvite {
                call_id: call_id.into(),
                kind: kind.into(),
                target_fp: target_fp.into(),
                group,
            },
        );
        Ok(())
    }

    pub fn call_accept(self: &Arc<Self>, call_id: &str, from_fp: &str) -> Result<()> {
        self.store.join_call(call_id, &self.identity.fingerprint)?;
        self.store.join_call(call_id, from_fp)?;
        #[cfg(target_os = "linux")]
        self.voice_register(call_id, from_fp);
        self.queue_or_send_call_frame(
            from_fp,
            SecureFrame::CallAccept {
                call_id: call_id.into(),
            },
        );
        #[cfg(target_os = "linux")]
        {
            self.voice_rearm();
            self.voice_retry_mic();
        }
        #[cfg(target_os = "linux")]
        let _ = self.events.send(EngineEvent::CallAcceptedEv {
            call_id: call_id.into(),
            from_fp: self.identity.fingerprint.clone(),
        });
        Ok(())
    }

    pub fn call_reject(&self, call_id: &str, from_fp: &str, reason: &str) -> Result<()> {
        #[cfg(target_os = "linux")]
        self.forget_held_call(call_id);
        // Recusar um toque repetido não pode apagar a chamada em que já estou.
        if !self.store.is_in_call(call_id, &self.identity.fingerprint) {
            self.store.end_call(call_id)?;
        }
        // O retry do outro lado pode reenviar o invite logo depois da recusa:
        // fica marcado e nada que ainda estava parado sai na reconexão.
        self.remember_abandoned_call(call_id);
        self.purge_pending_call(from_fp, call_id);
        self.queue_or_send_call_frame(
            from_fp,
            SecureFrame::CallReject {
                call_id: call_id.into(),
                reason: reason.into(),
            },
        );
        Ok(())
    }

    pub fn call_end(&self, call_id: &str) -> Result<()> {
        #[cfg(target_os = "linux")]
        self.forget_held_call(call_id);
        // Nada de invite/offer parado para ESTA chamada sobrevive ao fim: era
        // isso que fazia o outro lado tocar depois de a chamada já ter morrido.
        self.purge_pending_call_everywhere(call_id);
        self.remember_abandoned_call(call_id);
        let participantes = self.store.call_participants(call_id).unwrap_or_default();
        // O alvo do toque ainda NÃO é participante: sem avisar, ele segue tocando.
        let alvos = self.remembered_call_targets(call_id);
        for fp in participantes {
            if fp == self.identity.fingerprint {
                continue;
            }
            self.queue_or_send_call_frame(
                &fp,
                SecureFrame::CallEnd {
                    call_id: call_id.into(),
                },
            );
        }
        for fp in alvos {
            if fp == self.identity.fingerprint || self.store.is_in_call(call_id, &fp) {
                continue;
            }
            self.queue_or_send_call_frame(
                &fp,
                SecureFrame::CallReject {
                    call_id: call_id.into(),
                    reason: "cancele".into(),
                },
            );
            self.queue_or_send_call_frame(
                &fp,
                SecureFrame::CallEnd {
                    call_id: call_id.into(),
                },
            );
        }
        self.store.end_call(call_id)?;
        self.forget_call_targets(call_id);
        #[cfg(target_os = "linux")]
        self.voice_hangup(call_id);
        let _ = self.events.send(EngineEvent::CallEnded {
            call_id: call_id.into(),
            from_fp: self.identity.fingerprint.clone(),
        });
        Ok(())
    }

    pub fn call_signal(&self, target_fp: &str, frame: SecureFrame) -> Result<()> {
        self.queue_or_send_call_frame(target_fp, frame);
        Ok(())
    }

    pub fn call_add_participant(
        self: &Arc<Self>,
        target_fp: &str,
        call_id: &str,
        fp: &str,
        kind: &str,
    ) -> Result<()> {
        let call_id = call_id.trim();
        let fp = fp.trim();
        if call_id.is_empty() || fp.is_empty() {
            return Err(DistorrentError::Protocol("call_id/fp vazios".into()));
        }
        let kind = crate::names::sanitize_text(kind.trim(), 16);
        if !kind.is_empty() {
            if fp != target_fp || !self.store.is_in_call(call_id, &self.identity.fingerprint) {
                return Err(DistorrentError::Protocol(
                    "convite adicional exige chamada ativa e alvo consistente".into(),
                ));
            }
            let _ = self.store.join_call(call_id, target_fp);
            self.remember_call_target(call_id, target_fp);
            self.queue_or_send_call_frame(
                target_fp,
                SecureFrame::CallInvite {
                    call_id: call_id.into(),
                    kind: kind.clone(),
                    target_fp: target_fp.into(),
                    group: true,
                },
            );
            #[cfg(target_os = "linux")]
            if let Some(sdp) = self.voice_begin_offer(call_id, target_fp)? {
                self.call_signal(
                    target_fp,
                    SecureFrame::CallOffer {
                        call_id: call_id.into(),
                        sdp,
                    },
                )?;
            }
            self.spawn_call_ring_timeout(call_id, target_fp);
            return Ok(());
        }
        let _ = self.store.join_call(call_id, fp);
        let _ = self.store.join_call(call_id, target_fp);
        self.queue_or_send_call_frame(
            target_fp,
            SecureFrame::CallAddParticipant {
                call_id: call_id.into(),
                fp: fp.into(),
                kind,
            },
        );
        self.remember_call_target(call_id, target_fp);
        Ok(())
    }
}
