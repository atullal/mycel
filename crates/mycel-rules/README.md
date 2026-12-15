# mycel-rules

L4 deterministic rules runtime (host side) for [Mycel](https://github.com/mycel-org/mycel).

Application validators and action reducers compile to `wasm32-unknown-unknown` and run inside a pinned [`wasmi`](https://crates.io/crates/wasmi) portable-dispatch interpreter with:

- **Zero host imports** (pure function of bundle bytes + input)
- **No floating point, SIMD, threads, memory64, or start function**
- **Eager compilation & validation**
- **Fixed fuel budget, memory cap, and stack limits**
- **Fresh instance per call** so verdicts never depend on call history

## License

Licensed under either [Apache License, Version 2.0](https://github.com/mycel-org/mycel/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/mycel-org/mycel/blob/main/LICENSE-MIT), at your option.
