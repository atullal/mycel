//! End-to-end sealed, bucket-padded payloads for store-and-forward bundles
//! (`MYCEL/DTN/2`).
//!
//! Store-and-forward carriers (`mesh/dtn.rs`) can be any nearby device, not a
//! member of the conversation. Without sealing the whole bundle, a carrier
//! would read the `SpaceId`, every `Envelope` header, and the space's
//! membership ops (`SignedOp`s).
//!
//! Sealing with X-Wing HPKE (`mycel_crypto::seal_lockbox`) to the recipient's
//! `kex_pk` and padding to one of five fixed buckets hides the space,
//! membership, and envelope headers. The inner variant is unlabelled on the
//! wire, though a 1-ID returning receipt fits the 2 KiB bucket (3,200 B) and
//! travels in the reverse direction, and the bucket coarsely reveals
//! op-history size. Carriers still learn the outer `src`, `dst`, timing, and
//! padded size bucket (`docs/TRUST.md` §8c).
//!
//! Note: because bundles are sealed to `dst.kex_pk` (derived from `dst`'s
//! identity seed), someone holding `dst`'s seed plus recorded bundles can
//! open the bundle wrapper; message plaintexts inside envelopes remain
//! protected by epoch keys and rotating reader keys (`docs/TRUST.md` §6).

use anyhow::{Context, Result, ensure};
use mycel_crypto::{DeviceKeys, LOCKBOX_OVERHEAD, Lockbox, MemberKeys, Sig, SignPk, seal_lockbox};
use mycel_sync::Envelope;
use mycel_trust::{SignedOp, SpaceId};
use serde::{Deserialize, Serialize};

use crate::wire;

/// Outer prefix identifying a sealed, bucket-padded DTN bundle payload.
pub(crate) const PREFIX: &[u8] = b"MYCEL/DTN/2\0";
/// Domain separation prefix for the HPKE `info` binding `src` and `dst`.
const INFO_CTX: &[u8] = b"mycel/v1/dtn-bundle";
/// Fixed plaintext padding buckets (in bytes) before HPKE sealing.
pub(crate) const BUCKETS: [usize; 5] = [2 * 1024, 8 * 1024, 32 * 1024, 128 * 1024, 200 * 1024];
/// Maximum encoded `Inner` plaintext length accepted into a sealed bundle.
pub(crate) const MAX_PLAINTEXT: usize = BUCKETS[BUCKETS.len() - 1];
/// Maximum wire length of a sealed bundle (safely under DTN's 256 KiB cap;
/// the 200 KiB bucket produces `12 + 2 + 1120 + 3 + 204800 + 16 = 205953` bytes).
pub(crate) const MAX_WIRE: usize = 220 * 1024;
/// Maximum wire length of a sealed returning receipt (fits the 32 KiB bucket
/// at `33921` bytes for up to `receipts::MAX_IDS` = 256 envelope IDs).
pub(crate) const MAX_RETURN_PACKET: usize = 36 * 1024;
/// Extra overhead above `2 + LOCKBOX_OVERHEAD`: `PREFIX` (12) + `enc` len (2)
/// + `ct` len (up to 3).
const _WIRE_OVERHEAD_BOUND: usize = PREFIX.len() + 2 + 3 + LOCKBOX_OVERHEAD;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum Inner {
    Data { space: SpaceId, ops: Vec<SignedOp>, envelopes: Vec<Envelope>, want_return: bool },
    Return { body: Vec<u8>, sig: Sig },
}

fn info(src: &SignPk, dst: &SignPk) -> Vec<u8> {
    let mut out = Vec::with_capacity(INFO_CTX.len() + 32 + 32);
    out.extend_from_slice(INFO_CTX);
    out.extend_from_slice(&src.0);
    out.extend_from_slice(&dst.0);
    out
}

pub(crate) fn bucket_for(len: usize) -> Option<usize> {
    BUCKETS.iter().copied().find(|&b| b >= len)
}

pub(crate) fn encode_inner(inner: &Inner) -> Result<Vec<u8>> {
    wire::encode_bounded(inner, MAX_PLAINTEXT)
}

pub(crate) fn seal_encoded(src: SignPk, dst: &MemberKeys, encoded: &[u8]) -> Result<Vec<u8>> {
    let bucket = bucket_for(encoded.len()).context("bundle payload exceeds maximum bucket")?;
    let mut padded = vec![0u8; bucket];
    padded[..encoded.len()].copy_from_slice(encoded);
    let lockbox = seal_lockbox(&dst.kex_pk, &info(&src, &dst.sign_pk), &padded)?;
    let mut out = Vec::with_capacity(PREFIX.len() + _WIRE_OVERHEAD_BOUND + bucket);
    out.extend_from_slice(PREFIX);
    out.extend_from_slice(&postcard::to_allocvec(&lockbox)?);
    ensure!(out.len() <= MAX_WIRE, "sealed bundle exceeds wire limit");
    Ok(out)
}

