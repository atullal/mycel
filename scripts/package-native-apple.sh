#!/bin/bash
# Use an existing signing identity and provisioning configuration for distribution.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
source "$root/scripts/remap-paths.sh"
out=${MYCEL_NATIVE_OUTPUT:-"$root/dist-release/native"}
kind=${1:?Choose mac or ios}
mkdir -p "$out"
args=(-project "$root/apps/apple/Mycel.xcodeproj" -configuration Release)
case "$kind" in
    mac) scheme=MycelMac; dest="generic/platform=macOS";;
    ios) scheme=MycelMobile; dest="generic/platform=iOS";;
    *) exit 2;;
esac
archive="$out/Mycel-$kind.xcarchive"
mode=standard
validator="$root/apps/apple/Bridge/check-archive.py"
if [[ "${MYCEL_DEVICE_TEST:-0}" == 1 ]]; then
    mode=device-test
    : "${MYCEL_EXPORT_OPTIONS:?A device test needs development export options}"
    python3 "$validator" --export "$kind" --preflight "$MYCEL_EXPORT_OPTIONS" "$mode"
    if [[ -n "${MYCEL_WAKE_ENDPOINT:-}" || -n "${MYCEL_APPLE_PUSH_ENTITLEMENTS:-}" ]]; then
        echo "A wildcard device test cannot enable push or Associated Domains." >&2
        exit 1
    fi
    args+=("CODE_SIGN_IDENTITY=Apple Development" "MYCEL_APPLE_PUSH_ENTITLEMENTS=")
fi
if [[ -z "${MYCEL_EXPORT_OPTIONS:-}" ]]; then
    xcodebuild "${args[@]}" -scheme "$scheme" -destination "$dest" -archivePath "$archive" CODE_SIGNING_ALLOWED=NO archive
    python3 "$validator" "$kind" "$archive" unsigned
    exit
fi
test -f "$MYCEL_EXPORT_OPTIONS"
export_args=(-exportArchive -archivePath "$archive" -exportOptionsPlist "$MYCEL_EXPORT_OPTIONS" -exportPath "$out/export-$kind")
if [[ "$kind" == ios && "$mode" == standard ]]; then
    if [[ "${MYCEL_ALLOW_PROVISIONING_UPDATES:-0}" == 1 ]]; then
        args+=(-allowProvisioningUpdates CODE_SIGN_STYLE=Automatic "CODE_SIGN_IDENTITY=Apple Development")
        export_args+=(-allowProvisioningUpdates)
    fi
    if [[ -n "${MYCEL_WAKE_ENDPOINT:-}" ]]; then
        case "${MYCEL_APNS_ENVIRONMENT:-}" in
            development|production) ;;
            *) echo "A wake-enabled iOS export needs an APNs environment." >&2; exit 1 ;;
        esac
        args+=("MYCEL_APPLE_PUSH_ENTITLEMENTS=${MYCEL_APPLE_PUSH_ENTITLEMENTS:-Info/MycelPush.entitlements}")
    else
        args+=("MYCEL_APPLE_PUSH_ENTITLEMENTS=${MYCEL_APPLE_PUSH_ENTITLEMENTS:-Info/MycelLinks.entitlements}")
    fi
fi
if [[ "$kind" == mac && "${MYCEL_MAC_KEYCHAIN:-}" == YES && -z "${MYCEL_MAC_ENTITLEMENTS:-}" ]]; then
    args+=("MYCEL_MAC_ENTITLEMENTS=Info/MycelMacKeychain.entitlements")
fi
if [[ -n "${MYCEL_WAKE_ENDPOINT:-}" ]]; then args+=("MYCEL_WAKE_ENDPOINT=$MYCEL_WAKE_ENDPOINT"); fi
for name in MYCEL_MOBILE_PLIST MYCEL_APNS_ENVIRONMENT MYCEL_MAC_KEYCHAIN MYCEL_MAC_ENTITLEMENTS; do
    value=$(printenv "$name" || true)
    if [[ -n "$value" ]]; then args+=("$name=$value"); fi
done
xcodebuild "${args[@]}" -scheme "$scheme" -destination "$dest" -archivePath "$archive" archive
python3 "$validator" "$kind" "$archive" signed
# Xcode's export copy step needs the system rsync and its Apple-specific flags.
PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH" xcodebuild "${export_args[@]}"
# A destination of upload has no local IPA. Validate local exports after Xcode re-signs them.
if [[ "$(plutil -extract destination raw -o - "$MYCEL_EXPORT_OPTIONS" 2>/dev/null || true)" != upload ]]; then
    python3 "$validator" --export "$kind" "$out/export-$kind" "$MYCEL_EXPORT_OPTIONS" "$mode"
fi
if [[ "$kind" == mac && -n "${MYCEL_NOTARY_PROFILE:-}" ]]; then
    app="$out/export-mac/Mycel.app"
    codesign --verify --strict --deep "$app"
    dmg="$out/mycel-native_mac.dmg"
    hdiutil create -volname Mycel -srcfolder "$app" -ov -format UDZO "$dmg"
    xcrun notarytool submit "$dmg" --keychain-profile "$MYCEL_NOTARY_PROFILE" --wait
    xcrun stapler staple "$dmg"
    xcrun stapler validate "$dmg"
fi
