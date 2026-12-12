use std::sync::Arc;

use distorrent_core::net::engine::{CommunityCreateOptions, NetworkEngine};
use distorrent_core::storage::Store;
use tempfile::TempDir;

fn engine_for(nick: &str) -> (Arc<NetworkEngine>, Arc<Store>, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("distorrent.db")).unwrap());
    let kp = distorrent_core::identity::Keypair::generate();
    let engine = NetworkEngine::new(
        store.clone(),
        kp.clone(),
        nick.to_string(),
        dir.path().to_path_buf(),
    );
    (engine, store, dir)
}

fn base_opts() -> CommunityCreateOptions {
    CommunityCreateOptions {
        description: "memória de testes".into(),
        category: String::new(),
        icon: "📘".into(),
        rules_text: String::new(),
        channels_meta: vec![],
        roles: vec![],
        is_public: false,
    }
}

/// Devolve (engine, store, owner_fp, community_id, tempdir).
fn comunidade() -> (Arc<NetworkEngine>, Arc<Store>, String, String, TempDir) {
    let (eng, st, dir) = engine_for("Alice");
    let cid = eng
        .create_community_with_options("Guilda", &[], &base_opts())
        .unwrap();
    let owner = st.get_community(&cid).unwrap().unwrap().2;
    (eng, st, owner, cid, dir)
}

/// O tipo de retorno vive em módulo privado do crate: a macro evita nomeá-lo.
macro_rules! save {
    ($eng:expr, $cid:expr, $fp:expr, $title:expr, $body:expr, $public:expr) => {
        $eng.memory_item_save($cid, $fp, "", $title, $body, "regras", &[], $public)
    };
}

#[test]
fn owner_cria_edita_e_le_com_historico() {
    let (eng, _st, owner, cid, _d) = comunidade();
    let item = save!(&eng, &cid, &owner, "Regras do servidor", "sem spam", true).unwrap();
    assert_eq!(item.version, 1);
    assert!(item.public);

    let editado = eng
        .memory_item_save(
            &cid,
            &owner,
            &item.id,
            "Regras do servidor v2",
            "sem spam; respeite",
            "regras",
            &[],
            true,
        )
        .unwrap();
    assert_eq!(editado.version, 2);
    assert_eq!(editado.history.len(), 1);
    assert_eq!(editado.history[0].title, "Regras do servidor");
    assert_eq!(editado.history[0].version, 1);
    assert_eq!(editado.history[0].edited_by, owner);

    let lido = eng.memory_get(&cid, &owner, &item.id).unwrap();
    assert_eq!(lido.body, "sem spam; respeite");
    let hist = eng.memory_history(&cid, &owner, &item.id).unwrap();
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].body, "sem spam");
}

#[test]
fn membro_le_so_publico_e_privado_nao_vaza() {
    let (eng, st, owner, cid, _d) = comunidade();
    st.upsert_member(&cid, "bob_fp", "Bob", "member").unwrap();
    let pub1 = save!(&eng, &cid, &owner, "Tutorial público", "passo 1", true).unwrap();
    let priv1 = save!(&eng, &cid, &owner, "Nota privada", "interna", false).unwrap();

    // Dono vê tudo.
    let page = eng.memory_list(&cid, &owner, "", "", None, "", 50).unwrap();
    assert_eq!(page.total, 2);

    // Membro vê só o público; o privado não existe para ele.
    let page = eng
        .memory_list(&cid, "bob_fp", "", "", None, "", 50)
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, pub1.id);

    assert!(eng.memory_get(&cid, "bob_fp", &priv1.id).is_err());
    assert!(eng.memory_history(&cid, "bob_fp", &priv1.id).is_err());
    assert!(eng.memory_get(&cid, "bob_fp", &pub1.id).is_ok());
}

