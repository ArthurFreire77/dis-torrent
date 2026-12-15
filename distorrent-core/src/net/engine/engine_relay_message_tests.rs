// Reproduz o transporte real de DM por relay: dois motores, um relay em
// memória compartilhado, handshake e troca de Msg/Ack.

use super::*;
use crate::net::relay::MemRelay;
use crate::storage::Store;
use std::sync::Arc;

fn mk_engine(nick: &str) -> (Arc<NetworkEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = Keypair::generate();
    let e = NetworkEngine::new(store, kp, nick.to_string(), dir.path().to_path_buf());
    (e, dir)
}

async fn esperar<F: Fn() -> bool>(f: F, ms: u64) -> bool {
    let t0 = std::time::Instant::now();
    while (t0.elapsed().as_millis() as u64) < ms {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    f()
}

struct Par {
    a: Arc<NetworkEngine>,
    b: Arc<NetworkEngine>,
    _da: tempfile::TempDir,
    _db: tempfile::TempDir,
    _relay: Arc<MemRelay>,
    fp_a: String,
    fp_b: String,
}

impl Par {
    fn enfileirar_e_enviar(&self, de_a_para_b: bool, body: &str) -> String {
        let (origem, destino, nick) = if de_a_para_b {
            (&self.a, &self.b, "B")
        } else {
            (&self.b, &self.a, "A")
        };
        let conv = origem.open_dm(&destino.identity.fingerprint, nick).unwrap();
        let env = MessageEnvelope::new(&origem.keypair, &conv.id, body);
        let id = env.id.clone();
        origem.store.insert_message(&env, "out", "sending").unwrap();
        origem
            .store
            .enqueue_outbox(&id, &destino.identity.fingerprint)
            .unwrap();
        origem
            .cmd_tx
            .send(EngineCmd::SendToPeer(
                destino.identity.fingerprint.clone(),
                SecureFrame::Msg(env),
            ))
            .unwrap();
        id
    }

    fn entrega_e_ack(&self, de_a_para_b: bool, id: &str, ms: u64) -> (bool, bool) {
        let (origem, destino) = if de_a_para_b {
            (&self.a, &self.b)
        } else {
            (&self.b, &self.a)
        };
        let chegou = destino.store.message_by_id(id).ok().flatten().is_some();
        let entregue = origem
            .store
            .message_by_id(id)
            .ok()
            .flatten()
            .map(|m| m.status == "delivered")
            .unwrap_or(false);
        let _ = ms;
        (chegou, entregue)
    }

    /// Simula o restart do peer: a sessão de transporte ficou mais nova que o
    /// túnel que este lado mantém.
    fn mark_link_newer(&self, peer_fp: &str) {
        let links = self.b.links.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = links.get(peer_fp) {
            l.since_ms
                .store(crate::identity::now_ms() + 1, Ordering::SeqCst);
        }
    }
}

async fn par_online() -> Par {
    let relay = Arc::new(MemRelay::new());
    let (a, da) = mk_engine("RelayMsgA");
    let (b, db) = mk_engine("RelayMsgB");
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();

    for e in [&a, &b] {
        e.set_relay_backend(relay.clone());
        // Sem furo direto: o cenário real deste bug é peer só alcançável por
        // relay, onde o túnel é o caminho de dados.
        e.set_punch_enabled(false);
        e.start_with_discovery(false).unwrap();
    }
    // NA mesma máquina o anúncio LAN tornaria o peer alcançável direto; o
    // cenário aqui é "só relay", então o dial anunciado fica bloqueado.
    for e in [&a, &b] {
        assert!(esperar(|| e.listen_port() != 0, 5_000).await);
    }
    let lan = local_lan_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".into());
    for (de, para, porta) in [(&a, &fp_b, b.listen_port()), (&b, &fp_a, a.listen_port())] {
        let mut set = de
            .direct_maintains
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        set.insert(format!("{para}@{lan}:{porta}"));
        set.insert(format!("{para}@127.0.0.1:{porta}"));
    }
    a.store.set_friend(&fp_b, "B", "accepted").unwrap();
    b.store.set_friend(&fp_a, "A", "accepted").unwrap();
    a.cmd_tx
        .send(EngineCmd::ConnectRelay(fp_b.clone()))
        .unwrap();
    assert!(
        esperar(|| a.peer_state(&fp_b) == NetworkState::Connected, 25_000).await,
        "B deveria ficar online via relay"
    );
    Par {
        a,
        b,
        _da: da,
        _db: db,
        _relay: relay,
        fp_a,
        fp_b,
    }
}

#[test]
fn tunel_perde_um_frame_e_ainda_entrega_a_mensagem() {
    // Relays MQTT dropam/atrasam pacotes. Se um TunnelData do meio sumir, os
    // seguintes não podem ser tratados como replay: `accept()` gravava o nonce
    // antes de decifrar e o buraco envenenava toda a mensagem.
    let key = [11u8; 32];
    let sess = TunnelSession::new("peer".into(), key);
    let (n1, ct1) = sess
        .seal(
            "eu",
            "peer",
            &crate::net::vtunnel::encode_frag(7, 0, 3, b"p0"),
        )
        .unwrap();
    let (n2, ct2) = sess
        .seal(
            "eu",
            "peer",
            &crate::net::vtunnel::encode_frag(7, 1, 3, b"p1"),
        )
        .unwrap();
    let (n3, ct3) = sess
        .seal(
            "eu",
            "peer",
            &crate::net::vtunnel::encode_frag(7, 2, 3, b"p2"),
        )
        .unwrap();
    assert_eq!((n1, n2, n3), (1, 2, 3));

    assert!(sess.open("eu", "peer", n1, &ct1).is_ok());
    assert!(sess.open("eu", "peer", n3, &ct3).is_ok());
    assert!(
        sess.open("eu", "peer", n2, &ct2).is_ok(),
        "frame atrasado depois de um buraco não pode virar 'replay' e sumir"
    );
}

#[test]
fn tunel_forja_nao_envenena_o_contador() {
    // Um frame que falha a autenticação (forjado) não pode consumir nonce:
    // senão um atacante queima o contador e a mensagem legítima vira replay.
    let key = [13u8; 32];
    let sess = TunnelSession::new("peer".into(), key);
    let (n2, ct2) = sess.seal("eu", "peer", b"b").unwrap();
    let forjado = vec![0u8; ct2.len()];
    assert!(
        sess.open("eu", "peer", n2, &forjado).is_err(),
        "forjado tem de falhar"
    );
    assert!(
        sess.open("eu", "peer", n2, &ct2).is_ok(),
        "o legítimo ainda precisa entrar depois do forjado"
    );
}

#[tokio::test]
async fn dm_nos_dois_sentidos_pelo_tunel() {
    let p = par_online().await;
    p.a.tunnel_request(&p.fp_b);
    assert!(
        esperar(
            || p.a.tunnel_established(&p.fp_b) && p.b.tunnel_established(&p.fp_a),
            20_000
        )
        .await,
        "túnel deveria subir nos dois lados"
    );

    let id_ab = p.enfileirar_e_enviar(true, "a-para-b");
    assert!(
        esperar(|| p.entrega_e_ack(true, &id_ab, 0).0, 20_000).await,
        "mensagem A→B deveria chegar"
    );
    assert!(
        esperar(|| p.entrega_e_ack(true, &id_ab, 0).1, 20_000).await,
        "Ack A→B deveria voltar"
    );

    let id_ba = p.enfileirar_e_enviar(false, "b-para-a");
    assert!(
        esperar(|| p.entrega_e_ack(false, &id_ba, 0).0, 20_000).await,
        "mensagem B→A deveria chegar"
    );
    assert!(
        esperar(|| p.entrega_e_ack(false, &id_ba, 0).1, 20_000).await,
        "Ack B→A deveria voltar"
    );

    p.a.shutdown();
    p.b.shutdown();
}

#[tokio::test]
async fn tunel_orfao_nao_engole_o_ack() {
    let p = par_online().await;
    p.a.tunnel_request(&p.fp_b);
    assert!(
        esperar(
            || p.a.tunnel_established(&p.fp_b) && p.b.tunnel_established(&p.fp_a),
            20_000
        )
        .await,
        "túnel deveria subir nos dois lados"
    );

    // Lado A reiniciou: perdeu o túnel. B continua achando que ele existe.
    p.a.tunnel_drop(&p.fp_b, "teste: lado A reiniciou");
    assert!(!p.a.tunnel_established(&p.fp_b));
    assert!(p.b.tunnel_established(&p.fp_a), "B ainda acredita no túnel");
    // O restart também refez a sessão de transporte: B precisa perceber que o
    // túnel dele é mais velho que a sessão e não pode selar nada nele.
    p.mark_link_newer(&p.fp_a);
    assert!(
        !p.b.tunnel_should_carry(&p.fp_a),
        "túnel mais velho que a sessão de transporte não pode carregar frame"
    );

    let id = p.enfileirar_e_enviar(true, "depois-do-restart");
    assert!(
        esperar(|| p.entrega_e_ack(true, &id, 0).0, 20_000).await,
        "mensagem deveria chegar no B"
    );
    assert!(
        esperar(|| p.entrega_e_ack(true, &id, 0).1, 40_000).await,
        "Ack não pode ser engolido por túnel órfão do outro lado"
    );

    p.a.shutdown();
    p.b.shutdown();
}

#[tokio::test]
async fn tunel_renegocia_sozinho_e_a_mensagem_seguinte_passa() {
    let p = par_online().await;
    p.a.tunnel_request(&p.fp_b);
    assert!(
        esperar(
            || p.a.tunnel_established(&p.fp_b) && p.b.tunnel_established(&p.fp_a),
            20_000
        )
        .await,
        "túnel deveria subir nos dois lados"
    );
    let primeiro = p.a.tunnel_created_ms(&p.fp_b).unwrap();

    // Os dois lados perdem o túnel (restart/queda). A manutenção tem de repor
    // o túnel sem ninguém clicar em nada; aqui ela é chamada direto para o
    // teste não depender do ritmo do tick.
    p.a.tunnel_drop(&p.fp_b, "teste: queda");
    p.b.tunnel_drop(&p.fp_a, "teste: queda");
    assert!(!p.a.tunnel_established(&p.fp_b));
    assert!(!p.b.tunnel_established(&p.fp_a));

    assert!(
        esperar(
            || {
                p.a.tunnel_maintain(&p.fp_b);
                p.b.tunnel_maintain(&p.fp_a);
                p.a.tunnel_established(&p.fp_b) && p.b.tunnel_established(&p.fp_a)
            },
            25_000
        )
        .await,
        "a manutenção deveria renegociar o túnel"
    );
    assert!(
        p.a.tunnel_created_ms(&p.fp_b).unwrap() > primeiro,
        "o túnel renegociado precisa ser novo"
    );

    let id = p.enfileirar_e_enviar(true, "depois-da-renegociacao");
    assert!(
        esperar(|| p.entrega_e_ack(true, &id, 0).0, 20_000).await,
        "mensagem deveria chegar pelo túnel novo"
    );
    assert!(
        esperar(|| p.entrega_e_ack(true, &id, 0).1, 30_000).await,
        "Ack deveria voltar pelo túnel novo"
    );

    p.a.shutdown();
    p.b.shutdown();
}

#[test]
fn oferta_repetida_nao_derruba_o_tunel_bom() {
    // Sem runtime: aqui só a regra importa, sem renegociação concorrente.
    let (local, _d1) = mk_engine("RelayMsgLocal");
    let (peer, _d2) = mk_engine("RelayMsgPeer");
    let fp_peer = peer.identity.fingerprint.clone();

    let secret = x25519_dalek::StaticSecret::random_from_rng(rand::thread_rng());
    let mut nonce = [0u8; 16];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut nonce);
    let eph = x25519_dalek::PublicKey::from(&secret).to_bytes();
    let transcript = tunnel_transcript(
        &fp_peer,
        &eph,
        &nonce,
        &local.identity.fingerprint,
        &[0u8; 32],
        &[0u8; 16],
    );
    let sig = peer.keypair.sign(&transcript);
    let (eph_hex, nonce_hex) = (hex::encode(eph), hex::encode(nonce));

    handle_tunnel_offer(
        &local,
        &fp_peer,
        &peer.identity.pubkey_hex,
        &eph_hex,
        &nonce_hex,
        &sig,
    );
    let criado = local
        .tunnel_created_ms(&fp_peer)
        .expect("oferta válida deveria criar a sessão");

    // O relay reentrega o mesmo offer: o túnel já provado não pode cair.
    handle_tunnel_offer(
        &local,
        &fp_peer,
        &peer.identity.pubkey_hex,
        &eph_hex,
        &nonce_hex,
        &sig,
    );

    assert!(
        local.tunnel_established(&fp_peer),
        "oferta repetida não pode derrubar o túnel"
    );
    assert_eq!(
        local.tunnel_created_ms(&fp_peer),
        Some(criado),
        "a sessão existente precisa ser preservada"
    );
}

