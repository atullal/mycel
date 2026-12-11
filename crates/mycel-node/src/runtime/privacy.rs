//! Per-installation sharing preferences and an unsynchronized local read cursor.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPrivacy {
    pub read_receipts: bool,
    pub typing: bool,
}

impl Default for ChatPrivacy {
    fn default() -> Self {
        Self { read_receipts: true, typing: true }
    }
}

pub(super) struct PrivateReads {
    pub(super) prefs: ChatPrivacy,
    markers: BTreeMap<SpaceId, Hash32>,
    legacy: Option<BTreeMap<(SpaceId, SignPk), Hash32>>,
}

impl PrivateReads {
    pub(super) fn load(db: &DbStore) -> Result<Self> {
        Ok(Self {
            prefs: db.kv_decode("chat-privacy")?.unwrap_or_default(),
            legacy: db.kv_decode("read-evidence-legacy")?,
            markers: db.kv_decode("private-read-markers")?.unwrap_or_default(),
        })
    }

    pub(super) fn read_by(&self, space: &SpaceId, peer: &SignPk, index: usize, view: &ChatView) -> bool {
        view.explicit_receipts.get(peer).is_some_and(|i| *i >= index)
            || self
                .legacy
                .as_ref()
                .and_then(|m| m.get(&(*space, *peer)))
                .and_then(|id| view.index_of(id))
                .is_some_and(|i| i >= index)
    }

    pub(super) fn marker(&self, space: &SpaceId, view: &ChatView) -> Option<usize> {
        self.markers.get(space).and_then(|id| view.index_of(id))
    }

    pub(super) fn advance(&mut self, store: &DbStore, space: &SpaceId, message: Hash32) -> Result<()> {
        let mut next = self.markers.clone();
        next.insert(*space, message);
        store.kv_batch_durable(vec![("private-read-markers".into(), Some(postcard::to_allocvec(&next)?))])?;
        self.markers = next;
        Ok(())
    }
}

impl Runtime {
    pub(super) fn retain_legacy_read_evidence(&self) -> Result<()> {
        if self.private_reads.lock().legacy.is_some() {
            return Ok(());
        }
        let mut previous = BTreeMap::new();
        for space in self.node.space_ids() {
            if let Ok(view) = self.view(&space) {
                for (peer, index) in &view.read_upto {
                    if let Some(message) = view.messages.get(*index) {
                        previous.insert((space, *peer), message.id);
                    }
                }
            }
        }
        self.store.kv_batch_durable(vec![("read-evidence-legacy".into(), Some(postcard::to_allocvec(&previous)?))])?;
        self.private_reads.lock().legacy = Some(previous);
        Ok(())
    }

    pub fn chat_privacy(&self) -> ChatPrivacy {
        self.private_reads.lock().prefs
    }

    pub fn set_chat_privacy(&self, receipts: Option<bool>, typing: Option<bool>) -> Result<ChatPrivacy> {
        let mut state = self.private_reads.lock();
        let next = ChatPrivacy {
            read_receipts: receipts.unwrap_or(state.prefs.read_receipts),
            typing: typing.unwrap_or(state.prefs.typing),
        };
        self.store.kv_batch_durable(vec![("chat-privacy".into(), Some(postcard::to_allocvec(&next)?))])?;
        state.prefs = next;
        Ok(next)
    }
}

impl Runtime {
    pub fn wake_contacts(&self) -> Vec<String> {
        let contacts = self.contacts();
        let blocked = self.blocked.lock();
        contacts
            .into_iter()
            .filter(|c| !c.awaiting_keys && parse_pk(&c.id).is_ok_and(|p| !blocked.contains(&p)))
            .map(|c| c.id)
            .collect()
    }

    pub fn blocked_people(&self) -> Vec<serde_json::Value> {
        let keys = self.blocked.lock().iter().copied().collect::<Vec<_>>();
        keys.into_iter().map(|id| serde_json::json!({"id":hex_id(&id),"name":self.name_of(&id)})).collect()
    }

    pub fn set_peer_blocked(&self, id: &str, block: bool) -> Result<()> {
        let pk = parse_pk(id)?;
        if pk == self.keys.sign_pk() {
            bail!("Choose another device");
        }
        {
            let mut blocked = self.blocked.lock();
            let mut next = blocked.clone();
            if block {
                next.insert(pk);
            } else {
                next.remove(&pk);
            }
            self.store.kv_batch_durable(vec![(
                "blocked".into(),
                Some(postcard::to_allocvec(&next.iter().collect::<Vec<_>>())?),
            )])?;
            *blocked = next;
        }
        self.emit(Event::ContactsChanged);
        for space in self.node.space_ids() {
            if self.direct_of(&space).is_some_and(|d| d.peer == pk) {
                self.emit(Event::ConversationUpdated { conversation: space.to_string() });
            }
        }
        Ok(())
    }

    pub(super) fn blocked_direct(&self, space: &SpaceId) -> bool {
        if self.blocked.lock().is_empty() {
            return false;
        }
        self.direct_of(space).is_some_and(|d| self.blocked.lock().contains(&d.peer))
    }

    pub fn contact_verification(&self, id: &str, confirm: Option<&str>) -> Result<serde_json::Value> {
        let peer = parse_pk(id)?;
        let stored = self.contacts.lock().get(&peer).map(|c| c.keys.clone());
        let theirs = stored
            .or_else(|| {
                self.node.space_ids().into_iter().filter(|s| self.admitted(s)).find_map(|space| {
                    self.node
                        .with_space(&space, |r| {
                            r.members().into_iter().find(|(k, _)| k.sign_pk == peer).map(|(k, _)| k)
                        })
                        .ok()
                        .flatten()
                })
            })
            .context("Connect to this person to verify their device keys")?;
        theirs.verify_binding()?;
        let mut members = [self.keys.public(), theirs];
        members.sort_by_key(|m| m.sign_pk);
        let digest = Hash32::digest("mycel/v1/contact-verification", &postcard::to_allocvec(&members)?);
        let code = digest.to_string();
        let key = format!("verified-contact-{}", hex_id(&peer));
        if let Some(value) = confirm {
            if value != code {
                bail!("The device keys have changed. Compare the new code first.");
            }
            self.store.kv_batch_durable(vec![(key.clone(), Some(digest.0.to_vec()))])?;
        }
        Ok(serde_json::json!({"fingerprint":code,"verified":self.store.kv_get(&key)?.is_some_and(|v| v == digest.0)}))
    }
}
