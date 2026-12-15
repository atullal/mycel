//! The mesh router as a pure state machine: no I/O, no clock, no tokio, no
//! cryptography. Every input carries the time; every effect comes back as an
//! [`Out`] for the caller to carry out. The real driver (`mesh/mod.rs`) wraps
//! it around QUIC hop connections; a simulator can drive 100k of them with a
//! virtual clock and stubbed signatures, deterministically (the only
//! randomness is a seeded xorshift; maps hash with FNV).
//!
//! Design record: `docs/ROUTING.md`.
//!
//! # What it does
//!
//! - **Local routes**: distance vector over signed originator announcements
//!   (B.A.T.M.A.N.), made loop-free *during* convergence by Babel's
//!   feasibility condition, with retractions and seqno requests on loss,
//!   and Babel's timing: a long period (16 s), with what changes sent at
//!   once (retractions, seqno requests, a lone device's first neighbour)
//!   and a new neighbour greeted with our routes. Fisheye scoping: 2 hops
//!   every period, the full scope every 8th. Up to `routes` routes per
//!   destination (distinct first hops) are offered to QUIC as separate
//!   paths.
//! - **Gateways**: a device with the internet that relays for others sets
//!   [`F_GATEWAY`] and its uplink cost in its (signed) announcements. A
//!   device *without* the internet keeps a **default route** to the gateway
//!   with the lowest *total* cost (mesh + uplink) and asks the driver to
//!   publish a reachability record naming its best gateways with their mesh
//!   cost ([`Out::PublishReach`]).
//! - **Internet hops**: a device with the internet resolves targets it has
//!   no route to ([`Out::Resolve`] → [`Router::on_resolved`]). One behind
//!   gateways is reached through the gateway with the lowest record cost +
//!   internet hop cost ([`Out::Dial`] if not connected; one not measured
//!   yet costs what a measured one of the same record does, and one up
//!   wins ties); anyone else directly. Frames wait (bounded) meanwhile. A
//!   record a minute old is looked up again, while a hop up to one of its
//!   gateways keeps carrying the traffic. Internet hops carry no
//!   routing (meshes don't merge across the internet) and idle ones are
//!   hung up.
//! - **Relays**: a device the internet can reach carries traffic between
//!   two internet hops, but only for a *client*: a device connected to it
//!   that asked ([`Router::relay_join`], again every [`RELAY_REFRESH`]).
//!   A device behind a router that lets nothing in keeps hops up to the
//!   relays it chose ([`Router::set_relays`]) and names them in its record,
//!   as a device without the internet names its gateways; whoever reads the
//!   record reaches it through one of them. Nothing else crosses from one
//!   internet hop to another: nobody bounces traffic through a device that
//!   didn't agree to it.
//! - **Budgets**: transit per neighbour and in total, the mesh ↔ internet
//!   crossing and internet ↔ internet relaying separately, announcements
//!   per neighbour.
//! - **Lying neighbours**: a relayed announcement no honest relay can send
//!   (zero hops, or less cost than its hops add) gets its sender distrusted
//!   for a while: the routes through it go, and the routes it relays are
//!   ignored.
//!
//! # API (for drivers and simulators)
//!
//! ```text
//! Router::new(me, Config) -> Router
//!   inputs                                      (`now: Time` = monotonic ms)
//!   set_internet(bool)            this device reaches the wider world
//!   set_uplink(units)             its internet cost (0.1 ms units), announced
//!   set_direct(peer, bool, now)   peer is (not) in direct range (link / LAN)
//!   hop_up(peer, now)             a hop connection to peer is up (direct or internet)
//!   hop_down(peer, now)           ... is gone
//!   dial_failed(peer, now)        an Out::Dial didn't work
//!   set_cost(peer, units)         measured hop cost, 0.1 ms units
//!   announce_due(now) -> bool     time to originate: then
//!     next_announce(wall) -> Origination { seq, flags, scope, uplink }
//!     originate(Announce, now)      the caller signs those fields
//!   on_announce(from, Announce, now, wall, verify)   verify: FnOnce(&Announce) -> bool,
//!                                 run once per unseen (origin, seq)
//!   on_seqreq(from, SeqReq, now)  a neighbour wants a fresh seqno of an origin
//!   send(dst, waypoint, payload, control, now) -> bool    a packet of ours
//!   on_frame(from, Frame, now)    a frame from a neighbour
//!   on_resolved(target, Option<Vec<(gateway, cost)>>, now)   answer to Out::Resolve
//!   admit_record(origin, now) -> bool             a gateway may publish this record
//!   set_relaying(bool)            the internet can reach us: take relay clients
//!   set_metered(bool)             a metered uplink: no gateway, no relay
//!   relay_join(peer, known, now) -> bool    peer asks us to be its relay
//!   set_relays(relays, now)       the relays we asked: their hops are kept up
//!   tick(now)                     every ~10–20 ms: rebroadcasts, expiry, route
//!                                 changes, gateway choice, idle hang-ups
//!   drain(&mut Vec<Out>)          take the effects (in order)
//!   queries: toward (next hop for custody transfer), route_hops, reachable,
//!            gateways, gateways_with_cost, my_gateways, next_hop_local,
//!            is_neighbour, is_gateway, neighbours, stats,
//!            relaying, relays_up, my_relays, relay_clients
//! ```
//!
//! A frame is `(dst, src, waypoint)` plus a TTL: it travels toward the
//! waypoint (the source's choice of first relay or gateway, which is what
//! makes each route a distinct QUIC path), then toward `dst`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

use bytes::Bytes;
use mycel_crypto::{Digest, Hash32, Sig, SignPk};

/// Milliseconds on a monotonic clock (virtual in a simulator).
pub type Time = u64;

/// Announcement flag: this device relays between the mesh and the internet.
pub const F_GATEWAY: u8 = 1;
/// The cost of a retraction ("I no longer have a route").
pub const INFINITY: u32 = u32::MAX;

/// Cost units are 0.1 ms; each hop adds this on top of its measured cost,
/// so among equally fast routes the shorter wins.
pub const HOP_PENALTY: u32 = 20;
/// A neighbour's hop cost before it is measured.
pub const DEFAULT_COST: u32 = 100;
/// The least a route's cost grows per hop: the hop's measured cost (at
/// least 1) and [`HOP_PENALTY`]. A relayed announcement claiming less than
/// this per hop (or no hops at all) came from a liar: honest relays can't
/// produce it.
const MIN_HOP_COST: u32 = 1 + HOP_PENALTY;
/// A neighbour caught sending such an announcement is not routed through
/// for this long (and at most this many are remembered).
const DISTRUST: Time = 10 * 60_000;
const DISTRUST_MAX: usize = 256;
/// End-to-end feedback ([`Router::feedback`]): after this many
/// retransmission timeouts in a row with nothing acknowledged, the next hop
/// our packets to a destination took is suspected for that destination ...
const SUSPECT_STRIKES: u8 = 2;
/// ... and only once the silence has lasted this long plus twice the
/// route's cost (the time to move 64 KiB along it): a slow route, or one
/// busy with a big transfer, gets longer before it is blamed.
const SUSPECT_SILENCE: Time = 1_500;
/// ... and avoided for it this long (another route is used, or none).
const SUSPECT_FOR: Time = 2 * 60_000;
/// Destinations followed for feedback, and suspects kept per destination.
const FEEDBACK_MAX: usize = 1024;
const SUSPECTS_PER_DST: usize = 4;
/// An internet hop's cost before it is measured (100 ms).
pub const DEFAULT_INTERNET_COST: u32 = 1_000;
/// Routes much costlier than the best one aren't worth a QUIC path.
const ROUTE_COST_FACTOR: u32 = 4;
const ROUTE_COST_SLACK: u32 = 300;
/// A route already in use counts as this much cheaper (no flapping).
const STICKY_PERCENT: u32 = 80;
/// Each neighbour may send us this many announcements per second (burst 4×).
const OGM_RATE: f64 = 100.0;
/// Announcements more than this far from our wall clock are ignored (replays).
pub const MAX_CLOCK_SKEW_MS: u64 = 10 * 60 * 1000;
/// Coarsening bucket for origination `seq` numbers (offset by a random
/// per-boot phase) so sub-minute clock skew cannot be fingerprinted.
pub const SEQ_BUCKET_MS: u64 = 60_000;
/// Bounded restart catch-up slack (three buckets) so a device restarting
/// repeatedly or pushed by a relayed seqno request can still advance past an
/// earlier boot's highest seqno without allowing peers to push `seq` outside the
/// skew window.
const SEQ_CATCHUP_SLACK_MS: u64 = 3 * SEQ_BUCKET_MS;
const SEQ_UPPER_SKEW_MS: u64 = MAX_CLOCK_SKEW_MS + 4 * SEQ_BUCKET_MS;
const SEQ_LOWER_SKEW_MS: u64 = MAX_CLOCK_SKEW_MS + SEQ_BUCKET_MS;
/// Discrete bucket rollovers and restart catch-up can jump `o.newest` by up to
/// this many ms in one step without any time passing.
const SEQ_FRESH_SLACK_MS: u64 = SEQ_BUCKET_MS + SEQ_CATCHUP_SLACK_MS;
/// Fisheye: every period an origin announces to this many hops ...
pub const NEAR_SCOPE: u8 = 2;
/// ... and to its full scope every this many periods (far routes refresh,
/// and expire, this much slower; [`Config::far_every`]).
pub const FAR_EVERY: u64 = 8;
/// Flood reduction (off by default: it assumes broadcast radios): with
/// this many direct neighbours or more ...
const DENSE: usize = 8;
/// ... skip a rebroadcast that this many neighbours already made as well.
const REDUNDANT: usize = 3;
/// A device greets one new neighbour with its routes at most this often;
/// the others wait their turn and then get only what they haven't heard
/// meanwhile. In a crowd everyone meets 15 devices at once, and one table
/// is enough to join.
const GREET_GAP: Time = 4_000;
/// Seqno requests per origin at most this often; how far they travel.
const SEQREQ_GAP: Time = 1_000;
const SEQREQ_HOPS: u8 = 8;
/// An origin answers a seqno request at most this often.
const FORCED_GAP: Time = 500;
/// A relay floods one origin's new seqnos at most this often: a storming
/// device reaches its neighbours, not the mesh. (Origins announce every
/// ~16 s, or on request at most every [`FORCED_GAP`].)
const ORIGIN_GAP: Time = 250;
const REASM_TIMEOUT: Time = 2_000;
const REASM_MAX: usize = 256;
const VERIFIED_MAX: usize = 4096;
/// Changed origins remembered before `tick` redoes all of them instead.
const DIRTY_MAX: usize = 1024;
/// Frames waiting for a lookup or an internet dial: per key, keys, and how long.
const PENDING_FRAMES: usize = 32;
const PENDING_KEYS: usize = 256;
const PENDING_TIMEOUT: Time = 8_000;
/// How long a looked-up record (or the absence of one) is trusted.
const REACH_TTL: Time = 60_000;
const NO_RECORD_TTL: Time = 20_000;
/// After that, for this long, a record is looked up again on use while a
/// hop to one of its gateways that is up keeps carrying the traffic.
const REACH_STALE: Time = 60_000;
/// An internet hop nobody used for this long is hung up.
pub const INTERNET_IDLE: Time = 60_000;
/// A dial that hasn't come back after this long has failed.
const DIAL_GIVE_UP: Time = 15_000;
/// After a failed dial, the peer isn't dialled again for this long,
/// doubling with each failure up to the maximum.
const DIAL_BACKOFF_MIN: Time = 2_000;
const DIAL_BACKOFF_MAX: Time = 60_000;
/// A device without the internet republishes its record this often (and
/// when its gateways change, at most every `REACH_MIN_GAP`).
pub const REACH_REFRESH: Time = 10 * 60_000;
/// Records are valid this long (the origin refreshes well before).
pub const REACH_LIFETIME: Time = 30 * 60_000;
const REACH_MIN_GAP: Time = 5_000;
/// A gateway publishes one origin's record at most this often.
pub const RECORD_MIN_GAP: Time = 10_000;
/// How often a device asks each of its relays again to be its relay.
pub const RELAY_REFRESH: Time = 60_000;
/// A relay forgets a client that hasn't asked for this long.
pub const RELAY_CLIENT_TTL: Time = 3 * RELAY_REFRESH;

/// FNV-1a: deterministic iteration order (a simulator replays exactly).
#[derive(Default, Clone, Copy)]
pub struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fnv>>;
pub type Set<K> = HashSet<K, BuildHasherDefault<Fnv>>;

/// What a new direct neighbour is told at once, besides our own
/// announcement. Babel sends a new neighbour a full update instead of
/// letting it wait for the next periodic one; with long periods that is
/// what keeps discovery fast when devices meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Greet {
    /// Only our own announcement.
    Own,
    /// Our routes to direct neighbours (2 hops for it) and to gateways.
    Near,
    /// Every route it may hear (each within its announcement's scope).
    All,
}

