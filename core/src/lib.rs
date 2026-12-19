//! What every desktop shell of Distributor shares (the Tauri build in `desktop/`, the Rust one in `rust/`): the bridge the
//! website calls (`window.NativePush`, `native.rs`), the notifications worker (`push.rs`), updates (`update.rs`), which
//! links open in the window (`links.rs`), how a download is kept (`download.rs`), what the website is told about the shell
//! (`agent.rs`) and the script it runs first (`shell.js`). A shell only makes a window around the website and answers the
//! `Host` for what only it can do. Nothing of the server, and no secret, is here.

pub mod agent;
pub mod crash;
pub mod download;
#[cfg(target_os = "linux")]
pub mod graphics;
pub mod instance;
pub mod journal;
pub mod links;
pub mod native;
pub mod offline;
pub mod push;
#[cfg(target_os = "linux")]
pub mod theme;
pub mod trace;
pub mod tray;
pub mod window_state;
pub mod update;

#[cfg(target_os = "macos")]
pub mod macos;

/// The website this app is made for (`RPD_UPSTREAM_URL`, set when it was built).
pub const UPSTREAM: &str = env!("RPD_UPSTREAM_URL");
/// The addresses that open in the app, not the browser, beside the website's family (`RPD_IN_APP_URLS`).
pub const IN_APP_URLS: &str = env!("RPD_IN_APP_URLS");

/// What a shell does for the bridge: the few things the system lets only the window's own toolkit do.
pub trait Host: Send + Sync {
    /// The app's version, as the shell was built.
    fn version(&self) -> String;
    /// The build's own name in its package names (`rust`), empty for the default WebKit build.
    fn engine(&self) -> &'static str {
        ""
    }
    /// The system's print panel (macOS only: the other web views have `window.print()`).
    fn print(&self);
    /// Runs on the thread the system's UI wants (macOS asks for the location from it).
    fn on_main_thread(&self, job: fn());
    /// Quits (Windows: so the installer can replace the files).
    fn exit(&self);
    /// Quits and opens again.
    fn restart(&self);
    /// The words of the tray menu, in the page's language (it hands them over: `native.rs`, "strings").
    fn labels(&self, _open: &str, _quit: &str) {}
}

/// The script every shell runs in the page before its own, to run first: `window.NativePush` and the macOS title bar. A shell
/// provides `window.__RPD_SHELL__ = { native(message) -> Promise, drag(), maximize() }` before this runs.
pub const SHELL_JS: &str = include_str!("shell.js");

/// Looks up the website's address in a thread of its own, at the very start, so the system's resolver has it by the time the web
/// view asks (a first look-up is often tens of milliseconds). Nothing else is learned or kept.
pub fn warm() {
    std::thread::spawn(|| {
        let Ok(site) = UPSTREAM.parse::<url::Url>() else {
            return;
        };
        if let (Some(host), Some(port)) = (site.host_str(), site.port_or_known_default()) {
            let _ = std::net::ToSocketAddrs::to_socket_addrs(&(host, port));
        }
    });
}

/// Where the web view keeps its login, cookies and storage, as the Tauri build does (`id.co.ramaputra.dms` in the user's local
/// data folder, and `EBWebView` inside it on Windows), so a person stays signed in across starts and across builds. None on macOS,
/// whose web view keeps them itself.
pub fn web_data_dir() -> Option<std::path::PathBuf> {
    if cfg!(target_os = "macos") {
        return None;
    }
    let folder = dirs::data_local_dir()?.join("id.co.ramaputra.dms");
    Some(if cfg!(target_os = "windows") { folder.join("EBWebView") } else { folder })
}

/// The user's downloads folder, where a save panel opens.
pub fn download_dir() -> Option<std::path::PathBuf> {
    dirs::download_dir()
}
