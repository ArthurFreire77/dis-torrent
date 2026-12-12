// Testes do motor (declarados por #[path] em engine.rs): usam os internos
// privados do modulo, por isso moram no mesmo pai.

use super::engine_tests_support::*;
use super::*;
use crate::net::relay::MemRelay;
use crate::storage::Store;
#[tokio::test]
async fn foto_do_perfil_chega_inteira_no_outro_lado() {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

    let (a, _da) = mk_engine("perfil-foto-a");
    let (b, _db) = mk_engine("perfil-foto-b");
    let fp_a = a.identity.fingerprint.clone();

    let bytes: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
    let avatar = B64.encode(&bytes);
    assert!(
        avatar.len() < PROFILE_IMG_B64_MAX,
        "o teste precisa caber no teto"
    );

    let p = a
        .social_profile_set("Eu Mesmo", "minha bio", &avatar, "", "#5865f2")
        .unwrap();
    assert_eq!(
        p.avatar_b64, avatar,
        "o store precisa devolver a foto inteira"
    );

    match profile_frame(&p) {
        SecureFrame::ProfileSet {
            avatar_b64,
            content_hash,
            rev,
            ..
        } => {
            assert_eq!(avatar_b64, avatar, "o frame perdeu a foto");
            assert_eq!(rev, 1);
            let esperado = crate::social::profile_content_hash(
                "Eu Mesmo",
                "minha bio",
                &avatar,
                "",
                "#5865f2",
            );
            assert_eq!(content_hash, esperado);
        }
        other => panic!("frame inesperado: {other:?}"),
    }

    frames::handle_frame(&b, &fp_a, "pubkey", "Eu Mesmo", profile_frame(&p))
        .await
        .unwrap();
    let recebido = b.store.profile_get(&fp_a).unwrap();
    assert_eq!(recebido.avatar_b64, avatar, "a foto não chegou íntegra");
    assert_eq!(recebido.display_name, "Eu Mesmo");
}

#[test]
fn repeticao_normal_nao_e_spam_mas_massa_e() {
    let (e, _d) = mk_engine("spam-dup");
    let peer = "peer-spam";
    for _ in 0..5 {
        assert!(
            e.spam_gate(peer, "sim").is_ok(),
            "repetir a mesma palavra numa conversa não pode virar erro"
        );
    }
    assert!(e.spam_gate(peer, "sim").is_err(), "massa de cópias é spam");
    assert!(e.spam_gate(peer, "outra coisa").is_ok());
}

#[test]
fn conversa_rapida_com_amigo_nao_dispara_flood() {
    let (e, _d) = mk_engine("spam-flood");
    let peer = "peer-amigo";
    e.store.set_friend(peer, "Amigo", "accepted").unwrap();
    for i in 0..12 {
        assert!(
            e.spam_gate(peer, &format!("msg {i}")).is_ok(),
            "mensagem {i} de uma conversa normal foi bloqueada como flood"
        );
    }
    let estranho = "peer-estranho";
    let mut bloqueou = false;
    for i in 0..20 {
        if e.spam_gate(estranho, &format!("m{i}")).is_err() {
            bloqueou = true;
            break;
        }
    }
    assert!(
        bloqueou,
        "o teto apertado precisa continuar valendo contra abuso"
    );
}

#[tokio::test]
async fn grupo_dispensado_nao_volta_com_roster_reenviado() {
    let (e, _d) = mk_engine("grupo-nao-volta");
    let criador = "c0c0c0c00001";
    let outro_membro = "c0c0c0c00002";
    let conv = e
        .store
        .create_group_dm(
            &e.identity.fingerprint,
            &[criador.to_string(), outro_membro.to_string()],
            "Grupo que eu saí",
        )
        .unwrap();
    // O grupo foi criado por `criador`: cenário real de quem recebe e depois sai.
    e.store.group_owner_set(&conv.id, criador).unwrap();
    let membros = e.store.list_group_members(&conv.id).unwrap();
    e.store.leave_group_local(&conv.id).unwrap();
    crate::group_trash::dismiss_owned(&e.store, &conv.id, criador).unwrap();

    // Um membro comum reenvia o roster antigo — completo, comigo dentro.
    frames::handle_frame(
        &e,
        outro_membro,
        "",
        "Outro",
        SecureFrame::GroupCreated {
            conv_id: conv.id.clone(),
            title: "Grupo que eu saí".into(),
            members: membros.clone(),
            owner_fp: criador.into(),
        },
    )
    .await
    .unwrap();

    assert!(
        e.store.get_conversation(&conv.id).unwrap().is_none(),
        "roster reenviado por quem não é criador não pode ressuscitar o grupo"
    );
    assert!(
        crate::group_trash::is_dismissed(&e.store, &conv.id),
        "o bloqueio tem de continuar valendo depois do reenvio"
    );
}

#[tokio::test]
async fn roster_do_criador_NAO_ressuscita_grupo_dispensado() {
    let (e, _d) = mk_engine("grupo-volta");
    let criador = "c0c0c0c00003";
    let outro_membro = "c0c0c0c00004";
    let conv = e
        .store
        .create_group_dm(
            &e.identity.fingerprint,
            &[criador.to_string(), outro_membro.to_string()],
            "Grupo de volta",
        )
        .unwrap();
    e.store.group_owner_set(&conv.id, criador).unwrap();
    let membros = e.store.list_group_members(&conv.id).unwrap();
    e.store.leave_group_local(&conv.id).unwrap();
    crate::group_trash::dismiss_owned(&e.store, &conv.id, criador).unwrap();

    // O criador reenvia o roster ainda me incluindo: não é readição.
    frames::handle_frame(
        &e,
        criador,
        "",
        "Criador",
        SecureFrame::GroupCreated {
            conv_id: conv.id.clone(),
            title: "Grupo de volta".into(),
            members: membros.clone(),
            owner_fp: criador.into(),
        },
    )
    .await
    .unwrap();

    assert!(
        e.store.get_conversation(&conv.id).unwrap().is_none(),
        "roster reenviado não é reentrada de propósito"
    );
    assert!(
        crate::group_trash::is_dismissed(&e.store, &conv.id),
        "o bloqueio continua valendo"
    );
}

#[tokio::test]
async fn criador_me_readiciona_com_group_member_added() {
    let (e, _d) = mk_engine("grupo-readicao");
    let criador = "c0c0c0c00011";
    let eu = e.identity.fingerprint.clone();
    let conv = e
        .store
        .create_group_dm(&eu, &[criador.to_string()], "Grupo readição")
        .unwrap();
    e.store.group_owner_set(&conv.id, criador).unwrap();
    e.store.leave_group_local(&conv.id).unwrap();
    crate::group_trash::dismiss_owned(&e.store, &conv.id, criador).unwrap();

    // Add-member do dono referenciando o meu fp é readição explícita.
    frames::handle_frame(
        &e,
        criador,
        "",
        "Criador",
        SecureFrame::GroupMemberAdded {
            conv_id: conv.id.clone(),
            fp: eu.clone(),
            nickname: "eu".into(),
        },
    )
    .await
    .unwrap();

    assert!(
        !crate::group_trash::is_dismissed(&e.store, &conv.id),
        "só o criador readicionando limpa o bloqueio"
    );
}

#[test]
fn sair_do_grupo_marca_como_dispensado() {
    let (e, _d) = mk_engine("sair-dispensa");
    let criador = "c0c0c0c00005";
    let eu = e.identity.fingerprint.clone();
    let conv = e
        .store
        .create_group_dm(&eu, &[criador.to_string()], "Grupo para sair")
        .unwrap();
    // O convite veio do criador: ele é o dono, não eu (que apenas recebi).
    e.store.group_owner_set(&conv.id, criador).unwrap();
    let mut commands = e.cmd_rx.lock().unwrap().take().unwrap();

    e.group_leave(&conv.id).unwrap();

    assert!(
        e.store.get_conversation(&conv.id).unwrap().is_none(),
        "sair tem de remover a conversa local"
    );
    assert!(
        crate::group_trash::is_dismissed(&e.store, &conv.id),
        "sair sem marcar como dispensado deixava o grupo voltar no sync seguinte"
    );
    while commands.try_recv().is_ok() {}
}

