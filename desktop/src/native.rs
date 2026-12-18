//! What the web app asks of its shell through `window.NativePush` (the same bridge the Android and iOS apps give it:
//! `app/utils/push.ts` in the web repo), answered by the system. `macos.rs` has the permissions. The theme is not asked of the page at all: the window follows the system's.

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

/// Shows a file in the file manager (its folder, where the system cannot select it).
pub fn reveal(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(folder) = path.parent() {
        open(&folder.to_string_lossy());
    }
}

/// One message from `window.NativePush.postMessage`; `Some` is what goes back as the `rpd-push` event.
/// Windows and Linux do not answer the permission messages yet, so the website hides what depends on them.
pub fn handle(app: &tauri::AppHandle, message: &Value) -> Option<Value> {
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    let request = message["request"].as_u64().unwrap_or(0);
    match message["action"].as_str()? {
        #[cfg(target_os = "macos")]
        "status" => return macos::status(request),
        #[cfg(target_os = "macos")]
        "connect" => return macos::connect(request),
        // macOS's web view has no window.print(); the others do.
        #[cfg(target_os = "macos")]
        "print" => {
            if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
                let _ = window.print();
            }
        }
        #[cfg(target_os = "macos")]
        "test" => macos::test(
            message["title"].as_str().unwrap_or(""),
            message["body"].as_str().unwrap_or(""),
        ),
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
        _ => {}
    }
    let _ = request;
    None
}
