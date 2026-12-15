//! Optional v2 mirror of the visible text on an explicitly paired device.
//! These records are attributed to the paired device. They are not third-party
//! signatures, contact credentials, membership grants or evidence of delivery.
//! Never insert them into a replica or use them to authenticate a sender.
use super::*;
use crate::runtime::sanitize_file_name;
use mycel_kit_chat::{MAX_BODY, messages_feed};
use std::sync::LazyLock;

const PURPOSE: &str = "mycel/v2/history";
const CURSOR: &str = "mycel/v2/history/cursor";
const PAGE_LIMIT: usize = 512 * 1024;
const MAX_PAGES: u16 = 128;
const MAX_ROWS: usize = 1024;
const MAX_SPACES: usize = 4096;
// Feed revision numbers are local to a process, not a persistent wire clock.
static BOOT: LazyLock<[u8; 32]> = LazyLock::new(random);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(in crate::runtime) struct HistoryConversation {
    pub space: Hash32,
    pub peer: Option<SignPk>,
    pub self_chat: bool,
    pub grant: Option<Sig>,
    pub title: String,
    pub messages: Vec<HistoryMessage>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(in crate::runtime) struct HistoryMessage {
    pub id: Hash32,
    pub author: SignPk,
    pub author_name: String,
    pub sent_at: u64,
    pub body: String,
    pub reply_to: Option<Hash32>,
    pub edited: bool,
    // Labels only. Do not copy blob credentials, paths, keys or contact cards.
    pub attachments: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct HistoryCursor {
    scope: Hash32,
    revision: Hash32,
    round: u64,
    pages: u16,
    next: Option<(Hash32, u32)>,
    prefix: Hash32,
    proof: Sig,
}

impl HistoryCursor {
    fn signed_bytes(&self) -> Result<Vec<u8>> {
        Ok(postcard::to_allocvec(&(self.scope, self.revision, self.round, self.pages, self.next, self.prefix))?)
    }

    fn verify(&self, source: SignPk) -> Result<()> {
        Ok(source.verify(CURSOR, &[&self.signed_bytes()?], &self.proof)?)
    }
}

fn extend(prefix: Hash32, rows: &[HistoryConversation]) -> Result<Hash32> {
    Ok(Hash32::digest("mycel/v2/history/prefix", &postcard::to_allocvec(&(prefix, rows))?))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct HistoryPage {
    pub(super) more: bool,
    before: Option<HistoryCursor>,
    cursor: HistoryCursor,
    rows: Vec<HistoryConversation>,
}

// The only hint retained by a live pull is a digest and two lengths. Bind it
// to the direction, specific approval and page position. Work from the active
// bank only: an interrupted or withdrawn snapshot is never a reuse source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct PageHint {
    index: u16,
    rows: u16,
    tail: u16,
    digest: Hash32,
}

impl PageHint {
    fn new(scope: Hash32, index: u16, rows: &[HistoryConversation]) -> Result<Self> {
        let tail = rows.last().context("Empty history page")?.messages.len();
        let digest = Hash32::digest("mycel/v2/history/reuse", &postcard::to_allocvec(&(scope, index, rows))?);
        Ok(Self { index, rows: rows.len().try_into()?, tail: tail.try_into()?, digest })
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct HistoryPacket {
    page: HistoryPage,
    // Some(empty) means the page or its complete initial rows match.
    // A non-empty tail extends the last matching conversation.
    reused: Option<Vec<HistoryMessage>>,
}

impl HistoryPacket {
    pub(super) fn more(&self) -> bool {
        self.page.more
    }

    pub(super) fn encode(mut page: HistoryPage, hint: Option<PageHint>) -> Result<Self> {
        // Always compare against a freshly authorized, visibility-filtered
        // page. Never accept a proposed cursor, row or offset from the cache.
        if let Some(h) = hint
            && h.index.checked_add(1) == Some(page.cursor.pages)
            && h.rows > 0
            && let Some(last) = page.rows.get_mut(usize::from(h.rows) - 1)
            && usize::from(h.tail) <= last.messages.len()
        {
            let appended = last.messages.split_off(usize::from(h.tail));
            let count = usize::from(h.rows);
            if PageHint::new(page.cursor.scope, h.index, &page.rows[..count])? == h {
                page.rows = page.rows.split_off(count);
                return Ok(Self { page, reused: Some(appended) });
            }
            page.rows[count - 1].messages.extend(appended);
        }
        Ok(Self { page, reused: None })
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Journal {
    cursor: Option<HistoryCursor>,
    // Both banks are encrypted. Readers see only complete snapshots. Swapping
    // banks and dropping the old pages is one durable transaction.
    bank: bool,
    active: u16,
    staged: u16,
}

fn scope(source: SignPk, recipient: SignPk, generation: Hash32) -> Hash32 {
    Hash32::digest(PURPOSE, &[source.0, recipient.0, generation.0].concat())
}

fn page_slot(slot: &str, bank: bool, index: u16) -> String {
    format!("{slot}/{bank}/{index}")
}

fn bounded(s: &str, limit: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(limit).collect()
}

impl Runtime {
    // Only the authenticated transport calls export. It checks full-history
    // consent and the exact link generation before and after this read.
    fn history_revision(&self) -> Result<(Hash32, Vec<Hash32>)> {
        let mut spaces = self.node.space_ids();
        spaces.sort_unstable();
        let mut facts = Vec::new();
        for space in spaces {
            if !self.admitted(&space) || self.blocked_direct(&space) {
                continue;
            }
            let (role, graph, revision) =
                self.node.with_space(&space, |r| (r.my_role(), r.graph().len(), r.feed_revision(&messages_feed())))?;
            if role.is_some_and(Role::can_read) {
                ensure!(facts.len() < MAX_SPACES, "Too many chats for device history");
                facts.push((space, graph, revision));
            }
        }
        let blocked = self.blocked.lock().clone();
        let hidden = self.hidden_messages.lock();
        let marker = postcard::to_allocvec(&(*BOOT, &facts, blocked, &*hidden))?;
        Ok((Hash32::digest(PURPOSE, &marker), facts.into_iter().map(|(s, _, _)| s).collect()))
    }

    pub(super) fn export_history(
        &self,
        peer: SignPk,
        generation: Hash32,
        after: Option<HistoryCursor>,
    ) -> Result<HistoryPage> {
        let me = self.keys.sign_pk();
        let scope = scope(me, peer, generation);
        ensure!(me != peer && after.as_ref().is_none_or(|c| c.scope == scope), "Wrong history link");
        if let Some(c) = &after {
            c.verify(me)?;
        }
        let (revision, spaces) = self.history_revision()?;
        let round = after.as_ref().map_or(0, |c| c.round).checked_add(1).context("Invalid history version")?;
        let mut cursor = HistoryCursor {
            scope,
            revision,
            round,
            pages: 0,
            next: None,
            prefix: Hash32([0; 32]),
            proof: Sig([0; 64]),
        };
        if let Some(c) = &after {
            if c.revision == revision {
                if c.next.is_none() {
                    return Ok(HistoryPage { more: false, cursor: c.clone(), rows: vec![], before: after });
                }
                cursor = c.clone();
            } else if c.next.is_some() {
                // An append need not restart a large backfill. Replay the
                // already sent prefix locally only on concurrent change. If
                // any prior row, visibility or grant changed, start over.
                let mut trial = cursor.clone();
                for _ in 0..c.pages {
                    self.history_window(peer, generation, &spaces, &mut trial)?;
                    if trial.next.is_none() {
                        break;
                    }
                }
                if trial.next == c.next && trial.prefix == c.prefix {
                    trial.round = c.round;
                    cursor = trial;
                }
            }
        }
        let rows = self.history_window(peer, generation, &spaces, &mut cursor)?;
        // Never seal content from a mixed visibility or membership revision.
        ensure!(self.history_revision()?.0 == revision, "History changed during export");
        cursor.proof = self.keys.sign(CURSOR, &[&cursor.signed_bytes()?]);
        let page = HistoryPage { more: cursor.next.is_some(), before: after, cursor, rows };
        ensure!(postcard::to_allocvec(&page)?.len() <= PAGE_LIMIT, "History page too large");
        Ok(page)
    }

    fn history_window(
        &self,
        peer: SignPk,
        generation: Hash32,
        spaces: &[Hash32],
        cursor: &mut HistoryCursor,
    ) -> Result<Vec<HistoryConversation>> {
        ensure!(cursor.pages < MAX_PAGES, "Linked history storage limit reached");
        cursor.pages += 1;
        let start = cursor.next.take();
        let blocked = self.blocked.lock().clone();
        let mut rows = Vec::new();
        let mut bytes = 2048; // two cursors, list lengths and metadata
        let mut records = 0;
        // Only native replicas are sources. A mirror received from a linked
        // device cannot be exported again or form a replication loop.
        for &space in spaces {
            if start.is_some_and(|(s, _)| space < s) {
                continue;
            }
            let offset = start.filter(|(s, _)| *s == space).map_or(0, |(_, n)| n as usize);
            let view = self.view(&space)?;
            let direct = self.direct_of(&space).map(|d| d.peer);
            let self_chat = self.is_self_chat(&space);
            let title = if self_chat {
                "Message yourself".into()
            } else if let Some(pk) = direct {
                bounded(&self.name_of(&pk), 64)
            } else {
                bounded(view.title.as_deref().unwrap_or("Group"), 128)
            };
            let grant = self.linked_text_grant(peer, generation, space)?;
            let mut row = HistoryConversation { space, peer: direct, self_chat, grant, title, messages: Vec::new() };
            let header = postcard::to_allocvec(&row)?.len() + 8;
            if records >= MAX_ROWS || bytes + header + MAX_BODY + 8192 > PAGE_LIMIT {
                cursor.next = Some((space, u32::try_from(offset)?));
                break;
            }
            bytes += header;
            records += 1;
            for (idx, m) in view.messages.iter().enumerate().skip(offset) {
                if m.deleted || blocked.contains(&m.author) || self.hidden_messages.lock().contains(&(space, m.id)) {
                    continue;
                }
                let item = HistoryMessage {
                    id: m.id,
                    author: m.author,
                    author_name: bounded(&self.name_of(&m.author), 64),
                    sent_at: m.ts_ms,
                    body: m.body.clone(),
                    reply_to: m.reply_to,
                    edited: m.edited,
                    attachments: m
                        .attachments
                        .iter()
                        .map(|a| sanitize_file_name(&a.name).trim_end_matches([' ', '.']).to_owned())
                        .collect(),
                };
                bytes += postcard::to_allocvec(&item)?.len();
                if records >= MAX_ROWS || bytes > PAGE_LIMIT {
                    cursor.next = Some((space, u32::try_from(idx)?));
                    break;
                }
                row.messages.push(item);
                records += 1;
            }
            rows.push(row);
            if cursor.next.is_some() {
                break;
            }
        }
        cursor.prefix = extend(cursor.prefix, &rows)?;
        Ok(rows)
    }

    pub(super) fn read_history<T: serde::de::DeserializeOwned>(&self, slot: &str) -> Result<Option<T>> {
        let Some(sealed) = self.store.kv_get(slot)? else { return Ok(None) };
        let bytes = self.keys.open_stored(PURPOSE, slot.as_bytes(), &sealed)?;
        let (value, rest) = postcard::take_from_bytes(&bytes)?;
        ensure!(rest.is_empty(), "Trailing bytes in device history");
        Ok(Some(value))
    }

    pub(super) fn seal_history<T: Serialize>(&self, slot: String, value: &T) -> Result<(String, Option<Vec<u8>>)> {
        let bytes = postcard::to_allocvec(value)?;
        let sealed = self.keys.seal_stored(PURPOSE, slot.as_bytes(), &bytes)?;
        Ok((slot, Some(sealed)))
    }

    fn history_journal(&self, peer: SignPk, generation: Hash32) -> Result<(String, Journal)> {
        let slot = format!("history-v2/{}", scope(peer, self.keys.sign_pk(), generation));
        let state = self.read_history(&slot)?.unwrap_or_default();
        Ok((slot, state))
    }

    // Callers hold device_link_lock when reading or modifying the journal.
    pub(super) fn history_cursor(&self, peer: SignPk, generation: Hash32) -> Result<Option<HistoryCursor>> {
        Ok(self.history_journal(peer, generation)?.1.cursor)
    }

    pub(in crate::runtime) fn clear_linked_history(&self, peer: SignPk, generation: Hash32) -> Result<()> {
        let (slot, state) = self.history_journal(peer, generation)?;
        let mut writes = Vec::new();
        for (bank, count) in [(state.bank, state.active), (!state.bank, state.staged)] {
            writes.extend((0..count).map(|i| (page_slot(&slot, bank, i), None)));
        }
        self.linked_cache.lock().discard(generation);
        writes.push((format!("{slot}/unread"), None));
        writes.push((slot, None));
        self.store.kv_batch_durable(writes)
    }

    // A missing active page is a cold cache. A full page can still replace it.
    fn active_page(&self, peer: SignPk, generation: Hash32) -> Result<Option<(u16, Vec<HistoryConversation>)>> {
        let (slot, state) = self.history_journal(peer, generation)?;
        let index = state.staged;
        if index >= state.active {
            return Ok(None);
        }
        Ok(self.read_history(&page_slot(&slot, state.bank, index))?.map(|rows| (index, rows)))
    }

    pub(super) fn history_hint(&self, peer: SignPk, generation: Hash32) -> Result<Option<PageHint>> {
        let Some((index, rows)) = self.active_page(peer, generation)? else { return Ok(None) };
        if rows.is_empty() {
            return Ok(None);
        }
        PageHint::new(scope(peer, self.keys.sign_pk(), generation), index, &rows).map(Some)
    }

    pub(super) fn import_packet(
        &self,
        peer: SignPk,
        generation: Hash32,
        hint: Option<PageHint>,
        packet: HistoryPacket,
    ) -> Result<()> {
        let HistoryPacket { mut page, reused } = packet;
        if let Some(appended) = reused {
            let hint = hint.context("Unsolicited history reuse")?;
            let (index, mut rows) = self.active_page(peer, generation)?.context("History page unavailable")?;
            ensure!(
                index.checked_add(1) == Some(page.cursor.pages)
                    && PageHint::new(scope(peer, self.keys.sign_pk(), generation), index, &rows)? == hint,
                "History cache changed"
            );
            rows.last_mut().context("Empty history page")?.messages.extend(appended);
            rows.extend(page.rows);
            page.rows = rows;
        }
        // The signed cursor covers the reconstructed rows, not the abbreviated
        // transmission. Apply normal ordering, size, anti-replay and bank checks.
        self.import_history(peer, generation, page)
    }

    pub(super) fn import_history(&self, peer: SignPk, generation: Hash32, page: HistoryPage) -> Result<()> {
        let (slot, mut state) = self.history_journal(peer, generation)?;
        let cursor = &page.cursor;
        ensure!(
            peer != self.keys.sign_pk() && cursor.scope == scope(peer, self.keys.sign_pk(), generation),
            "Wrong history link"
        );
        cursor.verify(peer)?;
        if state.cursor.as_ref() == Some(cursor) {
            return Ok(()); // idle poll or lost acknowledgement
        }
        ensure!(state.cursor == page.before, "Stale history page");
        ensure!(
            cursor.pages <= MAX_PAGES
                && cursor.pages > 0
                && page.more == cursor.next.is_some()
                && (!page.more || cursor.pages < MAX_PAGES && !page.rows.is_empty())
                && postcard::to_allocvec(&page)?.len() <= PAGE_LIMIT,
            "Invalid history page"
        );
        validate(peer, &page.rows)?;
        let mut writes = Vec::new();
        let previous = state.cursor.as_ref();
        let prefix = previous.filter(|_| cursor.pages != 1).map_or(Hash32([0; 32]), |c| c.prefix);
        ensure!(cursor.prefix == extend(prefix, &page.rows)?, "Invalid linked history prefix");
        if cursor.pages == 1 {
            ensure!(previous.map_or(0, |c| c.round).checked_add(1) == Some(cursor.round), "Old history version");
            // An edit, hide or deletion superseded a partially downloaded snapshot.
            writes.extend((1..state.staged).map(|i| (page_slot(&slot, !state.bank, i), None)));
            state.staged = 0;
        } else {
            ensure!(
                previous.is_some_and(|c| c.next.is_some() && c.round == cursor.round)
                    && cursor.pages == state.staged + 1,
                "Discontinuous history"
            );
        }
        if !page.more {
            let visible = self.history_rows(&slot, !state.bank, state.staged, page.rows.clone())?;
            self.reconcile_linked_outbox(peer, generation, &visible, &mut writes)?;
            // Existing history is a backfill. Count only genuinely new incoming
            // messages after that. Edits and reconnects retain local read state.
            let mut unread = self.linked_unread(peer, generation)?;
            if state.active > 0 {
                let previous = self.history_snapshot(peer, generation)?;
                let old: BTreeSet<_> =
                    previous.iter().flat_map(|c| c.messages.iter().map(move |m| (c.space, m.id))).collect();
                let mut next = BTreeSet::new();
                for c in &visible {
                    for m in &c.messages {
                        let key = (c.space, m.id);
                        if !c.self_chat
                            && m.author != peer
                            && m.author != self.keys.sign_pk()
                            && (unread.contains(&key) || !old.contains(&key))
                        {
                            next.insert(key);
                        }
                    }
                }
                unread = next;
            }
            writes.push(self.seal_history(format!("{slot}/unread"), &unread)?);
        }
        writes.push(self.seal_history(page_slot(&slot, !state.bank, state.staged), &page.rows)?);
        state.cursor = Some(page.cursor);
        state.staged += 1;
        if !page.more {
            writes.extend((0..state.active).map(|i| (page_slot(&slot, state.bank, i), None)));
            state.bank = !state.bank;
            state.active = state.staged;
            state.staged = 0;
        }
        writes.push(self.seal_history(slot, &state)?);
        self.store.kv_batch_durable(writes)?;
        if !page.more {
            self.linked_cache.lock().discard(generation);
            self.emit(crate::api::Event::ContactsChanged);
        }
        Ok(())
    }

    // Assemble only by original (space, envelope) identifiers. A conflicting
    // duplicate must never replace a previously accepted complete snapshot.
    fn history_rows(
        &self,
        slot: &str,
        bank: bool,
        pages: u16,
        tail: Vec<HistoryConversation>,
    ) -> Result<Vec<HistoryConversation>> {
        let mut seen = BTreeSet::new();
        let mut chats = BTreeMap::<Hash32, HistoryConversation>::new();
        let mut append = |rows: Vec<HistoryConversation>| -> Result<()> {
            for mut row in rows {
                ensure!(
                    row.messages.iter().all(|m| seen.insert((row.space, m.id))),
                    "Duplicate message in linked history"
                );
                if let Some(chat) = chats.get_mut(&row.space) {
                    ensure!(
                        chat.self_chat == row.self_chat && chat.peer == row.peer && chat.grant == row.grant,
                        "Conflicting linked conversation"
                    );
                    chat.messages.append(&mut row.messages);
                } else {
                    ensure!(chats.len() < MAX_SPACES, "Too many linked conversations");
                    chats.insert(row.space, row);
                }
            }
            Ok(())
        };
        for index in 0..pages {
            let rows = self.read_history(&page_slot(slot, bank, index))?.context("Missing linked history page")?;
            append(rows)?;
        }
        append(tail)?;
        Ok(chats.into_values().collect())
    }

    pub(in crate::runtime) fn linked_unread(
        &self,
        peer: SignPk,
        generation: Hash32,
    ) -> Result<BTreeSet<(Hash32, Hash32)>> {
        let slot = format!("history-v2/{}/unread", scope(peer, self.keys.sign_pk(), generation));
        Ok(self.read_history(&slot)?.unwrap_or_default())
    }

    pub(in crate::runtime) fn read_linked_spaces(
        &self,
        peer: SignPk,
        generation: Hash32,
        spaces: &BTreeSet<Hash32>,
    ) -> Result<()> {
        let mut unread = self.linked_unread(peer, generation)?;
        let old = unread.len();
        unread.retain(|(s, _)| !spaces.contains(s));
        if unread.len() != old {
            let slot = format!("history-v2/{}/unread", scope(peer, self.keys.sign_pk(), generation));
            self.store.kv_batch_durable(vec![self.seal_history(slot, &unread)?])?;
        }
        Ok(())
    }

    // Cache complete, verified snapshots only. Visibility, blocks and current
    // authorization are checked independently on every access.
    pub(in crate::runtime) fn history_snapshot(
        &self,
        peer: SignPk,
        generation: Hash32,
    ) -> Result<std::sync::Arc<Vec<HistoryConversation>>> {
        let mut cache = self.linked_cache.lock();
        if let Some(rows) = cache.rows.get(&generation) {
            return Ok(rows.clone());
        }
        let (slot, state) = self.history_journal(peer, generation)?;
        let rows = std::sync::Arc::new(self.history_rows(&slot, state.bank, state.active, vec![])?);
        if cache.rows.len() >= 2 {
            cache.rows.clear();
        }
        cache.rows.insert(generation, rows.clone());
        Ok(rows)
    }

    pub(in crate::runtime) fn linked_history(
        &self,
        peer: SignPk,
        generation: Hash32,
    ) -> Result<Vec<HistoryConversation>> {
        let mut chats = self.history_snapshot(peer, generation)?.as_ref().clone();
        let blocked = self.blocked.lock().clone();
        if blocked.contains(&peer) {
            return Ok(vec![]);
        }
        chats.retain(|c| self.admitted(&c.space) && !c.peer.is_some_and(|pk| blocked.contains(&pk)));
        let hidden = self.hidden_messages.lock();
        for c in &mut chats {
            c.messages.retain(|m| !blocked.contains(&m.author) && !hidden.contains(&(c.space, m.id)));
        }
        Ok(chats)
    }
}

fn validate(source: SignPk, rows: &[HistoryConversation]) -> Result<()> {
    let mut left = MAX_ROWS;
    for chat in rows {
        left = left.checked_sub(1 + chat.messages.len()).context("Too many history items")?;
        ensure!(
            chat.title == bounded(&chat.title, 128)
                && chat.peer != Some(source)
                && !(chat.self_chat && chat.peer.is_some()),
            "Invalid linked conversation"
        );
        for m in &chat.messages {
            ensure!(
                (m.author == source || !chat.self_chat && chat.peer.is_none_or(|p| p == m.author))
                    && m.author_name == bounded(&m.author_name, 64)
                    && m.body.len() <= MAX_BODY
                    && m.attachments.len() <= 10
                    && m.attachments.iter().all(|a| a.len() <= 480 && sanitize_file_name(a) == *a),
                "Invalid linked message"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::NetworkMode;

    fn pull(from: &Runtime, to: &Runtime, grant: Hash32) -> HistoryPage {
        let peer = from.keys.sign_pk();
        let page = from.export_history(to.keys.sign_pk(), grant, to.history_cursor(peer, grant).unwrap()).unwrap();
        assert!(postcard::to_allocvec(&page).unwrap().len() <= PAGE_LIMIT);
        assert!(postcard::to_allocvec(&page.cursor).unwrap().len() <= 1024);
        to.import_history(peer, grant, page.clone()).unwrap();
        page
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn history_is_sealed_scoped_editable_and_never_reexported() {
        let home = tempfile::tempdir().unwrap();
        let open = |path: &str| Runtime::open(home.path().join(path), NetworkMode::Local, None);
        let (a, b) = (open("a").await.unwrap(), open("b").await.unwrap());
        let (source, target, grant) = (a.keys.sign_pk(), b.keys.sign_pk(), Hash32(random()));
        let notes = a.self_chat().unwrap().id;
        let msg = a.send_message(notes.clone(), "Original private text".into(), None, vec![]).await.unwrap();
        let first = pull(&a, &b, grant);
        b.import_history(source, grant, first.clone()).unwrap();
        assert!(b.import_history(source, Hash32(random()), first.clone()).is_err());
        assert!(a.export_history(target, Hash32(random()), Some(first.cursor.clone())).is_err());
        let (slot, journal) = b.history_journal(source, grant).unwrap();
        let slot = page_slot(&slot, journal.bank, 0);
        let bytes = b.store.kv_get(&slot).unwrap().unwrap();
        assert!(!bytes.windows(msg.body.len()).any(|b| b == msg.body.as_bytes()));
        assert!(a.keys.open_stored(PURPOSE, slot.as_bytes(), &bytes).is_err());
        assert!(b.keys.open_stored(PURPOSE, b"other-slot", &bytes).is_err());
        let read = || b.linked_history(source, grant).unwrap();
        assert!(read()[0].self_chat);
        assert_eq!(read()[0].messages[0].id.to_string(), msg.id);
        assert!(b.export_history(source, grant, None).unwrap().rows.is_empty());
        assert!(pull(&a, &b, grant).rows.is_empty());
        a.edit_message(notes.clone(), msg.id.clone(), "Correction".into()).unwrap();
        pull(&a, &b, grant);
        assert!(b.import_history(source, grant, first).is_err());
        assert_eq!(read()[0].messages[0].body, "Correction");
        assert!(read()[0].messages[0].edited);
        a.delete_message_local(notes.clone(), msg.id.clone()).unwrap();
        pull(&a, &b, grant);
        assert!(read()[0].messages.is_empty());
        a.restore_message_local(notes.clone(), msg.id.clone()).unwrap();
        pull(&a, &b, grant);
        assert_eq!(read()[0].messages.len(), 1);
        a.delete_message(notes, msg.id).unwrap();
        pull(&a, &b, grant);
        assert!(read()[0].messages.is_empty());
        b.clear_linked_history(source, grant).unwrap();
        assert!(read().is_empty());
        assert!(b.history_cursor(source, grant).unwrap().is_none());
        a.shutdown().await.unwrap();
        b.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn backfill_resumes_after_restart_and_does_not_publish_partial_or_stale_content() {
        let home = tempfile::tempdir().unwrap();
        let open = |path: &str| Runtime::open(home.path().join(path), NetworkMode::Local, None);
        let (a, b) = (open("a").await.unwrap(), open("b").await.unwrap());
        let (peer, grant) = (a.keys.sign_pk(), Hash32(random()));
        let notes = a.self_chat().unwrap().id;
        let id = a.send_message(notes.clone(), "Before".into(), None, vec![]).await.unwrap().id;
        pull(&a, &b, grant);
        for _ in 0..33 {
            a.send_message(notes.clone(), "x".repeat(MAX_BODY), None, vec![]).await.unwrap();
        }
        let first = pull(&a, &b, grant);
        assert!(first.more);
        b.shutdown().await.unwrap();
        drop(b);
        let b = open("b").await.unwrap();
        assert_eq!(b.history_cursor(peer, grant).unwrap(), Some(first.cursor));
        assert_eq!(b.linked_history(peer, grant).unwrap()[0].messages.len(), 1);
        a.delete_message(notes.clone(), id.clone()).unwrap();
        assert!(pull(&a, &b, grant).more);
        a.send_message(notes, "Arrived during backfill".into(), None, vec![]).await.unwrap();
        assert!(!pull(&a, &b, grant).more);
        let chats = b.linked_history(peer, grant).unwrap();
        assert_eq!(chats[0].messages.len(), 34);
        assert_eq!(chats[0].messages.last().unwrap().body, "Arrived during backfill");
        assert!(!chats[0].messages.iter().any(|m| m.id.to_string() == id));
        a.shutdown().await.unwrap();
        b.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn history_filters_requests_blocks_and_invalid_attribution() {
        let home = tempfile::tempdir().unwrap();
        let open = |path: &str| Runtime::open(home.path().join(path), NetworkMode::Local, None);
        let (a, b, contact) = (open("a").await.unwrap(), open("b").await.unwrap(), open("contact").await.unwrap());
        let (peer, grant) = (a.keys.sign_pk(), Hash32(random()));
        let friend = contact.keys.sign_pk();
        a.add_contact(contact.profile().contact_code_full).unwrap();
        let chat = a.create_conversation(None, vec![contact.profile().id]).unwrap();
        let space = parse_space(&chat.id).unwrap();
        a.send_message(chat.id, "Visible only after acceptance".into(), None, vec![]).await.unwrap();
        a.requests.lock().insert(space, friend);
        assert!(a.export_history(b.keys.sign_pk(), grant, None).unwrap().rows.is_empty());
        a.requests.lock().remove(&space);
        let mut page = a.export_history(b.keys.sign_pk(), grant, None).unwrap();
        assert_eq!(page.rows[0].peer, Some(friend));
        let mut fake = page.cursor.clone();
        fake.pages = 127;
        assert!(a.export_history(b.keys.sign_pk(), grant, Some(fake)).is_err());
        let mut changed = page.clone();
        changed.rows[0].messages[0].body = "Modified".into();
        assert!(b.import_history(peer, grant, changed).is_err());
        page.rows[0].messages[0].author = b.keys.sign_pk();
        assert!(validate(peer, &page.rows).is_err());
        assert!(b.import_history(peer, grant, page).is_err());
        assert!(b.history_cursor(peer, grant).unwrap().is_none());
        pull(&a, &b, grant);
        b.blocked.lock().insert(friend);
        assert!(b.linked_history(peer, grant).unwrap().is_empty());
        b.blocked.lock().remove(&friend);
        assert_eq!(b.linked_history(peer, grant).unwrap().len(), 1);
        a.blocked.lock().insert(friend);
        pull(&a, &b, grant);
        assert!(b.linked_history(peer, grant).unwrap().is_empty());
        for rt in [a, b, contact] {
            rt.shutdown().await.unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_reuse_survives_restart_and_falls_back_on_a_cache_miss() {
        let root = tempfile::tempdir().unwrap();
        let open = |path: &str| Runtime::open(root.path().join(path), NetworkMode::Local, None);
        let (a, b) = (open("a").await.unwrap(), open("b").await.unwrap());
        let (peer, target, grant) = (a.keys.sign_pk(), b.keys.sign_pk(), Hash32(random()));
        let notes = a.self_chat().unwrap().id;
        for _ in 0..80 {
            a.send_message(notes.clone(), "x".repeat(8192), None, vec![]).await.unwrap();
        }
        assert!(b.history_hint(peer, grant).unwrap().is_none());
        assert!(pull(&a, &b, grant).more);
        assert!(!pull(&a, &b, grant).more);
        let previous = b.history_cursor(peer, grant).unwrap();
        let hint = b.history_hint(peer, grant).unwrap().unwrap();
        a.send_message(notes, "One extra row".into(), None, vec![]).await.unwrap();
        let page = a.export_history(target, grant, previous.clone()).unwrap();
        let mut wrong = hint;
        wrong.digest.0[0] ^= 1;
        let fallback = HistoryPacket::encode(page.clone(), Some(wrong)).unwrap();
        assert!(fallback.reused.is_none() && !fallback.page.rows.is_empty());
        let candidate = || HistoryPacket::encode(page.clone(), Some(hint)).unwrap();
        let first = candidate();
        assert!(first.more() && first.page.rows.is_empty() && first.reused.as_ref().unwrap().is_empty());
        let initial_size = postcard::to_allocvec(&first).unwrap().len();
        assert!(b.import_packet(peer, grant, Some(wrong), candidate()).is_err());
        assert!(b.import_packet(peer, grant, None, candidate()).is_err());
        assert!(b.import_packet(peer, Hash32(random()), Some(hint), candidate()).is_err());
        assert_eq!(b.history_cursor(peer, grant).unwrap(), previous);
        b.import_packet(peer, grant, Some(hint), first).unwrap();
        assert_eq!(b.linked_history(peer, grant).unwrap()[0].messages.len(), 80);

        // Interrupt the pull. The next process has no in-memory hint.
        b.shutdown().await.unwrap();
        drop(b);
        let b = open("b").await.unwrap();
        let cursor = b.history_cursor(peer, grant).unwrap();
        let last = b.history_hint(peer, grant).unwrap();
        let tail = || HistoryPacket::encode(a.export_history(target, grant, cursor.clone()).unwrap(), last).unwrap();
        let mut altered = tail();
        altered.reused.as_mut().unwrap()[0].body = "forged".into();
        assert!(b.import_packet(peer, grant, last, altered).is_err());
        assert_eq!(b.history_cursor(peer, grant).unwrap(), cursor);
        let packet = tail();
        assert!(!packet.more() && packet.reused.as_ref().unwrap().len() == 1);
        let size = initial_size + postcard::to_allocvec(&packet).unwrap().len();
        eprintln!("Two response payloads for a 13-byte append: {size} bytes");
        assert!(size < 2048, "append sent {size} bytes");
        b.import_packet(peer, grant, last, packet).unwrap();
        assert!(b.import_packet(peer, grant, Some(hint), candidate()).is_err());
        let rows = b.linked_history(peer, grant).unwrap();
        assert_eq!(rows[0].messages.len(), 81);
        assert_eq!(rows[0].messages[80].body, "One extra row");
        b.clear_linked_history(peer, grant).unwrap();
        assert!(b.import_packet(peer, grant, last, tail()).is_err());
        assert!(b.history_hint(peer, grant).unwrap().is_none());
        assert!(pull(&a, &b, grant).more);
        assert!(!pull(&a, &b, grant).more);
        assert_eq!(b.linked_history(peer, grant).unwrap()[0].messages.len(), 81);
        a.shutdown().await.unwrap();
        b.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn hiding_or_deleting_a_message_invalidates_cached_content() {
        let root = tempfile::tempdir().unwrap();
        let open = |path: &str| Runtime::open(root.path().join(path), NetworkMode::Local, None);
        let (a, b) = (open("a").await.unwrap(), open("b").await.unwrap());
        let (peer, target, grant) = (a.keys.sign_pk(), b.keys.sign_pk(), Hash32(random()));
        let notes = a.self_chat().unwrap().id;
        for body in ["hide this", "delete this", "keep this"] {
            a.send_message(notes.clone(), body.into(), None, vec![]).await.unwrap();
        }
        let original = pull(&a, &b, grant);
        for (i, message) in original.rows[0].messages.iter().take(2).enumerate() {
            let hint = b.history_hint(peer, grant).unwrap();
            if i == 0 {
                a.delete_message_local(notes.clone(), message.id.to_string()).unwrap();
            } else {
                a.delete_message(notes.clone(), message.id.to_string()).unwrap();
            }
            // Equal row counts are insufficient to prove a match.
            a.send_message(notes.clone(), "replacement".into(), None, vec![]).await.unwrap();
            let after = b.history_cursor(peer, grant).unwrap();
            let packet = HistoryPacket::encode(a.export_history(target, grant, after).unwrap(), hint).unwrap();
            assert!(packet.reused.is_none());
            let bytes = postcard::to_allocvec(&packet).unwrap();
            assert!(!bytes.windows(message.body.len()).any(|v| v == message.body.as_bytes()));
            b.import_packet(peer, grant, hint, packet).unwrap();
            let visible = b.linked_history(peer, grant).unwrap();
            assert!(visible[0].messages.iter().all(|m| m.id != message.id));
        }
        assert!(b.import_history(peer, grant, original).is_err());
        a.shutdown().await.unwrap();
        b.shutdown().await.unwrap();
    }
}
