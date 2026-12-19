//! A small log of what the app did, for finding what went wrong: `logs/distributor.log` in the app's data folder, a few hundred
//! kilobytes at most (the old half is kept as `distributor.log.1`). It holds steps and errors, never page content, addresses
//! with their query, tokens or accounts. The crash report (`crash.rs`) carries its tail.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 256 * 1024;

pub fn folder() -> Option<PathBuf> {
    let dir = dirs::data_local_dir()?.join("id.co.ramaputra.dms").join("logs");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// One line, with the time (seconds since 1970, UTC: no time zone to get wrong).
pub fn note(text: &str) {
    let Some(dir) = folder() else {
        return;
    };
    let file = dir.join("distributor.log");
    if fs::metadata(&file).is_ok_and(|meta| meta.len() > LIMIT) {
        let _ = fs::rename(&file, dir.join("distributor.log.1"));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    if let Ok(mut out) = OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(out, "{now} {text}");
    }
}

/// The last `count` lines, oldest first.
pub fn tail(count: usize) -> Vec<String> {
    let Some(file) = folder().map(|dir| dir.join("distributor.log")) else {
        return Vec::new();
    };
    let text = fs::read_to_string(file).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].iter().map(|line| (*line).to_owned()).collect()
}
