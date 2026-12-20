//! One running Freyr per user. The first instance holds an exclusive lock on
//! `instance.lock` (released by the OS even after a crash) and listens on a
//! loopback port; a second launch asks it to come to the front, then exits.

use std::{
    fs::File,
    io::{BufRead, BufReader, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

const LOCK_FILE: &str = "instance.lock";
const INFO_FILE: &str = "instance.json";
const SHOW: &str = "FREYR-SHOW";

#[derive(Serialize, Deserialize)]
struct Info {
    port: u16,
    token: String,
}

/// The running instance: keep it alive for the lifetime of the process.
pub struct Instance {
    _lock: File,
    info_path: PathBuf,
    /// Receives a message each time another launch asks to be shown.
    pub show_requests: Option<mpsc::Receiver<()>>,
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.info_path);
    }
}

pub enum Role {
    Primary(Instance),
    /// Another instance is running and was asked to show itself.
    Secondary,
}

/// Becomes the primary instance, or signals the existing one.
/// `wait` lets a freshly updated binary wait for its predecessor to exit.
pub fn acquire(dir: &Path, wait: Duration) -> std::io::Result<Role> {
    std::fs::create_dir_all(dir)?;
    let lock = File::options().create(true).truncate(false).write(true).open(dir.join(LOCK_FILE))?;
    let deadline = Instant::now() + wait;
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                signal_existing(dir);
                return Ok(Role::Secondary);
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }

    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
    let token = random_token();
    let info = Info { port: listener.local_addr()?.port(), token: token.clone() };
    let info_path = dir.join(INFO_FILE);
    let tmp = dir.join(".instance.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&info).unwrap_or_default())?;
    std::fs::rename(&tmp, &info_path)?;

    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("freyr-instance".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            if read_request(stream, &token) && tx.send(()).is_err() {
                break;
            }
        }
    })?;
    Ok(Role::Primary(Instance { _lock: lock, info_path, show_requests: Some(rx) }))
}

/// Checks one connection: a single short line `FREYR-SHOW <token>`.
fn read_request(stream: TcpStream, token: &str) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    let mut reader = BufReader::new(std::io::Read::take(stream, 256));
    if reader.read_line(&mut line).is_err() {
        return false;
    }
    let expected = format!("{SHOW} {token}");
    constant_time_eq(line.trim_end().as_bytes(), expected.as_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn signal_existing(dir: &Path) {
    let Some(info) = std::fs::read(dir.join(INFO_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Info>(&b).ok())
    else {
        return;
    };
    // We were just launched by the user, so we may hand foreground rights on.
    #[cfg(windows)]
    // SAFETY: plain Win32 call without pointers.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
    }
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, info.port));
    if let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
        let _ = writeln!(stream, "{SHOW} {}", info.token);
    }
}

fn random_token() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_launch_signals_the_first() {
        let dir = std::env::temp_dir().join(format!("freyr-instance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let Role::Primary(first) = acquire(&dir, Duration::ZERO).unwrap() else {
            panic!("first launch must be primary");
        };
        // The lock is per handle, so a second acquire in this process is refused.
        assert!(matches!(acquire(&dir, Duration::ZERO).unwrap(), Role::Secondary));
        first.show_requests.as_ref().unwrap().recv_timeout(Duration::from_secs(5)).expect("show request");
        drop(first);
        assert!(matches!(acquire(&dir, Duration::ZERO).unwrap(), Role::Primary(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrong_token_is_ignored() {
        assert!(!constant_time_eq(b"FREYR-SHOW abc", b"FREYR-SHOW abd"));
        assert!(constant_time_eq(b"x", b"x"));
    }
}
