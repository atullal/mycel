//! Both original correspondents sign consent for a new space. Its genesis is reserved
//! before consent; neither original DM envelopes nor its epoch keys enter the new replica.
use super::*;
mod people;
use crate::api::Event;
use mycel_kit_chat::{ChatOp, messages_feed};
use mycel_sync::{StreamId, StreamKind};
use mycel_trust::{SignedOp, SpaceGraph};
pub(in crate::runtime) use people::PeopleCache;

const SLOT: &str = "native-private-continuations-v1";
const PROPOSE: &str = "mycel/v1/continuation/propose";
const ACCEPT: &str = "mycel/v1/continuation/accept";
const APPROVE: &str = "mycel/v1/continuation/approve";
const MAX_SIDE: usize = 6;

#[derive(Clone, Serialize, Deserialize)]
struct ScopedDevice {
    card: ContactCard,
    certificate: Hash32,
}
impl ScopedDevice {
    fn still_linked(&self, links: &Registry) -> bool {
        links.devices.get(&hex_id(&card_id(&self.card))).is_some_and(|link| {
            link.owner
                && link.state == LinkState::Linked
                && link.approval.digest(RECEIPT).ok() == Some(self.certificate)
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Proposal {
    source: String,
    genesis: SignedOp,
    owner: ContactCard,
    peer: SignPk,
    devices: Vec<ScopedDevice>,
    expires: u64,
}
#[derive(Clone, Serialize, Deserialize)]
struct Consent {
    proposal: Hash32,
    peer: ContactCard,
    devices: Vec<ScopedDevice>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Receipt {
    consent: Hash32,
    room: String,
}
#[derive(Serialize, Deserialize)]
enum Code {
    Offer(Box<Signed<Proposal>>),
    Response(Box<Signed<Consent>>),
    Receipt(Signed<Receipt>),
}
impl Code {
    fn encode(&self) -> Result<String> {
        let code = format!("MD1-{}", BASE32_NOPAD.encode(&postcard::to_allocvec(self)?));
        ensure!(code.len() <= mycel_kit_chat::MAX_BODY, "Choose fewer devices for this request");
        Ok(code)
    }
    fn decode(input: &str) -> Result<Self> {
        let input = input.trim();
        ensure!(input.len() <= mycel_kit_chat::MAX_BODY, "Sharing code too large");
        let data =
            BASE32_NOPAD.decode(input.strip_prefix("MD1-").context("Enter a private chat sharing code")?.as_bytes())?;
        let (code, tail) = postcard::take_from_bytes(&data)?;
        ensure!(tail.is_empty(), "Invalid sharing code");
        Ok(code)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Share {
    offer: Signed<Proposal>,
    consent: Option<Signed<Consent>>,
    receipt: Option<Signed<Receipt>>,
    complete: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Shares {
    rows: BTreeMap<String, Share>,
    used: BTreeMap<Hash32, u64>,
}

fn fresh(expires: u64) -> bool {
    let now = now_ms();
    expires > now && expires <= now + TEN_MINUTES + 60_000
}
fn card_id(card: &ContactCard) -> SignPk {
    card.keys.sign_pk
}
fn participants(offer: &Proposal, devices: &[ScopedDevice]) -> Result<()> {
    ensure!(offer.devices.len() <= MAX_SIDE && devices.len() <= MAX_SIDE, "Too many shared devices");
    let mut set = BTreeSet::from([card_id(&offer.owner), offer.peer]);
    for device in offer.devices.iter().chain(devices) {
        device.card.verify()?;
        ensure!(
            device.card.name.chars().count() <= 64 && set.insert(card_id(&device.card)),
            "Duplicate or invalid device"
        );
    }
    Ok(())
}
fn selected(links: &Registry, ids: &[String]) -> Result<Vec<ScopedDevice>> {
    ensure!(ids.len() <= MAX_SIDE, "Choose up to six devices");
    ids.iter()
        .map(|id| {
            let link = links
                .devices
                .get(id)
                .filter(|r| r.owner && r.state == LinkState::Linked)
                .context("One of these devices is no longer linked")?;
            Ok(ScopedDevice { card: link.pair.response.body.card.clone(), certificate: link.approval.digest(RECEIPT)? })
        })
        .collect()
}
fn describe(cards: &[ScopedDevice]) -> Value {
    Value::Array(cards.iter().map(|c| json!({"id":hex_id(&card_id(&c.card)), "name":c.card.name})).collect())
}
fn title(offer: &Proposal, consent: &Consent) -> String {
    format!("{} & {} · Shared devices", offer.owner.name, consent.peer.name)
}

impl Runtime {
    fn shares(&self) -> Result<Shares> {
        Ok(self.store.kv_decode(SLOT)?.unwrap_or_default())
    }
    // The room can exist before both signed roster entries have synced.
    pub(in crate::runtime) fn reserved_private_room(&self, space: mycel_trust::SpaceId) -> Result<bool> {
        // Summaries query this for every group we administer. Load the
        // reservation set once rather than flushing storage for every row.
        let mut cache = self.reserved_rooms.lock();
        if let Some(rooms) = cache.as_ref() {
            return Ok(rooms.contains(&space));
        }
        let rooms: BTreeSet<_> = self.shares()?.rows.values().map(|s| s.offer.body.genesis.id()).collect();
        let reserved = rooms.contains(&space);
        *cache = Some(rooms);
        Ok(reserved)
    }

    fn save_shares(&self, value: &Shares) -> Result<()> {
        // Serialize reads with the durable write. Even an ambiguous write
        // error forces the next caller to reload the authoritative registry.
        let mut cache = self.reserved_rooms.lock();
        *cache = None;
        self.store.kv_batch_durable(vec![(SLOT.into(), Some(postcard::to_allocvec(value)?))])
    }

    pub(super) fn shared_device_rooms(&self) -> Result<BTreeMap<Hash32, Vec<Group>>> {
        let mut rooms = BTreeMap::<Hash32, Vec<Group>>::new();
        for share in self.shares()?.rows.into_values() {
            let (Some(consent), Some(receipt)) = (share.consent, share.receipt) else { continue };
            let offer = share.offer.body;
            let group = Group { id: receipt.body.room, title: title(&offer, &consent.body) };
            let own = if card_id(&offer.owner) == self.keys.sign_pk() { offer.devices } else { consent.body.devices };
            for device in own {
                rooms.entry(device.certificate).or_default().push(group.clone());
            }
        }
        Ok(rooms)
    }

    // Companions can also unlink themselves. An encrypted feed entry signed by
    // the approving primary identifies the particular certificate that granted
    // their membership, without exposing either original person's DM history.
    pub(super) fn approved_continuation_request(&self, space: &mycel_trust::SpaceId, links: &Registry) -> Result<bool> {
        let shares = self.shares()?;
        if shares.rows.values().any(|s| {
            s.receipt.is_some()
                && s.offer.body.genesis.id() == *space
                && !self.blocked.lock().contains(&card_id(&s.offer.body.owner))
        }) {
            return Ok(true);
        }
        self.node.with_space(space, |r| -> Result<bool> {
            let Some(scope) = self.continuation_people(r) else { return Ok(false) };
            let heads = r.graph().heads();
            for link in links.devices.values().filter(|v| !v.owner && v.state == LinkState::Linked) {
                let owner = link.approval.body.owner;
                if !self.blocked.lock().contains(&owner)
                    && scope.includes_device(
                        r.graph(),
                        &heads,
                        owner,
                        self.keys.sign_pk(),
                        link.approval.digest(RECEIPT)?,
                    )
                {
                    return Ok(true);
                }
            }
            Ok(false)
        })?
    }

    pub(super) fn received_shared_rooms(&self, link: &Link) -> Result<Vec<Group>> {
        let certificate = link.approval.digest(RECEIPT)?;
        let feed = StreamId::named(StreamKind::Feed, "mycel.chat.linked-device-grants.v1");
        let mut rooms = Vec::new();
        for space in self.node.space_ids() {
            let shared = self.node.with_space(&space, |r| {
                r.feed_len(&feed) > 0
                    && r.feed(&feed).iter().any(|item| {
                        item.author == link.approval.body.owner
                            && postcard::from_bytes::<Vec<Hash32>>(&item.body)
                                .is_ok_and(|certs| certs.len() <= MAX_SIDE && certs.contains(&certificate))
                    })
            })?;
            if shared {
                let id = space.to_string();
                let title = self
                    .conversation(id.clone())
                    .map(|s| s.title)
                    .unwrap_or_else(|_| "Shared device conversation".into());
                rooms.push(Group { id, title });
            }
        }
        Ok(rooms)
    }

    pub(super) fn direct_share(&self, command: &str, args: Value, links: &Registry) -> Result<Value> {
        let source = args["id"].as_str().context("Open the original private chat")?;
        let source_space = parse_space(source)?;
        let chat = self.conversation(source.to_owned())?;
        let peer = self
            .direct_of(&source_space)
            .filter(|d| d.current && chat.active && !chat.request)
            .context("Open an accepted private chat with both original participants")?
            .peer;
        self.require_member(&source_space)?;
        let me = self.keys.sign_pk();
        let key = hex_id(&peer);
        let mut shares = self.shares()?;
        shares.used.retain(|_, expiry| *expiry > now_ms());
        shares.rows.retain(|_, share| share.receipt.is_some() || fresh(share.offer.body.expires));
        let ids: Vec<String> = serde_json::from_value(args.get("devices").cloned().unwrap_or(json!([])))?;
        if command == "direct_share_state" {
            return self.share_status(shares.rows.get(&key));
        }
        if command == "direct_share_clear" {
            ensure!(
                shares.rows.get(&key).is_none_or(|v| v.receipt.is_none()),
                "An authorized conversation is already being shared"
            );
            shares.rows.remove(&key);
            self.save_shares(&shares)?;
            return Ok(json!(true));
        }
        if command == "direct_share_offer" {
            ensure!(!shares.rows.contains_key(&key), "Complete or clear the existing request first");
            ensure!(shares.rows.len() < 512, "Too many shared conversations");
            let devices = selected(links, &ids)?;
            let (_, genesis, _, _) = SpaceGraph::create(&self.keys)?;
            let offer = Signed::issue(
                Proposal {
                    source: source.to_owned(),
                    genesis,
                    owner: self.node.card(),
                    peer,
                    devices,
                    expires: now_ms() + TEN_MINUTES,
                },
                PROPOSE,
                &self.keys,
            )?;
            participants(&offer.body, &[])?;
            Code::Offer(Box::new(offer.clone())).encode()?;
            shares.rows.insert(key.clone(), Share { offer, consent: None, receipt: None, complete: false });
            self.save_shares(&shares)?;
            return self.share_status(shares.rows.get(&key));
        }
        let confirm = command == "direct_share_confirm";
        ensure!(confirm || command == "direct_share_preview", "Unknown private-chat sharing action");
        let token = Code::decode(args["code"].as_str().context("Choose a sharing code")?)?;
        match token {
            Code::Offer(offer) => {
                let o = &offer.body;
                offer.verify(PROPOSE, peer)?;
                o.owner.verify()?;
                ensure!(
                    card_id(&o.owner) == peer && o.peer == me && fresh(o.expires) && chat.aliases.contains(&o.source),
                    "This offer is expired or belongs to another private chat"
                );
                ensure!(
                    o.genesis.op.author == peer
                        && SpaceGraph::from_genesis(o.genesis.clone())?.space_id() != source_space,
                    "Invalid separate conversation"
                );
                participants(o, &[])?;
                let digest = offer.digest(PROPOSE)?;
                let existing = shares.rows.get(&key);
                ensure!(
                    existing.is_none_or(|s| s.offer.digest(PROPOSE).ok() == Some(digest)),
                    "Another request is already open"
                );
                if let Some(current) = existing {
                    ensure!(current.receipt.is_none(), "Already approved");
                    // Reopening a message must not present an editable picker for an
                    // answer we have already signed. Only retry the same selection.
                    ensure!(
                        confirm,
                        "You already approved this request. Open Share with my other devices to see your response."
                    );
                    let signed = &current.consent.as_ref().context("Missing local approval")?.body.devices;
                    ensure!(
                        signed.len() == ids.len()
                            && signed.iter().all(|d| ids.contains(&hex_id(&card_id(&d.card))) && d.still_linked(links)),
                        "This request was approved with a different selection. Review the original response."
                    );
                    return self.share_status(Some(current));
                }
                ensure!(!shares.used.contains_key(&digest), "This invitation was cleared");
                if !confirm {
                    return Ok(json!({"step":"accept","name":o.owner.name,"devices":describe(&o.devices)}));
                }
                ensure!(shares.rows.len() < 512 && shares.used.len() < 512, "Too many sharing requests");
                let devices = selected(links, &ids)?;
                participants(o, &devices)?;
                ensure!(!o.devices.is_empty() || !devices.is_empty(), "Select at least one linked device between you");
                let consent =
                    Signed::issue(Consent { proposal: digest, peer: self.node.card(), devices }, ACCEPT, &self.keys)?;
                Code::Response(Box::new(consent.clone())).encode()?;
                shares.used.insert(digest, o.expires);
                shares.rows.insert(
                    key.clone(),
                    Share { offer: *offer, consent: Some(consent), receipt: None, complete: false },
                );
            }
            Code::Response(reply) => {
                let row = shares.rows.get_mut(&key).context("No matching current invitation")?;
                let o = &row.offer.body;
                ensure!(
                    card_id(&o.owner) == me && reply.body.proposal == row.offer.digest(PROPOSE)?,
                    "Wrong sharing request"
                );
                reply.verify(ACCEPT, peer)?;
                reply.body.peer.verify()?;
                ensure!(card_id(&reply.body.peer) == peer, "Response came from another person");
                participants(o, &reply.body.devices)?;
                ensure!(
                    !o.devices.is_empty() || !reply.body.devices.is_empty(),
                    "At least one linked device is required"
                );
                let digest = reply.digest(ACCEPT)?;
                ensure!(
                    row.receipt.as_ref().is_some_and(|r| r.body.consent == digest)
                        || (row.receipt.is_none() && fresh(o.expires)),
                    "Expired or replaced consent"
                );
                if !confirm {
                    return Ok(
                        json!({"step":"authorize","name":reply.body.peer.name,"devices":describe(&reply.body.devices),"ownDevices":describe(&o.devices)}),
                    );
                }
                if row.complete {
                    return self.share_status(Some(row));
                }
                if row.receipt.is_none() {
                    ensure!(
                        o.devices.iter().all(|device| device.still_linked(links)),
                        "A selected device was unlinked. Clear the request and choose devices again."
                    );
                    row.receipt = Some(Signed::issue(
                        Receipt { consent: digest, room: o.genesis.id().to_string() },
                        APPROVE,
                        &self.keys,
                    )?);
                    row.consent = Some(*reply);
                }
                self.save_shares(&shares)?;
                self.apply_share(&mut shares, &key, links)?;
            }
            Code::Receipt(receipt) => {
                let row = shares.rows.get_mut(&key).context("First approve the invitation in the original chat")?;
                let consent = row.consent.as_ref().context("No matching consent")?;
                let o = &row.offer.body;
                receipt.verify(APPROVE, peer)?;
                ensure!(
                    card_id(&o.owner) == peer
                        && receipt.body.room == o.genesis.id().to_string()
                        && receipt.body.consent == consent.digest(ACCEPT)?,
                    "Wrong final approval"
                );
                if !confirm {
                    return Ok(
                        json!({"step":"finish","name":o.owner.name,"devices":describe(&o.devices),"ownDevices":describe(&consent.body.devices)}),
                    );
                }
                if row.complete {
                    return self.share_status(Some(row));
                }
                if row.receipt.is_none() {
                    row.receipt = Some(receipt);
                    self.save_shares(&shares)?;
                }
                self.apply_share(&mut shares, &key, links)?;
            }
        }
        self.save_shares(&shares)?;
        self.share_status(shares.rows.get(&key))
    }

    fn share_status(&self, row: Option<&Share>) -> Result<Value> {
        let Some(s) = row else { return Ok(json!({"step":"none"})) };
        let owner = card_id(&s.offer.body.owner) == self.keys.sign_pk();
        let own = s.consent.as_ref().map(|v| &v.body);
        let devices = if owner { &s.offer.body.devices } else { &own.context("Missing local approval")?.devices };
        let (step, code) = match (&s.receipt, &s.consent) {
            (Some(r), _) if owner && s.complete => ("receipt", Some(Code::Receipt(r.clone()).encode()?)),
            (Some(_), _) if s.complete => ("linked", None),
            (Some(_), _) => ("pending", None),
            (None, Some(c)) => ("response", Some(Code::Response(Box::new(c.clone())).encode()?)),
            _ => ("offer", Some(Code::Offer(Box::new(s.offer.clone())).encode()?)),
        };
        Ok(json!({"step":step,"code":code,"conversation":s.receipt.as_ref().filter(|_|s.complete).map(|r|&r.body.room),
           "title":own.map(|v|title(&s.offer.body,v)),"devices":describe(devices)}))
    }

    fn apply_share(&self, shares: &mut Shares, key: &str, links: &Registry) -> Result<()> {
        let s = &shares.rows[key];
        if s.complete {
            return Ok(());
        }
        let o = &s.offer.body;
        let c = &s.consent.as_ref().context("Missing consent")?.body;
        let owner = card_id(&o.owner) == self.keys.sign_pk();
        let room = o.genesis.id();
        if owner && self.node.with_space(&room, |_| ()).is_err() {
            self.node.join_space(o.genesis.clone())?;
            self.use_reader_keys(&room);
        }
        self.store.check_writable()?;
        if !owner {
            ensure!(
                self.my_role(&room) == Some(Role::Admin),
                "Waiting for the new conversation to sync. Retry the final approval when both devices are online."
            );
            ensure!(self.direct_of(&room).is_none(), "The original private chat cannot be shared");
        }
        let selected = if owner { &o.devices } else { &c.devices };
        self.node.with_space(&room, |r| -> Result<()> {
            if owner && !r.is_member(&card_id(&c.peer)) {
                r.append(messages_feed(), ChatOp::Meta { title: Some(title(o, c)), direct: false }.encode())?;
                r.add_member(c.peer.keys.clone(), Role::Admin)?;
            }
            let certs = selected.iter().filter(|d| d.still_linked(links)).map(|d| d.certificate).collect::<Vec<_>>();
            if !certs.is_empty() {
                let feed = StreamId::named(StreamKind::Feed, "mycel.chat.linked-device-grants.v1");
                let proof = postcard::to_allocvec(&certs)?;
                if !r.feed(&feed).iter().any(|e| e.author == self.keys.sign_pk() && e.body == proof) {
                    r.append(feed, proof)?;
                }
            }
            for device in selected {
                let pk = card_id(&device.card);
                if device.still_linked(links) && !r.is_member(&pk) {
                    r.add_member(device.card.keys.clone(), Role::Writer)?;
                }
            }
            people::publish(r, s, self.keys.sign_pk(), links)?;
            self.store.flush_replica(r).map_err(anyhow::Error::msg)
        })??;
        self.touch(room);
        self.emit(Event::ConversationAdded { conversation: room.to_string() });
        shares.rows.get_mut(key).unwrap().complete = true;
        self.admit_linked_request(room)?;
        Ok(())
    }

    pub(super) fn retry_direct_share(&self, id: &str, links: &Registry) -> Result<Value> {
        let peer =
            self.direct_of(&parse_space(id)?).filter(|d| d.current).context("Open the original private chat")?.peer;
        let key = hex_id(&peer);
        let mut shares = self.shares()?;
        ensure!(shares.rows.get(&key).and_then(|s| s.receipt.as_ref()).is_some(), "No pending approval");
        self.apply_share(&mut shares, &key, links)?;
        self.save_shares(&shares)?;
        self.share_status(shares.rows.get(&key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::NetworkMode;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn local_reservation_protects_the_room_before_its_roster_arrives() {
        let home = tempfile::tempdir().unwrap();
        let open = |name: &str| Runtime::open(home.path().join(name), NetworkMode::Local, None);
        let (a, b, c) = (open("a").await.unwrap(), open("b").await.unwrap(), open("c").await.unwrap());
        a.add_contact(b.profile().contact_code_full).unwrap();
        a.add_contact(c.profile().contact_code_full).unwrap();
        let source = a.create_conversation(None, vec![b.profile().id]).unwrap().id;
        // Preload the inbox's negative cache before the reservation is saved.
        assert!(!a.reserved_private_room(parse_space(&source).unwrap()).unwrap());
        a.device_link_command("direct_share_offer", json!({"id":source,"devices":[]})).unwrap();
        let genesis = a.shares().unwrap().rows[&b.profile().id].offer.body.genesis.clone();
        let room = a.node.join_space(genesis).unwrap();
        assert!(a.reserved_private_room(room).unwrap());
        assert!(!a.conversation(room.to_string()).unwrap().can_invite_by_code);
        assert!(!a.node.with_space(&room, |r| Runtime::has_private_roster(r)).unwrap());
        assert!(a.add_members(room.to_string(), vec![c.profile().id]).is_err());
        assert!(a.device_link_command("link_offer", json!({"groups":[room.to_string()]})).is_err());
        assert!(!a.node.with_space(&room, |r| r.is_member(&c.keys.sign_pk())).unwrap());
        for rt in [a, b, c] {
            rt.shutdown().await.unwrap();
        }
    }
}
