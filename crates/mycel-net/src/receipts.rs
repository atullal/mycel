//! Versioned, end-recipient evidence. The return is signed by the original
//! reader and sealed to the original author. Mesh custody acks only retire
//! this return packet; they never update a chat's delivery state.
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use mycel_crypto::{DeviceKeys, Hash32, Lockbox, MemberKeys, Sig, SignPk};
use mycel_trust::SpaceId;
use parking_lot::Mutex;
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};

use super::{Inner, Mesh, mesh};

pub(super) const WANT: &[u8] = b"MYCEL/RX/1";
/// Legacy unpadded return-receipt prefix; retained for decoding older peers
/// until 2027-02. New receipts travel inside `sealed_bundle::Inner::Return`.
pub(super) const PACKET: &[u8] = b"MYCEL/SEALED/RX/1\0";
const SIGN: &str = "mycel/v1/durable-recipient-inventory";
const SEAL: &[u8] = b"mycel/v1/private-recipient-inventory";
pub(super) const MAX_IDS: usize = 256;
const MAX_PACKET: usize = crate::sealed_bundle::MAX_RETURN_PACKET;
const MAX_PENDING: usize = 1024;
const RETENTION_MS: u64 = 3 * 24 * 3600 * 1000;
const RETURNS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("pending_v1");
const OWNER: TableDefinition<u8, &[u8]> = TableDefinition::new("owner");

