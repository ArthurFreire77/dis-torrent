// Testes da Community Memory distribuída: snapshot, edição concorrente,
// lápide contra ressurreição e autorização de remetente.

use super::engine_tests_support::*;
use super::*;

fn dois_engines() -> (
    Arc<NetworkEngine>,
    Arc<NetworkEngine>,
    Vec<tempfile::TempDir>,
    String,
    String,
    String,
) {
    let (a, da) = mk_engine("MemoriaA");
    let (b, db) = mk_engine("MemoriaB");
    let a_fp = a.identity.fingerprint.clone();
    let b_fp = b.identity.fingerprint.clone();
    let cid = a
        .create_community_with_options("Guilda", &[], &CommunityCreateOptions::default())
        .unwrap();
    b.store
        .join_community(&cid, "Guilda", &a_fp, &b_fp, "B", &[])
        .unwrap();
    a.store
        .join_community(&cid, "Guilda", &a_fp, &b_fp, "B", &[])
        .unwrap();
    // O roster do membro inclui o dono quando o estado da comunidade chega;
    // aqui ele é inserido explicitamente para o teste de snapshot.
    b.store
        .join_community(&cid, "Guilda", &a_fp, &a_fp, "A", &[])
        .unwrap();
    for eng in [&a, &b] {
        let mut rules = eng.store.get_server_rules(&cid).unwrap();
        rules.moderators.push(b_fp.clone());
        eng.store.set_server_rules(&rules).unwrap();
    }
    (a, b, vec![da, db], cid, a_fp, b_fp)
}

#[test]
fn snapshot_leva_item_publico_ao_membro_e_edicao_chega_de_volta() {
    let (a, b, _dirs, cid, a_fp, b_fp) = dois_engines();
    let item = a
        .memory_item_save(&cid, &a_fp, "", "Regras", "sem spam", "regras", &[], true)
        .unwrap();

    let (items, tombs) = a.memory_snapshot_for(&cid, &b_fp).unwrap();
    assert_eq!(items.len(), 1);
    assert!(tombs.is_empty());
    let changed = b
        .memory_apply_remote(&cid, &a_fp, &b_fp, &items, &tombs)
        .unwrap();
    assert_eq!(changed, 1);
    assert_eq!(
        b.memory_get(&cid, &b_fp, &item.id).unwrap().body,
        "sem spam"
    );

    let editado = b
        .memory_item_save(
            &cid,
            &b_fp,
            &item.id,
            "Regras v2",
            "sem spam; seja gentil",
            "regras",
            &[],
            true,
        )
        .unwrap();
    let (items, tombs) = b.memory_snapshot_for(&cid, &a_fp).unwrap();
    a.memory_apply_remote(&cid, &b_fp, &a_fp, &items, &tombs)
        .unwrap();
    let no_a = a.memory_get(&cid, &a_fp, &item.id).unwrap();
    assert_eq!(no_a.version, editado.version);
    assert_eq!(no_a.body, "sem spam; seja gentil");
}

#[test]
fn edicao_concorrente_converge_e_preserva_historico() {
    let (a, b, _dirs, cid, a_fp, b_fp) = dois_engines();
    let item = a
        .memory_item_save(&cid, &a_fp, "", "Base", "v1", "cat", &[], true)
        .unwrap();
    let (items, tombs) = a.memory_snapshot_for(&cid, &b_fp).unwrap();
    b.memory_apply_remote(&cid, &a_fp, &b_fp, &items, &tombs)
        .unwrap();

    a.memory_item_save(
        &cid,
        &a_fp,
        &item.id,
        "A",
        "editado por A",
        "cat",
        &[],
        true,
    )
    .unwrap();
    b.memory_item_save(
        &cid,
        &b_fp,
        &item.id,
        "B",
        "editado por B",
        "cat",
        &[],
        true,
    )
    .unwrap();

    let (bi, bt) = b.memory_snapshot_for(&cid, &a_fp).unwrap();
    a.memory_apply_remote(&cid, &b_fp, &a_fp, &bi, &bt).unwrap();
    let (ai, at) = a.memory_snapshot_for(&cid, &b_fp).unwrap();
    b.memory_apply_remote(&cid, &a_fp, &b_fp, &ai, &at).unwrap();

    let final_a = a.memory_get(&cid, &a_fp, &item.id).unwrap();
    let final_b = b.memory_get(&cid, &b_fp, &item.id).unwrap();
    assert_eq!(final_a.title, final_b.title);
    assert_eq!(final_a.body, final_b.body);
    assert!(
        !final_a.history.is_empty(),
        "a edição perdedora fica registrada no histórico"
    );
}

#[test]
fn lapide_impede_item_antigo_de_ressuscitar() {
    let (a, b, _dirs, cid, a_fp, b_fp) = dois_engines();
    let item = a
        .memory_item_save(&cid, &a_fp, "", "Some", "apagar", "cat", &[], true)
        .unwrap();
    let (items, tombs) = a.memory_snapshot_for(&cid, &b_fp).unwrap();
    b.memory_apply_remote(&cid, &a_fp, &b_fp, &items, &tombs)
        .unwrap();
    let velho = NetworkEngine::memory_item_wire(&item);

    a.memory_item_delete(&cid, &a_fp, &item.id).unwrap();
    let (_, tombs) = a.memory_snapshot_for(&cid, &b_fp).unwrap();
    assert_eq!(tombs.len(), 1);
    b.memory_apply_remote(&cid, &a_fp, &b_fp, &[], &tombs)
        .unwrap();
    assert!(b.memory_get(&cid, &b_fp, &item.id).is_err());

    b.memory_apply_remote(&cid, &a_fp, &b_fp, &[velho], &[])
        .unwrap();
    assert!(
        b.memory_get(&cid, &b_fp, &item.id).is_err(),
        "versão antiga não vence a lápide"
    );
}

#[test]
fn remetente_sem_cargo_nao_aplica_memoria() {
    let (a, _b, _dirs, cid, _a_fp, b_fp) = dois_engines();
    let item = a
        .memory_item_save(&cid, &_a_fp, "", "T", "B", "cat", &[], true)
        .unwrap();
    let (items, tombs) = a.memory_snapshot_for(&cid, &b_fp).unwrap();
    let wire = NetworkEngine::memory_item_wire(&item);
    let r = a.memory_apply_remote(&cid, "intruso", &_a_fp, &[wire], &tombs);
    assert!(r.is_err());
    assert_eq!(items.len(), 1);
}
