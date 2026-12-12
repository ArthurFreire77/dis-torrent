// Testes do Storage Guard, IMR, Replica Intelligence e Data Integrity
// Guardian (Partes 7.1, 7.2, 7.7, 8 e 11). Puros: só Store em memória.

use distorrent_core::storage::storage_guard::ImrConfig;
use distorrent_core::storage::Store;

fn store() -> Store {
    Store::open_in_memory().unwrap()
}

fn registra_replicas(s: &Store, content_id: &str, peers: &[(&str, i64, bool)]) {
    for (peer, verified_at, ok) in peers {
        s.replica_record(content_id, peer, *verified_at, *ok)
            .unwrap();
    }
}

// ---------------- 7.1 contribuição configurável ----------------

#[test]
fn contribuicao_so_aceita_1_a_10_gb() {
    let s = store();
    assert!(!s.storage_contribution().configured);

    assert!(s.storage_contribution_set_gb(2.5).is_ok());
    let c = s.storage_contribution();
    assert!(c.configured);
    assert_eq!(c.bytes, (2.5 * (1 << 30) as f64).round() as i64);

    // Abaixo do mínimo e acima do máximo.
    assert!(s.storage_contribution_set_bytes(512 * 1024 * 1024).is_err());
    assert!(s
        .storage_contribution_set_bytes(11 * 1024 * 1024 * 1024)
        .is_err());
    // Extremos fechados são aceitos.
    assert!(s
        .storage_contribution_set_bytes(Store::CONTRIBUTION_MIN_BYTES)
        .is_ok());
    assert!(s
        .storage_contribution_set_bytes(Store::CONTRIBUTION_MAX_BYTES)
        .is_ok());
}

#[test]
fn contribuicao_rejeita_nan_infinito_e_texto_invalido() {
    let s = store();
    assert!(s.storage_contribution_set_gb(f64::NAN).is_err());
    assert!(s.storage_contribution_set_gb(f64::INFINITY).is_err());
    assert!(s.storage_contribution_set_gb(f64::NEG_INFINITY).is_err());
    assert!(s.storage_contribution_set_gb(0.5).is_err());
    assert!(s.storage_contribution_set_gb(10.5).is_err());
    assert!(s.storage_contribution_set_text("abc").is_err());
    assert!(s.storage_contribution_set_text("").is_err());
    assert!(s.storage_contribution_set_text("1,5").is_err());
    // Formas válidas.
    assert!(s.storage_contribution_set_text("2").is_ok());
    assert!(s.storage_contribution_set_text("3.5GB").is_ok());
    assert!(s.storage_contribution_set_text(" 4 GB ").is_ok());
    // Um erro depois não apaga a configuração válida anterior.
    assert!(s.storage_contribution_set_gb(f64::NAN).is_err());
    assert_eq!(
        s.storage_contribution().bytes,
        (4.0 * (1 << 30) as f64) as i64
    );
}

#[test]
fn contribuicao_e_orcamento_nao_alocacao() {
    // O valor declarado não reserva disco: só define teto de aceitação.
    let s = store();
    s.storage_contribution_set_bytes(Store::CONTRIBUTION_MIN_BYTES)
        .unwrap();
    let view = s.storage_guard_view("me").unwrap();
    assert_eq!(view.contribution_bytes, Store::CONTRIBUTION_MIN_BYTES);
    assert_eq!(view.remote_used_bytes, 0);
    assert_eq!(view.free_bytes, Store::CONTRIBUTION_MIN_BYTES);
}

// ---------------- 7.2 Storage Guard: quotas ----------------

#[test]
fn anuncio_remoto_acima_da_quota_global_e_negado_e_o_proprio_preservado() {
    let s = store();
    let me = "me";
    s.announce_file("own", "own.bin", 900 << 20, 1, "h", me, me)
        .unwrap();
    // Orçamento de 1 GB; o arquivo próprio (900 MB) não entra na conta remota.
    s.storage_contribution_set_bytes(Store::CONTRIBUTION_MIN_BYTES)
        .unwrap();

    // 200 MB remotos cabem.
    assert!(s
        .announce_file("a1", "a.bin", 200 << 20, 1, "h", "alice", me)
        .unwrap());
    // +900 MB estouraria o orçamento de 1 GB: negado.
    assert!(!s
        .announce_file("a2", "b.bin", 900 << 20, 1, "h", "alice", me)
        .unwrap());
    assert!(
        s.get_file("a2").unwrap().is_none(),
        "anúncio negado não cria linha"
    );
    // O próprio segue intacto.
    assert!(s.get_file("own").unwrap().is_some());
    // Renovação do anúncio existente não é bloqueada (não cria bytes novos).
    assert!(s
        .announce_file("a1", "a.bin", 200 << 20, 1, "h", "alice", me)
        .unwrap());
    // Outro dono pequeno ainda cabe no que sobrou (800 MB livres).
    assert!(s
        .announce_file("b1", "c.bin", 700 << 20, 1, "h", "bob", me)
        .unwrap());
    // E agora a quota global fecha.
    assert!(!s
        .announce_file("b2", "d.bin", 200 << 20, 1, "h", "bob", me)
        .unwrap());
}

