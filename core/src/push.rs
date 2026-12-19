//! Notifications without a push service, as the Android app does them (`src/Push.java`): the signed-in page hands over a
//! read-only device token, and a worker asks the website for that account's unread notifications every few minutes and
//! shows them with the system's own notifications. The web view's session is never used here (its refresh token works once).
//! Contract: the backend's docs/notifications/FE_GUIDE_PUSH.md (the `android_pull` channel).
//!
//! The worker runs inside the app while it is open. On Windows and Linux an autostart entry also starts it with no window
//! (`distributor --worker`) when the user logs in, so notifications still arrive with the app closed: the Windows `Run` key
//! of the current user, and the freedesktop autostart entry. Workers share one state file and take turns on a lock file, so
//! a notification is shown once however many run.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The folder Tauri calls the app's data directory, found the same way without Tauri (the worker has no window).
const APP_DIR: &str = "id.co.ramaputra.dms";
const PERIOD: Duration = Duration::from_secs(5 * 60);
const PAGES_PER_RUN: usize = 3;
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_ANSWER: u64 = 256 * 1024;

#[derive(Serialize, Deserialize)]
struct State {
    account: u64,
    token: String,
    cursor: u64,
}

fn dir() -> Option<PathBuf> {
    let dir = dirs::data_dir()?.join(APP_DIR);
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Written readable by the user alone: the token is theirs.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

fn read_state() -> Option<State> {
    serde_json::from_slice(&fs::read(dir()?.join("push.json")).ok()?).ok()
}

fn write_state(state: &State) {
    if let (Some(dir), Ok(bytes)) = (dir(), serde_json::to_vec(state)) {
        let _ = write_private(&dir.join("push.json"), &bytes);
    }
}

/// What the website registers this device under, kept for good.
pub fn installation_id() -> String {
    let path = dir().map(|dir| dir.join("installation"));
    if let Some(known) = path.as_ref().and_then(|path| fs::read_to_string(path).ok()) {
        let known = known.trim();
        if !known.is_empty() {
            return known.to_owned();
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    if let Some(path) = path {
        let _ = fs::write(path, &id);
    }
    id
}

/// The page registered this device. The same account keeps its place; another starts from its own latest.
pub fn save(account: u64, token: &str, latest_id: u64) {
    if account == 0 || !token.starts_with("dpt_") || token.len() > 100 {
        return;
    }
    let kept = read_state().filter(|state| state.account == account);
    write_state(&State {
        account,
        token: token.to_owned(),
        cursor: kept.map_or(latest_id, |state| state.cursor),
    });
    autostart(true);
}

/// Signed out, switched off, or refused by the server: nothing of the account stays.
pub fn clear() {
    if let Some(dir) = dir() {
        let _ = fs::remove_file(dir.join("push.json"));
    }
    autostart(false);
}

/// A notification of the system's own.
pub fn show(title: &str, body: &str) {
    show_for(title, body, None);
}

/// The page a clicked notification opens: the website's own notification log, at the record (the same address the Android app's
/// notification opens). The type is checked as there: nothing else reaches the address.
fn page_for(kind: &str, id: u64) -> String {
    let kind = if !kind.is_empty() && kind.len() <= 50 && kind.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_') {
        kind
    } else {
        "none"
    };
    format!("{}/notification-log?open_type={kind}&open_id={id}", crate::UPSTREAM)
}

/// Brings the open app to that page; when the app is not open (only the worker is), starts it there.
/// Only the freedesktop servers tell the app of a click (`show_for`).
#[cfg(all(unix, not(target_os = "macos")))]
fn open_page(address: &str) {
    if crate::instance::tell(&format!("open {address}")) {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--open").arg(address).spawn();
    }
}

/// `show`, and a click on it (where the system tells the app of one) opens `page`.
pub fn show_for(title: &str, body: &str, page: Option<String>) {
    #[cfg(target_os = "macos")]
    {
        let _ = &page;
        crate::macos::test(title, body);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut notification = notify_rust::Notification::new();
        notification
            .appname("Distributor")
            .summary(title)
            .body(body);
        // A Windows toast needs the app's id, which its installer registers.
        #[cfg(target_os = "windows")]
        notification.app_id(APP_DIR);
        // The freedesktop servers tell the app of a click; a Windows toast has no such call here, and opens nothing.
        #[cfg(all(unix, not(target_os = "macos")))]
        if page.is_some() {
            notification.action("default", "Open");
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        if let (Ok(handle), Some(page)) = (notification.show(), page) {
            std::thread::spawn(move || {
                handle.wait_for_action(|action| {
                    if action == "default" {
                        open_page(&page);
                    }
                });
            });
        }
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        {
            let _ = &page;
            let _ = notification.show();
        }
    }
}

/// One run: up to a few pages of what is new, unless another worker is on it.
fn poll() {
    let Some(dir) = dir() else { return };
    let Ok(lock) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("worker.lock"))
    else {
        return;
    };
    if lock.try_lock().is_err() {
        return;
    }
    for _ in 0..PAGES_PER_RUN {
        if page() != Some(true) {
            break;
        }
    }
}

/// `Some(true)` when the server has more for this run. Failures wait for the next period.
fn page() -> Option<bool> {
    let state = read_state()?;
    let url = format!(
        "{}/api/backend/device/notifications?limit=20&after_id={}",
        crate::UPSTREAM,
        state.cursor
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        // The token goes to the website only.
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(&url)
        .header("X-Device-Token", &state.token)
        .call()
        .ok()?;
    match response.status().as_u16() {
        200 => {}
        401 => {
            clear();
            return None;
        }
        _ => return None,
    }
    let answer: Value = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_json()
        .ok()?;
    let data = &answer["data"];
    // Signed out, or another account, while the answer was on its way: show nothing of it.
    if read_state().is_none_or(|now| now.token != state.token) {
        return None;
    }
    for item in data["items"].as_array()? {
        show_for(
            item["title"].as_str().unwrap_or(""),
            item["body"].as_str().unwrap_or(""),
            Some(page_for(
                item["reference_type"].as_str().unwrap_or(""),
                item["reference_id"].as_u64().unwrap_or(0),
            )),
        );
    }
    let latest = data["latest_id"].as_u64()?;
    write_state(&State {
        cursor: latest,
        ..state
    });
    Some(data["has_more"].as_bool().unwrap_or(false) && latest > state.cursor)
}

/// For ever: what the app does in a thread while it is open, and `distributor --worker` does alone.
pub fn run() -> ! {
    run_after(Duration::ZERO)
}

/// `run`, the first look a little later: while the app is open the window starts first, and the fetch waits its turn.
pub fn run_after(delay: Duration) -> ! {
    sleep(delay);
    loop {
        poll();
        sleep(PERIOD);
    }
}

/// Starts the worker at login, so notifications arrive with the app closed. macOS has no such entry yet.
fn autostart(enable: bool) {
    #[cfg(target_os = "linux")]
    {
        let Some(entry) =
            dirs::config_dir().map(|dir| dir.join("autostart/distributor-worker.desktop"))
        else {
            return;
        };
        if !enable {
            let _ = fs::remove_file(entry);
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let text = format!(
            "[Desktop Entry]\nType=Application\nName=Distributor notifications\nExec=\"{}\" --background\nNoDisplay=true\n",
            exe.display()
        );
        if let Some(folder) = entry.parent() {
            let _ = fs::create_dir_all(folder);
        }
        let _ = fs::write(entry, text);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let mut reg = std::process::Command::new("reg");
        if enable {
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            reg.args([
                "add",
                KEY,
                "/v",
                "DistributorNotifications",
                "/t",
                "REG_SZ",
                "/d",
            ])
            .arg(format!("\"{}\" --background", exe.display()))
            .arg("/f");
        } else {
            reg.args(["delete", KEY, "/v", "DistributorNotifications", "/f"]);
        }
        let _ = reg.creation_flags(NO_WINDOW).status();
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    let _ = enable;
}
