// Testes da transferencia de propriedade: oferta, aceite e prova assinada.

use super::*;
use crate::net::engine::engine_tests_support::mk_engine;

const CID: &str = "cid-dono";

fn add_peer(e: &Arc<NetworkEngine>, fp: &str, pubkey: &str) {
    e.store
        .upsert_peer(&crate::storage::PeerRecord {
            fp: fp.into(),
            pubkey_hex: pubkey.into(),
            nickname: format!("nick-{fp}"),
            addr: None,
            last_seen: crate::identity::now_ms(),
            origin: "teste".into(),
        })
        .unwrap();
}

fn seed(e: &Arc<NetworkEngine>, owner: &str, members: &[&str]) {
    let rows: Vec<(String, String, String)> = members
        .iter()
        .map(|fp| {
            let role = if *fp == owner { "owner" } else { "member" };
            ((*fp).to_string(), format!("nick-{fp}"), role.into())
        })
        .collect();
    e.store
        .community_full_sync(
            CID,
            "Servidor",
            owner,
            &[],
            &[],
            &[],
            &[],
            &rows,
            &(String::new(), String::new(), String::new()),
            false,
        )
        .unwrap();
}

fn connect(e: &Arc<NetworkEngine>, fp: &str) {
    let (tx, _rx) = mpsc::unbounded_channel();
    e.links.lock().unwrap().insert(
        fp.into(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: Some(tx),
            drop_notify: Notify::new(),
            via_relay: false,
            initiator: false,
            since_ms: std::sync::atomic::AtomicI64::new(crate::identity::now_ms()),
        }),
    );
}

fn take_offer(cmds: &mut mpsc::UnboundedReceiver<EngineCmd>) -> CommunityOwnerOffer {
    while let Ok(cmd) = cmds.try_recv() {
        if let EngineCmd::SendToPeer(_, SecureFrame::CommunityOwnerOffer(o)) = cmd {
            return o;
        }
    }
    panic!("oferta de propriedade não foi enfileirada");
}

fn take_changed(cmds: &mut mpsc::UnboundedReceiver<EngineCmd>) -> CommunityOwnerTransfer {
    while let Ok(cmd) = cmds.try_recv() {
        if let EngineCmd::SendToPeer(_, SecureFrame::CommunityOwnerChanged { proof }) = cmd {
            return proof;
        }
    }
    panic!("prova de propriedade não foi anunciada");
}

fn state_frame(
    owner: &str,
    proof: Option<CommunityOwnerTransfer>,
    members: &[&str],
) -> SecureFrame {
    SecureFrame::CommunityState {
        community_id: CID.into(),
        name: "Servidor".into(),
        owner_fp: owner.into(),
        channels: vec![],
        roles: vec![],
        bots: vec![],
        member_roles: vec![],
        members: members
            .iter()
            .map(|fp| ((*fp).to_string(), format!("nick-{fp}"), "member".into()))
            .collect(),
        description: String::new(),
        category: String::new(),
        icon: String::new(),
        is_public: false,
        owner_transfer: proof,
    }
}

fn sign_offer(
    a: &Arc<NetworkEngine>,
    from_fp: &str,
    to_fp: &str,
    nonce: &str,
    at_ms: i64,
    exp_ms: i64,
) -> CommunityOwnerOffer {
    let from_sig = a.keypair.sign(&crate::protocol::owner_transfer_sign_bytes(
        CID, from_fp, to_fp, nonce, at_ms, exp_ms,
    ));
    CommunityOwnerOffer {
        community_id: CID.into(),
        to_fp: to_fp.into(),
        nonce: nonce.into(),
        at_ms,
        exp_ms,
        from_sig,
    }
}

