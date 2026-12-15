//! Two scans, no bearer grants. An invitation identifies the issuing admin
//! and a group. A response binds the applicant's writer keys to that exact
//! signed invitation. Only an explicit approval on the issuing device can
//! append the ordinary membership op (including access to prior epochs).
//!
//! No pending approval is written to disk. This deliberately invalidates
//! every outstanding invitation on restart, even after restoring a backup.
use super::device_link::Signed;
use super::{ContactStub, Runtime, encode_short_contact_code, hex_id, now_ms, parse_contact_code, parse_space};
use anyhow::{Context, Result, ensure};
use data_encoding::{BASE32_NOPAD, BASE64URL_NOPAD};
use mycel_crypto::{Hash32, MemberKeys, SignPk, random};
use mycel_sync::Store;
use mycel_trust::{Role, SpaceId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const OFFER: &str = "mycel/v1/group-invite/offer";
const RESPONSE: &str = "mycel/v1/group-invite/response";
const TTL: Duration = Duration::from_secs(600);
const LIMIT: usize = 12;
const MAX_OPEN: usize = 16;
const MAX_CODE: usize = 2300; // One QR at error correction M, including full X-Wing public keys.

#[derive(Serialize, Deserialize)]
struct Offer {
    group: SpaceId,
    title: String,
    admin: ContactStub,
    nonce: [u8; 32],
    expires: u64,
}

#[derive(Serialize, Deserialize)]
struct Response {
    offer: Hash32,
    keys: MemberKeys,
    name: String,
    // A single route back to the applicant is shared only on the response.
    hint: Option<SocketAddr>,
}

struct Open {
    group: SpaceId,
    title: String,
    expires: u64,
    issued: Instant,
    approved: BTreeSet<SignPk>,
}

#[derive(Default)]
pub(super) struct Pending(BTreeMap<Hash32, Open>);

impl Pending {
    fn prune(&mut self) {
        self.prune_at(now_ms(), Instant::now());
    }

    fn prune_at(&mut self, wall_ms: u64, now: Instant) {
        self.0.retain(|_, v| v.expires > wall_ms && now.duration_since(v.issued) < TTL && v.approved.len() < LIMIT);
    }
}

fn encode(prefix: &str, token: &impl Serialize) -> Result<String> {
    let code = format!("{prefix}{}", BASE64URL_NOPAD.encode(&postcard::to_allocvec(token)?));
    ensure!(code.len() <= MAX_CODE, "Group code is too large");
    Ok(code)
}

fn decode<T: DeserializeOwned>(input: &str, prefix: &str) -> Result<T> {
    let code = input.trim();
    ensure!(code.len() <= MAX_CODE, "Group code is too large");
    let payload = code.strip_prefix(prefix).context("Choose the correct Mycel group code")?;
    let bytes = BASE64URL_NOPAD.decode(payload.as_bytes()).context("Invalid group code")?;
    let (token, tail) = postcard::take_from_bytes(&bytes).context("Incomplete group code")?;
    ensure!(tail.is_empty(), "Invalid group code");
    Ok(token)
}

fn reference(id: Hash32) -> String {
    BASE32_NOPAD.encode(&id.0[..4])[..6].to_string()
}

// Keep a sender's nickname or title from controlling adjacent confirmation labels.
fn label(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect()
}

impl Runtime {
    fn invitation_title(&self, group: SpaceId) -> Result<String> {
        ensure!(
            self.admitted(&group)
                && self.conversation(group.to_string())?.can_invite_by_code
                && self.direct_of(&group).is_none()
                && !self.reserved_private_room(group)?,
            "Only an active group admin can invite people"
        );
        // Unnamed groups display a list of members locally. Never export it.
        let view = self.view(&group)?;
        Ok(label(view.title.as_deref().unwrap_or("Group chat")).chars().take(80).collect())
    }

    pub fn create_group_invite(&self, id: &str) -> Result<Value> {
        let group = parse_space(id)?;
        let title = self.invitation_title(group)?;
        let mut pending = self.group_invites.lock();
        pending.prune();
        ensure!(
            pending.0.len() < MAX_OPEN || pending.0.values().any(|v| v.group == group),
            "Too many open group invitations"
        );
        let expires = now_ms() + TTL.as_millis() as u64;
        let token = Signed::issue(
            Offer {
                group,
                title: title.clone(),
                admin: ContactStub::new(&self.keys, &self.name.lock()),
                nonce: random(),
                expires,
            },
            OFFER,
            &self.keys,
        )?;
        let digest = token.digest(OFFER)?;
        let code = encode("MG1-", &token)?;
        pending.0.retain(|_, entry| entry.group != group);
        pending.0.insert(
            digest,
            Open { group, title: title.clone(), expires, issued: Instant::now(), approved: BTreeSet::new() },
        );
        Ok(json!({"code":code, "title":title, "expiresAt":expires, "reference":reference(digest)}))
    }

    pub fn revoke_group_invite(&self, id: &str) -> Result<()> {
        let group = parse_space(id)?;
        self.group_invites.lock().0.retain(|_, entry| entry.group != group);
        Ok(())
    }

    fn check_group_peer(&self, peer: SignPk) -> Result<()> {
        ensure!(!self.keeper, "This device cannot join group chats");
        ensure!(peer != self.keys.sign_pk(), "Show this code to the other person");
        ensure!(!self.blocked.lock().contains(&peer), "This person is blocked");
        Ok(())
    }

    fn read_offer(&self, code: &str) -> Result<Signed<Offer>> {
        let offer: Signed<Offer> = decode(code, "MG1-")?;
        let b = &offer.body;
        b.admin.verify().context("Invalid admin contact")?;
        offer.verify(OFFER, b.admin.sign_pk).context("Invalid group invitation signature")?;
        self.check_group_peer(b.admin.sign_pk)?;
        ensure!(b.title.chars().count() <= 80, "Invalid group name");
        let now = now_ms();
        ensure!(
            b.expires > now && b.expires <= now + TTL.as_millis() as u64 + 60_000,
            "Group invitation expired or clocks disagree"
        );
        ensure!(self.my_role(&b.group).is_none(), "You are already in this group");
        Ok(offer)
    }

    pub fn preview_group_invite(&self, code: &str) -> Result<Value> {
        if code.trim().starts_with("MG1-") {
            let token = self.read_offer(code)?;
            let b = &token.body;
            return Ok(json!({"step":"respond", "title":label(&b.title), "groupId":b.group.to_string(),
                "name":label(&b.admin.name), "id":hex_id(&b.admin.sign_pk), "expiresAt":b.expires,
                "reference":reference(token.digest(OFFER)?)}));
        }
        self.review_response(code, false)
    }

    pub fn respond_group_invite(&self, code: &str) -> Result<Value> {
        let offer = self.read_offer(code)?;
        let profile = self.profile();
        let hint = parse_contact_code(&profile.compact_code)?.1.into_iter().next();
        let response = Signed::issue(
            Response {
                offer: offer.digest(OFFER)?,
                keys: self.keys.public(),
                name: profile.name.chars().take(64).collect(),
                hint,
            },
            RESPONSE,
            &self.keys,
        )?;
        let code = encode("MR1-", &response)?;
        self.add_contact(encode_short_contact_code(&offer.body.admin, &[]))?;
        Ok(json!({"code":code, "title":label(&offer.body.title), "expiresAt":offer.body.expires,
            "reference":reference(response.digest(RESPONSE)?)}))
    }

    pub fn approve_group_invite(&self, code: &str) -> Result<Value> {
        self.review_response(code, true)
    }

    fn review_response(&self, code: &str, approve: bool) -> Result<Value> {
        let response: Signed<Response> = decode(code, "MR1-")?;
        let b = &response.body;
        let peer = b.keys.sign_pk;
        response.verify(RESPONSE, peer).context("Invalid group response signature")?;
        b.keys.verify_binding().context("Invalid device keys")?;
        ensure!(b.name.chars().count() <= 64, "Invalid contact name");
        self.check_group_peer(peer)?;

        // Serialize approval with revocation and replacement. Revalidate the
        // group, applicant and expiry on approval even after a valid preview.
        let mut pending = self.group_invites.lock();
        pending.prune();
        let active = pending.0.get_mut(&b.offer).context("Group invitation expired, closed or from another device")?;
        let group = active.group;
        ensure!(!active.approved.contains(&peer), "This response has already been used");
        ensure!(self.invitation_title(group)? == active.title, "Group renamed. Create a new invitation");
        ensure!(!self.node.with_space(&group, |r| r.is_member(&peer))?, "Already a group member");
        if !approve {
            return Ok(json!({"step":"approve", "title":active.title, "groupId":group.to_string(),
                "name":label(&b.name), "id":hex_id(&peer), "expiresAt":active.expires,
                "reference":reference(response.digest(RESPONSE)?)}));
        }
        self.store.check_writable()?;
        self.node.with_space(&group, |r| -> Result<()> {
            ensure!(
                r.my_role() == Some(Role::Admin) && !Self::has_private_roster(r),
                "You no longer administer this group"
            );
            ensure!(!r.is_member(&peer), "Already a group member");
            ensure!(!self.blocked.lock().contains(&peer), "This person is blocked");
            ensure!(active.expires > now_ms() && active.issued.elapsed() < TTL, "Group invitation expired");
            r.add_member(b.keys.clone(), Role::Writer)?;
            active.approved.insert(peer);
            self.store.flush_replica(r).map_err(anyhow::Error::msg)
        })??;
        drop(pending);
        self.remember_peer_hints(peer, b.hint.as_slice());
        self.remember(b.keys.clone(), b.name.clone())?;
        self.touch(group);
        Ok(json!({"id":group.to_string()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mycel_crypto::DeviceKeys;

    #[test]
    fn expiry_enforced_on_wall_and_monotonic_clocks_and_after_last_approval() {
        // Advance the clock instead of assuming the host has been up for ten minutes.
        let issued = Instant::now();
        let wall_ms = 1_000_000;
        let mut pending = Pending::default();
        for i in 0..4 {
            let group = Hash32([i; 32]);
            let mut open = Open {
                group,
                title: "Group".into(),
                expires: wall_ms + 1,
                issued: issued + Duration::from_millis(1),
                approved: BTreeSet::new(),
            };
            match i {
                0 => open.expires = wall_ms,
                1 => open.issued = issued,
                2 => open.approved.extend((0..LIMIT).map(|n| SignPk([n as u8; 32]))),
                _ => (),
            }
            pending.0.insert(group, open);
        }
        pending.prune_at(wall_ms, issued + TTL);
        assert_eq!(pending.0.len(), 1);
        assert!(pending.0.contains_key(&Hash32([3; 32])));
        // Rolling the wall clock back cannot prolong the remaining grant.
        pending.prune_at(wall_ms - 1, issued + TTL + Duration::from_millis(1));
        assert!(pending.0.is_empty());
    }

    #[test]
    fn response_fits_one_qr_even_with_a_long_name_and_ipv6() {
        let keys = DeviceKeys::generate();
        let response = Signed::issue(
            Response {
                offer: Hash32([9; 32]),
                keys: keys.public(),
                name: "🍄".repeat(64),
                hint: Some("[2001:db8::1]:65535".parse().unwrap()),
            },
            RESPONSE,
            &keys,
        )
        .unwrap();
        let code = encode("MR1-", &response).unwrap();
        let decoded: Signed<Response> = decode(&code, "MR1-").unwrap();
        decoded.verify(RESPONSE, keys.sign_pk()).unwrap();
        assert!(decoded.verify(OFFER, keys.sign_pk()).is_err());
        assert_eq!(decoded.body.hint, response.body.hint);
        assert_eq!(decoded.body.name, response.body.name);
    }
}
