// Testes do Local Community Mode: fila offline, dedupe e conflito determinístico.

use super::local_community::{reconcile, LocalEvent, OfflineQueue};

fn ev(id: &str, ts: i64, author: &str, payload: &str) -> LocalEvent {
    LocalEvent::new(id, ts, author, payload)
}

#[test]
fn fila_offline_nao_duplica_por_id() {
    let mut q = OfflineQueue::default();
    assert!(q.push(ev("e1", 100, "aa", "msg")));
    assert!(!q.push(ev("e1", 100, "aa", "msg")));
    assert!(!q.push(ev("e1", 200, "aa", "msg-2")));
    assert_eq!(q.len(), 1);
    assert_eq!(q.snapshot()[0].payload, "msg");
}

#[test]
fn reconciliacao_aceita_remote_novo_e_preserva_local() {
    let local = vec![ev("a", 10, "aa", "local"), ev("b", 20, "aa", "só-local")];
    let remote = vec![ev("a", 10, "aa", "local"), ev("c", 30, "bb", "só-remoto")];
    let (merged, report) = reconcile(local, remote);
    let ids: Vec<&str> = merged.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b", "c"]);
    assert_eq!(report.duplicates, 1);
    assert_eq!(report.accepted_remote, vec!["c".to_string()]);
    assert_eq!(report.kept_local, 2);
}

#[test]
fn conflito_mesmo_id_converge_igual_dos_dois_lados() {
    // Local mais novo: vence dos dois pontos de vista.
    let l1 = vec![ev("x", 200, "aa", "local-novo")];
    let r1 = vec![ev("x", 100, "bb", "remoto-velho")];
    let (m1, rep1) = reconcile(l1.clone(), r1.clone());
    let (m1r, rep1r) = reconcile(r1, l1.clone());
    assert_eq!(m1, m1r);
    assert_eq!(m1[0].payload, "local-novo");
    assert_eq!(rep1.conflicts, 1);
    assert_eq!(rep1r.conflicts, 1);

    // Remoto mais novo: vence dos dois pontos de vista.
    let l2 = vec![ev("x", 50, "aa", "local-velho")];
    let r2 = vec![ev("x", 500, "bb", "remoto-novo")];
    let (m2, _) = reconcile(l2, r2);
    assert_eq!(m2[0].payload, "remoto-novo");
}

#[test]
fn empate_de_ts_vai_para_autor_menor_e_e_deterministico() {
    let a = vec![ev("x", 100, "aa", "de-aa")];
    let b = vec![ev("x", 100, "bb", "de-bb")];
    let (ab, _) = reconcile(a.clone(), b.clone());
    let (ba, _) = reconcile(b, a);
    assert_eq!(ab, ba);
    assert_eq!(ab[0].author_fp, "aa");
}

#[test]
fn estado_final_nao_tem_id_repetido() {
    let local = vec![ev("a", 1, "aa", "1"), ev("a", 1, "aa", "1")];
    let remote = vec![ev("a", 1, "aa", "1"), ev("b", 2, "bb", "2")];
    let (merged, report) = reconcile(local, remote);
    let mut ids: Vec<&str> = merged.iter().map(|e| e.id.as_str()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), merged.len());
    // Duplicado só conta na chegada remota; dentro da própria fila o push já barra.
    assert_eq!(report.duplicates, 1);
}

#[test]
fn fila_preserva_estado_ate_confirmacao_remota() {
    let mut q = OfflineQueue::default();
    q.push(ev("a", 1, "aa", "1"));
    q.push(ev("b", 2, "aa", "2"));
    let snapshot = q.snapshot();
    assert_eq!(snapshot.len(), 2);
    // Só o que o outro lado confirmou sai da fila.
    q.retain_unconfirmed(&["a".to_string()]);
    assert_eq!(q.len(), 1);
    assert_eq!(q.snapshot()[0].id, "b");
}
