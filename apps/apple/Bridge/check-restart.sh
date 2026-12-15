#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Keep the test-only extension in the same compilation unit as the private handle.
cat PhoneMac/Engine.swift Bridge/EngineRestartTest.swift > "$tmp/Engine.swift"
xcrun swiftc -parse-as-library -swift-version 5 -DDEBUG -O "$tmp/Engine.swift" -o "$tmp/restart"
MYCEL_NET=local MYCEL_DATA_DIR="$tmp/profile" "$tmp/restart"

# The Apple CI job runs these standalone Swift tests without starting an app.
xcrun swiftc -parse-as-library -swift-version 5 PhoneMac/SharingConsent.swift Bridge/SharingConsentTest.swift -o "$tmp/consent"
"$tmp/consent"

xcrun swiftc -parse-as-library -swift-version 5 PhoneMac/MessageActionArea.swift Bridge/MessageActionAreaTest.swift -o "$tmp/actions"
"$tmp/actions"
