//! A display projection for explicitly linked installations. Copies never
//! enter chat replicas, change membership, or grant authority over a local ID.
use super::*;
use crate::api::MemberRole;
use device_link::{history::HistoryConversation, outbox::PendingText};

fn queued(item: &PendingText, me: SignPk, chat: &str) -> MessageView {
    MessageView {
        linked_copy: true,
        display_body: None,
        mentions: vec![],
        id: mirror_id(item.space, item.envelope.unwrap_or(item.id)),
        conversation: chat.to_owned(),
        author: hex_id(&me),
        author_name: "You".to_string(),
        sent_at: item.sent_at,
        body: if item.failed { format!("Not sent · {}", item.body) } else { item.body.clone() },
        reply_to: None,
        edited: false,
        deleted: false,
        attachments: vec![],
        reactions: vec![],
        is_mine: true,
        delivery: if item.envelope.is_some() { Delivery::Sent } else { Delivery::Local },
    }
}

#[derive(Default)]
pub(super) struct Cache {
    pub(super) rows: BTreeMap<Hash32, Arc<Vec<HistoryConversation>>>,
}
impl Cache {
    pub(super) fn discard(&mut self, generation: Hash32) {
        self.rows.remove(&generation);
    }
}

type Sources = BTreeMap<(SignPk, Hash32), BTreeSet<Hash32>>;
#[derive(Default)]
struct Combined {
    chats: Vec<ConversationSummary>,
    extra: BTreeMap<String, Vec<Vec<MessageView>>>,
    sources: BTreeMap<String, Sources>,
    // A contact can know two separately paired profiles. Keep replies on
    // the profile shown in the preview, including its exact link generation.
    direct_origin: BTreeMap<String, (SignPk, Hash32)>,
}

impl Combined {
    fn find(&self, id: &str) -> Option<&ConversationSummary> {
        self.chats.iter().find(|c| c.id == id || c.aliases.iter().any(|a| a == id))
    }
}

fn mirror_id(space: Hash32, id: Hash32) -> String {
    Hash32::digest("mycel/v2/linked-row", &[space.0, id.0].concat()).to_string()
}

fn thread(me: SignPk, item: &HistoryConversation) -> String {
    if let Some(peer) = item.peer {
        chat_thread::thread_key(&me, &Direct { peer, current: true })
    } else {
        item.space.to_string()
    }
}

fn foreign_id(key: &str) -> String {
    Hash32::digest("mycel/v2/linked-thread", key.as_bytes()).to_string()
}

