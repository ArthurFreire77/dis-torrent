// Testes do planejador de recuperação (DI 7.8): fonte verificada, dono
// online, réplica corrompida e limites de pedido.

use super::engine_tests_support::*;
use super::*;

const CHUNK_BYTES: i64 = 256 * 1024;

fn anuncio(e: &NetworkEngine, file_id: &str, owner_fp: &str, chunks: i64) {
    e.store
        .announce_file(
            file_id,
            "antigo.bin",
            chunks * CHUNK_BYTES,
            chunks,
            "hash-do-arquivo",
            owner_fp,
            &e.identity.fingerprint,
        )
        .unwrap();
}

fn link_online(e: &Arc<NetworkEngine>, fp: &str) -> mpsc::UnboundedReceiver<(u8, SecureFrame)> {
    let (tx, rx) = mpsc::unbounded_channel();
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
    rx
}

#[test]
fn plano_prioriza_replica_verificada_online_sobre_o_dono() {
    let (e, _dir) = mk_engine("Recuperacao");
    let owner = "fp-dono";
    let verificada = "fp-replica";
    anuncio(&e, "file-antigo", owner, 4);
    e.store
        .replica_record("file-antigo", verificada, crate::identity::now_ms(), true)
        .unwrap();
    let _owner_rx = link_online(&e, owner);
    let _verificada_rx = link_online(&e, verificada);

    let plano = e.file_recovery_plan("file-antigo", &[3, 0, 1]).unwrap();
    assert!(plano.available);
    assert!(!plano.complete);
    assert_eq!(plano.checked_peers, 2);
    assert_eq!(plano.known_verified, 1);
    assert_eq!(
        plano.missing_ranges,
        vec![
            crate::recovery::RecoveryRange { start: 0, end: 1 },
            crate::recovery::RecoveryRange { start: 3, end: 3 }
        ]
    );
    assert_eq!(plano.next_cursor, Some(0));
    assert_eq!(plano.holders.len(), 2);
    assert_eq!(plano.holders[0].peer_fp, verificada);
    assert!(plano.holders[0].verified);
    assert_eq!(plano.holders[1].peer_fp, owner);
    assert!(!plano.holders[1].verified);
}

#[test]
fn plano_sem_fonte_online_nao_promete_disponibilidade() {
    let (e, _dir) = mk_engine("RecuperacaoOffline");
    let owner = "fp-dono";
    anuncio(&e, "file-antigo", owner, 2);
    e.store
        .replica_record("file-antigo", "fp-replica", crate::identity::now_ms(), true)
        .unwrap();

    let plano = e.file_recovery_plan("file-antigo", &[0, 1]).unwrap();
    assert!(!plano.available);
    assert_eq!(plano.known_verified, 1);
    assert_eq!(plano.checked_peers, 0);
    assert!(plano.holders.is_empty());
    assert!(plano
        .reason
        .as_deref()
        .unwrap_or_default()
        .contains("offline"));
}

#[test]
fn replica_corrompida_nao_entra_como_fonte() {
    let (e, _dir) = mk_engine("RecuperacaoCorrompida");
    afirma(&e);
    let plano = e.file_recovery_plan("file-antigo", &[0]).unwrap();
    assert!(!plano.available);
    assert!(plano.holders.is_empty());
    assert_eq!(plano.known_verified, 0);
}

fn afirma(e: &NetworkEngine) {
    let owner = "fp-dono";
    anuncio(e, "file-antigo", owner, 1);
    e.store
        .replica_record("file-antigo", "fp-replica", crate::identity::now_ms(), true)
        .unwrap();
    e.store
        .replica_mark_corrupted("file-antigo", "fp-replica")
        .unwrap();
}

#[test]
fn arquivo_completo_nao_e_tratado_como_ausente() {
    let (e, _dir) = mk_engine("RecuperacaoCompleta");
    anuncio(&e, "file-antigo", "fp-dono", 1);
    let plano = e.file_recovery_plan("file-antigo", &[]).unwrap();
    assert!(plano.complete);
    assert!(!plano.available);
    assert!(plano.holders.is_empty());
}

#[test]
fn arquivo_desconhecido_falha_em_vez_de_inventar_fonte() {
    let (e, _dir) = mk_engine("RecuperacaoDesconhecida");
    assert!(e.file_recovery_plan("file-sumiu", &[0]).is_err());
}

#[test]
fn pedido_recusa_peer_sem_replica_verificada() {
    let (e, _dir) = mk_engine("RecuperacaoSemReplica");
    anuncio(&e, "file-antigo", "fp-dono", 2);
    let _rx = link_online(&e, "fp-intruso");
    let erro = e
        .file_recovery_request("file-antigo", "fp-intruso", &[0])
        .unwrap_err();
    assert!(erro.to_string().contains("réplica verificada"));
}

