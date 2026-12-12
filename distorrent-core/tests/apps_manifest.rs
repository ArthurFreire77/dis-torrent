//! Apps P2P: manifesto assinado, permissões, escalada, revogação e limites.
//!
//! Cobertura pedida: assinatura inválida, manifesto grande, versão de API
//! incompatível, permissão desconhecida, escalada, revogação, hash errado e
//! replay de versão antiga.

use std::collections::BTreeMap;

use distorrent_core::bots::{
    api_version_compatible, is_known_permission, valid_rel_path, verify_file, verify_package,
    AppLimits, AppManifestBody, AppRegistry, PublisherDirectory, SemVer, SignedAppManifest,
    UsageLedger, VerifiedApp, APP_CPU_MS_PER_MIN_MAX, APP_FORMAT, APP_MANIFEST_MAX,
    APP_MEMORY_MAX_BYTES, APP_NET_WINDOW_MS,
};
use distorrent_core::identity::Keypair;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn limits() -> AppLimits {
    AppLimits {
        storage_bytes: 1024 * 1024,
        net_daily_bytes: 1024 * 1024,
        cpu_ms_per_min: 30_000,
        memory_bytes: 64 * 1024 * 1024,
    }
}

/// Publisher real: chave Ed25519 de verdade; a assinatura sai sobre os bytes
/// canônicos do body, exatamente como o cliente fará.
struct Publisher {
    kp: Keypair,
}

impl Publisher {
    fn new() -> Self {
        Self {
            kp: Keypair::generate(),
        }
    }
    fn fp(&self) -> String {
        self.kp.fingerprint()
    }
    fn sign_manifest(&self, body: &AppManifestBody) -> SignedAppManifest {
        let payload = body.canonical_bytes().expect("bytes canônicos");
        SignedAppManifest {
            body: body.clone(),
            publisher_pubkey: self.kp.public_hex(),
            signature: self.kp.sign(&payload),
        }
    }
}

fn body() -> AppManifestBody {
    let mut files = BTreeMap::new();
    files.insert(
        "app/main.json".to_string(),
        blake3::hash(b"{}").to_hex().to_string(),
    );
    AppManifestBody {
        format: APP_FORMAT.to_string(),
        id: "kanban".to_string(),
        name: "Kanban".to_string(),
        version: "1.2.0".to_string(),
        api_version: "1.0".to_string(),
        entry: "app/main.json".to_string(),
        permissions: vec!["channels.read".to_string(), "storage.kv".to_string()],
        files,
        publisher_fp: String::new(),
        limits: limits(),
        description: Some("quadro kanban simples".to_string()),
    }
}

fn signed() -> (SignedAppManifest, Publisher) {
    let p = Publisher::new();
    let mut b = body();
    b.publisher_fp = p.fp();
    (p.sign_manifest(&b), p)
}

#[test]
fn manifesto_valido_verifica_e_vincula_publisher() {
    let (m, _p) = signed();
    let v = m.verify().expect("manifesto íntegro deve passar");
    assert_eq!(v.id, "kanban");
    assert_eq!(v.semver, SemVer::parse("1.2.0").unwrap());
    assert_eq!(v.publisher_fp, _p.fp());
    assert_eq!(v.files.len(), 1);
    // O hash entregue bate com o conteúdo declarado.
    verify_file(&v, "app/main.json", b"{}").expect("hash deve conferir");
}

#[test]
fn assinatura_invalida_ou_manifesto_adulterado_rejeitado() {
    let (mut m, _p) = signed();
    m.signature = "0".repeat(128);
    assert!(m.verify().is_err(), "assinatura trocada deve falhar");

    let (mut m, _p) = signed();
    // Adulteração pós-assinatura: muda o nome, quebra o payload assinado.
    m.body.name = "Kanban Malicioso".to_string();
    let err = m.verify().unwrap_err();
    assert!(
        err.contains("inválida"),
        "esperava assinatura inválida, veio: {err}"
    );

    let (mut m, _p) = signed();
    m.publisher_pubkey = Keypair::generate().public_hex();
    assert!(m.verify().is_err(), "chave de outra pessoa deve falhar");

    let (mut m, _p) = signed();
    m.signature = "zz".repeat(64);
    assert!(m.verify().is_err(), "assinatura não-hex deve falhar");
}