/// How a device takes part.
#[derive(Clone, Debug)]
pub struct Config {
    /// Forward other devices' traffic (it stays unreadable to us).
    pub relay: bool,
    /// Bytes per second relayed for traffic arriving from one neighbour.
    pub relay_rate_per_neighbour: u64,
    /// Bytes per second relayed in total.
    pub relay_rate_total: u64,
    /// Routes (QUIC paths, through distinct neighbours) kept per destination.
    pub routes: usize,
    /// Hops a frame or an announcement may travel. Routes follow the
    /// cheapest path, which can be a hop or two longer than the fewest
    /// hops: 10 covers devices 8 radio hops away.
    pub max_hops: u8,
    /// How often this device announces itself (ms). Routes don't depend on
    /// it to notice a lost link (hop connections time out in seconds and
    /// trigger retractions), only to refresh: Babel's 16 s.
    pub announce_every: Time,
    /// Fisheye scoping (off: every announcement floods the full scope).
    pub fisheye: bool,
    /// With fisheye: announce to the full scope every this many periods
    /// (far routes refresh, and expire, this much slower).
    pub far_every: u64,
    /// What a new direct neighbour is sent at once.
    pub greet: Greet,
    /// Flood reduction in dense neighbourhoods: skip a rebroadcast heard 3
    /// times. Made for broadcast radios, where those 3 copies reached our
    /// neighbours too; over unicast hops they reached theirs, and devices
    /// get left out (docs/SIMULATION.md §4, finding 1). Off by default.
    pub flood_reduction: bool,
    /// With the internet: relay between it and the mesh for others.
    pub gateway: bool,
    /// Bytes per second crossing between the internet and the mesh.
    pub gateway_rate: u64,
    /// Without the internet: gateways to publish in our record (1–3).
    pub gateways: usize,
    /// Internet hop connections open at once.
    pub max_internet_hops: usize,
    /// While the internet can reach us ([`Router::set_relaying`]): carry
    /// traffic between two internet hops for the devices that asked us to
    /// be their relay.
    pub internet_relay: bool,
    /// Bytes per second relayed between two internet hops.
    pub internet_relay_rate: u64,
    /// Devices we are the relay of, at most.
    pub max_relay_clients: usize,
    /// Reachability records a gateway publishes for others.
    pub max_records: usize,
    /// Announcements remembered as checked (a 32-byte digest of everything
    /// signed and the signature: not the hops and cost filled in on the
    /// way). A simulator with stubbed signatures keeps this small: it is
    /// most of a router's memory.
    pub verified_max: usize,
    /// Seed for jitter (deterministic simulations).
    pub seed: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            relay: true,
            relay_rate_per_neighbour: 1 << 20,
            relay_rate_total: 4 << 20,
            routes: 3,
            max_hops: 10,
            announce_every: 16_000,
            fisheye: true,
            far_every: FAR_EVERY,
            greet: Greet::All,
            flood_reduction: false,
            gateway: true,
            gateway_rate: 2 << 20,
            gateways: 2,
            max_internet_hops: 256,
            internet_relay: true,
            internet_relay_rate: 2 << 20,
            max_relay_clients: 256,
            max_records: 1024,
            verified_max: VERIFIED_MAX,
            seed: 0x6d79_6365_6c21,
        }
    }
}

impl Config {
    /// Settings from `key=value` pairs, for simulations and benchmarks:
    /// `every` (ms), `far` (periods), `hops`, `greet` (own, near, all), `fisheye`
    /// and `reduction` (on, off).
    pub fn tune(&mut self, s: &str) -> Result<(), String> {
        let on = |kv: &str, v: &str| match v {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("{kv}: on or off")),
        };
        for kv in s.split(',').map(str::trim).filter(|x| !x.is_empty()) {
            let (k, v) = kv.split_once('=').ok_or_else(|| format!("{kv}: expected key=value"))?;
            match (k, v) {
                ("every", n) => self.announce_every = n.parse().map_err(|e| format!("{kv}: {e}"))?,
                ("far", n) => self.far_every = n.parse().map_err(|e| format!("{kv}: {e}"))?,
                ("hops", n) => self.max_hops = n.parse().map_err(|e| format!("{kv}: {e}"))?,
                ("greet", "own") => self.greet = Greet::Own,
                ("greet", "near") => self.greet = Greet::Near,
                ("greet", "all") => self.greet = Greet::All,
                ("fisheye", v) => self.fisheye = on(kv, v)?,
                ("reduction", v) => self.flood_reduction = on(kv, v)?,
                _ => return Err(format!("{kv}: unknown knob")),
            }
        }
        Ok(())
    }
}

/// An originator announcement. `origin`, `seq`, `flags`, `scope`, `uplink`
/// and `name` are signed by the origin; `hops` and `cost` are filled in on
/// the way (`cost` = [`INFINITY`]: a retraction).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announce {
    pub hops: u8,
    pub cost: u32,
    pub origin: SignPk,
    pub seq: u64,
    pub flags: u8,
    /// Hops this announcement may travel (fisheye).
    pub scope: u8,
    /// A gateway's internet cost (0.1 ms units).
    pub uplink: u32,
    pub name: Arc<str>,
    pub sig: Sig,
}

/// Insert into a map kept at most [`FEEDBACK_MAX`] long (an arbitrary entry
/// makes way: these are hints, rebuilt by the next packets).
fn bounded_insert<V>(m: &mut Map<SignPk, V>, k: SignPk, v: V) {
    if m.len() >= FEEDBACK_MAX
        && !m.contains_key(&k)
        && let Some(old) = m.keys().next().copied()
    {
        m.remove(&old);
    }
    m.insert(k, v);
}

/// A relayed announcement (not a retraction) whose hops and cost no honest
/// relay can produce: each hop adds one hop and at least [`MIN_HOP_COST`],
/// and only the origin itself sends zero hops.
fn implausible(from: &SignPk, a: &Announce) -> bool {
    a.cost != INFINITY && *from != a.origin && (a.hops == 0 || a.cost < MIN_HOP_COST.saturating_mul(a.hops as u32))
}

/// What the signature cache keeps of a checked announcement: a digest of
/// every signed field and of the signature itself, so a change to any of
/// them is checked again; the hops and cost filled in on the way are left
/// out. 32 bytes, where the fields (with the name) are about three times
/// that.
fn verified_id(a: &Announce) -> Hash32 {
    static KEYED: std::sync::LazyLock<Digest> =
        std::sync::LazyLock::new(|| Digest::new("mycel/v0/mesh-verified-announce"));
    let mut d = KEYED.clone();
    d.update(&a.origin.0)
        .update(&a.seq.to_be_bytes())
        .update(&[a.flags, a.scope])
        .update(&a.uplink.to_be_bytes())
        .update(&(a.name.len() as u64).to_be_bytes())
        .update(a.name.as_bytes())
        .update(&a.sig.0);
    d.finalize()
}

/// The fields of our next announcement, for the caller to sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origination {
    pub seq: u64,
    pub flags: u8,
    pub scope: u8,
    pub uplink: u32,
}

/// "I need an announcement of `origin` newer than `seq`."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeqReq {
    pub origin: SignPk,
    pub seq: u64,
    pub hops: u8,
}

/// One packet (or a fragment of one) on its way to `dst`.
#[derive(Clone, Debug)]
pub struct Frame {
    pub ttl: u8,
    /// The waypoint has been passed; now heading for `dst`.
    pub reached: bool,
    /// For the router at `dst` (e.g. a record to publish), not for QUIC.
    pub control: bool,
    pub dst: SignPk,
    pub src: SignPk,
    pub waypoint: SignPk,
    /// Per-source packet number (fragments share it).
    pub id: u32,
    /// Where `payload` starts in the whole packet, and the packet's length.
    pub offset: u16,
    pub total: u16,
    pub payload: Bytes,
}

/// Something for the driver to do.
#[derive(Clone, Debug)]
pub enum Out {
    /// Send `ann` to neighbour `to`.
    Announce { to: SignPk, ann: Announce },
    /// Send a seqno request to neighbour `to`.
    SeqReq { to: SignPk, req: SeqReq },
    /// Send `frame` to neighbour `to`. `relayed`: transit for others.
    Frame { to: SignPk, frame: Frame, relayed: bool },
    /// A whole QUIC packet for us, from `src` (answer via `waypoint`).
    Deliver { src: SignPk, waypoint: SignPk, payload: Bytes },
    /// A whole control message for us. `from` is what the frame says (a
    /// relay could have written it); `via` is the neighbour that handed it
    /// to us on its authenticated hop connection (`None`: put together
    /// from pieces), so `via == Some(from)` proves who sent it.
    Control { from: SignPk, via: Option<SignPk>, payload: Bytes },
    /// Open an internet hop connection to `peer` (then `hop_up` or `dial_failed`).
    Dial(SignPk),
    /// Close the idle internet hop to `peer` (then `hop_down`).
    Hangup(SignPk),
    /// Look up `peer`'s reachability record (then `on_resolved`).
    Resolve(SignPk),
    /// We have no internet: publish a record naming these gateways, each
    /// with our mesh cost to it.
    PublishReach { gateways: Vec<(SignPk, u32)> },
    /// A mesh route to `dst` leaving through `via` appeared...
    RouteUp { dst: SignPk, via: SignPk },
    /// ... or went away.
    RouteDown { dst: SignPk, via: SignPk },
}

/// Counters, for tests and diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub announcements_sent: u64,
    pub announcements_received: u64,
    /// Bad signature, or claiming to be from us.
    pub announcements_forged: u64,
    /// Too far from our clock, or older than what we have.
    pub announcements_stale: u64,
    /// Over a neighbour's announcement rate, or an origin's flood rate.
    pub announcements_limited: u64,
    /// With a cost no honest relay can send (a route through it is a lie),
    /// or from a neighbour distrusted for one.
    pub announcements_implausible: u64,
    /// Neighbours caught lying about routes (not routed through for a while).
    pub neighbours_distrusted: u64,
    /// Next hops suspected for a destination after our packets to it went
    /// unacknowledged through them ([`Router::feedback`]).
    pub hops_suspected: u64,
    /// Rebroadcasts skipped as redundant (flood reduction).
    pub announcements_suppressed: u64,
    /// Routes withdrawn at once on a loss, and fresh-seqno requests sent.
    pub retractions_sent: u64,
    pub seqreqs_sent: u64,
    /// Routes refused by the feasibility condition (would risk a loop).
    pub infeasible: u64,
    pub frames_sent: u64,
    pub frames_delivered: u64,
    /// Transit frames forwarded for others, and their bytes.
    pub frames_relayed: u64,
    pub bytes_relayed: u64,
    /// Transit frames from the internet into the mesh, and out of it.
    pub gateway_in: u64,
    pub gateway_out: u64,
    /// Transit frames between two internet hops, for a relay client.
    pub relayed_internet: u64,
    /// Devices that asked us to be their relay and were refused (full).
    pub relay_refused: u64,
    pub resolves: u64,
    pub dials: u64,
    pub records_refused: u64,
    pub dropped_budget: u64,
    pub dropped_ttl: u64,
    pub dropped_no_route: u64,
    pub dropped_queue: u64,
    pub dropped_too_big: u64,
    pub dropped_not_relaying: u64,
    pub dropped_pending: u64,
    /// Frames dropped because their next hop's dial failed recently.
    pub dropped_backoff: u64,
    pub hop_connections: u64,
}

/// Bytes-per-second token bucket (burst = one second) on the caller's clock.
#[derive(Clone, Debug)]
pub struct Bucket {
    rate: f64,
    burst: f64,
    tokens: f64,
    at: Time,
}

impl Bucket {
    pub fn new(rate: f64, burst: f64) -> Self {
        Bucket { rate, burst, tokens: burst, at: 0 }
    }

    pub fn take(&mut self, n: f64, now: Time) -> bool {
        self.tokens = (self.tokens + now.saturating_sub(self.at) as f64 / 1000.0 * self.rate).min(self.burst);
        self.at = now;
        if self.tokens >= n {
            self.tokens -= n;
            true
        } else {
            false
        }
    }
}

struct Nb {
    /// In range on a link or the LAN (else an internet hop, when up).
    direct: bool,
    /// A hop connection is up.
    up: bool,
    /// Hop cost (0.1 ms units, smoothed); 0 = not measured yet.
    cost: u32,
    budget: Bucket,
    ogm_budget: Bucket,
    last_used: Time,
}

impl Nb {
    fn new(cfg: &Config, now: Time) -> Self {
        let rate = cfg.relay_rate_per_neighbour as f64;
        let mut budget = Bucket::new(rate, rate);
        budget.at = now;
        let mut ogm_budget = Bucket::new(OGM_RATE, OGM_RATE * 4.0);
        ogm_budget.at = now;
        Nb { direct: false, up: false, cost: 0, budget, ogm_budget, last_used: now }
    }

