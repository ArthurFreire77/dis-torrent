// Frames de calls: braços extraídos de handle_frame. O frame chega por valor, então os movimentos do match original continuam válidos.

use super::*;

/// Id de chamada aceitável: não vazio e curto. IDs gerados pelo app são
/// `call-<fp6>-<ms>`; qualquer coisa enorme é lixo e não entra no store.
fn valid_call_id(call_id: &str) -> bool {
    let n = call_id.chars().count();
    n > 0 && n <= 128
}

pub(super) async fn handle_calls(
    engine: &Arc<NetworkEngine>,
    peer_fp: &str,
    _peer_pubkey: &str,
    _peer_nick: &str,
    frame: SecureFrame,
) -> Result<()> {
    match frame {
        SecureFrame::CallInvite {
            call_id,
            kind,
            target_fp,
            group,
        } => {
            if !valid_call_id(&call_id) {
                return Err(DistorrentError::Protocol(
                    "CallInvite com call_id inválido".into(),
                ));
            }
            let kind = crate::names::sanitize_text(kind.trim(), 16);
            let kind = if kind.is_empty() {
                "voice".to_string()
            } else {
                kind
            };
            // `target_fp` vazio em versões antigas. Quando vem preenchido,
            // precisa ser eu: um convite endereçado a outra pessoa não pode
            // tocar a minha campainha.
            if !target_fp.is_empty() && target_fp != engine.identity.fingerprint {
                return Err(DistorrentError::Protocol(
                    "CallInvite endereçado a outro peer".into(),
                ));
            }
            // Já recusei/encerrei esta chamada: o retry do outro lado não pode
            // fazer a campainha tocar de novo. Responder recusa é idempotente
            // e para o loop do chamador mais rápido.
            if engine.call_was_abandoned(&call_id) {
                engine.queue_or_send_call_frame(
                    peer_fp,
                    SecureFrame::CallReject {
                        call_id,
                        reason: "chamada já encerrada".into(),
                    },
                );
                return Ok(());
            }
            // Barreira de verdade: a configuração de privacidade vale no motor,
            // não só no botão. Quem foi bloqueado recebe recusa e nada é criado.
            if !engine.incoming_call_allowed(peer_fp, group) {
                engine.queue_or_send_call_frame(
                    peer_fp,
                    SecureFrame::CallReject {
                        call_id,
                        reason: "chamadas de quem não é amigo estão desativadas nas configurações"
                            .into(),
                    },
                );
                return Ok(());
            }
            engine
                .store
                .create_call(&call_id, &kind, peer_fp, peer_fp)?;
            let ring_novo = engine.ring_is_new(&call_id, peer_fp);
            let ja_aceitei = engine
                .store
                .is_in_call(&call_id, &engine.identity.fingerprint);
            if ring_novo || !ja_aceitei {
                let _ = engine.events.send(EngineEvent::CallIncoming {
                    call_id: call_id.clone(),
                    from_fp: peer_fp.into(),
                    kind,
                });
            }
            // Já aceitei este invite antes: o CallAccept é one-shot e pode ter se
            // perdido. Reenviar aqui é idempotente e usa o retry de 6 s do
            // chamador como canal de recuperação.
            if ja_aceitei {
                engine.queue_or_send_call_frame(
                    peer_fp,
                    SecureFrame::CallAccept {
                        call_id: call_id.clone(),
                    },
                );
            }
            engine.queue_or_send_call_frame(
                peer_fp,
                SecureFrame::CallRinging {
                    call_id: call_id.clone(),
                },
            );
        }

        SecureFrame::CallRinging { call_id } => {
            if engine.call_was_abandoned(&call_id) {
                return Ok(());
            }
            if !engine.call_signal_authorized(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "CallRinging de quem não é parte da chamada".into(),
                ));
            }
            let sou_host = engine.store.get_call_host(&call_id)?.as_deref()
                == Some(engine.identity.fingerprint.as_str())
                && engine
                    .store
                    .is_in_call(&call_id, &engine.identity.fingerprint);
            let convite_em_grupo = engine
                .store
                .is_in_call(&call_id, &engine.identity.fingerprint)
                && engine.store.is_in_call(&call_id, peer_fp);
            if !sou_host && !convite_em_grupo {
                return Err(DistorrentError::Protocol(
                    "CallRinging para chamada não iniciada por mim".into(),
                ));
            }
            engine.store.join_call(&call_id, peer_fp)?;
            let _ = engine.events.send(EngineEvent::CallRingingEv {
                call_id,
                from_fp: peer_fp.into(),
            });
        }

        SecureFrame::CallAccept { call_id } => {
            if engine.call_was_abandoned(&call_id) {
                // Quem atendeu não pode ficar em "conectando" para sempre.
                engine.queue_or_send_call_frame(
                    peer_fp,
                    SecureFrame::CallEnd {
                        call_id: call_id.clone(),
                    },
                );
                return Ok(());
            }
            if !engine.call_signal_authorized(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "CallAccept de quem não é parte da chamada".into(),
                ));
            }
            let sou_host = engine.store.get_call_host(&call_id)?.as_deref()
                == Some(engine.identity.fingerprint.as_str())
                && engine
                    .store
                    .is_in_call(&call_id, &engine.identity.fingerprint);
            // Em grupo quem convida pode não ser o host: aceitar exige apenas
            // que os dois já estejam na mesma chamada do meu registro.
            let convite_em_grupo = engine
                .store
                .is_in_call(&call_id, &engine.identity.fingerprint)
                && engine.store.is_in_call(&call_id, peer_fp);
            if !sou_host && !convite_em_grupo {
                return Err(DistorrentError::Protocol(
                    "CallAccept para chamada não iniciada por mim".into(),
                ));
            }
            engine.store.join_call(&call_id, peer_fp)?;
            // Aceitou: o timeout de toque daquele alvo não vale mais.
            engine.forget_call_target(&call_id, peer_fp);
            #[cfg(target_os = "linux")]
            if !engine.voice_is_native(&call_id, peer_fp) {
                engine.native_pair_begin(&call_id, peer_fp);
            }
            let _ = engine.events.send(EngineEvent::CallAcceptedEv {
                call_id,
                from_fp: peer_fp.into(),
            });
        }

        SecureFrame::CallReject { call_id, reason } => {
            if !engine.call_signal_authorized(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "CallReject de quem não é parte da chamada".into(),
                ));
            }
            engine.forget_call_target(&call_id, peer_fp);
            // Revogação: só o host de um 1:1 sem mais ninguém sai ao ser
            // recusado. Em grupo a recusa de um convidado não derruba a sala.
            let sou_host = engine.store.get_call_host(&call_id)?.as_deref()
                == Some(engine.identity.fingerprint.as_str());
            let outros = engine
                .store
                .call_participants(&call_id)?
                .into_iter()
                .filter(|f| f != &engine.identity.fingerprint && f != peer_fp)
                .count();
            if sou_host
                && outros == 0
                && engine
                    .store
                    .is_in_call(&call_id, &engine.identity.fingerprint)
                && !engine.is_accepted_friend(peer_fp)
            {
                engine
                    .store
                    .leave_call(&call_id, &engine.identity.fingerprint)?;
            }
            let _ = engine.events.send(EngineEvent::CallRejected {
                call_id,
                from_fp: peer_fp.into(),
                reason,
            });
        }

        SecureFrame::CallEnd { call_id } => {
            // Um terceiro não derruba a chamada alheia: só participante, host
            // ou o alvo ainda tocando podem encerrar.
            if !engine.call_signal_authorized(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "CallEnd de quem não é parte da chamada".into(),
                ));
            }
            // Encerrou para mim: não reenvia offer/ringing parado na fila.
            engine.purge_pending_call(peer_fp, &call_id);
            engine.forget_call_target(&call_id, peer_fp);
            engine.store.leave_call(&call_id, peer_fp)?;
            let sozinho = engine
                .store
                .call_participants(&call_id)
                .unwrap_or_default()
                .iter()
                .filter(|f| **f != engine.identity.fingerprint)
                .count()
                == 0;
            if sozinho {
                engine.store.end_call(&call_id)?;
            }
            #[cfg(target_os = "linux")]
            if engine.voice_is_native(&call_id, peer_fp) {
                engine.voice_hangup_peer(&call_id, peer_fp);
                engine.voice_forget_peer(&call_id, peer_fp);
            }
            #[cfg(target_os = "linux")]
            engine.forget_held_peer(&call_id, peer_fp);
            let _ = engine.events.send(EngineEvent::CallEnded {
                call_id,
                from_fp: peer_fp.into(),
            });
        }

        SecureFrame::CallOffer { call_id, sdp } => {
            if !engine.call_media_signal_allowed(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "CallOffer de quem não é parte da chamada".into(),
                ));
            }
            #[cfg(target_os = "linux")]
            {
                if !engine.voice_is_native(&call_id, peer_fp) && engine.native_voice_available() {
                    engine.auto_register_voice_channel(&call_id, peer_fp);
                }
                if !engine.voice_is_native(&call_id, peer_fp) && engine.native_voice_available() {
                    if engine.hold_call_offer(&call_id, peer_fp, &sdp) {
                        return Ok(());
                    }
                }
                if engine.voice_absorb_offer(&call_id, peer_fp, &sdp).await? {
                    return Ok(());
                }
            }
            let _ = engine.events.send(EngineEvent::CallOfferEv {
                call_id,
                from_fp: peer_fp.into(),
                sdp,
            });
        }

        SecureFrame::CallAnswer { call_id, sdp } => {
            if !engine.call_media_signal_allowed(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "CallAnswer de quem não é parte da chamada".into(),
                ));
            }
            #[cfg(target_os = "linux")]
            if engine.voice_absorb_answer(&call_id, peer_fp, &sdp).await {
                return Ok(());
            }
            let _ = engine.events.send(EngineEvent::CallAnswerEv {
                call_id,
                from_fp: peer_fp.into(),
                sdp,
            });
        }

        SecureFrame::CallIce {
            call_id,
            candidate,
            mid,
        } => {
            if !engine.call_media_signal_allowed(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "CallIce de quem não é parte da chamada".into(),
                ));
            }
            #[cfg(target_os = "linux")]
            {
                if !engine.voice_is_native(&call_id, peer_fp)
                    && engine.native_voice_available()
                    && engine.hold_call_ice(&call_id, peer_fp, &candidate, &mid)
                {
                    return Ok(());
                }
                if engine
                    .voice_absorb_ice(&call_id, peer_fp, &candidate, &mid)
                    .await
                {
                    return Ok(());
                }
            }
            let _ = engine.events.send(EngineEvent::CallIceEv {
                call_id,
                from_fp: peer_fp.into(),
                candidate,
                mid,
            });
        }

        SecureFrame::SoundShareOffer { .. }
        | SecureFrame::SoundShareResponse { .. }
        | SecureFrame::SoundShareChunk { .. } => {
            let event = engine.sound_share_event(peer_fp, frame)?;
            let _ = engine.events.send(event);
        }

        SecureFrame::CallAddParticipant { call_id, fp, kind } => {
            if !valid_call_id(&call_id) {
                return Err(DistorrentError::Protocol(
                    "CallAddParticipant com call_id inválido".into(),
                ));
            }
            let kind = crate::names::sanitize_text(kind.trim(), 16);
            let fp = fp.trim().to_string();
            if fp.is_empty() || fp.chars().count() > 128 {
                return Err(DistorrentError::Protocol(
                    "CallAddParticipant com fp inválido".into(),
                ));
            }
            let estou_na_chamada = engine
                .store
                .is_in_call(&call_id, &engine.identity.fingerprint);
            if !estou_na_chamada {
                if kind.is_empty() {
                    return Err(DistorrentError::Protocol(
                        "CallAddParticipant numa chamada em que não estou".into(),
                    ));
                }
                // Convite de grupo/canal só toca quem compartilha grupo ou
                // servidor: sem isso um estranho forjava `kind` e virava toque.
                if !engine.is_social_contact(peer_fp) {
                    return Err(DistorrentError::Protocol(
                        "convite de grupo de quem não compartilha grupo/servidor".into(),
                    ));
                }
                engine
                    .store
                    .create_call(&call_id, &kind, peer_fp, peer_fp)?;
                let _ = engine.events.send(EngineEvent::CallIncoming {
                    call_id,
                    from_fp: peer_fp.into(),
                    kind,
                });
                return Ok(());
            }
            if fp != peer_fp && !engine.is_social_contact(&fp) && !engine.is_social_contact(peer_fp)
            {
                return Err(DistorrentError::Protocol(
                    "CallAddParticipant de quem não é contato".into(),
                ));
            }
            engine.store.join_call(&call_id, peer_fp)?;
            engine.store.join_call(&call_id, &fp)?;
            #[cfg(target_os = "linux")]
            if kind.is_empty() && !engine.voice_is_native(&call_id, &fp) {
                engine.native_pair_begin(&call_id, &fp);
            }
            let _ = engine.events.send(EngineEvent::CallParticipantAdded {
                call_id: call_id.clone(),
                fp,
                kind: kind.clone(),
            });
            if !kind.is_empty() {
                let _ = engine.events.send(EngineEvent::CallIncoming {
                    call_id,
                    from_fp: peer_fp.into(),
                    kind,
                });
            }
        }

        SecureFrame::CallRoom { .. } => {}

        SecureFrame::ScreenShareOffer { call_id, sdp } => {
            // Só quem está na chamada (ou o canal de voz autorizado) sinaliza tela.
            if !engine.call_signal_authorized(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "ScreenShareOffer de quem não é parte da chamada".into(),
                ));
            }
            let _ = engine.events.send(EngineEvent::ScreenShareOfferEv {
                call_id,
                from_fp: peer_fp.into(),
                sdp,
            });
        }

        SecureFrame::ScreenShareAnswer { call_id, sdp } => {
            if !engine.call_signal_authorized(&call_id, peer_fp) {
                return Err(DistorrentError::Protocol(
                    "ScreenShareAnswer de quem não é parte da chamada".into(),
                ));
            }
            let _ = engine.events.send(EngineEvent::CallAnswerEv {
                call_id,
                from_fp: peer_fp.into(),
                sdp,
            });
        }

        _ => {}
    }
    Ok(())
}
