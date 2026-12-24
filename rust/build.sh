#!/usr/bin/env bash
# Builds the thin Rust desktop app (wry and tao on the system's web view) for the system it runs on (macOS, Windows or Linux).
# Needs Rust; Windows also NSIS (`makensis`). Output: rust/out/ (macOS: Distributor.app and dmg/, Windows: the setup exe,
# Linux: tarball/), laid out as the Tauri build's so `install` and the updater treat them alike.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
if [[ -z "${CI:-}" && -f "$root/.env" ]]; then
    set -a
    # shellcheck disable=SC1091
    source "$root/.env"
    set +a
fi
source "$root/version.env"
version_name=${RPD_VERSION_NAME:-$VERSION_NAME}
export RPD_VERSION_NAME=$version_name
export RPD_RELEASE_REPO=${RPD_RELEASE_REPO:-${GITHUB_REPOSITORY:-$RELEASE_REPO}}
: "${RPD_UPSTREAM_URL:?Set RPD_UPSTREAM_URL}"

cd "$root/rust"
cargo build --release --locked
out=out
rm -rf "$out"
mkdir -p "$out"
cpu=$(uname -m)

case "$(uname -s)" in
    Darwin)
        app=$out/Distributor.app
        mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
        cp "${CARGO_TARGET_DIR:-target}/release/distributor" "$app/Contents/MacOS/distributor"
        cp ../desktop/icons/icon.icns "$app/Contents/Resources/icon.icns"
        python3 - "$app/Contents/Info.plist" "$version_name" <<'PY'
import plistlib, sys
path, version = sys.argv[1:]
with open("../desktop/Info.plist", "rb") as file:
    info = plistlib.load(file)
info.update({
    "CFBundleName": "Distributor",
    "CFBundleDisplayName": "Distributor",
    "CFBundleIdentifier": "id.co.ramaputra.dms",
    "CFBundleExecutable": "distributor",
    "CFBundleIconFile": "icon",
    "CFBundlePackageType": "APPL",
    "CFBundleShortVersionString": version,
    "CFBundleVersion": version,
    "LSMinimumSystemVersion": "12.0",
    "LSApplicationCategoryType": "public.app-category.business",
    "NSHighResolutionCapable": True,
})
with open(path, "wb") as file:
    plistlib.dump(info, file)
PY
        codesign --force --deep --sign - "$app"
        work=$(mktemp -d /tmp/rpd-dmg.XXXXXX)
        trap 'rm -rf "$work"' EXIT
        python3 -m venv "$work/venv"
        "$work/venv/bin/pip" install -q dmgbuild
        mkdir -p "$out/dmg"
        (cd ../desktop && "$work/venv/bin/dmgbuild" -s dmg-settings.py -D app="$root/rust/$app" Distributor "$root/rust/$out/dmg/Distributor_${version_name}_$cpu.dmg")
        ;;
    Linux)
        pack=$out/tarball
        app=$pack/distributor.app
        mkdir -p "$app/bin" "$app/share/applications" "$app/share/icons/hicolor/512x512/apps"
        cp "${CARGO_TARGET_DIR:-target}/release/distributor" "$app/bin/distributor"
        cp ../desktop/icons/icon.png "$app/share/icons/hicolor/512x512/apps/distributor.png"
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
        tar -czf "$pack/distributor-linux-$cpu.tar.gz" -C "$pack" distributor.app
        ;;
    *)
        win() { cygpath -w "$1"; }
        makensis -V2 \
            "-DOUT=$(win "$PWD/$out/Distributor_${version_name}_${cpu}-setup.exe")" \
            "-DEXE=$(win "${CARGO_TARGET_DIR:-$PWD/target}/release/distributor.exe")" \
            "-DICON=$(win "$PWD/../desktop/icons/package.ico")" \
            "-DAPPICON=$(win "$PWD/../desktop/icons/icon.ico")" \
            "-DVERSION=$version_name" installer.nsi
        ;;
esac
ls -l "$out"
