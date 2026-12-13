// Testes do Store: usam helpers internos (migrate, with_conn) por isso ficam no mesmo modulo, declarados por #[path] em storage.rs.
use super::*;
use rusqlite::params;

#[test]
fn identity_persist() {
    let store = Store::open_in_memory().unwrap();
    assert!(store.load_identity().is_none());
    let kp = crate::identity::Keypair::generate();
    let id = kp.identity("Arthur");
    store.save_identity(&id, &kp.secret_hex()).unwrap();
    let loaded = store.load_identity().unwrap();
    assert_eq!(loaded.nickname, "Arthur");
    assert_eq!(loaded.fingerprint, kp.fingerprint());
    let secret = store.load_secret_hex().unwrap();
    let kp2 = crate::identity::Keypair::from_secret_hex(&secret).unwrap();
    assert_eq!(kp2.public_hex(), kp.public_hex());
}

#[test]
fn banco_antigo_sem_community_id_abre_e_preserva_identidade() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("distorrent.db");
    let kp = crate::identity::Keypair::generate();
    let id = kp.identity("Isticado");
    {
        let store = Store::open(&path).unwrap();
        store.save_identity(&id, &kp.secret_hex()).unwrap();
        // Reproduz o banco real da 1.2.0: versão 15, arquivos sem community_id.
        store
            .locked()
            .execute_batch(
                "DROP INDEX IF EXISTS idx_files_community;
                 ALTER TABLE files DROP COLUMN community_id;
                 INSERT INTO kv(key,value) VALUES('schema_version','15')
                   ON CONFLICT(key) DO UPDATE SET value='15';",
            )
            .unwrap();
    }
    let store = Store::open(&path).expect("migração não pode abortar no índice antigo");
    let carregada = store
        .load_identity()
        .expect("identidade precisa sobreviver");
    assert_eq!(carregada.fingerprint, id.fingerprint);
    let conn = store.locked();
    let tem_coluna: bool = conn
        .prepare("PRAGMA table_info(files)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .filter_map(|r| r.ok())
        .any(|c| c == "community_id");
    assert!(tem_coluna, "a migração deve readicionar community_id");
    let tem_indice: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_files_community'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tem_indice, 1);
}

#[test]
fn dm_conversation_id_symmetric() {
    let a = "aaaaaaaaaaaa";
    let b = "bbbbbbbbbbbb";
    assert_eq!(
        Store::dm_conversation_id(a, b),
        Store::dm_conversation_id(b, a)
    );
    let c = "cccccccccccc";
    assert_ne!(
        Store::dm_conversation_id(a, b),
        Store::dm_conversation_id(a, c)
    );
}

#[test]
fn outbox_respeita_backoff_e_teto_de_tentativas() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, "peerfp000001", "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "oi");
    store.insert_message(&env, "out", "pending").unwrap();
    store.enqueue_outbox(&env.id, "peerfp000001").unwrap();

    assert_eq!(
        store.pending_outbox("peerfp000001").unwrap(),
        vec![env.id.clone()]
    );

    store.bump_outbox(&env.id).unwrap();
    assert!(
        store.pending_outbox("peerfp000001").unwrap().is_empty(),
        "com backoff ativo o mesmo flush não pode reenviar"
    );

    for _ in 0..Store::OUTBOX_MAX_ATTEMPTS {
        store.bump_outbox(&env.id).unwrap();
    }
    let gave_up = store.give_up_outbox("peerfp000001").unwrap();
    assert_eq!(gave_up, vec![env.id.clone()]);
    assert!(store.pending_outbox("peerfp000001").unwrap().is_empty());
    let m = store.message_by_id(&env.id).unwrap().unwrap();
    assert_eq!(
        m.status, "failed",
        "mensagem sem confirmação precisa ficar visível como falha"
    );
}

