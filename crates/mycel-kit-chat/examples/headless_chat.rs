//! Minimal headless example combining `mycel-crypto`, `mycel-trust`,
//! `mycel-sync`, and `mycel-kit-chat` without Tauri or any network transport.
//!
//! Run with:
//! `cargo run -p mycel-kit-chat --example headless_chat`

use std::sync::Arc;

use mycel_crypto::DeviceKeys;
use mycel_kit_chat::{ChatOp, messages_feed, reduce};
use mycel_sync::Replica;
use mycel_trust::Role;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Generate device identities (Ed25519 signing + X-Wing post-quantum KEM).
    let alice_keys = Arc::new(DeviceKeys::generate());
    let bob_keys = Arc::new(DeviceKeys::generate());

    // 2. Alice creates a new Space (genesis membership DAG op + initial epoch key).
    let (mut alice, genesis) = Replica::create(Arc::clone(&alice_keys), None)?;

    // 3. Alice adds Bob as a Writer; Bob joins from the genesis op and ingests the membership op.
    let add_bob = alice.add_member(bob_keys.public(), Role::Writer)?;
    let mut bob = Replica::join(Arc::clone(&bob_keys), genesis, None)?;
    bob.ingest_op(add_bob)?;

    // 4. Alice appends two chat operations to `mycel.chat.messages`.
    let feed = messages_feed();
    let (ops1, env1) = alice.append(feed, ChatOp::Profile { name: "Alice".into() }.encode())?;
    let (ops2, env2) = alice.append(
        feed,
        ChatOp::Text { body: "Hello from a headless Mycel Space!".into(), reply_to: None, attachments: vec![] }
            .encode(),
    )?;

    // 5. Bob ingests any key-rotation ops and encrypted envelopes in memory.
    for op in ops1.into_iter().chain(ops2) {
        bob.ingest_op(op)?;
    }
    bob.ingest_envelope(env1)?;
    bob.ingest_envelope(env2)?;

    // 6. Bob replies; Alice ingests Bob's ops and envelope.
    let (ops3, env3) = bob.append(
        feed,
        ChatOp::Text { body: "End-to-end encrypted and causally ordered!".into(), reply_to: None, attachments: vec![] }
            .encode(),
    )?;
    for op in ops3 {
        alice.ingest_op(op)?;
    }
    alice.ingest_envelope(env3)?;

    // 7. Both peers materialize identical ChatViews from their decrypted feeds.
    let alice_view = reduce(&alice.feed(&feed));
    let bob_view = reduce(&bob.feed(&feed));
    assert_eq!(alice_view, bob_view);
    assert_eq!(alice_view.messages.len(), 2);

    println!("Space {} converged ({} messages):", alice.space_id(), alice_view.messages.len());
    for msg in &alice_view.messages {
        let sender = alice_view.names.get(&msg.author).cloned().unwrap_or_else(|| msg.author.short());
        println!("  [{sender}] {}", msg.body);
    }

    Ok(())
}
