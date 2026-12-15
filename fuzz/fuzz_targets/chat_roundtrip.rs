#![no_main]

use libfuzzer_sys::fuzz_target;
use mycel_rules_abi::{chat::ChatOp, decode_exact, encode};

fn check(op: ChatOp) {
    let mut bytes = encode(&op);
    assert_eq!(decode_exact::<ChatOp>(&bytes), Some(op));
    bytes.push(0);
    assert!(decode_exact::<ChatOp>(&bytes).is_none());
}

fuzz_target!(|bytes: &[u8]| {
    if let Some(op) = decode_exact::<ChatOp>(bytes) {
        check(op);
    }
    // Also exercise valid Unicode and nontrivial lengths from an empty corpus.
    if let Ok(body) = std::str::from_utf8(bytes) {
        check(ChatOp::Text { body: body.to_owned(), reply_to: None, attachments: vec![] });
    }
});
