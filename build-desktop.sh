#!/usr/bin/env bash
# Builds the desktop app for the system it runs on (macOS, Windows or Linux; the CPU it runs on, arm64 or x64).
# Needs Rust and `cargo install tauri-cli --version '^2' --locked`. Output: desktop/target/release/bundle/
set -euo pipefail

root=$(cd "$(dirname "$0")" && pwd)
if [[ -z "${CI:-}" && -f "$root/.env" ]]; then
    set -a
    # shellcheck disable=SC1091
    source "$root/.env"
    set +a
fi
source "$root/version.env"
version_name=${RPD_VERSION_NAME:-$VERSION_NAME}
# The repository the app looks in for its updates.
export RPD_RELEASE_REPO=${RPD_RELEASE_REPO:-${GITHUB_REPOSITORY:-$RELEASE_REPO}}
: "${RPD_UPSTREAM_URL:?Set RPD_UPSTREAM_URL}"
command -v cargo-tauri >/dev/null || { echo "Install the Tauri CLI: cargo install tauri-cli --version '^2' --locked" >&2; exit 1; }

cd "$root/desktop"
# macOS: the app only; the disk image is made below (Tauri's own leaves out the layout in CI, where Finder cannot be driven).
bundles=()
[[ "$(uname -s)" == Darwin ]] && bundles=(--bundles app)
# Linux: deb and rpm from Tauri; the tarball below takes the place of an AppImage, which carries its own WebKitGTK and graphics libraries.
[[ "$(uname -s)" == Linux ]] && bundles=(--bundles deb,rpm)
cargo tauri build --config "{\"version\":\"$version_name\"}" "${bundles[@]}" "$@"

if [[ "$(uname -s)" == Darwin ]]; then
    work=$(mktemp -d /tmp/rpd-dmg.XXXXXX)
    trap 'rm -rf "$work"' EXIT
    python3 -m venv "$work/venv"
    "$work/venv/bin/pip" install -q dmgbuild
    mkdir -p target/release/bundle/dmg
    dmg="target/release/bundle/dmg/Distributor_${version_name}_$(uname -m).dmg"
    rm -f "$dmg"
    "$work/venv/bin/dmgbuild" -s dmg-settings.py -D app=target/release/bundle/macos/Distributor.app Distributor "$dmg"
fi

if [[ "$(uname -s)" == Linux ]]; then
    # Laid out as Zed's is: distributor.app/{bin,share}, to be unpacked in ~/.local by `install`. It uses the system's WebKitGTK.
    pack=target/release/bundle/tarball
    app=$pack/distributor.app
    rm -rf "$pack"
    mkdir -p "$app/bin" "$app/share/applications" "$app/share/icons/hicolor/512x512/apps"
    cp target/release/distributor "$app/bin/distributor"
    cp icons/icon.png "$app/share/icons/hicolor/512x512/apps/distributor.png"
    cat >"$app/share/applications/id.co.ramaputra.dms.desktop" <<'DESKTOP'
[Desktop Entry]
Version=1.0
Type=Application
Name=Distributor
Comment=Distributor Ramaputra
TryExec=distributor
Exec=distributor
Icon=distributor
StartupNotify=true
Categories=Office;
DESKTOP
    tar -czf "$pack/distributor-linux-$(uname -m).tar.gz" -C "$pack" distributor.app
fi
