//! End-to-end sealed, bucket-padded payloads for store-and-forward bundles
//! (`MYCEL/DTN/3`).
//!
//! Store-and-forward carriers (`mesh/dtn.rs`) can be any nearby device, not a
//! member of the conversation. Without sealing the whole bundle, a carrier
//! would read the `SpaceId`, every `Envelope` header, and the space's
//! membership ops (`SignedOp`s).
//!
//! Sealing with X-Wing HPKE (`mycel_crypto::seal_lockbox`) to the recipient's
//! `kex_pk` and padding to one of five fixed buckets hides the space,
//! membership, and envelope headers. A 32-byte receipt secret `r` travels inside
//! the seal, and its commitment `BLAKE3("mycel/v2/dtn-receipt-commit", r)` sits
//! in the outer 32-byte commitment header (bound into `bundle_id`, the source's
//! bundle signature, and the HPKE `info`), so delivery clears carrier copies via
//! preimage `r` instead of a public signature by `dst`. Carriers still learn
//! the outer `src`, `dst`, timing, and padded size bucket (`docs/TRUST.md` §8c).
//!
//! Note: because bundles are sealed to `dst.kex_pk` (derived from `dst`'s
//! identity seed), someone holding `dst`'s seed plus recorded bundles can
//! open the bundle wrapper; message plaintexts inside envelopes remain
//! protected by epoch keys and rotating reader keys (`docs/TRUST.md` §6).

use anyhow::{Context, Result, ensure};
use mycel_crypto::{DeviceKeys, Hash32, LOCKBOX_OVERHEAD, Lockbox, MemberKeys, Sig, SignPk, seal_lockbox};
use mycel_sync::Envelope;
use mycel_trust::{SignedOp, SpaceId};
use serde::{Deserialize, Serialize};

use crate::wire;

/// Outer prefix identifying a sealed, bucket-padded DTN bundle payload with
/// hash-preimage delivery receipt commitment (`MYCEL/DTN/3`).
pub(crate) const PREFIX3: &[u8] = b"MYCEL/DTN/3\0";
/// Transition DTN/2 prefix (recipient-signed clearing receipts); decoded for one
/// release (target removal: 2027-02).
pub(crate) const PREFIX: &[u8] = b"MYCEL/DTN/2\0";
/// Domain separation prefix for DTN/3 HPKE `info` binding `src`, `dst`, and `commit`.
const INFO_CTX_V3: &[u8] = b"mycel/v2/dtn-bundle";
/// Domain separation prefix for DTN/2 HPKE `info` binding `src` and `dst`.
const INFO_CTX: &[u8] = b"mycel/v1/dtn-bundle";
/// Domain separation context for hash-preimage receipt commitments.
pub(crate) const RECEIPT_COMMIT_CTX: &str = "mycel/v2/dtn-receipt-commit";
/// Fixed plaintext padding buckets (in bytes) before HPKE sealing.
pub(crate) const BUCKETS: [usize; 5] = [2 * 1024, 8 * 1024, 32 * 1024, 128 * 1024, 200 * 1024];
/// Maximum encoded `Inner` + `receipt_secret` length accepted into a sealed bundle.
pub(crate) const MAX_PLAINTEXT: usize = BUCKETS[BUCKETS.len() - 1];
/// Maximum wire length of a sealed bundle (safely under DTN's 256 KiB cap;
/// the 200 KiB bucket produces `12 + 32 + 2 + 1120 + 3 + 204800 + 16 = 205985` bytes).
pub(crate) const MAX_WIRE: usize = 220 * 1024;
/// Maximum wire length of a sealed returning receipt (fits the 32 KiB bucket
/// at `33953` bytes for up to `receipts::MAX_IDS` = 256 envelope IDs).
pub(crate) const MAX_RETURN_PACKET: usize = 36 * 1024;
/// Extra overhead above `2 + LOCKBOX_OVERHEAD`: `PREFIX3` (12) + `commit` (32) +
/// `enc` len (2) + `ct` len (up to 3).
const _WIRE_OVERHEAD_BOUND: usize = PREFIX3.len() + 32 + 2 + 3 + LOCKBOX_OVERHEAD;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum Inner {
    Data { space: SpaceId, ops: Vec<SignedOp>, envelopes: Vec<Envelope>, want_return: bool },
    Return { body: Vec<u8>, sig: Sig },
}

