#!/usr/bin/env bash
# Builds the Chromium (Electron) desktop app for the system it runs on (macOS, Windows or Linux; the CPU it runs on).
# Needs Node 20+. Output: electron/out/ (macOS: Distributor.app and dmg/, Windows: the setup exe, Linux: tarball/).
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
export RPD_RELEASE_REPO=${RPD_RELEASE_REPO:-${GITHUB_REPOSITORY:-$RELEASE_REPO}}
: "${RPD_UPSTREAM_URL:?Set RPD_UPSTREAM_URL}"

cd "$root/electron"
npm ci --no-audit --no-fund
node scripts/config.js
cpu=$(uname -m)
case "$cpu" in arm64 | aarch64) arch=arm64 ;; *) arch=x64 ;; esac
# Windows reports its CPU through the runner, not `uname -m` (Git Bash on an arm64 runner says x86_64).
[[ "${RUNNER_ARCH:-}" == ARM64 ]] && arch=arm64
rm -rf out
common=(--publish never "--$arch" "--config.extraMetadata.version=$version_name")

case "$(uname -s)" in
    Darwin)
        npx electron-builder --mac dir "${common[@]}"
        app=$(find out -maxdepth 2 -name Distributor.app | head -1)
        # The app is changed after Electron was signed: ad-hoc signed again, which Apple Silicon requires.
        codesign --force --deep --sign - "$app"
        work=$(mktemp -d /tmp/rpd-dmg.XXXXXX)
        trap 'rm -rf "$work"' EXIT
        python3 -m venv "$work/venv"
        "$work/venv/bin/pip" install -q dmgbuild
        mkdir -p out/dmg
        (cd ../desktop && "$work/venv/bin/dmgbuild" -s dmg-settings.py -D app="$root/electron/$app" Distributor "$root/electron/out/dmg/Distributor_${version_name}_$cpu.dmg")
        ;;
    Linux)
        npx electron-builder --linux dir "${common[@]}"
        unpacked=$(find out -maxdepth 1 -name 'linux*unpacked' | head -1)
        pack=out/tarball
        app=$pack/distributor.app
        mkdir -p "$app/bin" "$app/share/applications" "$app/share/icons/hicolor/512x512/apps"
        cp -R "$unpacked" "$app/lib"
        mv "$app/lib/distributor" "$app/lib/distributor.bin" 2>/dev/null || mv "$app/lib/Distributor" "$app/lib/distributor.bin"
        # The launcher: Chromium's sandbox needs unprivileged user namespaces, which some systems (Ubuntu 24.04) restrict;
        # then it runs without, as every Electron app packaged this way must. On Wayland, the native backend is used.
        cat >"$app/bin/distributor" <<'LAUNCHER'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
flags="--ozone-platform-hint=auto"
if [ "$(cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2>/dev/null)" = 1 ] || [ "$(cat /proc/sys/kernel/unprivileged_userns_clone 2>/dev/null)" = 0 ]; then
    flags="$flags --no-sandbox"
fi
export DISTRIBUTOR_LAUNCHER="$here/distributor"
# shellcheck disable=SC2086
exec "$here/../lib/distributor.bin" $flags "$@"
LAUNCHER
        chmod +x "$app/bin/distributor"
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
        npx electron-builder --win nsis "${common[@]}"
        ;;
esac
ls -l out
