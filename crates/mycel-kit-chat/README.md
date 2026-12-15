# mycel-kit-chat

Messaging data model and deterministic reducer for [Mycel](https://github.com/mycel-org/mycel).

Models conversations as a Mycel Space with a `mycel.chat.messages` Feed of `postcard`-encoded `ChatOp` entries, providing:

- Deterministic `reduce` and incremental `O(1)` `ChatState` folding with out-of-order replay support
- Author/admin authorization checks (message edits, deletes, reactions, retitles)
- Pure `thread` merging and `alerts` classification helpers

## License

Licensed under either [Apache License, Version 2.0](https://github.com/mycel-org/mycel/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/mycel-org/mycel/blob/main/LICENSE-MIT), at your option.
