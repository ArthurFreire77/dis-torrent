// Metodos de NetworkEngine: calls_queue.
// Arquivo irmao de engine.rs; o impl e o mesmo tipo, entao campos privados
// continuam acessiveis. Declarado por #[path] para herdar o mesmo modulo.

use super::*;

/// Teto de idade do toque parado na fila. O chamador repete o invite a cada
/// 6 s e a UI desiste em 45 s; um convite mais velho que isto só serviria
/// para fazer o outro lado tocar uma chamada que já morreu.
const CALL_INVITE_TTL_MS: i64 = 120_000;

impl NetworkEngine {
    pub(super) fn is_call_frame(frame: &SecureFrame) -> bool {
        matches!(
            frame,
            SecureFrame::CallInvite { .. }
                | SecureFrame::CallAccept { .. }
                | SecureFrame::CallRinging { .. }
                | SecureFrame::CallReject { .. }
                | SecureFrame::CallEnd { .. }
                | SecureFrame::CallOffer { .. }
                | SecureFrame::CallAnswer { .. }
                | SecureFrame::CallIce { .. }
                | SecureFrame::CallAddParticipant { .. }
                | SecureFrame::CallRoom { .. }
                | SecureFrame::ScreenShareOffer { .. }
                | SecureFrame::ScreenShareAnswer { .. }
        )
    }

    pub(super) fn evict_call_frame(q: &mut Vec<SecureFrame>) {
        if Self::evict_one(q, |f| matches!(f, SecureFrame::CallIce { .. })) {
            return;
        }
        if Self::evict_one(q, |f| {
            matches!(
                f,
                SecureFrame::CallEnd { .. } | SecureFrame::CallInvite { .. }
            )
        }) {
            return;
        }
        let newest_offer = q.iter().rposition(Self::is_offer_frame);
        let newest_answer = q.iter().rposition(Self::is_answer_frame);
        let victim = (0..q.len()).find(|i| {
            if Self::is_offer_frame(&q[*i]) {
                Some(*i) != newest_offer
            } else if Self::is_answer_frame(&q[*i]) {
                Some(*i) != newest_answer
            } else {
                true
            }
        });
        if let Some(pos) = victim {
            q.remove(pos);
        }
    }

    fn evict_one(q: &mut Vec<SecureFrame>, pred: fn(&SecureFrame) -> bool) -> bool {
        match q.iter().position(pred) {
            Some(pos) => {
                q.remove(pos);
                true
            }
            None => false,
        }
    }

    pub(super) fn is_offer_frame(f: &SecureFrame) -> bool {
        matches!(f, SecureFrame::CallOffer { .. })
    }

    pub(super) fn is_answer_frame(f: &SecureFrame) -> bool {
        matches!(f, SecureFrame::CallAnswer { .. })
    }

    pub(super) fn call_id_of(frame: &SecureFrame) -> Option<&str> {
        match frame {
            SecureFrame::CallInvite { call_id, .. }
            | SecureFrame::CallAccept { call_id }
            | SecureFrame::CallRinging { call_id }
            | SecureFrame::CallReject { call_id, .. }
            | SecureFrame::CallEnd { call_id }
            | SecureFrame::CallOffer { call_id, .. }
            | SecureFrame::CallAnswer { call_id, .. }
            | SecureFrame::CallIce { call_id, .. }
            | SecureFrame::CallAddParticipant { call_id, .. }
            | SecureFrame::CallRoom { call_id, .. }
            | SecureFrame::ScreenShareOffer { call_id, .. }
            | SecureFrame::ScreenShareAnswer { call_id, .. } => Some(call_id),
            _ => None,
        }
    }

    /// Identifica o "slot" do frame: mesmo tipo para a mesma chamada é retry.
    /// Só o mais novo interessa; empilhar invites de 6 em 6 s fazia o outro
    /// lado receber a mesma chamada várias vezes na reconexão.
    fn call_frame_slot(frame: &SecureFrame) -> Option<(&'static str, &str)> {
        match frame {
            SecureFrame::CallInvite { call_id, .. } => Some(("invite", call_id)),
            SecureFrame::CallOffer { call_id, .. } => Some(("offer", call_id)),
            SecureFrame::CallAnswer { call_id, .. } => Some(("answer", call_id)),
            SecureFrame::CallRinging { call_id } => Some(("ringing", call_id)),
            SecureFrame::CallAccept { call_id } => Some(("accept", call_id)),
            SecureFrame::CallReject { call_id, .. } => Some(("reject", call_id)),
            SecureFrame::CallEnd { call_id } => Some(("end", call_id)),
            _ => None,
        }
    }

    /// Recusar/encerrar invalida o que ainda não saiu para o mesmo peer: um
    /// invite velho na frente do CallEnd faria o outro lado tocar à toa.
    fn supersedes_call_frames(frame: &SecureFrame) -> bool {
        matches!(
            frame,
            SecureFrame::CallReject { .. } | SecureFrame::CallEnd { .. }
        )
    }

    pub(super) fn queue_or_send_call_frame(&self, peer_fp: &str, frame: SecureFrame) {
        // Sem prova de saída o toque fica na fila e sai no flush do próximo
        // Pong: entregar para um link mudo faria a chamada "sumir" sem tocar.
        let saude = self.link_liveness(peer_fp);
        let link_vivo = saude.outbound_proven && !saude.health.is_dead();
        if link_vivo {
            self.cmd_tx
                .send(EngineCmd::SendToPeer(peer_fp.to_string(), frame))
                .ok();
            return;
        }
        self.enqueue_call_frame(peer_fp, frame);
        self.cmd_tx
            .send(EngineCmd::ConnectRelay(peer_fp.to_string()))
            .ok();
        self.cmd_tx
            .send(EngineCmd::LookupAnnounce(peer_fp.to_string()))
            .ok();
    }