    fn hop_cost(&self) -> u32 {
        (if self.cost == 0 { DEFAULT_COST } else { self.cost }).saturating_add(HOP_PENALTY)
    }

    fn internet(&self) -> bool {
        self.up && !self.direct
    }
}

/// What we heard about one origin through one neighbour.
#[derive(Clone, Copy, Debug)]
struct Via {
    seq: u64,
    /// The neighbour's advertised cost (for the feasibility condition) ...
    adv: u32,
    /// ... and ours through it.
    cost: u32,
    hops: u8,
    at: Time,
}

struct Origin {
    newest: u64,
    /// The newest announcement itself (passed on with our cost added).
    latest: Announce,
    via: Vec<(SignPk, Via)>,
    /// Newest sequence number we have passed on (or decided not to), and
    /// when we last did.
    forwarded: u64,
    flooded: Option<Time>,
    /// When to pass on the newest one.
    pending: Option<Time>,
    /// Feasibility distance: the (seq, cost) we last advertised.
    fd: Option<(u64, u32)>,
    /// Neighbours we heard the newest seq from, with their advertised cost.
    heard: Vec<(SignPk, u32)>,
    /// We told our neighbours we have no route (until a feasible one returns).
    retracted: bool,
    last_req: Option<Time>,
    /// Separate rate-limit for direct-neighbour restart catch-up requests so
    /// an earlier `after_loss` request never delays reboot recovery.
    last_direct_req: Option<Time>,
    /// The seqno request we last forwarded: (seq, hops left), to forward
    /// each once (again only if a later copy can travel further).
    req_forwarded: (u64, u8),
    /// Last announcement heard; the entry (and its feasibility distance)
    /// outlives its routes until [`Router::gc_after`], as in Babel.
    seen: Time,
}

impl Origin {
    fn feasible(&self, v: &Via) -> bool {
        match self.fd {
            None => true,
            Some((s, c)) => v.seq > s || (v.seq == s && v.adv < c),
        }
    }
}

struct Reasm {
    buf: Vec<u8>,
    got: usize,
    at: Time,
    waypoint: SignPk,
    control: bool,
}

struct Reach {
    /// (gateway, its mesh cost to the target). Empty: no record, reach the
    /// target itself over the internet.
    gateways: Vec<(SignPk, u32)>,
    /// Trusted until then; kept [`REACH_STALE`] longer (see `next_hop`).
    until: Time,
}

struct Pending {
    frames: VecDeque<(Frame, Option<SignPk>)>,
    since: Time,
}

enum Next {
    Via(SignPk),
    /// Queue under this key (a lookup or a dial is under way).
    Wait(SignPk),
    Drop,
    /// The peer to dial failed recently (backing off).
    Unreachable,
}

/// Where data for a destination can go *now* (custody transfer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toward {
    /// Hand it to this neighbour (a mesh hop, or an internet hop that is up).
    Hop(SignPk),
    /// A lookup or a dial is under way; ask again shortly.
    Soon,
    /// No forward progress possible right now.
    Nowhere,
    /// Not over the internet either: it has no reachability record and
    /// dialling it failed (it isn't on the internet). Only the mesh, or
    /// someone carrying it there, can get it there.
    Unreachable,
}

/// Gateways to publish: with our mesh cost to each, and their sorted keys.
type GatewayPick = (Vec<(SignPk, u32)>, Vec<SignPk>);

/// One device's router. See the module docs.
pub struct Router {
    me: SignPk,
    cfg: Config,
    internet: bool,
    uplink: u32,
    rng: u64,
    nbs: BTreeMap<SignPk, Nb>,
    origins: Map<SignPk, Origin>,
    /// Waypoints offered to QUIC per destination.
    published: Map<SignPk, Vec<SignPk>>,
    reasm: Map<(SignPk, u32), Reasm>,
    verified: Set<Hash32>,
    total_budget: Bucket,
    gateway_budget: Bucket,
    internet_budget: Bucket,
    /// Our uplink is paid for by the byte: nothing of anyone else's goes
    /// over it.
    metered: bool,
    /// The internet can reach us and we take relay clients.
    relaying: bool,
    /// Devices we are the relay of: when each last asked, and whether it
    /// is one we know (a contact, someone in our chats).
    clients: Map<SignPk, (Time, bool)>,
    /// The relays we asked to carry traffic to us.
    my_relays: Vec<SignPk>,
    reach: Map<SignPk, Reach>,
    resolving: Set<SignPk>,
    dialing: Map<SignPk, Time>,
    pending: Map<SignPk, Pending>,
    /// Peers whose dial failed: (not before, current backoff).
    backoff: Map<SignPk, (Time, Time)>,
    my_gateways: Vec<SignPk>,
    reach_due: Time,
    last_reach: Option<Time>,
    /// Gateway side: when we last accepted each origin's record.
    records: Map<SignPk, Time>,
    /// Neighbours caught lying about routes, until when we ignore the
    /// routes they relay.
    distrusted: Map<SignPk, Time>,
    /// The next hop our own packets to each destination last took, for
    /// [`Router::feedback`] ...
    sent_via: Map<SignPk, SignPk>,
    /// ... timeouts in a row with nothing acknowledged through it, since
    /// when ...
    strikes: Map<SignPk, (SignPk, u8, Time)>,
    /// ... and the next hops suspected for a destination, until when.
    suspects: Map<SignPk, Vec<(SignPk, Time)>>,
    own: Option<Announce>,
    seq: u64,
    seq_phase: u64,
    seq_floor: u64,
    originated: u64,
    next_announce: Time,
    last_forced: Option<Time>,
    last_greet: Option<Time>,
    /// New direct neighbours waiting to be greeted, in order.
    greet_q: VecDeque<SignPk>,
    force_full: bool,
    next_id: u32,
    stats: Stats,
    out: Vec<Out>,
    // Incremental housekeeping: `tick` runs every 10–20 ms, so it only
    // revisits what changed. Each is exact (the same result as a full scan
    // every tick), never a sampling.
    /// Origins whose pending rebroadcast is due at that time (stale entries
    /// are skipped when popped).
    flush_q: BinaryHeap<Reverse<(Time, SignPk)>>,
    /// No route expires before this (a lower bound; exact after a scan).
    next_expiry: Time,
    /// No origin can be forgotten before this unless `gc_check` is set.
    next_gc: Time,
    gc_check: bool,
    /// Nothing in `reasm`, `pending`, `reach`, `dialing`, `records` or the
    /// idle internet hops times out before this (a lower bound).
    next_sweep: Time,
    /// Origins whose routes may have changed since the last `publish`.
    dirty: Vec<SignPk>,
    all_dirty: bool,
    /// `gateway_routes` kept per gateway: (total, mesh, first hop), for the
    /// origins not in `gw_dirty`; valid while no route can have expired
    /// (`next_expiry`).
    gw_table: Map<SignPk, (u32, u32, SignPk)>,
    gw_dirty: Vec<SignPk>,
    gw_all_dirty: bool,
    /// `gw_table` sorted as `gateway_routes` sorts (None: rebuild).
    gw_sorted: Option<Vec<(SignPk, u32, u32, SignPk)>>,
    /// What `choose_gateways` picks from `gw_sorted`.
    gw_pick: Option<GatewayPick>,
}

impl Router {
    pub fn new(me: SignPk, cfg: Config) -> Router {
        let total = cfg.relay_rate_total as f64;
        let gw = cfg.gateway_rate as f64;
        let inet = cfg.internet_relay_rate as f64;
        let rng = (cfg.seed ^ u64::from_le_bytes(me.0[..8].try_into().unwrap_or([7; 8]))) | 1;
        let mut phase_rng =
            (cfg.seed ^ 0x9e37_79b9_7f4a_7c15 ^ u64::from_le_bytes(me.0[8..16].try_into().unwrap_or([3; 8]))) | 1;
        let seq_phase = Self::step_rng(&mut phase_rng) % SEQ_BUCKET_MS;
        Router {
            me,
            internet: false,
            uplink: 0,
            rng,
            nbs: BTreeMap::new(),
            origins: Map::default(),
            published: Map::default(),
            reasm: Map::default(),
            verified: Set::default(),
            total_budget: Bucket::new(total, total),
            gateway_budget: Bucket::new(gw, gw),
            internet_budget: Bucket::new(inet, inet),
            metered: false,
            relaying: false,
            clients: Map::default(),
            my_relays: Vec::new(),
            reach: Map::default(),
            resolving: Set::default(),
            dialing: Map::default(),
            pending: Map::default(),
            backoff: Map::default(),
            my_gateways: Vec::new(),
            reach_due: 0,
            last_reach: None,
            records: Map::default(),
            distrusted: Map::default(),
            sent_via: Map::default(),
            strikes: Map::default(),
            suspects: Map::default(),
            own: None,
            seq: 0,
            seq_phase,
            seq_floor: 0,
            originated: 0,
            next_announce: 0,
            last_forced: None,
            last_greet: None,
            greet_q: VecDeque::new(),
            force_full: false,
            next_id: 0,
            stats: Stats::default(),
            out: Vec::new(),
            flush_q: BinaryHeap::new(),
            next_expiry: 0,
            next_gc: 0,
            gc_check: false,
            next_sweep: Time::MAX,
            dirty: Vec::new(),
            all_dirty: true,
            gw_table: Map::default(),
            gw_dirty: Vec::new(),
            gw_all_dirty: true,
            gw_sorted: None,
            gw_pick: None,
            cfg,
        }
    }

    /// `origin`'s routes (or its gateway status) may have changed.
    fn touch(&mut self, origin: SignPk) {
        // past a bound, redoing everything is as cheap (and the lists of a
        // device that never asks for gateways don't grow)
        if !self.all_dirty {
            if self.dirty.len() >= DIRTY_MAX {
                self.all_dirty = true;
                self.dirty.clear();
            } else {
                self.dirty.push(origin);
            }
        }
        if !self.gw_all_dirty {
            if self.gw_dirty.len() >= DIRTY_MAX {
                self.gw_all_dirty = true;
                self.gw_dirty.clear();
            } else {
                self.gw_dirty.push(origin);
            }
        }
    }

    /// A direct neighbour changed: any route may have.
    fn touch_all(&mut self) {
        self.all_dirty = true;
        self.dirty.clear();
        self.gw_all_dirty = true;
        self.gw_dirty.clear();
    }

    /// When a route heard at `at` over `hops` expires.
    fn expires(&self, at: Time, hops: u8) -> Time {
        at + self.cfg.announce_every * 7 / 2 * self.scale(hops)
    }