pub(crate) fn seal(src: SignPk, dst: &MemberKeys, inner: &Inner) -> Result<Vec<u8>> {
    let encoded = encode_inner(inner)?;
    seal_encoded(src, dst, &encoded)
}

pub(crate) fn open(keys: &DeviceKeys, src: SignPk, payload: &[u8]) -> Result<Inner> {
    ensure!(payload.len() <= MAX_WIRE, "sealed bundle too large");
    let rest = payload.strip_prefix(PREFIX).context("missing sealed bundle prefix")?;
    let (lockbox, trailing) = postcard::take_from_bytes::<Lockbox>(rest)?;
    ensure!(trailing.is_empty(), "trailing bytes after sealed bundle lockbox");
    let padded = keys.open_lockbox(&info(&src, &keys.sign_pk()), &lockbox)?;
    ensure!(BUCKETS.contains(&padded.len()), "unexpected sealed bundle bucket size");
    let (inner, padding) = postcard::take_from_bytes::<Inner>(&padded)?;
    ensure!(padding.iter().all(|&b| b == 0), "non-zero sealed bundle padding");
    Ok(inner)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use super::*;
    use mycel_crypto::Hash32;
    use mycel_sync::{Replica, StreamId};
    use mycel_trust::Role;

    #[test]
    fn round_trip_data_and_return() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();
        let space = Hash32([1; 32]);

        let data = Inner::Data { space, ops: Vec::new(), envelopes: Vec::new(), want_return: true };
        let sealed_data = seal(alice.sign_pk(), &bob.public(), &data).unwrap();
        assert!(sealed_data.starts_with(PREFIX));
        match open(&bob, alice.sign_pk(), &sealed_data).unwrap() {
            Inner::Data { space: s, ops, envelopes, want_return } => {
                assert_eq!(s, space);
                assert!(ops.is_empty() && envelopes.is_empty());
                assert!(want_return);
            }
            Inner::Return { .. } => panic!("expected Data"),
        }

        let body = b"receipt-body".to_vec();
        let sig = bob.sign("mycel/v1/durable-recipient-inventory", &[&body]);
        let ret = Inner::Return { body: body.clone(), sig };
        let sealed_ret = seal(bob.sign_pk(), &alice.public(), &ret).unwrap();
        match open(&alice, bob.sign_pk(), &sealed_ret).unwrap() {
            Inner::Return { body: got_body, sig: got_sig } => {
                assert_eq!(got_body, body);
                assert_eq!(got_sig, sig);
            }
            Inner::Data { .. } => panic!("expected Return"),
        }
    }

    #[test]
    fn third_device_and_mismatched_endpoints_cannot_open() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();
        let mallory = DeviceKeys::generate();

        let inner = Inner::Data { space: Hash32([2; 32]), ops: Vec::new(), envelopes: Vec::new(), want_return: false };
        let sealed = seal(alice.sign_pk(), &bob.public(), &inner).unwrap();

        // A third device cannot decrypt the lockbox.
        assert!(open(&mallory, alice.sign_pk(), &sealed).is_err());
        // Mallory re-wrapping Alice's ciphertext under his own outer `src` fails HPKE `info` verification.
        assert!(open(&bob, mallory.sign_pk(), &sealed).is_err());
        // Sealing to Mallory's key while claiming `dst` is Bob fails too.
        let misbound =
            seal_lockbox(&mallory.public().kex_pk, &info(&alice.sign_pk(), &bob.sign_pk()), &[0u8; BUCKETS[0]])
                .unwrap();
        let mut fake = PREFIX.to_vec();
        fake.extend_from_slice(&postcard::to_allocvec(&misbound).unwrap());
        assert!(open(&mallory, alice.sign_pk(), &fake).is_err());
    }

    #[test]
    fn every_plaintext_size_maps_to_exact_five_outer_lengths() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();
        let bob_pub = bob.public();

        let mut probe_sizes = vec![1usize, 100, 1024, 2047, 2048, 2049, 8191, 8192, 8193, 32767, 32768, 32769];
        probe_sizes.extend([131_071, 131_072, 131_073, 204_799, 204_800]);

        let mut outer_lengths = BTreeSet::new();
        for len in probe_sizes {
            let encoded = vec![0xabu8; len];
            let sealed = seal_encoded(alice.sign_pk(), &bob_pub, &encoded).unwrap();
            outer_lengths.insert(sealed.len());
        }
        assert_eq!(outer_lengths.len(), 5, "expected exact 5 buckets, got {outer_lengths:?}");
        assert_eq!(outer_lengths.into_iter().collect::<Vec<_>>(), vec![3200, 9344, 33921, 132_225, 205_953]);
    }

    #[test]
    fn rejects_nonzero_padding_and_oversize_bundles() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();

        let inner = Inner::Data { space: Hash32([3; 32]), ops: Vec::new(), envelopes: Vec::new(), want_return: false };
        let encoded = encode_inner(&inner).unwrap();
        let mut bad_padded = vec![0u8; BUCKETS[0]];
        bad_padded[..encoded.len()].copy_from_slice(&encoded);
        *bad_padded.last_mut().unwrap() = 1;
        let lockbox = seal_lockbox(&bob.public().kex_pk, &info(&alice.sign_pk(), &bob.sign_pk()), &bad_padded).unwrap();
        let mut wire = PREFIX.to_vec();
        wire.extend_from_slice(&postcard::to_allocvec(&lockbox).unwrap());
        assert!(open(&bob, alice.sign_pk(), &wire).is_err());

        // Trailing bytes after the lockbox are rejected.
        let mut valid = seal(alice.sign_pk(), &bob.public(), &inner).unwrap();
        valid.push(0);
        assert!(open(&bob, alice.sign_pk(), &valid).is_err());

        // Oversize plaintext (> MAX_PLAINTEXT) is rejected on seal.
        let oversized = vec![0u8; MAX_PLAINTEXT + 1];
        assert!(seal_encoded(alice.sign_pk(), &bob.public(), &oversized).is_err());

        // Oversize wire payload (> MAX_WIRE) is rejected on open.
        let too_long = vec![0u8; MAX_WIRE + 1];
        assert!(open(&bob, alice.sign_pk(), &too_long).is_err());
    }

    #[test]
    fn leaks_no_space_op_member_or_envelope_ids() {
        let alice = Arc::new(DeviceKeys::generate());
        let bob = DeviceKeys::generate();
        let carol = DeviceKeys::generate();

        let (mut replica, genesis) = Replica::create(alice.clone(), None).unwrap();
        let add_bob = replica.add_member(bob.public(), Role::Writer).unwrap();
        let add_carol = replica.add_member(carol.public(), Role::Writer).unwrap();
        let (_, env) = replica.append(StreamId::new_feed(), b"secret chat message".to_vec()).unwrap();

        let space = replica.space_id();
        let ops = replica.all_ops();
        let op_ids: Vec<_> = ops.iter().map(|op| op.id()).collect();
        let env_id = env.id();
        assert_eq!(op_ids.len(), 3);
        assert!(op_ids.contains(&genesis.id()));
        assert!(op_ids.contains(&add_bob.id()));
        assert!(op_ids.contains(&add_carol.id()));

        let inner = Inner::Data { space, ops, envelopes: vec![env], want_return: true };
        let sealed = seal(alice.sign_pk(), &bob.public(), &inner).unwrap();

        assert!(!sealed.windows(32).any(|w| w == space.0));
        assert!(!sealed.windows(32).any(|w| w == carol.sign_pk().0));
        assert!(!sealed.windows(32).any(|w| w == env_id.0));
        for op_id in &op_ids {
            assert!(!sealed.windows(32).any(|w| w == op_id.0));
        }
    }

    #[test]
    fn bundle_sizes_for_1_10_and_200_envelopes() {
        let alice = Arc::new(DeviceKeys::generate());
        let bob = DeviceKeys::generate();
        let (mut replica, _) = Replica::create(alice.clone(), None).unwrap();
        replica.add_member(bob.public(), Role::Writer).unwrap();

        let mut all_envs = Vec::new();
        for i in 0..200u32 {
            let msg = format!("chat message #{i:03} hello world");
            let (_, env) = replica.append(StreamId::new_feed(), msg.into_bytes()).unwrap();
            all_envs.push(env);
        }

        let space = replica.space_id();
        let ops = replica.all_ops();
        for count in [1usize, 10, 200] {
            let inner =
                Inner::Data { space, ops: ops.clone(), envelopes: all_envs[..count].to_vec(), want_return: true };
            let plain = encode_inner(&inner).unwrap();
            let sealed = seal(alice.sign_pk(), &bob.public(), &inner).unwrap();
            eprintln!(
                "sealed bundle ({count} envelopes + {} ops): plain={} B, outer={} B",
                ops.len(),
                plain.len(),
                sealed.len()
            );
            assert!(sealed.len() <= MAX_WIRE);
        }
        for ids_count in [1usize, 256] {
            let ids: Vec<_> = (0..ids_count).map(|i| Hash32([i as u8; 32])).collect();
            let pkt = crate::receipts::test_seal_return(&bob, &alice.public(), space, ids).unwrap();
            eprintln!("sealed return receipt ({ids_count} ids): outer={} B", pkt.len());
            assert!(pkt.len() <= MAX_RETURN_PACKET);
        }
    }
}
