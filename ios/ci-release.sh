#!/usr/bin/env bash
# Signing is isolated to an ephemeral GitHub-hosted macOS runner.
set -euo pipefail
umask 077
root=$(cd "$(dirname "$0")/.." && pwd)
: "${RUNNER_TEMP:?Run this script on a GitHub-hosted macOS runner}"
for name in RPD_UPSTREAM_URL RPD_IOS_CERTIFICATE_BASE64 RPD_IOS_CERTIFICATE_PASSWORD RPD_IOS_PROFILE_BASE64 RPD_IOS_TEAM_ID RPD_IOS_EXPORT_METHOD; do
    [[ -n "${!name:-}" ]] || { echo "Missing configuration: $name" >&2; exit 1; }
done
work=$(mktemp -d "$RUNNER_TEMP/rpd-sign.XXXXXX")
keychain="$work/signing.keychain-db"
profiles=()
cleanup() {
    security delete-keychain "$keychain" >/dev/null 2>&1 || true
    for profile in "${profiles[@]-}"; do [[ -z "$profile" ]] || rm -f "$profile"; done
    rm -rf "$work"
}
trap cleanup EXIT
printf '%s' "$RPD_IOS_CERTIFICATE_BASE64" | base64 --decode > "$work/cert.p12"
printf '%s' "$RPD_IOS_PROFILE_BASE64" | base64 --decode > "$work/profile.mobileprovision"
if ! security cms -D -i "$work/profile.mobileprovision" > "$work/profile.plist" 2>"$work/profile-error"; then
    echo "::error::RPD_IOS_PROFILE_BASE64 is not a decodable Apple provisioning profile. Encode the original .mobileprovision file; placeholder values cannot sign an iOS release." >&2
    exit 1
fi
export RPD_IOS_BUNDLE_ID=${RPD_IOS_BUNDLE_ID:-id.co.ramaputra.dms}
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$work/cert.p12" -P "$RPD_IOS_CERTIFICATE_PASSWORD" -t cert -f pkcs12 -k "$keychain" -T /usr/bin/codesign -T /usr/bin/security
security set-key-partition-list -S apple-tool:,apple:,codesign: -k "$password" "$keychain" >/dev/null
security find-identity -v -p codesigning "$keychain" > "$work/identities.txt"
python3 "$root/ios/validate-profile.py" "$work/profile.plist" "$work" "$work/identities.txt"
# Cover the profile locations used by both current and earlier Xcode versions.
for profile_dir in "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles" "$HOME/Library/MobileDevice/Provisioning Profiles"; do
    mkdir -p "$profile_dir"
    profile="$profile_dir/$(cat "$work/uuid").mobileprovision"
    [[ ! -e "$profile" ]] || { echo "Refusing to replace an existing provisioning profile" >&2; exit 1; }
    profiles+=("$profile")
    cp "$work/profile.mobileprovision" "$profile"
done
security list-keychains -d user -s "$keychain" "$HOME/Library/Keychains/login.keychain-db"
export RPD_IOS_PROFILE_NAME
RPD_IOS_PROFILE_NAME=$(cat "$work/name")
bash "$root/build-ios.sh" release
