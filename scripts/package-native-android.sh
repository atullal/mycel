#!/usr/bin/env bash
# Build and verify the release Android users install, using the operator's signing key.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
: "${ANDROID_HOME:?Set the Android SDK path}"
: "${MYCEL_ANDROID_KEYSTORE:?Set the existing release keystore path}"
: "${MYCEL_ANDROID_STORE_PASSWORD:?Set the release keystore password}"
: "${MYCEL_ANDROID_KEY_ALIAS:?Set the release key alias}"
: "${MYCEL_ANDROID_KEY_PASSWORD:?Set the release key password}"
: "${MYCEL_ANDROID_VERSION_CODE:?Set the next Android version code}"
if [[ ! "$MYCEL_ANDROID_VERSION_CODE" =~ ^[1-9][0-9]{0,9}$ ]] || (( MYCEL_ANDROID_VERSION_CODE <= 2 || MYCEL_ANDROID_VERSION_CODE > 2100000000 )); then
    echo "Choose a valid version code higher than the public Android beta (2)." >&2
    exit 1
fi
out=${MYCEL_NATIVE_OUTPUT:-"$root/dist-release/native"}
mkdir -p "$out"
tools=${MYCEL_ANDROID_BUILD_TOOLS:-}
if [[ -z "$tools" ]]; then
    tools=$(python3 - "$ANDROID_HOME/build-tools" <<'PY'
from pathlib import Path
import sys
valid=[p for p in Path(sys.argv[1]).iterdir() if all(x.isdigit() for x in p.name.split(".")) and (p/"apksigner").is_file()]
print(max(valid,key=lambda p:tuple(int(x) for x in p.name.split("."))))
PY
)
fi
args=("-PmycelVersionCode=$MYCEL_ANDROID_VERSION_CODE")
if [[ -n "${MYCEL_WAKE_ENDPOINT:-}" ]]; then args+=("-PmycelWakeEndpoint=$MYCEL_WAKE_ENDPOINT"); fi
if [[ "${MYCEL_FCM:-0}" == 1 ]]; then
    : "${MYCEL_FIREBASE_APP_ID:?Set Firebase public app ID}"
    : "${MYCEL_FIREBASE_API_KEY:?Set Firebase public API key}"
    : "${MYCEL_FIREBASE_PROJECT_ID:?Set Firebase project}"
    : "${MYCEL_FIREBASE_SENDER_ID:?Set Firebase sender ID}"
    args+=(-PmycelFcm=true "-PmycelFirebaseAppId=$MYCEL_FIREBASE_APP_ID" "-PmycelFirebaseApiKey=$MYCEL_FIREBASE_API_KEY"
           "-PmycelFirebaseProjectId=$MYCEL_FIREBASE_PROJECT_ID" "-PmycelFirebaseSenderId=$MYCEL_FIREBASE_SENDER_ID")
fi
apps/host/src-tauri/gen/android/gradlew -p apps/android "${args[@]}" assembleRelease bundleRelease
apk=apps/android/app/build/outputs/apk/release/app-release.apk
bundle=apps/android/app/build/outputs/bundle/release/app-release.aab
# This script signs both artifacts with the direct-release identity. A Play
# upload key needs a separate bundle-only path, never a replacement APK.
expected=f90fcd0e68d05711ed70f70fad37bdb027f378e92c608b5df8d63970cf631c48
signers=$("$tools/apksigner" verify --print-certs "$apk" | awk '/certificate SHA-256 digest:/ { print $NF }')
if [[ "$signers" != "$expected" ]]; then
    echo "APK signing certificate differs from the published native beta." >&2
    exit 1
fi
"$tools/zipalign" -c -P 16 4 "$apk"
jarsigner -verify "$bundle"
bundle_signers=$(keytool -J-Duser.language=en -printcert -jarfile "$bundle" | awk '/SHA256:/{gsub(":", "", $2); print tolower($2)}')
if [[ "$bundle_signers" != "$expected" ]]; then
    echo "App bundle and release signing identities differ." >&2
    exit 1
fi
cp "$apk" "$out/mycel-native_android.apk"
cp "$bundle" "$out/mycel-native_android.aab"