#[test]
fn anuncio_remoto_acima_da_quota_por_dono_e_negado() {
    let s = store();
    let me = "me";
    s.storage_contribution_set_bytes(Store::CONTRIBUTION_MAX_BYTES)
        .unwrap();
    s.storage_guard_owner_quota_set(300 << 20).unwrap();

    assert!(s
        .announce_file("a1", "a.bin", 200 << 20, 1, "h", "alice", me)
        .unwrap());
    assert!(!s
        .announce_file("a2", "b.bin", 200 << 20, 1, "h", "alice", me)
        .unwrap());
    // Outro dono não herda a quota estourada de alice.
    assert!(s
        .announce_file("b1", "c.bin", 200 << 20, 1, "h", "bob", me)
        .unwrap());
    // Quota inválida é recusada e não muda o teto.
    assert!(s.storage_guard_owner_quota_set(0).is_err());
    assert!(s.storage_guard_owner_quota_set(-1).is_err());
    assert_eq!(s.storage_quota_owner_bytes(), 300 << 20);
}

#[test]
fn view_do_guard_consolida_uso_reserva_e_taxa() {
    let s = store();
    let me = "me";
    s.storage_contribution_set_gb(1.0).unwrap();
    s.storage_guard_reserved_set(100 << 20).unwrap();
    s.announce_file("own", "own.bin", 50 << 20, 1, "h", me, me)
        .unwrap();
    s.announce_file("a1", "a.bin", 250 << 20, 1, "h", "alice", me)
        .unwrap();
    s.announce_file("b1", "b.bin", 250 << 20, 1, "h", "bob", me)
        .unwrap();

    let view = s.storage_guard_view(me).unwrap();
    assert_eq!(view.remote_used_bytes, 500 << 20);
    assert_eq!(view.own_used_bytes, 50 << 20);
    assert_eq!(view.reserved_bytes, 100 << 20);
    assert_eq!(view.free_bytes, (1024 - 100 - 500) << 20);
    assert!((view.utilization - 500.0 / 1024.0).abs() < 1e-9);
    assert_eq!(view.per_owner.len(), 2);
    // Reserva inválida é recusada.
    assert!(s.storage_guard_reserved_set(-5).is_err());
}

#[test]
fn alocacao_por_servidor_nao_ultrapassa_o_orcamento() {
    let s = store();
    s.storage_contribution_set_gb(1.0).unwrap();

    // Divisão ilustrativa da 7.1: 1 GB em 4 servidores = 256 MB cada.
    let partes = s.server_allocation_divide(4).unwrap();
    assert_eq!(partes.len(), 4);
    assert_eq!(partes[0].1, 256 << 20);

    s.server_allocation_set("srv-a", 256 << 20).unwrap();
    s.server_allocation_set("srv-b", 256 << 20).unwrap();
    // 600 MB + 512 MB já alocados > 1 GB: recusado.
    assert!(s.server_allocation_set("srv-c", 600 << 20).is_err());
    assert_eq!(s.server_allocations().unwrap().len(), 2);

    // Sem contribuição configurada, dividir não inventa orçamento.
    let s2 = store();
    assert!(s2.server_allocation_divide(4).is_err());

    // GAP: a tabela files não tem community_id — a alocação é orçamento
    // declarado; a visão não finge que existe uso medido por servidor.
    s.announce_file("f1", "f.bin", 10, 1, "h", "alice", "me")
        .unwrap();
    let view = s.storage_guard_view("me").unwrap();
    assert!(view
        .server_allocations
        .contains(&("srv-a".to_string(), 256 << 20)));
    assert!(
        !view.per_owner.iter().any(|u| u.owner_fp.contains("srv-")),
        "alocação por servidor não vira uso por dono"
    );
}