#[test]
fn autor_sem_cargo_ainda_le_o_proprio_privado_mas_nao_o_alheio() {
    let (eng, _st, owner, cid, _d) = comunidade();
    let meu = save!(&eng, &cid, &owner, "Rascunho do dono", "x", false).unwrap();
    let outro = save!(&eng, &cid, &owner, "Nota do mod", "y", false).unwrap();
    // Autor aqui é o dono; o caso relevante é a regra author_fp == actor,
    // exercitada com um segundo autor que perde o cargo de moderador.
    let (_a, _b) = (&meu, &outro);

    let (eng2, st2, owner2, cid2, _d2) = comunidade();
    st2.upsert_member(&cid2, "mod_fp", "Mod", "member").unwrap();
    let mut rules = eng2.server_rules_get(&cid2).unwrap();
    rules.moderators = vec!["mod_fp".into()];
    eng2.server_rules_set(rules).unwrap();
    let dele = save!(&eng2, &cid2, "mod_fp", "Privado do mod", "z", false).unwrap();
    let do_dono = save!(&eng2, &cid2, &owner2, "Privado do dono", "w", false).unwrap();

    let mut rules = eng2.server_rules_get(&cid2).unwrap();
    rules.moderators = vec![];
    eng2.server_rules_set(rules).unwrap();

    // Sem cargo, virou membro comum: continua lendo o PRÓPRIO privado...
    assert!(eng2.memory_get(&cid2, "mod_fp", &dele.id).is_ok());
    // ...mas não lê o privado alheio nem edita.
    assert!(eng2.memory_get(&cid2, "mod_fp", &do_dono.id).is_err());
    assert!(eng2
        .memory_item_save(&cid2, "mod_fp", &do_dono.id, "x", "y", "", &[], false)
        .is_err());
}

#[test]
fn membro_comum_nao_gerencia() {
    let (eng, st, owner, cid, _d) = comunidade();
    st.upsert_member(&cid, "bob_fp", "Bob", "member").unwrap();
    let item = save!(&eng, &cid, &owner, "Regra", "conteúdo", true).unwrap();

    assert!(
        eng.memory_item_save(&cid, "bob_fp", "", "T", "b", "", &[], true)
            .is_err(),
        "membro não cria"
    );

    assert!(
        eng.memory_item_save(&cid, "bob_fp", &item.id, "T", "b", "", &[], true)
            .is_err(),
        "membro não edita"
    );

    assert!(
        eng.memory_item_delete(&cid, "bob_fp", &item.id).is_err(),
        "membro não exclui"
    );

    assert!(
        eng.memory_get(&cid, &owner, &item.id).is_ok(),
        "item intacto"
    );
}

#[test]
fn moderador_gerencia() {
    let (eng, st, owner, cid, _d) = comunidade();
    st.upsert_member(&cid, "mod_fp", "Mod", "member").unwrap();
    let mut rules = eng.server_rules_get(&cid).unwrap();
    rules.moderators = vec!["mod_fp".into()];
    eng.server_rules_set(rules).unwrap();

    let item = eng
        .memory_item_save(
            &cid,
            "mod_fp",
            "",
            "Aviso do mod",
            "ok",
            "avisos",
            &[],
            true,
        )
        .unwrap();
    assert_eq!(item.author_fp, "mod_fp");

    let edit = eng
        .memory_item_save(
            &cid,
            "mod_fp",
            &item.id,
            "Aviso do mod 2",
            "ok",
            "avisos",
            &[],
            true,
        )
        .unwrap();
    assert_eq!(edit.version, 2);

    eng.memory_item_delete(&cid, "mod_fp", &item.id).unwrap();
    assert!(eng.memory_get(&cid, &owner, &item.id).is_err());
}

