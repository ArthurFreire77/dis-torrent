// Loop de comandos: conecta, mantém e derruba pares.

use super::*;

/// Sessão recém-aberta: as tentativas anteriores foram contra um link morto.
/// Dentro desta janela o flush zera o backoff e adota órfãs do restart.
const RECONNECT_RESET_WINDOW_MS: i64 = 30_000;
/// Teto por flush: centenas de mensagens enfileiradas não podem virar uma
/// rajada só no reconnect.
const OUTBOX_FLUSH_MAX: usize = 64;

fn outbox_frame(engine: &NetworkEngine, peer_fp: &str, msg_id: &str) -> Option<SecureFrame> {
    let m = match engine.store.message_by_id(msg_id).ok().flatten() {
        Some(message) => message,
        None => {
            let _ = engine.store.dequeue_outbox(msg_id);
            return None;
        }
    };
    // Só mensagem nossa e ainda não confirmada volta ao fio. Ack perdido não
    // é motivo para reenviar o que o peer já confirmou.
    if m.direction != "out" || !matches!(m.status.as_str(), "pending" | "sending" | "sent") {
        let _ = engine.store.dequeue_outbox(msg_id);
        return None;
    }
    let env = MessageEnvelope {
        id: m.id.clone(),
        conv_id: m.conv_id.clone(),
        author_fp: m.author_fp.clone(),
        body: m.body.clone(),
        ts: m.ts,
        sig: m.sig.clone(),
    };
    let kind = engine.store.outbox_kind(&m.id);
    let canal = engine.store.channel_community(&m.conv_id).ok().flatten();
    // `send_channel_message` enfileira sem `kind`; a mensagem não pode sair
    // como DM para o host. O conv_id ainda diz que é canal.
    if kind == "channel" || (kind.is_empty() && canal.is_some()) {
        let Some(community) = canal else {
            let _ = engine.store.dequeue_outbox(msg_id);
            return None;
        };
        return Some(SecureFrame::ChannelMsg {
            community_id: community,
            channel_id: m.conv_id.clone(),
            env,
            bot_id: String::new(),
        });
    }
    // A linha do outbox diz para quem vai; a conversa não pode dizer outro peer.
    match engine.store.get_conversation(&m.conv_id).ok().flatten() {
        Some(conv) if conv.kind == "dm" && conv.peer_fp == peer_fp => {}
        _ => {
            let _ = engine.store.dequeue_outbox(msg_id);
            return None;
        }
    }
    Some(SecureFrame::Msg(env))
}

/// (msg_id, peer, kind) de um frame de mensagem, para marcar o status só
/// depois de o frame entrar de fato na fila do link.
fn mensagem_do_frame(
    engine: &NetworkEngine,
    peer_fp: &str,
    frame: &SecureFrame,
) -> Option<(String, String, String)> {
    match frame {
        SecureFrame::Msg(env) => engine
            .store
            .get_conversation(&env.conv_id)
            .ok()
            .flatten()
            .map(|c| (env.id.clone(), c.peer_fp, c.kind)),
        SecureFrame::ChannelMsg { env, .. } => {
            Some((env.id.clone(), peer_fp.to_string(), "channel".into()))
        }
        _ => None,
    }
}

fn marcar_enviada(engine: &NetworkEngine, msg: &Option<(String, String, String)>) {
    let Some((msg_id, _, _)) = msg else { return };
    // "sent" é prova de que o frame foi entregue ao escritor da sessão, não de
    // presença. O Ack continua sendo a única prova de entrega.
    if engine
        .store
        .mark_message_sent_if_unacked(msg_id)
        .unwrap_or(false)
    {
        let _ = engine.events.send(EngineEvent::MessageStatus {
            msg_id: msg_id.clone(),
            status: "sent".into(),
        });
    }
}

/// O frame não entrou na fila do link: a mensagem volta para `pending` e para
/// o outbox. Um recibo terminal que chegou nesse meio-tempo vence a corrida.
fn devolver_para_fila(engine: &NetworkEngine, msg: (String, String, String)) {
    let (msg_id, peer, kind) = msg;
    let status = engine
        .store
        .message_by_id(&msg_id)
        .ok()
        .flatten()
        .map(|m| m.status)
        .unwrap_or_default();
    if status == "delivered" || status == "read" {
        let _ = engine.store.dequeue_outbox(&msg_id);
        return;
    }
    match kind.as_str() {
        "dm" => {
            let _ = engine.store.enqueue_outbox_kind(&msg_id, &peer, "dm");
        }
        "channel" if !peer.is_empty() => {
            let _ = engine.store.enqueue_outbox_kind(&msg_id, &peer, "channel");
        }
        _ => {}
    }
    let _ = engine.store.set_message_status(&msg_id, "pending");
    let _ = engine.events.send(EngineEvent::MessageStatus {
        msg_id,
        status: "pending".into(),
    });
}