#[test]
fn publisher_desconhecido_nao_instala() {
    let (m, _p) = signed();
    let v = m.verify().expect("manifesto é válido");
    let mut publishers = PublisherDirectory::default();
    let mut reg = AppRegistry::default();
    // Assinatura válida de origem não confiável: recusa no core.
    let err = reg
        .install(&v, &publishers, &["storage.kv".to_string()], 1_000)
        .expect_err("publisher desconhecido deve ser recusado");
    assert!(
        err.contains("desconhecido"),
        "esperava publisher desconhecido, veio: {err}"
    );
    assert!(
        reg.get("kanban").is_none(),
        "nada instalado sem publisher confiável"
    );
    // Depois de aceitar a origem, instala.
    publishers.trust(&v.publisher_fp);
    reg.install(&v, &publishers, &["storage.kv".to_string()], 2_000)
        .expect("publisher aceito instala");
    assert!(reg.get("kanban").is_some());
}

#[test]
fn manifesto_grande_rejeitado() {
    let (m, _p) = signed();
    let json = serde_json::to_string(&m).unwrap();
    assert!(json.len() < APP_MANIFEST_MAX);
    let estourado = format!("{}{}", " ".repeat(APP_MANIFEST_MAX), json);
    assert!(
        SignedAppManifest::from_json(&estourado).is_err(),
        "acima do teto deve falhar"
    );
    // E também no caminho do parse normal.
    assert!(SignedAppManifest::from_json(&json).is_ok());
}

#[test]
fn versao_de_api_incompativel_rejeitada() {
    let (mut m, _p) = signed();
    m.body.api_version = "2.0".to_string();
    let err = m.verify().unwrap_err();
    assert!(
        err.contains("incompatível"),
        "esperava API incompatível, veio: {err}"
    );

    let (mut m, _p) = signed();
    m.body.api_version = "1.9".to_string();
    assert!(m.verify().is_err(), "minor acima da suportada deve falhar");

    assert!(api_version_compatible("1.0").is_ok());
    assert!(
        api_version_compatible("0.9").is_err(),
        "major diferente rejeitada"
    );
}

#[test]
fn permissao_desconhecida_rejeitada_no_manifesto_e_na_concessao() {
    let (mut m, _p) = signed();
    m.body.permissions.push("messages.read.dm".to_string());
    let err = m.verify().unwrap_err();
    assert!(
        err.contains("desconhecida"),
        "esperava permissão desconhecida, veio: {err}"
    );
    assert!(!is_known_permission("messages.read.dm"));

    // O grant de permissão fora do catálogo também é recusado em apps vivos.
    let (m, p2) = signed();
    let v = m.verify().unwrap();
    let mut publishers = PublisherDirectory::default();
    publishers.trust(&p2.fp());
    let mut reg = AppRegistry::default();
    reg.install(&v, &publishers, &[], 1_000)
        .expect("instala sem grants");
    assert!(reg.grant("kanban", "fs.raw").is_err());
    assert!(!reg.authorize("kanban", "fs.raw"));
}

