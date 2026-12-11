#!/usr/bin/env bash
# Publish the standalone Mycel crates to crates.io in topological dependency order.
# Prerequisites: run `cargo login <token>` once beforehand, and run from a clean git checkout.
set -euo pipefail

cd "$(dirname "$0")/.."

publish_crate() {
  local crate="$1"
  local wait_secs="${2:-20}"
  echo "==> Publishing $crate"
  cargo publish -p "$crate"
  if [ "$wait_secs" -gt 0 ]; then
    echo "    Waiting ${wait_secs}s for crates.io index propagation..."
    sleep "$wait_secs"
  fi
}

# Tier 0: no internal workspace runtime dependencies
publish_crate mycel-crypto 25
publish_crate mycel-rules-abi 25

# Tier 1: depend only on Tier 0
publish_crate mycel-rules 10
publish_crate mycel-trust 25

# Tier 2: depends on mycel-crypto + mycel-trust
publish_crate mycel-sync 25

# Tier 3: depends on mycel-crypto + mycel-trust + mycel-sync
publish_crate mycel-kit-chat 0

echo "All 6 Mycel crates published."
