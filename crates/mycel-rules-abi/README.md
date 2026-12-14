# mycel-rules-abi

Shared `no_std` + `alloc` ABI types between the [Mycel](https://github.com/mycel-org/mycel) rules host (`mycel-rules`) and `wasm32-unknown-unknown` rules guest modules.

Every type is wire-encoded with `postcard` and versioned via `ABI_VERSION` (`2`), ensuring deterministic host/guest agreement across peers.

## Features

- `chat` — enables example payload types for the messaging feed used by `chat-rules` and host integration tests.

## License

Licensed under either [Apache License, Version 2.0](https://github.com/mycel-org/mycel/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/mycel-org/mycel/blob/main/LICENSE-MIT), at your option.