#[test]
fn failed_volta_pra_fila_quando_o_amigo_reconecta() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let peer = "peerfp000003";
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, peer, "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "oi");
    store.insert_message(&env, "out", "sent").unwrap();
    store.enqueue_outbox(&env.id, peer).unwrap();
    for _ in 0..=Store::OUTBOX_MAX_ATTEMPTS {
        store.bump_outbox(&env.id).unwrap();
    }
    assert_eq!(store.give_up_outbox(peer).unwrap(), vec![env.id.clone()]);
    assert_eq!(
        store.message_by_id(&env.id).unwrap().unwrap().status,
        "failed"
    );
    assert!(
        store.outbox_len_for_peer(peer) == 0,
        "desistiu saiu da fila"
    );

    // Reconexão: a falha volta para pending e ganha nova tentativa.
    assert_eq!(store.requeue_failed_for_peer(peer).unwrap(), 1);
    let m = store.message_by_id(&env.id).unwrap().unwrap();
    assert_eq!(
        m.status, "pending",
        "failed antigo não fica preso para sempre"
    );
    assert_eq!(store.pending_outbox(peer).unwrap(), vec![env.id.clone()]);
}

#[test]
fn outbox_peers_inclui_quem_esta_offline() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let peer = "peerfp000004";
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, peer, "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "pendente");
    store.insert_message(&env, "out", "pending").unwrap();
    store.enqueue_outbox(&env.id, peer).unwrap();
    // Sem link Online, o flush antigo nunca olhava este outbox.
    assert_eq!(store.outbox_peers().unwrap(), vec![peer.to_string()]);
}

#[test]
fn sending_preso_sem_link_volta_para_pending() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let peer = "peerfp000005";
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, peer, "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "enviando");
    store.insert_message(&env, "out", "sending").unwrap();
    store.enqueue_outbox(&env.id, peer).unwrap();
    let futuro = crate::identity::now_ms() + 5_000;
    let ids = store.revert_stuck_outbox_sending(peer, futuro).unwrap();
    assert_eq!(ids, vec![env.id.clone()]);
    assert_eq!(
        store.message_by_id(&env.id).unwrap().unwrap().status,
        "pending"
    );
}

#[test]
fn ack_confirmado_nao_regride_para_pending_ou_sending() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, "peerfp000006", "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "entregue");
    store.insert_message(&env, "out", "delivered").unwrap();
    // Reentrega legítima de um `sent` sem ack precisa voltar para pending.
    store.set_message_status(&env.id, "sent").unwrap();
    store.set_message_status(&env.id, "pending").unwrap();
    assert_eq!(
        store.message_by_id(&env.id).unwrap().unwrap().status,
        "pending"
    );
    store.set_message_status(&env.id, "delivered").unwrap();
    store.set_message_status(&env.id, "pending").unwrap();
    assert_eq!(
        store.message_by_id(&env.id).unwrap().unwrap().status,
        "delivered"
    );
    store.set_message_status(&env.id, "sending").unwrap();
    assert_eq!(
        store.message_by_id(&env.id).unwrap().unwrap().status,
        "delivered"
    );
    assert!(!store.mark_message_sending(&env.id).unwrap());
    store.set_message_status(&env.id, "read").unwrap();
    assert!(
        !store.mark_message_sending(&env.id).unwrap(),
        "read também não pode voltar para enviando"
    );
}

#[test]
fn backoff_do_outbox_cresce_e_da_janela_util() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, "peerfp000002", "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "oi");
    store.insert_message(&env, "out", "pending").unwrap();
    store.enqueue_outbox(&env.id, "peerfp000002").unwrap();

    let mut esperas: Vec<i64> = Vec::new();
    for _ in 0..Store::OUTBOX_MAX_ATTEMPTS {
        let antes = crate::identity::now_ms();
        store.bump_outbox(&env.id).unwrap();
        let (next, _): (i64, i64) = store
            .locked()
            .query_row(
                "SELECT next_try, attempts FROM outbox WHERE msg_id=?1",
                params![env.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        esperas.push(next - antes);
    }

    let crescimento: Vec<i64> = esperas.iter().copied().filter(|e| *e < 480_000).collect();
    assert!(
        crescimento.windows(2).all(|w| w[0] <= w[1]),
        "backoff precisa crescer até o teto, veio {esperas:?}"
    );
    assert!(
        esperas[0] < 20_000 && esperas.iter().any(|e| *e >= 60_000),
        "começa curto e cresce de verdade, veio {esperas:?}"
    );
    let total: i64 = esperas.iter().sum();
    assert!(
        total >= 30 * 60 * 1000,
        "a janela total precisa passar de 30 min para sobreviver a uma \
             reconexão por relay (era ~3 min com +15s fixo), veio {total} ms"
    );
}

#[test]
fn retransmissao_da_mesma_mensagem_nao_penaliza() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, "peerfp000001", "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "mesma");
    store.insert_message(&env, "in", "ok").unwrap();
    store.insert_message(&env, "in", "ok").unwrap();
    let msgs = store.list_messages(&conv.id, 100).unwrap();
    assert_eq!(msgs.len(), 1, "o id é a chave: reentrega não duplica linha");
}