#[tokio::test]
async fn dm_alternadas_com_pings_no_tunel() {
    // Uso real: vários DMs intercalados com pings em ambas as direções.
    let p = par_online().await;
    p.a.tunnel_request(&p.fp_b);
    assert!(
        esperar(
            || p.a.tunnel_established(&p.fp_b) && p.b.tunnel_established(&p.fp_a),
            20_000
        )
        .await,
        "túnel deveria subir"
    );

    let mut pendentes: Vec<(bool, String)> = Vec::new();
    for i in 0..6 {
        let _ = p.a.tunnel_ping(&p.fp_b);
        let _ = p.b.tunnel_ping(&p.fp_a);
        let de_a = i % 2 == 0;
        let id = p.enfileirar_e_enviar(de_a, &format!("msg-{i}"));
        pendentes.push((de_a, id));
        tokio::time::sleep(Duration::from_millis(150)).await;
        let _ = p.a.tunnel_ping(&p.fp_b);
        let _ = p.b.tunnel_ping(&p.fp_a);
    }

    for (de_a, id) in &pendentes {
        assert!(
            esperar(|| p.entrega_e_ack(*de_a, id, 0).0, 25_000).await,
            "mensagem {id} deveria chegar"
        );
    }
    for (de_a, id) in &pendentes {
        assert!(
            esperar(|| p.entrega_e_ack(*de_a, id, 0).1, 30_000).await,
            "Ack de {id} deveria voltar (sentido de_a={de_a})"
        );
    }

    p.a.shutdown();
    p.b.shutdown();
}