#[derive(Serialize, Deserialize)]
struct Inventory {
    space: SpaceId,
    author: SignPk,
    reader: SignPk,
    ids: Vec<Hash32>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    to: SignPk,
    packet: Vec<u8>,
    until: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// Legacy `MYCEL/SEALED/RX/1\0` return encoder; retained for answering
/// legacy `DtnPayload + WANT` senders during the transition release (remove after 2027-02).
fn seal_legacy(keys: &DeviceKeys, author: &MemberKeys, space: SpaceId, ids: Vec<Hash32>) -> Result<Vec<u8>> {
    ensure!(!ids.is_empty() && ids.len() <= MAX_IDS, "invalid receipt length");
    let body = postcard::to_allocvec(&Inventory { space, author: author.sign_pk, reader: keys.sign_pk(), ids })?;
    let sig = keys.sign(SIGN, &[&body]);
    let content = postcard::to_allocvec(&(body, sig))?;
    let lockbox = mycel_crypto::seal_lockbox(&author.kex_pk, SEAL, &content)?;
    let mut packet = PACKET.to_vec();
    packet.extend_from_slice(&postcard::to_allocvec(&lockbox)?);
    ensure!(packet.len() <= MAX_PACKET, "oversize return");
    Ok(packet)
}

fn seal(keys: &DeviceKeys, author: &MemberKeys, space: SpaceId, ids: Vec<Hash32>) -> Result<Vec<u8>> {
    ensure!(!ids.is_empty() && ids.len() <= MAX_IDS, "invalid receipt length");
    let body = postcard::to_allocvec(&Inventory { space, author: author.sign_pk, reader: keys.sign_pk(), ids })?;
    let sig = keys.sign(SIGN, &[&body]);
    let packet =
        crate::sealed_bundle::seal(keys.sign_pk(), author, &crate::sealed_bundle::Inner::Return { body, sig })?;
    ensure!(packet.len() <= MAX_PACKET, "oversize return");
    Ok(packet)
}

fn open_inner(keys: &DeviceKeys, source: SignPk, body: &[u8], sig: &Sig) -> Result<Inventory> {
    source.verify(SIGN, &[body], sig)?;
    let (receipt, rest) = postcard::take_from_bytes::<Inventory>(body)?;
    ensure!(rest.is_empty() && !receipt.ids.is_empty() && receipt.ids.len() <= MAX_IDS, "invalid receipt ids");
    ensure!(
        receipt.author == keys.sign_pk() && receipt.reader == source && source != receipt.author,
        "wrong receipt identity"
    );
    Ok(receipt)
}

/// Legacy `MYCEL/SEALED/RX/1\0` return decoder; retained for one release (remove after 2027-02).
fn open(keys: &DeviceKeys, source: SignPk, bytes: &[u8]) -> Result<Inventory> {
    ensure!(bytes.len() <= MAX_PACKET, "oversize receipt");
    let (lockbox, rest) = postcard::take_from_bytes::<Lockbox>(bytes)?;
    ensure!(rest.is_empty(), "invalid sealed receipt");
    let content = keys.open_lockbox(SEAL, &lockbox)?;
    let ((body, sig), rest) = postcard::take_from_bytes::<(&[u8], Sig)>(&content)?;
    ensure!(rest.is_empty(), "invalid receipt encoding");
    open_inner(keys, source, body, &sig)
}

#[cfg(any(test, feature = "courier-test"))]
pub(crate) fn test_return_ids(author: &DeviceKeys, reader: SignPk, payload: &[u8]) -> Option<Vec<Hash32>> {
    if let Some(sealed) = payload.strip_prefix(PACKET) {
        return Some(open(author, reader, sealed).ok()?.ids);
    }
    match crate::sealed_bundle::open(author, reader, payload).ok()?.inner {
        crate::sealed_bundle::Inner::Return { body, sig } => Some(open_inner(author, reader, &body, &sig).ok()?.ids),
        crate::sealed_bundle::Inner::Data { .. } => None,
    }
}

#[derive(Default)]
struct State {
    requests: HashMap<Hash32, Pending>,
    by_bundle: HashMap<Hash32, Hash32>,
    by_receipt: HashMap<Hash32, Hash32>,
}

/// Only sealed responses are stored here. The original request hash makes a
/// repeated carrier handoff idempotent despite randomized public-key sealing.
pub(super) struct Queue {
    db: Database,
    owner: SignPk,
    state: Mutex<State>,
}

impl Queue {
    pub fn open(path: &Path, owner: SignPk) -> Result<Self> {
        let db = Database::create(path)?;
        let write = db.begin_write()?;
        {
            let mut who = write.open_table(OWNER)?;
            if let Some(found) = who.get(0)? {
                ensure!(found.value() == &owner.0[..], "receipt queue belongs to another profile");
            } else {
                who.insert(0, &owner.0[..])?;
            }
            write.open_table(RETURNS)?;
        }
        write.commit()?;
        let mut state = State::default();
        let mut corrupt = Vec::new();
        let mut corrupt_raw = Vec::new();
        {
            let read = db.begin_read()?;
            for item in read.open_table(RETURNS)?.iter()? {
                let (key, value) = item?;
                let Ok(arr): std::result::Result<[u8; 32], _> = key.value().try_into() else {
                    corrupt_raw.push(key.value().to_vec());
                    continue;
                };
                let request = Hash32(arr);
                if state.requests.len() >= MAX_PENDING || value.value().len() > MAX_PACKET + 128 {
                    corrupt.push(request);
                    continue;
                }
                let Ok(pending) = postcard::from_bytes::<Pending>(value.value()) else {
                    corrupt.push(request);
                    continue;
                };
                if !(pending.packet.starts_with(crate::sealed_bundle::PREFIX3)
                    || pending.packet.starts_with(crate::sealed_bundle::PREFIX)
                    || pending.packet.starts_with(PACKET))
                {
                    corrupt.push(request);
                    continue;
                }
                state.by_bundle.insert(mesh::bundle_id(&owner, &pending.to, &pending.packet), request);
                if let Some(commit) = crate::sealed_bundle::receipt_commitment(&pending.packet) {
                    state.by_receipt.insert(commit, request);
                }
                state.requests.insert(request, pending);
            }
        }
        let queue = Self { db, owner, state: Mutex::new(state) };
        if !corrupt_raw.is_empty() {
            let write = queue.db.begin_write()?;
            {
                let mut table = write.open_table(RETURNS)?;
                for raw in &corrupt_raw {
                    table.remove(raw.as_slice())?;
                }
            }
            write.commit()?;
        }
        if !corrupt.is_empty() {
            let mut s = queue.state.lock();
            queue.remove(&mut s, &corrupt)?;
        }
        queue.sweep()?;
        Ok(queue)
    }

