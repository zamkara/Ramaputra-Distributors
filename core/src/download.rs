//! A download is saved as a copy, where the user says: the file comes down to a temporary place first, and when it is
//! complete the system's own save panel asks where to keep it (its name and language are the system's), then the file
//! manager shows it. The shell gives the web view's download events and the save panel; the rest is here.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const TEMP_PREFIX: &str = "distributor-download-";

/// The save panel's title, in the page's language (the page hands it over: `native.rs`, "strings").
static TITLE: Mutex<String> = Mutex::new(String::new());

pub fn set_title(title: &str) {
    if let Ok(mut held) = TITLE.lock() {
        *held = title.to_owned();
    }
}

/// The save panel's title, when the page has given one.
pub fn title() -> Option<String> {
    TITLE.lock().ok().filter(|title| !title.is_empty()).map(|title| title.clone())
}

/// Where a download of this name comes down to first: a folder of its own in the temporary place.
pub fn temporary(name: &std::ffi::OsStr) -> Option<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let folder = std::env::temp_dir().join(format!("{TEMP_PREFIX}{stamp}"));
    fs::create_dir_all(&folder).ok()?;
    Some(folder.join(name))
}

/// The copy is made where the user chose, and shown in the file manager; the temporary file goes either way.
pub fn keep(temp: &Path, chosen: Option<PathBuf>) {
    if let Some(target) = chosen.filter(|target| fs::copy(temp, target).is_ok()) {
        crate::native::reveal(&target);
    }
    discard(temp);
}

/// Removes the temporary folder of a download, and only that.
pub fn discard(temp: &Path) {
    if let Some(folder) = temp.parent().filter(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(TEMP_PREFIX))
    }) {
        let _ = fs::remove_dir_all(folder);
    }
}
