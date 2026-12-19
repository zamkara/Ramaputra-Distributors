//! The window comes back as it was left: its size, where it was, and whether it was maximized. Kept in the app's data folder,
//! in logical pixels (the screen's scale is not the same on every start). A position that no screen shows any more is dropped.

use std::fs;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Saved {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

fn file() -> Option<std::path::PathBuf> {
    Some(dirs::data_local_dir()?.join("id.co.ramaputra.dms").join("window.json"))
}

pub fn load() -> Option<Saved> {
    let saved: Saved = serde_json::from_slice(&fs::read(file()?).ok()?).ok()?;
    // Sizes a person could not have chosen: ignored.
    (saved.width >= 400.0 && saved.height >= 300.0 && saved.width <= 20000.0 && saved.height <= 20000.0).then_some(saved)
}

pub fn save(state: &Saved) {
    if let (Some(file), Ok(bytes)) = (file(), serde_json::to_vec(state)) {
        if let Some(parent) = file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(file, bytes);
    }
}

fn page_file() -> Option<std::path::PathBuf> {
    Some(dirs::data_local_dir()?.join("id.co.ramaputra.dms").join("page.txt"))
}

/// The page the window was on when it closed, to open on it again: only the website's own pages, and never the sign-in or
/// sign-out, which are where a person is sent when they must, not where they were.
pub fn page() -> Option<url::Url> {
    let url: url::Url = fs::read_to_string(page_file()?).ok()?.trim().parse().ok()?;
    let home: url::Url = crate::UPSTREAM.parse().ok()?;
    let path = url.path();
    let own = url.origin() == home.origin() && !path.starts_with("/login") && !path.starts_with("/logout");
    own.then_some(url)
}

pub fn save_page(url: &str) {
    if let Some(file) = page_file() {
        let _ = fs::write(file, url);
    }
}

/// What to keep when the window closes: maximized, the old size and place stay (they are where it goes back to), else the new.
pub fn next(previous: Option<Saved>, now: Saved) -> Saved {
    match (now.maximized, previous) {
        (true, Some(old)) => Saved { maximized: true, ..old },
        _ => now,
    }
}

/// True when the window's top-left corner (logical) lies on one of the screens, given as `(x, y, width, height)` in logical
/// pixels, with a margin so that a title bar always can be grabbed.
pub fn on_a_screen(saved: &Saved, screens: &[(f64, f64, f64, f64)]) -> bool {
    screens.iter().any(|&(x, y, width, height)| {
        saved.x >= x - 8.0 && saved.y >= y - 8.0 && saved.x + 80.0 <= x + width && saved.y + 40.0 <= y + height
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, maximized: bool) -> Saved {
        Saved { x, y, width: 1000.0, height: 700.0, maximized }
    }

    #[test]
    fn a_maximized_close_keeps_the_size_it_goes_back_to() {
        let old = at(10.0, 10.0, false);
        let now = Saved { width: 1920.0, height: 1080.0, ..at(0.0, 0.0, true) };
        assert_eq!(next(Some(old), now), Saved { maximized: true, ..old });
        assert_eq!(next(None, now), now);
        assert_eq!(next(Some(old), at(50.0, 60.0, false)), at(50.0, 60.0, false));
    }

    #[test]
    fn a_position_off_every_screen_is_dropped() {
        let screens = [(0.0, 0.0, 1920.0, 1080.0)];
        assert!(on_a_screen(&at(100.0, 100.0, false), &screens));
        assert!(!on_a_screen(&at(2500.0, 100.0, false), &screens));
        assert!(!on_a_screen(&at(100.0, 100.0, false), &[]));
    }
}