#[test]
fn reenvio_preserva_o_id_e_zera_o_orcamento() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, "peerfp000001", "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "reenviar");
    store.insert_message(&env, "out", "failed").unwrap();

    store.enqueue_outbox(&env.id, "peerfp000001").unwrap();
    for _ in 0..Store::OUTBOX_MAX_ATTEMPTS {
        store.bump_outbox(&env.id).unwrap();
    }
    assert!(
        store.pending_outbox("peerfp000001").unwrap().is_empty(),
        "estourada não sai no flush normal"
    );

    store.requeue_outbox(&env.id, "peerfp000001").unwrap();
    let prontas = store.pending_outbox("peerfp000001").unwrap();
    assert_eq!(prontas, vec![env.id.clone()], "o MESMO id volta a sair");

    let msgs = store.list_messages(&conv.id, 100).unwrap();
    assert_eq!(msgs.len(), 1, "reenviar não cria outra linha");
}

#[test]
fn conversations_and_messages_flow() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    let conv = store
        .ensure_dm_conversation(&me.fingerprint, "peerfp000001", "Peer")
        .unwrap();
    let env = MessageEnvelope::new(&kp, &conv.id, "oi");
    store.insert_message(&env, "out", "pending").unwrap();
    store.set_message_status(&env.id, "sent").unwrap();

    let msgs = store.list_messages(&conv.id, 100).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].status, "sent");
    assert_eq!(msgs[0].direction, "out");

    let convs = store.list_conversations().unwrap();
    assert_eq!(convs.len(), 1);
    assert_eq!(convs[0].peer_fp, "peerfp000001");

    store.enqueue_outbox(&env.id, "peerfp000001").unwrap();
    assert_eq!(
        store.pending_outbox("peerfp000001").unwrap(),
        vec![env.id.clone()]
    );
    store.dequeue_outbox(&env.id).unwrap();
    assert!(store.pending_outbox("peerfp000001").unwrap().is_empty());
}

#[test]
fn channel_message_without_conversation_row() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let env = MessageEnvelope::new(&kp, "canal-fake-1", "oi canal");
    store.insert_message(&env, "out", "sent").unwrap();
    assert_eq!(store.list_messages("canal-fake-1", 10).unwrap().len(), 1);
}

#[test]
fn recibo_de_um_membro_nao_marca_lida_para_o_grupo_todo() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let env = MessageEnvelope::new(&kp, "grupo-1", "oi grupo");
    store.insert_message(&env, "out", "sent").unwrap();
    let ts = env.ts;
    let esperados = vec!["peer-a".to_string(), "peer-b".to_string()];

    store.record_read_receipt("grupo-1", "peer-a", ts).unwrap();
    let todos = store
        .messages_read_by_all("grupo-1", ts, &esperados)
        .unwrap();
    assert!(
        todos.is_empty(),
        "com um membro faltando a mensagem NÃO está lida por todos: {todos:?}"
    );

    store.record_read_receipt("grupo-1", "peer-b", ts).unwrap();
    let todos = store
        .messages_read_by_all("grupo-1", ts, &esperados)
        .unwrap();
    assert_eq!(todos, vec![env.id.clone()], "agora todos visualizaram");
}

#[test]
fn recibos_listam_quem_visualizou_com_horario() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let env = MessageEnvelope::new(&kp, "grupo-2", "oi");
    store.insert_message(&env, "out", "sent").unwrap();
    store
        .record_read_receipt("grupo-2", "peer-z", env.ts)
        .unwrap();

    let linhas = store.receipts_for(&[env.id.clone()]).unwrap();
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].0, env.id);
    assert_eq!(linhas[0].1, "peer-z");
    assert!(linhas[0].2 > 0, "o instante precisa ser real, não zero");
}

#[test]
fn recibo_nao_duplica_por_membro() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let env = MessageEnvelope::new(&kp, "grupo-3", "oi");
    store.insert_message(&env, "out", "sent").unwrap();
    store
        .record_read_receipt("grupo-3", "peer-a", env.ts)
        .unwrap();
    store
        .record_read_receipt("grupo-3", "peer-a", env.ts)
        .unwrap();
    assert_eq!(store.receipts_for(&[env.id.clone()]).unwrap().len(), 1);
}