/// O dono do grupo vem da tabela `group_owners`, não do primeiro membro da
/// lista. A UI adivinhava pelo primeiro membro e mostrava "Sair" para quem é
/// dono — o botão de apagar grupo nunca aparecia.
#[test]
fn dono_do_grupo_vem_do_registro_e_nao_do_primeiro_membro() {
    let (e, _d) = mk_engine("dono-grupo");
    let eu = e.identity.fingerprint.clone();
    let outro = "bbbbbbbbbbbb".to_string();
    let conv = e
        .store
        .create_group_dm(&eu, &[outro.clone()], "Nosso grupo")
        .unwrap();

    // Registro explícito diverge da ordem da lista de membros.
    e.store.group_owner_set(&conv.id, &outro).unwrap();
    assert_eq!(
        e.group_dono(&conv.id).unwrap().as_deref(),
        Some(outro.as_str()),
        "o registro manda, mesmo que eu seja o primeiro membro"
    );

    // Sem registro, cai na convenção do primeiro membro (compatibilidade).
    let conv2 = e
        .store
        .create_group_dm(&eu, &["cccccccccccc".to_string()], "Outro")
        .unwrap();
    assert_eq!(
        e.group_dono(&conv2.id).unwrap().as_deref(),
        Some(eu.as_str()),
        "sem registro, o primeiro membro é o dono"
    );
}

/// Só o dono apaga para todos. Quem não é dono precisa receber o erro certo em
/// vez de a ação "não fazer nada".
#[test]
fn so_o_dono_apaga_para_todos() {
    let (e, _d) = mk_engine("apagar-grupo");
    let eu = e.identity.fingerprint.clone();
    let dono = "d0d0d0d00007".to_string();
    let conv = e
        .store
        .create_group_dm(&eu, &[dono.clone()], "Grupo do dono")
        .unwrap();
    e.store.group_owner_set(&conv.id, &dono).unwrap();

    let erro = e.group_delete(&conv.id).unwrap_err().to_string();
    assert!(
        erro.contains("só quem criou"),
        "não-dono não pode apagar para todos: {erro}"
    );
    assert!(
        e.store.get_conversation(&conv.id).unwrap().is_some(),
        "a recusa não pode apagar a conversa local"
    );
}

/// Apagar "só para mim" funciona para qualquer membro e some localmente.
#[test]
fn apagar_so_para_mim_funciona_para_quem_nao_e_dono() {
    let (e, _d) = mk_engine("apagar-local");
    let eu = e.identity.fingerprint.clone();
    let dono = "e0e0e0e00008".to_string();
    let conv = e
        .store
        .create_group_dm(&eu, &[dono.clone()], "Grupo")
        .unwrap();
    e.store.group_owner_set(&conv.id, &dono).unwrap();

    e.group_delete_local(&conv.id).unwrap();
    assert!(
        e.store.get_conversation(&conv.id).unwrap().is_none(),
        "apagar só para mim tira a conversa deste aparelho"
    );
    assert!(
        crate::group_trash::is_dismissed(&e.store, &conv.id),
        "sem dispensar, o sync do dono recriava o grupo"
    );
}

/// Cancelar a chamada avisa quem ainda está tocando, mesmo sem aceite.
#[test]
fn call_end_avisa_o_alvo_que_ainda_nao_aceitou() {
    let (e, _d) = mk_engine("cancelar-toque");
    let alvo = peer_hex(0x55);
    e.store.set_friend(&alvo, "alvo", "accepted").unwrap();
    let call_id = e.call_invite(&alvo, "voice").unwrap();
    assert!(
        e.remembered_call_targets(&call_id)
            .iter()
            .any(|f| f == &alvo),
        "o alvo do toque precisa ficar registrado para o cancelamento"
    );
    e.call_end(&call_id).unwrap();
    let vistos: Vec<String> = e
        .pending_calls
        .lock()
        .unwrap()
        .get(&alvo)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|f| format!("{f:?}"))
        .collect();
    assert!(
        vistos.iter().any(|f| f.contains("CallReject")),
        "quem ligou desistindo precisa avisar o alvo do toque: {vistos:?}"
    );
    assert!(
        vistos.iter().any(|f| f.contains("CallEnd")),
        "e também encerrar a chamada do lado dele: {vistos:?}"
    );
    assert!(
        e.remembered_call_targets(&call_id).is_empty(),
        "depois de encerrar não sobra alvo pendente"
    );
}

#[test]
fn call_invite_registra_o_chamador_como_participante() {
    let (e, _d) = mk_engine("call-invite-parte");
    let me = e.identity.fingerprint.clone();
    let alvo = "peer-alvo";
    e.store.set_friend(alvo, "alvo", "accepted").unwrap();
    let call_id = e.call_invite(alvo, "voice").unwrap();
    assert!(
        e.store.is_in_call(&call_id, &me),
        "sem isto o gate de grupo não reconhece a própria chamada do chamador"
    );
    assert!(e.store.call_participants(&call_id).unwrap().contains(&me));
}

#[test]
fn call_invite_um_a_um_exige_amizade_aceita() {
    let (e, _d) = mk_engine("call-so-amigo");
    let alvo = peer_hex(0x77);
    let err = e.call_invite(&alvo, "voice").unwrap_err();
    assert!(
        err.to_string().contains("amigos"),
        "sem amizade aceita o motor precisa recusar o convite: {err}"
    );
    assert!(
        e.remembered_call_targets("call-inexistente").is_empty(),
        "um convite recusado não pode deixar alvo pendente"
    );

    // Pendente também não libera: apenas `accepted`.
    e.store.set_friend_request_out(&alvo, "alvo").unwrap();
    assert!(e.call_invite(&alvo, "voice").is_err(), "pendente não liga");

    e.store.accept_friend(&alvo, "alvo").unwrap();
    assert!(e.call_invite(&alvo, "voice").is_ok(), "amizade aceita liga");
}

#[test]
fn call_ring_retry_nao_contorna_a_regra_de_amizade() {
    let (e, _d) = mk_engine("ring-so-amigo");
    let alvo = peer_hex(0x88);
    assert!(
        e.call_ring_retry("call-x", &alvo, "voice").is_err(),
        "o retry não pode insistir com quem não é amigo"
    );
    e.store.accept_friend(&alvo, "alvo").unwrap();
    assert!(e.call_ring_retry("call-x", &alvo, "voice").is_ok());
}

#[test]
fn call_invite_de_estranho_nao_toca_por_padrao() {
    let (e, _d) = mk_engine("call-estranho-bloqueado");
    let estranho = peer_hex(0xab);
    assert!(
        !e.calls_from_strangers_allowed(),
        "o padrão precisa bloquear quem não é amigo"
    );
    let mut rx = e.subscribe();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &estranho,
        "pk",
        "estranho",
        SecureFrame::CallInvite {
            call_id: "call-estranho".into(),
            kind: "voice".into(),
            target_fp: e.identity.fingerprint.clone(),
            group: false,
        },
    ));
    assert!(r.is_ok(), "recusar não pode derrubar o link: {r:?}");
    let mut eventos = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        eventos.push(format!("{ev:?}"));
    }
    assert!(
        !eventos.iter().any(|ev| ev.contains("CallIncoming")),
        "estranho não pode tocar a campainha: {eventos:?}"
    );
    {
        let pend = e.pending_calls.lock().unwrap();
        let fila = pend.get(&estranho).expect("o chamador precisa ser avisado");
        assert!(
            fila.iter()
                .any(|f| matches!(f, SecureFrame::CallReject { .. })),
            "quem ligou recebe recusa explícita: {fila:?}"
        );
    }
    assert!(
        e.store.get_call_host("call-estranho").unwrap().is_none(),
        "a chamada recusada nem pode ser criada"
    );
}

