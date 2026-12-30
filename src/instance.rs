//! Single-instance support: the first instance listens on a loopback socket whose
//! port and token live in the data directory; later instances forward their paths
//! to it and exit. Implemented with std only.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn lock_path() -> PathBuf {
    crate::config::data_dir().join("instance.lock")
}

#[derive(Default)]
struct Shared {
    pending: Vec<Vec<PathBuf>>,
    ctx: Option<egui::Context>,
}

/// Receiving side kept by the primary instance.
pub struct Inbox {
    shared: Arc<Mutex<Shared>>,
}

impl Inbox {
    /// Repaint this context when paths arrive.
    pub fn set_ctx(&self, ctx: egui::Context) {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).ctx = Some(ctx);
    }

    /// Path lists forwarded by other instances since the last call.
    pub fn take(&self) -> Vec<Vec<PathBuf>> {
        std::mem::take(&mut self.shared.lock().unwrap_or_else(|e| e.into_inner()).pending)
    }
}

fn read_lock() -> Option<(u16, String)> {
    let s = std::fs::read_to_string(lock_path()).ok()?;
    let mut it = s.split_whitespace();
    let port = it.next()?.parse().ok()?;
    let token = it.next()?.to_string();
    Some((port, token))
}

/// Try to hand the paths to a running instance. Returns true when it accepted them.
pub fn forward(paths: &[PathBuf]) -> bool {
    let Some((port, token)) = read_lock() else { return false };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { return false };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut msg = token.into_bytes();
    for p in paths {
        let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        msg.push(0);
        msg.extend_from_slice(abs.to_string_lossy().as_bytes());
    }
    if stream.write_all(&msg).is_err() || stream.shutdown(std::net::Shutdown::Write).is_err() {
        return false;
    }
    let mut ack = [0u8; 2];
    stream.read_exact(&mut ack).is_ok() && &ack == b"ok"
}

/// Become the primary instance: listen for forwarded paths.
pub fn listen() -> Option<Inbox> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let token = format!("{:x}{:x}", nanos, std::process::id());
    let p = lock_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&p, format!("{port} {token}\n")).ok()?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    let shared2 = shared.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = Vec::new();
            if stream.read_to_end(&mut buf).is_err() {
                continue;
            }
            let mut parts = buf.split(|&b| b == 0);
            if parts.next() != Some(token.as_bytes()) {
                continue;
            }
            let paths: Vec<PathBuf> = parts.filter(|p| !p.is_empty()).map(|p| PathBuf::from(String::from_utf8_lossy(p).to_string())).collect();
            let _ = stream.write_all(b"ok");
            let mut g = shared2.lock().unwrap_or_else(|e| e.into_inner());
            g.pending.push(paths);
            if let Some(ctx) = &g.ctx {
                ctx.request_repaint();
            }
        }
    });
    Some(Inbox { shared })
}