#[test]
fn sem_membros_esperados_ninguem_esta_lido() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let env = MessageEnvelope::new(&kp, "grupo-4", "oi");
    store.insert_message(&env, "out", "sent").unwrap();
    store
        .record_read_receipt("grupo-4", "peer-a", env.ts)
        .unwrap();
    assert!(store
        .messages_read_by_all("grupo-4", env.ts, &[])
        .unwrap()
        .is_empty());
}

#[test]
fn peers_upsert() {
    let store = Store::open_in_memory().unwrap();
    let p = PeerRecord {
        fp: "fp0000000001".into(),
        pubkey_hex: "ab".repeat(32),
        nickname: "Node A".into(),
        addr: Some("192.168.0.5:40000".into()),
        last_seen: 1,
        origin: "discovery".into(),
    };
    store.upsert_peer(&p).unwrap();
    let mut p2 = p.clone();
    p2.nickname = "".into();
    p2.last_seen = 2;
    p2.addr = None;
    store.upsert_peer(&p2).unwrap();
    let got = store.get_peer("fp0000000001").unwrap().unwrap();
    assert_eq!(got.nickname, "Node A");
    assert_eq!(got.addr.as_deref(), Some("192.168.0.5:40000"));
    assert_eq!(got.last_seen, 2);
    // A chave NÃO pode trocar para o mesmo fingerprint.
    let mut trocado = p.clone();
    trocado.pubkey_hex = "cd".repeat(32);
    assert!(
        store.upsert_peer(&trocado).is_err(),
        "troca de pubkey para o mesmo fp precisa ser recusada"
    );
    assert_eq!(
        store.get_peer("fp0000000001").unwrap().unwrap().pubkey_hex,
        p.pubkey_hex
    );
    // Sem pubkey conhecida ainda, a primeira chave vale; depois fica travada.
    let vazio = PeerRecord {
        fp: "fp0000000002".into(),
        pubkey_hex: String::new(),
        nickname: "sem chave".into(),
        addr: None,
        last_seen: 1,
        origin: "discovery".into(),
    };
    store.upsert_peer(&vazio).unwrap();
    let mut depois = vazio.clone();
    depois.pubkey_hex = p.pubkey_hex.clone();
    store.upsert_peer(&depois).unwrap();
    assert_eq!(
        store.get_peer("fp0000000002").unwrap().unwrap().pubkey_hex,
        p.pubkey_hex
    );
}