#[test]
fn call_invite_de_estranho_toca_quando_liberado() {
    let (e, _d) = mk_engine("call-estranho-liberado");
    e.set_calls_from_strangers_allowed(true).unwrap();
    let estranho = peer_hex(0xac);
    let mut rx = e.subscribe();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &estranho,
        "pk",
        "estranho",
        SecureFrame::CallInvite {
            call_id: "call-liberado".into(),
            kind: "voice".into(),
            target_fp: e.identity.fingerprint.clone(),
            group: false,
        },
    ));
    assert!(r.is_ok(), "convite liberado recusado: {r:?}");
    let mut eventos = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        eventos.push(format!("{ev:?}"));
    }
    assert!(
        eventos.iter().any(|ev| ev.contains("CallIncoming")),
        "a opção ligada precisa deixar tocar: {eventos:?}"
    );
    assert_eq!(
        e.store.get_call_host("call-liberado").unwrap().as_deref(),
        Some(estranho.as_str())
    );
}

#[test]
fn call_invite_de_bloqueado_nao_toca_mesmo_liberado() {
    let (e, _d) = mk_engine("call-bloqueado-liberado");
    e.set_calls_from_strangers_allowed(true).unwrap();
    let bloqueado = peer_hex(0xae);
    e.store.set_friend(&bloqueado, "B", "blocked").unwrap();
    let mut rx = e.subscribe();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &bloqueado,
        "pk",
        "bloqueado",
        SecureFrame::CallInvite {
            call_id: "call-bloqueado".into(),
            kind: "voice".into(),
            target_fp: e.identity.fingerprint.clone(),
            group: false,
        },
    ));
    assert!(r.is_ok(), "recusar não pode derrubar o link: {r:?}");
    let mut eventos = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        eventos.push(format!("{ev:?}"));
    }
    assert!(
        !eventos.iter().any(|ev| ev.contains("CallIncoming")),
        "bloqueio vence a liberação de estranhos: {eventos:?}"
    );
    assert!(
        e.store.get_call_host("call-bloqueado").unwrap().is_none(),
        "a chamada do bloqueado nem pode ser criada"
    );
}

#[test]
fn call_offer_solto_de_estranho_continua_recusado() {
    let (e, _d) = mk_engine("call-offer-estranho");
    e.set_calls_from_strangers_allowed(true).unwrap();
    let estranho = peer_hex(0xaf);
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &estranho,
        "pk",
        "estranho",
        SecureFrame::CallOffer {
            call_id: "call-sem-sessao".into(),
            sdp: "v=0".into(),
        },
    ));
    assert!(
        r.is_err(),
        "liberar o convite não libera sinalização de chamada inexistente"
    );
}

#[test]
fn convite_de_grupo_de_estranho_nao_toca() {
    let (e, _d) = mk_engine("call-grupo-estranho");
    let estranho = peer_hex(0xad);
    let mut rx = e.subscribe();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &estranho,
        "pk",
        "estranho",
        SecureFrame::CallAddParticipant {
            call_id: "call-grupo-falso".into(),
            fp: e.identity.fingerprint.clone(),
            kind: "voice".into(),
        },
    ));
    assert!(r.is_err(), "convite de grupo forjado precisa ser recusado");
    let mut eventos = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        eventos.push(format!("{ev:?}"));
    }
    assert!(
        !eventos.iter().any(|ev| ev.contains("CallIncoming")),
        "sem grupo/servidor em comum não existe toque: {eventos:?}"
    );
}

#[test]
fn call_privacidade_persiste_no_kv() {
    let (e, _d) = mk_engine("call-privacidade-kv");
    assert!(!e.calls_from_strangers_allowed(), "padrão é bloquear");
    e.set_calls_from_strangers_allowed(true).unwrap();
    assert!(e.calls_from_strangers_allowed());
    e.set_calls_from_strangers_allowed(false).unwrap();
    assert!(!e.calls_from_strangers_allowed());
}

#[test]
fn remover_amizade_derruba_a_chamada_em_andamento() {
    let (e, _d) = mk_engine("amizade-cai-chamada");
    let alvo = peer_hex(0x99);
    e.store.accept_friend(&alvo, "alvo").unwrap();
    let call_id = e.call_invite(&alvo, "voice").unwrap();
    assert!(e.store.is_in_call(&call_id, &e.identity.fingerprint));

    e.friend_remove(&alvo).unwrap();

    assert!(
        !e.store.is_in_call(&call_id, &e.identity.fingerprint),
        "sem amizade a chamada não pode continuar de pé"
    );
    assert!(e.call_invite(&alvo, "voice").is_err(), "e não pode religar");
}

#[test]
fn is_in_call_so_vale_para_a_chamada_e_o_participante_certos() {
    let (e, _d) = mk_engine("is-in-call");
    let me = e.identity.fingerprint.clone();
    e.store.join_call("call-a", &me).unwrap();
    assert!(e.store.is_in_call("call-a", &me));
    assert!(
        !e.store.is_in_call("call-b", &me),
        "outra chamada não conta"
    );
    assert!(
        !e.store.is_in_call("call-a", "outro-fp"),
        "outro fp não é participante"
    );
}

fn peer_hex(n: u8) -> String {
    format!("{n:02x}").repeat(6)
}

#[test]
fn profile_set_nao_cria_amizade() {
    let (e, _d) = mk_engine("perfil-nao-amiga");
    let peer = peer_hex(0x11);
    perfil_block_on(frames::handle_frame(
        &e,
        &peer,
        "pk",
        "Estranho",
        SecureFrame::ProfileSet {
            display_name: "Estranho".into(),
            about: String::new(),
            avatar_b64: String::new(),
            banner_b64: String::new(),
            accent: String::new(),
            rev: 1,
            content_hash: String::new(),
            profile_theme: String::new(),
            avatar_effect: String::new(),
            decoration: String::new(),
        },
    ))
    .unwrap();
    assert_eq!(
        e.store.profile_get(&peer).unwrap().display_name,
        "Estranho",
        "perfil é aceito"
    );
    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        None,
        "receber perfil NÃO pode virar amizade"
    );
}

#[test]
fn pedido_cruzado_vira_amizade_dos_dois_lados() {
    let a = mk_engine("a").0;
    let b = mk_engine("b").0;
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();

    // Os dois pedem ao mesmo tempo; cada um recebe o pedido do outro.
    a.store.set_friend_request_out(&fp_b, "b").unwrap();
    b.store.set_friend_request_out(&fp_a, "a").unwrap();

    perfil_block_on(frames::handle_frame(
        &b,
        &fp_a,
        "pk",
        "a",
        SecureFrame::FriendRequest {
            nickname: "a".into(),
        },
    ))
    .unwrap();

    assert_eq!(
        b.store.get_friend(&fp_a).unwrap().map(|(_, s)| s),
        Some("accepted".into()),
        "quem recebeu o pedido cruzado aceita"
    );
    assert_eq!(
        a.store.get_friend(&fp_b).unwrap().map(|(_, s)| s),
        Some("pending_out".into()),
        "o outro lado só muda quando o FriendAccept chegar"
    );

    perfil_block_on(frames::handle_frame(
        &a,
        &fp_b,
        "pk",
        "b",
        SecureFrame::FriendAccept {
            nickname: "b".into(),
        },
    ))
    .unwrap();
    assert_eq!(
        a.store.get_friend(&fp_b).unwrap().map(|(_, s)| s),
        Some("accepted".into())
    );
}

#[test]
fn aceite_atrasado_nao_recria_amizade_bloqueada() {
    let (e, _d) = mk_engine("aceite-atrasado");
    let peer = peer_hex(0x22);
    e.friend_block(&peer).unwrap();
    perfil_block_on(frames::handle_frame(
        &e,
        &peer,
        "pk",
        "peer",
        SecureFrame::FriendAccept {
            nickname: "peer".into(),
        },
    ))
    .unwrap();
    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        Some("blocked".into()),
        "FriendAccept não desfaz bloqueio"
    );
}

/// Recusa de um pedido vindo de quem já me bloqueou não rebaixa o
/// bloqueio — senão um "reject" atrasado me liberava para o abuso.
#[test]
fn recusa_preserva_bloqueio_e_nao_apaga_historico() {
    let (e, _d) = mk_engine("recusa");
    let peer = peer_hex(0x33);
    e.store.set_friend_request_in(&peer, "peer").unwrap();
    perfil_block_on(frames::handle_frame(
        &e,
        &peer,
        "pk",
        "peer",
        SecureFrame::FriendReject,
    ))
    .unwrap();
    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        Some("rejected".into())
    );
    e.friend_block(&peer).unwrap();
    perfil_block_on(frames::handle_frame(
        &e,
        &peer,
        "pk",
        "peer",
        SecureFrame::FriendReject,
    ))
    .unwrap();
    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        Some("blocked".into())
    );
}