impl Runtime {
    fn combined(&self, messages_for: Option<&str>) -> Result<Option<Combined>> {
        let imports = {
            let _guard = self.device_link_lock.lock();
            let mut imports = Vec::new();
            for (device, generation) in self.history_links()? {
                let unread = self.linked_unread(device, generation)?;
                let pending = self.pending_linked_texts(device, generation)?;
                let snapshot = self.history_snapshot(device, generation)?;
                imports.push((device, generation, snapshot, pending, unread));
            }
            imports
        };
        if imports.is_empty() {
            return Ok(None);
        }
        let me = self.keys.sign_pk();
        if imports.iter().any(|(_, _, rows, _, _)| rows.iter().any(|row| row.self_chat && !row.messages.is_empty()))
            && self.self_chat_id.lock().is_none()
        {
            self.self_chat()?;
        }
        let mut chats = self.conversations();
        let mut threads: BTreeMap<_, _> = chats
            .iter()
            .enumerate()
            .filter(|(_, c)| c.active && !c.request)
            .map(|(i, c)| (c.thread_key.clone(), i))
            .collect();
        let mut seen = self.node.space_ids().into_iter().collect::<BTreeSet<_>>();
        let mut combined = Combined::default();
        let mut writable_origins = BTreeSet::new();
        let blocked = self.blocked.lock().clone();
        let hidden = self.hidden_messages.lock().clone();
        for (device, generation, snapshot, queue, unread) in imports {
            if blocked.contains(&device) {
                continue;
            }
            for row in snapshot.iter() {
                if !self.admitted(&row.space) || row.peer.is_some_and(|pk| blocked.contains(&pk)) {
                    continue;
                }
                let visible = |m: &&device_link::history::HistoryMessage| {
                    !blocked.contains(&m.author) && !hidden.contains(&(row.space, m.id))
                };
                let pending = queue.iter().filter(|p| p.space == row.space);
                // Original replicas take precedence, including declined, hidden
                // and locally deleted records. Other linked copies deduplicate
                // by original space, never by body, title, or display name.
                if !seen.insert(row.space) || row.peer == Some(me) {
                    continue;
                }
                let key = thread(me, row);
                let writable = row.grant.is_some();
                let index = if row.self_chat {
                    let Some(i) = chats.iter().position(|c| c.self_chat) else { continue };
                    i
                } else if let Some(i) = threads.get(&key) {
                    *i
                } else {
                    let i = chats.len();
                    let id = foreign_id(&key);
                    let role = if writable { MemberRole::Member } else { MemberRole::ReadOnly };
                    chats.push(ConversationSummary {
                        linked_copy: true,
                        id: id.clone(),
                        aliases: vec![id],
                        thread_key: key.clone(),
                        title: row.title.clone(),
                        direct: row.peer.is_some(),
                        self_chat: false,
                        can_invite_by_code: false,
                        members: vec![],
                        last_message: None,
                        unread: 0,
                        active: true,
                        my_role: Some(role),
                        request: false,
                        invited_by: None,
                    });
                    threads.insert(key, i);
                    i
                };
                let chat = &mut chats[index];
                combined
                    .sources
                    .entry(chat.id.clone())
                    .or_default()
                    .entry((device, generation))
                    .or_default()
                    .insert(row.space);
                if !unread.is_empty() {
                    let count =
                        row.messages.iter().filter(visible).filter(|m| unread.contains(&(row.space, m.id))).count()
                            as u32;
                    chat.unread = chat.unread.saturating_add(count);
                }
                let materialize = messages_for.is_some_and(|id| id == chat.id || chat.aliases.iter().any(|a| a == id));
                let lists = combined.extra.entry(chat.id.clone()).or_default();
                let mut rows = Vec::new();
                let linked_direct = chat.linked_copy && chat.direct;
                if writable && chat.linked_copy {
                    chat.my_role = Some(MemberRole::Member);
                    if linked_direct {
                        writable_origins.insert((index, device, generation));
                    }
                }
                for p in pending {
                    if p.envelope.is_some_and(|id| row.messages.iter().any(|m| m.id == id)) {
                        continue;
                    }
                    let item = queued(p, me, &chat.id);
                    if chat.last_message.as_ref().is_none_or(|last| last.sent_at < item.sent_at) {
                        if linked_direct {
                            combined.direct_origin.insert(chat.id.clone(), (device, generation));
                        }
                        chat.last_message = Some(item.clone());
                    }
                    rows.push(item);
                }
                if !rows.is_empty() {
                    lists.push(std::mem::take(&mut rows));
                }
                // Inbox refreshes read only the last visible item per source.
                // A timeline or search materializes just its selected thread.
                let visible_rows = row.messages.iter().filter(visible);
                let preview = visible_rows.clone().next_back().map(|m| m.id);
                for m in visible_rows.rev() {
                    let last = Some(m.id) == preview;
                    let mine = m.author == device;
                    let mut body = m.body.clone();
                    for label in &m.attachments {
                        if !body.is_empty() {
                            body.push('\n')
                        }
                        body.push_str(&format!("[File on linked device: {label}]"));
                    }
                    // The source device attests to this text. Imported labels do
                    // not authenticate an unrelated author's local contact key.
                    let item = MessageView {
                        linked_copy: true,
                        id: mirror_id(row.space, m.id),
                        conversation: chat.id.clone(),
                        display_body: None,
                        mentions: vec![],
                        author: hex_id(&m.author),
                        author_name: m.author_name.clone(),
                        sent_at: m.sent_at,
                        body,
                        reply_to: m.reply_to.map(|id| mirror_id(row.space, id)),
                        edited: m.edited,
                        deleted: false,
                        attachments: vec![],
                        reactions: vec![],
                        is_mine: mine,
                        delivery: if mine { Delivery::Sent } else { Delivery::Delivered },
                    };
                    if last
                        && chat
                            .last_message
                            .as_ref()
                            .is_none_or(|last| (last.sent_at, &last.id) < (item.sent_at, &item.id))
                    {
                        if linked_direct {
                            combined.direct_origin.insert(chat.id.clone(), (device, generation));
                        }
                        chat.last_message = Some(item.clone());
                    }
                    if !materialize {
                        break;
                    }
                    rows.push(item);
                }
                if !rows.is_empty() {
                    rows.reverse();
                    lists.push(rows);
                }
            }
        }
        for (index, chat) in chats.iter_mut().enumerate().filter(|(_, c)| c.linked_copy && c.direct) {
            // A single profile can own multiple aliases. Its canonical grant
            // need not be on the alias with the most recent message.
            if combined.sources.get(&chat.id).is_some_and(|origins| origins.len() == 1) {
                continue;
            }
            if !combined
                .direct_origin
                .get(&chat.id)
                .is_some_and(|&(peer, generation)| writable_origins.contains(&(index, peer, generation)))
            {
                chat.my_role = Some(MemberRole::ReadOnly);
            }
        }
        chats.sort_by_key(|c| std::cmp::Reverse(c.last_message.as_ref().map_or(0, |m| m.sent_at)));
        combined.chats = chats;
        Ok(Some(combined))
    }

