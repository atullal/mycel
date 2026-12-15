//! Membership-backed linking of independently keyed devices. The invitation, companion's
//! response and owner's receipt are approved locally. Direct chats are never converted.
use anyhow::{Context, Result, ensure};
use data_encoding::BASE32_NOPAD;
use mycel_crypto::{DeviceKeys, Hash32, Sig, SignPk, random};
use mycel_net::ContactCard;
use mycel_sync::Store;
use mycel_trust::Role;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

use super::contacts::{encode_contact_code_with_hints, parse_contact_code};
use super::{Runtime, hex_id, now_ms, parse_space};

mod direct;
pub(super) mod history;
pub(super) mod outbox;
pub(super) mod replication;
mod upgrade;
pub(super) use direct::PeopleCache;

const SLOT: &str = "native-device-links-v1";
const OFFER: &str = "mycel/v1/device-link/offer";
// The serialized registry remains readable across upgrades. The signature
// domain, not a mutable preference or a label in the UI, grants history access.
// An old client cannot validate an invitation with the new scope.
const HISTORY_OFFER: &str = "mycel/v2/device-link/offer-with-conversation-history";
const RESPONSE: &str = "mycel/v1/device-link/response";
const RECEIPT: &str = "mycel/v1/device-link/receipt";
const TEN_MINUTES: u64 = 600_000;
const MAX_DEVICES: usize = 24;
const MAX_GROUPS: usize = 12;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Signed<T> {
    pub(super) body: T,
    signature: Sig,
}

