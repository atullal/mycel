#!/usr/bin/env bash
# Rebuild the guest rules bundles and copy them into the host crate's test fixtures.
# Pass --check to compare both bundles without changing any fixtures.
# Requires: rustup target add wasm32-unknown-unknown
set -euo pipefail

if (( $# > 1 )) || [[ $# == 1 && $1 != --check ]]; then
  echo "Usage: $0 [--check]" >&2
  exit 2
fi

here="$(cd "$(dirname "$0")" && pwd)"
fixtures="$here/../crates/mycel-rules/fixtures"

# Cargo hashes the absolute path of dependencies outside this workspace into
# crate metadata, changing function order and the bundle's protocol hash.
# Stage the shared ABI inside the guest workspace. Its relative path is part
# of the build recipe and preserves the published bundles.
stage="$(mktemp -d)"
stage="$(cd "$stage" && pwd)"
trap 'rm -rf "$stage"' EXIT
cp "$here/../rust-toolchain.toml" "$here/Cargo.lock" "$here/Cargo.toml" "$stage/"
cp -R "$here/.cargo" "$here/counter-rules" "$stage/"
cp -R "$here/../crates/mycel-rules-abi" "$stage/rules-types"
for package in chat-rules mycel-rules-guest; do
  cp -R "$here/$package" "$stage/"
  sed 's|"../../crates/mycel-rules-abi"|"../rules-types"|' \
    "$here/$package/Cargo.toml" > "$stage/$package/Cargo.toml"
done

# Build from the guest workspace so that .cargo/config.toml applies.
cd "$stage"
cargo build --locked --release --target-dir "$stage/target" --target wasm32-unknown-unknown \
  -p chat-rules -p counter-rules

if [[ ${1:-} != --check ]]; then
  mkdir -p "$fixtures"
fi
status=0
for name in chat_rules counter_rules; do
  built="$stage/target/wasm32-unknown-unknown/release/$name.wasm"
  printf '%-18s %6d bytes\n' "$name.wasm" "$(wc -c < "$built")"
  if [[ ${1:-} == --check ]]; then
    if ! cmp -s "$built" "$fixtures/$name.wasm"; then
      echo "Mismatched or missing fixture: $name.wasm. Review the protocol impact before replacing it." >&2
      status=1
    fi
  else
    cp "$built" "$fixtures/$name.wasm"
  fi
done
exit "$status"