#[test]
fn anuncio_renova_so_para_o_mesmo_dono() {
    let store = Store::open_in_memory().unwrap();
    let me = "local";
    assert!(store
        .announce_file("f1", "a.bin", 10, 1, "h1", "alice", me)
        .unwrap());
    store
        .locked()
        .execute(
            "UPDATE files SET created_at=1, seeded_at=7 WHERE file_id='f1'",
            [],
        )
        .unwrap();

    assert!(store
        .announce_file("f1", "renomeado.bin", 99, 2, "h2", "alice", me)
        .unwrap());
    let (name, size, _chunks, _hash, owner) = store.get_file("f1").unwrap().unwrap();
    assert_eq!(owner, "alice");
    assert_eq!(name, "a.bin", "mesmo dono não troca metadados do anúncio");
    assert_eq!(size, 10);
    let (created, seeded): (i64, i64) = store
        .locked()
        .query_row(
            "SELECT created_at, seeded_at FROM files WHERE file_id='f1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(created > 1, "mesmo dono renova created_at");
    assert_eq!(seeded, 7, "anúncio não mexe em seeded_at");

    assert!(
        !store
            .announce_file("f1", "evil.bin", 1, 1, "hx", "mallory", me)
            .unwrap(),
        "outro dono não assume o file_id"
    );
    let (name, _size, _chunks, _hash, owner) = store.get_file("f1").unwrap().unwrap();
    assert_eq!(owner, "alice");
    assert_eq!(name, "a.bin");
}

#[test]
fn lote_de_seed_respeita_corte_ordem_e_limite() {
    let store = Store::open_in_memory().unwrap();
    let me = "me";
    for (id, seeded) in [("a", 0), ("b", 100), ("c", 200)] {
        store.announce_file(id, id, 1, 1, "h", me, me).unwrap();
        store
            .locked()
            .execute(
                "UPDATE files SET seeded_at=?2 WHERE file_id=?1",
                params![id, seeded],
            )
            .unwrap();
    }
    store
        .announce_file("alheio", "alheio", 1, 1, "h", "outro", me)
        .unwrap();

    let lote = store.my_seed_files_batch(me, 10, 150).unwrap();
    let ids: Vec<&str> = lote.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(ids, ["a", "b"], "corte por seeded_at e ordem estável");

    let lote = store.my_seed_files_batch(me, 1, 150).unwrap();
    assert_eq!(lote.len(), 1, "o LIMIT evita carregar a biblioteca inteira");
    assert_eq!(lote[0].0, "a", "o mais antigo vem primeiro");

    let lote = store.my_seed_files_batch(me, 10, i64::MAX).unwrap();
    assert_eq!(lote.len(), 3, "arquivo de outro dono não entra no lote");
    assert!(
        lote.iter().all(|f| f.0 != "alheio"),
        "o lote é só da própria identidade"
    );
}

#[test]
fn storage_guard_poda_remotos_e_preserva_proprio() {
    let store = Store::open_in_memory().unwrap();
    let me = "me";
    store
        .announce_file("own", "own.bin", 1, 1, "h", me, me)
        .unwrap();
    for (id, owner, ts) in [
        ("a1", "alice", 1000),
        ("a2", "alice", 1020),
        ("a3", "alice", 1030),
        ("b1", "bob", 1040),
        ("b2", "bob", 1050),
        ("b3", "bob", 1060),
        ("stale", "carol", 1),
    ] {
        store.announce_file(id, id, 1, 1, "h", owner, me).unwrap();
        store
            .locked()
            .execute(
                "UPDATE files SET created_at=?2 WHERE file_id=?1",
                params![id, ts],
            )
            .unwrap();
    }
    store.kv_set("file:chunk_hashes:a1", "[]").unwrap();
    store.kv_set("file:chunk_hashes:orfao", "[]").unwrap();

    let removed = store
        .prune_remote_files(me, 2, 3, i64::MAX, i64::MAX, 100)
        .unwrap();
    assert!(removed >= 4, "stale, excedente por dono e global saem");
    assert!(
        store.get_file("own").unwrap().is_some(),
        "arquivo do próprio usuário nunca é podado"
    );
    assert!(store.get_file("stale").unwrap().is_none());
    assert_eq!(store.count_files_owned_by("alice").unwrap(), 1);
    assert_eq!(store.count_files_owned_by("bob").unwrap(), 2);
    assert_eq!(
        store.count_files_owned_by("alice").unwrap() + store.count_files_owned_by("bob").unwrap(),
        3,
        "teto global vale mesmo com vários donos"
    );
    assert!(store.kv_get("file:chunk_hashes:a1").is_none());
    assert!(store.kv_get("file:chunk_hashes:orfao").is_none());
}

#[test]
fn quota_por_bytes_poda_anuncio_mais_antigo_do_dono() {
    let store = Store::open_in_memory().unwrap();
    let me = "me";
    for (id, owner, size_mb, ts) in [
        ("a1", "alice", 6, 1),
        ("a2", "alice", 4, 2),
        ("a3", "alice", 1, 3),
        ("b1", "bob", 4, 4),
        ("b2", "bob", 4, 5),
    ] {
        store
            .announce_file(id, id, size_mb << 20, 1, "h", owner, me)
            .unwrap();
        store
            .locked()
            .execute(
                "UPDATE files SET created_at=?2 WHERE file_id=?1",
                params![id, ts],
            )
            .unwrap();
    }

    let removed = store
        .prune_remote_files(me, 100, 100, 5 << 20, i64::MAX, 0)
        .unwrap();
    assert_eq!(
        removed, 2,
        "cada dono perde o anúncio mais antigo acima de 5 MB"
    );
    assert!(store.get_file("a1").unwrap().is_none());
    assert!(store.get_file("a2").unwrap().is_some());
    assert!(store.get_file("a3").unwrap().is_some());
    assert!(store.get_file("b1").unwrap().is_none());
    assert!(store.get_file("b2").unwrap().is_some());
}

#[test]
fn quota_global_de_bytes_mantem_os_anuncios_mais_novos() {
    let store = Store::open_in_memory().unwrap();
    let me = "me";
    store
        .announce_file("own", "own.bin", 100 << 20, 1, "h", me, me)
        .unwrap();
    for (id, owner, ts) in [
        ("a1", "alice", 1),
        ("a2", "alice", 3),
        ("a3", "alice", 5),
        ("b1", "bob", 2),
        ("b2", "bob", 4),
    ] {
        store
            .announce_file(id, id, 4 << 20, 1, "h", owner, me)
            .unwrap();
        store
            .locked()
            .execute(
                "UPDATE files SET created_at=?2 WHERE file_id=?1",
                params![id, ts],
            )
            .unwrap();
    }

    let removed = store
        .prune_remote_files(me, 100, 100, i64::MAX, 10 << 20, 0)
        .unwrap();
    assert_eq!(removed, 3, "o teto global conta a soma dos tamanhos");
    assert!(store.get_file("a3").unwrap().is_some());
    assert!(store.get_file("b2").unwrap().is_some());
    assert!(store.get_file("a2").unwrap().is_none());
    assert!(store.get_file("a1").unwrap().is_none());
    assert!(store.get_file("b1").unwrap().is_none());
    assert!(
        store.get_file("own").unwrap().is_some(),
        "quota global nunca apaga arquivo próprio"
    );
}

#[test]
fn flood_de_anuncios_nao_passa_do_teto_por_dono() {
    let store = Store::open_in_memory().unwrap();
    let me = "me";
    store
        .announce_file("own", "own.bin", 1, 1, "h", me, me)
        .unwrap();
    let cap = Store::MAX_REMOTE_FILES_PER_PEER;
    for i in 0..(cap + 25) {
        assert!(store
            .announce_file(&format!("f{i}"), "x.bin", 1, 1, "h", "atacante", me)
            .unwrap());
    }
    assert_eq!(store.count_files_owned_by("atacante").unwrap(), cap);
    assert!(
        store.get_file(&format!("f{}", cap + 24)).unwrap().is_some(),
        "empate de created_at não pode descartar o anúncio mais novo"
    );
    assert!(
        store.get_file("own").unwrap().is_some(),
        "flood remoto não apaga arquivo próprio"
    );
}

#[test]
fn audit_filters_cover_text_dates_and_categories_with_cursor() {
    let store = Store::open_in_memory().unwrap();
    let mk = |id: &str, actor: &str, action: &str, reason: &str, ts: i64| {
        crate::moderation::AuditEntry {
            id: id.into(),
            community_id: "c1".into(),
            actor_fp: actor.into(),
            action: action.into(),
            target_fp: "alvo".into(),
            reason: reason.into(),
            created_at: ts,
        }
    };
    for e in [
        mk("a1", "alice", "ban", "spam", 1_000),
        mk("a2", "bob", "rules", "regras novas", 2_000),
        mk("a3", "carol", "mute", "flood", 3_000),
        mk("a4", "dave", "pin", "fixado", 4_000),
    ] {
        store.append_audit(&e).unwrap();
    }

    let todos = store
        .list_audit_filtered("c1", 50, None, None, "", 0, 0, "")
        .unwrap();
    assert_eq!(todos.len(), 4);
    assert_eq!(todos[0].id, "a4");

    let busca = store
        .list_audit_filtered("c1", 50, None, None, "FLOOD", 0, 0, "")
        .unwrap();
    assert_eq!(busca.len(), 1);
    assert_eq!(busca[0].id, "a3");

    let moderacao = store
        .list_audit_filtered("c1", 50, None, None, "", 0, 0, "ban,mute")
        .unwrap();
    assert_eq!(moderacao.len(), 2);

    let periodo = store
        .list_audit_filtered("c1", 50, None, None, "", 1_500, 2_500, "")
        .unwrap();
    assert_eq!(periodo.len(), 1);
    assert_eq!(periodo[0].id, "a2");

    let pagina = store
        .list_audit_filtered("c1", 1, Some(4_000), Some("a4"), "", 0, 0, "")
        .unwrap();
    assert_eq!(pagina.len(), 1);
    assert_eq!(pagina[0].id, "a3");

    assert!(store
        .list_audit_filtered("c1", 50, None, None, "", 3_000, 1_000, "")
        .is_err());
    assert!(store
        .list_audit_filtered("c1", 50, None, None, "", 0, 0, "ação")
        .is_err());
}

#[test]
fn retencao_por_servidor_override_encurta_e_zero_nunca_apaga() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    store
        .create_community(
            "srv-1",
            "Servidor 1",
            &me.fingerprint,
            &[("canal-1", "geral")],
        )
        .unwrap();
    store
        .create_community(
            "srv-2",
            "Servidor 2",
            &me.fingerprint,
            &[("canal-2", "geral")],
        )
        .unwrap();
    let now = crate::identity::now_ms();
    const DAY: i64 = 86_400_000;
    let antiga = |conv: &str, dias: i64| {
        let mut env = MessageEnvelope::new(&kp, conv, "antiga");
        env.ts = now - dias * DAY;
        store.insert_message(&env, "out", "sent").unwrap();
        env.id
    };
    let a10 = antiga("canal-1", 10);
    let b10 = antiga("canal-2", 10);
    let a100 = antiga("canal-1", 100);
    let recente = antiga("canal-1", 1);
    let overrides = vec![("srv-1".to_string(), 7_i64)];

    let ids = store
        .expired_message_ids_scoped(now, now - 30 * DAY, true, true, false, &overrides, 500)
        .unwrap();
    assert!(ids.contains(&a10), "override de 7 dias encurta o prazo");
    assert!(!ids.contains(&b10), "sem override herda os 30 dias globais");
    assert!(!ids.contains(&recente));

    let zero = vec![("srv-1".to_string(), 0_i64)];
    let ids = store
        .expired_message_ids_scoped(now, now - 7 * DAY, true, true, false, &zero, 500)
        .unwrap();
    assert!(!ids.contains(&a10), "dias = 0 nunca apaga naquele servidor");
    assert!(
        ids.contains(&b10),
        "os outros servidores seguem a regra global"
    );

    let ids = store
        .expired_message_ids_scoped(now, i64::MIN, true, true, false, &overrides, 500)
        .unwrap();
    assert!(
        ids.contains(&a10),
        "global Nunca + override ainda limpa o servidor"
    );
    assert!(
        !ids.contains(&b10),
        "global Nunca preserva servidores sem override"
    );

    let longo = vec![("srv-1".to_string(), 90_i64)];
    let ids = store
        .expired_message_ids_scoped(now, now - 30 * DAY, true, true, false, &longo, 500)
        .unwrap();
    assert!(
        ids.contains(&a100),
        "override de 90 dias alcança mensagens antigas"
    );
    assert!(!ids.contains(&a10), "override de 90 dias preserva 10 dias");
}

