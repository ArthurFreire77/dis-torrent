// Testes de integração do Local Community Mode no motor: frame, autoria,
// autorização de membro, ACK e merge determinístico.

use super::engine_tests_support::*;
use super::*;
use crate::local_community::LOCAL_EVENT_MAX_PAYLOAD;
use crate::protocol::LocalEventWire;

fn comunidade(e: &Arc<NetworkEngine>, peer: &str) -> String {
    let me = e.identity.fingerprint.clone();
    let cid = "c-local".to_string();
    e.store
        .create_community(&cid, "Local", &me, &[("ch1", "geral")])
        .unwrap();
    e.store
        .join_community(&cid, "Local", &me, peer, "Peer", &[])
        .unwrap();
    cid
}

fn wire(id: &str, ts: i64, author: &str, payload: &str) -> LocalEventWire {
    LocalEventWire {
        id: id.into(),
        ts,
        author_fp: author.into(),
        payload: payload.into(),
    }
}

#[tokio::test]
async fn sync_local_mescla_evento_do_membro_e_responde_ack() {
    let (e, _dir) = mk_engine("LocalSync");
    let cid = comunidade(&e, "peer-local");
    let mut cmds = e.cmd_rx.lock().unwrap().take().unwrap();

    let r = frames::handle_frame(
        &e,
        "peer-local",
        "pk",
        "Peer",
        SecureFrame::LocalCommunitySync {
            community_id: cid.clone(),
            events: vec![wire("le_abc", 100, "peer-local", "{\"kind\":\"nota\"}")],
        },
    )
    .await;
    assert!(r.is_ok());

    let guardados = e.store.local_events_list(&cid, 10).unwrap();
    assert_eq!(guardados.len(), 1);
    assert_eq!(guardados[0].payload, "{\"kind\":\"nota\"}");

    let mut ack = false;
    while let Ok(cmd) = cmds.try_recv() {
        if let EngineCmd::SendToPeer(peer, SecureFrame::LocalCommunityAck { community_id, ids }) =
            cmd
        {
            assert_eq!(peer, "peer-local");
            assert_eq!(community_id, cid);
            assert_eq!(ids, vec!["le_abc".to_string()]);
            ack = true;
        }
    }
    assert!(
        ack,
        "o receptor precisa confirmar o merge para parar o reenvio"
    );
}

#[tokio::test]
async fn sync_local_recusa_autor_forjado_e_peer_sem_vinculo() {
    let (e, _dir) = mk_engine("LocalAutoria");
    let cid = comunidade(&e, "peer-local");

    frames::handle_frame(
        &e,
        "peer-local",
        "pk",
        "Peer",
        SecureFrame::LocalCommunitySync {
            community_id: cid.clone(),
            events: vec![wire("le_forjado", 100, "outra-pessoa", "x")],
        },
    )
    .await
    .unwrap();
    assert!(e.store.local_events_list(&cid, 10).unwrap().is_empty());

    frames::handle_frame(
        &e,
        "intruso",
        "pk",
        "Intruso",
        SecureFrame::LocalCommunitySync {
            community_id: cid.clone(),
            events: vec![wire("le_intruso", 100, "intruso", "x")],
        },
    )
    .await
    .unwrap();
    assert!(e.store.local_events_list(&cid, 10).unwrap().is_empty());
}

#[tokio::test]
async fn sync_local_dedupe_replay_e_respeita_lote_e_payload() {
    let (e, _dir) = mk_engine("LocalLimites");
    let cid = comunidade(&e, "peer-local");
    let ev = wire("le_replay", 100, "peer-local", "corpo");
    for _ in 0..3 {
        frames::handle_frame(
            &e,
            "peer-local",
            "pk",
            "Peer",
            SecureFrame::LocalCommunitySync {
                community_id: cid.clone(),
                events: vec![ev.clone()],
            },
        )
        .await
        .unwrap();
    }
    assert_eq!(e.store.local_events_list(&cid, 10).unwrap().len(), 1);

    let grande = "x".repeat(LOCAL_EVENT_MAX_PAYLOAD + 1);
    frames::handle_frame(
        &e,
        "peer-local",
        "pk",
        "Peer",
        SecureFrame::LocalCommunitySync {
            community_id: cid.clone(),
            events: vec![wire("le_grande", 101, "peer-local", &grande)],
        },
    )
    .await
    .unwrap();
    let ids: Vec<String> = e
        .store
        .local_events_list(&cid, 10)
        .unwrap()
        .into_iter()
        .map(|x| x.id)
        .collect();
    assert_eq!(ids, vec!["le_replay".to_string()]);
}

#[tokio::test]
async fn ack_de_peer_marca_evento_e_para_de_reenviar() {
    let (e, _dir) = mk_engine("LocalAck");
    let cid = comunidade(&e, "peer-local");
    let me = e.identity.fingerprint.clone();
    let ev = e.store.local_event_record(&cid, &me, "conteudo").unwrap();
    assert_eq!(
        e.store
            .local_events_unsynced(&cid, "peer-local", 10)
            .unwrap()
            .len(),
        1
    );

    frames::handle_frame(
        &e,
        "peer-local",
        "pk",
        "Peer",
        SecureFrame::LocalCommunityAck {
            community_id: cid.clone(),
            ids: vec![ev.id.clone()],
        },
    )
    .await
    .unwrap();
    assert!(e
        .store
        .local_events_unsynced(&cid, "peer-local", 10)
        .unwrap()
        .is_empty());
}

#[test]
fn evento_local_exige_vinculo_de_membro() {
    let (e, _dir) = mk_engine("LocalVinculo");
    let me = e.identity.fingerprint.clone();
    e.store.create_community("c-x", "X", &me, &[]).unwrap();
    let r = e.local_event_record("c-x", "oi");
    assert!(r.is_ok(), "o dono é membro");

    e.store
        .create_community("c-y", "Y", "outro-dono", &[])
        .unwrap();
    assert!(e.local_event_record("c-y", "oi").is_err());
}