// ---------------- 7.7 IMR e a regra da última cópia ----------------

#[test]
fn imr_nunca_evicta_a_ultima_copia_conhecida() {
    let s = store();
    let me = "me";
    let now = distorrent_core::identity::now_ms();
    s.announce_file("velho", "velho.bin", 100 << 20, 1, "h", "alice", me)
        .unwrap();
    s.announce_file("unico", "unico.bin", 100 << 20, 1, "h", "bob", me)
        .unwrap();
    s.announce_file("semregistro", "sr.bin", 100 << 20, 1, "h", "carol", me)
        .unwrap();
    // Duas cópias verificadas: candidato seguro.
    registra_replicas(&s, "velho", &[("p1", now, true), ("p2", now, true)]);
    // Uma cópia verificada: PROTEGIDA.
    registra_replicas(&s, "unico", &[("p1", now, true)]);
    // Sem registro: desconhecido = protegido (fail-safe).

    // Pedido maior que tudo: só o seguro sai; protegidos permanecem.
    let evicted = s
        .imr_evict_for_space(me, 10 << 30, now, &ImrConfig::default())
        .unwrap();
    assert_eq!(evicted, ["velho"]);
    assert!(
        s.get_file("unico").unwrap().is_some(),
        "última cópia nunca é removida"
    );
    assert!(
        s.get_file("semregistro").unwrap().is_some(),
        "sem registro de réplicas nada sai"
    );
    // E na lista de candidatos os protegidos não aparecem.
    let ids: Vec<String> = s
        .imr_candidates(me, now, &ImrConfig::default())
        .unwrap()
        .into_iter()
        .map(|c| c.file_id)
        .collect();
    assert!(ids.is_empty());
}

#[test]
fn imr_evicta_o_mais_velho_com_mais_copias() {
    let s = store();
    let me = "me";
    let now = distorrent_core::identity::now_ms();
    s.announce_file("velho", "velho.bin", 100 << 20, 1, "h", "alice", me)
        .unwrap();
    s.announce_file("recente", "r.bin", 100 << 20, 1, "h", "carol", me)
        .unwrap();
    registra_replicas(
        &s,
        "velho",
        &[("p1", now, true), ("p2", now, true), ("p3", now, true)],
    );
    registra_replicas(&s, "recente", &[("p1", now, true), ("p2", now, true)]);

    // Mais idade e mais réplicas verificadas = score maior.
    let cands = s.imr_candidates(me, now, &ImrConfig::default()).unwrap();
    let ids: Vec<&str> = cands.iter().map(|c| c.file_id.as_str()).collect();
    assert_eq!(ids, ["velho", "recente"]);
    assert!(cands[0].score > cands[1].score);

    let evicted = s
        .imr_evict_for_space(me, 100 << 20, now, &ImrConfig::default())
        .unwrap();
    assert_eq!(evicted, ["velho"]);
    assert!(s.get_file("velho").unwrap().is_none());
    assert!(s.get_file("recente").unwrap().is_some());
}

#[test]
fn imr_sem_candidato_seguro_interrompe_aceitacao() {
    let s = store();
    let me = "me";
    s.storage_contribution_set_bytes(Store::CONTRIBUTION_MIN_BYTES)
        .unwrap();
    // Remoto existente com UMA cópia verificada: protegido.
    s.announce_file("x1", "x.bin", 900 << 20, 1, "h", "alice", me)
        .unwrap();
    s.replica_record("x1", "p1", 1, true).unwrap();

    // Não cabe e não há candidato seguro: recusa explícita.
    assert!(!s
        .announce_file("x2", "y.bin", 500 << 20, 1, "h", "bob", me)
        .unwrap());
    assert!(s.get_file("x2").unwrap().is_none());
    let view = s.storage_guard_view(me).unwrap();
    assert_eq!(view.free_bytes, Store::CONTRIBUTION_MIN_BYTES - (900 << 20));
}