#[derive(Debug, Serialize, Deserialize)]
struct Sealed {
    receipt_secret: [u8; 32],
    inner: Inner,
}

pub(crate) struct Opened {
    pub(crate) inner: Inner,
    #[cfg(test)]
    pub(crate) is_v3: bool,
    pub(crate) receipt_secret: Option<[u8; 32]>,
}

pub(crate) fn receipt_commit(secret: &[u8; 32]) -> Hash32 {
    Hash32::digest(RECEIPT_COMMIT_CTX, secret)
}

/// Extract the outer receipt commitment from a `MYCEL/DTN/3\0` payload without
/// opening the lockbox.
pub(crate) fn receipt_commitment(payload: &[u8]) -> Option<Hash32> {
    let rest = payload.strip_prefix(PREFIX3)?;
    let arr: [u8; 32] = rest.get(..32)?.try_into().ok()?;
    Some(Hash32(arr))
}

fn info(src: &SignPk, dst: &SignPk) -> Vec<u8> {
    let mut out = Vec::with_capacity(INFO_CTX.len() + 32 + 32);
    out.extend_from_slice(INFO_CTX);
    out.extend_from_slice(&src.0);
    out.extend_from_slice(&dst.0);
    out
}

fn info_v3(src: &SignPk, dst: &SignPk, commit: &Hash32) -> Vec<u8> {
    let mut out = Vec::with_capacity(INFO_CTX_V3.len() + 32 + 32 + 32);
    out.extend_from_slice(INFO_CTX_V3);
    out.extend_from_slice(&src.0);
    out.extend_from_slice(&dst.0);
    out.extend_from_slice(&commit.0);
    out
}

pub(crate) fn bucket_for(len: usize) -> Option<usize> {
    BUCKETS.iter().copied().find(|&b| b >= len)
}

pub(crate) fn encode_inner(inner: &Inner) -> Result<Vec<u8>> {
    wire::encode_bounded(inner, MAX_PLAINTEXT.saturating_sub(32))
}

pub(crate) fn seal_encoded(src: SignPk, dst: &MemberKeys, encoded: &[u8]) -> Result<Vec<u8>> {
    seal_encoded_with_secret(src, dst, encoded, mycel_crypto::random())
}

fn seal_encoded_with_secret(src: SignPk, dst: &MemberKeys, encoded: &[u8], secret: [u8; 32]) -> Result<Vec<u8>> {
    let total = 32usize.checked_add(encoded.len()).context("bundle payload size overflow")?;
    let bucket = bucket_for(total).context("bundle payload exceeds maximum bucket")?;
    let mut padded = vec![0u8; bucket];
    padded[..32].copy_from_slice(&secret);
    padded[32..total].copy_from_slice(encoded);
    let commit = receipt_commit(&secret);
    let lockbox = seal_lockbox(&dst.kex_pk, &info_v3(&src, &dst.sign_pk, &commit), &padded)?;
    let mut out = Vec::with_capacity(PREFIX3.len() + 32 + _WIRE_OVERHEAD_BOUND + bucket);
    out.extend_from_slice(PREFIX3);
    out.extend_from_slice(&commit.0);
    out.extend_from_slice(&postcard::to_allocvec(&lockbox)?);
    ensure!(out.len() <= MAX_WIRE, "sealed bundle exceeds wire limit");
    Ok(out)
}

pub(crate) fn seal(src: SignPk, dst: &MemberKeys, inner: &Inner) -> Result<Vec<u8>> {
    let encoded = encode_inner(inner)?;
    seal_encoded(src, dst, &encoded)
}

