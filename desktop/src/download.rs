//! The Tauri side of a download (`distributor_core::download` has the rest): the web view's events, and the save panel.

use tauri::webview::DownloadEvent;
use tauri::{AppHandle, Manager, Webview};
use tauri_plugin_dialog::DialogExt;

use distributor_core::download;

pub fn handle(webview: Webview, event: DownloadEvent<'_>) -> bool {
    match event {
        DownloadEvent::Requested { destination, .. } => {
            let name = destination.file_name().unwrap_or_default().to_owned();
            match download::temporary(&name) {
                Some(path) => *destination = path,
                None => return false,
            }
        }
        DownloadEvent::Finished {
            path: Some(temp),
            success: true,
            ..
        } => save_copy(webview.app_handle().clone(), temp),
        DownloadEvent::Finished {
            path: Some(temp), ..
        } => download::discard(&temp),
        _ => {}
    }
    true
}

fn save_copy(app: AppHandle, temp: std::path::PathBuf) {
    let name = temp
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut dialog = app.dialog().file().set_file_name(name);
    if let Some(title) = download::title() {
        dialog = dialog.set_title(title);
    }
    if let Ok(downloads) = app.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    dialog.save_file(move |chosen| {
        download::keep(&temp, chosen.and_then(|path| path.into_path().ok()));
    });
}