#[test]
fn imr_manutencao_so_age_com_orcamento_configurado() {
    let s = store();
    let me = "me";
    let now = distorrent_core::identity::now_ms();
    s.announce_file("v", "v.bin", 900 << 20, 1, "h", "alice", me)
        .unwrap();
    s.announce_file("w", "w.bin", 300 << 20, 1, "h", "bob", me)
        .unwrap();
    registra_replicas(&s, "v", &[("p1", now, true), ("p2", now, true)]);

    // Sem contribuição configurada: nada acontece (tetos legados seguem).
    assert_eq!(
        s.imr_prune_over_budget(me, now, &ImrConfig::default())
            .unwrap(),
        0
    );
    assert!(s.get_file("v").unwrap().is_some());

    // Abaixo do mínimo de 1 GB é recusado — o orçamento não é inventado.
    assert!(s.storage_contribution_set_bytes(256 << 20).is_err());

    // Com orçamento de 1 GB, o remoto (1,2 GB) está acima: evicta apenas o
    // seguro (v tem 2 réplicas verificadas; w não tem registro e fica).
    s.storage_contribution_set_bytes(Store::CONTRIBUTION_MIN_BYTES)
        .unwrap();
    assert_eq!(
        s.imr_prune_over_budget(me, now, &ImrConfig::default())
            .unwrap(),
        1
    );
    assert!(s.get_file("v").unwrap().is_none());
    assert!(s.get_file("w").unwrap().is_some());
}

// ---------------- Parte 8: Replica Intelligence ----------------

#[test]
fn registro_de_replicas_nao_regride_e_detecta_poucas_copias() {
    let s = store();
    registra_replicas(&s, "c1", &[("p1", 5000, true), ("p2", 4000, true)]);
    // verified_at nunca regride em atualização posterior.
    s.replica_record("c1", "p1", 3000, true).unwrap();
    let rows = s.replicas_of("c1").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows.iter().find(|r| r.peer_fp == "p1").unwrap().verified_at,
        5000
    );

    assert_eq!(s.replica_verified_count("c1").unwrap(), 2);
    let escassos = s.replica_scarce_contents(2, 10).unwrap();
    // Sem arquivos no catálogo, a fila de escassos é vazia — e honesta.
    assert!(escassos.is_empty());

    // p3 corrompido: deixa de contar como cópia útil e aparece na distribuição.
    s.replica_record("c1", "p3", 6000, true).unwrap();
    s.replica_mark_corrupted("c1", "p3").unwrap();
    assert_eq!(s.replica_verified_count("c1").unwrap(), 2);
    let corrompidas = s
        .replica_distribution(10)
        .unwrap()
        .into_iter()
        .filter(|r| !r.available)
        .count();
    assert_eq!(corrompidas, 1);
}

#[test]
fn conteudo_escasso_aparece_quando_catalogado() {
    let s = store();
    let now = distorrent_core::identity::now_ms();
    s.announce_file("raro", "r.bin", 10, 1, "h", "alice", "me")
        .unwrap();
    s.announce_file("saudavel", "s.bin", 10, 1, "h", "bob", "me")
        .unwrap();
    registra_replicas(&s, "raro", &[("p1", now, true)]);
    registra_replicas(&s, "saudavel", &[("p1", now, true), ("p2", now, true)]);

    let escassos = s.replica_scarce_contents(2, 10).unwrap();
    assert_eq!(escassos, vec![("raro".to_string(), 1)]);

    // Prioridade: menos cópias e menos disponibilidade sobem.
    let vulneravel = distorrent_core::storage::replica::scarce_priority(1, 0.0, 0, 0);
    let saudavel = distorrent_core::storage::replica::scarce_priority(8, 1.0, 0, 0);
    assert!(vulneravel > saudavel);
}

#[test]
fn disponibilidade_e_observada_nao_prometida() {
    let s = store();
    let now = distorrent_core::identity::now_ms();
    registra_replicas(
        &s,
        "c1",
        &[("p1", now - 1000, true), ("p2", now - 90_000, true)],
    );
    // Janela de 60 s: só p1 está fresca.
    assert!((s.replica_availability("c1", now, 60_000) - 0.5).abs() < 1e-9);
    // Janela longa: ambos contam.
    assert!((s.replica_availability("c1", now, 86_400_000) - 1.0).abs() < 1e-9);
    // Sem registro nenhum: 0.0 — não há promessa sem registro verificado.
    assert_eq!(s.replica_availability("desconhecido", now, 60_000), 0.0);
}

// ---------------- Parte 11: Data Integrity Guardian ----------------