#[test]
fn escalada_de_permissao_bloqueada() {
    let publisher = Publisher::new();
    let mut b = body();
    b.publisher_fp = publisher.fp();
    let m = publisher.sign_manifest(&b);
    let mut publishers = PublisherDirectory::default();
    publishers.trust(&m.body.publisher_fp);
    let v = m.verify().unwrap();
    let mut reg = AppRegistry::default();
    reg.install(&v, &publishers, &["channels.read".to_string()], 1_000)
        .expect("instala");

    // Declarada no manifesto, mas o usuário não concedeu: negada por padrão.
    assert!(!reg.authorize("kanban", "storage.kv"));
    // O usuário pode conceder o que foi declarado.
    reg.grant("kanban", "storage.kv").expect("dentro do teto");
    assert!(reg.authorize("kanban", "storage.kv"));
    // Nunca o que não foi declarado — nem via grant, nem na instalação de
    // outro app do mesmo publisher (id diferente, sem replay no caminho).
    let mut outro = body();
    outro.id = "poll".to_string();
    outro.name = "Poll".to_string();
    outro.publisher_fp = v.publisher_fp.clone();
    let v2 = publisher
        .sign_manifest(&outro)
        .verify()
        .expect("app-irmão é válido");
    assert!(reg
        .install(&v2, &publishers, &["net.p2p".to_string()], 2_000)
        .is_err());
    assert!(!reg.authorize("poll", "net.p2p"));
    assert!(!reg.authorize("kanban", "net.p2p"));
}

#[test]
fn revogacao_remove_acesso_e_nada_e_concedido_por_padrao() {
    let (m, p) = signed();
    let mut publishers = PublisherDirectory::default();
    publishers.trust(&p.fp());
    let v = m.verify().unwrap();
    let mut reg = AppRegistry::default();
    reg.install(
        &v,
        &publishers,
        &["channels.read".to_string(), "storage.kv".to_string()],
        1_000,
    )
    .expect("instala");
    // Revogação derruba o acesso na hora.
    reg.revoke("kanban", "channels.read").expect("revoga");
    assert!(!reg.authorize("kanban", "channels.read"));
    assert!(
        reg.authorize("kanban", "storage.kv"),
        "revogação é cirúrgica"
    );
    // Revogar de novo é idempotente.
    reg.revoke("kanban", "channels.read").expect("idempotente");
    // App ausente recusa revogação.
    assert!(reg.revoke("fantasma", "channels.read").is_err());
}

#[test]
fn hash_errado_ou_arquivo_fora_do_manifesto_rejeitado() {
    let (m, _p) = signed();
    let v = m.verify().unwrap();
    // Conteúdo divergente do hash declarado.
    let err = verify_file(&v, "app/main.json", b"adulterado").unwrap_err();
    assert!(
        err.contains("adulterado"),
        "esperava hash divergente, veio: {err}"
    );
    // Arquivo que não está no pacote.
    assert!(verify_file(&v, "app/extra.js", b"{}").is_err());
    // Caminho de escape nem entra no manifesto.
    assert!(!valid_rel_path("../fuga.js"));
    assert!(!valid_rel_path("/etc/passwd"));
    assert!(!valid_rel_path("app\\win.js"));
}

#[test]
fn replay_de_versao_antiga_ou_igual_rejeitado() {
    let p = Publisher::new();
    let fp = p.fp();
    let mut publishers = PublisherDirectory::default();
    publishers.trust(&fp);

    // 1.2.0 instala.
    let mut b120 = body();
    b120.publisher_fp = fp.clone();
    let v120 = p.sign_manifest(&b120).verify().unwrap();
    let mut reg = AppRegistry::default();
    reg.install(&v120, &publishers, &["channels.read".to_string()], 1_000)
        .expect("1.2.0 instala");

    // Mesma versão com hash diferente = troca disfarçada; recusa.
    let mut b_troca = b120.clone();
    b_troca.files.clear();
    b_troca.files.insert(
        "app/main.json".to_string(),
        blake3::hash(b"outro conteudo").to_hex().to_string(),
    );
    let v_troca = p.sign_manifest(&b_troca).verify().unwrap();
    assert!(
        reg.install(&v_troca, &publishers, &[], 2_000).is_err(),
        "versão igual não reinstala"
    );

    // Versão mais velha = replay clássico; recusa.
    let mut b_old = b120.clone();
    b_old.version = "1.1.9".to_string();
    let v119 = p.sign_manifest(&b_old).verify().unwrap();
    let err = reg.install(&v119, &publishers, &[], 3_000).unwrap_err();
    assert!(
        err.contains("replay"),
        "esperava replay recusado, veio: {err}"
    );
    assert_eq!(reg.get("kanban").unwrap().version, "1.2.0");

    // Versão nova instala.
    let mut b_new = b120.clone();
    b_new.version = "1.3.0".to_string();
    let v130 = p.sign_manifest(&b_new).verify().unwrap();
    reg.install(&v130, &publishers, &["channels.read".to_string()], 4_000)
        .expect("1.3.0 instala");
    assert_eq!(reg.get("kanban").unwrap().version, "1.3.0");
}