    fn remove(&self, state: &mut State, requests: &[Hash32]) -> Result<()> {
        if requests.is_empty() {
            return Ok(());
        }
        let write = self.db.begin_write()?;
        {
            let mut table = write.open_table(RETURNS)?;
            for request in requests {
                table.remove(&request.0[..])?;
            }
        }
        write.commit()?;
        for request in requests {
            if let Some(p) = state.requests.remove(request) {
                state.by_bundle.remove(&mesh::bundle_id(&self.owner, &p.to, &p.packet));
                if let Some(commit) = crate::sealed_bundle::receipt_commitment(&p.packet) {
                    state.by_receipt.remove(&commit);
                }
            }
        }
        Ok(())
    }

    pub fn sweep(&self) -> Result<()> {
        let mut state = self.state.lock();
        let now = now();
        let old: Vec<_> = state
            .requests
            .iter()
            .filter(|(_, p)| p.until <= now || p.until.saturating_sub(now) > RETENTION_MS)
            .map(|(id, _)| *id)
            .collect();
        self.remove(&mut state, &old)
    }

    pub fn acknowledge(&self, id: Hash32, signer: SignPk, sig: Sig) {
        let mut state = self.state.lock();
        if let Some(request) = state.by_bundle.get(&id).copied()
            && state.requests.get(&request).is_some_and(|p| p.to == signer)
            && mesh::verify_receipt(&mesh::dtn::Receipt { id, dst: signer, sig })
        {
            let _ = self.remove(&mut state, &[request]);
        }
    }

    pub fn acknowledge_preimage(&self, commit: Hash32) {
        let mut state = self.state.lock();
        if let Some(request) = state.by_receipt.get(&commit).copied() {
            let _ = self.remove(&mut state, &[request]);
        }
    }

    fn submit(mesh: &Mesh, p: &Pending) -> Result<()> {
        let left = p.until.saturating_sub(now());
        ensure!(left > 0, "receipt expired");
        mesh.send_bundle(p.to, p.packet.clone().into(), Duration::from_millis(left))
            .context("return path not available")?;
        Ok(())
    }

    pub fn replay(&self, mesh: &Mesh) {
        if self.sweep().is_err() {
            return;
        }
        for p in self.state.lock().requests.values() {
            let _ = Self::submit(mesh, p);
        }
    }

    fn enqueue(&self, mesh: &Mesh, request: Hash32, to: SignPk, make: impl FnOnce() -> Result<Vec<u8>>) -> Result<()> {
        self.sweep()?;
        let mut state = self.state.lock();
        if let Some(p) = state.requests.get(&request) {
            return Self::submit(mesh, p);
        }
        ensure!(state.requests.len() < MAX_PENDING, "receipt queue full");
        let p = Pending { to, packet: make()?, until: now().saturating_add(RETENTION_MS) };
        let bytes = postcard::to_allocvec(&p)?;
        let write = self.db.begin_write()?;
        write.open_table(RETURNS)?.insert(&request.0[..], bytes.as_slice())?;
        write.commit()?;
        let id = mesh::bundle_id(&self.owner, &p.to, &p.packet);
        state.by_bundle.insert(id, request);
        if let Some(commit) = crate::sealed_bundle::receipt_commitment(&p.packet) {
            state.by_receipt.insert(commit, request);
        }
        state.requests.insert(request, p.clone());
        Self::submit(mesh, &p)
    }
}

fn original_recipient(r: &mycel_sync::Replica, id: &Hash32, author: SignPk, reader: SignPk) -> bool {
    r.envelope(id).is_some_and(|e| e.header.author == author) && r.original_readers(id).contains(&reader)
}

impl Inner {
    fn accept_return_proof(&self, source: SignPk, proof: Inventory) -> Result<()> {
        self.with_space(&proof.space, |r| -> Result<()> {
            for id in &proof.ids {
                ensure!(original_recipient(r, id, proof.author, source), "receipt is not from an original recipient");
            }
            Ok(())
        })??;
        // only storing who holds what can fail here, and that may pass
        self.note_inventory(&proof.space, source, &proof.ids).context(super::Retry)
    }

    pub(super) fn accept_return(&self, source: SignPk, sealed: &[u8]) -> Result<()> {
        let proof = open(&self.keys, source, sealed)?;
        self.accept_return_proof(source, proof)
    }

