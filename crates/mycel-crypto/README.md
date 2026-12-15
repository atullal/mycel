# mycel-crypto

Cryptographic primitives for [Mycel](https://github.com/mycel-org/mycel) — thin wrappers over vetted RustCrypto/dalek crates with domain-separated contexts.

> **Experimental:** Mycel and this crate have not yet undergone an external cryptographic audit. Do not rely on it in production without your own review.

## Features

- **Ed25519 signatures** via `ed25519-dalek` (strict verification)
- **Post-quantum hybrid lockboxes** via RFC 9180 HPKE using the X-Wing KEM (`X25519` + `ML-KEM-768`), HKDF-SHA256, and ChaCha20-Poly1305
- **Symmetric encryption** via `XChaCha20-Poly1305`
- **Hashing & key commitments** via `BLAKE3`
- **Chunked streaming AEAD** (`STREAM`) for attachments of any size

## License

Licensed under either [Apache License, Version 2.0](https://github.com/mycel-org/mycel/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/mycel-org/mycel/blob/main/LICENSE-MIT), at your option.