#[cfg(test)]
pub(crate) fn test_seal_v2(src: SignPk, dst: &MemberKeys, inner: &Inner) -> Result<Vec<u8>> {
    let encoded = wire::encode_bounded(inner, MAX_PLAINTEXT)?;
    let bucket = bucket_for(encoded.len()).context("bundle payload exceeds maximum bucket")?;
    let mut padded = vec![0u8; bucket];
    padded[..encoded.len()].copy_from_slice(&encoded);
    let lockbox = seal_lockbox(&dst.kex_pk, &info(&src, &dst.sign_pk), &padded)?;
    let mut out = Vec::with_capacity(PREFIX.len() + _WIRE_OVERHEAD_BOUND + bucket);
    out.extend_from_slice(PREFIX);
    out.extend_from_slice(&postcard::to_allocvec(&lockbox)?);
    ensure!(out.len() <= MAX_WIRE, "sealed bundle exceeds wire limit");
    Ok(out)
}

pub(crate) fn open(keys: &DeviceKeys, src: SignPk, payload: &[u8]) -> Result<Opened> {
    ensure!(payload.len() <= MAX_WIRE, "sealed bundle too large");
    if let Some(rest) = payload.strip_prefix(PREFIX3) {
        ensure!(rest.len() >= 32, "missing sealed bundle commitment");
        let commit = Hash32(rest[..32].try_into()?);
        let (lockbox, trailing) = postcard::take_from_bytes::<Lockbox>(&rest[32..])?;
        ensure!(trailing.is_empty(), "trailing bytes after sealed bundle lockbox");
        let padded = keys.open_lockbox(&info_v3(&src, &keys.sign_pk(), &commit), &lockbox)?;
        ensure!(BUCKETS.contains(&padded.len()), "unexpected sealed bundle bucket size");
        let (sealed, padding) = postcard::take_from_bytes::<Sealed>(&padded)?;
        ensure!(padding.iter().all(|&b| b == 0), "non-zero sealed bundle padding");
        let receipt_secret = (receipt_commit(&sealed.receipt_secret) == commit).then_some(sealed.receipt_secret);
        return Ok(Opened {
            inner: sealed.inner,
            #[cfg(test)]
            is_v3: true,
            receipt_secret,
        });
    }
    let rest = payload.strip_prefix(PREFIX).context("missing sealed bundle prefix")?;
    let (lockbox, trailing) = postcard::take_from_bytes::<Lockbox>(rest)?;
    ensure!(trailing.is_empty(), "trailing bytes after sealed bundle lockbox");
    let padded = keys.open_lockbox(&info(&src, &keys.sign_pk()), &lockbox)?;
    ensure!(BUCKETS.contains(&padded.len()), "unexpected sealed bundle bucket size");
    let (inner, padding) = postcard::take_from_bytes::<Inner>(&padded)?;
    ensure!(padding.iter().all(|&b| b == 0), "non-zero sealed bundle padding");
    Ok(Opened {
        inner,
        #[cfg(test)]
        is_v3: false,
        receipt_secret: None,
    })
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
    fn round_trip_data_and_return_and_legacy_v2() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();
        let space = Hash32([1; 32]);

        let data = Inner::Data { space, ops: Vec::new(), envelopes: Vec::new(), want_return: true };
        let sealed_data = seal(alice.sign_pk(), &bob.public(), &data).unwrap();
        assert!(sealed_data.starts_with(PREFIX3));
        let commit = receipt_commitment(&sealed_data).unwrap();
        let opened = open(&bob, alice.sign_pk(), &sealed_data).unwrap();
        assert!(opened.is_v3);
        let secret = opened.receipt_secret.expect("DTN/3 secret");
        assert_eq!(receipt_commit(&secret), commit);
        match opened.inner {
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
        let ret_opened = open(&alice, bob.sign_pk(), &sealed_ret).unwrap();
        assert!(ret_opened.is_v3 && ret_opened.receipt_secret.is_some());
        match ret_opened.inner {
            Inner::Return { body: got_body, sig: got_sig } => {
                assert_eq!(got_body, body);
                assert_eq!(got_sig, sig);
            }
            Inner::Data { .. } => panic!("expected Return"),
        }

        // Legacy MYCEL/DTN/2 continues to open during the transition period.
        let legacy = test_seal_v2(alice.sign_pk(), &bob.public(), &data).unwrap();
        assert!(receipt_commitment(&legacy).is_none());
        let leg_opened = open(&bob, alice.sign_pk(), &legacy).unwrap();
        assert!(!leg_opened.is_v3 && leg_opened.receipt_secret.is_none());
    }

    #[test]
    fn third_device_and_mismatched_endpoints_or_commit_cannot_open() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();
        let mallory = DeviceKeys::generate();

        let inner = Inner::Data { space: Hash32([2; 32]), ops: Vec::new(), envelopes: Vec::new(), want_return: false };
        let sealed = seal(alice.sign_pk(), &bob.public(), &inner).unwrap();

        // A third device cannot decrypt the lockbox.
        assert!(open(&mallory, alice.sign_pk(), &sealed).is_err());
        // Mallory re-wrapping Alice's ciphertext under his own outer `src` fails HPKE `info` verification.
        assert!(open(&bob, mallory.sign_pk(), &sealed).is_err());
        // Flipping a bit in the outer commitment fails HPKE `info` verification.
        let mut flipped = sealed.clone();
        flipped[PREFIX3.len()] ^= 1;
        assert!(open(&bob, alice.sign_pk(), &flipped).is_err());
        // Sealing to Mallory's key while claiming `dst` is Bob fails too.
        let commit = Hash32([0; 32]);
        let misbound = seal_lockbox(
            &mallory.public().kex_pk,
            &info_v3(&alice.sign_pk(), &bob.sign_pk(), &commit),
            &[0u8; BUCKETS[0]],
        )
        .unwrap();
        let mut fake = PREFIX3.to_vec();
        fake.extend_from_slice(&commit.0);
        fake.extend_from_slice(&postcard::to_allocvec(&misbound).unwrap());
        assert!(open(&mallory, alice.sign_pk(), &fake).is_err());

        // If sender deliberately puts wrong `receipt_secret` inside for a claimed `header_commit`,
        // receiver still opens the data (marked `is_v3: true`) and refuses to reveal a bogus secret.
        let encoded = encode_inner(&inner).unwrap();
        let wrong_secret = [0x44u8; 32];
        let header_commit = Hash32([0x99u8; 32]);
        let mut padded = vec![0u8; BUCKETS[0]];
        padded[..32].copy_from_slice(&wrong_secret);
        padded[32..32 + encoded.len()].copy_from_slice(&encoded);
        let lockbox =
            seal_lockbox(&bob.public().kex_pk, &info_v3(&alice.sign_pk(), &bob.sign_pk(), &header_commit), &padded)
                .unwrap();
        let mut mismatched = PREFIX3.to_vec();
        mismatched.extend_from_slice(&header_commit.0);
        mismatched.extend_from_slice(&postcard::to_allocvec(&lockbox).unwrap());
        let opened = open(&bob, alice.sign_pk(), &mismatched).unwrap();
        assert!(opened.is_v3);
        assert!(opened.receipt_secret.is_none());
    }

    #[test]
    fn every_plaintext_size_maps_to_exact_five_outer_lengths_and_matches_struct_layout() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();
        let bob_pub = bob.public();

        let inner = Inner::Data { space: Hash32([5; 32]), ops: Vec::new(), envelopes: Vec::new(), want_return: false };
        let secret = [0x2au8; 32];
        let raw_encoded = encode_inner(&inner).unwrap();
        let struct_encoded = postcard::to_allocvec(&Sealed { receipt_secret: secret, inner }).unwrap();
        assert_eq!(struct_encoded, [&secret[..], &raw_encoded[..]].concat());

        let mut probe_sizes = vec![1usize, 100, 1024, 2015, 2016, 2017, 8159, 8160, 8161, 32735, 32736, 32737];
        probe_sizes.extend([131_039, 131_040, 131_041, MAX_PLAINTEXT - 33, MAX_PLAINTEXT - 32]);

        let mut outer_lengths = BTreeSet::new();
        for len in probe_sizes {
            let encoded = vec![0xabu8; len];
            let sealed = seal_encoded(alice.sign_pk(), &bob_pub, &encoded).unwrap();
            outer_lengths.insert(sealed.len());
        }
        assert_eq!(outer_lengths.len(), 5, "expected exact 5 buckets, got {outer_lengths:?}");
        assert_eq!(outer_lengths.into_iter().collect::<Vec<_>>(), vec![3232, 9376, 33953, 132_257, 205_985]);
    }

    #[test]
    fn rejects_nonzero_padding_and_oversize_bundles() {
        let alice = DeviceKeys::generate();
        let bob = DeviceKeys::generate();

        let inner = Inner::Data { space: Hash32([3; 32]), ops: Vec::new(), envelopes: Vec::new(), want_return: false };
        let encoded = encode_inner(&inner).unwrap();
        let secret = [0x11u8; 32];
        let commit = receipt_commit(&secret);
        let mut bad_padded = vec![0u8; BUCKETS[0]];
        bad_padded[..32].copy_from_slice(&secret);
        bad_padded[32..32 + encoded.len()].copy_from_slice(&encoded);
        *bad_padded.last_mut().unwrap() = 1;
        let lockbox =
            seal_lockbox(&bob.public().kex_pk, &info_v3(&alice.sign_pk(), &bob.sign_pk(), &commit), &bad_padded)
                .unwrap();
        let mut wire = PREFIX3.to_vec();
        wire.extend_from_slice(&commit.0);
        wire.extend_from_slice(&postcard::to_allocvec(&lockbox).unwrap());
        assert!(open(&bob, alice.sign_pk(), &wire).is_err());

        // Trailing bytes after the lockbox are rejected.
        let mut valid = seal(alice.sign_pk(), &bob.public(), &inner).unwrap();
        valid.push(0);
        assert!(open(&bob, alice.sign_pk(), &valid).is_err());

        // Oversize plaintext (> MAX_PLAINTEXT - 32) is rejected on seal.
        let oversized = vec![0u8; MAX_PLAINTEXT - 31];
        assert!(seal_encoded(alice.sign_pk(), &bob.public(), &oversized).is_err());

        // Oversize wire payload (> MAX_WIRE) is rejected on open.
        let too_long = vec![0u8; MAX_WIRE + 1];
        assert!(open(&bob, alice.sign_pk(), &too_long).is_err());
    }

    #[test]
    fn leaks_no_space_op_member_envelope_ids_or_receipt_secret() {
        let alice = Arc::new(DeviceKeys::generate());
        let bob = DeviceKeys::generate();
        let carol = DeviceKeys::generate();

        let (mut replica, _genesis) = Replica::create(alice.clone(), None).unwrap();
        let _add_bob = replica.add_member(bob.public(), Role::Writer).unwrap();
        let _add_carol = replica.add_member(carol.public(), Role::Writer).unwrap();
        let (_, env) = replica.append(StreamId::new_feed(), b"secret chat message".to_vec()).unwrap();

        let space = replica.space_id();
        let ops = replica.all_ops();
        let op_ids: Vec<_> = ops.iter().map(|op| op.id()).collect();
        let env_id = env.id();

        let inner = Inner::Data { space, ops, envelopes: vec![env], want_return: true };
        let encoded = encode_inner(&inner).unwrap();
        let secret = [0x7du8; 32];
        let sealed = seal_encoded_with_secret(alice.sign_pk(), &bob.public(), &encoded, secret).unwrap();

        assert!(!sealed.windows(32).any(|w| w == space.0));
        assert!(!sealed.windows(32).any(|w| w == carol.sign_pk().0));
        assert!(!sealed.windows(32).any(|w| w == env_id.0));
        assert!(!sealed.windows(32).any(|w| w == secret));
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
