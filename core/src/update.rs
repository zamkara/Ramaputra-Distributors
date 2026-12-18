//! Updates without an app store, for the desktop app (the Android app has its own, `src/Update.java`). Through the bridge the
//! page asks whether a newer release exists (`update-check`) and, when the user agrees, for it to be installed
//! (`update-install`); the words and the dialog are the website's (`useAppUpdate` there).
//!
//! The release workflow publishes `latest.json` beside the packages, with each one's SHA-256. The app reads it from the latest
//! release, downloads the package of its own system and CPU, checks it against that hash, and puts it in place: Linux unpacks
//! the tarball over `~/.local/distributor.app`, macOS replaces the `.app`, Windows runs the installer once the app has quit.
//! A copy that a package manager installed (`.deb`, `.rpm`) is left to it.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The repository whose latest release this app updates from, given when it was built (`build-desktop.sh`).
const REPO: &str = env!("RPD_RELEASE_REPO");
/// `https://github.com`; only a test of the updater builds it otherwise.
const BASE: &str = env!("RPD_RELEASE_BASE");
const TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(900);
const MAX_PACKAGE: u64 = 512 * 1024 * 1024;
const TEMP_PREFIX: &str = "distributor-update-";

fn url(name: &str) -> String {
    format!("{BASE}/{REPO}/releases/latest/download/{name}")
}

/// The package of this system and CPU, as the release names it.
fn package_name(engine: &str) -> Option<String> {
    let cpu = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => return None,
    };
    let (system, extension) = match std::env::consts::OS {
        "macos" => ("macos", ".dmg"),
        "windows" => ("windows", "-setup.exe"),
        "linux" => ("linux", ".tar.gz"),
        _ => return None,
    };
    // The WebKit build keeps the names it has always had; the others carry their engine's name.
    let engine = if engine.is_empty() { String::new() } else { format!("-{engine}") };
    Some(format!("distributor-ramaputra-{system}-{cpu}{engine}{extension}"))
}

/// `1.0.25` is newer than `1.0.9`: the parts are numbers, not text.
fn newer(latest: &str, current: &str) -> bool {
    let parts = |version: &str| {
        version
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    parts(latest) > parts(current)
}

struct Release {
    version: String,
    name: String,
    sha256: String,
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn latest(engine: &str) -> Option<Release> {
    let name = package_name(engine)?;
    let mut response = agent(TIMEOUT).get(&url("latest.json")).call().ok()?;
    let manifest: Value = response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_json()
        .ok()?;
    Some(Release {
        version: manifest["version"].as_str()?.to_owned(),
        sha256: manifest["assets"][&name]["sha256"].as_str()?.to_owned(),
        name,
    })
}

/// `update-check`: `available` (with the version), `current`, or `error` (offline, or no manifest).
pub fn check(engine: &str, current: &str) -> Value {
    match latest(engine) {
        Some(release) if newer(&release.version, current) => {
            json!({ "state": "available", "version": release.version })
        }
        Some(_) => json!({ "state": "current" }),
        None => json!({ "state": "error" }),
    }
}

/// Where this copy of the app lives, which decides whether, and how, it can replace itself.
enum Place {
    /// `…/distributor.app`, unpacked from the tarball by `install`.
    Tree(PathBuf),
    /// `…/Distributor.app`.
    Bundle(PathBuf),
    Installer,
}

impl Place {
    fn of(exe: &Path) -> Option<Place> {
        if cfg!(target_os = "windows") {
            return Some(Place::Installer);
        }
        if cfg!(target_os = "macos") {
            let bundle = exe.ancestors().nth(3)?;
            return bundle
                .extension()
                .is_some_and(|extension| extension == "app")
                .then(|| Place::Bundle(bundle.to_path_buf()));
        }
        let tree = exe.parent()?.parent()?;
        (tree.file_name()? == "distributor.app").then(|| Place::Tree(tree.to_path_buf()))
    }
}

/// `update-install`: downloads, checks and installs; the app then restarts, so an answer comes back only when it did not work:
/// `managed` (a package manager's copy), `current`, or `error`.
pub fn install(host: &dyn crate::Host, current: &str) -> Value {
    let Some(release) = latest(host.engine()).filter(|release| newer(&release.version, current)) else {
        return json!({ "state": "current" });
    };
    let Some(place) = std::env::current_exe().ok().and_then(|exe| Place::of(&exe)) else {
        return json!({ "state": "managed" });
    };
    let scratch = scratch();
    let done = download(&release, &scratch).and_then(|package| match place {
        Place::Tree(tree) => replace_tree(&tree, &package),
        Place::Bundle(bundle) => replace_bundle(&bundle, &package, &scratch),
        Place::Installer => run_installer(&package),
    });
    if done.is_err() {
        let _ = fs::remove_dir_all(&scratch);
        return json!({ "state": "error" });
    }
    if cfg!(target_os = "windows") {
        host.exit();
    } else {
        let _ = fs::remove_dir_all(&scratch);
        host.restart();
    }
    json!({ "state": "installing" })
}

fn scratch() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!("{TEMP_PREFIX}{stamp}"))
}