pub(super) async fn command_loop(
    engine: Arc<NetworkEngine>,
    mut rx: mpsc::UnboundedReceiver<EngineCmd>,
) {
    while let Some(cmd) = rx.recv().await {
        match cmd {
            EngineCmd::ConnectTo(addr, expected_fp) => {
                let key = format!("{}@{addr}", expected_fp.as_deref().unwrap_or(""));
                let fresh = {
                    let mut set = engine
                        .direct_maintains
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if set.len() > 4096 {
                        set.clear();
                    }
                    set.insert(key)
                };
                if fresh {
                    let engine = engine.clone();
                    tokio::spawn(async move {
                        dial2::connect_and_maintain(engine, ConnTarget::Addr(addr), expected_fp)
                            .await
                    });
                }
            }
            EngineCmd::ConnectHost {
                host,
                port,
                expected_fp,
            } => {
                let key = format!("{}@{host}:{port}", expected_fp.as_deref().unwrap_or(""));
                let fresh = {
                    let mut set = engine
                        .direct_maintains
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if set.len() > 4096 {
                        set.clear();
                    }
                    set.insert(key)
                };
                if fresh {
                    let engine = engine.clone();
                    tokio::spawn(async move {
                        dial2::connect_and_maintain(
                            engine,
                            ConnTarget::Host(host, port),
                            expected_fp,
                        )
                        .await
                    });
                }
            }
            EngineCmd::ConnectRelay(fp) => {
                if !relay_allowed(&engine) && !engine.peer_relay_enabled() {
                    continue;
                }
                let fresh = engine
                    .relay_maintains
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(fp.clone());
                if fresh {
                    let engine = engine.clone();
                    tokio::spawn(async move { connect_relay_and_maintain(engine, fp).await });
                }
            }
            EngineCmd::LookupAnnounce(fp) => {
                announce_lookup_once(engine.clone(), fp);
            }
            EngineCmd::PunchDial {
                fp,
                endpoint,
                at_ms,
            } => {
                let engine = engine.clone();
                tokio::spawn(async move { punch_and_register(engine, fp, endpoint, at_ms).await });
            }
            EngineCmd::SendToPeer(fp, frame) => {
                let msg = mensagem_do_frame(&engine, &fp, &frame);
                if !matches!(
                    frame,
                    SecureFrame::TunnelOffer { .. }
                        | SecureFrame::TunnelAnswer { .. }
                        | SecureFrame::TunnelData { .. }
                ) && engine.tunnel_should_carry(&fp)
                {
                    if engine.tunnel_send_frame(&fp, &frame) {
                        marcar_enviada(&engine, &msg);
                        continue;
                    }
                }
                let link = engine
                    .links
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&fp)
                    .cloned();
                let mut entregue = false;
                let reserva = if NetworkEngine::is_call_frame(&frame) {
                    Some(frame.clone())
                } else {
                    None
                };
                if let Some(l) = link {
                    if let Some(tx) = &l.tx {
                        entregue = tx.send((frame_class(&frame), frame)).is_ok();
                    }
                }
                if entregue {
                    marcar_enviada(&engine, &msg);
                } else {
                    if let Some(msg) = msg {
                        devolver_para_fila(&engine, msg);
                    }
                    drop_link_if_dead(&engine, &fp);
                    if let Some(f) = reserva {
                        engine.enqueue_call_frame(&fp, f);
                    }
                }
            }
            EngineCmd::FlushOutbox(fp) => {
                let link_online = engine.link_tx(&fp).is_some();
                // Sessão recém-aberta: o peer que voltou não herda o backoff
                // nem o teto de tentativas de quando o link estava morto. Era
                // isso que deixava a mensagem parada por até 8 min — ou já
                // marcada `failed` — logo depois de reconectar.
                let sessao_nova = {
                    let links = engine.links.lock().unwrap_or_else(|e| e.into_inner());
                    links
                        .get(&fp)
                        .map(|l| {
                            let since = l.since_ms.load(Ordering::Relaxed);
                            since > 0
                                && crate::identity::now_ms().saturating_sub(since)
                                    <= RECONNECT_RESET_WINDOW_MS
                        })
                        .unwrap_or(false)
                };
                if sessao_nova {
                    let _ = engine.store.reset_outbox_backoff(&fp);
                    let me = engine.identity.fingerprint.as_str();
                    let _ = engine.store.adopt_orphan_pending_dms(me, &fp);
                }
                if link_online {
                    for id in engine.store.give_up_outbox(&fp).unwrap_or_default() {
                        engine.diag_update(&fp, |d| {
                            d.send_gave_up = d.send_gave_up.saturating_add(1);
                        });
                        let _ = engine.events.send(EngineEvent::MessageStatus {
                            msg_id: id,
                            status: "failed".into(),
                        });
                    }
                    let mut pending = engine.store.pending_outbox(&fp).unwrap_or_default();
                    pending.truncate(OUTBOX_FLUSH_MAX);
                    for msg_id in pending {
                        let Some(frame) = outbox_frame(&engine, &fp, &msg_id) else {
                            continue;
                        };
                        engine
                            .cmd_tx
                            .send(EngineCmd::SendToPeer(fp.clone(), frame))
                            .ok();
                        engine.store.bump_outbox(&msg_id).ok();
                    }
                }
                flush_group_to_peer(&engine, &fp);
                engine.flush_pending_reacts(&fp);
            }
        }
    }
}

#[cfg(test)]
#[path = "dial_outbox_tests.rs"]
mod dial_outbox_tests;
