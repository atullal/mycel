//! A separately signed permission on an existing, independently keyed pair.
//! Never mutate its original approval: group and continuation membership, and
//! their revocation, still refer to that exact certificate. All callers hold
//! device_link_lock. A v1 reader cannot decode these new code variants.
use super::*;

const KEY: &str = "device-history-upgrades-v2";
const PROPOSE: &str = "mycel/v2/device-link/upgrade/read-and-send";
const ACCEPT: &str = "mycel/v2/device-link/upgrade/accept";
const AUTHORIZE: &str = "mycel/v2/device-link/upgrade/authorize";

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Change {
    original: Hash32,
    from: SignPk,
    to: SignPk,
    nonce: [u8; 32],
    expires: u64,
}

// Each side signs the entire preceding step. In particular, a response
// or approval cannot be moved to another invitation or device generation.
type Request = Signed<Change>;
type Response = Signed<Request>;
type Grant = Signed<Response>;

#[derive(Clone, Serialize, Deserialize)]
pub(super) enum Step {
    Offer(Request),
    Response(Response),
    Receipt(Grant),
}

impl Step {
    fn request(&self) -> &Request {
        match self {
            Self::Offer(v) => v,
            Self::Response(v) => &v.body,
            Self::Receipt(v) => &v.body.body,
        }
    }