    pub(crate) fn combined_chats(&self) -> Result<Vec<ConversationSummary>> {
        Ok(self.combined(None)?.map_or_else(|| self.conversations(), |v| v.chats))
    }

    pub(crate) fn combined_chat(&self, id: String) -> Result<ConversationSummary> {
        if let Some(view) = self.combined(None)?
            && let Some(chat) = view.find(&id)
        {
            return Ok(chat.clone());
        }
        self.conversation(id)
    }

    fn merged_rows(&self, id: &str) -> Result<Option<Vec<MessageView>>> {
        let Some(mut view) = self.combined(Some(id))? else { return Ok(None) };
        let Some(chat) = view.find(id) else { return Ok(None) };
        let (local, key) = (!chat.linked_copy, chat.id.clone());
        let Some(mut sources) = view.extra.remove(&key) else { return Ok(None) };
        if local {
            let mut local_rows = Vec::new();
            let mut before = None;
            loop {
                let page = self.messages(key.clone(), Some(10_000), before)?;
                let more = page.len() == 10_000;
                before = page.first().map(|m| m.id.clone());
                local_rows.push(page);
                if !more {
                    break;
                }
            }
            sources.push(local_rows.into_iter().rev().flatten().collect());
        }
        // Clamp only the merge key. Never reorder a source when a device's
        // clock moves backwards, or change the timestamp the user sees.
        let mut rows = Vec::new();
        for source in sources {
            let mut floor = 0;
            for m in source {
                floor = floor.max(m.sent_at);
                rows.push((floor, m));
            }
        }
        rows.sort_by_key(|(time, _)| *time);
        Ok(Some(rows.into_iter().map(|(_, m)| m).collect()))
    }

    pub(crate) fn combined_messages(
        &self,
        id: String,
        limit: Option<u32>,
        before: Option<String>,
    ) -> Result<Vec<MessageView>> {
        let Some(mut rows) = self.merged_rows(&id)? else { return self.messages(id, limit, before) };
        if let Some(cursor) = before {
            let end = rows.iter().position(|m| m.id == cursor).context("Unknown message")?;
            rows.truncate(end);
        }
        Ok(rows.split_off(rows.len().saturating_sub(limit.unwrap_or(200).min(10_000) as usize)))
    }

    pub(crate) fn combined_window(
        &self,
        id: String,
        message: String,
        before: Option<u32>,
        after: Option<u32>,
    ) -> Result<MessageWindow> {
        let Some(mut rows) = self.merged_rows(&id)? else { return self.messages_around(id, message, before, after) };
        let anchor = rows.iter().position(|m| m.id == message).context("Unknown message")?;
        let start = anchor.saturating_sub(before.unwrap_or(25).min(10_000) as usize);
        let end = anchor + 1 + after.unwrap_or(25).min(10_000) as usize;
        let has_later = rows.len() > end;
        rows.truncate(end);
        Ok(MessageWindow { messages: rows.split_off(start), has_earlier: start > 0, has_later })
    }