#[test]
fn limite_de_rede_e_armazenamento_por_app() {
    let cap = 1_000u64;
    let mut ledger = UsageLedger::default();
    // Dentro da cota.
    ledger
        .try_consume_net("kanban", cap, 600, 0)
        .expect("primeiro consumo");
    // Estoura o teto da janela.
    assert!(ledger.try_consume_net("kanban", cap, 500, 1_000).is_err());
    // Ainda cabe o restante.
    ledger
        .try_consume_net("kanban", cap, 400, 2_000)
        .expect("cabe o resto");
    // Pedido maior que o próprio orçamento é recusado de cara.
    assert!(ledger
        .try_consume_net("kanban", cap, cap + 1, 3_000)
        .is_err());
    // Janela de 24h passou: orçamento volta.
    ledger
        .try_consume_net("kanban", cap, cap, DAY_MS + APP_NET_WINDOW_MS)
        .expect("janela renovada");

    // Armazenamento: sobe até a cota, negar acima, liberar com delta negativo.
    ledger
        .storage_delta("kanban", cap, 700)
        .expect("dentro da cota");
    assert!(ledger.storage_delta("kanban", cap, 400).is_err());
    ledger.storage_delta("kanban", cap, -300).expect("libera");
    assert_eq!(ledger.storage_used("kanban"), 400);
}

#[test]
fn conversas_privadas_ficam_fora_do_modelo() {
    // Nenhuma capacidade conhecida toca DM/grupo 1:1: instalar um app num
    // servidor nunca abre conversa privada.
    for (name, _) in distorrent_core::bots::KNOWN_PERMISSIONS {
        assert!(
            !name.contains("dm") && !name.contains("private") && !name.contains("direct"),
            "capacidade {name} não pode tocar conversa privada"
        );
    }
    assert!(!is_known_permission("messages.read.dm"));
    assert!(!is_known_permission("messages.read.private"));
}

#[test]
fn semver_ordena_pre_release_abaixo_da_final() {
    let pre = SemVer::parse("1.0.0-pre").unwrap();
    let fin = SemVer::parse("1.0.0").unwrap();
    assert!(pre < fin);
    assert!(SemVer::parse("1.0.0").unwrap() > SemVer::parse("0.9.9").unwrap());
    assert!(SemVer::parse("1.0.10").unwrap() > SemVer::parse("1.0.9").unwrap());
    assert!(
        SemVer::parse("01.0.0").is_err(),
        "zero à esquerda é semver inválido"
    );
    assert!(SemVer::parse("1.0").is_err());
}

#[test]
fn segundo_publisher_nao_sequestra_id_de_app_instalado() {
    let a = Publisher::new();
    let b = Publisher::new();
    let mut publishers = PublisherDirectory::default();
    publishers.trust(&a.fp());
    publishers.trust(&b.fp());

    let mut b1 = body();
    b1.publisher_fp = a.fp();
    let v1 = a.sign_manifest(&b1).verify().unwrap();
    let mut reg = AppRegistry::default();
    reg.install(&v1, &publishers, &[], 1_000)
        .expect("app do publisher A instala");

    // Publisher B, também confiável, publica 2.0 do MESMO id: recusa.
    let mut b2 = b1.clone();
    b2.version = "2.0.0".to_string();
    b2.publisher_fp = b.fp();
    let v2 = b.sign_manifest(&b2).verify().unwrap();
    let err = reg
        .install(&v2, &publishers, &[], 2_000)
        .expect_err("sequestro de id deve ser recusado");
    assert!(
        err.contains("sequestro"),
        "esperava sequestro recusado, veio: {err}"
    );
    assert_eq!(reg.get("kanban").unwrap().publisher_fp, a.fp());
}

