use std::{env, fs};

fn main() {
    // The website's origin comes from the build, as for Android and iOS (`RPD_UPSTREAM_URL`); only it may call the bridge.
    println!("cargo:rerun-if-env-changed=RPD_UPSTREAM_URL");
    let home = env::var("RPD_UPSTREAM_URL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            assert!(
                env::var("PROFILE").as_deref() != Ok("release"),
                "Set RPD_UPSTREAM_URL"
            );
            "http://localhost:3000".into()
        });
    // The addresses that open in the app, not the browser (`src/links.rs`).
    println!("cargo:rerun-if-env-changed=RPD_IN_APP_URLS");
    // The repository whose latest release the app updates from, given by `build-desktop.sh`.
    println!("cargo:rerun-if-env-changed=RPD_RELEASE_REPO");
    let repo = env::var("RPD_RELEASE_REPO")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            assert!(
                env::var("PROFILE").as_deref() != Ok("release"),
                "Set RPD_RELEASE_REPO"
            );
            "owner/repo".into()
        });
    println!("cargo:rustc-env=RPD_RELEASE_REPO={repo}");
    // Only a test of the updater points this elsewhere than GitHub.
    println!("cargo:rerun-if-env-changed=RPD_RELEASE_BASE");
    let base = env::var("RPD_RELEASE_BASE")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "https://github.com".into());
    println!(
        "cargo:rustc-env=RPD_RELEASE_BASE={}",
        base.trim_end_matches('/')
    );
    let origin = home.trim_end_matches('/');
    println!("cargo:rustc-env=RPD_UPSTREAM_URL={origin}");
    let capability = serde_json::json!({
        "$schema": "../gen/schemas/desktop-schema.json",
        "identifier": "remote",
        "description": "The website may call the native bridge and drag the window by its top edge, and nothing else.",
        "windows": ["main"],
        "remote": { "urls": [format!("{origin}/*")] },
        "permissions": ["allow-native", "core:window:allow-start-dragging", "core:window:allow-toggle-maximize"],
    });
    fs::create_dir_all("capabilities").expect("capabilities/");
    fs::write("capabilities/remote.json", capability.to_string())
        .expect("capabilities/remote.json");
    // `native` is the only command the website may call.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["native"])),
    )
    .expect("failed to run tauri-build");
}