    fn result(&self) -> Result<Value> {
        let step = match self {
            Self::Offer(_) => "offer",
            Self::Response(_) => "response",
            Self::Receipt(_) => "receipt",
        };
        Ok(json!({"step":step,"code":Token::Upgrade(Box::new(self.clone())).code()?,
            "upgrade":true,"fullHistory":true,"expiresAt":self.request().body.expires}))
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Ledger {
    pending: Option<Step>,
    seen: BTreeMap<Hash32, u64>,
    approved: BTreeMap<Hash32, Grant>,
}

impl Link {
    // Expiry limits the original ceremony, not the resulting membership.
    fn group_certificate(&self, me: SignPk) -> Result<Hash32> {
        let offer = &self.pair.invitation;
        let owner = offer.body.owner;
        let companion = self.pair.response.body.card.keys.sign_pk;
        offer.verify(OFFER, owner)?;
        self.pair.response.validate(offer)?;
        self.approval.verify(RECEIPT, owner)?;
        ensure!(
            (if self.owner { owner } else { companion }) == me
                && self.approval.body.owner == owner
                && self.approval.body.companion == companion
                && self.approval.body.response == self.pair.response.digest(RESPONSE)?,
            "Device link does not match this installation"
        );
        self.approval.digest(RECEIPT)
    }
}

impl Change {
    fn check(&self, link: &Link, me: SignPk) -> Result<()> {
        let peer = link.peer();
        ensure!(
            link.state == LinkState::Linked
                && ((self.from == me && self.to == peer) || (self.to == me && self.from == peer))
                && self.original == link.group_certificate(me)?,
            "This approval belongs to a different device link"
        );
        Ok(())
    }
}

impl Ledger {
    fn save(&self, rt: &Runtime) -> Result<()> {
        rt.store.kv_batch_durable(vec![rt.seal_history(KEY.into(), self)?])
    }

    fn active(&self, link: &Link, me: SignPk) -> Result<Option<&Grant>> {
        if link.state != LinkState::Linked || self.approved.is_empty() {
            return Ok(None);
        }
        let Some(grant) = self.approved.get(&link.approval.digest(RECEIPT)?) else { return Ok(None) };
        let request = &grant.body.body;
        let change = &request.body;
        change.check(link, me)?;
        request.verify(PROPOSE, change.from)?;
        grant.body.verify(ACCEPT, change.to)?;
        grant.verify(AUTHORIZE, change.from)?;
        Ok(Some(grant))
    }

    pub(super) fn generation(&self, link: &Link, me: SignPk) -> Result<Option<Hash32>> {
        self.active(link, me)?.map(|g| g.digest(AUTHORIZE)).transpose()
    }

    fn may_retry(&self, rt: &Runtime, link: &Link) -> Result<bool> {
        let base = link.approval.digest(RECEIPT)?;
        Ok(link.state == LinkState::Linked
            && !rt.blocked.lock().contains(&link.peer())
            && self.pending.as_ref().is_none_or(|s| s.request().body.original != base))
    }

    pub(super) fn status(&self, link: &Link, rt: &Runtime) -> Result<(bool, bool)> {
        let me = rt.keys.sign_pk();
        let Some(grant) = self.active(link, me)? else { return Ok((false, false)) };
        let change = &grant.body.body.body;
        Ok((true, change.from == me && change.expires > now_ms() && self.may_retry(rt, link)?))
    }

    pub(super) fn retry(&self, link: &Link, rt: &Runtime) -> Result<Option<String>> {
        if !self.may_retry(rt, link)? {
            return Ok(None);
        }
        let me = rt.keys.sign_pk();
        if let Some(grant) = self.active(link, me)? {
            let change = &grant.body.body.body;
            return if change.from == me && change.expires > now_ms() {
                Token::Upgrade(Box::new(Step::Receipt(grant.clone()))).code().map(Some)
            } else {
                Ok(None)
            };
        }
        if link.owner { Token::Receipt(link.approval.clone()).code().map(Some) } else { Ok(None) }
    }

    pub(super) fn pending(&self) -> Result<Option<Value>> {
        self.pending.as_ref().map(Step::result).transpose()
    }

    pub(super) fn require_idle(&self) -> Result<()> {
        ensure!(self.pending.is_none(), "Complete or cancel the pending upgrade first");
        Ok(())
    }

    pub(super) fn cancel(&mut self, rt: &Runtime) -> Result<()> {
        if self.pending.take().is_some() {
            self.save(rt)?
        }
        Ok(())
    }

    pub(super) fn revoke(&mut self, rt: &Runtime, link: &Link) -> Result<()> {
        let original = link.approval.digest(RECEIPT)?;
        if let Some(grant) = self.approved.remove(&original) {
            let generation = grant.digest(AUTHORIZE)?;
            rt.clear_linked_outbox(link.peer(), generation)?;
            rt.clear_linked_history(link.peer(), generation)?;
            self.save(rt)?;
        }
        Ok(())
    }
}

impl Runtime {
    pub(super) fn upgrades(&self, state: &Registry) -> Result<Ledger> {
        let mut ledger: Ledger = self.read_history(KEY)?.unwrap_or_default();
        let now = now_ms();
        ledger.seen.retain(|_, expires| *expires > now);
        // A previous binary can revoke the original link without knowing
        // this ledger. Never redisplay or resume a code after that revocation.
        if let Some(step) = &ledger.pending {
            let change = &step.request().body;
            let me = self.keys.sign_pk();
            let peer = if change.from == me { change.to } else { change.from };
            if change.expires <= now
                || self.blocked.lock().contains(&peer)
                || state.devices.get(&hex_id(&peer)).is_none_or(|link| change.check(link, me).is_err())
            {
                ledger.pending = None;
                ledger.save(self)?;
            }
        }
        Ok(ledger)
    }

    pub(super) fn offer_upgrade(&self, state: &Registry, args: &Value) -> Result<Value> {
        ensure!(
            args["fullHistory"] == true && args["groups"].as_array().is_some_and(Vec::is_empty),
            "Review read and send access without adding groups"
        );
        ensure!(state.offered.is_none() && state.accepted.is_none(), "Complete or cancel the pending pairing first");
        let id = args["upgrade"].as_str().context("Choose a linked device")?;
        let link = state.devices.get(id).context("Unknown linked device")?;
        let me = self.keys.sign_pk();
        let mut ledger = self.upgrades(state)?;
        ledger.require_idle()?;
        ensure!(
            link.state == LinkState::Linked
                && !self.blocked.lock().contains(&link.peer())
                && !link.pair.invitation.full_history()
                && ledger.active(link, me)?.is_none(),
            "Choose an active group-only link"
        );
        let request = Signed::issue(
            Change {
                original: link.group_certificate(me)?,
                from: me,
                to: link.peer(),
                nonce: random(),
                expires: now_ms() + TEN_MINUTES,
            },
            PROPOSE,
            &self.keys,
        )?;
        let step = Step::Offer(request);
        let result = step.result()?;
        ledger.pending = Some(step);
        ledger.save(self)?;
        Ok(result)
    }

    pub(super) fn confirm_upgrade(&self, state: &Registry, step: Step, confirm: bool, consent: bool) -> Result<Value> {
        ensure!(!confirm || consent, "Review history sharing on both devices");
        ensure!(state.offered.is_none() && state.accepted.is_none(), "Complete or cancel the pending pairing first");
        let request = step.request();
        let change = &request.body;
        let me = self.keys.sign_pk();
        let (local, peer, stage) = match step {
            Step::Offer(_) => (change.to, change.from, "accept"),
            Step::Response(_) => (change.from, change.to, "authorize"),
            Step::Receipt(_) => (change.to, change.from, "finish"),
        };
        ensure!(me == local && !self.blocked.lock().contains(&peer), "This code is not for this device");
        let link = state.devices.get(&hex_id(&peer)).context("Unknown linked device")?;
        change.check(link, me)?;
        let now = now_ms();
        ensure!(
            change.expires > now && change.expires <= now + TEN_MINUTES + 60_000,
            "Device code expired or clocks disagree"
        );
        request.verify(PROPOSE, change.from)?;
        let digest = request.digest(PROPOSE)?;
        let mut ledger = self.upgrades(state)?;
        let preview = || {
            json!({"step":stage,"upgrade":true,"fullHistory":true,"groups":[],"expiresAt":change.expires,
            "id":hex_id(&peer),"name":link.name()})
        };
        let active = ledger.active(link, me)?;
        if let (Some(grant), Step::Response(response)) = (active, &step)
            && ledger.may_retry(self, link)?
            && grant.body.digest(ACCEPT)? == response.digest(ACCEPT)?
        {
            return if confirm { Step::Receipt(grant.clone()).result() } else { Ok(preview()) };
        }
        if let Some(previous) = active {
            // The peer may have cancelled or lost its final receipt. Only that
            // still-unupgraded side can initiate a fresh, reversed ceremony.
            // Never replace a grant with any imported or pending content.
            let generation = previous.digest(AUTHORIZE)?;
            ensure!(
                previous.body.body.body.from == me
                    && change.to == me
                    && self.history_cursor(peer, generation)?.is_none()
                    && self.pending_linked_texts(peer, generation)?.is_empty(),
                "This device already shares history"
            );
        }
        let grant = match &step {
            Step::Offer(offer) => {
                if let Some(Step::Response(saved)) = &ledger.pending
                    && saved.body.digest(PROPOSE)? == digest
                {
                    return if confirm { Step::Response(saved.clone()).result() } else { Ok(preview()) };
                }
                ledger.require_idle()?;
                ensure!(
                    !ledger.seen.contains_key(&digest) && ledger.seen.len() < 64,
                    "Invitation already used or too many invitations"
                );
                if !confirm {
                    return Ok(preview());
                }
                let response = Step::Response(Signed::issue(offer.clone(), ACCEPT, &self.keys)?);
                let result = response.result()?;
                // Retire any unused, unconfirmed prior approval atomically
                // with consent to the reversed exchange. Cancelling again
                // must leave a group-only side able to start over.
                ledger.approved.remove(&change.original);
                ledger.pending = Some(response);
                ledger.seen.insert(digest, change.expires);
                ledger.save(self)?;
                return Ok(result);
            }
            Step::Response(response) => {
                ensure!(
                    matches!(&ledger.pending, Some(Step::Offer(saved)) if saved.digest(PROPOSE)? == digest),
                    "No matching upgrade invitation"
                );
                response.verify(ACCEPT, change.to)?;
                if !confirm {
                    return Ok(preview());
                }
                Signed::issue(response.clone(), AUTHORIZE, &self.keys)?
            }
            Step::Receipt(grant) => {
                ensure!(
                    matches!(&ledger.pending, Some(Step::Response(saved)) if saved.digest(ACCEPT)? == grant.body.digest(ACCEPT)?),
                    "No matching upgrade approval"
                );
                grant.body.verify(ACCEPT, change.to)?;
                grant.verify(AUTHORIZE, change.from)?;
                if !confirm {
                    return Ok(preview());
                }
                grant.clone()
            }
        };
        let result = if me == change.from {
            Step::Receipt(grant.clone()).result()?
        } else {
            json!({"step":"linked","upgrade":true,"fullHistory":true})
        };
        ledger.approved.insert(change.original, grant);
        ledger.pending = None;
        ledger.save(self)?;
        self.emit(crate::api::Event::ContactsChanged);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::NetworkMode;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn code_scope_expiry_and_blocks_preserve_the_original_pair_bytes() {
        let root = tempfile::tempdir().unwrap();
        let open = |path: &str| Runtime::open(root.path().join(path), NetworkMode::Local, None);
        let (a, b) = (open("owner").await.unwrap(), open("companion").await.unwrap());
        let confirm = |rt: &Runtime, code: &Value, history| {
            rt.device_link_command("link_confirm", json!({"code":code["code"],"fullHistory":history}))
        };
        let offer = a.device_link_command("link_offer", json!({"groups":[]})).unwrap();
        let response = confirm(&b, &offer, false).unwrap();
        let receipt = confirm(&a, &response, false).unwrap();
        confirm(&b, &receipt, false).unwrap();
        let registry = |rt: &Runtime| rt.store.kv_get(SLOT).unwrap().unwrap();
        let original = [registry(&a), registry(&b)];
        let offer = b
            .device_link_command("link_offer", json!({"upgrade":a.profile().id,"groups":[],"fullHistory":true}))
            .unwrap();
        let Token::Upgrade(step) = Token::parse(offer["code"].as_str().unwrap()).unwrap() else { panic!() };
        let mut stale = step.request().body.clone();
        stale.expires = now_ms().saturating_sub(1);
        let expired = Step::Offer(Signed::issue(stale, PROPOSE, &b.keys).unwrap()).result().unwrap();
        assert!(confirm(&a, &expired, true).is_err());
        let mut wrong = step.request().clone();
        wrong.body.nonce[0] ^= 1;
        assert!(confirm(&a, &Step::Offer(wrong).result().unwrap(), true).is_err());
        a.set_peer_blocked(&b.profile().id, true).unwrap();
        assert!(confirm(&a, &offer, true).is_err());
        a.set_peer_blocked(&b.profile().id, false).unwrap();
        let consent = confirm(&a, &offer, true).unwrap();
        assert!(a.device_link_command("link_offer", json!({"groups":[]})).is_err());
        assert!(a.device_link_command("link_retry", json!({"id":b.profile().id})).unwrap()["code"].is_null());
        let upgrade = confirm(&b, &consent, true).unwrap();
        assert!(confirm(&a, &receipt, true).is_err());
        confirm(&a, &upgrade, true).unwrap();
        assert_eq!([registry(&a), registry(&b)], original);
        assert!(confirm(&a, &response, false).is_err());
        let generation = |rt: &Runtime| {
            let _guard = rt.device_link_lock.lock();
            rt.history_links().unwrap().first().map(|(_, g)| *g)
        };
        assert!(generation(&a).is_some());
        assert_eq!(generation(&a), generation(&b));
        b.set_peer_blocked(&a.profile().id, true).unwrap();
        assert!(generation(&b).is_none());
        assert!(b.device_link_command("link_retry", json!({"id":a.profile().id})).unwrap()["code"].is_null());
        assert!(confirm(&b, &consent, true).is_err());
        b.device_link_command("link_revoke", json!({"id":a.profile().id})).unwrap();
        assert!(b.read_history::<Ledger>(KEY).unwrap().unwrap().approved.is_empty());
        for rt in [a, b] {
            rt.shutdown().await.unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn both_devices_can_cancel_the_final_step_and_start_over() {
        let root = tempfile::tempdir().unwrap();
        let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, None);
        let (a, b) = (open("a").await.unwrap(), open("b").await.unwrap());
        let confirm = |rt: &Runtime, step: &Value, history| {
            rt.device_link_command("link_confirm", json!({"code":step["code"],"fullHistory":history}))
        };
        let original = a.device_link_command("link_offer", json!({"groups":[]})).unwrap();
        let response = confirm(&b, &original, false).unwrap();
        let receipt = confirm(&a, &response, false).unwrap();
        confirm(&b, &receipt, false).unwrap();
        for (sender, receiver, cancel) in [(&a, &b, true), (&b, &a, true), (&a, &b, false)] {
            let offer = sender
                .device_link_command(
                    "link_offer",
                    json!({"upgrade":receiver.profile().id,"groups":[],"fullHistory":true}),
                )
                .unwrap();
            let response = confirm(receiver, &offer, true).unwrap();
            let receipt = confirm(sender, &response, true).unwrap();
            if cancel {
                receiver.device_link_command("link_cancel", json!({})).unwrap();
                assert!(confirm(receiver, &receipt, true).is_err());
            } else {
                assert_eq!(confirm(receiver, &receipt, true).unwrap()["step"], "linked");
            }
        }
        for rt in [a, b] {
            assert_eq!(rt.device_link_command("link_devices", json!({})).unwrap()[0]["fullHistory"], true);
            rt.shutdown().await.unwrap();
        }
    }
}