#[test]
fn quota_por_servidor_limita_anuncios_remotos() {
    let store = Store::open_in_memory().unwrap();
    let kp = crate::identity::Keypair::generate();
    let me = kp.identity("me");
    store
        .create_community("srv-q", "Quota", &me.fingerprint, &[])
        .unwrap();
    store.server_allocation_set("srv-q", 1000).unwrap();
    assert!(store
        .announce_file_in_community(
            "f1",
            "a.bin",
            600,
            1,
            "hash",
            "peer-1",
            &me.fingerprint,
            "srv-q"
        )
        .unwrap());
    assert!(
        !store
            .announce_file_in_community(
                "f2",
                "b.bin",
                600,
                1,
                "hash",
                "peer-1",
                &me.fingerprint,
                "srv-q"
            )
            .unwrap(),
        "o segundo anúncio estoura a alocação do servidor"
    );
    let view = store.storage_guard_view(&me.fingerprint).unwrap();
    let uso = view
        .server_usage
        .iter()
        .find(|u| u.community_id == "srv-q")
        .expect("uso do servidor precisa aparecer");
    assert_eq!(uso.bytes, 600);
    assert_eq!(uso.files, 1);
    assert_eq!(uso.cap_bytes, Some(1000));

    assert!(store
        .announce_file_in_community("f3", "c.bin", 100, 1, "hash", "peer-1", &me.fingerprint, "")
        .unwrap());
    let view = store.storage_guard_view(&me.fingerprint).unwrap();
    assert!(
        view.server_usage.iter().all(|u| u.community_id != ""),
        "anúncio fora de servidor não é atribuído a nenhum servidor"
    );

    assert!(
        store
            .announce_file_in_community(
                "f4",
                "d.bin",
                10,
                1,
                "hash",
                "peer-1",
                &me.fingerprint,
                "srv-fake"
            )
            .is_err(),
        "servidor desconhecido não pode ser inventado pelo peer"
    );
}
