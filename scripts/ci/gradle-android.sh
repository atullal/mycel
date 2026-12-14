#!/usr/bin/env bash
# Hosted runners can share a rate-limited Maven Central address. Keep resolved
# dependencies between attempts and retry only transient repository failures.
set -euo pipefail
log=$(mktemp)
trap 'rm -f "$log"' EXIT
for delay in 60 180 0; do
    if apps/host/src-tauri/gen/android/gradlew -p apps/android --max-workers=2 --console=plain "$@" 2>&1 | tee "$log"; then
        exit 0
    else
        status=$?
    fi
    if (( delay == 0 )) || ! grep -Eq "Could not (GET|HEAD) 'https://(repo[.]maven[.]apache[.]org/maven2|dl[.]google[.]com/dl/android/maven2)/.*Received status code (429|502|503|504) from server" "$log"; then
        exit "$status"
    fi
    echo "Dependency registry temporarily unavailable. Retrying in ${delay}s."
    sleep "$delay"
done