    pub(super) fn accept_return_inner(&self, source: SignPk, body: &[u8], sig: &Sig) -> Result<()> {
        let proof = open_inner(&self.keys, source, body, sig)?;
        self.accept_return_proof(source, proof)
    }

    pub(super) fn return_inventory(
        &self,
        author: SignPk,
        space: SpaceId,
        delivered: &[Hash32],
        request: Hash32,
        legacy: bool,
    ) -> Result<()> {
        let (Some(queue), Some(mesh)) = (&self.returns, &self.mesh) else { return Ok(()) };
        let eligible = self.with_space(&space, |r| -> Result<_> {
            let reader = self.keys.sign_pk();
            let mut ids = Vec::new();
            for &id in delivered {
                if !original_recipient(r, &id, author, reader) {
                    continue;
                }
                match r.status(&id) {
                    mycel_sync::Status::Valid => ids.push(id),
                    // A receipt is deduplicated by the entire request ID. A
                    // partial proof would permanently omit late predecessors.
                    mycel_sync::Status::Pending(_) => anyhow::bail!("waiting for earlier envelopes"),
                    mycel_sync::Status::Invalid(_) => {}
                }
            }
            Ok(r.members().into_iter().find(|(key, _)| key.sign_pk == author).map(|(key, _)| (key, ids)))
        })??;
        if let Some((keys, ids)) = eligible
            && !ids.is_empty()
        {
            queue.enqueue(mesh, request, author, || {
                if legacy { seal_legacy(&self.keys, &keys, space, ids) } else { seal(&self.keys, &keys, space, ids) }
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn test_seal_return(
    keys: &DeviceKeys,
    author: &MemberKeys,
    space: SpaceId,
    ids: Vec<Hash32>,
) -> Result<Vec<u8>> {
    seal(keys, author, space, ids)
}

#[cfg(test)]
pub(crate) fn test_seal_legacy_return(
    keys: &DeviceKeys,
    author: &MemberKeys,
    space: SpaceId,
    ids: Vec<Hash32>,
) -> Result<Vec<u8>> {
    seal_legacy(keys, author, space, ids)
}

#[cfg(test)]
pub(crate) fn test_open_legacy_return(keys: &DeviceKeys, source: SignPk, sealed: &[u8]) -> Result<Vec<Hash32>> {
    Ok(open(keys, source, sealed)?.ids)
}

#[cfg(test)]
impl Queue {
    pub(super) fn queued_packets(&self) -> Vec<Vec<u8>> {
        self.state.lock().requests.values().map(|p| p.packet.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn only_the_original_author_can_open_the_original_readers_signature() {
        let author = DeviceKeys::generate();
        let reader = DeviceKeys::generate();
        let carrier = DeviceKeys::generate();
        let space = Hash32([9; 32]);
        let id = Hash32([7; 32]);
        let packet = seal(&reader, &author.public(), space, vec![id]).unwrap();
        assert!(packet.starts_with(crate::sealed_bundle::PREFIX3));
        assert!(!packet.windows(32).any(|p| p == id.0 || p == space.0));

        let open_new = |keys: &DeviceKeys, src: SignPk, pkt: &[u8]| -> Result<Inventory> {
            match crate::sealed_bundle::open(keys, src, pkt)?.inner {
                crate::sealed_bundle::Inner::Return { body, sig } => open_inner(keys, src, &body, &sig),
                crate::sealed_bundle::Inner::Data { .. } => anyhow::bail!("expected return"),
            }
        };

        assert_eq!(open_new(&author, reader.sign_pk(), &packet).unwrap().ids, vec![id]);
        assert!(open_new(&carrier, reader.sign_pk(), &packet).is_err());
        assert!(open_new(&author, carrier.sign_pk(), &packet).is_err());
        let mut damaged = packet.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(open_new(&author, reader.sign_pk(), &damaged).is_err());

        // 256 receipt IDs also fit within the unified sealed bundle cap.
        let max_ids: Vec<_> = (0..MAX_IDS).map(|i| Hash32([i as u8; 32])).collect();
        let max_packet = seal(&reader, &author.public(), space, max_ids.clone()).unwrap();
        assert_eq!(open_new(&author, reader.sign_pk(), &max_packet).unwrap().ids, max_ids);
    }

    #[test]
    fn legacy_sealed_rx1_packets_are_still_accepted() {
        let author = DeviceKeys::generate();
        let reader = DeviceKeys::generate();
        let space = Hash32([9; 32]);
        let id = Hash32([7; 32]);
        let body = postcard::to_allocvec(&Inventory {
            space,
            author: author.sign_pk(),
            reader: reader.sign_pk(),
            ids: vec![id],
        })
        .unwrap();
        let sig = reader.sign(SIGN, &[&body]);
        let content = postcard::to_allocvec(&(body, sig)).unwrap();
        let lockbox = mycel_crypto::seal_lockbox(&author.public().kex_pk, SEAL, &content).unwrap();
        let sealed = postcard::to_allocvec(&lockbox).unwrap();
        assert_eq!(open(&author, reader.sign_pk(), &sealed).unwrap().ids, vec![id]);
    }

    #[test]
    fn keepers_and_later_members_cannot_confirm_earlier_authored_messages() {
        let author = Arc::new(DeviceKeys::generate());
        let reader = DeviceKeys::generate();
        let keeper = DeviceKeys::generate();
        let later = DeviceKeys::generate();
        let (mut r, _) = mycel_sync::Replica::create(author.clone(), None).unwrap();
        r.add_member(reader.public(), mycel_trust::Role::Writer).unwrap();
        r.add_member(keeper.public(), mycel_trust::Role::Relay).unwrap();
        let (_, env) = r.append(mycel_sync::StreamId::new_feed(), b"text".to_vec()).unwrap();
        r.add_member(later.public(), mycel_trust::Role::Writer).unwrap();
        r.remove_member(reader.sign_pk()).unwrap();
        assert!(original_recipient(&r, &env.id(), author.sign_pk(), reader.sign_pk()));
        assert!(!original_recipient(&r, &env.id(), author.sign_pk(), keeper.sign_pk()));
        assert!(!original_recipient(&r, &env.id(), author.sign_pk(), later.sign_pk()));
        assert!(!original_recipient(&r, &env.id(), later.sign_pk(), reader.sign_pk()));
    }

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new(prefix: &str) -> Self {
            let path = std::env::temp_dir().join(format!("{prefix}-{}", mycel_crypto::random_u64()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_pending_sealed_return_survives_recipient_reboot_and_repeated_handoffs() {
        let reader = Arc::new(DeviceKeys::generate());
        let author = DeviceKeys::generate();
        let space = Hash32([9; 32]);
        let req = Hash32([6; 32]);
        let folder = TempDir::new("mycel-return");
        let path = folder.0.join("returns.redb");
        let mesh = Mesh::new(reader.clone(), "reader", Default::default());
        let queue = Queue::open(&path, reader.sign_pk()).unwrap();
        queue
            .enqueue(&mesh, req, author.sign_pk(), || seal(&reader, &author.public(), space, vec![Hash32([7; 32])]))
            .unwrap();
        let packet = queue.state.lock().requests[&req].packet.clone();
        drop(queue);
        let queue = Queue::open(&path, reader.sign_pk()).unwrap();
        queue.enqueue(&mesh, req, author.sign_pk(), || panic!("must reuse the previously sealed return")).unwrap();
        assert_eq!(queue.state.lock().requests[&req].packet, packet);
        let id = mesh::bundle_id(&reader.sign_pk(), &author.sign_pk(), &packet);
        assert!(mesh.holds_bundle(&id));
        queue.acknowledge(id, reader.sign_pk(), Sig([0; 64]));
        queue.acknowledge(id, author.sign_pk(), Sig([0; 64]));
        assert_eq!(queue.state.lock().requests.len(), 1);
        // Expiry clears the durable record even when a device was shut down at expiry.
        let mut record = queue.state.lock().requests[&req].clone();
        record.until = 1;
        let write = queue.db.begin_write().unwrap();
        write
            .open_table(RETURNS)
            .unwrap()
            .insert(&req.0[..], postcard::to_allocvec(&record).unwrap().as_slice())
            .unwrap();
        write.commit().unwrap();
        drop(queue);
        let queue = Queue::open(&path, reader.sign_pk()).unwrap();
        assert!(queue.state.lock().requests.is_empty());
    }

    #[test]
    fn queue_open_skips_and_removes_unexpected_prefix_and_bad_key_entries() {
        let reader = Arc::new(DeviceKeys::generate());
        let author = DeviceKeys::generate();
        let space = Hash32([9; 32]);
        let valid_req = Hash32([1; 32]);
        let bad_req = Hash32([2; 32]);
        let folder = TempDir::new("mycel-return-bad");
        let path = folder.0.join("returns.redb");

        let mesh = Mesh::new(reader.clone(), "reader", Default::default());
        let queue = Queue::open(&path, reader.sign_pk()).unwrap();
        queue
            .enqueue(&mesh, valid_req, author.sign_pk(), || {
                seal(&reader, &author.public(), space, vec![Hash32([7; 32])])
            })
            .unwrap();
        let bad = Pending {
            to: author.sign_pk(),
            packet: b"UNKNOWN/PREFIX\0".to_vec(),
            until: now().saturating_add(RETENTION_MS),
        };
        let write = queue.db.begin_write().unwrap();
        {
            let mut table = write.open_table(RETURNS).unwrap();
            table.insert(&bad_req.0[..], postcard::to_allocvec(&bad).unwrap().as_slice()).unwrap();
            table.insert(&b"short-key"[..], b"junk".as_slice()).unwrap();
        }
        write.commit().unwrap();
        drop(queue);

        let reopened = Queue::open(&path, reader.sign_pk()).unwrap();
        assert_eq!(reopened.state.lock().requests.len(), 1);
        assert!(reopened.state.lock().requests.contains_key(&valid_req));
        assert!(!reopened.state.lock().requests.contains_key(&bad_req));
        let read = reopened.db.begin_read().unwrap();
        let table = read.open_table(RETURNS).unwrap();
        assert!(table.get(&bad_req.0[..]).unwrap().is_none());
        assert!(table.get(&b"short-key"[..]).unwrap().is_none());
    }

    #[test]
    fn acknowledge_preimage_retires_pending_dtn3_return_only_on_matching_commit() {
        let reader = Arc::new(DeviceKeys::generate());
        let author = DeviceKeys::generate();
        let space = Hash32([9; 32]);
        let req = Hash32([6; 32]);
        let folder = TempDir::new("mycel-return-preimage");
        let path = folder.0.join("returns.redb");

        let mesh = Mesh::new(reader.clone(), "reader", Default::default());
        let queue = Queue::open(&path, reader.sign_pk()).unwrap();
        queue
            .enqueue(&mesh, req, author.sign_pk(), || seal(&reader, &author.public(), space, vec![Hash32([7; 32])]))
            .unwrap();
        let packet = queue.state.lock().requests[&req].packet.clone();
        let commit = crate::sealed_bundle::receipt_commitment(&packet).expect("DTN/3 commitment");

        // Wrong commitment does nothing.
        queue.acknowledge_preimage(Hash32([0xff; 32]));
        assert_eq!(queue.state.lock().requests.len(), 1);

        // Matching commitment clears in-memory and durable state; remains cleared across reopen.
        queue.acknowledge_preimage(commit);
        assert!(queue.state.lock().requests.is_empty());
        drop(queue);
        let reopened = Queue::open(&path, reader.sign_pk()).unwrap();
        assert!(reopened.state.lock().requests.is_empty());
    }

    #[test]
    fn older_data_decoders_read_a_marked_bundle_and_older_senders_do_not_request_receipts() {
        let data = super::super::wire::DtnPayload { space: Hash32([3; 32]), data: Default::default() };
        let mut bytes = postcard::to_allocvec(&data).unwrap();
        assert!(postcard::take_from_bytes::<super::super::wire::DtnPayload>(&bytes).unwrap().1.is_empty());
        bytes.extend_from_slice(WANT);
        let older: super::super::wire::DtnPayload = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(older.space, data.space);
        assert_eq!(postcard::take_from_bytes::<super::super::wire::DtnPayload>(&bytes).unwrap().1, WANT);
    }
}