#[test]
fn remover_amigo_bloqueado_nao_desbloqueia() {
    let (e, _d) = mk_engine("remover-bloqueado");
    let peer = peer_hex(0x44);
    e.friend_block(&peer).unwrap();
    e.friend_remove(&peer).unwrap();
    assert!(
        e.store.is_blocked_fp(&peer),
        "remover não pode apagar a memória do bloqueio"
    );
}

#[test]
fn desbloquear_nao_recria_amizade() {
    let (e, _d) = mk_engine("desbloquear");
    let peer = peer_hex(0x55);
    e.friend_block(&peer).unwrap();
    e.friend_unblock(&peer).unwrap();
    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        Some("removed".into()),
        "desbloqueado volta ao neutro, não a amigo"
    );
}

/// O retry automático reenvia o MESMO perfil de pedido. Tratar todo
/// `pending_in` como "pedido cruzado" fazia a amizade nascer sem ninguém
/// clicar em Aceitar — era o bug relatado ("aceitou sozinho").
#[test]
fn pedido_repetido_nao_vira_amizade_sem_aceite() {
    let (e, _d) = mk_engine("pedido-repetido");
    let peer = peer_hex(0xab);

    for _ in 0..5 {
        perfil_block_on(frames::handle_frame(
            &e,
            &peer,
            "pk",
            "peer",
            SecureFrame::FriendRequest {
                nickname: "peer".into(),
            },
        ))
        .unwrap();
    }

    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        Some("pending_in".into()),
        "pedido repetido continua PENDENTE: quem aceita é o usuário"
    );
    assert!(
        e.friends(Some("pending_in")).iter().any(|f| f.fp == peer),
        "o pedido continua visível na lista de pendentes"
    );
}

/// Desligar solicitações não pode criar amizade nem revelar bloqueio.
#[test]
fn pedido_ignorado_com_solicitacoes_desligadas() {
    let (e, _d) = mk_engine("pedidos-desligados");
    let peer = peer_hex(0xcd);
    e.set_friend_requests_enabled(false).unwrap();
    assert!(!e.friend_requests_enabled());

    perfil_block_on(frames::handle_frame(
        &e,
        &peer,
        "pk",
        "peer",
        SecureFrame::FriendRequest {
            nickname: "peer".into(),
        },
    ))
    .unwrap();

    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        None,
        "com pedidos desligados não nasce nem solicitação pendente"
    );

    e.set_friend_requests_enabled(true).unwrap();
    assert!(e.friend_requests_enabled(), "a opção volta a ligar");
}

#[test]
fn pedido_vencido_some_das_listas() {
    let (e, d) = mk_engine("pedido-vencido");
    let peer = peer_hex(0x66);
    e.store.set_friend_request_in(&peer, "velho").unwrap();
    {
        let conn = e.store.locked();
        conn.execute(
            "UPDATE friends SET requested_at=?2 WHERE fp=?1",
            rusqlite::params![
                peer,
                crate::identity::now_ms() - crate::social::FRIEND_REQUEST_TTL_MS - 1000
            ],
        )
        .unwrap();
    }
    assert!(e.friends(Some("pending_in")).is_empty());
    drop(d);
}

#[test]
fn gate_de_tres_mensagens_e_por_direcao_e_persistente() {
    let (e, d) = mk_engine("intro");
    let peer = peer_hex(0x77);
    let conv = e.open_dm(&peer, "peer").unwrap();
    e.social_profile_set("Eu", "", "", "", "").unwrap();

    for i in 0..crate::social::DM_INTRO_LIMIT {
        let m = e.send_dm(&conv.id, &format!("oi {i}")).unwrap();
        assert!(m.id.len() > 8);
    }
    let err = e.send_dm(&conv.id, "quarta").unwrap_err().to_string();
    assert!(
        err.contains("limite"),
        "quarta mensagem tem de falhar: {err}"
    );

    // Reabrir o app/banco não devolve crédito.
    let store2 = crate::storage::Store::open(&d.path().join("distorrent.db")).unwrap();
    assert_eq!(
        store2
            .dm_intro_used(&conv.id, &e.identity.fingerprint)
            .unwrap(),
        crate::social::DM_INTRO_LIMIT
    );

    // Aceitar a amizade libera a conversa e zera o contador.
    e.store.accept_friend(&peer, "peer").unwrap();
    e.reset_dm_intro_for_peer(&peer);
    assert!(e.send_dm(&conv.id, "agora pode").is_ok());
}

#[test]
fn aceitar_amizade_zera_o_gate_da_dm() {
    let (e, _d) = mk_engine("intro-aceite");
    let peer = peer_hex(0x88);
    let conv = e.open_dm(&peer, "peer").unwrap();
    e.store.set_friend_request_in(&peer, "peer").unwrap();
    assert!(e
        .store
        .dm_intro_take(
            &conv.id,
            &e.identity.fingerprint,
            crate::social::DM_INTRO_LIMIT
        )
        .unwrap());
    e.friend_respond(&peer, true).unwrap();
    assert_eq!(
        e.store
            .dm_intro_used(&conv.id, &e.identity.fingerprint)
            .unwrap(),
        0
    );
    assert_eq!(
        e.store.get_friend(&peer).unwrap().map(|(_, s)| s),
        Some("accepted".into())
    );
}

#[test]
fn mensagem_bloqueada_nao_sai() {
    let (e, _d) = mk_engine("dm-bloqueada");
    let peer = peer_hex(0x99);
    let conv = e.open_dm(&peer, "peer").unwrap();
    e.friend_block(&peer).unwrap();
    let err = e.send_dm(&conv.id, "oi").unwrap_err().to_string();
    assert!(err.contains("bloqueado"), "{err}");
}

#[test]
fn contadores_por_membro_nao_vazam_entre_grupo() {
    let (e, _d) = mk_engine("contadores");
    let peer_a = peer_hex(0xaa);
    let peer_b = peer_hex(0xbb);
    let conv = e
        .store
        .create_group_dm(
            &e.identity.fingerprint,
            &[peer_a.clone(), peer_b.clone()],
            "g",
        )
        .unwrap();
    // Autoria do OUTRO membro: a própria mensagem nunca conta como não lida para quem a escreveu.
    let msg = crate::protocol::MessageEnvelope::new(&e.keypair, &conv.id, "oi");
    let mut recebida = msg.clone();
    recebida.author_fp = peer_a.clone();
    e.store.insert_message(&recebida, "in", "ok").unwrap();

    let me = &e.identity.fingerprint;
    assert_eq!(e.store.unread_count_for(&conv.id, me).unwrap(), 1);
    e.store.conv_read_set(&conv.id, me, recebida.ts).unwrap();
    assert_eq!(e.store.unread_count_for(&conv.id, me).unwrap(), 0);
    assert_eq!(
        e.store.unread_count_for(&conv.id, &peer_b).unwrap(),
        1,
        "a leitura de um membro não marca para o outro"
    );
}

#[test]
fn mencao_e_registrada_por_destinatario() {
    let (e, _d) = mk_engine("mencoes");
    let alvo = peer_hex(0xcc);
    let autor = peer_hex(0xcc + 1);
    let meu = e.identity.fingerprint.clone();
    let conv = e
        .store
        .create_group_dm(&meu, &[alvo.clone(), autor.clone()], "g")
        .unwrap();
    let body = format!("oi @{alvo} e @{meu}");
    let mut msg = crate::protocol::MessageEnvelope::new(&e.keypair, &conv.id, &body);
    msg.author_fp = autor;
    e.store.insert_message(&msg, "in", "ok").unwrap();
    for t in e.store.mention_targets(&body) {
        e.store.mention_add(&msg.id, &conv.id, &t).unwrap();
    }
    assert_eq!(e.store.unread_mentions_for(&meu).unwrap(), 1);
    assert_eq!(e.store.unread_mentions_for(&alvo).unwrap(), 1);
    e.store.conv_read_set(&conv.id, &meu, msg.ts).unwrap();
    assert_eq!(e.store.unread_mentions_for(&meu).unwrap(), 0);
}