    pub(crate) fn combined_search(&self, id: String, query: String, limit: Option<u32>) -> Result<Vec<MessageView>> {
        let Some(rows) = self.merged_rows(&id)? else { return self.search_messages(id, query, limit) };
        let terms = query.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>();
        if terms.is_empty() {
            return Ok(vec![]);
        }
        Ok(rows
            .into_iter()
            .rev()
            .filter(|m| {
                let body = m.body.to_lowercase();
                !m.deleted && terms.iter().all(|q| body.contains(q))
            })
            .take(limit.unwrap_or(100).min(10_000) as usize)
            .collect())
    }

    pub(crate) fn linked_send(&self, id: &str, body: &str, only_text: bool) -> Result<Option<MessageView>> {
        let space = parse_space(id)?;
        // Local replicas always use the existing posting and authorization path.
        if self.node.space_ids().contains(&space) {
            return Ok(None);
        }
        let Some(view) = self.combined(None)? else { return Ok(None) };
        if !view.find(id).is_some_and(|c| c.linked_copy && c.my_role == Some(MemberRole::Member)) {
            return Ok(None);
        }
        let _guard = self.device_link_lock.lock();
        let me = self.keys.sign_pk();
        for (peer, generation) in self.history_links()? {
            if view.direct_origin.get(id).is_some_and(|&origin| origin != (peer, generation)) {
                continue;
            }
            for row in self.linked_history(peer, generation)? {
                if !view
                    .sources
                    .get(id)
                    .and_then(|sources| sources.get(&(peer, generation)))
                    .is_some_and(|s| s.contains(&row.space))
                    || self.node.space_ids().contains(&row.space)
                    || row.self_chat
                    || row.peer == Some(me)
                    || row.grant.is_none()
                    || foreign_id(&thread(me, &row)) != id
                {
                    continue;
                }
                anyhow::ensure!(only_text, "Send text only from this device");
                let item = self.queue_linked_text(peer, generation, row.space, body.to_string())?;
                return Ok(Some(queued(&item, me, id)));
            }
        }
        Ok(None)
    }