/// Roda oferta+aceite e devolve a prova, sem anunciá-la a mais ninguém.
fn valid_proof(
    a: &Arc<NetworkEngine>,
    b: &Arc<NetworkEngine>,
    fa: &str,
    fb: &str,
) -> CommunityOwnerTransfer {
    let mut cmds = a.cmd_rx.lock().unwrap().take().unwrap();
    a.community_owner_offer(CID, fb).unwrap();
    let offer = take_offer(&mut cmds);
    b.handle_owner_offer(fa, "Dono", offer).unwrap();
    b.community_owner_accept(CID).unwrap();
    serde_json::from_str(&b.store.kv_get("community_owner_proof:cid-dono").unwrap()).unwrap()
}

#[tokio::test]
async fn nao_dono_nao_transfere_propriedade() {
    let (dono, _d1) = mk_engine("Dono");
    let (membro, _d2) = mk_engine("Membro");
    let fa = dono.identity.fingerprint.clone();
    let fb = membro.identity.fingerprint.clone();
    seed(&membro, &fa, &[&fa, &fb]);
    assert!(
        membro.community_owner_offer(CID, &fa).is_err(),
        "membro não pode oferecer a propriedade"
    );
    assert!(membro.pending_owner_offers.lock().unwrap().is_empty());
}

