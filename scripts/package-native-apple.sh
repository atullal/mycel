#!/bin/bash
# Use an existing signing identity and provisioning configuration for distribution.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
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
if [[ -z "${MYCEL_EXPORT_OPTIONS:-}" ]]; then
    xcodebuild "${args[@]}" -scheme "$scheme" -destination "$dest" -archivePath "$archive" CODE_SIGNING_ALLOWED=NO archive
    python3 "$root/apps/apple/Bridge/check-archive.py" "$kind" "$archive" unsigned
    exit
fi
test -f "$MYCEL_EXPORT_OPTIONS"
if [[ "$kind" == ios ]]; then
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
python3 "$root/apps/apple/Bridge/check-archive.py" "$kind" "$archive" signed
xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist "$MYCEL_EXPORT_OPTIONS" -exportPath "$out/export-$kind"
if [[ "$kind" == mac && -n "${MYCEL_NOTARY_PROFILE:-}" ]]; then
    app="$out/export-mac/Mycel.app"
    codesign --verify --strict --deep "$app"
    dmg="$out/mycel-native_mac.dmg"
    hdiutil create -volname Mycel -srcfolder "$app" -ov -format UDZO "$dmg"
    xcrun notarytool submit "$dmg" --keychain-profile "$MYCEL_NOTARY_PROFILE" --wait
    xcrun stapler staple "$dmg"
    xcrun stapler validate "$dmg"
fi
