use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const MAP_CAP: usize = 8192;

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Limits {
    pub tcp_accept_per_ip_10s: u32,
    pub tcp_accept_burst: u32,
    pub tcp_accept_global_10s: u32,
    pub tcp_accept_global_burst: u32,
    pub handshake_conc: usize,
    pub sessions_max: usize,
    pub disc_udp_per_ip_10s: u32,
    pub disc_udp_burst: u32,
    pub disc_udp_global_10s: u32,
    pub disc_udp_global_burst: u32,
    pub relay_hello_per_peer_10s: u32,
    pub relay_hello_burst: u32,
    pub frames_per_peer_10s: u32,
    pub frames_per_peer_burst: u32,
    pub bytes_per_peer_10s: u64,
    pub bytes_per_peer_burst: u64,
    pub frames_kill_per_peer_10s: u32,
    pub bytes_kill_per_peer_10s: u64,
    pub frames_global_10s: u32,
    pub frames_global_burst: u32,
    pub dial_conc: usize,
    pub chunk_req_per_peer_10s: u32,
    pub chunk_req_burst: u32,
    /// Anúncios de arquivo por peer. O catálogo é dado de rede, mas o receptor
    /// guarda linhas: sem teto, um script enche o banco com file_ids únicos.
    pub file_announce_per_peer_10s: u32,
    pub file_announce_burst: u32,
    pub file_announce_global_10s: u32,
    pub file_announce_global_burst: u32,
    pub call_sig_per_peer_10s: u32,
    pub call_sig_burst: u32,
    pub friend_req_per_peer_10s: u32,
    pub friend_req_burst: u32,
    /// Entradas num servidor público por peer: o "qualquer um entra" não é
    /// porta aberta para script — quem faz flood de join é barrado.
    pub join_attempt_per_peer_10s: u32,
    pub join_attempt_burst: u32,
    /// Atestação de build: desafio/resposta por peer. Baixo de propósito —
    /// um cliente honesto manda um desafio e uma resposta por conexão.
    pub attest_per_peer_10s: u32,
    pub attest_burst: u32,
    /// Manifestos empurrados por peer (P2P offline). Um punhado por minuto é
    /// o suficiente para sincronizar; acima disso é abuso.
    pub manifest_push_per_peer_10s: u32,
    pub manifest_push_burst: u32,
    /// Assinaturas inválidas: cada uma custa trabalho criptográfico. Passou do
    /// teto, o peer fica em silêncio até a janela virar.
    pub attest_fail_per_peer_10s: u32,
    pub attest_fail_burst: u32,
    /// Teto global de respostas de atestação em processamento simultâneo.
    pub attest_global_conc: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            tcp_accept_per_ip_10s: 30,
            tcp_accept_burst: 20,
            tcp_accept_global_10s: 120,
            tcp_accept_global_burst: 80,
            handshake_conc: 64,
            sessions_max: 256,
            disc_udp_per_ip_10s: 15,
            disc_udp_burst: 10,
            disc_udp_global_10s: 300,
            disc_udp_global_burst: 200,
            relay_hello_per_peer_10s: 12,
            relay_hello_burst: 8,
            // 3000 frames/10 s por peer = ~75 MB/s em blocos de 256 KiB.
            frames_per_peer_10s: 3000,
            frames_per_peer_burst: 1500,
            // 512 MB por 10 s por peer (~50 MB/s): rápido em LAN Gigabit, mas
            // ainda um teto — sem ele um peer malicioso (ou bug) satura a rede.
            bytes_per_peer_10s: 512 * 1024 * 1024,
            bytes_per_peer_burst: 256 * 1024 * 1024,
            frames_kill_per_peer_10s: 6000,
            bytes_kill_per_peer_10s: 4 * 1024 * 1024 * 1024,
            frames_global_10s: 20000,
            frames_global_burst: 10000,
            dial_conc: 64,
            chunk_req_per_peer_10s: 2000,
            chunk_req_burst: 1000,
            // 120/s por peer cobre bibliotecas de milhares de arquivos; o teto
            // de linhas por dono (Store) é quem impede o bloat persistente.
            file_announce_per_peer_10s: 1200,
            file_announce_burst: 600,
            file_announce_global_10s: 6000,
            file_announce_global_burst: 3000,
            call_sig_per_peer_10s: 240,
            call_sig_burst: 160,
            friend_req_per_peer_10s: 20,
            friend_req_burst: 12,
            join_attempt_per_peer_10s: 6,
            join_attempt_burst: 3,
            attest_per_peer_10s: 10,
            attest_burst: 6,
            manifest_push_per_peer_10s: 4,
            manifest_push_burst: 2,
            attest_fail_per_peer_10s: 3,
            attest_fail_burst: 2,
            attest_global_conc: 16,
        }
    }
}