/// The package, checked against the manifest's SHA-256 as it comes down.
fn download(release: &Release, scratch: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(scratch)?;
    let failed = |reason: &str| io::Error::other(reason.to_owned());
    let mut response = agent(DOWNLOAD_TIMEOUT)
        .get(&url(&release.name))
        .call()
        .map_err(|error| failed(&error.to_string()))?;
    let mut body = response
        .body_mut()
        .with_config()
        .limit(MAX_PACKAGE)
        .reader();
    let path = scratch.join(&release.name);
    let mut file = File::create(&path)?;
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let count = body.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        hasher.update(&chunk[..count]);
        file.write_all(&chunk[..count])?;
    }
    let sum = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if sum.eq_ignore_ascii_case(&release.sha256) {
        Ok(path)
    } else {
        Err(failed("the package does not match its checksum"))
    }
}

/// Linux: the tarball unpacked beside the app, then swapped for it. The running binary keeps its own file until it restarts.
#[cfg(any(target_os = "linux", test))]
fn replace_tree(tree: &Path, package: &Path) -> io::Result<()> {
    let prefix = tree
        .parent()
        .ok_or_else(|| io::Error::other("no folder around the app"))?;
    let staging = prefix.join(".distributor-update");
    let old = prefix.join(".distributor.app.old");
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&old);
    fs::create_dir_all(&staging)?;
    let unpacked = Command::new("tar")
        .arg("-xzf")
        .arg(package)
        .arg("-C")
        .arg(&staging)
        .status()?;
    let fresh = staging.join("distributor.app");
    if !unpacked.success() || !fresh.join("bin/distributor").is_file() {
        let _ = fs::remove_dir_all(&staging);
        return Err(io::Error::other("the package could not be unpacked"));
    }
    fs::rename(tree, &old)?;
    if let Err(error) = fs::rename(&fresh, tree) {
        let _ = fs::rename(&old, tree);
        return Err(error);
    }
    let _ = fs::remove_dir_all(&old);
    let _ = fs::remove_dir_all(&staging);
    Ok(())
}

#[cfg(not(any(target_os = "linux", test)))]
fn replace_tree(_tree: &Path, _package: &Path) -> io::Result<()> {
    Err(io::Error::other("not a tarball install"))
}

