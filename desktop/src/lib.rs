//! Distributor desktop app: a native window around the website (`RPD_UPSTREAM_URL`, set at build time, as for Android
//! and iOS). Nothing of the server, and no secret, is in the app. What a browser would ask the user for is the
//! system's job here, and goes through `native.rs`.

#[cfg(target_os = "macos")]
mod macos;
mod native;

use std::path::PathBuf;

use serde_json::Value;
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Names the shell to the website (`desktopAgent`, `materialAgent` in the web repo's `app/utils/push.ts`), which renders per
/// shell: `DistributorMaterial` says the window is see-through, so the page leaves its base colours to the system.
const USER_AGENT: &str =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15 DistributorDesktop/";

/// Whether the system paints behind the page: macOS and Windows always do (below); on Linux only a compositor that blurs a
/// see-through window by itself does (Hyprland). GNOME cannot blur behind an app, and KDE only when asked, so those stay solid.
fn material() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
        || std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
        || std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|desktop| desktop.eq_ignore_ascii_case("hyprland"))
}

/// Runs on a worker thread (async), because answering may wait for the user at a system dialog.
#[tauri::command]
async fn native(app: tauri::AppHandle, message: Value) -> Option<Value> {
    tauri::async_runtime::spawn_blocking(move || native::handle(&app, &message))
        .await
        .ok()
        .flatten()
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![native])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            macos::install_notification_delegate();
            let url = env!("RPD_UPSTREAM_URL").parse().expect("RPD_UPSTREAM_URL");
            let script = format!(
                "window.__DISTRIBUTOR_OS__ = '{}';\n{}",
                std::env::consts::OS,
                include_str!("shell.js")
            );
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Distributor")
                .inner_size(1440.0, 900.0)
                .min_inner_size(800.0, 600.0)
                .user_agent(&format!(
                    "{USER_AGENT}{}{}",
                    app.package_info().version,
                    if material() {
                        " DistributorMaterial"
                    } else {
                        ""
                    }
                ))
                .initialization_script(script)
                // window.open and target="_blank" go to the default browser, as in Safari's own links to other sites.
                .on_new_window(|url, _| {
                    native::open(url.as_str());
                    NewWindowResponse::Deny
                })
                // Exports and files land in Downloads, and the file manager shows where.
                .on_download(|webview, event| {
                    match event {
                        DownloadEvent::Requested { destination, .. } => {
                            if let Ok(dir) = webview.app_handle().path().download_dir() {
                                let name = destination
                                    .file_name()
                                    .map(PathBuf::from)
                                    .unwrap_or_default();
                                *destination = dir.join(name);
                            }
                        }
                        #[cfg(target_os = "macos")]
                        DownloadEvent::Finished {
                            path: Some(path),
                            success: true,
                            ..
                        } => {
                            let _ = std::process::Command::new("open")
                                .arg("-R")
                                .arg(path)
                                .spawn();
                        }
                        _ => {}
                    }
                    true
                });
            // No frame on macOS: the page runs under the title bar and the traffic lights float over it (`shell.js` makes room and drags).
            #[cfg(target_os = "macos")]
            let builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            // See-through where the system paints behind the page (`material()`): macOS's sidebar material, Windows 11's Mica, and
            // on Linux what the compositor does with it. The page leaves its base colours off (the web repo's `desktop-material.css`).
            let builder = builder.transparent(material());
            #[cfg(target_os = "macos")]
            let effect = tauri::window::Effect::Sidebar;
            #[cfg(target_os = "windows")]
            let effect = tauri::window::Effect::Mica;
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            let builder = builder.effects(
                tauri::window::EffectsBuilder::new()
                    .effect(effect)
                    .state(tauri::window::EffectState::FollowsWindowActiveState)
                    .build(),
            );
            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Distributor");
}