    pub(super) fn ring_is_new(&self, call_id: &str, peer_fp: &str) -> bool {
        let mut vistos = self.ring_seen.lock().unwrap_or_else(|e| e.into_inner());
        if vistos.len() > 512 {
            vistos.clear();
        }
        vistos.insert(format!("{call_id}|{peer_fp}"))
    }

    pub(super) fn enqueue_call_frame(&self, peer_fp: &str, frame: SecureFrame) {
        let slot = Self::call_frame_slot(&frame).map(|(tipo, id)| (tipo, id.to_string()));
        let fim = Self::supersedes_call_frames(&frame);
        let call_id = Self::call_id_of(&frame).map(str::to_string);
        let mut map = self.pending_calls.lock().unwrap_or_else(|e| e.into_inner());
        let q = map.entry(peer_fp.to_string()).or_default();
        if fim {
            if let Some(cid) = call_id.as_deref() {
                // Recusar e encerrar são complementares: o CallEnd não pode
                // apagar o CallReject que sai na frente dele.
                q.retain(|f| Self::call_id_of(f) != Some(cid) || Self::supersedes_call_frames(f));
            }
        }
        if let Some(ref slot) = slot {
            // Substitui no MESMO lugar: invite precisa continuar antes da offer.
            if let Some(pos) = q.iter().position(|f| {
                matches!(
                    Self::call_frame_slot(f),
                    Some((tipo, id)) if tipo == slot.0 && id == slot.1.as_str()
                )
            }) {
                q[pos] = frame;
                return;
            }
        }
        if q.len() >= Self::PENDING_CALL_MAX {
            Self::evict_call_frame(q);
            if q.len() >= Self::PENDING_CALL_MAX {
                q.remove(0);
            }
        }
        q.push(frame);
    }

    /// Descarta o que ainda estava parado para esta chamada com este peer.
    pub(super) fn purge_pending_call(&self, peer_fp: &str, call_id: &str) {
        let mut map = self.pending_calls.lock().unwrap_or_else(|e| e.into_inner());
        let vazio = match map.get_mut(peer_fp) {
            Some(q) => {
                q.retain(|f| Self::call_id_of(f) != Some(call_id));
                q.is_empty()
            }
            None => false,
        };
        if vazio {
            map.remove(peer_fp);
        }
    }

    /// Vale para encerrar a chamada de uma vez (o CallEnd local não conhece
    /// todos os peers que já receberam toque).
    pub(super) fn purge_pending_call_everywhere(&self, call_id: &str) {
        let mut map = self.pending_calls.lock().unwrap_or_else(|e| e.into_inner());
        for q in map.values_mut() {
            q.retain(|f| Self::call_id_of(f) != Some(call_id));
        }
        map.retain(|_, q| !q.is_empty());
    }

    /// Id gerado por nós carrega o ms de criação no sufixo.
    fn call_invite_expired(call_id: &str, agora: i64) -> bool {
        let Some(ts) = call_id
            .rsplit('-')
            .next()
            .and_then(|v| v.parse::<i64>().ok())
        else {
            return false;
        };
        ts > 0 && agora.saturating_sub(ts) > CALL_INVITE_TTL_MS
    }

    /// Frame ainda faz sentido para o estado local da chamada? Evita
    /// ressuscitar no próximo link uma chamada que já foi encerrada.
    fn call_frame_is_deliverable(&self, peer_fp: &str, frame: &SecureFrame) -> bool {
        let Some(call_id) = Self::call_id_of(frame) else {
            return true;
        };
        // Canal de voz não usa a tabela `calls`: vale o registro do canal.
        if self.voice_signal_allowed(call_id, peer_fp) {
            return true;
        }
        let host = self.store.get_call_host(call_id).ok().flatten();
        let participantes = self.store.call_participants(call_id).unwrap_or_default();
        let eu = &self.identity.fingerprint;
        match frame {
            SecureFrame::CallInvite { .. } => {
                host.is_some()
                    && participantes.iter().any(|p| p == eu)
                    && !Self::call_invite_expired(call_id, crate::identity::now_ms())
            }
            // Frames de quem abriu a chamada: se eu já saí, não podem sair.
            SecureFrame::CallOffer { .. }
            | SecureFrame::CallAnswer { .. }
            | SecureFrame::CallIce { .. } => {
                host.is_some() && participantes.iter().any(|p| p == eu)
            }
            // Respostas do alvo (fase de toque): valem enquanto a chamada tem
            // alguém; depois do fim todos saíram e o toque não deve subir.
            SecureFrame::CallRinging { .. } | SecureFrame::CallAccept { .. } => {
                host.is_some() && !participantes.is_empty()
            }
            _ => true,
        }
    }

    pub(super) fn flush_pending_calls(&self, peer_fp: &str) {
        let frames: Vec<SecureFrame> = self
            .pending_calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(peer_fp)
            .unwrap_or_default();
        for f in frames {
            if !self.call_frame_is_deliverable(peer_fp, &f) {
                continue;
            }
            self.cmd_tx
                .send(EngineCmd::SendToPeer(peer_fp.to_string(), f))
                .ok();
        }
    }
}