    pub(crate) fn combined_read(&self, id: String) -> Result<()> {
        if let Some(view) = self.combined(None)?
            && let Some(chat) = view.find(&id)
        {
            if let Some(sources) = view.sources.get(&chat.id) {
                let _guard = self.device_link_lock.lock();
                for (peer, generation) in self.history_links()? {
                    if let Some(spaces) = sources.get(&(peer, generation)) {
                        self.read_linked_spaces(peer, generation, spaces)?;
                    }
                }
            }
            if chat.linked_copy {
                return Ok(());
            }
        }
        self.mark_read(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Delivery, NetworkMode};
    use serde_json::{Value, json};
    use std::time::Duration;
    fn connect(a: &Runtime, b: &Runtime) {
        a.node.add_peer_addr(b.node.addr());
        b.node.add_peer_addr(a.node.addr());
    }
    fn confirm(rt: &Runtime, code: &Value) -> Value {
        let args = json!({"code":code["code"],"fullHistory":true});
        assert_eq!(rt.device_link_command("link_preview", args.clone()).unwrap()["fullHistory"], true);
        rt.device_link_command("link_confirm", args).unwrap()
    }
    fn pair(owner: &Runtime, other: &Runtime) {
        connect(owner, other);
        let offer = owner.device_link_command("link_offer", json!({"groups":[],"fullHistory":true})).unwrap();
        assert!(other.device_link_command("link_confirm", json!({"code":offer["code"]})).is_err());
        let response = confirm(other, &offer);
        let receipt = confirm(owner, &response);
        assert_eq!(confirm(other, &receipt)["step"], "linked");
    }
    async fn wait(why: &str, mut f: impl FnMut() -> bool) {
        tokio::time::timeout(Duration::from_secs(40), async {
            while !f() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await
        .expect(why);
    }
    fn foreign(rt: &Runtime) -> Option<String> {
        rt.combined_chats().unwrap().into_iter().find(|c| c.linked_copy && c.direct).map(|c| c.id)
    }
    fn seen(rt: &Runtime, id: &str, body: &str) -> usize {
        rt.combined_messages(id.to_owned(), Some(100), None).unwrap().iter().filter(|r| r.body == body).count()
    }
    fn synced(rt: &Runtime, id: &str, body: &str) -> bool {
        seen(rt, id, body) == 1
            && rt
                .combined_messages(id.to_owned(), Some(100), None)
                .unwrap()
                .iter()
                .any(|r| r.body == body && r.delivery != Delivery::Local)
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn independent_sync_to_two_companions() {
        let home = tempfile::tempdir().unwrap();
        let open = |s: &str| Runtime::open(home.path().join(s), NetworkMode::Local, None);
        let (a, b, c, d) =
            (open("a").await.unwrap(), open("b").await.unwrap(), open("c").await.unwrap(), open("d").await.unwrap());
        connect(&a, &c);
        a.add_contact(c.profile().contact_code_full).unwrap();
        c.add_contact(a.profile().contact_code_full).unwrap();
        let dm = a.create_conversation(None, vec![c.profile().id]).unwrap().id;
        a.send_message(dm.clone(), "before".into(), None, vec![]).await.unwrap();
        for (rt, msg) in [(&a, "a-only"), (&b, "b-only"), (&d, "d-only")] {
            rt.send_message(rt.self_chat().unwrap().id, msg.into(), None, vec![]).await.unwrap();
        }
        pair(&a, &b);
        pair(&a, &d);
        wait("A B D simultaneous initial", || foreign(&b).is_some() && foreign(&d).is_some()).await;
        let (bchat, dchat) = (foreign(&b).unwrap(), foreign(&d).unwrap());
        let (a_notes, b_notes, d_notes) =
            (a.self_chat().unwrap().id, b.self_chat().unwrap().id, d.self_chat().unwrap().id);
        wait("two-way notes", || {
            seen(&a, &a_notes, "b-only") == 1
                && seen(&a, &a_notes, "d-only") == 1
                && seen(&b, &b_notes, "a-only") == 1
                && seen(&d, &d_notes, "a-only") == 1
        })
        .await;
        assert_eq!((seen(&b, &b_notes, "d-only"), seen(&d, &d_notes, "b-only")), (0, 0));
        b.linked_send(&bchat, "from b", true).unwrap().unwrap();
        d.linked_send(&dchat, "from d", true).unwrap().unwrap();
        wait("concurrent send both ways", || {
            seen(&a, &dm, "from b") == 1
                && seen(&a, &dm, "from d") == 1
                && synced(&b, &bchat, "from d")
                && synced(&d, &dchat, "from b")
        })
        .await;
        a.shutdown().await.unwrap();
        drop(a);
        b.linked_send(&bchat, "b-queued", true).unwrap().unwrap();
        d.linked_send(&dchat, "d-queued", true).unwrap().unwrap();
        let a = open("a").await.unwrap();
        connect(&a, &c);
        connect(&a, &b);
        connect(&a, &d);
        wait("A restart with both queues", || {
            seen(&a, &dm, "b-queued") == 1
                && seen(&a, &dm, "d-queued") == 1
                && synced(&b, &bchat, "d-queued")
                && synced(&d, &dchat, "b-queued")
        })
        .await;
        d.shutdown().await.unwrap();
        drop(d);
        a.send_message(dm.clone(), "while d offline".into(), None, vec![]).await.unwrap();
        wait("B unaffected while D offline", || seen(&b, &bchat, "while d offline") == 1).await;
        let d = open("d").await.unwrap();
        connect(&a, &d);
        wait("D reconnect", || seen(&d, &dchat, "while d offline") == 1).await;
        let revoke = a.device_link_command("link_revoke", json!({"id":b.profile().id})).unwrap();
        assert_eq!(revoke["state"], "revoked");
        a.send_message(dm.clone(), "after b revoke".into(), None, vec![]).await.unwrap();
        wait("D unaffected by B revoke", || seen(&d, &dchat, "after b revoke") == 1).await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(seen(&b, &bchat, "after b revoke"), 0);
        for s in ["from b", "from d", "b-queued", "d-queued", "while d offline", "after b revoke"] {
            assert_eq!(seen(&a, &dm, s), 1);
            assert_eq!(seen(&d, &dchat, s), 1);
        }
        assert_eq!((seen(&b, &b_notes, "d-only"), seen(&d, &d_notes, "b-only")), (0, 0));

        for rt in [a, b, c, d] {
            rt.shutdown().await.unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn reply_uses_the_latest_visible_direct_source_and_never_replays_after_relink() {
        let home = tempfile::tempdir().unwrap();
        let open = |name: &str| Runtime::open(home.path().join(name), NetworkMode::Local, None);
        let (a, d, b, c) =
            (open("a").await.unwrap(), open("d").await.unwrap(), open("b").await.unwrap(), open("c").await.unwrap());
        // The two originals have independent keys and separate conversations
        // on the contact's device. The companion projects them as one thread.
        let (older, newer) = if a.profile().id < d.profile().id { (&a, &d) } else { (&d, &a) };
        let (newer_key, older_key) = (newer.keys.sign_pk(), older.keys.sign_pk());
        let newest_chat = |owner: &Runtime| {
            connect(owner, &c);
            owner.add_contact(c.profile().contact_code_full).unwrap();
            c.add_contact(owner.profile().contact_code_full).unwrap();
            owner.create_conversation(None, vec![c.profile().id]).unwrap().id
        };
        let first = newest_chat(older);
        let second = newest_chat(newer);
        older.send_message(first.clone(), "older".into(), None, vec![]).await.unwrap();
        newer.send_message(second.clone(), "newer".into(), None, vec![]).await.unwrap();
        wait("Both profiles visible separately to the contact", || c.conversations().len() == 2).await;
        c.send_message(second.clone(), "reply here".into(), None, vec![]).await.unwrap();
        wait("Incoming direct message", || seen(newer, &second, "reply here") == 1).await;
        b.add_contact(c.profile().contact_code_full).unwrap();
        pair(older, &b);
        pair(newer, &b);
        wait("One merged linked thread", || {
            foreign(&b).is_some_and(|id| seen(&b, &id, "older") == 1 && seen(&b, &id, "reply here") == 1)
        })
        .await;
        let id = foreign(&b).unwrap();
        assert_eq!(b.combined_chats().unwrap().len(), 1);
        assert_eq!(b.combined_chat(id.clone()).unwrap().last_message.unwrap().body, "reply here");
        assert_eq!(b.contacts().into_iter().map(|v| v.id).collect::<Vec<_>>(), vec![c.profile().id]);
        b.set_peer_blocked(&c.profile().id, true).unwrap();
        assert!(foreign(&b).is_none());
        assert!(b.linked_send(&id, "blocked", true).unwrap().is_none());
        assert!(b.combined_messages(id.clone(), None, None).is_err());
        b.set_peer_blocked(&c.profile().id, false).unwrap();
        assert_eq!(seen(&b, &id, "reply here"), 1);
        let newer_path = if newer_key == a.keys.sign_pk() { "a" } else { "d" };
        for device in [a, d] {
            device.shutdown().await.unwrap();
        }
        b.linked_send(&id, "queued reply", true).unwrap().unwrap();
        let generation = {
            let _guard = b.device_link_lock.lock();
            let link = |peer| b.history_links().unwrap().into_iter().find(|(key, _)| *key == peer).unwrap().1;
            let generation = link(newer_key);
            assert_eq!(b.pending_linked_texts(newer_key, generation).unwrap().len(), 1);
            assert!(b.pending_linked_texts(older_key, link(older_key)).unwrap().is_empty());
            generation
        };
        b.device_link_command("link_revoke", json!({"id":hex_id(&newer_key)})).unwrap();
        assert_eq!(seen(&b, &id, "reply here"), 0);
        assert_eq!(seen(&b, &id, "queued reply"), 0);
        assert_eq!(seen(&b, &id, "older"), 1);
        let newer = open(newer_path).await.unwrap();
        newer.device_link_command("link_revoke", json!({"id":b.profile().id})).unwrap();
        pair(&newer, &b);
        wait("Fresh generation restores only the original history", || seen(&b, &id, "reply here") == 1).await;
        assert_eq!(seen(&b, &id, "queued reply"), 0);
        assert_eq!(seen(&newer, &second, "queued reply"), 0);
        {
            let _guard = b.device_link_lock.lock();
            assert!(!b.history_links().unwrap().contains(&(newer_key, generation)));
        }
        assert_eq!(b.contacts().into_iter().map(|v| v.id).collect::<Vec<_>>(), vec![c.profile().id]);
        for rt in [newer, b, c] {
            rt.shutdown().await.unwrap();
        }
    }
}
