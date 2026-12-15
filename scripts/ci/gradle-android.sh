#!/usr/bin/env bash
# Hosted runners can share a rate-limited Maven Central address. Keep resolved
# dependencies between attempts and retry only transient repository failures.
set -euo pipefail
log=$(mktemp)
trap 'rm -f "$log"' EXIT
mirror=(--console=plain --init-script "$PWD/scripts/ci/maven-central.init.gradle")
options=("${mirror[@]}")
transient='.*Received status code (429|502|503|504) from server'
for delay in 60 180 0; do
    if apps/host/src-tauri/gen/android/gradlew -p apps/android --max-workers=2 "${options[@]}" "$@" 2>&1 | tee "$log"; then
        exit 0
    else
        status=$?
    fi
    if (( delay == 0 )); then
        exit "$status"
    elif grep -Eq "Could not (GET|HEAD) 'https://maven-central[.]storage-download[.]googleapis[.]com/maven2/$transient" "$log"; then
        # Gradle stops on a server error instead of trying the next repository.
        options=(--console=plain)
    elif grep -Eq "Could not (GET|HEAD) 'https://(repo[.]maven[.]apache[.]org/maven2|dl[.]google[.]com/dl/android/maven2)/$transient" "$log"; then
        options=("${mirror[@]}")
    else
        exit "$status"
    fi
    echo "Dependency registry temporarily unavailable. Retrying in ${delay}s."
    sleep "$delay"
done
