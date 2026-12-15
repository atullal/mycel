# Chat wire format checks

The daily audit runs libFuzzer on the same chat types used by the WebAssembly
guest. The target round-trips accepted operations and generated text messages
and checks that a trailing byte makes a complete message invalid. Use synthetic
data only. Local corpora and failure inputs stay out of Git.

```sh
rustup toolchain install nightly-2026-10-19 --profile minimal
cargo install cargo-fuzz --version 0.13.2 --locked
cargo +nightly-2026-10-19 fuzz run chat_roundtrip -- -runs=50000 -max_len=32768 -timeout=5
```

Turn a reproducible failure into a regression test. For a security issue,
follow [private reporting](../SECURITY.md) before sharing a reproducer.
