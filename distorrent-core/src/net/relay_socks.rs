// Relay socks: parte de net/relay.rs.
// Irmao do relay.rs; usa os tipos la declarados via super::*.

use super::*;

pub fn move_spawn_tunnel(
    listener: std::net::TcpListener,
    proxy: String,
    target: crate::net::socks5::SocksTarget,
) {
    std::thread::spawn(move || loop {
        match listener.accept() {
            Ok((down, _)) => {
                let (proxy, target) = (proxy.clone(), target.clone());
                std::thread::spawn(move || {
                    forward_via_socks(down, &proxy, &target).ok();
                });
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}

pub fn forward_streams(down: std::net::TcpStream, up: std::net::TcpStream) -> std::io::Result<()> {
    down.set_nodelay(true).ok();
    up.set_nodelay(true).ok();
    let mut down_c = down.try_clone()?;
    let mut up_c = up.try_clone()?;
    let uplink = std::thread::spawn(move || {
        let _ = std::io::copy(&mut down_c, &mut up_c);
    });
    let mut down = down;
    let mut up = up;
    let _ = std::io::copy(&mut up, &mut down);
    let _ = up.shutdown(std::net::Shutdown::Both);
    let _ = down.shutdown(std::net::Shutdown::Both);
    uplink.join().ok();
    Ok(())
}

pub fn forward_via_socks(
    down: std::net::TcpStream,
    proxy: &str,
    target: &crate::net::socks5::SocksTarget,
) -> std::io::Result<()> {
    let up = crate::net::socks5::socks5_connect_sync(proxy, target).map_err(|e| {
        tracing::debug!(%proxy, "túnel socks: circuito não abriu ({e})");
        std::io::Error::other(e.to_string())
    })?;
    forward_streams(down, up)
}

/// Proxy HTTP CONNECT local que encaminha pelo SOCKS5 já configurado. O
/// rumqttc usa o hostname real do broker para SNI/certificado e o TCP passa
/// pelo CONNECT; sem isso, TLS contra o endereço local do túnel falharia.
pub struct LocalConnectProxy {
    pub addr: std::net::SocketAddr,
}

impl LocalConnectProxy {
    pub fn spawn(proxy: String, allowed: Vec<(String, u16)>) -> Result<Self> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .map_err(|e| DistorrentError::Protocol(format!("bind do proxy CONNECT local: {e}")))?;
        let addr = listener
            .local_addr()
            .map_err(|e| DistorrentError::Protocol(format!("endereço do proxy CONNECT: {e}")))?;
        std::thread::spawn(move || loop {
            match listener.accept() {
                Ok((down, _)) => {
                    let proxy = proxy.clone();
                    let allowed = allowed.clone();
                    std::thread::spawn(move || serve_connect(down, &proxy, &allowed));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        });
        Ok(Self { addr })
    }
}

fn serve_connect(mut down: std::net::TcpStream, proxy: &str, allowed: &[(String, u16)]) {
    use std::io::{Read, Write};
    down.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut buf = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    while buf.len() < 8192 && !buf.ends_with(b"\r\n\r\n") {
        match down.read(&mut byte) {
            Ok(1) => buf.push(byte[0]),
            _ => return,
        }
    }
    if !buf.ends_with(b"\r\n\r\n") {
        let _ = down.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
        return;
    }
    let text = String::from_utf8_lossy(&buf);
    let Some(linha) = text.lines().next() else {
        return;
    };
    let mut partes = linha.split_whitespace();
    if partes.next() != Some("CONNECT") {
        let _ = down.write_all(b"HTTP/1.1 405 Method Not Allowed\r\n\r\n");
        return;
    }
    let Some(alvo) = partes.next() else {
        return;
    };
    let Ok((host, porta)) = crate::net::socks5::split_host_port(alvo) else {
        let _ = down.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
        return;
    };
    if !allowed
        .iter()
        .any(|(h, p)| h.eq_ignore_ascii_case(&host) && *p == porta)
    {
        let _ = down.write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n");
        return;
    }
    let alvo = crate::net::socks5::SocksTarget::Host(host, porta);
    let up = match crate::net::socks5::socks5_connect_sync(proxy, &alvo) {
        Ok(s) => s,
        Err(_) => {
            let _ = down.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n");
            return;
        }
    };
    if down
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .is_err()
    {
        return;
    }
    down.set_read_timeout(None).ok();
    let _ = forward_streams(down, up);
}

impl SocksTunnel {
    pub fn spawn(proxy: String, target_host: String, target_port: u16) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback túnel");
        let local_addr = listener.local_addr().expect("local_addr túnel");
        let target = crate::net::socks5::SocksTarget::Host(target_host, target_port);
        move_spawn_tunnel(listener, proxy, target);
        Self { local_addr }
    }
}