#[test]
fn relogio_rebobinado_nao_renova_quota_de_rede() {
    // No core o relógio é monotônico por app: timestamp do passado é
    // ignorado. O frontend nunca fornece o relógio — o host usa o tempo do
    // sistema (commands_apps::now_ms), então nem pular para frente é
    // possível na prática; aqui provamos a defesa do core contra rebobinar.
    let cap = 1_000u64;
    let t0 = 1_700_000_000_000i64;
    let mut ledger = UsageLedger::default();
    ledger
        .try_consume_net("kanban", cap, cap, t0)
        .expect("esgota a cota");
    // Rebobinar não descarta os gastos nem renova a cota.
    assert!(
        ledger
            .try_consume_net("kanban", cap, 1, t0 - APP_NET_WINDOW_MS)
            .is_err(),
        "rebobinar o relógio não pode renova a cota"
    );
    assert!(
        ledger.try_consume_net("kanban", cap, 1, t0 - 1).is_err(),
        "um milissegundo atrás também não renova"
    );
    // Avanço real da janela: orçamento volta.
    ledger
        .try_consume_net("kanban", cap, cap, t0 + APP_NET_WINDOW_MS + 1)
        .expect("janela real renovada");
}

#[test]
fn novo_app_instalado_sem_grants_nao_tem_nada() {
    let (m, p) = signed();
    let mut publishers = PublisherDirectory::default();
    publishers.trust(&p.fp());
    let v: VerifiedApp = m.verify().unwrap();
    let mut reg = AppRegistry::default();
    reg.install(&v, &publishers, &[], 1_000)
        .expect("instala sem concessões");
    for (name, _) in distorrent_core::bots::KNOWN_PERMISSIONS {
        assert!(!reg.authorize("kanban", name), "{name} deve nascer negada");
    }
}

#[test]
fn pacote_precisa_bater_todos_os_hashes_e_nao_aceita_extra() {
    let (m, _p) = signed();
    let v = m.verify().expect("manifesto íntegro");
    let mut files = BTreeMap::new();
    files.insert("app/main.json".to_string(), b"{}".to_vec());
    verify_package(&v, &files).expect("pacote exato passa");

    let mut adulterado = files.clone();
    adulterado.insert("app/main.json".to_string(), b"{\"x\":1}".to_vec());
    assert!(
        verify_package(&v, &adulterado)
            .unwrap_err()
            .contains("hash divergente"),
        "conteúdo trocado tem que falhar"
    );

    let mut faltando = files.clone();
    faltando.remove("app/main.json");
    assert!(
        verify_package(&v, &faltando)
            .unwrap_err()
            .contains("ausente"),
        "arquivo do manifesto não pode faltar"
    );

    let mut extra = files.clone();
    extra.insert("app/backdoor.js".to_string(), b"x".to_vec());
    assert!(
        verify_package(&v, &extra)
            .unwrap_err()
            .contains("fora do manifesto"),
        "arquivo não assinado não pode entrar"
    );
}

#[test]
fn orcamento_de_cpu_por_minuto_e_memoria_sao_aplicados() {
    let t0 = 1_700_000_000_000i64;
    let mut ledger = UsageLedger::default();
    ledger
        .try_consume_cpu("kanban", 50_000, 30_000, t0)
        .expect("primeira metade");
    ledger
        .try_consume_cpu("kanban", 50_000, 20_000, t0)
        .expect("fecha o minuto");
    assert!(
        ledger.try_consume_cpu("kanban", 50_000, 1, t0).is_err(),
        "um milissegundo a mais estoura o orçamento"
    );
    assert!(
        ledger
            .try_consume_cpu("kanban", 50_000, 50_001, t0)
            .is_err(),
        "pedido acima do teto é recusado"
    );
    // Janela real: 60 s depois os gastos antigos saem.
    let depois = t0 + 60_001;
    ledger
        .try_consume_cpu("kanban", 50_000, 30_000, depois)
        .expect("janela renovada");
    // Rebobinar o relógio não devolve cota.
    assert!(
        ledger
            .try_consume_cpu("kanban", 50_000, 20_001, t0 - 5_000)
            .is_err(),
        "timestamp do passado não renova CPU"
    );

    let mut memoria = UsageLedger::default();
    assert_eq!(memoria.memory_reserve("kanban", 1_000, 600).unwrap(), 600);
    assert!(memoria.memory_reserve("kanban", 1_000, 500).is_err());
    assert_eq!(memoria.memory_release("kanban", 200), 400);
    assert_eq!(memoria.memory_reserve("kanban", 1_000, 600).unwrap(), 1_000);
    assert!(memoria.memory_reserve("kanban", 1_000, 1).is_err());
    assert_eq!(memoria.memory_release("kanban", 5_000), 0);
}

