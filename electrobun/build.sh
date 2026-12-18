#!/usr/bin/env bash
# Builds the Electrobun desktop app (experimental) for the system it runs on (macOS, Windows or Linux; the CPU it runs on, arm64 or x64).
# Needs Hutch (https://docs.electrobun.dev/electrobun/guides/quick-start/: `curl -fsSL https://hutch.blackboard.sh/hutch/install.sh | sh`),
# and on macOS Xcode's command line tools and Python 3 (the disk image is made with dmgbuild, as the Tauri build does). Output: electrobun/dist/, the packages already named as the release names them.
set -euo pipefail

root=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$root/.." && pwd)
if [[ -z "${CI:-}" && -f "$repo/.env" ]]; then
    set -a
    # shellcheck disable=SC1091
    source "$repo/.env"
    set +a
fi
source "$repo/version.env"
# The version the app is built as (read by electrobun.config.ts) and the repository it looks in for its updates.
export RPD_VERSION_NAME=${RPD_VERSION_NAME:-$VERSION_NAME}
export RPD_RELEASE_REPO=${RPD_RELEASE_REPO:-${GITHUB_REPOSITORY:-$RELEASE_REPO}}
: "${RPD_UPSTREAM_URL:?Set RPD_UPSTREAM_URL}"
command -v hutch >/dev/null || { echo "Install Hutch: curl -fsSL https://hutch.blackboard.sh/hutch/install.sh | sh" >&2; exit 1; }

case $(uname -s) in
    Darwin) system=macos ;;
    Linux) system=linux ;;
    MINGW* | MSYS* | CYGWIN*) system=windows ;;
    *) echo "build.sh: unsupported system: $(uname -s)" >&2; exit 1 ;;
esac
case $(uname -m) in
    arm64 | aarch64 | ARM64) cpu=arm64 ;;
    x86_64 | amd64 | AMD64) cpu=x64 ;;
    *) echo "build.sh: unsupported CPU: $(uname -m)" >&2; exit 1 ;;
esac
# Git Bash on a Windows arm64 runner reports an x86_64 CPU (it runs emulated); the runner says what it is.
[[ ${RUNNER_ARCH:-} == ARM64 ]] && cpu=arm64
# Electrobun names its own artifacts after its system (win) and prefixes them with it and the CPU.
prefix=$system-$cpu
[[ $system == windows ]] && prefix=win-$cpu
name=distributor-ramaputra-$system-$cpu-electrobun

cd "$root"
# The icons are the Tauri app's, copied so they are one set; macOS wants an iconset, which is taken out of its .icns.
rm -rf assets build artifacts dist
mkdir -p assets dist
cp ../desktop/icons/icon.png ../desktop/icons/icon.ico assets/
[[ $system == macos ]] && iconutil -c iconset ../desktop/icons/icon.icns -o assets/icon.iconset

hutch install --frozen-lockfile
hutch electrobun build --env=stable

one() { # the one file that matches, or stop
    local found=("$@")
    [[ ${#found[@]} -eq 1 && -e ${found[0]} ]] || { echo "build.sh: expected one of: $*" >&2; exit 1; }
    printf '%s' "${found[0]}"
}

case $system in
    macos)
        # Distributor.app is the whole app (`bundleMode: expanded`), in the disk image the Tauri build's layout (`desktop/dmg-settings.py`).
        app=$(one build/stable-macos-$cpu/Distributor.app)
        # Changed after Electrobun made it (the privacy descriptions): ad-hoc signed again, as the Tauri and Electron builds are.
        codesign --force --deep --sign - "$app"
        work=$(mktemp -d /tmp/rpd-dmg.XXXXXX)
        trap 'rm -rf "$work"' EXIT
        python3 -m venv "$work/venv"
        "$work/venv/bin/pip" install -q dmgbuild
        (cd ../desktop && "$work/venv/bin/dmgbuild" -s dmg-settings.py -D app="$root/$app" Distributor "$root/dist/$name.dmg")
        ;;
    windows)
        # A zip of Setup.exe and its payload: Electrobun's installer has no silent switch, so there is no lone `-setup.exe`.
        cp "$(one artifacts/$prefix-*Setup*.zip)" "dist/$name-setup.zip"
        ;;
    linux)
        # Laid out as Zed's is, and as the Tauri build's tarball is: distributor.app/{bin,share}, unpacked in ~/.local by `install`.
        # Electrobun's app folder (bin/ with the launcher and the runtime, Resources/, and the bundled CEF) is the tree itself.
        launcher=$(one build/stable-linux-$cpu/*/bin/launcher)
        pack=build/tarball
        app=$pack/distributor.app
        rm -rf "$pack"
        mkdir -p "$pack"
        cp -a "$(dirname "$(dirname "$launcher")")" "$app"
        # The launcher finds its files beside itself, so it is the command under the name `install` and the entries expect.
        cp "$app/bin/launcher" "$app/bin/distributor"
        mkdir -p "$app/share/applications" "$app/share/icons/hicolor/512x512/apps"
        cp assets/icon.png "$app/share/icons/hicolor/512x512/apps/distributor.png"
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
        tar -czf "dist/$name.tar.gz" -C "$pack" distributor.app
        ;;
esac
ls -l dist