#[test]
fn estranho_nao_le_nada() {
    let (eng, _st, owner, cid, _d) = comunidade();
    save!(&eng, &cid, &owner, "Público", "conteúdo", true).unwrap();

    assert!(eng
        .memory_list(&cid, "mallory_fp", "", "", None, "", 50)
        .is_err());
    let page = eng.memory_list(&cid, &owner, "", "", None, "", 50).unwrap();
    let id = page.items[0].id.clone();
    assert!(
        eng.memory_get(&cid, "mallory_fp", &id).is_err(),
        "não membro não lê nem público"
    );
}

#[test]
fn limites_de_tamanho_links_e_quantidade() {
    let (eng, _st, owner, cid, _d) = comunidade();

    let longo = "a".repeat(121);
    assert!(
        save!(&eng, &cid, &owner, &longo, "b", true).is_err(),
        "título 121"
    );

    let corpo = "b".repeat(8_001);
    assert!(
        save!(&eng, &cid, &owner, "ok", &corpo, true).is_err(),
        "corpo 8001"
    );

    let cat = "c".repeat(41);
    assert!(
        eng.memory_item_save(&cid, &owner, "", "ok", "b", &cat, &[], true)
            .is_err(),
        "categoria 41"
    );

    // 17 links para itens distintos estoura o teto de 16.
    let mut alvos: Vec<String> = vec![];
    for i in 0..17 {
        let it = save!(&eng, &cid, &owner, &format!("alvo {i}"), "b", true).unwrap();
        alvos.push(it.id);
    }
    assert!(
        eng.memory_item_save(&cid, &owner, "", "ok", "b", "", &alvos, true)
            .is_err(),
        "17 links"
    );

    assert!(
        eng.memory_item_save(
            &cid,
            &owner,
            "",
            "ok",
            "b",
            "",
            &["inexistente".into()],
            true
        )
        .is_err(),
        "link inexistente"
    );

    let alvo0 = alvos[0].clone();
    assert!(
        eng.memory_item_save(&cid, &owner, &alvo0, "ok", "b", "", &[alvo0.clone()], true)
            .is_err(),
        "auto-link"
    );

    // Teto de 200 itens: já há 17; cria o resto e recusa a 201ª.
    for i in 0..(200 - 17) {
        let r = save!(&eng, &cid, &owner, &format!("item {i}"), "b", true);
        assert!(r.is_ok(), "item {i} deveria caber");
    }
    assert!(
        save!(&eng, &cid, &owner, "um a mais", "b", true).is_err(),
        "201ª recusada"
    );
}

#[test]
fn corrupcao_do_kv_nao_derruba_e_se_recupera() {
    let (eng, st, owner, cid, _d) = comunidade();
    save!(&eng, &cid, &owner, "Original", "conteúdo", true).unwrap();
    let key = format!("community_memory:{cid}");

    st.kv_set(&key, "{isto nao e json").unwrap();
    let page = eng.memory_list(&cid, &owner, "", "", None, "", 50).unwrap();
    assert_eq!(page.total, 0, "lixo vira documento vazio, sem pânico");

    st.kv_set(
        &key,
        r#"{"schema":1,"items":[{"id":"x","community_id":"cid","title":"","body":"b","category":"","links":[],"author_fp":"a","created_at":1,"updated_at":1,"version":1,"public":true,"history":[]}]}"#,
    )
    .unwrap();
    let page = eng.memory_list(&cid, &owner, "", "", None, "", 50).unwrap();
    assert_eq!(page.total, 0, "item sem título é descartado");

    let item = save!(&eng, &cid, &owner, "Recuperado", "novo", true).unwrap();
    let page = eng.memory_list(&cid, &owner, "", "", None, "", 50).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, item.id);
}