#[tokio::test]
async fn hello_novo_nao_derruba_sessao_relay_saudavel() {
    let p = par_online().await;
    let antes = p.a.link_since_ms(&p.fp_b).expect("sessão online");
    let hello = crate::protocol::Hello {
        fp: p.fp_b.clone(),
        pubkey_hex: p.b.keypair.public_hex(),
        nickname: "RelayMsgB".into(),
        nonce: [91; 16],
        eph_pub: [92; 32],
        tcp_port: 0,
        proto_v: crate::net::transport::PROTO_V,
    };
    let body = serde_json::to_vec(&HandshakeFrame::Hello(hello)).unwrap();
    let mut frame = (body.len() as u32).to_be_bytes().to_vec();
    frame.extend_from_slice(&body);
    for raw in crate::net::relay::chunk_frame(&p.fp_b, &p.fp_a, "hello-forjado", &frame) {
        p._relay.post(&relay_topic(&p.fp_a), &raw).await.unwrap();
    }

    tokio::time::sleep(Duration::from_secs(1)).await;

    assert_eq!(p.a.peer_state(&p.fp_b), NetworkState::Connected);
    assert_eq!(
        p.a.link_since_ms(&p.fp_b),
        Some(antes),
        "um Hello ainda não autenticado não pode substituir a sessão atual"
    );
    p.a.shutdown();
    p.b.shutdown();
}
