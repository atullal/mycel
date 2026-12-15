#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Keep the test-only extension in the same compilation unit as the private handle.
cat PhoneMac/Engine.swift Bridge/EngineRestartTest.swift > "$tmp/Engine.swift"
xcrun swiftc -parse-as-library -swift-version 5 -DDEBUG -O "$tmp/Engine.swift" -o "$tmp/restart"
MYCEL_NET=local MYCEL_DATA_DIR="$tmp/profile" "$tmp/restart"
