//! One copy of the app at a time: opening it again brings the open window forward (or to the page a notification asked for)
//! instead of making a second one with its own session. The first copy holds a lock file and listens on a local port (written beside the lock); a second copy finds the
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

/// What a later copy, or a notification that was clicked, asks of the open window.
pub enum Command {
    Show,
    /// One of the website's own pages (checked: `own`).
    Open(url::Url),
}

/// The website's own page for an address, or none: nothing else is ever opened by what arrives here.
pub fn own(address: &str) -> Option<url::Url> {
    let url: url::Url = address.parse().ok()?;
    let home: url::Url = crate::UPSTREAM.parse().ok()?;
    (url.origin() == home.origin()).then_some(url)
}

/// `distributor --open <address>`: the page a clicked notification asks for.
pub fn open_argument() -> Option<url::Url> {
    let mut arguments = std::env::args();
    while let Some(argument) = arguments.next() {
        if argument == "--open" {
            return own(&arguments.next()?);
        }
    }
    None
}

fn port(dir: &std::path::Path) -> Option<u16> {
    fs::read_to_string(dir.join("instance.port")).ok().and_then(|text| text.trim().parse::<u16>().ok())
}

/// Tells an open copy what to do (`show`, or `open <address>`); false when none answers.
pub fn tell(message: &str) -> bool {
    let Some(dir) = dir() else {
        return false;
    };
    let Some(port) = port(&dir) else {
        return false;
    };
    TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(1))
        .and_then(|mut stream| stream.write_all(message.as_bytes()))
        .is_ok()
}

/// True when this is the only copy (it now owns the lock; `serve` takes the calls of later ones). False when another copy is
/// open and has been told what to do (`message`): the caller quits. When the lock cannot be made at all, the app runs anyway.
pub fn acquire(message: &str) -> bool {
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
        if tell(message) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Locked, but nobody answers: it is starting or stuck. Do not open a second one on top of it.
    false
}

/// Calls `handle` whenever a later copy asks. Run once, by the copy that got `true` from `acquire`.
pub fn serve(handle: impl Fn(Command) + Send + 'static) {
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
            let mut text = String::new();
            let _ = (&mut stream).take(4096).read_to_string(&mut text);
            match text.split_once(' ') {
                Some(("open", address)) => handle(own(address).map_or(Command::Show, Command::Open)),
                _ if text.starts_with("show") => handle(Command::Show),
                _ => {}
            }
        }
    });
}
