# mycel-trust

Trust and signed group-membership layer for [Mycel](https://github.com/mycel-org/mycel).

> **Experimental:** Mycel and its trust layer have not yet undergone an external security audit. Do not rely on it in production without your own review.

A Space is modeled as a DAG of signed membership operations (`SignedOp`) resolved deterministically by every peer, producing consistent membership sets, roles, and post-quantum key-rotation epochs without any central authority.

## License

Licensed under either [Apache License, Version 2.0](https://github.com/mycel-org/mycel/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/mycel-org/mycel/blob/main/LICENSE-MIT), at your option.
