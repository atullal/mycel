//! A device owner may choose one private keeper for chats they administer.
//! Journal the signed grant before publication so a crash cannot make an
//! automatically added membership indistinguishable from a manual one.
use anyhow::{Context, Result, ensure};
use mycel_crypto::{MemberKeys, SignPk};
use mycel_net::ContactCard;
use mycel_sync::Replica;
use mycel_trust::{Action, Role, SignedOp, SpaceId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::{Runtime, decode_contact_code_with_hints, hex_id};
use crate::store::{DbStore, StoredSpace};

const SLOT: &str = "automatic-keeper-v1";

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct KeeperPlan {
    target: Option<ContactCard>,
    grants: BTreeMap<SpaceId, SignedOp>,
    // Explicit manual decisions outlive automatic reconciliation for this keeper.
    excluded: BTreeSet<SpaceId>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeeperPreferences {
    enabled: bool,
    keeper_id: Option<String>,
    keeper_name: Option<String>,
    managed_conversations: usize,
    pending_removals: usize,
}

impl KeeperPlan {
    pub(super) fn load(store: &DbStore) -> Result<Self> {
        let value = store.kv_decode::<Self>(SLOT)?.unwrap_or_default();
        for (space, grant) in &value.grants {
            grant.verify_standalone()?;
            ensure!(
                grant.op.space == Some(*space) && grant_peer(grant).is_some(),
                "invalid stored automatic keeper grant"
            );
        }
        if let Some(card) = &value.target {
            card.verify()?;
        }
        Ok(value)
    }

    fn update(&mut self, store: &DbStore, change: impl FnOnce(&mut Self)) -> Result<()> {
        let mut next = self.clone();
        change(&mut next);
        store.kv_put_durable(SLOT, postcard::to_allocvec(&next)?)?;
        *self = next;
        Ok(())
    }

    fn status(&self) -> KeeperPreferences {
        let active = self.target.as_ref().map(|c| c.keys.sign_pk);
        KeeperPreferences {
            enabled: active.is_some(),
            keeper_id: active.as_ref().map(hex_id),
            keeper_name: self.target.as_ref().map(|c| c.name.clone()),
            managed_conversations: self.grants.values().filter(|g| grant_peer(g) == active).count(),
            pending_removals: self.grants.values().filter(|g| grant_peer(g) != active).count(),
        }
    }
}

fn grant_peer(op: &SignedOp) -> Option<SignPk> {
    match &op.op.action {
        Action::Add { member, role: Role::Relay, .. } => Some(member.sign_pk),
        _ => None,
    }
}

fn most_recent_membership(r: &Replica, peer: SignPk) -> Option<mycel_crypto::Hash32> {
    let graph = r.graph();
    graph.resolution().order.iter().rev().find_map(|id| {
        let op = graph.get(id)?;
        let applies = match &op.op.action {
            Action::Add { member, .. } => member.sign_pk == peer,
            Action::SetRole { member, .. } | Action::Remove { member, .. } => *member == peer,
            Action::Leave { .. } => op.op.author == peer,
            _ => false,
        };
        (applies && graph.is_valid(id)).then_some(*id)
    })
}

impl Runtime {
    pub fn keeper_preferences(&self) -> KeeperPreferences {
        self.default_keeper.lock().status()
    }

    pub fn set_default_keeper(&self, enabled: bool, code: Option<String>) -> Result<KeeperPreferences> {
        let mut plan = self.default_keeper.lock();
        let target = if enabled {
            match code.filter(|s| !s.trim().is_empty()) {
                Some(code) => {
                    let (card, hints) =
                        decode_contact_code_with_hints(&code).context("use the keeper's full signed Mycel code")?;
                    ensure!(card.keys.sign_pk != self.keys.sign_pk(), "choose a separate keeper device");
                    ensure!(!self.blocked.lock().contains(&card.keys.sign_pk), "this keeper is blocked");
                    self.remember_peer_hints(card.keys.sign_pk, &hints);
                    Some(card)
                }
                None => Some(plan.target.clone().context("enter the keeper's full signed Mycel code")?),
            }
        } else {
            None
        };
        if plan.target != target {
            plan.update(&self.store, |p| {
                if p.target.as_ref().map(|c| c.keys.sign_pk) != target.as_ref().map(|c| c.keys.sign_pk) {
                    p.excluded.clear();
                }
                p.target = target;
            })?;
        }
        for space in self.node.space_ids() {
            self.apply_keeper(&mut plan, space)?;
        }
        Ok(plan.status())
    }

    pub(super) fn reconcile_keeper(&self, space: SpaceId) -> Result<()> {
        let mut plan = self.default_keeper.lock();
        if plan.target.is_none() && plan.grants.is_empty() {
            return Ok(());
        }
        self.apply_keeper(&mut plan, space)
    }

    /// A manual add takes ownership of the membership even if the same keeper was already automatic.
    pub(super) fn manual_keeper(&self, space: SpaceId, keys: MemberKeys) -> Result<()> {
        ensure!(!self.is_self_chat(&space), "Your personal chat stays private");
        let mut plan = self.default_keeper.lock();
        self.node.with_space(&space, |r| {
            if r.is_member(&keys.sign_pk) {
                return Ok(());
            }
            r.add_member(keys.clone(), Role::Relay).map(|_| ())
        })??;
        if plan.grants.get(&space).and_then(grant_peer) == Some(keys.sign_pk) {
            plan.update(&self.store, |p| {
                p.grants.remove(&space);
                p.excluded.insert(space);
            })?;
        }
        Ok(())
    }

    fn apply_keeper(&self, plan: &mut KeeperPlan, space: SpaceId) -> Result<()> {
        if self.is_self_chat(&space) {
            return Ok(());
        }
        let desired = plan.target.as_ref().filter(|c| !self.blocked.lock().contains(&c.keys.sign_pk)).cloned();
        let mut changed = false;
        self.node.with_space(&space, |r| -> Result<()> {
            if let Some(op) = plan.grants.get(&space).cloned() {
                let peer = grant_peer(&op).context("invalid managed keeper grant")?;
                ensure!(
                    op.op.space == Some(space) && op.op.author == self.keys.sign_pk(),
                    "managed grant doesn't match this device"
                );
                let wanted = desired.as_ref().is_some_and(|c| c.keys.sign_pk == peer);
                let ours = most_recent_membership(r, peer) == Some(op.id());
                let current = r.graph().state().role(&peer);
                if wanted && ours && current == Some(Role::Relay) {
                    return Ok(());
                }
                if wanted && r.op(&op.id()).is_none() && current.is_none() && r.my_role() == Some(Role::Admin) {
                    // Recovery after saving the signed intent and before applying that op.
                    r.ingest_op(op.clone())?;
                    self.store.flush()?;
                    changed = true;
                    return Ok(());
                }
                if !wanted && ours && current == Some(Role::Relay) {
                    if r.my_role() != Some(Role::Admin) {
                        return Ok(());
                    }
                    r.remove_member(peer)?;
                    self.store.flush()?;
                    changed = true;
                }
                plan.update(&self.store, |p| {
                    p.grants.remove(&space);
                    if wanted {
                        p.excluded.insert(space);
                    }
                })?;
            }
            let Some(card) = desired else { return Ok(()) };
            if plan.excluded.contains(&space) || r.my_role() != Some(Role::Admin) || r.is_member(&card.keys.sign_pk) {
                return Ok(());
            }
            // Relay has no read permission. It gets no epoch key or reader lockbox.
            let op = r.graph().add_member(&self.keys, &Default::default(), card.keys, Role::Relay)?;
            plan.update(&self.store, |p| {
                p.grants.insert(space, op.clone());
            })?;
            r.ingest_op(op)?;
            self.store.flush()?;
            changed = true;
            Ok(())
        })??;
        if changed {
            self.touch(space);
        }
        Ok(())
    }
}

pub(super) fn service_budget(
    spaces: &std::collections::HashMap<SpaceId, StoredSpace>,
) -> Result<mycel_net::keeper::KeeperBudget> {
    fn limit(key: &str, default: u64) -> Result<u64> {
        match std::env::var(key) {
            Ok(value) => value.trim().parse().with_context(|| format!("invalid {key}")),
            Err(std::env::VarError::NotPresent) => Ok(default),
            Err(e) => Err(e.into()),
        }
    }
    let admins = match std::env::var("MYCEL_KEEPER_ADMINS") {
        Ok(ids) => Some(
            ids.split(',')
                .map(|s| super::parse_pk(s.trim()))
                .collect::<Result<BTreeSet<_>>>()
                .context("MYCEL_KEEPER_ADMINS needs comma-separated full admin device IDs")?,
        ),
        Err(std::env::VarError::NotPresent) => None,
        Err(e) => return Err(e.into()),
    };
    let rooms = usize::try_from(limit("MYCEL_KEEPER_MAX_SPACES", 256)?)?;
    let bytes = limit("MYCEL_KEEPER_HISTORY_MB", 512)?.checked_mul(1 << 20).context("keeper budget is too large")?;
    let mut budget = mycel_net::keeper::KeeperBudget::new(rooms, bytes, admins);
    for (space, (ops, envs)) in spaces {
        budget.restore_space(*space, ops, envs)?;
    }
    Ok(budget)
}