#[test]
fn paginacao_por_cursor_percorre_tudo_sem_duplicar() {
    let (eng, _st, owner, cid, _d) = comunidade();
    let mut ids = vec![];
    for i in 0..5 {
        let it = save!(&eng, &cid, &owner, &format!("item {i}"), "b", true).unwrap();
        ids.push(it.id);
    }
    ids.sort();

    let mut vistos: Vec<String> = vec![];
    let mut ts: Option<i64> = None;
    let mut cur = String::new();
    let mut paginas = 0;
    loop {
        let page = eng.memory_list(&cid, &owner, "", "", ts, &cur, 2).unwrap();
        assert_eq!(page.total, 5, "total não muda com a paginação");
        for it in &page.items {
            vistos.push(it.id.clone());
        }
        paginas += 1;
        match page.next_cursor_ts {
            Some(t) => {
                ts = Some(t);
                cur = page.next_cursor_id.clone();
            }
            None => break,
        }
        assert!(paginas < 10, "paginação não pode entrar em loop");
    }
    vistos.sort();
    assert_eq!(vistos, ids, "cursor percorre tudo, sem repetir");
    assert_eq!(paginas, 3, "5 itens com limite 2 = 3 páginas");
}

#[test]
fn busca_e_filtro_por_categoria() {
    let (eng, _st, owner, cid, _d) = comunidade();
    save!(&eng, &cid, &owner, "Regras do servidor", "sem spam", true).unwrap();
    let t = eng
        .memory_item_save(
            &cid,
            &owner,
            "",
            "Tutorial de entrada",
            "como entrar",
            "tutoriais",
            &[],
            true,
        )
        .unwrap();

    let page = eng
        .memory_list(&cid, &owner, "spam", "", None, "", 50)
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].category, "regras");

    let page = eng
        .memory_list(&cid, &owner, "", "tutoriais", None, "", 50)
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, t.id);

    let page = eng
        .memory_list(&cid, &owner, "", "inexistente", None, "", 50)
        .unwrap();
    assert_eq!(page.total, 0);

    let cats = eng.memory_categories(&cid, &owner).unwrap();
    assert_eq!(cats.len(), 2);
    assert_eq!(cats[0].0, "regras");
    assert_eq!(cats[0].1, 1);
}

#[test]
fn sanitizacao_remove_html_executavel_e_controle() {
    let (eng, _st, owner, cid, _d) = comunidade();
    let item = save!(
        &eng,
        &cid,
        &owner,
        "<b>Título</b>",
        "<SCRIPT>alert(1)</SCRIPT> texto javascript:alert(2) normal",
        true
    )
    .unwrap();
    assert!(!item.title.contains('<'), "título sem <");
    let low = item.body.to_ascii_lowercase();
    assert!(!low.contains("<script"), "corpo sem <script");
    assert!(!low.contains("</script"), "corpo sem </script");
    assert!(!low.contains("javascript:"), "corpo sem javascript:");
    assert!(low.contains("texto"), "conteúdo legítimo permanece");

    let item2 = save!(
        &eng,
        &cid,
        &owner,
        "Ctrl \u{0}\u{7}limpo",
        "linha1\nlinha2",
        true
    )
    .unwrap();
    assert!(!item2.title.contains('\u{0}'));
    assert!(
        item2.body.contains('\n'),
        "quebra de linha legítima permanece"
    );
}

#[test]
fn delete_remove_item_e_limpa_links_alheios() {
    let (eng, _st, owner, cid, _d) = comunidade();
    let a = save!(&eng, &cid, &owner, "Item A", "conteúdo", true).unwrap();
    let b = eng
        .memory_item_save(
            &cid,
            &owner,
            "",
            "Item B",
            "ver A",
            "geral",
            &[a.id.clone()],
            true,
        )
        .unwrap();
    assert_eq!(b.links, vec![a.id.clone()]);

    eng.memory_item_delete(&cid, &owner, &a.id).unwrap();
    let b2 = eng.memory_get(&cid, &owner, &b.id).unwrap();
    assert!(
        b2.links.is_empty(),
        "link pendurado é limpo ao excluir o alvo"
    );
    assert!(
        eng.memory_item_delete(&cid, &owner, &a.id).is_err(),
        "dupla exclusão recusada"
    );
}
