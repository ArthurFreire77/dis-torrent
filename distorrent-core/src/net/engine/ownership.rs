// Transferencia de propriedade de servidor: um passo, duas assinaturas.
// O payload canonico fica em protocol.rs; aqui ficam oferta, aceite e prova.

use super::*;

const OFFER_TTL_MS: i64 = 5 * 60 * 1000;
const ACCEPT_GRACE_MS: i64 = 60 * 1000;
const PROOF_KV_PREFIX: &str = "community_owner_proof:";
const PENDING_KV_PREFIX: &str = "community_owner_pending:";

fn proof_kv(cid: &str) -> String {
    format!("{PROOF_KV_PREFIX}{cid}")
}

fn pending_kv(cid: &str) -> String {
    format!("{PENDING_KV_PREFIX}{cid}")
}

pub(super) fn valid_fp(fp: &str) -> bool {
    fp.len() == crate::identity::FINGERPRINT_LEN
        && fp
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn valid_nonce(nonce: &str) -> bool {
    nonce.len() == 32
        && nonce
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn shape_ok(proof: &CommunityOwnerTransfer) -> bool {
    !proof.community_id.trim().is_empty()
        && proof.community_id.len() <= 128
        && valid_fp(&proof.from_fp)
        && valid_fp(&proof.to_fp)
        && proof.from_fp != proof.to_fp
        && valid_nonce(&proof.nonce)
        && proof.at_ms > 0
        && proof.exp_ms > proof.at_ms
        && proof.from_sig.len() == 128
        && proof.to_sig.len() == 128
}

fn offer_payload(offer: &CommunityOwnerOffer, from_fp: &str) -> Vec<u8> {
    crate::protocol::owner_transfer_sign_bytes(
        &offer.community_id,
        from_fp,
        &offer.to_fp,
        &offer.nonce,
        offer.at_ms,
        offer.exp_ms,
    )
}

fn proof_payload(proof: &CommunityOwnerTransfer) -> Vec<u8> {
    crate::protocol::owner_transfer_sign_bytes(
        &proof.community_id,
        &proof.from_fp,
        &proof.to_fp,
        &proof.nonce,
        proof.at_ms,
        proof.exp_ms,
    )
}

fn json_err(what: &str, e: serde_json::Error) -> DistorrentError {
    DistorrentError::Protocol(format!("{what}: {e}"))
}

impl NetworkEngine {
    /// Pubkey do dono/novo dono: a minha vem do keypair; a de um peer, do
    /// registro já vinculado ao fingerprint (nunca de um campo do frame).
    pub(super) fn owner_pubkey(&self, fp: &str) -> Result<String> {
        if !valid_fp(fp) {
            return Err(DistorrentError::Protocol(
                "fingerprint inválido na transferência de propriedade".into(),
            ));
        }
        if fp == self.identity.fingerprint {
            return Ok(self.keypair.public_hex());
        }
        let peer = self.store.get_peer(fp)?.ok_or_else(|| {
            DistorrentError::Protocol(format!(
                "chave pública de {fp} ainda não foi sincronizada — não dá para verificar a transferência"
            ))
        })?;
        if peer.pubkey_hex.is_empty() || !crate::identity::fingerprint_matches(fp, &peer.pubkey_hex)
        {
            return Err(DistorrentError::Crypto(format!(
                "a chave guardada para {fp} não corresponde ao fingerprint"
            )));
        }
        Ok(peer.pubkey_hex)
    }

    pub(super) fn verify_owner_transfer(&self, proof: &CommunityOwnerTransfer) -> Result<()> {
        if !shape_ok(proof) {
            return Err(DistorrentError::Protocol(
                "prova de transferência de propriedade malformada".into(),
            ));
        }
        let msg = proof_payload(proof);
        let from_key = self.owner_pubkey(&proof.from_fp)?;
        if !Keypair::verify(&from_key, &msg, &proof.from_sig)
            .map_err(|e| DistorrentError::Crypto(e.to_string()))?
        {
            return Err(DistorrentError::Protocol(
                "a assinatura do dono antigo não confere com o payload".into(),
            ));
        }
        let to_key = self.owner_pubkey(&proof.to_fp)?;
        if !Keypair::verify(&to_key, &msg, &proof.to_sig)
            .map_err(|e| DistorrentError::Crypto(e.to_string()))?
        {
            return Err(DistorrentError::Protocol(
                "a assinatura do novo dono não confere com o payload".into(),
            ));
        }
        Ok(())
    }

    /// Prova gravada pelo último aceite, se houver e pertencer a este servidor.
    pub(super) fn owner_proof(&self, community_id: &str) -> Option<CommunityOwnerTransfer> {
        let raw = self.store.kv_get(&proof_kv(community_id))?;
        let proof: CommunityOwnerTransfer = serde_json::from_str(&raw).ok()?;
        (proof.community_id == community_id).then_some(proof)
    }

    /// Só grava a prova que fecha com o dono atual e com as duas assinaturas.
    pub(super) fn absorb_owner_proof(
        &self,
        community_id: &str,
        owner_fp: &str,
        proof: Option<&CommunityOwnerTransfer>,
    ) {
        let Some(proof) = proof else { return };
        if proof.community_id != community_id || proof.to_fp != owner_fp {
            return;
        }
        if self.verify_owner_transfer(proof).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string(proof) {
            let _ = self.store.kv_set(&proof_kv(community_id), &json);
        }
    }

    fn pending_out(&self, community_id: &str) -> Option<CommunityOwnerOffer> {
        let now = crate::identity::now_ms();
        {
            let mut guard = self
                .pending_owner_offers
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(offer) = guard.get(community_id) {
                if offer.exp_ms > now {
                    return Some(offer.clone());
                }
                guard.remove(community_id);
            }
        }
        let raw = self.store.kv_get(&pending_kv(community_id))?;
        let offer: CommunityOwnerOffer = serde_json::from_str(&raw).ok()?;
        if offer.community_id != community_id || offer.exp_ms <= now {
            let _ = self.store.kv_delete(&pending_kv(community_id));
            return None;
        }
        self.pending_owner_offers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(community_id.to_string(), offer.clone());
        Some(offer)
    }

    pub(super) fn clear_pending_out(&self, community_id: &str) {
        self.pending_owner_offers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(community_id);
        let _ = self.store.kv_delete(&pending_kv(community_id));
    }

    fn clear_pending_in(&self, community_id: &str) {
        self.pending_owner_in
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(community_id);
    }

    /// Oferta do dono atual para um membro. Não muda o dono: só abre a janela
    /// para o destinatário assinar. Sem link não persiste nada.
    pub fn community_owner_offer(&self, community_id: &str, to_fp: &str) -> Result<()> {
        self.require_owner(community_id)?;
        let to_fp = to_fp.trim().to_lowercase();
        if !valid_fp(&to_fp) {
            return Err(DistorrentError::Protocol(
                "fingerprint do destinatário inválido".into(),
            ));
        }
        if to_fp == self.identity.fingerprint {
            return Err(DistorrentError::Protocol(
                "não dá para transferir a propriedade para você mesmo".into(),
            ));
        }
        if self.store.member_role(community_id, &to_fp).is_none() {
            return Err(DistorrentError::Protocol(
                "o destinatário não é membro deste servidor".into(),
            ));
        }
        if self.is_blocked(&to_fp) {
            return Err(DistorrentError::Protocol(
                "você bloqueou este membro — desbloqueie antes de transferir".into(),
            ));
        }
        if self.link_tx(&to_fp).is_none() {
            return Err(DistorrentError::Protocol(
                "sem conexão ativa com o membro — abra o app dele e tente de novo".into(),
            ));
        }
        if self.pending_out(community_id).is_some() {
            return Err(DistorrentError::Protocol(
                "já existe uma transferência pendente para este servidor — aguarde ela expirar"
                    .into(),
            ));
        }

        let at_ms = crate::identity::now_ms();
        let offer = CommunityOwnerOffer {
            community_id: community_id.to_string(),
            to_fp: to_fp.clone(),
            nonce: Self::rand_hex(16),
            at_ms,
            exp_ms: at_ms + OFFER_TTL_MS,
            from_sig: String::new(),
        };
        let from_sig = self
            .keypair
            .sign(&offer_payload(&offer, &self.identity.fingerprint));
        let offer = CommunityOwnerOffer { from_sig, ..offer };
        let json = serde_json::to_string(&offer)
            .map_err(|e| json_err("não consegui guardar a oferta", e))?;
        self.store
            .kv_set(&pending_kv(community_id), &json)
            .map_err(|e| DistorrentError::Protocol(format!("KV indisponível: {e}")))?;
        self.pending_owner_offers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(community_id.to_string(), offer.clone());
        self.cmd_tx
            .send(EngineCmd::SendToPeer(
                to_fp,
                SecureFrame::CommunityOwnerOffer(offer),
            ))
            .ok();
        Ok(())
    }

    pub(super) fn handle_owner_offer(
        &self,
        peer_fp: &str,
        peer_nick: &str,
        offer: CommunityOwnerOffer,
    ) -> Result<()> {
        if !valid_fp(peer_fp)
            || offer.community_id.trim().is_empty()
            || offer.community_id.len() > 128
            || !valid_fp(&offer.to_fp)
            || !valid_nonce(&offer.nonce)
            || offer.at_ms <= 0
            || offer.exp_ms <= offer.at_ms
            || offer.from_sig.len() != 128
        {
            return Err(DistorrentError::Protocol(
                "oferta de transferência malformada".into(),
            ));
        }
        if offer.to_fp != self.identity.fingerprint {
            return Err(DistorrentError::Protocol(
                "a oferta de propriedade não é para mim".into(),
            ));
        }
        let cid = offer.community_id.clone();
        let Some((_, _, owner)) = self.store.get_community(&cid)? else {
            return Err(DistorrentError::Protocol("comunidade inexistente".into()));
        };
        if owner != peer_fp {
            return Err(DistorrentError::Protocol(
                "oferta de quem não é o dono do servidor".into(),
            ));
        }
        if self
            .store
            .member_role(&cid, &self.identity.fingerprint)
            .is_none()
        {
            return Err(DistorrentError::Protocol(
                "só membro do servidor pode aceitar a propriedade".into(),
            ));
        }
        if crate::identity::now_ms() > offer.exp_ms {
            return Err(DistorrentError::Protocol(
                "a oferta de propriedade expirou".into(),
            ));
        }
        let key = self.owner_pubkey(peer_fp)?;
        if !Keypair::verify(&key, &offer_payload(&offer, peer_fp), &offer.from_sig)
            .map_err(|e| DistorrentError::Crypto(e.to_string()))?
        {
            return Err(DistorrentError::Protocol(
                "oferta de propriedade com assinatura inválida".into(),
            ));
        }

        let nickname = if peer_nick.trim().is_empty() {
            self.store
                .get_peer(peer_fp)
                .ok()
                .flatten()
                .map(|p| p.nickname)
                .unwrap_or_default()
        } else {
            peer_nick.to_string()
        };
        self.pending_owner_in
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                cid.clone(),
                IncomingOwnerOffer {
                    from_fp: peer_fp.to_string(),
                    offer: offer.clone(),
                },
            );
        let _ = self.events.send(EngineEvent::CommunityOwnerOffer {
            community_id: cid,
            from_fp: peer_fp.to_string(),
            nickname,
            nonce: offer.nonce,
            at_ms: offer.at_ms,
            exp_ms: offer.exp_ms,
        });
        Ok(())
    }

    /// O destinatário aceita: assina o MESMO payload, grava a prova e passa a
    /// ser o dono. Funciona offline; a prova é o que sincroniza depois.
    pub fn community_owner_accept(&self, community_id: &str) -> Result<()> {
        let pending = self
            .pending_owner_in
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(community_id)
            .cloned()
            .ok_or_else(|| {
                DistorrentError::Protocol("não há transferência pendente para aceitar".into())
            })?;
        let IncomingOwnerOffer { from_fp, offer } = pending;
        let Some((_, _, owner)) = self.store.get_community(community_id)? else {
            self.clear_pending_in(community_id);
            return Err(DistorrentError::Protocol("comunidade inexistente".into()));
        };
        if owner != from_fp {
            self.clear_pending_in(community_id);
            return Err(DistorrentError::Protocol(
                "a oferta não vale mais: o dono do servidor mudou".into(),
            ));
        }
        if offer.to_fp != self.identity.fingerprint {
            self.clear_pending_in(community_id);
            return Err(DistorrentError::Protocol(
                "a oferta de propriedade não é para mim".into(),
            ));
        }
        if self
            .store
            .member_role(community_id, &self.identity.fingerprint)
            .is_none()
        {
            self.clear_pending_in(community_id);
            return Err(DistorrentError::Protocol(
                "só membro do servidor pode aceitar a propriedade".into(),
            ));
        }
        if crate::identity::now_ms() > offer.exp_ms + ACCEPT_GRACE_MS {
            self.clear_pending_in(community_id);
            return Err(DistorrentError::Protocol(
                "a oferta de propriedade expirou — peça outra ao dono".into(),
            ));
        }

        let mut proof = CommunityOwnerTransfer {
            community_id: community_id.to_string(),
            from_fp: from_fp.clone(),
            to_fp: self.identity.fingerprint.clone(),
            nonce: offer.nonce,
            at_ms: offer.at_ms,
            exp_ms: offer.exp_ms,
            from_sig: offer.from_sig,
            to_sig: String::new(),
        };
        proof.to_sig = self.keypair.sign(&proof_payload(&proof));
        self.verify_owner_transfer(&proof)?;
        self.store
            .community_owner_set(community_id, &from_fp, &self.identity.fingerprint)?;
        let json = serde_json::to_string(&proof)
            .map_err(|e| json_err("não consegui serializar a prova", e))?;
        self.store.kv_set(&proof_kv(community_id), &json)?;
        self.clear_pending_in(community_id);
        self.clear_pending_out(community_id);
        let _ = self.events.send(EngineEvent::CommunityOwnerChanged {
            community_id: community_id.to_string(),
            from_fp: proof.from_fp.clone(),
            to_fp: proof.to_fp.clone(),
        });
        self.broadcast_owner_changed(community_id, &proof);
        self.broadcast_community_state(community_id);
        Ok(())
    }

    pub fn community_owner_decline(&self, community_id: &str) -> Result<()> {
        self.clear_pending_in(community_id);
        Ok(())
    }

    pub fn community_owner_pending(&self, community_id: &str) -> Option<CommunityOwnerPendingView> {
        let pending = self
            .pending_owner_in
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(community_id)
            .cloned()?;
        if crate::identity::now_ms() > pending.offer.exp_ms + ACCEPT_GRACE_MS {
            self.clear_pending_in(community_id);
            return None;
        }
        let nickname = self
            .store
            .get_peer(&pending.from_fp)
            .ok()
            .flatten()
            .map(|p| p.nickname)
            .unwrap_or_default();
        Some(CommunityOwnerPendingView {
            community_id: community_id.to_string(),
            from_fp: pending.from_fp,
            nickname,
            nonce: pending.offer.nonce,
            at_ms: pending.offer.at_ms,
            exp_ms: pending.offer.exp_ms,
        })
    }

    /// Anúncio do novo dono. Exige as duas assinaturas, o remetente == to_fp e
    /// que o dono guardado seja o from_fp (ou já o to_fp, no replay).
    pub(super) fn handle_owner_changed(
        &self,
        peer_fp: &str,
        proof: &CommunityOwnerTransfer,
    ) -> Result<()> {
        self.verify_owner_transfer(proof)?;
        if proof.to_fp != peer_fp {
            return Err(DistorrentError::Protocol(
                "só o novo dono pode anunciar a mudança de propriedade".into(),
            ));
        }
        let cid = proof.community_id.as_str();
        let Some((_, _, owner)) = self.store.get_community(cid)? else {
            return Err(DistorrentError::Protocol(
                "transferência para um servidor que eu não conheço".into(),
            ));
        };
        if owner == proof.to_fp {
            // Replay da mesma prova: nada muda.
        } else if owner == proof.from_fp {
            self.store
                .community_owner_set(cid, &proof.from_fp, &proof.to_fp)?;
        } else {
            return Err(DistorrentError::Protocol(
                "a prova não se aplica ao dono atual do servidor".into(),
            ));
        }
        let json = serde_json::to_string(proof)
            .map_err(|e| json_err("não consegui serializar a prova", e))?;
        self.store.kv_set(&proof_kv(cid), &json)?;
        self.clear_pending_in(cid);
        self.clear_pending_out(cid);
        let _ = self.events.send(EngineEvent::CommunityOwnerChanged {
            community_id: cid.to_string(),
            from_fp: proof.from_fp.clone(),
            to_fp: proof.to_fp.clone(),
        });
        Ok(())
    }

    fn broadcast_owner_changed(&self, community_id: &str, proof: &CommunityOwnerTransfer) {
        for (fp, _, _) in self.store.list_members(community_id).unwrap_or_default() {
            if fp == self.identity.fingerprint || self.link_tx(&fp).is_none() {
                continue;
            }
            self.cmd_tx
                .send(EngineCmd::SendToPeer(
                    fp,
                    SecureFrame::CommunityOwnerChanged {
                        proof: proof.clone(),
                    },
                ))
                .ok();
        }
    }
}
