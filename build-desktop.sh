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
: "${RPD_UPSTREAM_URL:?Set RPD_UPSTREAM_URL}"
command -v cargo-tauri >/dev/null || { echo "Install the Tauri CLI: cargo install tauri-cli --version '^2' --locked" >&2; exit 1; }

cd "$root/desktop"
cargo tauri build --config "{\"version\":\"$version_name\"}" "$@"

# macOS: the mounted disk image shows the package icon, not the app's (Tauri gives the volume the app's icon).
if [[ "$(uname -s)" == Darwin ]]; then
    for dmg in target/release/bundle/dmg/*.dmg; do
        [[ -f "$dmg" ]] || continue
        work=$(mktemp -d /tmp/rpd-dmg.XXXXXX)
        hdiutil convert "$dmg" -quiet -format UDRW -o "$work/rw.dmg"
        mount=$(hdiutil attach "$work/rw.dmg" -nobrowse -noautoopen | awk -F'\t' 'END {print $NF}')
        cp icons/package.icns "$mount/.VolumeIcon.icns"
        SetFile -a C "$mount"
        hdiutil detach "$mount" -quiet
        rm "$dmg"
        hdiutil convert "$work/rw.dmg" -quiet -format UDZO -o "$dmg"
        rm -rf "$work"
    done
fi