#[test]
fn guardian_confere_hash_correto_e_incorreto() {
    let data = b"conteudo original do bloco";
    let hash = hex::encode(distorrent_core::blake3::hash(data).as_bytes());
    assert!(distorrent_core::storage::integrity::verify_blob(
        &hash, data
    ));
    assert!(!distorrent_core::storage::integrity::verify_blob(
        &hash,
        b"conteudo alterado!"
    ));
    // Hash malformado nunca valida.
    assert!(!distorrent_core::storage::integrity::verify_blob(
        "xyz", data
    ));
    assert!(!distorrent_core::storage::integrity::verify_blob(
        &hash[..63],
        data
    ));
    // Case-insensitive.
    assert!(distorrent_core::storage::integrity::verify_blob(
        &hash.to_uppercase(),
        data
    ));
}

#[test]
fn guardian_isola_bloco_corrompido_e_sugere_outra_replica() {
    let s = store();
    let data = b"bloco de dados";
    let hash = hex::encode(distorrent_core::blake3::hash(data).as_bytes());
    registra_replicas(&s, "c1", &[("bad", 100, true), ("good", 200, true)]);

    let verdict = s.integrity_check_block("c1", "bad", &hash, data).unwrap();
    assert!(verdict.ok, "bloco íntegro passa e não registra falha");
    assert!(s.integrity_failures(Some("c1"), 10).unwrap().is_empty());

    let verdict = s
        .integrity_check_block("c1", "bad", &hash, b"bloco corrompido!")
        .unwrap();
    assert!(!verdict.ok);
    assert_eq!(verdict.replacement_peer.as_deref(), Some("good"));
    // A réplica ruim foi isolada; a boa segue disponível.
    assert!(s
        .replicas_of("c1")
        .unwrap()
        .iter()
        .all(|r| r.peer_fp != "bad" || !r.available));
    assert_eq!(s.replica_verified_count("c1").unwrap(), 1);

    let fails = s.integrity_failures(Some("c1"), 10).unwrap();
    assert_eq!(fails.len(), 1);
    assert_eq!(fails[0].kind, "chunk_hash");
    assert_eq!(fails[0].peer_fp, "bad");

    // Sem outra réplica verificada: None honesto, sem promessa falsa.
    let verdict = s
        .integrity_check_block("c1", "good", &hash, b"corrompido de novo")
        .unwrap();
    assert!(!verdict.ok);
    assert_eq!(verdict.replacement_peer, None);
}

#[test]
fn log_de_falhas_tem_teto_e_filtra_por_conteudo() {
    let s = store();
    for i in 0..30 {
        s.integrity_record_failure(&format!("c{i}"), "p", "chunk_hash", "x")
            .unwrap();
    }
    s.integrity_record_failure("c1", "p2", "transfer", "conexão caiu")
        .unwrap();
    assert_eq!(s.integrity_failures(Some("c1"), 10).unwrap().len(), 2);
    assert_eq!(s.integrity_failures(None, 5).unwrap().len(), 5);
    let todas = s.integrity_failures(None, 10_000).unwrap();
    assert_eq!(todas.len(), 31);
}

// ---------------- fluxo integrado ----------------

#[test]
fn fluxo_completo_quota_imr_integridade_coerente() {
    let s = store();
    let me = "me";
    let now = distorrent_core::identity::now_ms();
    s.storage_contribution_set_gb(1.0).unwrap();
    s.announce_file("a", "a.bin", 400 << 20, 1, "h", "alice", me)
        .unwrap();
    s.announce_file("b", "b.bin", 400 << 20, 1, "h", "bob", me)
        .unwrap();
    registra_replicas(&s, "a", &[("p1", now, true), ("p2", now, true)]);

    // 300 MB não cabem (só 224 livres): a recusa dispara o IMR, que evicta
    // 'a' (2 réplicas verificadas) para abrir espaço — Parte 7.7 em ação.
    // 'b' não tem registro de réplicas e é preservado.
    assert!(s
        .announce_file("c", "c.bin", 300 << 20, 1, "h", "carol", me)
        .unwrap());
    assert!(
        s.get_file("a").unwrap().is_none(),
        "'a' foi evictado com segurança"
    );
    assert!(
        s.get_file("b").unwrap().is_some(),
        "'b' sem réplicas registradas fica"
    );
    assert!(s.get_file("c").unwrap().is_some());

    let view = s.storage_guard_view(me).unwrap();
    assert_eq!(view.remote_used_bytes, 700 << 20);
    assert_eq!(view.free_bytes, (1024 - 700) << 20);
}