fn env_num<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

impl Limits {
    pub fn from_env() -> Self {
        let d = Self::default();
        Self {
            tcp_accept_per_ip_10s: env_num(
                "DISTORRENT_LIMIT_TCP_ACCEPT_10S",
                d.tcp_accept_per_ip_10s,
            ),
            tcp_accept_burst: env_num("DISTORRENT_LIMIT_TCP_ACCEPT_BURST", d.tcp_accept_burst),
            tcp_accept_global_10s: env_num(
                "DISTORRENT_LIMIT_TCP_ACCEPT_GLOBAL_10S",
                d.tcp_accept_global_10s,
            ),
            tcp_accept_global_burst: env_num(
                "DISTORRENT_LIMIT_TCP_ACCEPT_GLOBAL_BURST",
                d.tcp_accept_global_burst,
            ),
            handshake_conc: env_num("DISTORRENT_LIMIT_HANDSHAKE_CONC", d.handshake_conc),
            sessions_max: env_num("DISTORRENT_LIMIT_SESSIONS_MAX", d.sessions_max),
            disc_udp_per_ip_10s: env_num("DISTORRENT_LIMIT_DISC_UDP_10S", d.disc_udp_per_ip_10s),
            disc_udp_burst: env_num("DISTORRENT_LIMIT_DISC_UDP_BURST", d.disc_udp_burst),
            disc_udp_global_10s: env_num(
                "DISTORRENT_LIMIT_DISC_UDP_GLOBAL_10S",
                d.disc_udp_global_10s,
            ),
            disc_udp_global_burst: env_num(
                "DISTORRENT_LIMIT_DISC_UDP_GLOBAL_BURST",
                d.disc_udp_global_burst,
            ),
            relay_hello_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_RELAY_HELLO_10S",
                d.relay_hello_per_peer_10s,
            ),
            relay_hello_burst: env_num("DISTORRENT_LIMIT_RELAY_HELLO_BURST", d.relay_hello_burst),
            frames_per_peer_10s: env_num("DISTORRENT_LIMIT_FRAMES_10S", d.frames_per_peer_10s),
            frames_per_peer_burst: env_num(
                "DISTORRENT_LIMIT_FRAMES_BURST",
                d.frames_per_peer_burst,
            ),
            bytes_per_peer_10s: env_num("DISTORRENT_LIMIT_BYTES_10S", d.bytes_per_peer_10s),
            bytes_per_peer_burst: env_num("DISTORRENT_LIMIT_BYTES_BURST", d.bytes_per_peer_burst),
            frames_kill_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_FRAMES_KILL_10S",
                d.frames_kill_per_peer_10s,
            ),
            bytes_kill_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_BYTES_KILL_10S",
                d.bytes_kill_per_peer_10s,
            ),
            frames_global_10s: env_num("DISTORRENT_LIMIT_FRAMES_GLOBAL_10S", d.frames_global_10s),
            frames_global_burst: env_num(
                "DISTORRENT_LIMIT_FRAMES_GLOBAL_BURST",
                d.frames_global_burst,
            ),
            dial_conc: env_num("DISTORRENT_LIMIT_DIAL_CONC", d.dial_conc),
            chunk_req_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_CHUNK_REQ_10S",
                d.chunk_req_per_peer_10s,
            ),
            chunk_req_burst: env_num("DISTORRENT_LIMIT_CHUNK_REQ_BURST", d.chunk_req_burst),
            file_announce_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_FILE_ANNOUNCE_10S",
                d.file_announce_per_peer_10s,
            ),
            file_announce_burst: env_num(
                "DISTORRENT_LIMIT_FILE_ANNOUNCE_BURST",
                d.file_announce_burst,
            ),
            file_announce_global_10s: env_num(
                "DISTORRENT_LIMIT_FILE_ANNOUNCE_GLOBAL_10S",
                d.file_announce_global_10s,
            ),
            file_announce_global_burst: env_num(
                "DISTORRENT_LIMIT_FILE_ANNOUNCE_GLOBAL_BURST",
                d.file_announce_global_burst,
            ),
            call_sig_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_CALL_SIG_10S",
                d.call_sig_per_peer_10s,
            ),
            call_sig_burst: env_num("DISTORRENT_LIMIT_CALL_SIG_BURST", d.call_sig_burst),
            friend_req_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_FRIEND_REQ_10S",
                d.friend_req_per_peer_10s,
            ),
            friend_req_burst: env_num("DISTORRENT_LIMIT_FRIEND_REQ_BURST", d.friend_req_burst),
            join_attempt_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_JOIN_10S",
                d.join_attempt_per_peer_10s,
            ),
            join_attempt_burst: env_num("DISTORRENT_LIMIT_JOIN_BURST", d.join_attempt_burst),
            attest_per_peer_10s: env_num("DISTORRENT_LIMIT_ATTEST_10S", d.attest_per_peer_10s),
            attest_burst: env_num("DISTORRENT_LIMIT_ATTEST_BURST", d.attest_burst),
            manifest_push_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_MANIFEST_PUSH_10S",
                d.manifest_push_per_peer_10s,
            ),
            manifest_push_burst: env_num(
                "DISTORRENT_LIMIT_MANIFEST_PUSH_BURST",
                d.manifest_push_burst,
            ),
            attest_fail_per_peer_10s: env_num(
                "DISTORRENT_LIMIT_ATTEST_FAIL_10S",
                d.attest_fail_per_peer_10s,
            ),
            attest_fail_burst: env_num("DISTORRENT_LIMIT_ATTEST_FAIL_BURST", d.attest_fail_burst),
            attest_global_conc: env_num("DISTORRENT_LIMIT_ATTEST_CONC", d.attest_global_conc),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allowed,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameVerdict {
    Allow,
    Drop(&'static str),
    Kill(&'static str),
}

#[derive(Debug, Clone, Copy)]
struct Cell {
    tokens: f64,
    last: Instant,
}

#[derive(Debug)]
struct KeyedBuckets {
    rate_per_s: f64,
    burst: f64,
    cells: HashMap<String, Cell>,
}

impl KeyedBuckets {
    fn new(rate_10s: u64, burst: u64) -> Self {
        Self {
            rate_per_s: rate_10s as f64 / 10.0,
            burst: burst as f64,
            cells: HashMap::new(),
        }
    }

    fn reconfig(&mut self, rate_10s: u64, burst: u64) {
        self.rate_per_s = rate_10s as f64 / 10.0;
        self.burst = burst as f64;
        self.cells.clear();
    }

    fn check_at(&mut self, key: &str, units: f64, now: Instant) -> bool {
        if self.cells.len() > MAP_CAP {
            self.cells.clear();
        }
        let cell = self.cells.entry(key.to_string()).or_insert(Cell {
            tokens: self.burst,
            last: now,
        });
        let dt = now.duration_since(cell.last).as_secs_f64().max(0.0);
        cell.tokens = (cell.tokens + dt * self.rate_per_s).min(self.burst);
        cell.last = now;
        if cell.tokens >= units {
            cell.tokens -= units;
            true
        } else {
            false
        }
    }

    fn forget(&mut self, key: &str) {
        self.cells.remove(key);
    }
}

#[derive(Debug)]
struct GlobalBucket {
    rate_per_s: f64,
    burst: f64,
    cell: Cell,
}

impl GlobalBucket {
    fn new(rate_10s: u64, burst: u64) -> Self {
        Self {
            rate_per_s: rate_10s as f64 / 10.0,
            burst: burst as f64,
            cell: Cell {
                tokens: burst as f64,
                last: Instant::now(),
            },
        }
    }

    fn reconfig(&mut self, rate_10s: u64, burst: u64) {
        self.rate_per_s = rate_10s as f64 / 10.0;
        self.burst = burst as f64;
        self.cell = Cell {
            tokens: burst as f64,
            last: Instant::now(),
        };
    }

    fn check_at(&mut self, units: f64, now: Instant) -> bool {
        let dt = now.duration_since(self.cell.last).as_secs_f64().max(0.0);
        self.cell.tokens = (self.cell.tokens + dt * self.rate_per_s).min(self.burst);
        self.cell.last = now;
        if self.cell.tokens >= units {
            self.cell.tokens -= units;
            true
        } else {
            false
        }
    }
}

#[derive(Debug)]
struct Slots {
    active: AtomicUsize,
    cap: AtomicUsize,
}

impl Slots {
    fn new(cap: usize) -> Arc<Self> {
        Arc::new(Self {
            active: AtomicUsize::new(0),
            cap: AtomicUsize::new(cap),
        })
    }

    fn reconfig(&self, cap: usize) {
        self.cap.store(cap, Ordering::Relaxed);
    }
}

#[derive(Debug)]
pub struct SlotGuard {
    inner: Arc<Slots>,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.inner.active.fetch_sub(1, Ordering::Relaxed);
    }
}

fn try_slot(inner: &Arc<Slots>) -> Option<SlotGuard> {
    let mut cur = inner.active.load(Ordering::Relaxed);
    loop {
        if cur >= inner.cap.load(Ordering::Relaxed) {
            return None;
        }
        match inner
            .active
            .compare_exchange_weak(cur, cur + 1, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => {
                return Some(SlotGuard {
                    inner: Arc::clone(inner),
                })
            }
            Err(atual) => cur = atual,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct RejectedCounters {
    pub tcp_accept: u64,
    pub handshake_conc: u64,
    pub disc_udp: u64,
    pub relay_hello: u64,
    pub frames_throttled: u64,
    pub sessions_killed: u64,
    pub chunk_req: u64,
    pub file_announce: u64,
    pub call_sig: u64,
    pub friend_req: u64,
    pub join_attempt: u64,
    pub dial_conc: u64,
    pub frames_allowed: u64,
    pub attest: u64,
    pub manifest_push: u64,
    /// Assinatura inválida / prova inconsistente. Contador de diagnóstico, não
    /// gatilho de banimento (o custo já é limitado pelo bucket).
    pub attest_invalid: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LimitsSnapshot {
    pub limits: Limits,
    pub rejected: RejectedCounters,
    pub active_handshakes: usize,
    pub active_dials: usize,
}

pub struct NetLimiter {
    limits: Mutex<Limits>,
    tcp_accept_ip: Mutex<KeyedBuckets>,
    tcp_accept_global: Mutex<GlobalBucket>,
    disc_udp_ip: Mutex<KeyedBuckets>,
    disc_udp_global: Mutex<GlobalBucket>,
    relay_hello: Mutex<KeyedBuckets>,
    frames_ip: Mutex<KeyedBuckets>,
    frames_kill_ip: Mutex<KeyedBuckets>,
    bytes_ip: Mutex<KeyedBuckets>,
    bytes_kill_ip: Mutex<KeyedBuckets>,
    frames_global: Mutex<GlobalBucket>,
    chunk_req: Mutex<KeyedBuckets>,
    file_announce: Mutex<KeyedBuckets>,
    file_announce_global: Mutex<GlobalBucket>,
    call_sig: Mutex<KeyedBuckets>,
    friend_req: Mutex<KeyedBuckets>,
    join_attempt: Mutex<KeyedBuckets>,
    attest: Mutex<KeyedBuckets>,
    manifest_push: Mutex<KeyedBuckets>,
    attest_fail: Mutex<KeyedBuckets>,
    handshake_slots: Arc<Slots>,
    dial_slots: Arc<Slots>,
    attest_slots: Arc<Slots>,
    rejected: Mutex<RejectedCounters>,
}

impl NetLimiter {
    pub fn from_env() -> Arc<Self> {
        let l = Limits::from_env();
        let lim = Self {
            limits: Mutex::new(l),
            tcp_accept_ip: Mutex::new(KeyedBuckets::new(
                l.tcp_accept_per_ip_10s as u64,
                l.tcp_accept_burst as u64,
            )),
            tcp_accept_global: Mutex::new(GlobalBucket::new(
                l.tcp_accept_global_10s as u64,
                l.tcp_accept_global_burst as u64,
            )),
            disc_udp_ip: Mutex::new(KeyedBuckets::new(
                l.disc_udp_per_ip_10s as u64,
                l.disc_udp_burst as u64,
            )),
            disc_udp_global: Mutex::new(GlobalBucket::new(
                l.disc_udp_global_10s as u64,
                l.disc_udp_global_burst as u64,
            )),
            relay_hello: Mutex::new(KeyedBuckets::new(
                l.relay_hello_per_peer_10s as u64,
                l.relay_hello_burst as u64,
            )),
            frames_ip: Mutex::new(KeyedBuckets::new(
                l.frames_per_peer_10s as u64,
                l.frames_per_peer_burst as u64,
            )),
            frames_kill_ip: Mutex::new(KeyedBuckets::new(
                l.frames_kill_per_peer_10s as u64,
                l.frames_kill_per_peer_10s as u64,
            )),
            bytes_ip: Mutex::new(KeyedBuckets::new(
                l.bytes_per_peer_10s,
                l.bytes_per_peer_burst,
            )),
            bytes_kill_ip: Mutex::new(KeyedBuckets::new(
                l.bytes_kill_per_peer_10s,
                l.bytes_kill_per_peer_10s,
            )),
            frames_global: Mutex::new(GlobalBucket::new(
                l.frames_global_10s as u64,
                l.frames_global_burst as u64,
            )),
            chunk_req: Mutex::new(KeyedBuckets::new(
                l.chunk_req_per_peer_10s as u64,
                l.chunk_req_burst as u64,
            )),
            file_announce: Mutex::new(KeyedBuckets::new(
                l.file_announce_per_peer_10s as u64,
                l.file_announce_burst as u64,
            )),
            file_announce_global: Mutex::new(GlobalBucket::new(
                l.file_announce_global_10s as u64,
                l.file_announce_global_burst as u64,
            )),
            call_sig: Mutex::new(KeyedBuckets::new(
                l.call_sig_per_peer_10s as u64,
                l.call_sig_burst as u64,
            )),
            friend_req: Mutex::new(KeyedBuckets::new(
                l.friend_req_per_peer_10s as u64,
                l.friend_req_burst as u64,
            )),
            join_attempt: Mutex::new(KeyedBuckets::new(
                l.join_attempt_per_peer_10s as u64,
                l.join_attempt_burst as u64,
            )),
            attest: Mutex::new(KeyedBuckets::new(
                l.attest_per_peer_10s as u64,
                l.attest_burst as u64,
            )),
            manifest_push: Mutex::new(KeyedBuckets::new(
                l.manifest_push_per_peer_10s as u64,
                l.manifest_push_burst as u64,
            )),
            attest_fail: Mutex::new(KeyedBuckets::new(
                l.attest_fail_per_peer_10s as u64,
                l.attest_fail_burst as u64,
            )),
            handshake_slots: Slots::new(l.handshake_conc),
            dial_slots: Slots::new(l.dial_conc),
            attest_slots: Slots::new(l.attest_global_conc),
            rejected: Mutex::new(RejectedCounters::default()),
        };
        Arc::new(lim)
    }

    pub fn limits(&self) -> Limits {
        *self.limits.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn reconfigure(&self, l: Limits) {
        let mut g = self.limits.lock().unwrap_or_else(|e| e.into_inner());
        *g = l;
        self.tcp_accept_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.tcp_accept_per_ip_10s as u64, l.tcp_accept_burst as u64);
        self.tcp_accept_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.tcp_accept_global_10s as u64,
                l.tcp_accept_global_burst as u64,
            );
        self.disc_udp_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.disc_udp_per_ip_10s as u64, l.disc_udp_burst as u64);
        self.disc_udp_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.disc_udp_global_10s as u64, l.disc_udp_global_burst as u64);
        self.relay_hello
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.relay_hello_per_peer_10s as u64,
                l.relay_hello_burst as u64,
            );
        self.frames_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.frames_per_peer_10s as u64, l.frames_per_peer_burst as u64);
        self.frames_kill_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.frames_kill_per_peer_10s as u64,
                l.frames_kill_per_peer_10s as u64,
            );
        self.bytes_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.bytes_per_peer_10s, l.bytes_per_peer_burst);
        self.bytes_kill_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.bytes_kill_per_peer_10s, l.bytes_kill_per_peer_10s);
        self.frames_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.frames_global_10s as u64, l.frames_global_burst as u64);
        self.chunk_req
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.chunk_req_per_peer_10s as u64, l.chunk_req_burst as u64);
        self.file_announce
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.file_announce_per_peer_10s as u64,
                l.file_announce_burst as u64,
            );
        self.file_announce_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.file_announce_global_10s as u64,
                l.file_announce_global_burst as u64,
            );
        self.call_sig
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.call_sig_per_peer_10s as u64, l.call_sig_burst as u64);
        self.friend_req
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.friend_req_per_peer_10s as u64, l.friend_req_burst as u64);
        self.join_attempt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.join_attempt_per_peer_10s as u64,
                l.join_attempt_burst as u64,
            );
        self.attest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(l.attest_per_peer_10s as u64, l.attest_burst as u64);
        self.manifest_push
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.manifest_push_per_peer_10s as u64,
                l.manifest_push_burst as u64,
            );
        self.attest_fail
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconfig(
                l.attest_fail_per_peer_10s as u64,
                l.attest_fail_burst as u64,
            );
        self.handshake_slots.reconfig(l.handshake_conc);
        self.dial_slots.reconfig(l.dial_conc);
        self.attest_slots.reconfig(l.attest_global_conc);
    }

    fn bump(&self, f: impl FnOnce(&mut RejectedCounters)) {
        let mut r = self.rejected.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut r);
    }

    pub fn allow_tcp_accept(&self, ip: IpAddr) -> Decision {
        let now = Instant::now();
        let key = ip.to_string();
        let per_ip = self
            .tcp_accept_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(&key, 1.0, now);
        if !per_ip {
            self.bump(|r| r.tcp_accept += 1);
            return Decision::Blocked;
        }
        let global = self
            .tcp_accept_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(1.0, now);
        if !global {
            self.bump(|r| r.tcp_accept += 1);
            return Decision::Blocked;
        }
        Decision::Allowed
    }

    pub fn try_handshake_slot(&self) -> Option<SlotGuard> {
        let g = try_slot(&self.handshake_slots);
        if g.is_none() {
            self.bump(|r| r.handshake_conc += 1);
        }
        g
    }

    pub fn allow_disc_datagram(&self, ip: IpAddr) -> Decision {
        let now = Instant::now();
        let key = ip.to_string();
        let per_ip = self
            .disc_udp_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(&key, 1.0, now);
        if !per_ip {
            self.bump(|r| r.disc_udp += 1);
            return Decision::Blocked;
        }
        let global = self
            .disc_udp_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(1.0, now);
        if !global {
            self.bump(|r| r.disc_udp += 1);
            return Decision::Blocked;
        }
        Decision::Allowed
    }

    pub fn allow_relay_hello(&self, peer_fp: &str) -> Decision {
        let ok = self
            .relay_hello
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.relay_hello += 1);
            Decision::Blocked
        }
    }

    pub fn allow_frame_in(&self, peer_fp: &str, wire_bytes: u64) -> FrameVerdict {
        self.allow_frame_in_at(peer_fp, wire_bytes, Instant::now())
    }

    pub fn allow_frame_in_at(&self, peer_fp: &str, wire_bytes: u64, now: Instant) -> FrameVerdict {
        let kill_frames = !self
            .frames_kill_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, now);
        if kill_frames {
            self.bump(|r| r.sessions_killed += 1);
            return FrameVerdict::Kill("flood de frames (muito acima do normal)");
        }
        let kill_bytes = wire_bytes > 0
            && !self
                .bytes_kill_ip
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .check_at(peer_fp, wire_bytes as f64, now);
        if kill_bytes {
            self.bump(|r| r.sessions_killed += 1);
            return FrameVerdict::Kill("flood de bytes (muito acima do normal)");
        }
        let th_frames = !self
            .frames_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, now);
        if th_frames {
            self.bump(|r| r.frames_throttled += 1);
            return FrameVerdict::Drop("rate de frames por peer");
        }
        let th_bytes = wire_bytes > 0
            && !self
                .bytes_ip
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .check_at(peer_fp, wire_bytes as f64, now);
        if th_bytes {
            self.bump(|r| r.frames_throttled += 1);
            return FrameVerdict::Drop("rate de bytes por peer");
        }
        if !self
            .frames_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(1.0, now)
        {
            self.bump(|r| r.frames_throttled += 1);
            return FrameVerdict::Drop("pressão global de frames");
        }
        self.bump(|r| r.frames_allowed += 1);
        FrameVerdict::Allow
    }

    pub fn allow_chunk_request(&self, peer_fp: &str) -> Decision {
        let ok = self
            .chunk_req
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.chunk_req += 1);
            Decision::Blocked
        }
    }

    /// Anúncios de arquivo: orçamento por peer e teto global. O global existe
    /// porque várias identidades novas contornam o limite individual.
    pub fn allow_file_announce(&self, peer_fp: &str) -> Decision {
        let peer_ok = self
            .file_announce
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if !peer_ok {
            self.bump(|r| r.file_announce += 1);
            return Decision::Blocked;
        }
        let global_ok = self
            .file_announce_global
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(1.0, Instant::now());
        if global_ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.file_announce += 1);
            Decision::Blocked
        }
    }

    pub fn allow_call_signal(&self, peer_fp: &str) -> Decision {
        let ok = self
            .call_sig
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.call_sig += 1);
            Decision::Blocked
        }
    }

    pub fn allow_friend_request(&self, peer_fp: &str) -> Decision {
        let ok = self
            .friend_req
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.friend_req += 1);
            Decision::Blocked
        }
    }

    /// Entrada em servidor PÚBLICO ("qualquer um entra") também é limitada:
    /// sem isto, o servidor aberto é convite para script de join em massa.
    pub fn allow_public_join(&self, peer_fp: &str) -> Decision {
        let ok = self
            .join_attempt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.join_attempt += 1);
            Decision::Blocked
        }
    }

    pub fn try_dial_slot(&self) -> Option<SlotGuard> {
        let g = try_slot(&self.dial_slots);
        if g.is_none() {
            self.bump(|r| r.dial_conc += 1);
        }
        g
    }

    /// Teto de verificações criptográficas simultâneas: uma assinatura inválida
    /// não pode virar CPU ilimitada (o atacante controla quantas manda).
    pub fn try_attest_slot(&self) -> Option<SlotGuard> {
        let g = try_slot(&self.attest_slots);
        if g.is_none() {
            self.bump(|r| r.attest += 1);
        }
        g
    }

    pub fn allow_attest(&self, peer_fp: &str) -> Decision {
        let ok = self
            .attest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.attest += 1);
            Decision::Blocked
        }
    }

    pub fn allow_manifest_push(&self, peer_fp: &str) -> Decision {
        let ok = self
            .manifest_push
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if ok {
            Decision::Allowed
        } else {
            self.bump(|r| r.manifest_push += 1);
            Decision::Blocked
        }
    }

    /// Registra uma falha de atestação (assinatura inválida / prova
    /// inconsistente). Quando o bucket estoura, o peer entra em silêncio de
    /// atestação: as respostas seguintes são descartadas SEM trabalho
    /// criptográfico até a janela recarregar.
    ///
    /// Devolve `true` enquanto ainda pode verificar.
    pub fn note_attest_failure(&self, peer_fp: &str) -> bool {
        let ok = self
            .attest_fail
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_at(peer_fp, 1.0, Instant::now());
        if !ok {
            self.bump(|r| r.attest_invalid += 1);
        }
        ok
    }

    /// Consulta SEM consumir: o peer ainda tem orçamento para uma nova
    /// tentativa de atestação? Usado antes de gastar CPU verificando.
    pub fn attest_failure_budget(&self, peer_fp: &str) -> bool {
        let b = self.attest_fail.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        b.cells
            .get(peer_fp)
            .map(|c| {
                let dt = now.duration_since(c.last).as_secs_f64().max(0.0);
                (c.tokens + dt * b.rate_per_s).min(b.burst) >= 1.0
            })
            .unwrap_or(true)
    }

    pub fn forget_peer(&self, peer_fp: &str) {
        self.frames_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.frames_kill_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.bytes_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.bytes_kill_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.relay_hello
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.chunk_req
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.file_announce
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.call_sig
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.friend_req
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.join_attempt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.attest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.manifest_push
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
        self.attest_fail
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .forget(peer_fp);
    }

    pub fn snapshot(&self) -> LimitsSnapshot {
        LimitsSnapshot {
            limits: self.limits(),
            rejected: self
                .rejected
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            active_handshakes: self.handshake_slots.active.load(Ordering::Relaxed),
            active_dials: self.dial_slots.active.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
#[path = "netlimit_tests.rs"]
mod tests;
