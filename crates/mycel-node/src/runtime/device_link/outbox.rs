//! Text-only handoff to the device which owns a mirrored conversation.
//! The transport holds device_link_lock and checks full-history consent for
//! this exact peer and generation before each call. A valid grant does not
//! override revocation, a pending invitation, blocking or a membership change.
use super::history::HistoryConversation;
use super::*;
use mycel_sync::Replica;
use mycel_trust::Action;

const GRANT: &str = "mycel/v2/linked-text/grant";
const MAX_BATCH: usize = 8;
const LIMIT: usize = 256;

#[derive(Clone, Serialize, Deserialize)]
pub(in crate::runtime) struct PendingText {
    pub id: Hash32,
    pub space: Hash32,
    pub body: String,
    pub sent_at: u64,
    pub failed: bool,
    pub envelope: Option<Hash32>,
}

#[derive(Serialize, Deserialize)]
struct Queued {
    pending: PendingText,
    grant: Sig,
    contact: Option<SignPk>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct OutboxText {
    pub(super) id: Hash32,
    space: Hash32,
    body: String,
    grant: Sig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct OutboxAck {
    pub(super) id: Hash32,
    envelope: Option<Hash32>,
}

fn plain(body: &str) -> bool {
    if body.len() > 4096
        || body.trim().is_empty()
        || body.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    !lower.contains("mycel:")
        && !lower.split_whitespace().any(|word| {
            ["ml1-", "ml2-", "md1-", "mg1-", "mr1-", "mc1-", "mb1-"].iter().any(|prefix| word.starts_with(prefix))
        })
}

// Bind the exact membership history, even across remove/re-add of identical
// keys. Routine reader-key and epoch rotation do not invalidate queued text.
fn membership(r: &Replica) -> Hash32 {
    let graph = r.graph();
    let mut ids = Vec::new();
    for id in &graph.resolution().order {
        if graph.is_valid(id)
            && graph.get(id).is_some_and(|op| {
                matches!(
                    &op.op.action,
                    Action::Add { .. } | Action::SetRole { .. } | Action::Remove { .. } | Action::Leave { .. }
                )
            })
        {
            ids.extend_from_slice(&id.0);
        }
    }
    Hash32::digest("mycel/v2/linked-text/membership", &ids)
}

fn key(peer: SignPk, generation: Hash32) -> String {
    let link = Hash32::digest("mycel/v2/linked-text/queue", &[peer.0, generation.0].concat());
    format!("linked-text-v2/{link}")
}

impl Runtime {
    pub(super) fn linked_text_grant(&self, peer: SignPk, generation: Hash32, space: Hash32) -> Result<Option<Sig>> {
        if self.require_member(&space).is_err() || !self.admitted(&space) || self.posting_space(&space) != space {
            return Ok(None);
        }
        self.node
            .with_space(&space, |r| {
                let graph = membership(r);
                self.keys.sign(GRANT, &[&peer.0, &generation.0, &space.0, &graph.0])
            })
            .map(Some)
    }

    fn read_outbox(&self, peer: SignPk, generation: Hash32) -> Result<Vec<Queued>> {
        Ok(self.read_history(&key(peer, generation))?.unwrap_or_default())
    }

    fn queued_visible(&self, peer: SignPk, q: &Queued) -> bool {
        if !self.admitted(&q.pending.space) {
            return false;
        }
        let blocked = self.blocked.lock();
        !blocked.contains(&peer) && !q.contact.is_some_and(|c| blocked.contains(&c))
    }

    pub(in crate::runtime) fn queue_linked_text(
        &self,
        peer: SignPk,
        generation: Hash32,
        space: Hash32,
        body: String,
    ) -> Result<PendingText> {
        ensure!(plain(&body), "Send plain text up to 4096 bytes from a linked device");
        let row = self
            .linked_history(peer, generation)?
            .into_iter()
            .find(|row| row.space == space)
            .context("This conversation is no longer shared")?;
        let grant = row.grant.context("This device cannot send to this conversation")?;
        let mut queue = self.read_outbox(peer, generation)?;
        ensure!(queue.len() < LIMIT, "Linked device outbox is full");
        let pending =
            PendingText { id: Hash32(random()), space, body, sent_at: now_ms(), failed: false, envelope: None };
        queue.push(Queued { pending: pending.clone(), grant, contact: row.peer });
        self.store.kv_batch_durable(vec![self.seal_history(key(peer, generation), &queue)?])?;
        self.emit(crate::api::Event::ContactsChanged);
        let _ = self.linked_outgoing.send((peer, generation));
        Ok(pending)
    }

    pub(in crate::runtime) fn pending_linked_texts(
        &self,
        peer: SignPk,
        generation: Hash32,
    ) -> Result<Vec<PendingText>> {
        Ok(self
            .read_outbox(peer, generation)?
            .into_iter()
            .filter(|item| self.queued_visible(peer, item))
            .map(|item| item.pending)
            .collect())
    }

    pub(in crate::runtime) fn clear_linked_outbox(&self, peer: SignPk, generation: Hash32) -> Result<()> {
        self.store.kv_batch_durable(vec![(key(peer, generation), None)])
    }

    pub(super) fn outbox_batch(&self, peer: SignPk, generation: Hash32) -> Result<Vec<OutboxText>> {
        let mut queue = self.read_outbox(peer, generation)?;
        let mut changed = false;
        let mut batch = Vec::new();
        for item in &mut queue {
            if item.pending.failed || item.pending.envelope.is_some() {
                continue;
            }
            if !self.queued_visible(peer, item) {
                item.pending.failed = true;
                changed = true;
                continue;
            }
            batch.push(OutboxText {
                id: item.pending.id,
                space: item.pending.space,
                body: item.pending.body.clone(),
                grant: item.grant,
            });
            if batch.len() == MAX_BATCH {
                break;
            }
        }
        if changed {
            self.store.kv_batch_durable(vec![self.seal_history(key(peer, generation), &queue)?])?;
        }
        Ok(batch)
    }

    pub(super) fn receive_outbox(
        &self,
        peer: SignPk,
        generation: Hash32,
        batch: Vec<OutboxText>,
    ) -> Result<Vec<OutboxAck>> {
        ensure!(batch.len() <= MAX_BATCH && postcard::to_allocvec(&batch)?.len() <= 36 * 1024, "Invalid linked outbox");
        let mut acks = Vec::new();
        for item in batch {
            let id = item.id;
            let envelope = self.receive_text(peer, generation, item)?;
            acks.push(OutboxAck { id, envelope });
        }
        Ok(acks)
    }

    fn receive_text(&self, peer: SignPk, generation: Hash32, item: OutboxText) -> Result<Option<Hash32>> {
        if !plain(&item.body) || self.blocked.lock().contains(&peer) {
            return Ok(None);
        }
        let space = item.space;
        let slot = format!("linked-receipt-v2/{}/{generation}/{}", hex_id(&peer), item.id);
        let fingerprint =
            Hash32::digest("mycel/v2/linked-text/request", &postcard::to_allocvec(&(peer, generation, &item))?);
        let _serial = self.text_send_lock.lock();
        if let Some((recorded, id)) = self.store.kv_decode::<(Hash32, Hash32)>(&slot)? {
            return Ok((recorded == fingerprint).then_some(id));
        }
        if !self.admitted(&space) || self.require_member(&space).is_err() || self.posting_space(&space) != space {
            return Ok(None);
        }
        // A policy rejection is terminal. A storage failure leaves the queue
        // pending and can safely replay the already committed batch prefix.
        let mut denied = false;
        let result = self.commit_text_once(space, item.body, &slot, fingerprint, |r| {
            let graph = membership(r);
            let has_blocked_reader = {
                let blocked = self.blocked.lock();
                blocked.contains(&peer)
                    || r.graph().state().members.iter().any(|(pk, m)| m.role.can_read() && blocked.contains(pk))
            };
            denied = has_blocked_reader
                || !self.admitted(&space)
                || !r.my_role().is_some_and(Role::can_write)
                || self
                    .keys
                    .sign_pk()
                    .verify(GRANT, &[&peer.0, &generation.0, &space.0, &graph.0], &item.grant)
                    .is_err();
            ensure!(!denied, "Linked text grant expired");
            Ok(())
        });
        if denied { Ok(None) } else { result.map(Some) }
    }

    pub(super) fn ack_outbox(&self, peer: SignPk, generation: Hash32, acks: Vec<OutboxAck>) -> Result<()> {
        ensure!(acks.len() <= MAX_BATCH, "Too many linked acknowledgements");
        if acks.is_empty() {
            return Ok(());
        }
        let mut queue = self.read_outbox(peer, generation)?;
        let mut seen = BTreeSet::new();
        for ack in acks {
            ensure!(seen.insert(ack.id), "Duplicate linked acknowledgement");
            let item = queue.iter_mut().find(|q| q.pending.id == ack.id).context("Unknown linked acknowledgement")?;
            if let Some(old) = item.pending.envelope {
                ensure!(Some(old) == ack.envelope, "Changed linked acknowledgement");
            }
            item.pending.envelope = ack.envelope;
            item.pending.failed = ack.envelope.is_none();
        }
        self.store.kv_batch_durable(vec![self.seal_history(key(peer, generation), &queue)?])?;
        self.emit(crate::api::Event::ContactsChanged);
        Ok(())
    }

    pub(super) fn reconcile_linked_outbox(
        &self,
        peer: SignPk,
        generation: Hash32,
        visible: &[HistoryConversation],
        writes: &mut Vec<(String, Option<Vec<u8>>)>,
    ) -> Result<()> {
        let mut queue = self.read_outbox(peer, generation)?;
        if queue.is_empty() {
            return Ok(());
        }
        let before = queue.len();
        // A single ordered pull drains all outstanding sends and durably
        // records their replies before asking the same source for history.
        // Its next complete snapshot replaces even an acknowledged message
        // hidden or deleted before it had a chance to reach this mirror.
        let spaces: BTreeSet<_> = visible.iter().map(|row| row.space).collect();
        queue.retain(|item| item.pending.envelope.is_none() && spaces.contains(&item.pending.space));
        if queue.len() != before {
            writes.push(self.seal_history(key(peer, generation), &queue)?);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::NetworkMode;

    fn sync(a: &Runtime, b: &Runtime, generation: Hash32) {
        let owner = a.keys.sign_pk();
        let page =
            a.export_history(b.keys.sign_pk(), generation, b.history_cursor(owner, generation).unwrap()).unwrap();
        assert!(!page.more);
        b.import_history(owner, generation, page).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn durable_queue_and_receipt_survive_restarts_without_double_posting() {
        let dir = tempfile::tempdir().unwrap();
        let open = |name: &str| Runtime::open(dir.path().join(name), NetworkMode::Local, None);
        let (a, b) = (open("owner").await.unwrap(), open("linked").await.unwrap());
        let (owner, linked, generation) = (a.keys.sign_pk(), b.keys.sign_pk(), Hash32(random()));
        let notes = a.self_chat().unwrap().id;
        let space = parse_space(&notes).unwrap();
        sync(&a, &b, generation);
        let text = "Keep this note on both devices";
        let mut wake = b.linked_outgoing.subscribe();
        let pending = b.queue_linked_text(owner, generation, space, text.into()).unwrap();
        assert_eq!(wake.try_recv().unwrap(), (owner, generation));
        let bytes = b.store.kv_get(&key(owner, generation)).unwrap().unwrap();
        assert!(!bytes.windows(text.len()).any(|slice| slice == text.as_bytes()));
        assert!(b.outbox_batch(owner, Hash32(random())).unwrap().is_empty());
        b.shutdown().await.unwrap();
        drop(b);
        let b = open("linked").await.unwrap();
        let batch = b.outbox_batch(owner, generation).unwrap();
        assert_eq!(batch[0].id, pending.id);
        let ack = a.receive_outbox(linked, generation, batch.clone()).unwrap();
        let expected = ack[0].envelope.unwrap();
        // The original acknowledgement is lost after committing the envelope.
        a.shutdown().await.unwrap();
        drop(a);
        let a = open("owner").await.unwrap();
        let duplicate = a.receive_outbox(linked, generation, batch.clone()).unwrap();
        assert_eq!(duplicate[0].envelope, Some(expected));
        let mut changed = batch;
        changed[0].body = "Different text".into();
        assert!(a.receive_outbox(linked, generation, changed).unwrap()[0].envelope.is_none());
        assert_eq!(a.messages(notes, None, None).unwrap().len(), 1);
        b.ack_outbox(owner, generation, duplicate).unwrap();
        assert!(b.outbox_batch(owner, generation).unwrap().is_empty());
        assert_eq!(b.pending_linked_texts(owner, generation).unwrap()[0].envelope, Some(expected));
        sync(&a, &b, generation);
        assert!(b.pending_linked_texts(owner, generation).unwrap().is_empty());
        let mirror = b.linked_history(owner, generation).unwrap();
        assert_eq!(mirror[0].messages.len(), 1);
        assert_eq!(mirror[0].messages[0].id, expected);
        b.queue_linked_text(owner, generation, space, "Retract this one".into()).unwrap();
        let batch = b.outbox_batch(owner, generation).unwrap();
        let ack = a.receive_outbox(linked, generation, batch).unwrap();
        let remove = ack[0].envelope.unwrap();
        b.ack_outbox(owner, generation, ack).unwrap();
        a.delete_message(space.to_string(), remove.to_string()).unwrap();
        sync(&a, &b, generation);
        assert!(b.pending_linked_texts(owner, generation).unwrap().is_empty());
        assert_eq!(b.linked_history(owner, generation).unwrap()[0].messages.len(), 1);
        a.shutdown().await.unwrap();
        b.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn grant_cannot_be_transferred_retargeted_or_used_after_block_or_membership_change() {
        let dir = tempfile::tempdir().unwrap();
        let open = |name: &str| Runtime::open(dir.path().join(name), NetworkMode::Local, None);
        let (a, b, c) = (open("owner").await.unwrap(), open("linked").await.unwrap(), open("contact").await.unwrap());
        let (owner, linked, generation) = (a.keys.sign_pk(), b.keys.sign_pk(), Hash32(random()));
        let contact = a.add_contact(c.profile().contact_code_full).unwrap();
        let conversation = a.create_conversation(None, vec![contact.id]).unwrap().id;
        let space = parse_space(&conversation).unwrap();
        let notes = parse_space(&a.self_chat().unwrap().id).unwrap();
        sync(&a, &b, generation);
        for bad in ["", "   ", "mycel:secret", "MD1-secret", "MG1-secret", "control\0", &"z".repeat(4097)] {
            assert!(b.queue_linked_text(owner, generation, space, bad.into()).is_err());
        }
        b.queue_linked_text(owner, generation, space, "Deliberate text".into()).unwrap();
        let batch = b.outbox_batch(owner, generation).unwrap();
        let denied = |device, grant, items| a.receive_outbox(device, grant, items).unwrap()[0].envelope.is_none();
        assert!(denied(c.keys.sign_pk(), generation, batch.clone()));
        assert!(denied(linked, Hash32(random()), batch.clone()));
        let mut tampered = batch.clone();
        tampered[0].space = notes;
        assert!(denied(linked, generation, tampered));
        a.requests.lock().insert(space, c.keys.sign_pk());
        assert!(denied(linked, generation, batch.clone()));
        a.requests.lock().remove(&space);
        a.blocked.lock().insert(c.keys.sign_pk());
        assert!(denied(linked, generation, batch.clone()));
        a.blocked.lock().remove(&c.keys.sign_pk());
        a.node.with_space(&space, |r| r.add_member(b.keys.public(), Role::Writer)).unwrap().unwrap();
        let ack = a.receive_outbox(linked, generation, batch).unwrap();
        assert!(ack[0].envelope.is_none());
        b.ack_outbox(owner, generation, ack).unwrap();
        assert!(b.pending_linked_texts(owner, generation).unwrap()[0].failed);
        assert!(b.outbox_batch(owner, generation).unwrap().is_empty());
        b.clear_linked_outbox(owner, generation).unwrap();
        assert!(b.pending_linked_texts(owner, generation).unwrap().is_empty());
        assert!(a.messages(conversation, None, None).unwrap().is_empty());
        for rt in [a, b, c] {
            rt.shutdown().await.unwrap();
        }
    }
}