/// macOS: the disk image mounted, its app copied beside the old one and swapped for it.
#[cfg(target_os = "macos")]
fn replace_bundle(bundle: &Path, package: &Path, scratch: &Path) -> io::Result<()> {
    let parent = bundle
        .parent()
        .ok_or_else(|| io::Error::other("no folder around the app"))?;
    let mount = scratch.join("volume");
    fs::create_dir_all(&mount)?;
    let attached = Command::new("hdiutil")
        .args([
            "attach",
            "-nobrowse",
            "-noautoopen",
            "-readonly",
            "-mountpoint",
        ])
        .arg(&mount)
        .arg(package)
        .output()?;
    if !attached.status.success() {
        return Err(io::Error::other("the disk image would not open"));
    }
    let swapped = (|| {
        let source = fs::read_dir(&mount)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|extension| extension == "app"))
            .ok_or_else(|| io::Error::other("no app in the disk image"))?;
        let fresh = parent.join(".Distributor.new.app");
        let old = parent.join(".Distributor.old.app");
        let _ = fs::remove_dir_all(&fresh);
        let _ = fs::remove_dir_all(&old);
        if !Command::new("ditto")
            .arg(&source)
            .arg(&fresh)
            .status()?
            .success()
        {
            return Err(io::Error::other("the app could not be copied"));
        }
        fs::rename(bundle, &old)?;
        if let Err(error) = fs::rename(&fresh, bundle) {
            let _ = fs::rename(&old, bundle);
            return Err(error);
        }
        let _ = fs::remove_dir_all(&old);
        Ok(())
    })();
    let _ = Command::new("hdiutil")
        .arg("detach")
        .arg(&mount)
        .arg("-quiet")
        .output();
    swapped
}

#[cfg(not(target_os = "macos"))]
fn replace_bundle(_bundle: &Path, _package: &Path, _scratch: &Path) -> io::Result<()> {
    Err(io::Error::other("not a macOS app"))
}

/// Windows: the installer runs once this app has quit, then the app opens again.
#[cfg(target_os = "windows")]
fn run_installer(package: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe()?;
    // A few seconds' wait lets this app quit, so the installer can replace its files.
    let script = format!(
        "ping -n 4 127.0.0.1 >nul & \"{}\" /S & start \"\" \"{}\"",
        package.display(),
        exe.display()
    );
    Command::new("cmd")
        .raw_arg(format!("/C \"{script}\""))
        .creation_flags(NO_WINDOW)
        .spawn()
        .map(|_| ())
}

#[cfg(not(target_os = "windows"))]
fn run_installer(_package: &Path) -> io::Result<()> {
    Err(io::Error::other("not a Windows app"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("1.0.25", "1.0.9"));
        assert!(newer("2.0.0", "1.9.9"));
        assert!(!newer("1.0.25", "1.0.25"));
        assert!(!newer("1.0.9", "1.0.25"));
    }

    #[test]
    fn this_system_has_a_package_name() {
        let name = package_name("").expect("a supported system");
        assert!(name.starts_with("distributor-ramaputra-"));
    }

    #[test]
    fn a_tree_is_replaced_by_the_unpacked_package() {
        let root = scratch();
        let prefix = root.join("local");
        let tree = prefix.join("distributor.app");
        fs::create_dir_all(tree.join("bin")).unwrap();
        fs::write(tree.join("bin/distributor"), "old").unwrap();
        let made = root.join("made/distributor.app/bin");
        fs::create_dir_all(&made).unwrap();
        fs::write(made.join("distributor"), "new").unwrap();
        let package = root.join("package.tar.gz");
        let tarred = Command::new("tar")
            .arg("-czf")
            .arg(&package)
            .arg("-C")
            .arg(root.join("made"))
            .arg("distributor.app")
            .status()
            .unwrap();
        assert!(tarred.success());
        replace_tree(&tree, &package).unwrap();
        assert_eq!(
            fs::read_to_string(tree.join("bin/distributor")).unwrap(),
            "new"
        );
        assert!(!prefix.join(".distributor-update").exists());
        assert!(!prefix.join(".distributor.app.old").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_broken_package_leaves_the_app_as_it_was() {
        let root = scratch();
        let tree = root.join("local/distributor.app");
        fs::create_dir_all(tree.join("bin")).unwrap();
        fs::write(tree.join("bin/distributor"), "old").unwrap();
        let package = root.join("broken.tar.gz");
        fs::write(&package, "not a tarball").unwrap();
        assert!(replace_tree(&tree, &package).is_err());
        assert_eq!(
            fs::read_to_string(tree.join("bin/distributor")).unwrap(),
            "old"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