    pub fn me(&self) -> SignPk {
        self.me
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Change forwarding without disconnecting this device or discarding its own routes.
    pub(super) fn set_forwarding(&mut self, on: bool) {
        if self.cfg.relay == on {
            return;
        }
        self.cfg.relay = on;
        if !on {
            self.set_relaying(false);
            self.greet_q.clear();
            self.flush_q.clear();
            for route in self.origins.values_mut() {
                route.pending = None;
            }
        }
        self.next_announce = 0;
    }

    fn step_rng(rng: &mut u64) -> u64 {
        // xorshift64*
        let mut x = *rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        *rng = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn rand(&mut self) -> u64 {
        Self::step_rng(&mut self.rng)
    }

    /// Far routes (beyond the near scope) refresh, and expire, this much slower.
    fn scale(&self, hops: u8) -> u64 {
        if self.cfg.fisheye && hops > NEAR_SCOPE { self.cfg.far_every.max(1) } else { 1 }
    }

    /// How long an origin without routes is remembered (its feasibility
    /// distance keeps stale announcements from forming loops meanwhile).
    fn gc_after(&self) -> Time {
        self.cfg.announce_every * 3 * self.cfg.far_every.max(1) * 2
    }

    /// A via's seqno is recent enough, and it was heard recently enough.
    /// The seqno margin includes `SEQ_FRESH_SLACK_MS` so discrete bucket
    /// rollovers and restart catch-up jumps never invalidate a live route,
    /// regardless of `cfg.announce_every`.
    fn fresh(&self, o: &Origin, v: &Via, now: Time) -> bool {
        let k = self.scale(v.hops);
        v.seq.saturating_add(
            self.cfg.announce_every.saturating_mul(3).saturating_mul(k).saturating_add(SEQ_FRESH_SLACK_MS),
        ) >= o.newest
            && now.saturating_sub(v.at) < self.cfg.announce_every * 7 / 2 * k
    }

    /// Take the effects produced so far, in order.
    pub fn drain(&mut self, buf: &mut Vec<Out>) {
        if buf.is_empty() {
            std::mem::swap(buf, &mut self.out);
        } else {
            buf.append(&mut self.out);
        }
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    #[cfg(test)]
    pub(crate) fn seq_phase(&self) -> u64 {
        self.seq_phase
    }

    // ───────────── neighbours and the internet ─────────────

    /// Whether this device reaches the wider world (IP beyond the mesh).
    pub fn set_internet(&mut self, on: bool) {
        self.internet = on;
    }

    pub fn internet(&self) -> bool {
        self.internet
    }

    /// Our internet cost (measured by the driver), announced as a gateway.
    pub fn set_uplink(&mut self, units: u32) {
        self.uplink = units;
    }

    pub fn set_direct(&mut self, peer: SignPk, direct: bool, now: Time) {
        if peer == self.me {
            return;
        }
        if direct {
            let cfg = &self.cfg;
            self.nbs.entry(peer).or_insert_with(|| Nb::new(cfg, now)).direct = true;
            // a peer in range is reached directly, never through gateways
            self.reach.remove(&peer);
            self.touch_all();
        } else if let Some(n) = self.nbs.get_mut(&peer) {
            n.direct = false;
            if !n.up {
                self.nbs.remove(&peer);
            } else {
                // an internet hop now: it may go idle
                self.next_sweep = self.next_sweep.min(n.last_used + INTERNET_IDLE);
            }
            self.touch_all();
            self.lost_neighbour(peer, now);
        }
    }

    pub fn hop_up(&mut self, peer: SignPk, now: Time) {
        if peer == self.me {
            return;
        }
        let cfg = &self.cfg;
        let n = self.nbs.entry(peer).or_insert_with(|| Nb::new(cfg, now));
        n.up = true;
        n.last_used = now;
        let direct = n.direct;
        self.next_sweep = self.next_sweep.min(now + INTERNET_IDLE);
        if direct {
            self.touch_all();
        } else {
            self.touch(peer); // it is a neighbour now
        }
        self.stats.hop_connections += 1;
        self.dialing.remove(&peer);
        self.backoff.remove(&peer);
        if direct {
            if self.direct_up().all(|k| k == peer) {
                // our first neighbour: announce to the full scope now (what
                // we announced alone reached nobody)
                self.next_announce = self.next_announce.min(now);
                self.force_full = true;
            } else if let Some(a) = self.own.clone() {
                self.stats.announcements_sent += 1;
                self.out.push(Out::Announce { to: peer, ann: a });
            }
            if self.cfg.greet != Greet::Own && self.cfg.relay && !self.greet_q.contains(&peer) {
                self.greet_q.push_back(peer);
            }
            self.greet_next(now);
        }
        self.release(peer, now);
    }

    /// Greet the next new neighbour waiting, if [`GREET_GAP`] has passed
    /// since the last greeting that told anyone anything.
    fn greet_next(&mut self, now: Time) {
        while self.last_greet.is_none_or(|t| now.saturating_sub(t) >= GREET_GAP) {
            let Some(peer) = self.greet_q.pop_front() else { return };
            if self.nbs.get(&peer).is_some_and(|n| n.up && n.direct) && self.greet(peer, now) > 0 {
                self.last_greet = Some(now);
            }
        }
    }

    /// Tell a new direct neighbour our current routes ([`Config::greet`])
    /// that it hasn't sent us itself, as a periodic rebroadcast would:
    /// newest seqno, our cost, within each announcement's scope. What is
    /// new to it travels on from there; what its other neighbours already
    /// have stops at it (it has forwarded that seqno). Advertising updates
    /// our feasibility distances, as in `flush_announcements`. Returns the
    /// routes sent.
    fn greet(&mut self, peer: SignPk, now: Time) -> usize {
        let mut sent = 0;
        let mut keys: Vec<SignPk> = self.origins.keys().filter(|k| **k != peer).copied().collect();
        keys.sort();
        for origin in keys {
            // never back where it came from
            let Some((_, via)) = self.best_route(&origin, now).filter(|(n, _)| *n != peer) else { continue };
            let max_hops = self.cfg.max_hops;
            let near = self.cfg.greet == Greet::Near;
            let Some(o) = self.origins.get_mut(&origin) else { continue };
            let gateway = o.latest.flags & F_GATEWAY != 0;
            if via.seq != o.newest
                || via.hops >= o.latest.scope.min(max_hops)
                || (near && via.hops >= NEAR_SCOPE && !gateway)
                || o.heard.iter().any(|(k, _)| *k == peer)
            {
                continue;
            }
            let mut a = o.latest.clone();
            a.hops = via.hops;
            a.cost = via.cost;
            o.fd = match o.fd {
                Some((s, c)) if s == o.newest => Some((s, c.min(via.cost))),
                _ => Some((o.newest, via.cost)),
            };
            o.retracted = false;
            self.stats.announcements_sent += 1;
            self.out.push(Out::Announce { to: peer, ann: a });
            sent += 1;
        }
        sent
    }

    pub fn hop_down(&mut self, peer: SignPk, now: Time) {
        let Some(n) = self.nbs.get_mut(&peer) else { return };
        n.up = false;
        let direct = n.direct;
        if !direct {
            self.nbs.remove(&peer);
            self.touch(peer);
        } else {
            self.touch_all();
        }
        if let Some(p) = self.pending.remove(&peer) {
            self.stats.dropped_pending += p.frames.len() as u64;
        }
        self.clients.remove(&peer);
        self.lost_neighbour(peer, now);
    }

    /// Routes through `peer` are gone: retract (triggered update) whatever
    /// that leaves us without, and ask for fresh seqnos.
    fn lost_neighbour(&mut self, peer: SignPk, now: Time) {
        self.drop_routes_via(peer, false, now);
    }

    /// Forget the routes through `peer` (`but_its_own`: except the route to
    /// `peer` itself), then retract and ask for fresh seqnos as needed.
    fn drop_routes_via(&mut self, peer: SignPk, but_its_own: bool, now: Time) {
        let affected: Vec<SignPk> = self
            .origins
            .iter_mut()
            .filter(|(k, _)| !(but_its_own && **k == peer))
            .filter_map(|(k, o)| {
                let before = o.via.len();
                o.via.retain(|(n, _)| *n != peer);
                (o.via.len() != before).then_some(*k)
            })
            .collect();
        let mut affected = affected;
        affected.sort();
        if !affected.is_empty() {
            self.gc_check = true;
        }
        for origin in affected {
            self.touch(origin);
            self.after_loss(origin, Some(peer), now);
        }
    }

    pub fn dial_failed(&mut self, peer: SignPk, now: Time) {
        self.dialing.remove(&peer);
        if let Some(p) = self.pending.remove(&peer) {
            self.stats.dropped_pending += p.frames.len() as u64;
        }
        // don't hammer it: back off, doubling
        let wait = self.backoff.get(&peer).map_or(DIAL_BACKOFF_MIN, |(_, w)| (w * 2).min(DIAL_BACKOFF_MAX));
        self.backoff.insert(peer, (now + wait, wait));
        self.next_sweep = self.next_sweep.min(now + wait + DIAL_BACKOFF_MAX);
    }

    /// Measured hop cost in 0.1 ms units (smoothed here).
    pub fn set_cost(&mut self, peer: SignPk, units: u32) {
        if let Some(n) = self.nbs.get_mut(&peer) {
            // Match the driver's cap (`mesh::hop_cost`) and widen before
            // multiplying so a very slow hop never wraps to a low cost.
            let units = units.clamp(1, u32::MAX / 2);
            n.cost = if n.cost == 0 { units } else { ((u64::from(n.cost) * 7 + u64::from(units)) / 8) as u32 };
        }
    }

    /// A neighbour we have a hop connection to, or one in range.
    pub fn is_neighbour(&self, pk: &SignPk) -> bool {
        self.nbs.get(pk).is_some_and(|n| n.direct || n.up)
    }

    fn is_internet_hop(&self, pk: &SignPk) -> bool {
        self.nbs.get(pk).is_some_and(Nb::internet)
    }

    /// Neighbours with a hop connection up: (key, direct).
    pub fn neighbours(&self) -> Vec<(SignPk, bool)> {
        self.nbs.iter().filter(|(_, n)| n.up).map(|(k, n)| (*k, n.direct)).collect()
    }

    fn direct_up(&self) -> impl Iterator<Item = SignPk> + '_ {
        self.nbs.iter().filter(|(_, n)| n.up && n.direct).map(|(k, _)| *k)
    }

    // ───────────── announcements ─────────────

    pub fn announce_due(&self, now: Time) -> bool {
        now >= self.next_announce
    }

    /// The fields of our next announcement: a coarsened, phase-shifted seqno
    /// (still in ms, strictly increasing, boundedly catching up to any seqno
    /// requested by neighbours or relayed seqno requests), our flags, the
    /// fisheye scope and our uplink cost.
    pub fn next_announce(&mut self, wall: u64) -> Origination {
        let coarse = wall.saturating_add(self.seq_phase) / SEQ_BUCKET_MS * SEQ_BUCKET_MS;
        let floor = self.seq_floor.min(coarse.saturating_add(SEQ_CATCHUP_SLACK_MS));
        self.seq_floor = floor;
        self.seq = coarse.max(self.seq.saturating_add(1)).max(floor);
        let full = !self.cfg.fisheye || self.originated.is_multiple_of(self.cfg.far_every.max(1)) || self.force_full;
        self.force_full = false;
        self.originated += 1;
        let scope = if full { self.cfg.max_hops } else { NEAR_SCOPE.min(self.cfg.max_hops) };
        let gateway = self.internet && self.cfg.gateway && self.cfg.relay && !self.metered;
        Origination {
            seq: self.seq,
            flags: if gateway { F_GATEWAY } else { 0 },
            scope,
            uplink: if gateway { self.uplink } else { 0 },
        }
    }

    /// Send our own (signed) announcement to every direct neighbour.
    pub fn originate(&mut self, ann: Announce, now: Time) {
        let every = self.cfg.announce_every;
        let jitter = self.rand() % (every / 4 + 1);
        self.next_announce = now + every - every / 8 + jitter;
        for pk in self.direct_up().collect::<Vec<_>>() {
            self.stats.announcements_sent += 1;
            self.out.push(Out::Announce { to: pk, ann: ann.clone() });
        }
        self.own = Some(ann);
    }

    /// An announcement from a neighbour. `verify` checks the origin's
    /// signature; it runs once per signed identity, after the cheap checks.
    pub fn on_announce(
        &mut self,
        from: SignPk,
        a: Announce,
        now: Time,
        wall: u64,
        verify: impl FnOnce(&Announce) -> bool,
    ) {
        let jitter = 10 + self.rand() % 40;
        if a.origin != from && self.distrusted.get(&from).is_some_and(|t| now < *t) {
            self.stats.announcements_implausible += 1;
            // its route counts for nothing, but it has this seqno: don't
            // send it back (a cost no route can match: never "redundant")
            if let Some(o) = self.origins.get_mut(&a.origin)
                && a.seq == o.newest
                && a.cost != INFINITY
                && !o.heard.iter().any(|(k, _)| *k == from)
            {
                o.heard.push((from, INFINITY));
            }
            return;
        }
        let Some(n) = self.nbs.get_mut(&from) else { return };
        if !n.direct {
            return; // internet hops carry no routing: meshes don't merge
        }
        if !n.ogm_budget.take(1.0, now) {
            self.stats.announcements_limited += 1;
            return;
        }
        let hop_cost = n.hop_cost();
        self.stats.announcements_received += 1;
        if a.origin == self.me {
            return; // our own, echoed back
        }
        if a.seq > wall.saturating_add(SEQ_UPPER_SKEW_MS) || a.seq.saturating_add(SEQ_LOWER_SKEW_MS) < wall {
            self.stats.announcements_stale += 1;
            return;
        }
        let far_window = self
            .cfg
            .announce_every
            .saturating_mul(3)
            .saturating_mul(self.cfg.far_every.max(1))
            .saturating_add(SEQ_FRESH_SLACK_MS);
        let stale_far = self.origins.get(&a.origin).is_some_and(|o| a.seq.saturating_add(far_window) < o.newest);
        let no_route = self.best_route(&a.origin, now).is_none();
        if stale_far && !(a.origin == from && a.hops == 0) && !no_route {
            self.stats.announcements_stale += 1;
            return;
        }
        if implausible(&from, &a) {
            self.distrust(from, now);
            return;
        }
        let verified = verified_id(&a);
        if !self.verified.contains(&verified) {
            if !verify(&a) {
                self.stats.announcements_forged += 1;
                return;
            }
            if self.verified.len() >= self.cfg.verified_max {
                self.verified.clear();
            }
            if self.cfg.verified_max > 0 {
                self.verified.insert(verified);
            }
        }
        // Babel RFC 8966 §3.8.2.2 catch-up: if an origin restarted with a lower
        // coarse phase/seqno (or returned after retraction with the exact same
        // seqno), ask it for `newest + 1` so relays forward the restored route.
        if let Some(o) = self.origins.get(&a.origin)
            && (a.seq < o.newest || (a.origin == from && a.hops == 0 && a.seq == o.newest && o.retracted))
        {
            if a.origin == from && a.hops == 0 {
                if let Some(o) = self.origins.get_mut(&a.origin)
                    && o.last_direct_req.is_none_or(|t| now.saturating_sub(t) >= SEQREQ_GAP)
                {
                    o.last_direct_req = Some(now);
                    let req = SeqReq { origin: a.origin, seq: o.newest.saturating_add(1), hops: 1 };
                    self.stats.seqreqs_sent += 1;
                    self.out.push(Out::SeqReq { to: from, req });
                }
            } else if no_route
                && let Some(o) = self.origins.get_mut(&a.origin)
                && o.last_req.is_none_or(|t| now.saturating_sub(t) >= SEQREQ_GAP)
            {
                o.last_req = Some(now);
                let req = SeqReq { origin: a.origin, seq: o.newest.saturating_add(1), hops: SEQREQ_HOPS };
                self.stats.seqreqs_sent += 1;
                self.out.push(Out::SeqReq { to: from, req });
            }
            if stale_far {
                self.stats.announcements_stale += 1;
                return;
            }
        }
        if a.cost == INFINITY {
            self.on_retraction(from, a.origin, a.seq, now);
            return;
        }
        let hops = a.hops.saturating_add(1);
        if hops > self.cfg.max_hops {
            return;
        }
        let cost = a.cost.saturating_add(hop_cost);
        let relay = self.cfg.relay;
        let forward_scope = a.scope.min(self.cfg.max_hops);
        let (seq, adv) = (a.seq, a.cost);
        let origin = a.origin;
        // before the update: it may stop being a gateway
        self.touch(origin);
        let expires = self.expires(now, hops);
        self.next_expiry = self.next_expiry.min(expires);
        let o = self.origins.entry(a.origin).or_insert_with(|| Origin {
            newest: 0,
            latest: a.clone(),
            via: Vec::new(),
            forwarded: 0,
            flooded: None,
            pending: None,
            fd: None,
            heard: Vec::new(),
            retracted: false,
            last_req: None,
            last_direct_req: None,
            req_forwarded: (0, 0),
            seen: now,
        });
        o.seen = now;
        // If a rebooted origin repeats `o.newest` exactly with updated flags or
        // uplink cost, receivers keep the prior copy until the next periodic announcement.
        if seq > o.newest {
            o.newest = seq;
            o.latest = a;
            o.heard.clear();
            o.req_forwarded = (0, 0);
        }
        if seq == o.newest && !o.heard.iter().any(|(k, _)| *k == from) {
            o.heard.push((from, adv));
        }
        let via = Via { seq, adv, cost, hops, at: now };
        if !o.feasible(&via) {
            self.stats.infeasible += 1;
        }
        match o.via.iter_mut().find(|(k, _)| *k == from) {
            Some((_, v)) => *v = via,
            None => o.via.push((from, via)),
        }
        if o.feasible(&via) {
            o.retracted = false;
        }
        if relay && seq == o.newest && seq > o.forwarded && o.pending.is_none() && hops < forward_scope {
            if o.flooded.is_some_and(|t| now.saturating_sub(t) < ORIGIN_GAP) {
                // an announcement storm: the route stands, the flood stops here
                o.forwarded = seq;
                self.stats.announcements_limited += 1;
            } else {
                // wait a little to hear the cheapest copy (and other relays'),
                // and desynchronize
                o.pending = Some(now + jitter);
                self.flush_q.push(Reverse((now + jitter, origin)));
            }
        }
        // after: it may have become one
        self.touch(origin);
    }

    /// `peer` sent a route no honest relay could have: a black hole
    /// pulling traffic toward itself (it costs nothing to claim "every
    /// device is right next to me", and announcements' hops and cost aren't
    /// signed). Its routes to others go at once, as if it had left
    /// (retractions and seqno requests restore the others), and the routes
    /// it relays are ignored for [`DISTRUST`]. It stays reachable itself:
    /// its own announcements are signed by it and come over its own
    /// authenticated hop connection, which is also why only a direct
    /// neighbour can be blamed.
    fn distrust(&mut self, peer: SignPk, now: Time) {
        self.stats.announcements_implausible += 1;
        if self.distrusted.len() >= DISTRUST_MAX {
            self.distrusted.retain(|_, t| now < *t);
            if self.distrusted.len() >= DISTRUST_MAX
                && let Some(k) = self.distrusted.iter().min_by_key(|(k, t)| (**t, k.0)).map(|(k, _)| *k)
            {
                self.distrusted.remove(&k);
            }
        }
        self.distrusted.insert(peer, now + DISTRUST);
        self.stats.neighbours_distrusted += 1;
        self.next_sweep = self.next_sweep.min(now + DISTRUST);
        self.drop_routes_via(peer, true, now);
    }

    /// `from` no longer routes to `origin` (as of `seq`).
    fn on_retraction(&mut self, from: SignPk, origin: SignPk, seq: u64, now: Time) {
        let Some(o) = self.origins.get_mut(&origin) else { return };
        let before = o.via.len();
        o.via.retain(|(n, v)| !(*n == from && v.seq <= seq));
        if o.via.len() != before {
            self.gc_check |= o.via.is_empty();
            self.touch(origin);
            self.after_loss(origin, Some(from), now);
        }
    }

    /// We lost a route to `origin`: if no feasible one is left, tell our
    /// neighbours at once (retraction) and ask for a fresh seqno, which
    /// makes the remaining (or new) routes feasible again.
    fn after_loss(&mut self, origin: SignPk, except: Option<SignPk>, now: Time) {
        let feasible_left = {
            let Some(o) = self.origins.get(&origin) else { return };
            o.via.iter().any(|(n, v)| o.feasible(v) && self.fresh(o, v, now) && self.nbs.get(n).is_some_and(|n| n.up))
        };
        if feasible_left {
            return;
        }
        let targets: Vec<SignPk> = self.direct_up().filter(|k| Some(*k) != except && *k != origin).collect();
        let Some(o) = self.origins.get_mut(&origin) else { return };
        if o.fd.is_some() && !o.retracted {
            o.retracted = true;
            let mut a = o.latest.clone();
            a.cost = INFINITY;
            for t in &targets {
                self.stats.retractions_sent += 1;
                self.out.push(Out::Announce { to: *t, ann: a.clone() });
            }
        }
        if o.last_req.is_none_or(|t| now.saturating_sub(t) >= SEQREQ_GAP) {
            o.last_req = Some(now);
            let req = SeqReq { origin, seq: o.newest + 1, hops: SEQREQ_HOPS };
            for t in targets {
                self.stats.seqreqs_sent += 1;
                self.out.push(Out::SeqReq { to: t, req });
            }
        }
    }

    /// A neighbour asks for an announcement of `req.origin` at least as
    /// new as `req.seq`.
    pub fn on_seqreq(&mut self, from: SignPk, req: SeqReq, now: Time) {
        if !self.nbs.get(&from).is_some_and(|n| n.direct && n.up) {
            return;
        }
        if req.origin == self.me {
            let need_bump = req.seq > self.seq && req.seq > self.seq_floor;
            self.seq_floor = self.seq_floor.max(req.seq);
            let due = self.last_forced.map_or(now, |t| now.max(t + FORCED_GAP));
            if due == now || (need_bump && self.next_announce > due) {
                self.last_forced = Some(due);
                self.next_announce = self.next_announce.min(due); // answer with a fresh one ...
                self.force_full = true; // ... that reaches the requester
            }
            return;
        }
        let best = self.best_route(&req.origin, now);
        let Some(o) = self.origins.get_mut(&req.origin) else { return };
        if o.newest >= req.seq
            && let Some((_, via)) = best
            && via.seq == o.newest
        {
            // we have it: send our current advertisement back
            let mut a = o.latest.clone();
            a.hops = via.hops;
            a.cost = via.cost;
            self.out.push(Out::Announce { to: from, ann: a });
            return;
        }
        if req.hops > 1 && (req.seq, req.hops) > o.req_forwarded {
            // toward the origin: along any route we still know
            let next = o
                .via
                .iter()
                .filter(|(n, _)| *n != from && self.nbs.get(n).is_some_and(|n| n.up && n.direct))
                .min_by_key(|(n, v)| (v.cost, n.0))
                .map(|(n, _)| *n);
            if let Some(n) = next {
                o.req_forwarded = (req.seq, req.hops);
                self.stats.seqreqs_sent += 1;
                self.out.push(Out::SeqReq { to: n, req: SeqReq { hops: req.hops - 1, ..req } });
            }
        }
    }

    /// Pass on announcements whose jitter has run out: once per sequence
    /// number, with our best cost, to direct neighbours that don't have it
    /// yet (not back where it came from); not at all in a dense
    /// neighbourhood where enough others already did.
    fn flush_announcements(&mut self, now: Time) {
        let mut due: Vec<SignPk> = Vec::new();
        while let Some(&Reverse((t, k))) = self.flush_q.peek() {
            if t > now {
                break;
            }
            self.flush_q.pop();
            if self.origins.get(&k).is_some_and(|o| o.pending.is_some_and(|t| t <= now)) {
                due.push(k);
            }
        }
        if due.is_empty() {
            return;
        }
        due.sort();
        due.dedup();
        let direct: Vec<SignPk> = self.direct_up().collect();
        let dense = self.cfg.flood_reduction && direct.len() >= DENSE;
        for origin in due {
            let best = self.best_route(&origin, now);
            self.touch(origin); // its feasibility distance may change
            let Some(o) = self.origins.get_mut(&origin) else { continue };
            o.pending = None;
            self.gc_check |= o.via.is_empty();
            let newest = o.newest;
            o.forwarded = newest;
            o.flooded = Some(now);
            let Some((_, via)) = best.filter(|(_, v)| v.seq == newest) else { continue };
            if dense && o.heard.iter().filter(|(_, adv)| *adv <= via.cost).count() >= REDUNDANT {
                self.stats.announcements_suppressed += 1;
                continue;
            }
            let mut a = o.latest.clone();
            a.hops = via.hops;
            a.cost = via.cost;
            // Babel: the feasibility distance is the best we advertised
            o.fd = match o.fd {
                Some((s, c)) if s == newest => Some((s, c.min(via.cost))),
                _ => Some((newest, via.cost)),
            };
            o.retracted = false;
            for pk in &direct {
                if *pk == origin || o.heard.iter().any(|(k, _)| k == pk) {
                    continue;
                }
                self.stats.announcements_sent += 1;
                self.out.push(Out::Announce { to: *pk, ann: a.clone() });
            }
        }
    }

    // ───────────── routes ─────────────

    /// Fresh, feasible routes to `origin` through direct neighbours:
    /// (neighbour, via), cheapest first.
    fn routes(&self, origin: &SignPk, now: Time) -> Vec<(SignPk, Via)> {
        let Some(o) = self.origins.get(origin) else { return Vec::new() };
        let mut v: Vec<(SignPk, Via)> = o
            .via
            .iter()
            .filter(|(n, via)| {
                o.feasible(via) && self.fresh(o, via, now) && self.nbs.get(n).is_some_and(|n| n.up && n.direct)
            })
            .copied()
            .collect();
        v.sort_by_key(|(n, via)| (via.cost, n.0));
        v
    }

    /// The cheapest of [`Self::routes`] not through `except`, without
    /// building the list (it's the first such entry of the sorted list:
    /// keys are unique per neighbour).
    fn best_route_except(&self, origin: &SignPk, except: Option<&SignPk>, now: Time) -> Option<(SignPk, Via)> {
        let o = self.origins.get(origin)?;
        o.via
            .iter()
            .filter(|(n, via)| {
                Some(n) != except
                    && o.feasible(via)
                    && self.fresh(o, via, now)
                    && self.nbs.get(n).is_some_and(|n| n.up && n.direct)
            })
            .min_by_key(|(n, via)| (via.cost, n.0))
            .copied()
    }

    fn best_route(&self, origin: &SignPk, now: Time) -> Option<(SignPk, Via)> {
        self.best_route_except(origin, None, now)
    }

    /// `hop` is a direct neighbour that announced a route to `dst` (not `dst`
    /// itself).
    fn is_route_via(&self, dst: &SignPk, hop: &SignPk) -> bool {
        hop != dst && self.origins.get(dst).is_some_and(|o| o.via.iter().any(|(k, _)| k == hop))
    }

    /// The cheapest route to `dst` not through `except` nor a hop suspected
    /// for it. Any feasible route is loop-free (Babel), not only the best,
    /// so taking the next one when the best is suspected keeps that.
    fn best_unsuspected_route(&self, dst: &SignPk, except: Option<&SignPk>, now: Time) -> Option<(SignPk, Via)> {
        let Some(sus) = self.suspects.get(dst) else { return self.best_route_except(dst, except, now) };
        let o = self.origins.get(dst)?;
        o.via
            .iter()
            .filter(|(n, via)| {
                Some(n) != except
                    && !sus.iter().any(|(k, until)| k == n && now < *until)
                    && o.feasible(via)
                    && self.fresh(o, via, now)
                    && self.nbs.get(n).is_some_and(|n| n.up && n.direct)
            })
            .min_by_key(|(n, via)| (via.cost, n.0))
            .copied()
    }

    /// End-to-end feedback from the transport about our own packets to
    /// `dst`: a whole retransmission timeout went by with nothing
    /// acknowledged (`acked = false`), or an acknowledgement came back
    /// (`true`). The driver sees the acknowledgements (relays can't: they're
    /// inside the end-to-end encryption), and its timeout follows the
    /// measured round trip, so a slow path isn't mistaken for a dead one.
    ///
    /// After `SUSPECT_STRIKES` timeouts in a row through the same next
    /// hop, over at least `SUSPECT_SILENCE` plus twice the route's cost,
    /// that hop is suspected for `dst` for `SUSPECT_FOR`: our packets (and
    /// those we relay to `dst`) take the next feasible route; with none
    /// left, still the best (dropping can't deliver, and suspicion can be
    /// wrong), while the store-and-forward carrier spreads the bundle
    /// (`Carrier::doubt`). Custody hand-offs aren't steered by it: in a
    /// network of brief contacts that cost more than it saved
    /// (docs/SIMULATION.md §4, fixed 21). A black hole that lies plausibly
    /// pulls in routes nothing in an announcement can refute; what it can't
    /// fake is the destination's acknowledgements. A lost packet on a slow
    /// link doesn't count: one acknowledgement clears the strikes.
    ///
    /// Returns whether the timeout counted against a mesh route (then the
    /// store-and-forward carrier shouldn't trust that route with every copy
    /// of a bundle either: `Carrier::doubt`).
    pub fn feedback(&mut self, dst: SignPk, acked: bool, now: Time) -> bool {
        if acked {
            self.strikes.remove(&dst);
            return false;
        }
        let Some(hop) = self.sent_via.get(&dst).copied() else { return false };
        self.strike(dst, hop, now, now)
    }

    /// The same evidence from the node's QUIC connections, one path at a
    /// time: our path to `dst` through first hop `via` (the mesh address
    /// `mesh(dst, via)`) has had no authenticated packet back since
    /// `silent_since` while we kept sending on it (`Some`), or carries them
    /// (`None`). Only packets QUIC decrypted count, so a relay can't fake
    /// either: it can only drop. A path that says so (two silences, as for
    /// [`Router::feedback`]) is suspected for `dst`, and the routes offered
    /// for it ([`Out::RouteUp`]) move to the next route. Returns whether it
    /// counted against a mesh route.
    pub fn path_feedback(&mut self, dst: SignPk, via: SignPk, silent_since: Option<Time>, now: Time) -> bool {
        match silent_since {
            None => {
                if self.strikes.get(&dst).is_some_and(|(h, _, _)| *h == via) {
                    self.strikes.remove(&dst);
                }
                false
            }
            Some(since) => self.strike(dst, via, since, now),
        }
    }

    /// A timeout through `hop` toward `dst`, silent since `since`.
    fn strike(&mut self, dst: SignPk, hop: SignPk, since: Time, now: Time) -> bool {
        // only a mesh route that still claims to reach it is judged: a link
        // that broke, or a destination behind a gateway or the internet
        // (perhaps offline), says nothing about the hop
        if !self.is_route_via(&dst, &hop) || !self.nbs.get(&hop).is_some_and(|n| n.up && n.direct) {
            self.strikes.remove(&dst);
            return false;
        }
        let (n, since) = match self.strikes.get(&dst) {
            Some((h, n, first)) if *h == hop => (n.saturating_add(1), since.min(*first)),
            _ => (1, since),
        };
        let cost =
            self.origins.get(&dst).and_then(|o| o.via.iter().find(|(k, _)| *k == hop)).map_or(0, |(_, v)| v.cost);
        let silence = SUSPECT_SILENCE + 2 * cost as Time / 10;
        if n < SUSPECT_STRIKES || now.saturating_sub(since) < silence {
            bounded_insert(&mut self.strikes, dst, (hop, n, since));
            return true;
        }
        self.strikes.remove(&dst);
        if !self.suspects.contains_key(&dst) && self.suspects.len() >= FEEDBACK_MAX {
            self.suspects.retain(|_, v| v.iter().any(|(_, t)| now < *t));
            if self.suspects.len() >= FEEDBACK_MAX
                && let Some(k) = self.suspects.keys().next().copied()
            {
                self.suspects.remove(&k);
            }
        }
        let v = self.suspects.entry(dst).or_default();
        v.retain(|(k, t)| *k != hop && now < *t);
        if v.len() >= SUSPECTS_PER_DST {
            v.remove(0);
        }
        v.push((hop, now + SUSPECT_FOR));
        self.stats.hops_suspected += 1;
        self.next_sweep = self.next_sweep.min(now + SUSPECT_FOR);
        self.touch(dst); // the routes offered for it change
        // The other routes may be infeasible: we advertised the cheap one
        // (Babel's feasibility distance). A fresh seqno from the origin
        // makes them usable, as after a loss.
        if self.best_unsuspected_route(&dst, None, now).is_none() {
            let targets: Vec<SignPk> = self.direct_up().filter(|k| *k != hop && *k != dst).collect();
            if let Some(o) = self.origins.get_mut(&dst)
                && o.last_req.is_none_or(|t| now.saturating_sub(t) >= SEQREQ_GAP)
            {
                o.last_req = Some(now);
                let req = SeqReq { origin: dst, seq: o.newest + 1, hops: SEQREQ_HOPS };
                for t in targets {
                    self.stats.seqreqs_sent += 1;
                    self.out.push(Out::SeqReq { to: t, req });
                }
            }
        }
        true
    }

    /// The neighbour toward `dst` inside the mesh (no gateways, no internet).
    pub fn next_hop_local(&self, dst: &SignPk, now: Time) -> Option<SignPk> {
        if self.nbs.get(dst).is_some_and(|n| n.up) {
            return Some(*dst);
        }
        self.best_route(dst, now).map(|(n, _)| n)
    }

    /// Gateways reachable through the mesh: (gateway, total cost = mesh +
    /// uplink, mesh cost, first hop), cheapest total first.
    fn gateway_routes(&self, now: Time) -> Vec<(SignPk, u32, u32, SignPk)> {
        let mut v: Vec<(SignPk, u32, u32, SignPk)> =
            self.origins.keys().filter_map(|g| self.gateway_route(g, now).map(|(t, m, n)| (*g, t, m, n))).collect();
        v.sort_by_key(|(g, total, _, _)| (*total, g.0));
        v
    }

    /// `g`'s entry in [`Self::gateway_routes`]: (total, mesh, first hop).
    fn gateway_route(&self, g: &SignPk, now: Time) -> Option<(u32, u32, SignPk)> {
        let o = self.origins.get(g).filter(|o| o.latest.flags & F_GATEWAY != 0)?;
        self.best_route(g, now).map(|(n, via)| (via.cost.saturating_add(o.latest.uplink), via.cost, n))
    }

    /// [`Self::gateway_routes`], reusing the last answer while it holds:
    /// no gateway's routes changed and no route can have expired since.
    fn gateway_routes_cached(&mut self, now: Time) -> &[(SignPk, u32, u32, SignPk)] {
        if now >= self.next_expiry || self.gw_all_dirty {
            // a route may have gone stale since the table was made: redo it all
            self.gw_all_dirty = false;
            self.gw_dirty.clear();
            self.gw_table = self.origins.keys().filter_map(|g| self.gateway_route(g, now).map(|r| (*g, r))).collect();
            self.gw_sorted = None;
            self.gw_pick = None;
        } else if !self.gw_dirty.is_empty() {
            let mut dirty = std::mem::take(&mut self.gw_dirty);
            dirty.sort();
            dirty.dedup();
            for g in &dirty {
                let new = self.gateway_route(g, now);
                if new != self.gw_table.get(g).copied() {
                    match new {
                        Some(r) => self.gw_table.insert(*g, r),
                        None => self.gw_table.remove(g),
                    };
                    self.gw_sorted = None;
                    self.gw_pick = None;
                }
            }
            self.gw_dirty = dirty;
            self.gw_dirty.clear();
        }
        if self.gw_sorted.is_none() {
            let mut v: Vec<(SignPk, u32, u32, SignPk)> =
                self.gw_table.iter().map(|(g, (t, m, n))| (*g, *t, *m, *n)).collect();
            v.sort_by_key(|(g, total, _, _)| (*total, g.0));
            self.gw_sorted = Some(v);
        }
        self.gw_sorted.as_deref().unwrap_or_default()
    }

    /// Gateways we'd publish in our record, with our mesh cost to each: the
    /// cheapest by total cost, through distinct first hops where possible,
    /// at most `gateways` of them.
    pub fn gateways_with_cost(&self, now: Time) -> Vec<(SignPk, u32)> {
        let all = self.gateway_routes(now);
        Self::pick_gateways(&all, self.cfg.gateways)
    }

    fn pick_gateways(all: &[(SignPk, u32, u32, SignPk)], gateways: usize) -> Vec<(SignPk, u32)> {
        let want = gateways.max(1);
        let mut pick: Vec<(SignPk, u32)> = Vec::new();
        let mut hops: Vec<SignPk> = Vec::new();
        for (g, _, mesh, first) in all {
            if pick.len() < want && !hops.contains(first) {
                pick.push((*g, *mesh));
                hops.push(*first);
            }
        }
        for (g, _, mesh, _) in all {
            if pick.len() < want && !pick.iter().any(|(k, _)| k == g) {
                pick.push((*g, *mesh));
            }
        }
        pick
    }

    /// Our best gateways, cheapest total first (the waypoints for anyone
    /// we have no route to, while we have no internet).
    pub fn gateways(&self, now: Time) -> Vec<SignPk> {
        self.gateways_with_cost(now).into_iter().map(|(g, _)| g).collect()
    }

    /// The gateways our current record names (none while we have the internet).
    pub fn my_gateways(&self) -> &[SignPk] {
        &self.my_gateways
    }

    /// Devices reachable through the mesh (local routes) right now.
    pub fn reachable(&self) -> Vec<SignPk> {
        let mut v: Vec<SignPk> = self.published.keys().copied().collect();
        v.sort();
        v
    }

    pub fn is_gateway(&self, pk: &SignPk) -> bool {
        self.origins.get(pk).is_some_and(|o| o.latest.flags & F_GATEWAY != 0)
    }

    /// The first hops of the routes to `dst` offered as QUIC paths now.
    pub fn offered(&self, dst: &SignPk) -> Vec<SignPk> {
        self.published.get(dst).cloned().unwrap_or_default()
    }

    /// Hops to `dst` leaving through `via` (a local route), or `None`.
    pub fn route_hops(&self, dst: &SignPk, via: &SignPk) -> Option<u8> {
        self.origins.get(dst)?.via.iter().find(|(k, _)| k == via).map(|(_, v)| v.hops)
    }

    /// The routes offered for `origin` now, given what was offered before
    /// (`None`: none). Idempotent: with nothing changed, the answer is what
    /// is already offered (incumbents only get cheaper), so `publish` only
    /// revisits origins that changed.
    fn offer(&self, origin: &SignPk, now: Time) -> Option<Vec<SignPk>> {
        if *origin == self.me || self.is_neighbour(origin) {
            return None;
        }
        let current = self.published.get(origin);
        let mut routes = self.routes(origin, now);
        // not through a hop suspected for it, while another route remains
        if let Some(sus) = self.suspects.get(origin) {
            let ok = |n: &SignPk| !sus.iter().any(|(k, until)| k == n && now < *until);
            if routes.iter().any(|(n, _)| ok(n)) {
                routes.retain(|(n, _)| ok(n));
            }
        }
        let best = routes.first().map(|(_, v)| v.cost)?;
        let limit = best.saturating_mul(ROUTE_COST_FACTOR).saturating_add(ROUTE_COST_SLACK);
        routes.retain(|(_, v)| v.cost <= limit);
        let sticky = |n: &SignPk, c: u32| {
            if current.is_some_and(|ws| ws.contains(n)) { (c as u64 * STICKY_PERCENT as u64 / 100) as u32 } else { c }
        };
        routes.sort_by_key(|(n, v)| (sticky(n, v.cost), n.0));
        routes.truncate(self.cfg.routes.max(1));
        Some(routes.into_iter().map(|(n, _)| n).collect())
    }

    /// Recompute the routes offered per destination; report the changes.
    fn publish(&mut self, now: Time) {
        let mut keys: Vec<SignPk> = if self.all_dirty {
            self.origins.keys().chain(self.published.keys()).copied().collect()
        } else {
            std::mem::take(&mut self.dirty)
        };
        self.all_dirty = false;
        self.dirty.clear();
        if keys.is_empty() {
            return;
        }
        keys.sort();
        keys.dedup();
        let mut downs: Vec<(SignPk, SignPk)> = Vec::new();
        let mut ups: Vec<(SignPk, SignPk)> = Vec::new();
        for dst in keys {
            let want = self.offer(&dst, now);
            let had = self.published.get(&dst);
            for w in had.into_iter().flatten() {
                if want.as_ref().is_none_or(|k| !k.contains(w)) {
                    downs.push((dst, *w));
                }
            }
            for w in want.iter().flatten() {
                if had.is_none_or(|h| !h.contains(w)) {
                    ups.push((dst, *w));
                }
            }
            match want {
                Some(w) => {
                    self.published.insert(dst, w);
                }
                None => {
                    self.published.remove(&dst);
                }
            }
        }
        downs.sort();
        for (dst, via) in downs {
            self.out.push(Out::RouteDown { dst, via });
        }
        ups.sort();
        for (dst, via) in ups {
            self.out.push(Out::RouteUp { dst, via });
        }
    }

    // ───────────── data ─────────────

    /// A packet of ours for `dst`, through `waypoint`. Data never goes to
    /// a neighbour through the mesh (a direct path always wins; this also
    /// keeps hop connections off the mesh); control messages may.
    pub fn send(&mut self, dst: SignPk, waypoint: SignPk, payload: Bytes, control: bool, now: Time) -> bool {
        if !control && self.is_neighbour(&dst) {
            self.stats.dropped_no_route += 1;
            return false;
        }
        let f = Frame {
            ttl: self.cfg.max_hops.saturating_mul(2).saturating_add(2),
            reached: false,
            control,
            dst,
            src: self.me,
            waypoint,
            id: self.next_id,
            offset: 0,
            total: payload.len().min(u16::MAX as usize) as u16,
            payload,
        };
        self.next_id = self.next_id.wrapping_add(1);
        self.stats.frames_sent += 1;
        self.route(f, None, now);
        true
    }

    /// A frame from neighbour `from`.
    pub fn on_frame(&mut self, from: SignPk, f: Frame, now: Time) {
        if let Some(n) = self.nbs.get_mut(&from) {
            n.last_used = now;
        }
        self.route(f, Some(from), now);
    }

    /// Deliver, pass `f` one hop on, or park it while a lookup or dial
    /// runs. `from`: the neighbour it came from (`None`: ours).
    fn route(&mut self, mut f: Frame, from: Option<SignPk>, now: Time) {
        if !f.reached && f.waypoint == self.me {
            f.reached = true;
        }
        if f.dst == self.me {
            self.deliver(f, from, now);
            return;
        }
        if f.src == self.me && from.is_some() {
            self.stats.dropped_no_route += 1; // our own packet came back: a loop
            return;
        }
        if from.is_some() {
            if !self.cfg.relay {
                self.stats.dropped_not_relaying += 1;
                return;
            }
            if f.ttl <= 1 {
                self.stats.dropped_ttl += 1;
                return;
            }
        }
        let target = if f.reached { f.dst } else { f.waypoint };
        match self.next_hop(&target, from.as_ref(), true, now) {
            Next::Via(next) => {
                // ours, along a mesh route: what `feedback` judges
                if from.is_none() && !f.control && self.is_route_via(&target, &next) {
                    bounded_insert(&mut self.sent_via, target, next);
                }
                self.forward(f, from, next, now)
            }
            Next::Wait(key) => self.park(key, f, from, now),
            Next::Drop | Next::Unreachable => self.stats.dropped_no_route += 1,
        }
    }

    /// `avoid`: steer clear of next hops suspected for `target` (packets,
    /// not custody: [`Router::feedback`]).
    fn next_hop(&mut self, target: &SignPk, from: Option<&SignPk>, avoid: bool, now: Time) -> Next {
        // 1. a neighbour (direct, or an internet hop already up)
        if Some(target) != from && self.nbs.get(target).is_some_and(|n| n.up) {
            // between two internet hops only as the relay of one of them
            if let Some(f) = from
                && self.is_internet_hop(f)
                && self.is_internet_hop(target)
                && !self.relays_for(f, target)
            {
                return Next::Drop;
            }
            return Next::Via(*target);
        }
        // 2. a mesh route, not through a hop suspected for the target if
        // there is another (if every one is, the best: dropping can't
        // deliver, and suspicion can be wrong)
        let unsuspected = if avoid { self.best_unsuspected_route(target, from, now) } else { None };
        if let Some((n, _)) = unsuspected.or_else(|| self.best_route_except(target, from, now)) {
            return Next::Via(n);
        }
        let from_internet = from.is_some_and(|f| self.is_internet_hop(f));
        if self.internet {
            // 3. over the internet: never a lookup or a dial for what came
            // from the internet (a relay carries only between hops that
            // are up), and mesh → internet only as a gateway
            if from_internet || (from.is_some() && (!self.cfg.gateway || self.metered)) {
                return Next::Drop;
            }
            if self.nbs.get(target).is_some_and(|n| n.direct) {
                return Next::Drop; // in range but no hop connection yet
            }
            match self.reach.get(target) {
                Some(r) if r.until > now => {
                    if r.gateways.is_empty() {
                        return self.dial_or_wait(*target, now);
                    }
                    match self.record_gateway(&r.gateways, from, false) {
                        // its gateway backing off: hold on, it has a way in
                        Some(g) => match self.dial_or_wait(g, now) {
                            Next::Unreachable => Next::Drop,
                            n => n,
                        },
                        None => Next::Drop,
                    }
                }
                Some(r) if r.until.saturating_add(REACH_STALE) > now => {
                    // Out of date: look it up again, and meanwhile keep
                    // using a hop to one of its gateways that is up (it was
                    // working a moment ago; a stale record never starts a
                    // dial). Traffic through a gateway doesn't stall for a
                    // lookup every REACH_TTL.
                    let up = self.record_gateway(&r.gateways, from, true);
                    self.resolve(*target);
                    match up {
                        Some(g) => Next::Via(g),
                        None => Next::Wait(*target),
                    }
                }
                _ => {
                    self.resolve(*target);
                    Next::Wait(*target)
                }
            }
        } else {
            // 4. no internet: the default route, to the gateway with the
            // lowest total cost
            let first = self
                .gateway_routes_cached(now)
                .iter()
                .find(|(g, _, _, n)| Some(n) != from && Some(g) != from)
                .map(|r| r.3);
            match first {
                Some(first) => Next::Via(first),
                None => Next::Drop,
            }
        }
    }

    /// Look `target`'s record up, unless a lookup is under way.
    fn resolve(&mut self, target: SignPk) {
        if self.resolving.insert(target) {
            self.stats.resolves += 1;
            self.out.push(Out::Resolve(target));
        }
    }

    /// Which of a record's gateways to go through: the lowest record cost
    /// (its mesh cost to the target) + internet hop cost (`only_up`: among
    /// those we have a hop up to).
    ///
    /// The gateways of one record sit in one mesh around the target, so the
    /// internet between us and each of them is about the same. A hop not
    /// measured yet (or not up) is costed as the cheapest measured hop to
    /// one of them, and only without any as [`DEFAULT_INTERNET_COST`]: a
    /// measured cost includes the round trip *and* the time to move 64 KiB,
    /// so a flat guess would make every gateway we haven't tried look
    /// cheaper than the one carrying our traffic, and each one in turn
    /// would be dialled while that traffic waits. On equal cost, a hop that
    /// is up wins: no dial.
    fn record_gateway(&self, gateways: &[(SignPk, u32)], from: Option<&SignPk>, only_up: bool) -> Option<SignPk> {
        let measured = |g: &SignPk| self.nbs.get(g).filter(|n| n.up && n.cost > 0).map(Nb::hop_cost);
        let known = gateways.iter().filter(|(g, _)| self.is_internet_hop(g)).filter_map(|(g, _)| measured(g)).min();
        gateways
            .iter()
            .filter(|(g, _)| *g != self.me && Some(g) != from)
            .filter_map(|(g, c)| {
                let up = self.nbs.get(g).is_some_and(|n| n.up);
                if only_up && !up {
                    return None;
                }
                let hop = measured(g).or(known).unwrap_or(DEFAULT_INTERNET_COST);
                Some((c.saturating_add(hop), !up, *g))
            })
            .min()
            .map(|(_, _, g)| g)
    }

    /// Where data for `dst` can be handed on *now*, hop by hop (custody
    /// transfer of store-and-forward bundles): the same choice as for
    /// packets, may start a lookup or a dial.
    pub fn toward(&mut self, dst: &SignPk, now: Time) -> Toward {
        if *dst == self.me {
            return Toward::Nowhere;
        }
        match self.next_hop(dst, None, false, now) {
            Next::Via(n) => Toward::Hop(n),
            Next::Wait(_) => Toward::Soon,
            Next::Drop => Toward::Nowhere,
            Next::Unreachable => Toward::Unreachable,
        }
    }

    fn dial_or_wait(&mut self, peer: SignPk, now: Time) -> Next {
        if self.nbs.get(&peer).is_some_and(|n| n.up) {
            return Next::Via(peer);
        }
        if self.backoff.get(&peer).is_some_and(|(at, _)| now < *at) {
            self.stats.dropped_backoff += 1;
            return Next::Unreachable;
        }
        if !self.dialing.contains_key(&peer) {
            let open = self.nbs.values().filter(|n| n.internet()).count() + self.dialing.len();
            if open >= self.cfg.max_internet_hops {
                return Next::Drop;
            }
            self.dialing.insert(peer, now);
            self.next_sweep = self.next_sweep.min(now + DIAL_GIVE_UP);
            self.stats.dials += 1;
            self.out.push(Out::Dial(peer));
        }
        Next::Wait(peer)
    }

    fn park(&mut self, key: SignPk, f: Frame, from: Option<SignPk>, now: Time) {
        if !self.pending.contains_key(&key) && self.pending.len() >= PENDING_KEYS {
            self.stats.dropped_pending += 1;
            return;
        }
        self.next_sweep = self.next_sweep.min(now + PENDING_TIMEOUT);
        let p = self.pending.entry(key).or_insert_with(|| Pending { frames: VecDeque::new(), since: now });
        if p.frames.len() >= PENDING_FRAMES {
            p.frames.pop_front(); // the oldest is likeliest retransmitted already
            self.stats.dropped_pending += 1;
        }
        p.frames.push_back((f, from));
    }

    /// Route again what waited on `key`.
    fn release(&mut self, key: SignPk, now: Time) {
        let Some(p) = self.pending.remove(&key) else { return };
        for (f, from) in p.frames {
            self.route(f, from, now);
        }
    }

    fn forward(&mut self, mut f: Frame, from: Option<SignPk>, next: SignPk, now: Time) {
        if let Some(from) = from {
            f.ttl -= 1;
            let len = f.payload.len() as f64;
            let neighbour_ok = self.nbs.get_mut(&from).is_some_and(|n| n.budget.take(len, now));
            if !neighbour_ok || !self.total_budget.take(len, now) {
                self.stats.dropped_budget += 1;
                return;
            }
            let (from_inet, to_inet) = (self.is_internet_hop(&from), self.is_internet_hop(&next));
            if from_inet && to_inet {
                if !self.internet_budget.take(len, now) {
                    self.stats.dropped_budget += 1;
                    return;
                }
                self.stats.relayed_internet += 1;
            } else if from_inet != to_inet {
                if !self.gateway_budget.take(len, now) {
                    self.stats.dropped_budget += 1;
                    return;
                }
                if to_inet {
                    self.stats.gateway_out += 1;
                } else {
                    self.stats.gateway_in += 1;
                }
            }
            self.stats.frames_relayed += 1;
            self.stats.bytes_relayed += f.payload.len() as u64;
        }
        if let Some(n) = self.nbs.get_mut(&next) {
            n.last_used = now;
        }
        self.out.push(Out::Frame { to: next, frame: f, relayed: from.is_some() });
    }

    fn deliver(&mut self, f: Frame, via: Option<SignPk>, now: Time) {
        if f.offset == 0 && f.payload.len() == f.total as usize {
            self.stats.frames_delivered += 1;
            self.out.push(if f.control {
                Out::Control { from: f.src, via, payload: f.payload }
            } else {
                Out::Deliver { src: f.src, waypoint: f.waypoint, payload: f.payload }
            });
            return;
        }
        let key = (f.src, f.id);
        if !self.reasm.contains_key(&key) && self.reasm.len() >= REASM_MAX {
            return;
        }
        self.next_sweep = self.next_sweep.min(now + REASM_TIMEOUT);
        let r = self.reasm.entry(key).or_insert_with(|| Reasm {
            buf: vec![0; f.total as usize],
            got: 0,
            at: now,
            waypoint: f.waypoint,
            control: f.control,
        });
        let at = f.offset as usize;
        if r.buf.len() != f.total as usize || at + f.payload.len() > r.buf.len() {
            return;
        }
        r.buf[at..at + f.payload.len()].copy_from_slice(&f.payload);
        r.got += f.payload.len();
        if r.got >= r.buf.len()
            && let Some(r) = self.reasm.remove(&key)
        {
            self.stats.frames_delivered += 1;
            let payload = Bytes::from(r.buf);
            self.out.push(if r.control {
                Out::Control { from: f.src, via: None, payload }
            } else {
                Out::Deliver { src: f.src, waypoint: r.waypoint, payload }
            });
        }
    }

    // ───────────── relays ─────────────

    /// Our uplink is metered (mobile data): we stop being a gateway and a
    /// relay, so nobody else's traffic is paid for by this device. Relaying
    /// between nearby devices goes on: it costs no data.
    pub fn set_metered(&mut self, on: bool) {
        if self.metered == on {
            return;
        }
        self.metered = on;
        if on {
            self.relaying = false;
            self.clients.clear();
        }
        // the gateway flag in our announcement changed
        self.next_announce = 0;
    }

    pub fn metered(&self) -> bool {
        self.metered
    }

    /// Whether we take relay clients. The driver turns it on while the
    /// internet can reach this device (and it isn't on a metered uplink).
    pub fn set_relaying(&mut self, on: bool) {
        self.relaying = on && self.cfg.relay && self.cfg.internet_relay && !self.metered;
        if !self.relaying {
            self.clients.clear();
        }
    }

    pub fn relaying(&self) -> bool {
        self.relaying
    }

    /// `peer`, connected to us over the internet, asks us to be its relay
    /// (and again every [`RELAY_REFRESH`]). `false`: we aren't one, or we
    /// are full. The caller has checked the request came from `peer`
    /// itself ([`Out::Control`]'s `via`).
    ///
    /// `known`: it is a device we know (a contact, someone in our chats).
    /// When we are full, one of those takes the place of the stranger that
    /// asked longest ago, so strangers filling every place don't keep the
    /// people we know out.
    pub fn relay_join(&mut self, peer: SignPk, known: bool, now: Time) -> bool {
        if !self.relaying || !self.internet || !self.is_internet_hop(&peer) {
            return false;
        }
        if !self.clients.contains_key(&peer) && self.clients.len() >= self.cfg.max_relay_clients {
            let stranger = self
                .clients
                .iter()
                .filter(|(_, (_, known))| !known)
                .min_by_key(|(k, (t, _))| (*t, **k))
                .map(|(k, _)| *k);
            match stranger {
                Some(out) if known => {
                    self.clients.remove(&out);
                }
                _ => {
                    self.stats.relay_refused += 1;
                    return false;
                }
            }
        }
        self.clients.insert(peer, (now, known));
        self.next_sweep = self.next_sweep.min(now + RELAY_CLIENT_TTL);
        true
    }

    /// Devices we are the relay of.
    pub fn relay_clients(&self) -> usize {
        self.clients.len()
    }

    /// Whether we carry traffic between internet hops `a` and `b`: one of
    /// them is our client.
    fn relays_for(&self, a: &SignPk, b: &SignPk) -> bool {
        self.relaying && (self.clients.contains_key(a) || self.clients.contains_key(b))
    }

    /// The relays we asked to carry traffic to us. Their hops are kept up
    /// (dialed again, with the usual back-off, when they drop) and never
    /// hung up as idle.
    pub fn set_relays(&mut self, mut relays: Vec<SignPk>, now: Time) {
        relays.retain(|r| *r != self.me);
        relays.dedup();
        if relays != self.my_relays {
            self.my_relays = relays;
            // hops to relays we dropped may go idle now
            self.next_sweep = self.next_sweep.min(now + INTERNET_IDLE);
        }
    }

    pub fn my_relays(&self) -> &[SignPk] {
        &self.my_relays
    }

    /// Our relays with a hop up, each with the hop's cost: what our record
    /// names.
    pub fn relays_up(&self) -> Vec<(SignPk, u32)> {
        self.my_relays.iter().filter_map(|r| self.nbs.get(r).filter(|n| n.up).map(|n| (*r, n.hop_cost()))).collect()
    }

    /// Dial the relays we have no hop to (unless one is being dialed, or
    /// backing off after a failure).
    fn keep_relays(&mut self, now: Time) {
        if !self.internet {
            return;
        }
        for i in 0..self.my_relays.len() {
            let r = self.my_relays[i];
            if self.nbs.get(&r).is_some_and(|n| n.up)
                || self.dialing.contains_key(&r)
                || self.backoff.get(&r).is_some_and(|(at, _)| now < *at)
            {
                continue;
            }
            self.dialing.insert(r, now);
            self.next_sweep = self.next_sweep.min(now + DIAL_GIVE_UP);
            self.stats.dials += 1;
            self.out.push(Out::Dial(r));
        }
    }

    // ───────────── reachability records ─────────────

    /// The answer to [`Out::Resolve`]: `Some(gateways)` if `target` has a
    /// record (it is behind those gateways, at that mesh cost), `None` if it
    /// has none (dial it directly).
    pub fn on_resolved(&mut self, target: SignPk, gateways: Option<Vec<(SignPk, u32)>>, now: Time) {
        self.resolving.remove(&target);
        let found = gateways.as_ref().is_some_and(|g| !g.is_empty());
        let mut gws = gateways.unwrap_or_default();
        gws.retain(|(g, _)| *g != target);
        gws.truncate(8);
        let ttl = if found { REACH_TTL } else { NO_RECORD_TTL };
        self.reach.insert(target, Reach { gateways: gws, until: now + ttl });
        self.next_sweep = self.next_sweep.min(now + ttl + REACH_STALE);
        self.release(target, now);
    }

    /// Whether a gateway should publish `origin`'s record now: at most one
    /// per origin every [`RECORD_MIN_GAP`], at most `max_records` origins.
    pub fn admit_record(&mut self, origin: SignPk, now: Time) -> bool {
        let ok = match self.records.get(&origin) {
            Some(t) => now.saturating_sub(*t) >= RECORD_MIN_GAP,
            None => self.records.len() < self.cfg.max_records,
        };
        if ok {
            self.records.insert(origin, now);
            self.next_sweep = self.next_sweep.min(now + REACH_REFRESH * 2);
        } else {
            self.stats.records_refused += 1;
        }
        ok
    }

    // ───────────── housekeeping ─────────────

    pub fn tick(&mut self, now: Time) {
        self.flush_announcements(now);
        if !self.greet_q.is_empty() {
            self.greet_next(now);
        }
        // routes that went silent: forget them, retracting what that costs us
        if now >= self.next_expiry {
            let mut silent: Vec<SignPk> = Vec::new();
            let timeout = self.cfg.announce_every * 7 / 2;
            let fisheye = self.cfg.fisheye;
            let far_every = self.cfg.far_every.max(1);
            let mut next = Time::MAX;
            for (k, o) in self.origins.iter_mut() {
                let before = o.via.len();
                o.via.retain(|(_, v)| {
                    let scale = if fisheye && v.hops > NEAR_SCOPE { far_every } else { 1 };
                    let keep = now.saturating_sub(v.at) < timeout * scale;
                    if keep {
                        next = next.min(v.at + timeout * scale);
                    }
                    keep
                });
                if o.via.len() != before {
                    silent.push(*k);
                    self.gc_check |= o.via.is_empty();
                }
            }
            self.next_expiry = next;
            silent.sort();
            for k in silent {
                self.touch(k);
                self.after_loss(k, None, now);
            }
        }
        let gc = self.gc_after();
        if self.gc_check || now >= self.next_gc {
            let mut gone: Vec<SignPk> = Vec::new();
            self.origins.retain(|k, o| {
                let keep = !o.via.is_empty() || o.pending.is_some() || now.saturating_sub(o.seen) < gc;
                if !keep {
                    gone.push(*k);
                }
                keep
            });
            for k in gone {
                self.touch(k);
            }
            self.next_gc = self
                .origins
                .values()
                .filter(|o| o.via.is_empty() && o.pending.is_none())
                .map(|o| o.seen + gc)
                .min()
                .unwrap_or(Time::MAX);
            self.gc_check = false;
        }
        if now >= self.next_sweep {
            self.sweep(now);
        }
        self.publish(now);
        self.choose_gateways(now);
        self.keep_relays(now);
    }

    /// Time-outs: half-assembled frames, parked frames, lookup answers,
    /// dials, records, idle internet hops. Then the next time one is due.
    fn sweep(&mut self, now: Time) {
        self.reasm.retain(|_, r| now.saturating_sub(r.at) < REASM_TIMEOUT);
        let mut expired = 0;
        self.pending.retain(|_, p| {
            let keep = now.saturating_sub(p.since) < PENDING_TIMEOUT;
            if !keep {
                expired += p.frames.len() as u64;
            }
            keep
        });
        self.stats.dropped_pending += expired;
        self.reach.retain(|_, r| r.until + REACH_STALE > now);
        let gave_up: Vec<SignPk> =
            self.dialing.iter().filter(|(_, t)| now.saturating_sub(**t) >= DIAL_GIVE_UP).map(|(k, _)| *k).collect();
        for pk in gave_up {
            self.dial_failed(pk, now);
        }
        self.clients.retain(|_, (t, _)| now.saturating_sub(*t) < RELAY_CLIENT_TTL);
        for (pk, n) in self.nbs.iter_mut() {
            // a relay's hop, or a client's, stays up unused: it is how
            // traffic for the client gets in
            let kept = self.my_relays.contains(pk) || self.clients.contains_key(pk);
            if n.internet() && !kept && now.saturating_sub(n.last_used) >= INTERNET_IDLE {
                n.last_used = now; // once; the driver reports the hop down
                self.out.push(Out::Hangup(*pk));
            }
        }
        self.records.retain(|_, t| now.saturating_sub(*t) < REACH_REFRESH * 2);
        self.distrusted.retain(|_, t| now < *t);
        let mut lapsed = Vec::new();
        self.suspects.retain(|k, v| {
            let before = v.len();
            v.retain(|(_, t)| now < *t);
            if v.len() != before {
                lapsed.push(*k);
            }
            !v.is_empty()
        });
        for k in lapsed {
            self.touch(k); // its routes may be offered again
        }
        // a long-quiet peer starts again from the minimum backoff
        self.backoff.retain(|_, (at, _)| now < *at + DIAL_BACKOFF_MAX);
        let mut next = Time::MAX;
        next = self.reasm.values().map(|r| r.at + REASM_TIMEOUT).fold(next, Time::min);
        next = self.pending.values().map(|p| p.since + PENDING_TIMEOUT).fold(next, Time::min);
        next = self.reach.values().map(|r| r.until + REACH_STALE).fold(next, Time::min);
        next = self.dialing.values().map(|t| t + DIAL_GIVE_UP).fold(next, Time::min);
        next = self.records.values().map(|t| t + REACH_REFRESH * 2).fold(next, Time::min);
        next = self.distrusted.values().copied().fold(next, Time::min);
        next = self.suspects.values().flatten().map(|(_, t)| *t).fold(next, Time::min);
        next = self.backoff.values().map(|(at, _)| at + DIAL_BACKOFF_MAX).fold(next, Time::min);
        next = self.clients.values().map(|(t, _)| t + RELAY_CLIENT_TTL).fold(next, Time::min);
        next = self
            .nbs
            .iter()
            .filter(|(pk, n)| n.internet() && !self.my_relays.contains(pk) && !self.clients.contains_key(*pk))
            .map(|(_, n)| n.last_used + INTERNET_IDLE)
            .fold(next, Time::min);
        self.next_sweep = next;
    }

    /// Without the internet: keep a record naming our gateways published.
    fn choose_gateways(&mut self, now: Time) {
        if self.internet {
            self.my_gateways.clear();
            return;
        }
        self.gateway_pick(now);
        let Some((with_cost, g)) = &self.gw_pick else { return };
        let changed = *g != self.my_gateways;
        let gap_ok = self.last_reach.is_none_or(|t| now.saturating_sub(t) >= REACH_MIN_GAP);
        if !g.is_empty() && gap_ok && (changed || now >= self.reach_due) {
            let (with_cost, g) = (with_cost.clone(), g.clone());
            self.out.push(Out::PublishReach { gateways: with_cost });
            self.last_reach = Some(now);
            self.reach_due = now + REACH_REFRESH;
            self.my_gateways = g;
        } else if g.is_empty() {
            self.my_gateways.clear();
        }
    }

    /// The gateways to publish (with cost, and their sorted keys).
    fn gateway_pick(&mut self, now: Time) -> (&Vec<(SignPk, u32)>, &Vec<SignPk>) {
        self.gateway_routes_cached(now);
        if self.gw_pick.is_none() {
            let with_cost = Self::pick_gateways(self.gw_sorted.as_deref().unwrap_or_default(), self.cfg.gateways);
            let mut g: Vec<SignPk> = with_cost.iter().map(|(k, _)| *k).collect();
            g.sort();
            self.gw_pick = Some((with_cost, g));
        }
        let (w, g) = self.gw_pick.as_ref().expect("just made");
        (w, g)
    }
}

#[cfg(test)]
mod tests;