#[test]
fn busca_unread_respeita_cursor_por_conversa() {
    let (e, _d) = mk_engine("busca-unread");
    let peer = peer_hex(0xd0);
    let conv = e.open_dm(&peer, "peer").unwrap();
    let mut antes = crate::protocol::MessageEnvelope::new(&e.keypair, &conv.id, "antiga");
    antes.ts = 1_000;
    antes.author_fp = peer.clone();
    let mut depois = crate::protocol::MessageEnvelope::new(&e.keypair, &conv.id, "nova");
    depois.ts = 2_000;
    depois.author_fp = peer.clone();
    e.store.insert_message(&antes, "in", "ok").unwrap();
    e.store.insert_message(&depois, "in", "ok").unwrap();

    let mut q = crate::social::SearchQuery {
        has: "unread".into(),
        me: e.identity.fingerprint.clone(),
        ..Default::default()
    };
    assert_eq!(e.store.message_search(&q).unwrap().len(), 2);

    e.store
        .conv_read_set(&conv.id, &e.identity.fingerprint, antes.ts)
        .unwrap();
    let hits = e.store.message_search(&q).unwrap();
    assert_eq!(hits.len(), 1, "só a mensagem posterior ao cursor");
    assert_eq!(hits[0].id, depois.id);

    q.has.clear();
    q.text = "antiga".into();
    assert_eq!(
        e.store.message_search(&q).unwrap().len(),
        1,
        "busca textual continua enxergando o histórico lido"
    );
}

#[test]
fn mensagem_de_amigo_com_conversa_apagada_recria_a_dm_nao_um_grupo() {
    let (e, _d) = mk_engine("dm-apagada");
    // Peer real: a assinatura é verificada contra a pubkey da sessão.
    let kp_amigo = Keypair::generate();
    let amigo = kp_amigo.fingerprint();
    e.store.accept_friend(&amigo, "amigo").unwrap();
    let conv = e.open_dm(&amigo, "amigo").unwrap();
    // Usuário apaga a conversa local; a amizade continua.
    e.store.delete_conversation(&conv.id).unwrap();
    assert!(e.store.get_conversation(&conv.id).unwrap().is_none());

    let env = crate::protocol::MessageEnvelope::new(&kp_amigo, &conv.id, "oi");
    perfil_block_on(frames::handle_frame(
        &e,
        &amigo,
        &kp_amigo.public_hex(),
        "amigo",
        SecureFrame::Msg(env),
    ))
    .unwrap();

    let recriada = e
        .store
        .get_conversation(&conv.id)
        .unwrap()
        .expect("DM volta");
    assert_eq!(recriada.kind, "dm", "não pode virar grupo de 1 pessoa");
}

#[test]
fn grupo_so_e_gerenciado_pelo_criador() {
    let (e, _d) = mk_engine("dono-grupo");
    let outro = peer_hex(0xdd);
    let conv = e
        .store
        .create_group_dm(&e.identity.fingerprint, &[outro.clone()], "g")
        .unwrap();
    // O dono é quem criou (eu), não o primeiro do roster ordenado. Um membro comum tentando reescrever o grupo tem de ser ignorado.
    let r = frames::handle_frame(
        &e,
        &outro,
        "pk",
        "outro",
        SecureFrame::GroupCreated {
            conv_id: conv.id.clone(),
            title: "sequestrado".into(),
            members: vec![(outro.clone(), "outro".into())],
            owner_fp: outro.clone(),
        },
    );
    assert!(perfil_block_on(r).is_ok());
    assert_ne!(
        e.store.get_conversation(&conv.id).unwrap().unwrap().title,
        "sequestrado"
    );
}

#[test]
fn forward_de_canal_exige_host_e_membro() {
    let (e, _d) = mk_engine("forward-guard");
    let estranho = peer_hex(0xee);
    let env = crate::protocol::MessageEnvelope::new(&e.keypair, "canal-alheio", "x");
    // Sem canal no banco, o frame cai no ramo de "contato": um desconhecido não pode injetar mensagem.
    let r = frames::handle_frame(
        &e,
        &estranho,
        "pk",
        "estranho",
        SecureFrame::Forward {
            conv_id: "conv".into(),
            channel_id: String::new(),
            env,
            from_label: "label".into(),
        },
    );
    assert!(perfil_block_on(r).is_err());
}

#[test]
fn adicionar_participante_exige_estar_na_chamada() {
    let (e, _d) = mk_engine("call-add-guard");
    let amigo = peer_hex(0xef);
    e.store.accept_friend(&amigo, "amigo").unwrap();
    let r = frames::handle_frame(
        &e,
        &amigo,
        "pk",
        "amigo",
        SecureFrame::CallAddParticipant {
            call_id: "call-inexistente".into(),
            fp: peer_hex(0xf0),
            kind: String::new(),
        },
    );
    assert!(
        perfil_block_on(r).is_err(),
        "sem estar na chamada, ninguém adiciona participante"
    );
}

#[test]
fn convite_adicional_de_grupo_vira_toque_no_receptor() {
    let (e, _d) = mk_engine("call-add-invite");
    let convidante = peer_hex(0xf2);
    e.store
        .create_group_dm(
            &e.identity.fingerprint,
            std::slice::from_ref(&convidante),
            "Grupo do convite",
        )
        .unwrap();
    let call_id = "call-grupo-convite";
    let mut rx = e.subscribe();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &convidante,
        "pk",
        "convidante",
        SecureFrame::CallAddParticipant {
            call_id: call_id.into(),
            fp: e.identity.fingerprint.clone(),
            kind: "voice".into(),
        },
    ));
    assert!(r.is_ok(), "convite adicional de grupo recusado: {r:?}");
    assert_eq!(
        e.store.get_call_host(call_id).unwrap().as_deref(),
        Some(convidante.as_str()),
        "o convite registra quem tocou para autorizar offer/ICE pré-aceite"
    );
    assert!(
        !e.store.is_in_call(call_id, &e.identity.fingerprint),
        "registrar o convite não pode valer como aceite"
    );
    let mut eventos = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        eventos.push(format!("{ev:?}"));
    }
    assert!(
        eventos.iter().any(|ev| ev.contains("CallIncoming")),
        "o convite precisa tocar a campainha: {eventos:?}"
    );
}

#[test]
fn aceite_de_grupo_vale_para_quem_convidou_mesmo_sem_ser_host() {
    let (e, _d) = mk_engine("call-accept-group");
    let host = peer_hex(0xf3);
    let convidado = peer_hex(0xf4);
    let estranho = peer_hex(0xf5);
    let call_id = "call-grupo-aceite";
    e.store
        .create_call(call_id, "voice", "conv", &host)
        .unwrap();
    e.store.join_call(call_id, &e.identity.fingerprint).unwrap();
    e.store.join_call(call_id, &convidado).unwrap();
    let mut rx = e.subscribe();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &convidado,
        "pk",
        "convidado",
        SecureFrame::CallAccept {
            call_id: call_id.into(),
        },
    ));
    assert!(r.is_ok(), "aceite do convidado em grupo recusado: {r:?}");
    let mut eventos = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        eventos.push(format!("{ev:?}"));
    }
    assert!(
        eventos.iter().any(|ev| ev.contains("CallAcceptedEv")),
        "quem convidou precisa saber do aceite: {eventos:?}"
    );

    let r = perfil_block_on(frames::handle_frame(
        &e,
        &estranho,
        "pk",
        "estranho",
        SecureFrame::CallAccept {
            call_id: call_id.into(),
        },
    ));
    assert!(
        r.is_err(),
        "aceite de quem não é host nem está na chamada tem de ser recusado"
    );
}

