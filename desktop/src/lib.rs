//! Distributor desktop app: a native window around the website (`RPD_UPSTREAM_URL`, set at build time, as for Android
//! and iOS). Nothing of the server, and no secret, is in the app. What a browser would ask the user for is the
//! system's job here, and goes through `native.rs`.

mod download;
mod links;
#[cfg(target_os = "macos")]
mod macos;
mod native;
mod push;
mod update;

use serde_json::Value;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{Manager, Url, WebviewUrl, WebviewWindowBuilder};

/// Names the shell to the website (`desktopAgent`, `materialAgent` in the web repo's `app/utils/push.ts`), which renders per
/// shell: `DistributorMaterial` says the window is see-through, so the page leaves its base colours to the system.
fn user_agent(version: &str) -> String {
    // The system's own, as its web view says it: claiming another system's would make the page assume its keys and ways.
    #[cfg(target_os = "macos")]
    let system = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15".to_owned();
    #[cfg(target_os = "windows")]
    let system = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0".to_owned();
    #[cfg(target_os = "linux")]
    let system = format!(
        "Mozilla/5.0 (X11; Linux {}) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        std::env::consts::ARCH
    );
    let material = if material() {
        " DistributorMaterial"
    } else {
        ""
    };
    format!("{system} DistributorDesktop/{version}{material}")
}

/// Whether the system paints behind the page: only on macOS, where the window is see-through with the sidebar material.
/// Windows and Linux keep the page's own colours, which suit their windows.
fn material() -> bool {
    cfg!(target_os = "macos")
}

/// The page may use the camera, the microphone and the location, as the app's own, only while it is the website this app is
/// made for; the system still asks the user where it has such a gate (macOS), or has its privacy settings (Windows).
/// Without this WebKitGTK refuses all three on Linux.
fn permission(webview: tauri::Webview, kind: PermissionKind) -> PermissionResponse {
    let site = env!("RPD_UPSTREAM_URL").parse::<Url>().ok();
    let here = webview.url().ok();
    let trusted =
        matches!((site, here), (Some(site), Some(here)) if site.origin() == here.origin());
    match kind {
        PermissionKind::Camera | PermissionKind::Microphone | PermissionKind::Geolocation
            if trusted =>
        {
            PermissionResponse::Allow
        }
        _ => PermissionResponse::Default,
    }
}

/// The page does not zoom with a pinch on the touchpad: WebKitGTK takes it before the page sees it, so it is stopped here.
/// The size of things is the person's choice in Appearance (the web repo's `useZoomLock` does the same for the other systems).
#[cfg(target_os = "linux")]
fn lock_zoom(window: &tauri::WebviewWindow) {
    use gtk::prelude::WidgetExt;
    let _ = window.with_webview(|webview| {
        webview.inner().connect_event(|_, event| {
            let pinch = event.event_type() == gtk::gdk::EventType::TouchpadPinch;
            if pinch {
                gtk::glib::Propagation::Stop
            } else {
                gtk::glib::Propagation::Proceed
            }
        });
    });
}

/// Runs on a worker thread (async), because answering may wait for the user at a system dialog.
#[tauri::command]
async fn native(app: tauri::AppHandle, message: Value) -> Option<Value> {
    tauri::async_runtime::spawn_blocking(move || native::handle(&app, &message))
        .await
        .ok()
        .flatten()
}

/// `distributor --worker`: only the notifications worker, with no window, started at login (`push.rs`).
pub fn worker() -> ! {
    push::run()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![native])
        .setup(|app| {
            // The worker that fetches the account's notifications while the app is open (`push.rs`).
            std::thread::spawn(push::run);
            #[cfg(target_os = "macos")]
            macos::install_notification_delegate();
            let url = env!("RPD_UPSTREAM_URL").parse().expect("RPD_UPSTREAM_URL");
            let handle = app.handle().clone();
            let script = format!(
                "window.__DISTRIBUTOR_OS__ = '{}';\n{}",
                std::env::consts::OS,
                include_str!("shell.js")
            );
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Distributor")
                .inner_size(1440.0, 900.0)
                .min_inner_size(800.0, 600.0)
                .user_agent(&user_agent(&app.package_info().version.to_string()))
                .initialization_script(script)
                // window.open and target="_blank" go to the default browser, as in Safari's own links to other sites; the website's
                // other apps and the single sign-on open in this window instead (`links.rs`), without the website's bridges.
                .on_new_window(move |url, _| {
                    let window = links::in_app(&url)
                        .then(|| handle.get_webview_window("main"))
                        .flatten();
                    match window {
                        Some(window) => {
                            let _ = window.navigate(url);
                        }
                        None => native::open(url.as_str()),
                    }
                    NewWindowResponse::Deny
                })
                // A download is saved as a copy where the user says (`download.rs`).
                .on_download(download::handle)
                .on_permission_request(permission);
            // No frame on macOS: the page runs under the title bar and the traffic lights float over it (`shell.js` makes room and drags).
            #[cfg(target_os = "macos")]
            let builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            // See-through, with macOS's sidebar material behind the page; the page leaves its base colours off (the web repo's
            // `desktop-material.css`).
            let builder = builder.transparent(material());
            #[cfg(target_os = "macos")]
            let builder = builder.effects(
                tauri::window::EffectsBuilder::new()
                    .effect(tauri::window::Effect::Sidebar)
                    .state(tauri::window::EffectState::FollowsWindowActiveState)
                    .build(),
            );
            #[cfg(target_os = "linux")]
            lock_zoom(&builder.build()?);
            #[cfg(not(target_os = "linux"))]
            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Distributor");
}
