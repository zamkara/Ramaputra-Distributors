//! A download is saved as a copy, where the user says: the file comes down to a temporary place first, and when it is
//! complete the system's own save panel asks where to keep it (its name and language are the system's), then the file
//! manager shows it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::webview::DownloadEvent;
use tauri::{AppHandle, Manager, Webview};
use tauri_plugin_dialog::DialogExt;

const TEMP_PREFIX: &str = "distributor-download-";

/// The save panel's title, in the page's language (the page hands it over: `native.rs`, "strings").
static TITLE: Mutex<String> = Mutex::new(String::new());

pub fn set_title(title: &str) {
    if let Ok(mut held) = TITLE.lock() {
        *held = title.to_owned();
    }
}

pub fn handle(webview: Webview, event: DownloadEvent<'_>) -> bool {
    match event {
        DownloadEvent::Requested { destination, .. } => {
            let name = destination.file_name().unwrap_or_default().to_owned();
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            let folder = std::env::temp_dir().join(format!("{TEMP_PREFIX}{stamp}"));
            if fs::create_dir_all(&folder).is_err() {
                return false;
            }
            *destination = folder.join(name);
        }
        DownloadEvent::Finished {
            path: Some(temp),
            success: true,
            ..
        } => save_copy(webview.app_handle().clone(), temp),
        DownloadEvent::Finished {
            path: Some(temp), ..
        } => discard(&temp),
        _ => {}
    }
    true
}

fn save_copy(app: AppHandle, temp: PathBuf) {
    let name = temp
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut dialog = app.dialog().file().set_file_name(name);
    if let Some(title) = TITLE.lock().ok().filter(|title| !title.is_empty()) {
        dialog = dialog.set_title(title.as_str());
    }
    if let Ok(downloads) = app.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    dialog.save_file(move |chosen| {
        let target = chosen.and_then(|path| path.into_path().ok());
        if let Some(target) = target.filter(|target| fs::copy(&temp, target).is_ok()) {
            crate::native::reveal(&target);
        }
        discard(&temp);
    });
}

/// Removes the temporary folder of a download, and only that.
fn discard(temp: &Path) {
    if let Some(folder) = temp.parent().filter(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(TEMP_PREFIX))
    }) {
        let _ = fs::remove_dir_all(folder);
    }
}
