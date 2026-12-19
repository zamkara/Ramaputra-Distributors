//! When the app dies, it leaves a report a person (or the agent they ask) can read, as Omarchy does for its programs: a plain
//! text file in `crashes/` with the version, the system, what the app was doing (`journal.rs`) and, for a panic, where it
//! happened. Two ways in: a panic writes its report at once; a marker file, made at start and removed at a normal exit, shows the
//! next start that the last run ended some other way (a crash of the process itself, the system killing it), and that start
//! writes the report. Nothing leaves the machine: reports are files. `distributor --diagnose` prints the latest one.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::journal;

fn root() -> Option<PathBuf> {
    let dir = dirs::data_local_dir()?.join("id.co.ramaputra.dms");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub fn folder() -> Option<PathBuf> {
    let dir = root()?.join("crashes");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

/// The system, as a report needs it: no names, no paths of the person's own.
fn system(version: &str) -> String {
    let text = format!(
        "version: {version}\nos: {} {}\nsession: {}\ndesktop: {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
        std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
    );
    #[cfg(target_os = "linux")]
    let text = match fs::read_to_string("/proc/sys/kernel/osrelease") {
        Ok(kernel) => format!("{text}kernel: {}\n", kernel.trim()),
        Err(_) => text,
    };
    text
}

fn write_report(kind: &str, version: &str, detail: &str) -> Option<PathBuf> {
    let file = folder()?.join(format!("crash-{}.txt", now()));
    let mut text = format!("Distributor crash report\nkind: {kind}\n{}\n", system(version));
    text.push_str(&format!("--- detail\n{detail}\n--- recent log (newest last)\n"));
    for line in journal::tail(80) {
        text.push_str(&line);
        text.push('\n');
    }
    fs::write(&file, text).ok()?;
    prune();
    Some(file)
}

/// Twenty reports at most.
fn prune() {
    let Some(dir) = folder() else {
        return;
    };
    let mut files: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    files.sort();
    for old in files.iter().take(files.len().saturating_sub(20)) {
        let _ = fs::remove_file(old);
    }
}

fn marker() -> Option<PathBuf> {
    Some(root()?.join("running"))
}

/// Call once at the start of the app (not the worker). Returns the report of the last run, when that one did not end normally.
pub fn start(version: &'static str) -> Option<PathBuf> {
    let previous = marker().filter(|marker| marker.exists()).and_then(|marker| {
        let started = fs::read_to_string(&marker).unwrap_or_default();
        write_report(
            "the last run did not end normally",
            version,
            &format!("it began at {} (seconds since 1970); the app was killed or crashed without a panic", started.trim()),
        )
    });
    if let Some(marker) = marker() {
        let _ = fs::write(marker, now().to_string());
    }
    std::panic::set_hook(Box::new(move |info| {
        let trace = std::backtrace::Backtrace::force_capture();
        let detail = format!("{info}\n{trace}");
        journal::note(&format!("panic: {info}"));
        write_report("panic", version, &detail);
    }));
    // The system asking the app to end (logging out, shutting down) is a normal exit.
    let _ = ctrlc::set_handler(|| {
        finish();
        std::process::exit(0);
    });
    previous
}

/// Call on every normal way out.
pub fn finish() {
    if let Some(marker) = marker() {
        let _ = fs::remove_file(marker);
    }
}

/// The newest report, for `--diagnose`.
pub fn latest() -> Option<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder()?).ok()?.flatten().map(|entry| entry.path()).collect();
    files.sort();
    files.pop()
}

/// `distributor --diagnose`: the newest report, and where the rest are, to read or to hand to the agent.
pub fn diagnose() {
    match latest() {
        Some(file) => {
            println!("{}\n", file.display());
            println!("{}", fs::read_to_string(&file).unwrap_or_default());
        }
        None => println!("No crash report."),
    }
    if let Some(folder) = folder() {
        println!("Reports: {}", folder.display());
    }
    if let Some(logs) = journal::folder() {
        println!("Log: {}", logs.join("distributor.log").display());
    }
}
