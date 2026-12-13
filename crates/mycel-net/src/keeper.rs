//! Admission budget for a dedicated keeper. Charges the serialized signed
//! history and its storage keys. Existing records remain available at capacity.
use anyhow::{Result, ensure};
use mycel_crypto::{Hash32, SignPk};
use mycel_sync::{Envelope, Replica};
use mycel_trust::{Action, Role, SignedOp, SpaceId};
use std::collections::{BTreeMap, BTreeSet};

pub struct KeeperBudget {
    max_spaces: usize,
    max_bytes: u64,
    admins: Option<BTreeSet<SignPk>>,
    spaces: BTreeSet<SpaceId>,
    used: u64,
}

pub(crate) struct NewRecords {
    ops: BTreeMap<Hash32, u64>,
    envs: BTreeMap<Hash32, u64>,
}

fn gives_reader_access(op: &SignedOp, keeper: SignPk) -> bool {
    match &op.op.action {
        Action::Genesis { founder, .. } => founder.sign_pk == keeper,
        Action::Add { member, role, .. } => member.sign_pk == keeper && role.can_read(),
        Action::SetRole { member, role, .. } => *member == keeper && role.can_read(),
        _ => false,
    }
}

fn record_size(record: &impl serde::Serialize) -> Result<u64> {
    // redb keys are the 32-byte space and 32-byte record ID.
    Ok(64 + super::wire::encoded_size(record, usize::MAX)? as u64)
}

impl KeeperBudget {
    pub fn new(max_spaces: usize, max_bytes: u64, admins: Option<BTreeSet<SignPk>>) -> Self {
        Self { max_spaces, max_bytes, admins, spaces: Default::default(), used: 0 }
    }

    /// Seed before starting the listener, including profiles already above newly lowered limits.
    pub fn restore_space(&mut self, space: SpaceId, ops: &[SignedOp], envs: &[Envelope]) -> Result<()> {
        if self.spaces.insert(space) {
            for op in ops {
                self.used = self.used.saturating_add(record_size(op)?);
            }
            for env in envs {
                self.used = self.used.saturating_add(record_size(env)?);
            }
        }
        Ok(())
    }

    pub(crate) fn invite(&self, r: &Replica, me: SignPk) -> Result<()> {
        ensure!(r.my_role() == Some(Role::Relay), "dedicated keeper requires a relay-only invitation");
        if let Some(admins) = &self.admins {
            let graph = r.graph();
            let issued_by = graph.resolution().order.iter().rev().find_map(|id| {
                let op = graph.get(id)?;
                let applies = match &op.op.action {
                    Action::Add { member, .. } => member.sign_pk == me,
                    Action::SetRole { member, .. } => *member == me,
                    _ => false,
                };
                (applies && graph.is_valid(id)).then_some(op.op.author)
            });
            ensure!(issued_by.is_some_and(|pk| admins.contains(&pk)), "keeper invitation requires an authorized admin");
        }
        ensure!(
            self.spaces.contains(&r.space_id()) || self.spaces.len() < self.max_spaces,
            "keeper room quota reached"
        );
        let mut size = 0u64;
        for id in r.op_ids() {
            let op = r.op(&id).expect("known op");
            ensure!(!gives_reader_access(op, me), "dedicated keeper refuses historical reader grants");
            size = size.saturating_add(record_size(op)?);
        }
        self.room_for(size)
    }

    pub(crate) fn incoming(&self, me: SignPk, r: &Replica, ops: &[SignedOp], envs: &[Envelope]) -> Result<NewRecords> {
        let mut fresh = NewRecords { ops: BTreeMap::new(), envs: BTreeMap::new() };
        for op in ops {
            ensure!(!gives_reader_access(op, me), "dedicated keeper refuses reader grants");
            let id = op.id();
            if r.op(&id).is_none() {
                fresh.ops.insert(id, record_size(op)?);
            }
        }
        for env in envs {
            let id = env.id();
            if !r.has_envelope(&id) {
                fresh.envs.insert(id, record_size(env)?);
            }
        }
        self.room_for(fresh.ops.values().chain(fresh.envs.values()).copied().fold(0u64, u64::saturating_add))?;
        Ok(fresh)
    }

    fn room_for(&self, requested: u64) -> Result<()> {
        ensure!(requested <= self.max_bytes.saturating_sub(self.used), "keeper history quota reached");
        Ok(())
    }

    pub(crate) fn charge(&mut self, r: &Replica, pending: NewRecords) {
        for (id, len) in pending.ops {
            if r.op(&id).is_some() {
                self.used = self.used.saturating_add(len);
            }
        }
        for (id, len) in pending.envs {
            if r.has_envelope(&id) {
                self.used = self.used.saturating_add(len);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mycel_crypto::DeviceKeys;
    use mycel_sync::{StreamId, StreamKind};
    use std::sync::Arc;

    #[test]
    fn signed_admin_invite_and_shared_history_budget_survive_restart() {
        let admin = Arc::new(DeviceKeys::generate());
        let keeper = Arc::new(DeviceKeys::generate());
        let stranger = Arc::new(DeviceKeys::generate());
        let (mut owner, genesis) = Replica::create(admin.clone(), None).unwrap();
        let grant = owner.add_member(keeper.public(), Role::Relay).unwrap();
        let mut replica = Replica::join(keeper.clone(), genesis.clone(), None).unwrap();
        replica.ingest_op(grant).unwrap();
        let ops = replica.all_ops();
        let size = ops.iter().map(|op| record_size(op).unwrap()).sum();
        let room = replica.space_id();
        let mut cap = KeeperBudget::new(1, size, Some(BTreeSet::from([admin.sign_pk()])));
        assert!(cap.invite(&replica, keeper.sign_pk()).is_ok());
        let wrong = KeeperBudget::new(4, size, Some(BTreeSet::from([stranger.sign_pk()])));
        assert!(wrong.invite(&replica, keeper.sign_pk()).is_err());
        cap.restore_space(room, &ops, &[]).unwrap();
        let stream = StreamId::named(StreamKind::Feed, "test");
        let (_, msg) = owner.append(stream, b"keeper quota".to_vec()).unwrap();
        assert!(cap.incoming(keeper.sign_pk(), &replica, &[], std::slice::from_ref(&msg)).is_err());
        assert!(!replica.has_envelope(&msg.id()));
        assert!(cap.incoming(keeper.sign_pk(), &replica, &ops, &[]).is_ok(), "existing inventory can still sync");

        let mut fresh = KeeperBudget::new(1, size + record_size(&msg).unwrap(), None);
        fresh.restore_space(room, &ops, &[]).unwrap();
        let reserved = fresh.incoming(keeper.sign_pk(), &replica, &[], &[msg.clone(), msg.clone()]).unwrap();
        replica.ingest_envelope(msg.clone()).unwrap();
        fresh.charge(&replica, reserved);
        assert_eq!(fresh.used, size + record_size(&msg).unwrap());
        let (mut other, other_origin) = Replica::create(admin.clone(), None).unwrap();
        let other_grant = other.add_member(keeper.public(), Role::Relay).unwrap();
        let mut second_room = Replica::join(keeper.clone(), other_origin, None).unwrap();
        second_room.ingest_op(other_grant).unwrap();
        assert!(fresh.invite(&second_room, keeper.sign_pk()).is_err());
        let promote = owner.set_role(keeper.sign_pk(), Role::Reader).unwrap();
        assert!(fresh.incoming(keeper.sign_pk(), &replica, &[promote], &[]).is_err());
    }
}
