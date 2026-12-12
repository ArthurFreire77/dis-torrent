// Testes do Adaptive Resource Manager (DI 12): sobrecarga, limites manuais,
// sensor ausente e recuperação. Sensor indisponível é None — nunca zero.

use super::resource_manager::{LoadLevel, ResourceLimits, ResourceManager, ResourceSample};

fn sample(
    cpu: Option<f32>,
    ram: Option<f32>,
    bat: Option<f32>,
    charging: Option<bool>,
) -> ResourceSample {
    ResourceSample {
        cpu_pct: cpu,
        ram_pct: ram,
        battery_pct: bat,
        battery_charging: charging,
        net_kbps: None,
        online: None,
        concurrent_ops: None,
        storage_free_bytes: None,
        storage_total_bytes: None,
    }
}

#[test]
fn sem_sensor_nenhum_a_politica_e_normal() {
    let mut rm = ResourceManager::default();
    let p = rm.observe(ResourceSample::default());
    assert_eq!(p.load, LoadLevel::Normal);
    assert_eq!(p.max_transfers, 4);
    assert!(p.discovery_enabled);
    assert!(!p.background_paused);
    assert_eq!(p.sync_interval_multiplier, 1.0);
}

#[test]
fn sobrecarga_de_cpu_e_ram_reduz_tarefas_de_fundo() {
    let mut rm = ResourceManager::default();
    let p = rm.observe(sample(Some(95.0), None, None, None));
    assert_eq!(p.load, LoadLevel::Saturated);
    assert_eq!(p.sync_interval_multiplier, 4.0);
    assert!(!p.discovery_enabled);
    assert!(p.background_paused);
    assert_eq!(p.max_transfers, 1);

    let p = rm.observe(sample(Some(75.0), None, None, None));
    assert_eq!(p.load, LoadLevel::Elevated);
    assert_eq!(p.sync_interval_multiplier, 2.0);
    assert_eq!(p.max_transfers, 2);
    assert!(p.discovery_enabled);

    let p = rm.observe(sample(None, Some(95.0), None, None));
    assert_eq!(p.load, LoadLevel::Saturated);
}

#[test]
fn bateria_fraca_só_pesa_sem_carregador() {
    let mut rm = ResourceManager::default();
    // Sem saber se está na tomada, bateria baixa não decide sozinha.
    let p = rm.observe(sample(None, None, Some(10.0), None));
    assert_eq!(p.load, LoadLevel::Normal);
    // Carregando: não poupa.
    let p = rm.observe(sample(None, None, Some(10.0), Some(true)));
    assert_eq!(p.load, LoadLevel::Normal);
    // Na bateria: reduz.
    let p = rm.observe(sample(None, None, Some(20.0), Some(false)));
    assert_eq!(p.load, LoadLevel::Elevated);
    let p = rm.observe(sample(None, None, Some(5.0), Some(false)));
    assert_eq!(p.load, LoadLevel::Saturated);
}

#[test]
fn limites_manuais_valem_mesmo_sem_carga() {
    let mut rm = ResourceManager::default();
    let p = rm.set_limits(ResourceLimits {
        max_concurrent_ops: Some(2),
        pause_background: Some(true),
    });
    assert_eq!(p.max_transfers, 2);
    assert!(p.background_paused);
    assert!(!p.discovery_enabled);
    assert_eq!(p.load, LoadLevel::Normal);
}

#[test]
fn teto_manual_e_saturacao_ficam_no_minimo_dos_dois() {
    let mut rm = ResourceManager::default();
    rm.set_limits(ResourceLimits {
        max_concurrent_ops: Some(3),
        pause_background: None,
    });
    let p = rm.observe(sample(Some(95.0), None, None, None));
    assert_eq!(p.load, LoadLevel::Saturated);
    assert_eq!(p.max_transfers, 1);
}

#[test]
fn ops_acima_do_teto_manual_satura() {
    let mut rm = ResourceManager::default();
    rm.set_limits(ResourceLimits {
        max_concurrent_ops: Some(2),
        pause_background: None,
    });
    let s = ResourceSample {
        concurrent_ops: Some(2),
        ..Default::default()
    };
    let p = rm.observe(s);
    assert_eq!(p.load, LoadLevel::Saturated);
}

#[test]
fn recupera_para_normal_quando_a_carga_passa() {
    let mut rm = ResourceManager::default();
    let p = rm.observe(sample(Some(95.0), Some(95.0), None, None));
    assert_eq!(p.load, LoadLevel::Saturated);
    let p = rm.observe(sample(Some(10.0), Some(30.0), Some(80.0), Some(true)));
    assert_eq!(p.load, LoadLevel::Normal);
    assert_eq!(p.sync_interval_multiplier, 1.0);
    assert_eq!(p.max_transfers, 4);
    assert!(p.discovery_enabled);
    assert!(!p.background_paused);
}

#[test]
fn disco_quase_cheio_reduz_tarefas_de_fundo() {
    let mut rm = ResourceManager::default();
    let s = ResourceSample {
        storage_free_bytes: Some(100 * 1024 * 1024),
        storage_total_bytes: Some(500 * 1024 * 1024 * 1024),
        ..Default::default()
    };
    assert_eq!(rm.observe(s).load, LoadLevel::Saturated);

    let s = ResourceSample {
        storage_free_bytes: Some(900 * 1024 * 1024),
        storage_total_bytes: Some(20 * 1024 * 1024 * 1024),
        ..Default::default()
    };
    assert_eq!(rm.observe(s).load, LoadLevel::Elevated);

    let s = ResourceSample {
        storage_free_bytes: Some(50 * 1024 * 1024 * 1024),
        storage_total_bytes: Some(500 * 1024 * 1024 * 1024),
        ..Default::default()
    };
    assert_eq!(rm.observe(s).load, LoadLevel::Normal);
}

#[test]
fn status_inclui_amostra_limites_e_politica() {
    let mut rm = ResourceManager::default();
    let vazio = rm.status();
    assert!(vazio.sample.is_none());
    assert_eq!(vazio.policy.load, LoadLevel::Normal);

    let s = sample(Some(95.0), None, None, None);
    rm.observe(s);
    rm.set_limits(ResourceLimits {
        max_concurrent_ops: Some(3),
        pause_background: None,
    });
    let st = rm.status();
    assert_eq!(st.sample, Some(s));
    assert_eq!(st.limits.max_concurrent_ops, Some(3));
    assert_eq!(st.policy.load, LoadLevel::Saturated);
}

#[test]
fn sensor_cpu_abaixo_do_zero_ou_acima_de_100_nao_quebra() {
    let mut rm = ResourceManager::default();
    let p = rm.observe(sample(Some(150.0), None, None, None));
    assert_eq!(p.load, LoadLevel::Saturated);
    let p = rm.observe(sample(Some(-5.0), None, None, None));
    assert_eq!(p.load, LoadLevel::Normal);
}
