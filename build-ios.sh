#!/usr/bin/env bash
set -euo pipefail
umask 077
root=$(cd "$(dirname "$0")" && pwd)
if [[ -z "${CI:-}" && -f "$root/.env" ]]; then
    set -a
    source "$root/.env"
    set +a
fi
mode=${1:-${RPD_IOS_BUILD_MODE:-release}}
[[ "$mode" == simulator || "$mode" == release || "$mode" == device || "$mode" == unsigned ]] || { echo "Usage: bash build-ios.sh [simulator|unsigned|release|device]" >&2; exit 1; }
[[ "$(uname -s)" == Darwin ]] || { echo "iOS builds require macOS and Xcode." >&2; exit 1; }
: "${RPD_UPSTREAM_URL:?Set RPD_UPSTREAM_URL}"
source "$root/version.env"
export RPD_VERSION_NAME=${RPD_VERSION_NAME:-$VERSION_NAME}
export RPD_VERSION_CODE=${RPD_VERSION_CODE:-$VERSION_CODE}
export RPD_IOS_BUNDLE_ID=${RPD_IOS_BUNDLE_ID:-id.co.ramaputra.dms}
if [[ "$mode" == release ]]; then
    : "${RPD_IOS_TEAM_ID:?Set RPD_IOS_TEAM_ID}"
    : "${RPD_IOS_PROFILE_NAME:?Set RPD_IOS_PROFILE_NAME}"
    : "${RPD_IOS_EXPORT_METHOD:?Set RPD_IOS_EXPORT_METHOD (app-store-connect, release-testing, enterprise)}"
    case "$RPD_IOS_EXPORT_METHOD" in app-store-connect|release-testing|enterprise) ;; *) echo "Invalid export method" >&2; exit 1;; esac
fi
output=${RPD_IOS_OUTPUT_DIR:-/tmp/rpd-dms/ios}
mkdir -p "$output"
work=$(mktemp -d /tmp/rpd-ios.XXXXXX)
trap 'rm -rf "$work"' EXIT
export RPD_IOS_DEVELOPMENT_PROJECT=0
export RPD_IOS_PUSH=${RPD_IOS_PUSH:-0}
if [[ "$mode" == device ]]; then
    export RPD_IOS_DEVELOPMENT_PROJECT=1
fi
python3 "$root/ios/prepare.py" "$root" "$work"
if [[ "$mode" == device ]]; then
    device_project=$(mktemp -d "$output/device-project.XXXXXX")
    for item in App.swift system-bars.js Info.plist PrivacyInfo.xcprivacy Assets.xcassets RPD.xcodeproj; do
        ditto "$work/$item" "$device_project/$item"
    done
    if [[ "$RPD_IOS_PUSH" == 1 ]]; then ditto "$work/RPD.entitlements" "$device_project/RPD.entitlements"; fi
    echo "Development project: $device_project/RPD.xcodeproj"
    echo "In Xcode, select your Apple team and connected iPhone, then Run."
    if ! open "$device_project/RPD.xcodeproj"; then
        echo "Open the project above manually using File > Open in Xcode."
    fi
    exit 0
fi
args=(-project "$work/RPD.xcodeproj" -scheme RPD -configuration Release -derivedDataPath "$work/DerivedData" SWIFT_TREAT_WARNINGS_AS_ERRORS=YES GCC_TREAT_WARNINGS_AS_ERRORS=YES)
if [[ "$mode" == simulator ]]; then
    xcodebuild "${args[@]}" -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
    ditto "$work/DerivedData/Build/Products/Release-iphonesimulator/Distributor Ramaputra.app" "$output/Distributor Ramaputra.app"
elif [[ "$mode" == unsigned ]]; then
    xcodebuild "${args[@]}" -destination 'generic/platform=iOS' -archivePath "$work/RPD.xcarchive" \
        CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY= archive
    app="$work/RPD.xcarchive/Products/Applications/Distributor Ramaputra.app"
    [[ -d "$app" && -f "$app/Distributor Ramaputra" ]] || { echo "Missing archived device app" >&2; exit 1; }
    if codesign -d "$app" >/dev/null 2>&1; then
        echo "Expected an unsigned device app" >&2
        exit 1
    fi
    mkdir -p "$work/package/Payload"
    ditto "$app" "$work/package/Payload/Distributor Ramaputra.app"
    ditto -c -k --keepParent "$work/package/Payload" "$output/app-unsigned.ipa"
    ditto -c -k --keepParent "$work/RPD.xcarchive/dSYMs" "$output/dSYMs.zip"
    (cd "$output" && shasum -a 256 app-unsigned.ipa dSYMs.zip > SHA256SUMS)
else
    export RPD_IOS_TEAM_ID RPD_IOS_PROFILE_NAME RPD_IOS_EXPORT_METHOD
    python3 "$root/ios/export-options.py" "$work/ExportOptions.plist"
    xcodebuild "${args[@]}" -destination 'generic/platform=iOS' -archivePath "$work/RPD.xcarchive" \
        DEVELOPMENT_TEAM="$RPD_IOS_TEAM_ID" CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY='Apple Distribution' \
        PROVISIONING_PROFILE_SPECIFIER="$RPD_IOS_PROFILE_NAME" archive
    mkdir -p "$work/export"
    xcodebuild -exportArchive -archivePath "$work/RPD.xcarchive" -exportOptionsPlist "$work/ExportOptions.plist" -exportPath "$work/export"
    ipa=("$work/export/"*.ipa)
    [[ ${#ipa[@]} == 1 && -f "${ipa[0]}" ]] || { echo "Expected exactly one exported IPA" >&2; exit 1; }
    codesign --verify --deep --strict "$work/RPD.xcarchive/Products/Applications/Distributor Ramaputra.app"
    mkdir -p "$work/verify"
    ditto -x -k "${ipa[0]}" "$work/verify"
    apps=("$work/verify/Payload/"*.app)
    [[ ${#apps[@]} == 1 && -d "${apps[0]}" ]] || { echo "Expected exactly one application in IPA" >&2; exit 1; }
    codesign --verify --deep --strict "${apps[0]}"
    cp "${ipa[0]}" "$output/app-release.ipa"
    ditto -c -k --keepParent "$work/RPD.xcarchive/dSYMs" "$output/dSYMs.zip"
    (cd "$output" && shasum -a 256 app-release.ipa dSYMs.zip > SHA256SUMS)
fi