#[test]
fn convite_adicional_com_kind_sai_como_call_invite_de_grupo() {
    let (e, _d) = mk_engine("call-add-kind");
    let alvo = peer_hex(0xf6);
    let call_id = "call-kind";
    e.store
        .create_call(call_id, "voice", &alvo, &e.identity.fingerprint)
        .unwrap();
    e.store.join_call(call_id, &e.identity.fingerprint).unwrap();
    e.call_add_participant(&alvo, call_id, &alvo, "voice")
        .unwrap();
    let pend = e.pending_calls.lock().unwrap();
    let frames = pend.get(&alvo).expect("convite enfileirado para o alvo");
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, SecureFrame::CallInvite { group: true, .. })),
        "convite adicional precisa tocar como CallInvite de grupo: {frames:?}"
    );
    assert!(
        !frames
            .iter()
            .any(|f| matches!(f, SecureFrame::CallAddParticipant { kind, .. } if !kind.is_empty())),
        "CallAddParticipant com kind não é canal de convite"
    );
}

#[test]
fn convite_de_grupo_exige_chamada_ativa() {
    let (e, _d) = mk_engine("call-group-guard");
    let alvo = peer_hex(0xf7);
    e.store
        .create_group_dm(
            &e.identity.fingerprint,
            std::slice::from_ref(&alvo),
            "Grupo",
        )
        .unwrap();
    let call_id = "call-guard";
    assert!(
        e.call_add_participant(&alvo, call_id, &alvo, "voice")
            .is_err(),
        "sem chamada ativa ninguém é convidado"
    );
    assert!(
        e.call_ring_retry_ctx(call_id, &alvo, "voice", true)
            .is_err(),
        "retry de grupo sem chamada ativa também é recusado"
    );
    e.store
        .create_call(call_id, "voice", &alvo, &e.identity.fingerprint)
        .unwrap();
    e.store.join_call(call_id, &e.identity.fingerprint).unwrap();
    assert!(
        e.call_ring_retry_ctx(call_id, &alvo, "voice", true).is_ok(),
        "com chamada ativa e contato do grupo o retry passa"
    );
}

#[test]
fn recusa_de_convidado_nao_derruba_o_host_do_grupo() {
    let (e, _d) = mk_engine("call-reject-grupo");
    let eu = e.identity.fingerprint.clone();
    let convidado = peer_hex(0xfa);
    let outro = peer_hex(0xfb);
    let call_id = "call-grupo-recusa";
    e.store.create_call(call_id, "voice", "conv", &eu).unwrap();
    e.store.join_call(call_id, &eu).unwrap();
    e.store.join_call(call_id, &convidado).unwrap();
    e.store.join_call(call_id, &outro).unwrap();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &convidado,
        "pk",
        "convidado",
        SecureFrame::CallReject {
            call_id: call_id.into(),
            reason: "ocupado".into(),
        },
    ));
    assert!(r.is_ok(), "recusa em grupo não pode falhar: {r:?}");
    assert!(
        e.store.is_in_call(call_id, &eu),
        "um convidado recusando não pode tirar o host da sala"
    );
    assert!(
        e.store.is_in_call(call_id, &outro),
        "quem já estava na sala continua nela"
    );

    let alvo = peer_hex(0xfc);
    let um = "call-um-a-um-recusa";
    e.store.create_call(um, "voice", &alvo, &eu).unwrap();
    e.store.join_call(um, &eu).unwrap();
    let r = perfil_block_on(frames::handle_frame(
        &e,
        &alvo,
        "pk",
        "alvo",
        SecureFrame::CallReject {
            call_id: um.into(),
            reason: "ocupado".into(),
        },
    ));
    assert!(r.is_ok());
    assert!(
        !e.store.is_in_call(um, &eu),
        "no 1:1 recusado o chamador sai da chamada"
    );
}

#[test]
fn recusar_toque_repetido_nao_encerra_chamada_ativa() {
    let (e, _d) = mk_engine("call-reject-ativo");
    let eu = e.identity.fingerprint.clone();
    let call_id = "call-ativa";
    e.store.create_call(call_id, "voice", "conv", &eu).unwrap();
    e.store.join_call(call_id, &eu).unwrap();
    e.call_reject(call_id, &peer_hex(0xfd), "ocupado").unwrap();
    assert!(
        e.store.is_in_call(call_id, &eu),
        "recusar um toque não pode encerrar a chamada em que já estou"
    );
}

#[test]
fn banir_exige_alvo_membro_e_nao_o_proprio() {
    let (e, _d) = mk_engine("ban-guard");
    let meu = e.identity.fingerprint.clone();
    let outsider = peer_hex(0xf1);
    // Eu sou o dono do servidor; recebo um ban de mim mesmo (frame forjado
    // por um peer que se diz dono não passa, mas o alvo tem de ser válido).
    e.store
        .create_community("cid1", "Servidor", &meu, &[])
        .unwrap();
    let r = frames::handle_frame(
        &e,
        &meu,
        "pk",
        "eu",
        SecureFrame::MemberBan {
            community_id: "cid1".into(),
            target_fp: outsider,
            until_ms: 0,
            reason: String::new(),
        },
    );
    assert!(
        perfil_block_on(r).is_err(),
        "banir quem não é membro tem de falhar"
    );
}