#[test]
fn oferta_recusa_alvo_fora_e_bloqueado() {
    let (dono, _d) = mk_engine("Dono");
    let (membro, _d2) = mk_engine("Membro");
    let fa = dono.identity.fingerprint.clone();
    let fb = membro.identity.fingerprint.clone();
    seed(&dono, &fa, &[&fa, &fb]);
    connect(&dono, &fb);

    assert!(
        dono.community_owner_offer(CID, "0123456789ab").is_err(),
        "alvo fora do servidor precisa ser recusado"
    );
    dono.store.set_friend(&fb, "Membro", "blocked").unwrap();
    assert!(
        dono.community_owner_offer(CID, &fb).is_err(),
        "alvo bloqueado precisa ser recusado"
    );
    assert!(dono.pending_owner_offers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn oferta_aceite_trocam_dono_dos_dois_lados() {
    let (a, _da) = mk_engine("Dono");
    let (b, _db) = mk_engine("NovoDono");
    let fa = a.identity.fingerprint.clone();
    let fb = b.identity.fingerprint.clone();
    let pka = a.keypair.public_hex();
    let pkb = b.keypair.public_hex();
    add_peer(&b, &fa, &pka);
    add_peer(&a, &fb, &pkb);
    seed(&a, &fa, &[&fa, &fb]);
    seed(&b, &fa, &[&fa, &fb]);
    connect(&a, &fb);
    connect(&b, &fa);

    let mut cmds_a = a.cmd_rx.lock().unwrap().take().unwrap();
    a.community_owner_offer(CID, &fb).unwrap();
    let offer = take_offer(&mut cmds_a);
    assert_eq!(offer.to_fp, fb);
    assert!(a.pending_owner_offers.lock().unwrap().contains_key(CID));

    frames::handle_frame(
        &b,
        &fa,
        &pka,
        "Dono",
        SecureFrame::CommunityOwnerOffer(offer),
    )
    .await
    .unwrap();
    let pend = b.community_owner_pending(CID).expect("oferta pendente");
    assert_eq!(pend.from_fp, fa);

    let mut cmds_b = b.cmd_rx.lock().unwrap().take().unwrap();
    b.community_owner_accept(CID).unwrap();
    let comm_b = b.store.get_community(CID).unwrap().unwrap();
    assert_eq!(comm_b.2, fb);
    assert_eq!(b.store.member_role(CID, &fb).as_deref(), Some("owner"));
    assert_eq!(b.store.member_role(CID, &fa).as_deref(), Some("member"));
    assert!(b.community_owner_pending(CID).is_none());
    assert!(b.store.kv_get("community_owner_proof:cid-dono").is_some());

    let proof = take_changed(&mut cmds_b);
    frames::handle_frame(
        &a,
        &fb,
        &pkb,
        "NovoDono",
        SecureFrame::CommunityOwnerChanged { proof },
    )
    .await
    .unwrap();
    let comm_a = a.store.get_community(CID).unwrap().unwrap();
    assert_eq!(comm_a.2, fb);
    assert_eq!(a.store.member_role(CID, &fb).as_deref(), Some("owner"));
    assert_eq!(a.store.member_role(CID, &fa).as_deref(), Some("member"));
    assert!(a.pending_owner_offers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn prova_forjada_nao_troca_dono() {
    let (a, _da) = mk_engine("Dono");
    let (b, _db) = mk_engine("NovoDono");
    let fa = a.identity.fingerprint.clone();
    let fb = b.identity.fingerprint.clone();
    let pka = a.keypair.public_hex();
    let pkb = b.keypair.public_hex();
    add_peer(&a, &fb, &pkb);
    add_peer(&b, &fa, &pka);
    seed(&a, &fa, &[&fa, &fb]);
    seed(&b, &fa, &[&fa, &fb]);
    connect(&a, &fb);
    connect(&b, &fa);
    let proof = valid_proof(&a, &b, &fa, &fb);

    let mut sem_assinatura = proof.clone();
    sem_assinatura.to_sig = "00".repeat(64);
    assert!(
        frames::handle_frame(
            &a,
            &fb,
            &pkb,
            "NovoDono",
            SecureFrame::CommunityOwnerChanged {
                proof: sem_assinatura,
            },
        )
        .await
        .is_err(),
        "assinatura inválida do novo dono precisa ser recusada"
    );

    let mut adulterada = proof.clone();
    adulterada.exp_ms += 1;
    assert!(
        frames::handle_frame(
            &a,
            &fb,
            &pkb,
            "NovoDono",
            SecureFrame::CommunityOwnerChanged { proof: adulterada },
        )
        .await
        .is_err(),
        "payload adulterado precisa ser recusado"
    );

    assert!(
        frames::handle_frame(
            &a,
            "deadbeefcafe",
            &pkb,
            "Outro",
            SecureFrame::CommunityOwnerChanged { proof },
        )
        .await
        .is_err(),
        "só o novo dono autenticado pode anunciar a prova"
    );
    assert_eq!(
        a.store.get_community(CID).unwrap().unwrap().2,
        fa,
        "dono não pode mudar com prova forjada"
    );
    assert!(a.store.kv_get("community_owner_proof:cid-dono").is_none());
}

#[test]
fn oferta_expirada_e_segunda_oferta_sao_recusadas() {
    let (a, _da) = mk_engine("Dono");
    let (b, _db) = mk_engine("NovoDono");
    let (c, _dc) = mk_engine("Outro");
    let fa = a.identity.fingerprint.clone();
    let fb = b.identity.fingerprint.clone();
    let fc = c.identity.fingerprint.clone();
    let pka = a.keypair.public_hex();
    let now = crate::identity::now_ms();
    seed(&a, &fa, &[&fa, &fb, &fc]);
    seed(&b, &fa, &[&fa, &fb]);
    add_peer(&b, &fa, &pka);
    connect(&a, &fb);
    connect(&a, &fc);

    let expirada = sign_offer(
        &a,
        &fa,
        &fb,
        &NetworkEngine::rand_hex(16),
        now - 120_000,
        now - 60_000,
    );
    let err = b.handle_owner_offer(&fa, "Dono", expirada).unwrap_err();
    assert!(
        format!("{err:?}").contains("expirou"),
        "oferta expirada precisa ser recusada pelo motivo certo: {err:?}"
    );
    assert!(b.community_owner_pending(CID).is_none());

    a.community_owner_offer(CID, &fb).unwrap();
    let err = a.community_owner_offer(CID, &fc).unwrap_err();
    assert!(
        format!("{err:?}").contains("pendente"),
        "segunda oferta concorrente precisa ser recusada: {err:?}"
    );
    let mut cmds = a.cmd_rx.lock().unwrap().take().unwrap();
    let _ = take_offer(&mut cmds);

    // Simula a expiração: limpa a pendência e abre espaço para outra oferta.
    a.clear_pending_out(CID);
    a.community_owner_offer(CID, &fc).unwrap();
}

#[tokio::test]
async fn membro_offline_aceita_estado_com_prova_e_recusa_sem_prova() {
    let (a, _da) = mk_engine("Dono");
    let (b, _db) = mk_engine("NovoDono");
    let fa = a.identity.fingerprint.clone();
    let fb = b.identity.fingerprint.clone();
    let pka = a.keypair.public_hex();
    let pkb = b.keypair.public_hex();
    add_peer(&b, &fa, &pka);
    add_peer(&a, &fb, &pkb);
    seed(&a, &fa, &[&fa, &fb]);
    seed(&b, &fa, &[&fa, &fb]);
    connect(&a, &fb);
    let proof = valid_proof(&a, &b, &fa, &fb);

    let (off, _do) = mk_engine("Offline");
    let fo = off.identity.fingerprint.clone();
    add_peer(&off, &fa, &pka);
    add_peer(&off, &fb, &pkb);
    seed(&off, &fa, &[&fa, &fb, &fo]);

    frames::handle_frame(
        &off,
        &fb,
        &pkb,
        "NovoDono",
        state_frame(&fb, Some(proof), &[&fa, &fb, &fo]),
    )
    .await
    .unwrap();
    assert_eq!(off.store.get_community(CID).unwrap().unwrap().2, fb);
    assert!(
        off.store.kv_get("community_owner_proof:cid-dono").is_some(),
        "quem estava offline precisa guardar a prova"
    );

    let (off2, _do2) = mk_engine("Offline2");
    let fo2 = off2.identity.fingerprint.clone();
    add_peer(&off2, &fa, &pka);
    add_peer(&off2, &fb, &pkb);
    seed(&off2, &fa, &[&fa, &fb, &fo2]);
    assert!(
        frames::handle_frame(
            &off2,
            &fb,
            &pkb,
            "NovoDono",
            state_frame(&fb, None, &[&fa, &fb, &fo2]),
        )
        .await
        .is_err(),
        "estado sem prova não pode trocar o dono"
    );
    assert_eq!(off2.store.get_community(CID).unwrap().unwrap().2, fa);
    assert!(off2
        .store
        .kv_get("community_owner_proof:cid-dono")
        .is_none());
}

#[tokio::test]
async fn replay_da_prova_nao_corrompe_estado() {
    let (a, _da) = mk_engine("Dono");
    let (b, _db) = mk_engine("NovoDono");
    let fa = a.identity.fingerprint.clone();
    let fb = b.identity.fingerprint.clone();
    let pka = a.keypair.public_hex();
    let pkb = b.keypair.public_hex();
    add_peer(&a, &fb, &pkb);
    add_peer(&b, &fa, &pka);
    seed(&a, &fa, &[&fa, &fb]);
    seed(&b, &fa, &[&fa, &fb]);
    connect(&a, &fb);
    let proof = valid_proof(&a, &b, &fa, &fb);

    for _ in 0..2 {
        frames::handle_frame(
            &a,
            &fb,
            &pkb,
            "NovoDono",
            SecureFrame::CommunityOwnerChanged {
                proof: proof.clone(),
            },
        )
        .await
        .unwrap();
        assert_eq!(a.store.get_community(CID).unwrap().unwrap().2, fb);
        assert_eq!(a.store.member_role(CID, &fb).as_deref(), Some("owner"));
        assert_eq!(a.store.member_role(CID, &fa).as_deref(), Some("member"));
    }

    a.store
        .community_owner_set(CID, &fb, "0123456789ac")
        .unwrap();
    assert!(
        frames::handle_frame(
            &a,
            &fb,
            &pkb,
            "NovoDono",
            SecureFrame::CommunityOwnerChanged { proof },
        )
        .await
        .is_err(),
        "prova antiga não pode reverter um dono mais novo"
    );
    assert_eq!(
        a.store.get_community(CID).unwrap().unwrap().2,
        "0123456789ac"
    );
}
