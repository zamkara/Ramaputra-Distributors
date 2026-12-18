//! What the web app asks of its shell through `window.NativePush` (the same bridge the Android and iOS apps give it:
//! `app/utils/push.ts` in the web repo), answered by the system. `macos.rs` has macOS's permissions; `push.rs` the
//! notifications the page registers the device for. The theme is not asked of the page at all: the window follows the
//! system's.

use serde_json::Value;

#[cfg(target_os = "macos")]
use crate::macos;

pub fn open(url: &str) {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(target_os = "windows")]
    let opener = "explorer";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    let _ = std::process::Command::new(opener).arg(url).spawn();
}

/// Shows a file in the file manager, selected where the system can: macOS `open -R`, Windows `explorer /select,"…"`, and on
/// Linux the freedesktop `FileManager1.ShowItems` call (Nautilus, Dolphin, Nemo and others answer it), else its folder.
pub fn reveal(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let shown = tauri::Url::from_file_path(path).is_ok_and(|uri| {
            std::process::Command::new("dbus-send")
                .args([
                    "--session",
                    "--print-reply",
                    "--dest=org.freedesktop.FileManager1",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                ])
                .arg(format!("array:string:{uri}"))
                .arg("string:")
                .output()
                .is_ok_and(|done| done.status.success())
        });
        if let Some(folder) = path.parent().filter(|_| !shown) {
            open(&folder.to_string_lossy());
        }
    }
}

/// The system's page for a setting the page cannot change. Best effort: where there is none, nothing opens.
#[cfg(not(target_os = "macos"))]
fn settings(location: bool) {
    #[cfg(target_os = "windows")]
    // The documented Settings URIs (Microsoft: "Launch the Windows Settings app").
    open(if location {
        "ms-settings:privacy-location"
    } else {
        "ms-settings:notifications"
    });
    #[cfg(target_os = "linux")]
    {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let _ = if desktop.contains("KDE") {
            // Plasma has no location setting.
            if location {
                return;
            }
            std::process::Command::new("systemsettings")
                .arg("kcm_notifications")
                .spawn()
        } else {
            std::process::Command::new("gnome-control-center")
                .arg(if location { "privacy" } else { "notifications" })
                .spawn()
        };
    }
}

/// What a desktop without a permission gate for notifications says: they are allowed, and the website may register the
/// device (`installationId`) for the notifications it fetches itself (`push.rs`).
#[cfg(not(target_os = "macos"))]
fn answer(request: u64) -> Value {
    serde_json::json!({
        "request": request,
        "permission": "granted",
        "tools": true,
        "installationId": crate::push::installation_id(),
    })
}

/// One message from `window.NativePush.postMessage`; `Some` is what goes back as the `rpd-push` event.
pub fn handle(app: &tauri::AppHandle, message: &Value) -> Option<Value> {
    let request = message["request"].as_u64().unwrap_or(0);
    let text = |key: &str| message[key].as_str().unwrap_or("");
    match message["action"].as_str()? {
        #[cfg(target_os = "macos")]
        "status" => return macos::status(request),
        #[cfg(target_os = "macos")]
        "connect" => return macos::connect(request),
        #[cfg(not(target_os = "macos"))]
        "status" | "connect" => return Some(answer(request)),
        // macOS's web view has no window.print(); the others do.
        #[cfg(target_os = "macos")]
        "print" => {
            if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
                let _ = window.print();
            }
        }
        "test" => crate::push::show(text("title"), text("body")),
        "save" => crate::push::save(
            message["account"].as_u64().unwrap_or(0),
            text("token"),
            message["latestId"].as_u64().unwrap_or(0),
        ),
        "disconnect" => crate::push::clear(),
        // The page asks whether there is a newer release, and for it to be installed (`update.rs`).
        "update-check" => {
            let version = app.package_info().version.to_string();
            return Some(
                serde_json::json!({ "request": request, "update": crate::update::check(&version) }),
            );
        }
        "update-install" => {
            let version = app.package_info().version.to_string();
            return Some(
                serde_json::json!({ "request": request, "update": crate::update::install(app, &version) }),
            );
        }
        "strings" => crate::download::set_title(text("saveCopy")),
        #[cfg(target_os = "macos")]
        "settings" | "app" => {
            macos::notifications_settings();
            return Some(serde_json::json!({ "refresh": true }));
        }
        #[cfg(target_os = "macos")]
        "location" => {
            macos::location_settings(app);
            return Some(serde_json::json!({ "refresh": true }));
        }
        #[cfg(not(target_os = "macos"))]
        "settings" | "app" | "location" => {
            settings(message["action"] == "location");
            return Some(serde_json::json!({ "refresh": true }));
        }
        _ => {}
    }
    let _ = request;
    None
}