/// Fluxo completo com dois motores reais: pedido de A, aviso em B,
/// aceite em B e confirmação em A. Cada passo usa o MESMO frame que o
/// transporte usaria, então uma quebra de simetria aparece aqui.
#[tokio::test]
async fn ciclo_de_amizade_entre_dois_motores_termina_igual_nos_dois() {
    let (a, _da) = mk_engine("amizade-a");
    let (b, _db) = mk_engine("amizade-b");
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();

    let outcome = a.friend_request(&fp_b).unwrap();
    assert_eq!(outcome, FriendOutcome::QueuedOffline, "sem link: enfileira");
    assert_eq!(
        a.store.get_friend(&fp_b).unwrap().map(|(_, s)| s),
        Some("pending_out".into())
    );

    // O pedido chega em B (o transporte entregaria este frame).
    frames::handle_frame(
        &b,
        &fp_a,
        "pk-a",
        "a",
        SecureFrame::FriendRequest {
            nickname: "a".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        b.store.get_friend(&fp_a).unwrap().map(|(_, s)| s),
        Some("pending_in".into())
    );

    // B aceita pelo comando local (que também emite o FriendAccept).
    b.friend_respond(&fp_a, true).unwrap();
    assert_eq!(
        b.store.get_friend(&fp_a).unwrap().map(|(_, s)| s),
        Some("accepted".into())
    );

    // O aceite chega em A.
    frames::handle_frame(
        &a,
        &fp_b,
        "pk-b",
        "b",
        SecureFrame::FriendAccept {
            nickname: "b".into(),
        },
    )
    .await
    .unwrap();

    for (quem, e, peer) in [("a", &a, &fp_b), ("b", &b, &fp_a)] {
        assert_eq!(
            e.store.get_friend(peer).unwrap().map(|(_, s)| s),
            Some("accepted".into()),
            "{quem} precisa terminar como amigo"
        );
    }
}

/// Remover de um lado chega ao outro e os dois terminam sem amizade.
#[tokio::test]
async fn remocao_propaga_e_nao_deixa_amizade_unilateral() {
    let (a, _da) = mk_engine("rm-a");
    let (b, _db) = mk_engine("rm-b");
    let fp_a = a.identity.fingerprint.clone();
    let fp_b = b.identity.fingerprint.clone();
    a.store.accept_friend(&fp_b, "b").unwrap();
    b.store.accept_friend(&fp_a, "a").unwrap();

    a.friend_remove(&fp_b).unwrap();
    frames::handle_frame(&b, &fp_a, "pk-a", "a", SecureFrame::FriendRemove)
        .await
        .unwrap();

    for (quem, e, peer) in [("a", &a, &fp_b), ("b", &b, &fp_a)] {
        assert!(
            !matches!(
                e.store.get_friend(peer).unwrap().map(|(_, s)| s),
                Some(s) if s == "accepted"
            ),
            "{quem} não pode continuar amigo depois da remoção"
        );
    }
}

fn seed_community_for_state(
    e: &Arc<NetworkEngine>,
    cid: &str,
    owner: &str,
    members: &[&str],
    is_public: bool,
) {
    let rows: Vec<(String, String, String)> = members
        .iter()
        .map(|fp| (fp.to_string(), format!("nick-{fp}"), "member".into()))
        .collect();
    e.store
        .community_full_sync(
            cid,
            "Servidor de teste",
            owner,
            &[],
            &[],
            &[],
            &[],
            &rows,
            &(String::new(), String::new(), String::new()),
            is_public,
        )
        .unwrap();
}

fn malicious_state(owner: &str) -> SecureFrame {
    SecureFrame::CommunityState {
        community_id: "cid-estado".into(),
        name: "Dominado".into(),
        owner_fp: owner.into(),
        channels: vec![crate::storage::ChannelMetaRow {
            id: "ch-evil".into(),
            name: "pwn".into(),
            topic: String::new(),
            category: "CANAIS DE TEXTO".into(),
            kind: "text".into(),
            position: 0,
        }],
        roles: vec![crate::storage::RoleRow {
            id: "role-evil".into(),
            community_id: "cid-estado".into(),
            name: "Deus".into(),
            color: "#ff0000".into(),
            permissions: crate::moderation::PERM_BAN | crate::moderation::PERM_MUTE,
            hoist: true,
            mentionable: false,
            position: 0,
        }],
        bots: vec![crate::storage::BotRow {
            id: "bot-evil".into(),
            community_id: "cid-estado".into(),
            name: "bot".into(),
            discriminator: "0001".into(),
            avatar: String::new(),
            role_id: None,
            token: "token-roubado".into(),
            online: true,
            owner_fp: "atacante".into(),
            created_at: 0,
            config: String::new(),
            perms: crate::moderation::PERM_ALL,
            webhook_secret: "segredo".into(),
        }],
        member_roles: vec![("atacante".into(), vec!["role-evil".into()])],
        members: vec![("atacante".into(), "Atacante".into(), "member".into())],
        description: "invadido".into(),
        category: "x".into(),
        icon: "y".into(),
        is_public: true,
        owner_transfer: None,
    }
}

#[tokio::test]
async fn membro_nao_sobrescreve_estado_do_servidor() {
    let (e, _dir) = mk_engine("EstadoVitima");
    let me = e.identity.fingerprint.clone();
    let owner = "owner-estado";
    seed_community_for_state(&e, "cid-estado", owner, &[owner, &me, "atacante"], false);

    frames::handle_frame(
        &e,
        "atacante",
        "pk-atacante",
        "Atacante",
        malicious_state(owner),
    )
    .await
    .unwrap();

    assert_eq!(
        e.store.get_community("cid-estado").unwrap().unwrap().1,
        "Servidor de teste",
        "membro não renomeia o servidor"
    );
    assert!(!e.store.community_is_public("cid-estado").unwrap());
    assert!(e.store.channel_rows("cid-estado").unwrap().is_empty());
    assert!(e.store.roles_list("cid-estado").unwrap().is_empty());
    assert!(e.store.bots_list("cid-estado").unwrap().is_empty());
    assert!(e
        .store
        .member_roles_list("cid-estado", "atacante")
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn dono_continua_sincronizando_estado() {
    let (e, _dir) = mk_engine("EstadoDono");
    let owner = "owner-estado";
    seed_community_for_state(&e, "cid-estado", owner, &[owner, "peer-membro"], false);

    frames::handle_frame(&e, owner, "pk-dono", "Dono", malicious_state(owner))
        .await
        .unwrap();

    assert_eq!(
        e.store.get_community("cid-estado").unwrap().unwrap().1,
        "Dominado"
    );
    assert!(e.store.community_is_public("cid-estado").unwrap());
    assert_eq!(e.store.channel_rows("cid-estado").unwrap().len(), 1);
    assert_eq!(e.store.roles_list("cid-estado").unwrap().len(), 1);
    assert_eq!(e.store.bots_list("cid-estado").unwrap().len(), 1);
}

#[tokio::test]
async fn membro_nao_aceita_entrada_publica() {
    let (e, _dir) = mk_engine("EntradaPublica");
    let me = e.identity.fingerprint.clone();
    let owner = "owner-publico";
    seed_community_for_state(&e, "cid-pub", owner, &[owner, &me], true);
    let mut cmds = e.cmd_rx.lock().unwrap().take().unwrap();

    let r = frames::handle_frame(
        &e,
        "novato",
        "pk-novato",
        "Novato",
        SecureFrame::JoinCommunity {
            community_id: "cid-pub".into(),
            token: String::new(),
        },
    )
    .await;

    assert!(r.is_err(), "membro não pode aceitar entrada pública");
    assert!(e.store.member_role("cid-pub", "novato").is_none());
    assert!(
        cmds.try_recv().is_err(),
        "entrada recusada não envia estado a ninguém"
    );
}

#[tokio::test]
async fn dono_aceita_entrada_publica() {
    let (e, _dir) = mk_engine("HostPublico");
    let me = e.identity.fingerprint.clone();
    seed_community_for_state(&e, "cid-pub", &me, &[&me], true);

    frames::handle_frame(
        &e,
        "novato",
        "pk-novato",
        "Novato",
        SecureFrame::JoinCommunity {
            community_id: "cid-pub".into(),
            token: String::new(),
        },
    )
    .await
    .unwrap();

    assert_eq!(
        e.store.member_role("cid-pub", "novato").as_deref(),
        Some("member")
    );
}

#[tokio::test]
async fn peer_exchange_sem_vinculo_nao_injeta_endereco() {
    let (e, _dir) = mk_engine("PexGuard");
    let mut cmds = e.cmd_rx.lock().unwrap().take().unwrap();
    let kp = crate::identity::Keypair::generate();
    let fp = kp.fingerprint();
    let record = || crate::storage::PeerRecord {
        fp: fp.clone(),
        pubkey_hex: kp.public_hex(),
        nickname: "Injetado".into(),
        addr: Some("203.0.113.9:45901".into()),
        last_seen: 0,
        origin: "pex".into(),
    };

    frames::handle_frame(
        &e,
        "estranho",
        "pk-estranho",
        "Estranho",
        SecureFrame::PeerExchange {
            peers: vec![record()],
        },
    )
    .await
    .unwrap();

    assert!(
        e.store.get_peer(&fp).unwrap().is_none(),
        "sem vínculo social não grava peer"
    );
    while let Ok(cmd) = cmds.try_recv() {
        assert!(
            !matches!(cmd, EngineCmd::ConnectTo(..)),
            "sem vínculo não disca endereço injetado"
        );
    }

    e.store
        .set_friend("estranho", "Estranho", "accepted")
        .unwrap();
    frames::handle_frame(
        &e,
        "estranho",
        "pk-estranho",
        "Estranho",
        SecureFrame::PeerExchange {
            peers: vec![record()],
        },
    )
    .await
    .unwrap();

    assert!(
        e.store.get_peer(&fp).unwrap().is_some(),
        "contato social pode trocar peers"
    );
}

#[tokio::test]
async fn flood_de_file_announce_e_barrado_antes_de_gravar() {
    let (e, _dir) = mk_engine("FloodArquivos");
    let mut cfg = e.netlimiter.limits();
    cfg.file_announce_per_peer_10s = 10;
    cfg.file_announce_burst = 2;
    cfg.file_announce_global_10s = 100;
    cfg.file_announce_global_burst = 100;
    e.netlimiter.reconfigure(cfg);

    for i in 0..3 {
        let r = frames::handle_frame(
            &e,
            "peer-flood",
            "pk-flood",
            "Flood",
            SecureFrame::FileAnnounce {
                file_id: format!("f{i}"),
                name: "a.bin".into(),
                size: 10,
                chunks: 1,
                hash: "h".into(),
                chunk_hashes: None,
                community_id: String::new(),
            },
        )
        .await;
        if i < 2 {
            assert!(r.is_ok(), "anúncio dentro do burst deve ser aceito");
        } else {
            assert!(r.is_err(), "anúncio acima do burst deve ser recusado");
        }
    }
    assert_eq!(
        e.store.count_files_owned_by("peer-flood").unwrap(),
        2,
        "o descartado não pode chegar ao banco"
    );
}

#[tokio::test]
async fn poda_periodica_remove_anuncio_vencido_e_preserva_proprio() {
    let (e, _dir) = mk_engine("PodaArquivos");
    let me = e.identity.fingerprint.clone();
    e.store
        .announce_file("own", "own.bin", 1, 1, "h", &me, &me)
        .unwrap();
    e.store
        .announce_file("velho", "velho.bin", 1, 1, "h", "peer-off", &me)
        .unwrap();
    e.store
        .locked()
        .execute(
            "UPDATE files SET created_at=1 WHERE file_id IN ('own','velho')",
            [],
        )
        .unwrap();

    e.prune_storage_guard();

    assert!(
        e.store.get_file("own").unwrap().is_some(),
        "poda não pode apagar arquivo do próprio usuário"
    );
    assert!(
        e.store.get_file("velho").unwrap().is_none(),
        "anúncio remoto sem renovação expira"
    );
}

#[test]
fn punch_usa_porta_tcp_e_nao_a_porta_udp_do_stun() {
    let stun: std::net::SocketAddr = "203.0.113.9:40000".parse().unwrap();
    assert_eq!(
        punch_endpoint_for(None, 50000, 41000, Some(stun)).as_deref(),
        Some("203.0.113.9:50000")
    );
    assert_eq!(
        punch_endpoint_for(None, 0, 41000, Some(stun)).as_deref(),
        Some("203.0.113.9:41000")
    );
    assert!(punch_endpoint_for(None, 0, 41000, None).is_none());
    assert_eq!(
        punch_endpoint_for(Some("198.51.100.7:60000".into()), 50000, 41000, None).as_deref(),
        Some("198.51.100.7:60000")
    );
}

#[tokio::test]
async fn anuncio_de_file_id_alheio_nao_troca_dono_nem_emite_evento() {
    let (e, _dir) = mk_engine("DonoArquivo");
    let me = e.identity.fingerprint.clone();
    e.store
        .announce_file("f-alheio", "meu.bin", 10, 1, "h", &me, &me)
        .unwrap();
    let mut events = e.subscribe();

    frames::handle_frame(
        &e,
        "peer-intruso",
        "pk",
        "Intruso",
        SecureFrame::FileAnnounce {
            file_id: "f-alheio".into(),
            name: "outro.bin".into(),
            size: 10,
            chunks: 1,
            hash: "h".into(),
            chunk_hashes: None,
            community_id: String::new(),
        },
    )
    .await
    .unwrap();

    let (name, _, _, _, owner) = e.store.get_file("f-alheio").unwrap().unwrap();
    assert_eq!(owner, me, "dono da linha não pode ser trocado");
    assert_eq!(name, "meu.bin", "nome local não pode ser sobrescrito");
    while let Ok(ev) = events.try_recv() {
        assert!(
            !matches!(ev, EngineEvent::FileAnnounceEv { file_id, .. } if file_id == "f-alheio"),
            "anúncio rejeitado não pode chegar ao frontend"
        );
    }
}

#[tokio::test]
async fn anuncio_vazio_nao_aceita_milhoes_de_blocos() {
    let (e, _dir) = mk_engine("VazioBlocos");
    let r = frames::handle_frame(
        &e,
        "peer-vazio",
        "pk",
        "Vazio",
        SecureFrame::FileAnnounce {
            file_id: "vazio".into(),
            name: "vazio.bin".into(),
            size: 0,
            chunks: 2_000_000,
            hash: "h".into(),
            chunk_hashes: None,
            community_id: String::new(),
        },
    )
    .await;
    assert!(r.is_err(), "tamanho zero deve recusar chunks > 1");
    assert!(e.store.get_file("vazio").unwrap().is_none());
}

#[test]
fn anuncio_extrai_endpoints_sem_fingerprint() {
    let raw = r#"{"lan":"192.168.0.5:4000","addr":"203.0.113.7:5000","nickname":"x"}"#;
    let out = announce_endpoints(raw);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].to_string(), "192.168.0.5:4000");
    assert_eq!(out[1].to_string(), "203.0.113.7:5000");
    assert!(announce_endpoints("{}").is_empty());
    assert!(announce_endpoints(r#"{"lan":"null","addr":null}"#).is_empty());
    assert!(announce_endpoints("não é json").is_empty());
}

fn link_online(e: &Arc<NetworkEngine>, fp: &str) {
    e.links.lock().unwrap().insert(
        fp.into(),
        Arc::new(PeerLink {
            state: StdMutex::new(PeerLinkState::Online),
            tx: None,
            drop_notify: Notify::new(),
            via_relay: false,
            initiator: false,
            since_ms: std::sync::atomic::AtomicI64::new(crate::identity::now_ms()),
        }),
    );
}

#[test]
fn reanuncio_rotaciona_lote_e_so_marca_quem_enfileirou() {
    let (e, _dir) = mk_engine("ReanuncioLote");
    let me = e.identity.fingerprint.clone();
    let total = REANNOUNCE_BATCH + 5;
    for i in 0..total {
        e.store
            .announce_file(&format!("f{i}"), "f.bin", 10, 1, "h", &me, &me)
            .unwrap();
    }
    link_online(&e, "peer-lote");
    let mut cmds = e.cmd_rx.lock().unwrap().take().unwrap();

    e.reannounce_files();
    let mut enviados = 0;
    while let Ok(cmd) = cmds.try_recv() {
        if matches!(
            cmd,
            EngineCmd::SendToPeer(_, SecureFrame::FileAnnounce { .. })
        ) {
            enviados += 1;
        }
    }
    assert_eq!(
        enviados, REANNOUNCE_BATCH,
        "um ciclo nao pode despejar a biblioteca inteira"
    );
    let pendentes = e.store.my_seed_files_batch(&me, 10_000, i64::MAX).unwrap();
    assert_eq!(
        pendentes.iter().filter(|f| f.5 == 0).count(),
        total - REANNOUNCE_BATCH,
        "so quem entrou na fila pode marcar seeded_at"
    );

    e.reannounce_files();
    let mut restantes = 0;
    while let Ok(cmd) = cmds.try_recv() {
        if matches!(
            cmd,
            EngineCmd::SendToPeer(_, SecureFrame::FileAnnounce { .. })
        ) {
            restantes += 1;
        }
    }
    assert_eq!(restantes, total - REANNOUNCE_BATCH, "o lote seguinte roda");
}

#[test]
fn reanuncio_nao_marca_seed_com_fila_fechada() {
    let (e, _dir) = mk_engine("ReanuncioSemFila");
    let me = e.identity.fingerprint.clone();
    e.store
        .announce_file("f", "f.bin", 10, 1, "h", &me, &me)
        .unwrap();
    link_online(&e, "peer-fila");
    drop(e.cmd_rx.lock().unwrap().take().unwrap());

    e.reannounce_files();

    let lote = e.store.my_seed_files_batch(&me, 10, i64::MAX).unwrap();
    assert_eq!(lote.len(), 1);
    assert_eq!(
        lote[0].5, 0,
        "sem enfileirar, o proximo ciclo tenta de novo"
    );
}

#[test]
fn flush_ao_conectar_limita_lote_e_rotaciona() {
    let (e, _dir) = mk_engine("FlushLote");
    let me = e.identity.fingerprint.clone();
    let total = FLUSH_BATCH + 3;
    for i in 0..total {
        e.store
            .announce_file(&format!("f{i}"), "f.bin", 10, 1, "h", &me, &me)
            .unwrap();
    }
    let mut cmds = e.cmd_rx.lock().unwrap().take().unwrap();

    e.flush_files_to("peer-flush");
    let mut enviados = 0;
    while let Ok(cmd) = cmds.try_recv() {
        if matches!(
            cmd,
            EngineCmd::SendToPeer(_, SecureFrame::FileAnnounce { .. })
        ) {
            enviados += 1;
        }
    }
    assert_eq!(enviados, FLUSH_BATCH);
    let pendentes = e.store.my_seed_files_batch(&me, 10_000, i64::MAX).unwrap();
    assert_eq!(
        pendentes.iter().filter(|f| f.5 == 0).count(),
        3,
        "o restante fica para os proximos ciclos"
    );

    e.flush_files_to("outro-peer");
    let mut restantes = 0;
    while let Ok(cmd) = cmds.try_recv() {
        if matches!(
            cmd,
            EngineCmd::SendToPeer(_, SecureFrame::FileAnnounce { .. })
        ) {
            restantes += 1;
        }
    }
    assert_eq!(restantes, 3, "o lote seguinte alcanca quem sobrou");
}
