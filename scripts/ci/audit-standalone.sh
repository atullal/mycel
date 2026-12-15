#!/usr/bin/env bash
# Share the same advisory checks between pull requests and the daily audit.
# These workspaces have independent lockfiles outside the application graph.
set -euo pipefail

# Cover the features the vendored QUIC library tests actually use.
for crate in noq noq-proto; do
    cargo deny --locked --config scripts/ci/noq-deny.toml \
        --manifest-path "vendor/$crate/Cargo.toml" check advisories
done

# The fuzz workspace shares the root policy but uses fewer dependencies.
cargo deny --locked --manifest-path fuzz/Cargo.toml check advisories -A advisory-not-detected
