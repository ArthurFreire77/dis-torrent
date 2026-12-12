// Adaptive Resource Manager (DI 12): sensores reais do dispositivo + limites
// manuais. Sensor que não existe na plataforma fica `None`; nunca vira zero.
// CPU é delta entre duas leituras — a primeira chamada só prepara a base.

use super::*;
use distorrent_core::net::engine::resource_manager::{ResourceLimits, ResourceSample};
use std::sync::Mutex;

const KV_MAX_OPS: &str = "system.resource.max_ops";
const KV_PAUSE_BG: &str = "system.resource.pause_background";

static CPU_LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);

fn pct(v: f32) -> Option<f32> {
    v.is_finite().then(|| v.clamp(0.0, 100.0))
}

#[cfg(target_os = "windows")]
fn cpu_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    fn ticks(ft: &FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
    }
    let mut idle = unsafe { std::mem::zeroed::<FILETIME>() };
    let mut kernel = unsafe { std::mem::zeroed::<FILETIME>() };
    let mut user = unsafe { std::mem::zeroed::<FILETIME>() };
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    Some((ticks(&idle), ticks(&kernel) + ticks(&user)))
}

#[cfg(target_os = "linux")]
fn cpu_times() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let f: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|v| v.parse().ok())
        .collect();
    if f.len() < 5 {
        return None;
    }
    let idle = f[3] + f.get(4).copied().unwrap_or(0);
    Some((idle, f.iter().sum()))
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn cpu_times() -> Option<(u64, u64)> {
    None
}

fn cpu_pct() -> Option<f32> {
    let now = cpu_times()?;
    let mut last = CPU_LAST.lock().unwrap_or_else(|e| e.into_inner());
    let prev = last.replace(now);
    let (prev_idle, prev_total) = prev?;
    let (idle, total) = now;
    if total <= prev_total {
        return None;
    }
    let delta = (total - prev_total) as f64;
    let busy = delta - idle.saturating_sub(prev_idle) as f64;
    pct(((busy / delta) * 100.0) as f32)
}

#[cfg(target_os = "windows")]
fn ram_pct() -> Option<f32> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = unsafe { std::mem::zeroed::<MEMORYSTATUSEX>() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 || m.ullTotalPhys == 0 {
        return None;
    }
    let used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
    pct((used as f64 * 100.0 / m.ullTotalPhys as f64) as f32)
}

#[cfg(target_os = "linux")]
fn ram_pct() -> Option<f32> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let field = |name: &str| -> Option<u64> {
        text.lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
            .map(|kb| kb * 1024)
    };
    let total = field("MemTotal:")?;
    if total == 0 {
        return None;
    }
    let available = field("MemAvailable:").or_else(|| {
        let free = field("MemFree:")?;
        let buffers = field("Buffers:").unwrap_or(0);
        let cached = field("Cached:").unwrap_or(0);
        Some(free + buffers + cached)
    })?;
    let used = total.saturating_sub(available);
    pct((used as f64 * 100.0 / total as f64) as f32)
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn ram_pct() -> Option<f32> {
    None
}

#[cfg(target_os = "windows")]
fn battery() -> (Option<f32>, Option<bool>) {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut st = unsafe { std::mem::zeroed::<SYSTEM_POWER_STATUS>() };
    if unsafe { GetSystemPowerStatus(&mut st) } == 0 {
        return (None, None);
    }
    // 255 = desconhecido; 128 em BatteryFlag = sem bateria.
    let level = (st.BatteryLifePercent != 255).then_some(st.BatteryLifePercent as f32);
    let charging = (st.ACLineStatus != 255).then_some(st.ACLineStatus == 1);
    (level, charging)
}

#[cfg(target_os = "linux")]
fn battery() -> (Option<f32>, Option<bool>) {
    let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") else {
        return (None, None);
    };
    for entry in rd.flatten() {
        let dir = entry.path();
        let kind = std::fs::read_to_string(dir.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }
        let level = std::fs::read_to_string(dir.join("capacity"))
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .and_then(pct);
        let status = std::fs::read_to_string(dir.join("status")).unwrap_or_default();
        let charging = match status.trim() {
            "Charging" | "Full" => Some(true),
            "Discharging" => Some(false),
            _ => None,
        };
        return (level, charging);
    }
    (None, None)
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn battery() -> (Option<f32>, Option<bool>) {
    (None, None)
}

pub(crate) fn limits_from_store(store: &Store) -> ResourceLimits {
    let max_concurrent_ops = store
        .kv_get(KV_MAX_OPS)
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|v| (1..=64).contains(v));
    let pause_background = match store.kv_get(KV_PAUSE_BG).as_deref() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    };
    ResourceLimits {
        max_concurrent_ops,
        pause_background,
    }
}

#[tauri::command]
pub(crate) fn resource_status(state: State<AppState>) -> Result<serde_json::Value, String> {
    let status = engine(&state)?.resource_status();
    serde_json::to_value(status).map_err(err)
}

/// Coleta sensores do host e, opcionalmente, os que só a WebView conhece
/// (bateria/estado online). Devolve a política resultante.
#[tauri::command]
pub(crate) fn resource_probe(
    state: State<AppState>,
    online: Option<bool>,
    battery_pct: Option<f32>,
    battery_charging: Option<bool>,
) -> Result<serde_json::Value, String> {
    let eng = engine(&state)?;
    let (free, total) = crate::download_target::free_space(&state.data_dir)
        .ok()
        .filter(|(_, total)| *total > 0)
        .map_or((None, None), |(f, t)| (Some(f), Some(t)));
    let (native_level, native_charging) = battery();
    let sample = ResourceSample {
        cpu_pct: cpu_pct(),
        ram_pct: ram_pct(),
        battery_pct: battery_pct
            .and_then(pct)
            .or_else(|| native_level.and_then(pct)),
        battery_charging: battery_charging.or(native_charging),
        net_kbps: None,
        online,
        concurrent_ops: Some(eng.online_peer_fps().len() as u32),
        storage_free_bytes: free,
        storage_total_bytes: total,
    };
    eng.resource_observe(sample);
    serde_json::to_value(eng.resource_status()).map_err(err)
}

#[tauri::command]
pub(crate) fn resource_set_limits(
    state: State<AppState>,
    max_concurrent_ops: Option<u32>,
    pause_background: Option<bool>,
) -> Result<serde_json::Value, String> {
    if let Some(v) = max_concurrent_ops {
        if !(1..=64).contains(&v) {
            return Err(err(
                "limite de operações simultâneas deve ficar entre 1 e 64",
            ));
        }
    }
    let store = open_store(&state)?;
    store
        .kv_set(
            KV_MAX_OPS,
            max_concurrent_ops
                .map(|v| v.to_string())
                .as_deref()
                .unwrap_or(""),
        )
        .map_err(err)?;
    store
        .kv_set(
            KV_PAUSE_BG,
            match pause_background {
                Some(true) => "1",
                Some(false) => "0",
                None => "",
            },
        )
        .map_err(err)?;
    let eng = engine(&state)?;
    eng.resource_set_limits(ResourceLimits {
        max_concurrent_ops,
        pause_background,
    });
    serde_json::to_value(eng.resource_status()).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentual_invalido_vira_none() {
        assert_eq!(pct(f32::NAN), None);
        assert_eq!(pct(f32::INFINITY), None);
        assert_eq!(pct(-3.0), Some(0.0));
        assert_eq!(pct(130.0), Some(100.0));
    }
}
