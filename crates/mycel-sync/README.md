# mycel-sync

Data synchronization and replication layer for [Mycel](https://github.com/mycel-org/mycel).

Builds on `mycel-crypto` and `mycel-trust` to validate signed, encrypted envelopes without decrypting them (allowing untrusted relays/keepers to store and forward traffic), and materializes decrypted payloads into:

- **Docs** backed by bounded, pre-validated [Automerge](https://crates.io/crates/automerge) CRDTs
- **Feeds** of append-only, causally ordered entries

## License

Licensed under either [Apache License, Version 2.0](https://github.com/mycel-org/mycel/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/mycel-org/mycel/blob/main/LICENSE-MIT), at your option.
