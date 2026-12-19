//! One copy of the app at a time: opening it again brings the open window forward instead of making a second one with its
//! own session. The first copy holds a lock file and listens on a local port (written beside the lock); a second copy finds the
//! lock taken, tells that port to show the window, and quits. A crashed copy releases its lock with it, so none goes stale.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::OnceLock;
use std::time::Duration;

static HELD: OnceLock<File> = OnceLock::new();

fn dir() -> Option<std::path::PathBuf> {
    let dir = dirs::data_local_dir()?.join("id.co.ramaputra.dms");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// True when this is the only copy (it now owns the lock; `serve` takes the calls of later ones). False when another copy is
/// open and has been told to show its window: the caller quits. When the lock cannot be made at all, the app runs anyway.
pub fn acquire() -> bool {
    let Some(dir) = dir() else {
        return true;
    };
    let Ok(lock) = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("instance.lock")) else {
        return true;
    };
    if lock.try_lock().is_ok() {
        let _ = HELD.set(lock);
        return true;
    }
    // The other copy writes its port a moment after taking the lock.
    for _ in 0..10 {
        let port = fs::read_to_string(dir.join("instance.port")).ok().and_then(|text| text.trim().parse::<u16>().ok());
        if let Some(port) = port {
            if let Ok(mut stream) = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(1)) {
                let _ = stream.write_all(b"show");
                return false;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Locked, but nobody answers: it is starting or stuck. Do not open a second one on top of it.
    false
}

/// Calls `show` whenever a later copy asks. Run once, by the copy that got `true` from `acquire`.
pub fn serve(show: impl Fn() + Send + 'static) {
    let Some(dir) = dir() else {
        return;
    };
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return;
    };
    let Ok(address) = listener.local_addr() else {
        return;
    };
    let _ = fs::write(dir.join("instance.port"), address.port().to_string());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut word = [0u8; 4];
            if stream.read_exact(&mut word).is_ok() && &word == b"show" {
                show();
            }
        }
    });
}
