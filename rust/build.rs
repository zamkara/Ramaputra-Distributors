fn main() {
    // The version the app tells the website and checks updates against: version.env's, given by build.sh.
    println!("cargo:rerun-if-env-changed=RPD_VERSION_NAME");
    let version = std::env::var("RPD_VERSION_NAME")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=RPD_VERSION_NAME={version}");
}
