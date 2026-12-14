//! Both original owners attest the same roster inside the new room. The original DM,
//! its membership, contact cards, and link handshakes are never included in this feed.
use super::*;
use mycel_sync::Replica;
use mycel_trust::{Action, SpaceId};
use std::sync::{Arc, LazyLock};

static FEED: LazyLock<StreamId> = LazyLock::new(|| StreamId::named(StreamKind::Feed, "mycel.private.people.v1"));

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Person {
    owner: SignPk,
    name: String,
    /// Device key and digest of the exact link approval selected by this person.
    devices: BTreeMap<SignPk, Hash32>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Roster {
    room: SpaceId,
    approval: Hash32,
    people: [Person; 2],
}

#[derive(Serialize, Deserialize)]
struct Attestation {
    roster: Roster,
    /// Membership additions actually made under my own side of this approval.
    grants: BTreeMap<SignPk, Hash32>,
}

fn initial_add(graph: &SpaceGraph, key: SignPk) -> Option<Hash32> {
    graph.resolution().order.iter().copied().find(|id| {
        graph.is_valid(id)
            && graph
                .get(id)
                .is_some_and(|op| matches!(&op.op.action, Action::Add { member, .. } if member.sign_pk == key))
    })
}

fn granted_at(graph: &SpaceGraph, pk: SignPk, grant: Hash32, heads: &[Hash32]) -> bool {
    graph.in_past(&grant, heads)
        && !graph.revocations_of(&pk).iter().any(|(id, _)| {
            graph.in_past(id, heads)
                && graph.get(id).is_some_and(|op| match &op.op.action {
                    Action::SetRole { role, .. } => !role.can_read(),
                    Action::Remove { .. } | Action::Leave { .. } => true,
                    _ => false,
                })
        })
}

pub(super) fn publish(r: &mut Replica, share: &Share, me: SignPk, links: &Registry) -> Result<()> {
    let offer = &share.offer.body;
    let consent = share.consent.as_ref().context("Missing bilateral consent")?;
    let receipt = share.receipt.as_ref().context("Missing bilateral approval")?;
    let founder = card_id(&offer.owner);
    let peer = card_id(&consent.body.peer);
    // Validate even on a retry from persistent storage. The receipt links both original signatures.
    share.offer.verify(PROPOSE, founder)?;
    consent.verify(ACCEPT, peer)?;
    receipt.verify(APPROVE, founder)?;
    ensure!(
        founder != peer
            && (me == founder || me == peer)
            && offer.peer == peer
            && r.space_id() == offer.genesis.id()
            && receipt.body.room == r.space_id().to_string()
            && consent.body.proposal == share.offer.digest(PROPOSE)?
            && receipt.body.consent == consent.digest(ACCEPT)?,
        "Mismatched bilateral approval"
    );
    let person = |card: &ContactCard, devices: &[ScopedDevice]| Person {
        owner: card_id(card),
        name: card.name.chars().take(64).collect(),
        devices: devices.iter().map(|d| (card_id(&d.card), d.certificate)).collect(),
    };
    let roster = Roster {
        room: r.space_id(),
        approval: receipt.digest(APPROVE)?,
        people: [person(&offer.owner, &offer.devices), person(&consent.body.peer, &consent.body.devices)],
    };
    // A crash/retry cannot enlarge an already attested side of this roster.
    if r.feed_unordered(&FEED).any(|item| item.author == me && decode(&item.body).is_some_and(|a| a.roster == roster)) {
        return Ok(());
    }
    let devices = if me == founder { &offer.devices } else { &consent.body.devices };
    let graph = r.graph();
    let heads = graph.heads();
    let grants = devices
        .iter()
        .filter(|d| d.still_linked(links))
        .filter_map(|d| {
            let key = card_id(&d.card);
            let id = initial_add(graph, key)?;
            (graph.get(&id)?.op.author == me && granted_at(graph, key, id, &heads)).then_some((key, id))
        })
        .collect();
    r.append(*FEED, postcard::to_allocvec(&Attestation { roster, grants })?)?;
    Ok(())
}

fn decode(body: &[u8]) -> Option<Attestation> {
    if body.len() > 2048 {
        return None;
    }
    let (a, tail) = postcard::take_from_bytes::<Attestation>(body).ok()?;
    tail.is_empty().then_some(a)
}

/// Owner map verified from two independently signed feed envelopes in this exact space.
/// A newer membership for the same key does not inherit the old approval.
pub(in crate::runtime) struct Scope {
    devices: BTreeMap<SignPk, (SignPk, Hash32, Hash32)>,
    pub(in crate::runtime) names: BTreeMap<SignPk, String>,
}

impl Scope {
    fn load(r: &Replica) -> Option<Self> {
        let graph = r.graph();
        let room = r.space_id();
        let founder = graph.get(&room)?.op.author;
        let peer = graph.resolution().order.iter().find_map(|id| {
            let op = graph.get(id)?;
            match &op.op.action {
                Action::Add { member, role: Role::Admin, .. } if op.op.author == founder && graph.is_valid(id) => {
                    Some(member.sign_pk)
                }
                _ => None,
            }
        })?;
        let mut votes: [Option<((u64, Hash32), Attestation)>; 2] = [None, None];
        for item in r
            .feed_unordered(&FEED)
            .filter(|i| i.author_role == Role::Admin && (i.author == founder || i.author == peer))
        {
            let Some(vote) = decode(&item.body) else { continue };
            let sides = &vote.roster.people;
            let i = usize::from(item.author != founder);
            if vote.roster.room != room
                || sides[0].owner != founder
                || sides[1].owner != peer
                || sides.iter().any(|s| {
                    s.name.chars().count() > 64
                        || s.devices.len() > MAX_SIDE
                        || s.devices.contains_key(&founder)
                        || s.devices.contains_key(&peer)
                })
                || sides[0].devices.keys().any(|pk| sides[1].devices.contains_key(pk))
                || !vote.grants.iter().all(|(pk, id)| {
                    sides[i].devices.contains_key(pk)
                        && graph.is_valid(id)
                        && graph.get(id).is_some_and(|op| {
                            op.op.author == item.author
                                && matches!(&op.op.action,
                         Action::Add {member,role:Role::Writer,..} if member.sign_pk == *pk)
                        })
                        && initial_add(graph, *pk) == Some(*id)
                })
            {
                continue;
            }
            // Keep each owner's first valid statement in their authenticated envelope chain.
            // A later unilateral statement cannot undo a completed bilateral approval.
            let sequence = (r.envelope(&item.id)?.header.author_seq, item.id);
            if votes[i].as_ref().is_none_or(|(first, _)| sequence < *first) {
                votes[i] = Some((sequence, vote));
            }
        }
        let [Some((_, a)), Some((_, b))] = votes else { return None };
        if a.roster != b.roster {
            return None;
        }
        let mut devices = BTreeMap::new();
        for (i, side) in [&a, &b].into_iter().enumerate() {
            let person = &side.roster.people[i];
            for (pk, grant) in &side.grants {
                devices.insert(*pk, (person.owner, person.devices[pk], *grant));
            }
        }
        Some(Self { devices, names: a.roster.people.into_iter().map(|p| (p.owner, p.name)).collect() })
    }

    pub(super) fn includes_device(
        &self,
        graph: &SpaceGraph,
        heads: &[Hash32],
        owner: SignPk,
        device: SignPk,
        certificate: Hash32,
    ) -> bool {
        self.devices.get(&device).is_some_and(|(who, cert, grant)| {
            *who == owner && *cert == certificate && granted_at(graph, device, *grant, heads)
        })
    }

    pub(in crate::runtime) fn audience(
        &self,
        r: &Replica,
        id: &Hash32,
        author: SignPk,
        readers: BTreeSet<SignPk>,
    ) -> BTreeMap<SignPk, Vec<SignPk>> {
        let Some(env) = r.envelope(id) else { return BTreeMap::new() };
        let person = |pk: SignPk| {
            self.devices
                .get(&pk)
                .filter(|(_, _, grant)| granted_at(r.graph(), pk, *grant, &env.header.auth_heads))
                .map_or(pk, |(owner, _, _)| *owner)
        };
        let sender = person(author);
        let mut people = BTreeMap::<SignPk, Vec<SignPk>>::new();
        for pk in readers {
            let owner = person(pk);
            if owner != sender {
                people.entry(owner).or_default().push(pk);
            }
        }
        people
    }
}

/// A space's cached scope, with the feed revision and graph size it was built
/// from, so a change to either rebuilds it.
type CachedScope = ((u64, u64), usize, Option<Arc<Scope>>);

#[derive(Default)]
pub(in crate::runtime) struct PeopleCache(BTreeMap<SpaceId, CachedScope>);

impl Runtime {
    /// A room stays private while the second roster entry is still in transit.
    /// Only the founder's entry is needed to hide the group invitation UI.
    pub(in crate::runtime) fn has_private_roster(r: &Replica) -> bool {
        if r.feed_len(&FEED) == 0 {
            return false;
        }
        let Some(founder) = r.graph().get(&r.space_id()).map(|op| op.op.author) else { return false };
        r.feed_unordered(&FEED).any(|item| item.author == founder)
    }

    pub(in crate::runtime) fn publish_previous_continuations(&self) -> Result<()> {
        let shares = self.shares()?;
        if shares.rows.is_empty() {
            return Ok(());
        }
        let links: Registry = self.store.kv_decode(super::super::SLOT)?.unwrap_or_default();
        for share in shares.rows.values().filter(|s| s.complete) {
            let room = share.offer.body.genesis.id();
            let me = self.keys.sign_pk();
            // A retired primary or removed room has no authority to publish. Keep its local history.
            self.node
                .with_space(&room, |r| -> Result<()> {
                    if r.my_role() == Some(Role::Admin) && !r.feed_unordered(&FEED).any(|i| i.author == me) {
                        publish(r, share, me, &links)?;
                        self.store.flush_replica(r).map_err(anyhow::Error::msg)?;
                    }
                    Ok(())
                })
                .ok()
                .transpose()?;
        }
        Ok(())
    }

    pub(in crate::runtime) fn continuation_people(&self, r: &Replica) -> Option<Arc<Scope>> {
        let revision = r.feed_revision(&FEED)?;
        let size = r.graph().len();
        let mut cache = self.continuation_people_cache.lock();
        let entry = cache.0.entry(r.space_id()).or_insert(((0, 0), 0, None));
        if (entry.0, entry.1) != (revision, size) {
            *entry = (revision, size, Scope::load(r).map(Arc::new));
        }
        entry.2.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn copy(a: &Replica, b: &mut Replica) {
        for id in a.op_ids() {
            b.ingest_op(a.op(&id).unwrap().clone()).unwrap();
        }
        for id in a.envelope_ids() {
            b.ingest_envelope(a.envelope(&id).unwrap().clone()).unwrap();
        }
    }

    #[test]
    fn per_person_scope_needs_both_matching_owners_and_freezes_the_original_grant() {
        let a = Arc::new(DeviceKeys::generate());
        let b = Arc::new(DeviceKeys::generate());
        let c = DeviceKeys::generate();
        let (ak, bk, ck) = (a.sign_pk(), b.sign_pk(), c.sign_pk());
        let (mut ra, genesis) = Replica::create(a, None).unwrap();
        let mut rb = Replica::join(b.clone(), genesis, None).unwrap();
        ra.add_member(b.public(), Role::Admin).unwrap();
        copy(&ra, &mut rb);
        let grant = rb.add_member(c.public(), Role::Writer).unwrap().id();
        copy(&rb, &mut ra);
        let certificate = Hash32([2; 32]);
        let roster = Roster {
            room: ra.space_id(),
            approval: Hash32([3; 32]),
            people: [
                Person { owner: ak, name: "A".into(), devices: Default::default() },
                Person { owner: bk, name: "B".into(), devices: BTreeMap::from([(ck, certificate)]) },
            ],
        };
        let vote = |r: &mut Replica, roster: &Roster, grants: BTreeMap<SignPk, Hash32>| {
            r.append(*FEED, postcard::to_allocvec(&Attestation { roster: roster.clone(), grants }).unwrap()).unwrap();
        };
        vote(&mut ra, &roster, BTreeMap::new());
        assert!(Scope::load(&ra).is_none());
        let mut wrong = roster.clone();
        wrong.room = Hash32([9; 32]);
        vote(&mut rb, &wrong, BTreeMap::from([(ck, grant)]));
        copy(&rb, &mut ra);
        assert!(Scope::load(&ra).is_none());
        vote(&mut rb, &roster, BTreeMap::from([(ck, grant)]));
        copy(&rb, &mut ra);
        let scope = Scope::load(&ra).unwrap();
        let frozen = ra.graph().heads();
        assert!(scope.includes_device(ra.graph(), &frozen, bk, ck, certificate));
        assert!(!scope.includes_device(ra.graph(), &frozen, ak, ck, certificate));
        assert!(!scope.includes_device(ra.graph(), &frozen, bk, ck, Hash32([5; 32])));
        ra.remove_member(ck).unwrap();
        ra.add_member(c.public(), Role::Writer).unwrap();
        let recovered = Scope::load(&ra).unwrap();
        assert!(recovered.includes_device(ra.graph(), &frozen, bk, ck, certificate));
        assert!(!recovered.includes_device(ra.graph(), &ra.graph().heads(), bk, ck, certificate));
    }
}