#[test]
fn limites_de_cpu_e_memoria_sao_validados_no_manifesto() {
    let p = Publisher::new();
    let casos = [
        (0u64, 64 * 1024 * 1024u64),
        (APP_CPU_MS_PER_MIN_MAX + 1, 64 * 1024 * 1024),
        (30_000, 0),
        (30_000, APP_MEMORY_MAX_BYTES + 1),
    ];
    for (cpu, mem) in casos {
        let mut b = body();
        b.publisher_fp = p.fp();
        b.limits.cpu_ms_per_min = cpu;
        b.limits.memory_bytes = mem;
        let err = p
            .sign_manifest(&b)
            .verify()
            .expect_err("limite fora da faixa deve falhar");
        assert!(
            err.contains("fora da faixa"),
            "esperava limite recusado, veio: {err}"
        );
    }

    // Manifesto antigo sem os campos novos usa o padrão seguro.
    let mut raw = serde_json::to_value(limits()).unwrap();
    let obj = raw.as_object_mut().unwrap();
    obj.remove("cpu_ms_per_min");
    obj.remove("memory_bytes");
    let antigo: AppLimits = serde_json::from_value(raw).unwrap();
    assert_eq!(antigo.cpu_ms_per_min, 30_000);
    assert_eq!(antigo.memory_bytes, 64 * 1024 * 1024);
}

#[test]
fn registro_persistido_revalida_entradas_antes_de_carregar() {
    let (m, p) = signed();
    let mut publishers = PublisherDirectory::default();
    publishers.trust(&p.fp());
    assert_eq!(publishers.list(), vec![p.fp()]);
    let v = m.verify().unwrap();
    let mut reg = AppRegistry::default();
    reg.install(&v, &publishers, &["channels.read".to_string()], 1_000)
        .unwrap();

    let snapshot = reg.snapshot();
    let recarregado = AppRegistry::load(snapshot.clone()).expect("snapshot válido recarrega");
    assert_eq!(recarregado.get("kanban").unwrap().granted.len(), 1);

    let mut escalada = snapshot.clone();
    escalada
        .get_mut("kanban")
        .unwrap()
        .granted
        .push("messages.send".to_string());
    assert!(
        AppRegistry::load(escalada)
            .unwrap_err()
            .contains("escalada"),
        "grant não declarado no disco é recusado"
    );

    let mut versao = snapshot.clone();
    versao.get_mut("kanban").unwrap().version = "9.9.9".to_string();
    assert!(
        AppRegistry::load(versao).unwrap_err().contains("semver"),
        "versão inconsistente é recusada"
    );

    let mut origem = snapshot.clone();
    origem.get_mut("kanban").unwrap().publisher_fp = "ABCDEF123456".to_string();
    assert!(
        AppRegistry::load(origem).unwrap_err().contains("publisher"),
        "publisher inválido é recusado"
    );

    let mut limite = snapshot;
    limite.get_mut("kanban").unwrap().limits.cpu_ms_per_min = 0;
    assert!(
        AppRegistry::load(limite)
            .unwrap_err()
            .contains("fora da faixa"),
        "limite zerado no disco é recusado"
    );
}