#[test]
fn pedido_recusa_indice_fora_da_faixa_e_lote_grande() {
    let (e, _dir) = mk_engine("RecuperacaoLimites");
    let owner = "fp-dono";
    anuncio(&e, "file-antigo", owner, 2);
    let _rx = link_online(&e, owner);
    assert!(e.file_recovery_request("file-antigo", owner, &[2]).is_err());
    let grande: Vec<u32> = (0..=crate::recovery::RECOVERY_MAX_BLOCKS_PER_REQUEST as u32).collect();
    assert!(e
        .file_recovery_request("file-antigo", owner, &grande)
        .is_err());
}

#[test]
fn pedido_ao_dono_online_aceita_o_primeiro_download() {
    let (e, _dir) = mk_engine("RecuperacaoDono");
    let owner = "fp-dono";
    anuncio(&e, "file-antigo", owner, 3);
    let _rx = link_online(&e, owner);
    let enviados = e
        .file_recovery_request("file-antigo", owner, &[2, 0, 2])
        .unwrap();
    assert_eq!(enviados, 2);
    let mut cmd_rx = e
        .cmd_rx
        .lock()
        .unwrap()
        .take()
        .expect("comando do motor disponível no teste");
    let mut indices = Vec::new();
    while let Ok(cmd) = cmd_rx.try_recv() {
        match cmd {
            EngineCmd::SendToPeer(fp, SecureFrame::FileChunkRequest { file_id, index }) => {
                assert_eq!(fp, owner);
                assert_eq!(file_id, "file-antigo");
                indices.push(index);
            }
            _ => panic!("comando inesperado no pedido de recuperação"),
        }
    }
    indices.sort_unstable();
    assert_eq!(indices, vec![0, 2]);
}

#[test]
fn registro_de_mensagem_antiga_permite_plano_do_autor() {
    let (e, _dir) = mk_engine("RecuperacaoRegistro");
    let owner = "fp-autor";
    assert!(e
        .file_recovery_register(
            "file-antigo",
            "antigo.bin",
            (2 * CHUNK_BYTES) as u64,
            2,
            "hash-do-arquivo",
            owner,
        )
        .unwrap());
    let _rx = link_online(&e, owner);
    let plano = e.file_recovery_plan("file-antigo", &[0]).unwrap();
    assert!(plano.available);
    assert_eq!(plano.owner_fp, owner);
    assert_eq!(plano.holders.len(), 1);
    assert_eq!(plano.holders[0].peer_fp, owner);
    assert!(!plano.holders[0].verified);
}

#[test]
fn registro_nao_sobrescreve_arquivo_ja_conhecido() {
    let (e, _dir) = mk_engine("RecuperacaoRegistroDuplo");
    anuncio(&e, "file-antigo", "fp-dono", 2);
    assert!(!e
        .file_recovery_register(
            "file-antigo",
            "outro.bin",
            (2 * CHUNK_BYTES) as u64,
            2,
            "outro-hash",
            "fp-autor",
        )
        .unwrap());
    let (name, _, _, _, owner) = e.store.get_file("file-antigo").unwrap().unwrap();
    assert_eq!(name, "antigo.bin");
    assert_eq!(owner, "fp-dono");
}

#[test]
fn registro_recusa_metadados_incoerentes_e_o_proprio_dono() {
    let (e, _dir) = mk_engine("RecuperacaoRegistroRuim");
    assert!(e
        .file_recovery_register("file-antigo", "antigo.bin", 1024, 2, "h", "fp-autor")
        .is_err());
    assert!(e
        .file_recovery_register("file-antigo", "antigo/../x.bin", 1024, 1, "h", "fp-autor")
        .is_err());
    assert!(e
        .file_recovery_register("file-antigo", "antigo.bin", 1024, 1, "", "fp-autor")
        .is_err());
    assert!(e
        .file_recovery_register("file-antigo", "antigo.bin", 1024, 1, "h", "")
        .is_err());
    assert!(e
        .file_recovery_register("", "antigo.bin", 1024, 1, "h", "fp-autor")
        .is_err());
    // O dono local não entra no catálogo como se tivesse os bytes.
    assert!(!e
        .file_recovery_register("file-meu", "meu.bin", 1024, 1, "h", &e.identity.fingerprint,)
        .unwrap());
    assert!(e.store.get_file("file-meu").unwrap().is_none());
}

#[test]
fn pedido_para_replica_corrompida_e_recusado() {
    let (e, _dir) = mk_engine("RecuperacaoReplicaRuim");
    anuncio(&e, "file-antigo", "fp-dono", 1);
    e.store
        .replica_record("file-antigo", "fp-replica", crate::identity::now_ms(), true)
        .unwrap();
    e.store
        .replica_mark_corrupted("file-antigo", "fp-replica")
        .unwrap();
    let _rx = link_online(&e, "fp-replica");
    assert!(e
        .file_recovery_request("file-antigo", "fp-replica", &[0])
        .is_err());
}
