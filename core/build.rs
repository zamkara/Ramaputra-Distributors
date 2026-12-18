use std::env;

/// What a build gives the app, as for Android and iOS: the website's origin (`RPD_UPSTREAM_URL`), the repository whose
/// releases it updates from (`RPD_RELEASE_REPO`), and the addresses that open in the app (`RPD_IN_APP_URLS`). Each shell's
/// build script gets them from `build-desktop.sh` and `rust/build.sh`; they are read here, once, for all of them.
fn setting(name: &str, development: &str) -> String {
    println!("cargo:rerun-if-env-changed={name}");
    env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            assert!(
                env::var("PROFILE").as_deref() != Ok("release"),
                "Set {name}"
            );
            development.into()
        })
}

fn main() {
    let home = setting("RPD_UPSTREAM_URL", "http://localhost:3000");
    println!("cargo:rustc-env=RPD_UPSTREAM_URL={}", home.trim_end_matches('/'));
    println!("cargo:rustc-env=RPD_RELEASE_REPO={}", setting("RPD_RELEASE_REPO", "owner/repo"));
    // Only a test of the updater points this elsewhere than GitHub.
    println!("cargo:rerun-if-env-changed=RPD_RELEASE_BASE");
    let base = env::var("RPD_RELEASE_BASE")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "https://github.com".into());
    println!("cargo:rustc-env=RPD_RELEASE_BASE={}", base.trim_end_matches('/'));
    println!("cargo:rerun-if-env-changed=RPD_IN_APP_URLS");
    println!("cargo:rustc-env=RPD_IN_APP_URLS={}", env::var("RPD_IN_APP_URLS").unwrap_or_default());
}