impl<T: Serialize> Signed<T> {
    pub(super) fn issue(body: T, context: &str, keys: &DeviceKeys) -> Result<Self> {
        let bytes = postcard::to_allocvec(&body)?;
        Ok(Self { body, signature: keys.sign(context, &[&bytes]) })
    }
    pub(super) fn verify(&self, context: &str, signer: SignPk) -> Result<()> {
        Ok(signer.verify(context, &[&postcard::to_allocvec(&self.body)?], &self.signature)?)
    }
    pub(super) fn digest(&self, context: &str) -> Result<Hash32> {
        Ok(Hash32::digest(context, &postcard::to_allocvec(self)?))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Group {
    id: String,
    title: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Invitation {
    owner: SignPk,
    name: String,
    compact: String,
    nonce: [u8; 32],
    expires: u64,
    groups: Vec<Group>,
}

impl Signed<Invitation> {
    fn full_history(&self) -> bool {
        self.verify(HISTORY_OFFER, self.body.owner).is_ok()
    }

    fn validate(&self) -> Result<()> {
        let b = &self.body;
        if !self.full_history() {
            self.verify(OFFER, b.owner)?;
        }
        let now = now_ms();
        ensure!(
            b.expires > now && b.expires <= now + TEN_MINUTES + 60_000,
            "Device invitation expired or clocks disagree"
        );
        ensure!(b.groups.len() <= MAX_GROUPS && b.name.chars().count() <= 64, "Invalid device invitation");
        ensure!(parse_contact_code(&b.compact)?.0.sign_pk() == b.owner, "Device identity mismatch");
        let mut distinct = BTreeSet::new();
        for group in &b.groups {
            parse_space(&group.id)?;
            ensure!(distinct.insert(&group.id) && group.title.chars().count() <= 80, "Invalid group selection");
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Response {
    offer: Hash32,
    card: ContactCard,
    compact: String,
}

impl Signed<Response> {
    fn validate(&self, offer: &Signed<Invitation>) -> Result<()> {
        let key = self.body.card.keys.sign_pk;
        self.body.card.verify()?;
        self.verify(RESPONSE, key)?;
        ensure!(
            key != offer.body.owner && self.body.offer == offer.digest(OFFER)?,
            "This response belongs to another invitation"
        );
        ensure!(
            self.body.card.name.chars().count() <= 64 && parse_contact_code(&self.body.compact)?.0.sign_pk() == key,
            "Invalid companion identity"
        );
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Approval {
    owner: SignPk,
    companion: SignPk,
    response: Hash32,
}

#[derive(Clone, Serialize, Deserialize)]
enum Token {
    Offer(Signed<Invitation>),
    Response(Box<Signed<Response>>),
    Receipt(Signed<Approval>),
    Upgrade(Box<upgrade::Step>),
}

impl Token {
    fn code(&self) -> Result<String> {
        Ok(format!("ML1-{}", BASE32_NOPAD.encode(&postcard::to_allocvec(self)?)))
    }
    fn parse(input: &str) -> Result<Self> {
        let code = input.trim();
        ensure!(code.len() <= 12_000, "Device code is too large");
        let bytes =
            BASE32_NOPAD.decode(code.strip_prefix("ML1-").context("Enter a Mycel device-link code")?.as_bytes())?;
        let (token, tail) = postcard::take_from_bytes(&bytes)?;
        ensure!(tail.is_empty(), "Invalid device code");
        Ok(token)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Pair {
    invitation: Signed<Invitation>,
    response: Signed<Response>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum LinkState {
    Granting,
    Linked,
    Revoking,
    Revoked,
}

#[derive(Clone, Serialize, Deserialize)]
struct Link {
    pair: Pair,
    approval: Signed<Approval>,
    owner: bool,
    state: LinkState,
    remaining: Vec<String>,
}

impl Link {
    fn peer(&self) -> SignPk {
        if self.owner { self.approval.body.companion } else { self.approval.body.owner }
    }
    fn name(&self) -> &str {
        if self.owner { &self.pair.response.body.card.name } else { &self.pair.invitation.body.name }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Registry {
    offered: Option<Signed<Invitation>>,
    accepted: Option<Pair>,
    // Retained only through invitation expiry, to reject repeated or cancelled ceremonies.
    seen: BTreeMap<Hash32, u64>,
    devices: BTreeMap<String, Link>,
}

impl Runtime {
    pub(super) fn admit_linked_request(&self, space: mycel_trust::SpaceId) -> Result<()> {
        let Some(inviter) = self.requests.lock().get(&space).copied() else { return Ok(()) };
        if self.arriving.lock().contains(&space)
            || self.hidden.lock().contains(&space)
            || self.blocked.lock().contains(&inviter)
            || !self.my_role(&space).is_some_and(Role::can_write)
        {
            return Ok(());
        }
        let links: Registry = self.store.kv_decode(SLOT)?.unwrap_or_default();
        let id = space.to_string();
        let selected = links.devices.values().filter(|v| !v.owner && v.state == LinkState::Linked).any(|v| {
            !self.blocked.lock().contains(&v.approval.body.owner)
                && v.pair.invitation.body.groups.iter().any(|g| g.id == id)
        });
        if selected || self.approved_continuation_request(&space, &links)? {
            self.allow_request_if_present(id, false)?;
        }
        Ok(())
    }

    pub(super) fn admit_pending_device_requests(&self) {
        let pending = self.requests.lock().keys().copied().collect::<Vec<_>>();
        for space in pending {
            let _ = self.admit_linked_request(space);
        }
    }

    fn save_links(&self, state: &Registry) -> Result<()> {
        self.store.kv_batch_durable(vec![(SLOT.into(), Some(postcard::to_allocvec(state)?))])
    }

    /// Caller holds device_link_lock. Require the complete signed chain,
    /// including this installation's own key. Invitation expiry constrains
    /// pairing only. Every later transfer checks revocation and blocks.
    pub(super) fn history_links(&self) -> Result<Vec<(SignPk, Hash32)>> {
        if self.keeper {
            return Ok(Vec::new());
        }
        let state: Registry = self.store.kv_decode(SLOT)?.unwrap_or_default();
        let me = self.keys.sign_pk();
        if state.devices.is_empty() {
            return Ok(Vec::new());
        }
        let mut result = Vec::new();
        let upgrades = self.upgrades(&state)?;
        for link in state.devices.values() {
            let pair = &link.pair;
            let receipt = &link.approval;
            if link.state != LinkState::Linked || self.blocked.lock().contains(&link.peer()) {
                continue;
            }
            if !pair.invitation.full_history() {
                if let Some(generation) = upgrades.generation(link, me)? {
                    result.push((link.peer(), generation));
                }
                continue;
            }
            let owner = pair.invitation.body.owner;
            let companion = pair.response.body.card.keys.sign_pk;
            if (if link.owner { owner } else { companion }) != me
                || receipt.body.owner != owner
                || receipt.body.companion != companion
                || pair.response.validate(&pair.invitation).is_err()
                || receipt.verify(RECEIPT, owner).is_err()
                || receipt.body.response != pair.response.digest(RESPONSE)?
            {
                continue;
            }
            result.push((link.peer(), receipt.digest(RECEIPT)?));
        }
        Ok(result)
    }

    pub fn device_link_command(&self, command: &str, args: Value) -> Result<Value> {
        ensure!(!self.keeper, "This device cannot link a companion");
        let _lock = self.device_link_lock.lock();
        let mut state: Registry = self.store.kv_decode(SLOT)?.unwrap_or_default();
        let now = now_ms();
        state.seen.retain(|_, expiry| *expiry > now);
        state.offered = state.offered.filter(|v| v.body.expires > now);
        state.accepted = state.accepted.filter(|v| v.invitation.body.expires > now);
        match command {
            "direct_share_retry" => {
                self.retry_direct_share(args["id"].as_str().context("Choose the original chat")?, &state)
            }
            "direct_share_state"
            | "direct_share_offer"
            | "direct_share_preview"
            | "direct_share_confirm"
            | "direct_share_clear" => self.direct_share(command, args, &state),
            "link_offer" if args.get("upgrade").is_some() => self.offer_upgrade(&state, &args),
            "link_offer" => {
                self.upgrades(&state)?.require_idle()?;
                self.create_device_offer(&mut state, args)
            }
            "link_devices" => {
                let mut rooms = self.shared_device_rooms()?;
                let upgrades = self.upgrades(&state)?;
                let mut devices = Vec::new();
                for link in state.devices.values().filter(|v| v.state != LinkState::Revoked) {
                    let mut groups = link.pair.invitation.body.groups.clone();
                    if link.owner {
                        groups.extend(rooms.remove(&link.approval.digest(RECEIPT)?).unwrap_or_default());
                    } else {
                        groups.extend(self.received_shared_rooms(link)?);
                    }
                    let (upgraded, retry) = upgrades.status(link, self)?;
                    devices.push(json!({"id":hex_id(&link.peer()),"name":link.name(),"role":if link.owner {"companion"} else {"owner"},
                        "fullHistory":upgraded || link.pair.invitation.full_history(),"upgraded":upgraded,
                        "canRetryUpgrade":retry,"state":link.state,"groups":groups,"remaining":link.remaining}));
                }
                Ok(Value::Array(devices))
            }
            "link_pending" => {
                if let Some(saved) = self.upgrades(&state)?.pending()? {
                    Ok(saved)
                } else if let Some(pair) = state.accepted {
                    Ok(json!({"step":"response","code":Token::Response(Box::new(pair.response)).code()?}))
                } else if let Some(offer) = state.offered {
                    Ok(json!({"step":"offer","code":Token::Offer(offer).code()?}))
                } else {
                    Ok(json!({"step":"none"}))
                }
            }
            "link_cancel" => {
                self.upgrades(&state)?.cancel(self)?;
                if state.offered.is_none() && state.accepted.is_none() {
                    return Ok(json!(true));
                }
                state.offered = None;
                state.accepted = None;
                self.save_links(&state)?;
                Ok(json!(true))
            }
            "link_revoke" | "link_retry" => {
                let id = args["id"].as_str().context("Choose a linked device")?;
                let record = state.devices.get_mut(id).context("Unknown linked device")?;
                if command == "link_revoke" && !matches!(record.state, LinkState::Revoked | LinkState::Revoking) {
                    record.state = LinkState::Revoking;
                    let mut groups = record.pair.invitation.body.groups.clone();
                    if record.owner {
                        groups.extend(
                            self.shared_device_rooms()?.remove(&record.approval.digest(RECEIPT)?).unwrap_or_default(),
                        );
                    } else {
                        groups.extend(self.received_shared_rooms(record)?);
                    }
                    record.remaining = groups.into_iter().map(|g| g.id).collect::<BTreeSet<_>>().into_iter().collect();
                    self.save_links(&state)?;
                    self.emit(crate::api::Event::ContactsChanged);
                }
                let record = &state.devices[id];
                let mut upgrades = self.upgrades(&state)?;
                if matches!(record.state, LinkState::Revoking | LinkState::Revoked) {
                    upgrades.revoke(self, record)?;
                    if record.pair.invitation.full_history() {
                        self.clear_linked_outbox(record.peer(), record.approval.digest(RECEIPT)?)?;
                        self.clear_linked_history(record.peer(), record.approval.digest(RECEIPT)?)?;
                    }
                }
                self.apply_link(&mut state, id)?;
                let record = &state.devices[id];
                let mut rooms = record.pair.invitation.body.groups.clone();
                if record.owner {
                    rooms.extend(
                        self.shared_device_rooms()?.remove(&record.approval.digest(RECEIPT)?).unwrap_or_default(),
                    );
                } else {
                    rooms.extend(self.received_shared_rooms(record)?);
                }
                Ok(json!({"state":record.state, "remaining":rooms.iter()
                    .filter(|g| record.remaining.contains(&g.id)).collect::<Vec<_>>(),
                    "code":upgrades.retry(record,self)?}))
            }
            "link_preview" | "link_confirm" => {
                let confirm = command == "link_confirm";
                let token = Token::parse(args["code"].as_str().context("Enter a device code")?)?;
                if confirm && !matches!(&token, Token::Upgrade(_)) {
                    self.upgrades(&state)?.require_idle()?;
                }
                if confirm {
                    let offer = match &token {
                        Token::Offer(offer) => Some(offer),
                        Token::Response(response) => {
                            let peer = hex_id(&response.body.card.keys.sign_pk);
                            state
                                .devices
                                .get(&peer)
                                .filter(|v| v.owner && v.state != LinkState::Revoked)
                                .map(|v| &v.pair.invitation)
                                .or(state.offered.as_ref())
                        }
                        Token::Receipt(_) => state.accepted.as_ref().map(|p| &p.invitation),
                        Token::Upgrade(_) => None,
                    };
                    if let Some(offer) = offer {
                        ensure!(
                            offer.full_history() == (args["fullHistory"] == true),
                            "Review the history sharing choice on both devices before linking"
                        );
                    }
                }
                match token {
                    Token::Offer(offer) => self.receive_device_offer(&mut state, offer, confirm),
                    Token::Response(response) => self.authorize_device(&mut state, *response, confirm),
                    Token::Receipt(receipt) => self.finish_device_link(&mut state, receipt, confirm),
                    Token::Upgrade(step) => self.confirm_upgrade(&state, *step, confirm, args["fullHistory"] == true),
                }
            }
            _ => anyhow::bail!("Unknown device action"),
        }
    }

    fn device_group(&self, id: &str) -> Result<crate::api::ConversationSummary> {
        let space = parse_space(id)?;
        let chat = self.conversation(id.to_owned())?;
        ensure!(
            chat.can_invite_by_code && self.admitted(&space) && !self.reserved_private_room(space)?,
            "Only ordinary groups you administer can be shared"
        );
        Ok(chat)
    }

    fn create_device_offer(&self, state: &mut Registry, args: Value) -> Result<Value> {
        ensure!(state.accepted.is_none() && state.offered.is_none(), "Complete or cancel the pending pairing first");
        let ids: Vec<String> = serde_json::from_value(args["groups"].clone()).context("Choose groups to share")?;
        ensure!(ids.len() <= MAX_GROUPS, "Choose at most {MAX_GROUPS} groups");
        let mut distinct = BTreeSet::new();
        let mut groups = Vec::new();
        for id in ids {
            let chat = self.device_group(&id)?;
            ensure!(distinct.insert(chat.id.clone()), "A group was selected twice");
            groups.push(Group { id: chat.id, title: chat.title.chars().take(80).collect() });
        }
        let profile = self.profile();
        let offer = Signed::issue(
            Invitation {
                owner: self.keys.sign_pk(),
                name: profile.name.chars().take(64).collect(),
                compact: profile.compact_code,
                nonce: random(),
                expires: now_ms() + TEN_MINUTES,
                groups,
            },
            if args["fullHistory"] == true { HISTORY_OFFER } else { OFFER },
            &self.keys,
        )?;
        state.offered = Some(offer.clone());
        self.save_links(state)?;
        Ok(json!({"code":Token::Offer(offer).code()?}))
    }

    fn receive_device_offer(&self, state: &mut Registry, offer: Signed<Invitation>, confirm: bool) -> Result<Value> {
        offer.validate()?;
        let b = &offer.body;
        ensure!(b.owner != self.keys.sign_pk(), "Scan this code on the other device");
        let digest = offer.digest(OFFER)?;
        let id = hex_id(&b.owner);
        ensure!(state.devices.get(&id).is_none_or(|v| v.state == LinkState::Revoked), "Device is already linked");
        let previous = state.accepted.as_ref().filter(|p| p.response.body.offer == digest);
        ensure!(previous.is_some() || !state.seen.contains_key(&digest), "Device invitation was already used");
        if !confirm {
            return Ok(preview("accept", &b.name, b.owner, &offer));
        }
        if let Some(pair) = previous {
            return Ok(json!({"step":"response","code":Token::Response(Box::new(pair.response.clone())).code()?}));
        }
        ensure!(
            state.devices.values().filter(|v| v.state != LinkState::Revoked).count() < MAX_DEVICES,
            "Too many linked devices"
        );
        ensure!(state.accepted.is_none() && state.offered.is_none(), "Complete or cancel the pending pairing first");
        ensure!(state.seen.len() < 64, "Too many recent device invitations");
        let response = Signed::issue(
            Response { offer: digest, card: self.node.card(), compact: self.profile().compact_code },
            RESPONSE,
            &self.keys,
        )?;
        state.seen.insert(digest, b.expires);
        state.accepted = Some(Pair { invitation: offer, response: response.clone() });
        self.save_links(state)?;
        Ok(json!({"step":"response","code":Token::Response(Box::new(response)).code()?}))
    }

    fn authorize_device(&self, state: &mut Registry, response: Signed<Response>, confirm: bool) -> Result<Value> {
        let peer = response.body.card.keys.sign_pk;
        let id = hex_id(&peer);
        let digest = response.digest(RESPONSE)?;
        if let Some(existing) = state.devices.get(&id).filter(|v| {
            v.owner && v.state != LinkState::Revoked && v.pair.response.digest(RESPONSE).ok() == Some(digest)
        }) {
            ensure!(existing.state != LinkState::Revoking, "Device access is being revoked");
            ensure!(
                self.upgrades(state)?.generation(existing, self.keys.sign_pk())?.is_none(),
                "This pairing was already upgraded"
            );
            if !confirm {
                return Ok(preview("authorize", existing.name(), peer, &existing.pair.invitation));
            }
            self.apply_link(state, &id)?;
            return Self::receipt_result(&state.devices[&id]);
        }
        let offer =
            state.offered.as_ref().context("This invitation expired, was replaced, or was already used")?.clone();
        offer.validate()?;
        ensure!(offer.body.owner == self.keys.sign_pk(), "Wrong owner");
        response.validate(&offer)?;
        ensure!(state.devices.get(&id).is_none_or(|v| v.state == LinkState::Revoked), "Device is already linked");
        if !confirm {
            return Ok(preview("authorize", &response.body.card.name, peer, &offer));
        }
        ensure!(
            state.devices.values().filter(|v| v.state != LinkState::Revoked).count() < MAX_DEVICES,
            "Too many linked devices"
        );
        for group in &offer.body.groups {
            let chat = self.device_group(&group.id)?;
            ensure!(!chat.members.iter().any(|m| m.id == id), "This device already belongs to a selected group");
        }
        let approval = Signed::issue(
            Approval { owner: self.keys.sign_pk(), companion: peer, response: response.digest(RESPONSE)? },
            RECEIPT,
            &self.keys,
        )?;
        let remaining = offer.body.groups.iter().map(|g| g.id.clone()).collect();
        state.devices.retain(|_, v| v.state != LinkState::Revoked);
        state.devices.insert(
            id.clone(),
            Link {
                pair: Pair { invitation: offer, response },
                approval,
                owner: true,
                state: LinkState::Granting,
                remaining,
            },
        );
        state.offered = None;
        self.save_links(state)?;
        self.apply_link(state, &id)?;
        Self::receipt_result(&state.devices[&id])
    }

    fn receipt_result(record: &Link) -> Result<Value> {
        ensure!(
            record.state == LinkState::Linked,
            "Some group changes are pending. Retry from Linked devices, or revoke this device."
        );
        Ok(json!({"step":"receipt","code":Token::Receipt(record.approval.clone()).code()?}))
    }

    fn finish_device_link(&self, state: &mut Registry, receipt: Signed<Approval>, confirm: bool) -> Result<Value> {
        let b = &receipt.body;
        receipt.verify(RECEIPT, b.owner)?;
        ensure!(b.companion == self.keys.sign_pk(), "Receipt is for a different device");
        let id = hex_id(&b.owner);
        let pair = state.accepted.as_ref().context("No active device request")?;
        pair.invitation.validate()?;
        ensure!(
            pair.invitation.body.owner == b.owner && pair.response.digest(RESPONSE)? == b.response,
            "Receipt does not match your request"
        );
        if !confirm {
            return Ok(preview("finish", &pair.invitation.body.name, b.owner, &pair.invitation));
        }
        if pair.invitation.full_history() {
            let (_, hints) = parse_contact_code(&pair.invitation.body.compact)?;
            self.remember_peer_hints(b.owner, &hints);
        } else {
            self.add_contact(pair.invitation.body.compact.clone())?;
        }
        self.store.flush()?;
        let pair = state.accepted.take().expect("checked pending request");
        state.devices.retain(|_, v| v.state != LinkState::Revoked);
        state
            .devices
            .insert(id, Link { pair, approval: receipt, owner: false, state: LinkState::Linked, remaining: vec![] });
        self.save_links(state)?;
        self.admit_pending_device_requests();
        Ok(json!({"step":"linked"}))
    }

    // A durable intent precedes each actual membership change. Rechecking the group on retry
    // handles a crash between updating its membership graph and advancing this local journal.
    fn apply_link(&self, state: &mut Registry, id: &str) -> Result<()> {
        let record = state.devices[id].clone();
        let grant = record.state == LinkState::Granting;
        if !grant && record.state != LinkState::Revoking {
            return Ok(());
        }
        if grant {
            let response = &record.pair.response.body;
            let (_, hints) = parse_contact_code(&response.compact)?;
            // Device linking has its own authenticated registry. Do not
            // subscribe to or publish a second contact card for an owned device.
            if record.pair.invitation.full_history() {
                self.remember_peer_hints(response.card.keys.sign_pk, &hints);
            } else {
                let hints = hints.iter().map(ToString::to_string).collect::<Vec<_>>();
                self.add_contact(encode_contact_code_with_hints(&response.card, &hints))?;
            }
        }
        let peer = record.approval.body.companion;
        for id_group in &record.remaining {
            let space = parse_space(id_group)?;
            let apply = self.node.with_space(&space, |r| -> Result<()> {
                if grant && !r.is_member(&peer) {
                    // A retry can resume an intent saved by an older client.
                    self.require_ordinary_group(r)?;
                    r.add_member(record.pair.response.body.card.keys.clone(), Role::Writer)?;
                } else if !grant && r.is_member(&peer) {
                    if record.owner {
                        r.remove_member(peer)?;
                    } else {
                        r.leave()?;
                    }
                }
                self.store.flush_replica(r).map_err(anyhow::Error::msg)
            });
            if !matches!(apply, Ok(Ok(()))) {
                continue;
            }
            self.touch(space);
            state.devices.get_mut(id).unwrap().remaining.retain(|g| g != id_group);
            self.save_links(state)?;
        }
        let row = state.devices.get_mut(id).unwrap();
        if row.remaining.is_empty() {
            row.state = if grant { LinkState::Linked } else { LinkState::Revoked };
            self.save_links(state)?;
        }
        Ok(())
    }
}

fn preview(step: &str, name: &str, peer: SignPk, offer: &Signed<Invitation>) -> Value {
    json!({"step":step,"name":name,"id":hex_id(&peer),"fullHistory":offer.full_history(),"groups":offer.body.groups,"expiresAt":offer.body.expires})
}
