//! Mycel network layer (docs/TRUST.md §8): Spaces over Iroh, with live sync,
//! discovery on the local network and over links, the mesh, invites, contact
//! cards, ephemeral messages and blobs.
//!
//! The device's Ed25519 key *is* its Iroh endpoint id, so every QUIC
//! connection is authenticated to a device. On top of that, a device only
//! syncs a Space with its current members (any role, including Relay
//! keepers), and everything received is re-validated by the receiving
//! `Replica` — nothing is trusted because of who sent it.
//!
//! Connections: one ALPN ([`wire::ALPN`]), and a long-lived connection per
//! peer from a small connection pool (`pool.rs`; closed after [`POOL_IDLE`]
//! without use, redialed when it breaks). Every exchange is a new QUIC stream on it, labelled by a
//! [`wire::StreamKind`] byte; the server accepts streams in a loop. QUIC does
//! the multiplexing, flow control and loss recovery; stream priorities send
//! messages ahead of file bytes. No handshake per sync, and the connection's
//! extra paths (links, other interfaces) stay open and measured.
//!
//! Sync protocol (stream kind `Sync`), one bi-stream, strictly alternating so
//! neither side can deadlock on flow control:
//!
//! ```text
//! C → S  Hello{space, inv, invite?}
//! S → C  Denied | NeedInvite | Accept{inv, want}
//! C → S  DataAndWant{data, want}
//! S → C  Data{data}
//! ```

mod blobs;
pub mod chunks;
pub mod emu;
pub mod keeper;
pub mod link;
pub mod mesh;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod native_mdns;
mod pool;
mod receipts;
mod resources;
mod sealed_bundle;
mod services;
mod tls;
pub mod wire;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

// parking_lot: no lock poisoning, so a panic can't wedge the whole node.
use parking_lot::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, PublicKey, SecretKey,
    address_lookup::{MemoryLookup, UserData},
    endpoint::{Connection, RecvStream, SendStream},
    protocol::{AcceptError, ProtocolHandler, Router},
};
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use mycel_crypto::{DeviceKeys, Hash32, SignPk};
use mycel_sync::{EnvelopeId, FeedValidator, Replica, Store};
use mycel_trust::{Role, SignedOp, SpaceId};
use n0_future::StreamExt;
use pool::{Pool, PooledConn};
use tokio::sync::{Notify, Semaphore, broadcast, mpsc};

pub use blobs::{EAGER_PUSH_MAX, MIN_FREE_SPACE, Progress, blob_digest, ensure_free_space, free_space, human_size};
pub use iroh;
pub use link::{Link, LinkEvent, LinkStatus, PathKind, path_in_use};
pub use mesh::{Mesh, MeshOptions, MeshRoute, MeshStats, RelayStatus, Tap};
pub use services::{Relays, Services, is_mobile_data};
#[cfg(feature = "pq-tls")]
pub use tls::transport_crypto;
pub use tls::{endpoint_builder, install_default_crypto_provider};
use wire::*;
pub use wire::{ContactCard, MAX_EPHEMERAL};

pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
/// A pooled connection unused (no stream open from our side) this long is closed.
pub const POOL_IDLE: Duration = Duration::from_secs(60);
/// A sync not through by now is also handed to store-and-forward carriers
/// (the live attempt keeps going): a stale connection to a peer that moved
/// away only fails once the peer has had [`resources::REPLY_TIMEOUT`] to
/// answer, and a passer-by who could carry it may be gone by then.
const BUNDLE_AFTER: Duration = Duration::from_secs(10);
const PERIODIC_SYNC: Duration = Duration::from_secs(15);
/// How long shutting down waits for peers to acknowledge the close.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
const ONLINE_WINDOW: Duration = Duration::from_secs(45);
/// Changes are pushed this long after they happen (coalescing a burst). Short:
/// a sync is one stream on a pooled connection, no handshake.
const DEBOUNCE: Duration = Duration::from_millis(5);
/// Store-and-forward bundles: how long it is worth delivering.
const BUNDLE_LIFETIME: Duration = Duration::from_secs(3 * 24 * 3600);
/// A lost handoff must not suppress retries for the entire lifetime of the process.
const BUNDLE_RETRY: Duration = Duration::from_secs(300);
/// Limit the work a neighbour can trigger by taking pages in quick succession.
/// Even four maximum-size pages use less than 1 MiB of the 4 MiB default per source.
const BUNDLE_PAGES: usize = 4;
/// Max membership ops accepted in a pushed invite.
const MAX_INVITE_OPS: usize = 4096;

fn to_sign_pk(pk: &PublicKey) -> SignPk {
    SignPk(*pk.as_bytes())
}

pub(crate) fn to_endpoint_id(pk: &SignPk) -> Result<EndpointId> {
    Ok(PublicKey::from_bytes(&pk.0)?)
}

/// How the endpoint reaches the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetMode {
    /// Loopback only, addresses added manually (tests).
    Local,
    /// Local paths only: direct addresses and mDNS discovery on the local
    /// network, the links (peer-to-peer Wi-Fi, Bluetooth, other interfaces)
    /// and the mesh. Never the internet.
    Lan,
    /// Every path: the local ones plus n0 relays, DNS discovery and hole punching.
    Internet,
}

/// Whether an authenticated member may push unsolicited blob bytes.
pub type BlobPushPolicy = Arc<dyn Fn(SignPk, SpaceId) -> bool + Send + Sync>;

/// Who may read this device's name in the contact card it serves over the
/// network (besides everyone while it shows its name nearby).
pub type CardNamePolicy = Arc<dyn Fn(&SignPk) -> bool + Send + Sync>;

/// Which pushed invites (spaces we didn't have) to accept.
pub type InvitePolicy = Arc<dyn Fn(&SignPk, &SpaceId) -> bool + Send + Sync>;

pub struct NodeOptions {
    pub mode: NetMode,
    /// Display name in the contact card. Advertised to everyone nearby
    /// (LAN, peer-to-peer Wi-Fi, Bluetooth, other interfaces) only with
    /// `show_name_nearby`.
    pub name: String,
    /// Put `name` in the nearby advertisements too. Off: they carry only
    /// this device's key ([`Node::set_show_name_nearby`]).
    pub show_name_nearby: bool,
    /// While the name isn't shown nearby, the card served to anyone who
    /// asks carries it only for these devices (an empty name, signed, for
    /// everyone else). [`Node::card`], for codes the user shares, always
    /// has it. Default: nobody.
    pub card_name_to: CardNamePolicy,
    pub store: Option<Arc<dyn Store>>,
    /// Crash-safe custody for encrypted bundles accepted on behalf of others.
    pub custody_path: Option<PathBuf>,
    /// Where blobs live. `None` disables blob storage.
    pub blob_dir: Option<PathBuf>,
    /// Local donation limit, applied before the first incoming file request.
    pub cache_budget: u64,
    pub invite_policy: InvitePolicy,
    /// Additional consent gate for incoming Put/Offer, after membership.
    pub blob_push_policy: BlobPushPolicy,
    /// Accept invites that give us only the Relay role (keepers: yes;
    /// personal devices: no — otherwise anyone could use our disk).
    pub accept_relay_invites: bool,
    /// Optional essential limits and admin policy for a dedicated replica service.
    pub keeper_budget: Option<keeper::KeeperBudget>,
    /// UDP port to bind (0 = random).
    pub port: u16,
    /// L4 rules applied to every feed entry in every space.
    pub feed_validator: Option<Arc<dyn FeedValidator>>,
    /// Extra non-IP paths (peer-to-peer Wi-Fi, Bluetooth...). Not in `Local` mode.
    pub links: Vec<Arc<dyn Link>>,
    /// Use IP at all (tests turn it off to force traffic onto links).
    pub ip: bool,
    /// More protocols on the same endpoint (e.g. live calls). Each gets the
    /// node's multipath connections, path selection and links for free.
    pub extra_protocols: Vec<ExtraProtocol>,
    /// Multi-hop relaying through nearby devices (`mesh.rs`); `None` = off.
    pub mesh: Option<MeshOptions>,
    /// The outside services used on the internet (relay servers, n0's DNS
    /// server, the DHT): see [`Services`].
    pub services: Services,
    /// The largest ephemeral payload sent or taken ([`MAX_EPHEMERAL`] by
    /// default; at most [`wire::MAX_FRAME`] less overhead). A device drops
    /// bigger ones unread, so an app that needs more raises it on every
    /// device. What is queued for the app (up to 1024 events) can hold
    /// that much per event.
    pub max_ephemeral: usize,
}

/// Another protocol served on the node's endpoint: incoming connections with
/// this ALPN are handed to `incoming`. The peer is authenticated (its key is
/// `Connection::remote_id`), but nothing else is checked: the receiver must
/// do its own authorization.
pub struct ExtraProtocol {
    pub alpn: Vec<u8>,
    pub incoming: mpsc::UnboundedSender<Connection>,
}

impl NodeOptions {
    pub fn new(mode: NetMode, name: impl Into<String>) -> Self {
        NodeOptions {
            mode,
            name: name.into(),
            show_name_nearby: false,
            card_name_to: Arc::new(|_| false),
            store: None,
            custody_path: None,
            blob_dir: None,
            cache_budget: chunks::DEFAULT_CACHE_BUDGET,
            invite_policy: Arc::new(|_, _| true),
            blob_push_policy: Arc::new(|_, _| true),
            accept_relay_invites: false,
            keeper_budget: None,
            port: 0,
            feed_validator: None,
            links: Vec::new(),
            ip: true,
            extra_protocols: Vec::new(),
            mesh: None,
            services: Services::default(),
            max_ephemeral: MAX_EPHEMERAL,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetEvent {
    /// New ops/envelopes were ingested into a space (from sync or locally).
    SpaceChanged {
        space: SpaceId,
    },
    /// A space was pushed to us and accepted.
    SpaceAdded {
        space: SpaceId,
        from: SignPk,
    },
    Ephemeral {
        space: SpaceId,
        from: SignPk,
        data: Vec<u8>,
    },
    /// Directly discovered peer list or a peer's online status changed.
    PeersChanged,
    BlobStored {
        hash: Hash32,
    },
}

/// What one sync session transferred (counts of items *received*).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SyncStats {
    pub ops: usize,
    pub envelopes: usize,
}

#[derive(Debug, Clone, Default)]
pub struct PeerState {
    pub name: Option<String>,
    pub nearby: bool,
    pub last_ok: Option<Instant>,
    pub failures: u32,
    pub last_fail: Option<Instant>,
    /// Links (peer-to-peer Wi-Fi, Bluetooth) the peer is currently reachable on.
    pub links: BTreeSet<PathKind>,
    /// The path the last successful exchange actually used.
    pub via: Option<PathKind>,
    /// When `via` is the mesh: which neighbour it leaves through, how many hops.
    pub mesh: Option<MeshRoute>,
}

impl PeerState {
    /// Currently discovered on the LAN or a direct device link. A mesh
    /// route or a recent successful exchange alone does not imply proximity.
    pub fn is_directly_discovered(&self) -> bool {
        self.nearby || self.links.iter().any(|kind| *kind != PathKind::Mesh)
    }

    pub fn online(&self) -> bool {
        self.nearby || !self.links.is_empty() || self.last_ok.is_some_and(|t| t.elapsed() < ONLINE_WINDOW)
    }

    /// Exponential backoff after failures: 2s, 4s, … capped at 60s.
    fn backing_off(&self) -> bool {
        match self.last_fail {
            Some(t) if self.failures > 0 => {
                let wait = Duration::from_secs((1u64 << self.failures.min(5)).min(60));
                t.elapsed() < wait
            }
            _ => false,
        }
    }
}

/// A carried bundle failed for a reason that may pass (our own storage): it is
/// not acknowledged, so carriers offer it again.
#[derive(Debug)]
struct Retry;

impl std::fmt::Display for Retry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("temporary failure, the carrier may offer it again")
    }
}

#[derive(Clone)]
struct BundleCursor {
    id: Hash32,
    sealed: bytes::Bytes,
    retry_at: Instant,
    wire_id: Hash32,
    handed_off: bool,
    /// Order each author's chain from oldest to newest across page boundaries.
    start: (u64, EnvelopeId),
    next: Option<(u64, EnvelopeId)>,
    /// Number of pages offered in this retry window, including this one.
    pages: usize,
}

struct Inner {
    keys: Arc<DeviceKeys>,
    mode: NetMode,
    /// The contact card's name; see [`Inner::nearby_name`].
    name: Mutex<String>,
    show_name_nearby: AtomicBool,
    card_name_to: CardNamePolicy,
    store: Option<Arc<dyn Store>>,
    blob_dir: Option<PathBuf>,
    invite_policy: InvitePolicy,
    blob_push_policy: BlobPushPolicy,
    accept_relay_invites: bool,
    keeper_budget: Mutex<Option<keeper::KeeperBudget>>,
    returns: Option<Arc<receipts::Queue>>,
    feed_validator: Option<Arc<dyn FeedValidator>>,
    spaces: Mutex<HashMap<SpaceId, Replica>>,
    peers: Mutex<HashMap<SignPk, PeerState>>,
    /// Independent LAN discovery sources; loss of one cannot hide another.
    lan_sources: Mutex<HashMap<SignPk, BTreeSet<&'static str>>>,
    events: broadcast::Sender<NetEvent>,
    memory: MemoryLookup,
    /// Addresses learned from links, kept apart from contact-code hints so a
    /// lost link can drop exactly its own addresses.
    link_lookup: MemoryLookup,
    link_addrs: Mutex<HashMap<SignPk, HashSet<link::CustomAddr>>>,
    links: Vec<Arc<dyn Link>>,
    mesh: Option<Mesh>,
    /// The record directory on the internet (it knows about the DHT).
    pkarr: Option<Arc<mesh::directory::PkarrDirectory>>,
    endpoint: Endpoint,
    /// Spaces needing a push to all members; `None` key = everything (periodic).
    dirty: Mutex<HashSet<SpaceId>>,
    wake: Notify,
    /// Syncs running now; `true` = something changed meanwhile, run again.
    inflight: Mutex<HashMap<(SignPk, SpaceId), bool>>,
    sync_slots: Semaphore,
    /// Outgoing connections, one per peer, reused for every exchange.
    pool: Pool,
    /// Connections accepted from peers (each one is a QUIC handshake).
    accepted: AtomicU64,
    /// Blob bytes served to fetching members.
    blob_served: AtomicU64,
    /// The last bundle, when offered, and where to continue a larger history.
    bundled: Mutex<HashMap<(SignPk, SpaceId), BundleCursor>>,
    /// See [`NodeOptions::max_ephemeral`].
    max_ephemeral: usize,
    /// Memory for what devices send us: those we share a space with, and
    /// the rest (`resources.rs`).
    member_frames: resources::Frames,
    stranger_frames: resources::Frames,
    /// Chunked files (`chunks`): the device-wide store and its policies.
    chunks: Option<chunks::Chunks>,
}

/// How many QUIC connections (handshakes) a node has made.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionCounts {
    /// Dialed by us (through the pool).
    pub dialed: u64,
    /// Accepted from peers.
    pub accepted: u64,
}

impl Inner {
    /// The name in the card served to `peer`: the real one while it is
    /// shown nearby or for devices `card_name_to` allows, else empty.
    fn card_name_for(&self, peer: &SignPk) -> String {
        if self.show_name_nearby.load(Ordering::Acquire) || (self.card_name_to)(peer) {
            self.name.lock().clone()
        } else {
            String::new()
        }
    }

    /// What links and the LAN advertisement carry as this device's name.
    fn nearby_name(&self) -> String {
        nearby_name(&self.name.lock(), self.show_name_nearby.load(Ordering::Acquire)).to_string()
    }
}

impl Inner {
    /// Let the mesh watch a connection's mesh paths (end-to-end evidence
    /// against relays that drop what they announce: `mesh/watch.rs`).
    fn watch(&self, conn: &Connection) {
        if let Some(m) = &self.mesh {
            m.watch(conn);
        }
    }

    fn prepare(&self, r: &mut Replica) {
        if self.feed_validator.is_some() {
            r.set_feed_validator(self.feed_validator.clone());
        }
    }

    fn emit(&self, e: NetEvent) {
        let _ = self.events.send(e);
    }

    fn addr_of(&self, pk: &SignPk) -> Result<EndpointAddr> {
        Ok(EndpointAddr::new(to_endpoint_id(pk)?))
    }

    fn mark_ok(&self, pk: SignPk) {
        let was_online;
        {
            let mut peers = self.peers.lock();
            let p = peers.entry(pk).or_default();
            was_online = p.online();
            p.last_ok = Some(Instant::now());
            p.failures = 0;
            p.last_fail = None;
        }
        if !was_online {
            self.emit(NetEvent::PeersChanged);
        }
    }

    /// Recent successful exchanges age out without another network event.
    /// Clear the expired timestamp and publish the transition for UI watchers.
    fn expire_reachability(&self, now: Instant) {
        let mut changed = false;
        for peer in self.peers.lock().values_mut() {
            if peer.last_ok.is_some_and(|t| now.duration_since(t) >= ONLINE_WINDOW) {
                peer.last_ok = None;
                changed |= !peer.nearby && peer.links.is_empty();
            }
        }
        if changed {
            self.emit(NetEvent::PeersChanged);
        }
    }

    /// Remember which path a finished exchange used (for the Network panel).
    fn note_path(&self, pk: SignPk, conn: &Connection) {
        let Some(addr) = link::path_in_use(&conn.paths()).map(|p| p.remote_addr().clone()) else {
            return;
        };
        let via = Some(PathKind::of(&addr));
        let route = match (&addr, &self.mesh) {
            (iroh::TransportAddr::Custom(c), Some(m)) if via == Some(PathKind::Mesh) => m.route_info(c),
            _ => None,
        };
        let changed = {
            let mut peers = self.peers.lock();
            let route = fill_route_via_name(&peers, route);
            let p = peers.entry(pk).or_default();
            let changed = p.via != via || p.mesh != route;
            (p.via, p.mesh) = (via, route);
            changed
        };
        if changed {
            self.emit(NetEvent::PeersChanged);
        }
    }

    /// A link found or lost a peer: update the addresses Iroh may dial and
    /// sync shared spaces with a newly reachable peer. The medium comes from
    /// the address (one link can drive several: network interfaces).
    fn on_link_event(self: &Arc<Self>, ev: LinkEvent) {
        let (peer, newly, kind) = match ev {
            LinkEvent::Found { peer, addr, name } => {
                if peer == self.keys.sign_pk() {
                    return;
                }
                let kind = PathKind::of_custom_addr(&addr);
                // Each radio has its own discovery task. Publish under the
                // address lock so a slower task cannot overwrite a newer set.
                // A live-path notification can be ignored before a dial starts,
                // so the dialer's lookup must already include the new address.
                let added = {
                    let mut map = self.link_addrs.lock();
                    let set = map.entry(peer).or_default();
                    let added = set.insert(addr.clone());
                    if added {
                        self.publish_link_addrs(peer, set);
                    }
                    added
                };
                if added {
                    self.open_on_live_connections(peer, addr);
                }
                let mut peers = self.peers.lock();
                let p = peers.entry(peer).or_default();
                let newly = p.links.insert(kind);
                // A direct link reports what the device advertises now, an
                // empty name included (it hid its name): replace, don't keep
                // a stale one. Mesh routes never know names.
                if kind != PathKind::Mesh || p.name.is_none() {
                    p.name = name;
                }
                p.failures = 0;
                (peer, newly, kind)
            }
            LinkEvent::Lost { peer, addr } => {
                let kind = PathKind::of_custom_addr(&addr);
                let mut map = self.link_addrs.lock();
                if let Some(set) = map.get_mut(&peer) {
                    if set.remove(&addr) {
                        self.publish_link_addrs(peer, set);
                    }
                    let still = set.iter().any(|a| PathKind::of_custom_addr(a) == kind);
                    if set.is_empty() {
                        map.remove(&peer);
                    }
                    if !still && let Some(p) = self.peers.lock().get_mut(&peer) {
                        p.links.remove(&kind);
                    }
                }
                (peer, false, kind)
            }
        };
        if kind != PathKind::Mesh {
            self.update_direct(peer);
        }
        self.emit(NetEvent::PeersChanged);
        if newly {
            let shared: Vec<SpaceId> =
                self.spaces.lock().iter().filter(|(_, r)| r.is_member(&peer)).map(|(s, _)| *s).collect();
            for s in shared {
                tokio::spawn(sync_once(self.clone(), peer, s));
            }
        }
    }

    /// Tell the mesh whether `peer` has a direct path (a link or the LAN):
    /// neighbours relay for us, and get no mesh addresses themselves.
    fn update_direct(&self, peer: SignPk) {
        let Some(mesh) = &self.mesh else { return };
        let direct = self.peers.lock().get(&peer).is_some_and(PeerState::is_directly_discovered);
        mesh.set_direct(peer, direct);
    }

    /// A link or mesh route found after a connection to `peer` came up: Iroh
    /// looks addresses up only while it has no working path, so tell it, and
    /// it opens the new one as a path on the live connections (a second mesh
    /// route aggregates, a new radio is ready to fail over to).
    fn open_on_live_connections(&self, peer: SignPk, addr: link::CustomAddr) {
        let Ok(id) = to_endpoint_id(&peer) else { return };
        let endpoint = self.endpoint.clone();
        tokio::spawn(async move {
            endpoint.add_remote_addrs(EndpointAddr::from_parts(id, [iroh::TransportAddr::Custom(addr)])).await;
        });
    }

    fn publish_link_addrs(&self, peer: SignPk, set: &HashSet<link::CustomAddr>) {
        let Ok(id) = to_endpoint_id(&peer) else { return };
        if set.is_empty() {
            self.link_lookup.remove_endpoint_info(id);
        } else {
            let addrs = set.iter().cloned().map(iroh::TransportAddr::Custom);
            self.link_lookup.set_endpoint_info(EndpointAddr::from_parts(id, addrs));
        }
    }

    fn mark_fail(&self, pk: SignPk) {
        let mut peers = self.peers.lock();
        let p = peers.entry(pk).or_default();
        p.failures = p.failures.saturating_add(1);
        p.last_fail = Some(Instant::now());
    }

    /// The memory budget for what `peer` sends us on a stream it opened: a
    /// share of the members' pool if we share a space with it (now: it may
    /// just have joined one), of the strangers' otherwise.
    fn frames(&self, peer: &SignPk) -> resources::PeerFrames {
        if self.spaces.lock().values().any(|r| r.is_member(peer)) {
            self.member_frames.peer(peer)
        } else {
            self.stranger_frames.peer(peer)
        }
    }

    /// ... and for its answers to us: we chose to ask it (a device we were
    /// just invited by may not be a member yet in our copy of the space, and
    /// its first answer is the space's whole history).
    fn reply_frames(&self, peer: &SignPk) -> resources::PeerFrames {
        self.member_frames.peer(peer)
    }

    fn with_space<R>(&self, space: &SpaceId, f: impl FnOnce(&mut Replica) -> R) -> Result<R> {
        let mut spaces = self.spaces.lock();
        let r = spaces.get_mut(space).ok_or_else(|| anyhow!("unknown space"))?;
        Ok(f(r))
    }

    /// `peer` (a member of `space`) can't be reached live: seal what it may
    /// lack to `peer.kex_pk`, pad to a fixed bucket, and send it through
    /// store-and-forward carriers (`sealed_bundle`). Carriers see the outer
    /// `src`, `dst`, timing, and padded size bucket.
    fn offer_bundle(&self, peer: SignPk, space: SpaceId) {
        self.offer_page(peer, space, None);
    }

    /// Advance only the exact page that just changed hands. Never mark a
    /// message delivered or record a holder from this unauthenticated hint.
    fn handed_off(&self, peer: SignPk, wire_id: Hash32) {
        let space = self.bundled.lock().iter_mut().find_map(|(&(to, space), c)| {
            if to != peer || c.wire_id != wire_id || c.handed_off {
                return None;
            }
            c.handed_off = true;
            (c.next.is_some() && c.pages < BUNDLE_PAGES).then_some(space)
        });
        if let Some(space) = space {
            self.offer_page(peer, space, Some(wire_id));
        }
    }

    fn offer_page(&self, peer: SignPk, space: SpaceId, handed: Option<Hash32>) {
        let Some(mesh) = &self.mesh else { return };
        let key = (peer, space);
        let previous = self.bundled.lock().get(&key).cloned();
        let (from, pages) = match previous.as_ref() {
            Some(c) if handed == Some(c.wire_id) && c.next.is_some() && c.pages < BUNDLE_PAGES => (c.next, c.pages + 1),
            _ if handed.is_some() => return,
            Some(c) if Instant::now() < c.retry_at => (Some(c.start), c.pages),
            Some(c) => (c.next, 1),
            None => (None, 1),
        };
        let want_return = self.returns.is_some();
        let candidate = self.with_space(&space, |r| {
            if handed.is_some() && r.my_role().is_none() {
                return None;
            }
            let recipient = r.members().into_iter().find(|(k, _)| k.sign_pk == peer).map(|(k, _)| k)?;
            // Don't echo an author's own backlog in response to a delivery.
            // Full live sync still reconciles the author's recovered profile.
            let mut ids: Vec<_> = r
                .envelope_ids()
                .into_iter()
                .filter(|id| !r.holders(id).contains(&peer))
                .filter_map(|id| {
                    let header = &r.envelope(&id)?.header;
                    (header.author != peer).then_some((header.author_seq, id))
                })
                .collect();
            ids.sort_unstable();
            // Do not wrap a short last page around to the beginning: it
            // would duplicate older messages in a fresh sealed bundle.
            let offset = from.map_or(0, |from| ids.partition_point(|id| *id < from));
            if handed.is_some() && offset == ids.len() {
                return None;
            }
            let ids = if offset < ids.len() { &ids[offset..] } else { &ids[..] };
            let start = *ids.first()?;
            let mut ops = r.all_ops();
            ops.sort_unstable_by_key(|o| o.id());
            // Reserve enum discriminant, receipt_secret, space ID, want_return and vector length prefixes.
            // Size each envelope once before cloning; an oversized item waits for live sync.
            let max = sealed_bundle::MAX_PLAINTEXT
                .checked_sub(96 + wire::encoded_size(&ops, sealed_bundle::MAX_PLAINTEXT).ok()?)?;
            let mut remaining = max;
            let mut envelopes = Vec::new();
            let mut next = None;
            for &(seq, id) in ids {
                let env = r.envelope(&id)?;
                let Ok(size) = wire::encoded_size(env, max) else { continue };
                if size > remaining || envelopes.len() == receipts::MAX_IDS {
                    next = Some((seq, id));
                    break;
                }
                envelopes.push(env.clone());
                remaining -= size;
            }
            if envelopes.is_empty() {
                return None;
            }
            let inner = sealed_bundle::Inner::Data { space, ops, envelopes, want_return };
            let encoded = sealed_bundle::encode_inner(&inner).ok()?;
            let content_id = Hash32::digest("mycel/v1/dtn-bundle-content", &encoded);
            Some((recipient, encoded, content_id, start, next))
        });
        let Ok(Some((recipient, encoded, content_id, start, next))) = candidate else { return };
        if let Some(c) = &previous
            && c.id == content_id
            && Instant::now() < c.retry_at
        {
            // A new text may start another page without changing a byte of
            // this full one. The preceding handoff may already have arrived.
            let mut cursors = self.bundled.lock();
            if let Some(current) = cursors.get_mut(&key)
                && current.wire_id == c.wire_id
            {
                current.next = next;
                if handed.is_none() && next.is_some() && current.handed_off && current.pages < BUNDLE_PAGES {
                    drop(cursors);
                    self.offer_page(peer, space, Some(c.wire_id));
                }
            }
            return;
        }
        let cached = previous
            .as_ref()
            .filter(|c| c.id == content_id)
            .map(|c| c.sealed.clone())
            .or_else(|| mesh.held_page(peer, content_id));
        let payload = match cached {
            Some(payload) => payload,
            None => {
                let Ok(sealed) = sealed_bundle::seal_encoded(self.keys.sign_pk(), &recipient, &encoded) else {
                    return;
                };
                bytes::Bytes::from(sealed)
            }
        };
        // A sync failure and a handoff can race while this page is being
        // encoded. Don't overwrite a newer cursor or publish a second seal.
        let mut cursors = self.bundled.lock();
        if cursors.get(&key).map(|c| c.wire_id) != previous.as_ref().map(|c| c.wire_id) {
            return;
        }
        if let Some(wire_id) = mesh.send_page(peer, content_id, payload.clone(), BUNDLE_LIFETIME) {
            cursors.insert(
                key,
                BundleCursor {
                    id: content_id,
                    wire_id,
                    handed_off: false,
                    sealed: payload,
                    retry_at: Instant::now() + BUNDLE_RETRY,
                    start,
                    next,
                    pages,
                },
            );
        }
    }

    fn apply_bundle_data(
        &self,
        src: SignPk,
        payload: &[u8],
        space: SpaceId,
        mut data: Data,
        want_return: bool,
        legacy_return: bool,
    ) -> Result<()> {
        anyhow::ensure!(!want_return || data.envelopes.len() <= receipts::MAX_IDS, "oversize receipt request");
        if !self.spaces.lock().contains_key(&space) {
            anyhow::ensure!(accept_invite(self, src, space, std::mem::take(&mut data.ops)), "invitation declined");
        }
        anyhow::ensure!(self.with_space(&space, |r| r.is_member(&src))?, "sender is not a member");
        let ids: Vec<_> = data.envelopes.iter().map(|env| env.id()).collect();
        self.ingest(&space, data)?;
        anyhow::ensure!(self.with_space(&space, |r| ids.iter().all(|id| r.has_envelope(id)))?, "incomplete bundle");
        self.flush_inventory(&space).context(Retry)?;
        if want_return && self.store.is_some() {
            self.return_inventory(
                src,
                space,
                &ids,
                mesh::bundle_id(&src, &self.keys.sign_pk(), payload),
                legacy_return,
            )
            .context(Retry)?;
        }
        Ok(())
    }

    /// A carried bundle for us arrived: whether we are done with it (and how
    /// the carrier should acknowledge it). Applied or refused for good, every
    /// copy clears without delay; only a failure that may pass ([`Retry`]: our
    /// own storage or missing earlier pages) leaves it with carriers to offer again.
    #[cfg(test)]
    fn deliver_bundle(&self, src: SignPk, payload: &[u8]) -> bool {
        !matches!(self.deliver_bundle_ack(src, payload), mesh::BundleAck::Reject)
    }

    fn deliver_bundle_ack(&self, src: SignPk, payload: &[u8]) -> mesh::BundleAck {
        if payload.starts_with(sealed_bundle::PREFIX3) {
            let Ok(opened) = sealed_bundle::open(&self.keys, src, payload) else {
                // Corrupt or misaddressed DTN/3 payload cannot apply: release carrier without signing.
                return mesh::BundleAck::NoReceipt;
            };
            let res = match opened.inner {
                sealed_bundle::Inner::Return { body, sig } => self.accept_return_inner(src, &body, &sig),
                sealed_bundle::Inner::Data { space, ops, envelopes, want_return } => {
                    self.apply_bundle_data(src, payload, space, Data { ops, envelopes }, want_return, false)
                }
            };
            return match res {
                Err(e) if e.downcast_ref::<Retry>().is_some() => mesh::BundleAck::Reject,
                Ok(()) | Err(_) => opened.receipt_secret.map_or(mesh::BundleAck::NoReceipt, mesh::BundleAck::Preimage),
            };
        }
        match self.on_bundle(src, payload) {
            Ok(()) => mesh::BundleAck::LegacySign,
            Err(e) if e.downcast_ref::<Retry>().is_some() => mesh::BundleAck::Reject,
            Err(_) => mesh::BundleAck::LegacySign,
        }
    }

    /// Apply a carried delivery using the same signed membership proof and
    /// consent policy as a live sync. Only release carrier custody once every
    /// envelope is present and the recipient's store has committed it.
    fn on_bundle(&self, src: SignPk, payload: &[u8]) -> Result<()> {
        if payload.starts_with(sealed_bundle::PREFIX3) || payload.starts_with(sealed_bundle::PREFIX) {
            return match sealed_bundle::open(&self.keys, src, payload)?.inner {
                sealed_bundle::Inner::Return { body, sig } => self.accept_return_inner(src, &body, &sig),
                sealed_bundle::Inner::Data { space, ops, envelopes, want_return } => {
                    self.apply_bundle_data(src, payload, space, Data { ops, envelopes }, want_return, false)
                }
            };
        }
        // Legacy MYCEL/SEALED/RX/1 return format; remove after one release (target: 2027-02).
        if let Some(sealed) = payload.strip_prefix(receipts::PACKET) {
            return self.accept_return(src, sealed);
        }
        // Legacy unencrypted DtnPayload format; remove after one release (target: 2027-02).
        let (DtnPayload { space, data }, extension) = postcard::take_from_bytes(payload)?;
        anyhow::ensure!(extension.is_empty() || extension == receipts::WANT, "unsupported carried data extension");
        self.apply_bundle_data(src, payload, space, data, extension == receipts::WANT, true)
    }

    fn schedule(&self, space: SpaceId) {
        self.dirty.lock().insert(space);
        self.wake.notify_one();
    }

    /// Blobs are stored per space: a member of one space can't fetch or fill
    /// another space's blobs.
    fn blob_path(&self, space: &SpaceId, hash: &Hash32) -> Option<PathBuf> {
        self.blob_dir.as_ref().map(|d| d.join(space.to_string()).join(hash.to_string()))
    }

    /// A peer inventory names envelopes the peer actually has. A completed stream
    /// write alone cannot establish that the recipient accepted its contents.
    fn note_inventory(&self, space: &SpaceId, peer: SignPk, ids: &[EnvelopeId]) -> Result<()> {
        let changed = self.with_space(space, |r| r.note_holder(peer, ids))??;
        if changed {
            self.emit(NetEvent::SpaceChanged { space: *space });
        }
        Ok(())
    }

    /// Inventory is evidence of possession to a peer. A persistent node must
    /// commit the records in its snapshot before transmitting that inventory.
    fn flush_inventory(&self, space: &SpaceId) -> Result<()> {
        if let Some(store) = &self.store {
            self.with_space(space, |r| store.flush_replica(r))?.map_err(anyhow::Error::msg)?;
        }
        Ok(())
    }

    /// Apply received data; on change, notify the app and forward to other members.
    fn ingest(&self, space: &SpaceId, data: Data) -> Result<SyncStats> {
        let res = {
            let mut spaces = self.spaces.lock();
            let Some(r) = spaces.get_mut(space) else {
                return Ok(SyncStats::default());
            };
            let mut keeper = self.keeper_budget.lock();
            if let Some(quota) = keeper.as_mut() {
                let records = quota.incoming(self.keys.sign_pk(), r, &data.ops, &data.envelopes)?;
                let result = r.ingest_batch(data.ops, data.envelopes);
                quota.charge(r, records);
                result
            } else {
                r.ingest_batch(data.ops, data.envelopes)
            }
        };
        if res.changed() {
            self.emit(NetEvent::SpaceChanged { space: *space });
            // The next inventory acknowledges possession of the accepted items.
            self.schedule(*space);
        }
        Ok(SyncStats { ops: res.ops, envelopes: res.envelopes })
    }
}

fn inventory(r: &Replica) -> Inventory {
    Inventory { ops: r.op_ids(), envelopes: r.envelope_ids() }
}

fn missing(r: &Replica, theirs: &Inventory) -> Inventory {
    let ops: HashSet<_> = r.op_ids().into_iter().collect();
    Inventory {
        ops: theirs.ops.iter().filter(|i| !ops.contains(i)).copied().collect(),
        envelopes: theirs.envelopes.iter().filter(|i| !r.has_envelope(i)).copied().collect(),
    }
}

fn gather(r: &Replica, want: &Inventory, budget: usize) -> Result<Data> {
    // Retain references while measuring; reject the whole response before
    // cloning any ciphertext. Count the exact Vec length prefixes as well.
    let mut seen = HashSet::new();
    let mut ops = Vec::new();
    let mut envelopes = Vec::new();
    let mut remaining = budget;
    for id in &want.ops {
        if !seen.insert(*id) {
            continue;
        }
        if let Some(op) = r.op(id) {
            remaining = remaining
                .checked_sub(wire::encoded_size(op, remaining)?)
                .ok_or_else(|| anyhow!("sync response too large"))?;
            ops.push(op);
        }
    }
    seen.clear();
    for id in &want.envelopes {
        if !seen.insert(*id) {
            continue;
        }
        if let Some(envelope) = r.envelope(id) {
            remaining = remaining
                .checked_sub(wire::encoded_size(envelope, remaining)?)
                .ok_or_else(|| anyhow!("sync response too large"))?;
            envelopes.push(envelope);
        }
    }
    wire::encoded_size(&(ops.len(), envelopes.len()), remaining)?;
    Ok(Data { ops: ops.into_iter().cloned().collect(), envelopes: envelopes.into_iter().cloned().collect() })
}

// ─────────────────────────── protocol handlers ───────────────────────────

/// Hands incoming connections of an [`ExtraProtocol`] to its owner.
#[derive(Debug, Clone)]
struct Forward(mpsc::UnboundedSender<Connection>);

impl ProtocolHandler for Forward {
    async fn accept(&self, conn: Connection) -> std::result::Result<(), AcceptError> {
        self.0.send(conn).map_err(|_| AcceptError::from_boxed(anyhow!("protocol is not running").into()))
    }
}

#[derive(Clone)]
struct Handler {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Handler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Handler(mycel)")
    }
}

impl ProtocolHandler for Handler {
    async fn accept(&self, conn: Connection) -> std::result::Result<(), AcceptError> {
        serve_conn(&self.inner, conn).await;
        Ok(())
    }
}

/// Serve every stream a peer opens on one connection, for as long as it
/// lives: each stream is one exchange, handled concurrently with the others.
/// How many it may have open at once is QUIC's per-connection stream limit
/// (`link::transport_config`): beyond it the peer waits for its turn.
async fn serve_conn(inner: &Arc<Inner>, conn: Connection) {
    inner.accepted.fetch_add(1, Ordering::Relaxed);
    inner.watch(&conn);
    let peer = to_sign_pk(&conn.remote_id());
    loop {
        tokio::select! {
            bi = conn.accept_bi() => {
                let Ok((tx, rx)) = bi else { break };
                let (inner, conn) = (inner.clone(), conn.clone());
                tokio::spawn(async move {
                    let _ = serve_bi(&inner, &conn, peer, tx, rx).await;
                });
            }
            uni = conn.accept_uni() => {
                let Ok(rx) = uni else { break };
                let inner = inner.clone();
                tokio::spawn(async move {
                    let _ = serve_uni(&inner, peer, rx).await;
                });
            }
        }
    }
}

async fn stream_kind(rx: &mut RecvStream) -> Result<StreamKind> {
    let mut b = [0u8; 1];
    resources::first(rx.read_exact(&mut b)).await?;
    StreamKind::from_byte(b[0]).ok_or_else(|| anyhow!("unknown stream kind {}", b[0]))
}

async fn serve_bi(
    inner: &Arc<Inner>,
    conn: &Connection,
    peer: SignPk,
    tx: SendStream,
    mut rx: RecvStream,
) -> Result<()> {
    let kind = stream_kind(&mut rx).await?;
    tx.set_priority(kind.priority()).ok();
    match kind {
        // No total deadline: over a slow link a large sync takes minutes,
        // and each wait inside is bounded while bytes keep moving.
        StreamKind::Sync => serve_sync(inner, conn, peer, tx, rx).await,
        StreamKind::Card => serve_card(inner, peer, tx).await,
        StreamKind::Blob => blobs::serve(inner, peer, tx, rx).await,
        StreamKind::Chunk => chunks::serve(inner, peer, tx, rx).await,
        StreamKind::Ephemeral => bail!("ephemeral messages use uni-streams"),
    }
}

async fn serve_uni(inner: &Arc<Inner>, peer: SignPk, mut rx: RecvStream) -> Result<()> {
    match stream_kind(&mut rx).await? {
        StreamKind::Ephemeral => serve_eph(inner, peer, rx).await,
        other => bail!("{other:?} needs a bi-stream"),
    }
}

async fn serve_sync(
    inner: &Arc<Inner>,
    conn: &Connection,
    peer: SignPk,
    mut tx: SendStream,
    mut rx: RecvStream,
) -> Result<()> {
    let (mut msg, mut msg_permit) = recv_held::<SyncMsg>(&mut rx, resources::FIRST_FRAME, &inner.frames(&peer)).await?;
    loop {
        let SyncMsg::Hello { space, inv, invite } = msg else {
            bail!("expected Hello");
        };
        let known = inner.spaces.lock().contains_key(&space);
        if !known {
            match invite {
                None => {
                    let len = send_len(&mut tx, &SyncMsg::NeedInvite).await?;
                    drop(inv);
                    drop(msg_permit);
                    (msg, msg_permit) = recv_held(&mut rx, resources::reply_timeout(len), &inner.frames(&peer)).await?;
                    continue;
                }
                Some(ops) => {
                    if !accept_invite(inner, peer, space, ops) {
                        return deny(tx).await;
                    }
                }
            }
        } else {
            drop(invite);
        }
        // Membership gate: only current members (any role) may sync.
        let reply = inner.with_space(&space, |r| {
            r.is_member(&peer).then(|| SyncMsg::Accept { inv: inventory(r), want: missing(r, &inv) })
        })?;
        let Some(reply) = reply else {
            let proof = inner.with_space(&space, |r| r.revocation_proof(&peer))?;
            if proof.is_empty() {
                return deny(tx).await;
            }
            send(&mut tx, &SyncMsg::Removed { ops: proof }).await?;
            tx.finish()?;
            return Ok(());
        };
        inner.note_inventory(&space, peer, &inv.envelopes)?;
        inner.flush_inventory(&space)?;
        let len = send_len(&mut tx, &reply).await?;
        drop(reply);
        drop(inv);
        drop(msg_permit);
        // (a member now, if this was an invitation)
        let (msg, _data_permit) = recv_held(&mut rx, resources::reply_timeout(len), &inner.frames(&peer)).await?;
        let SyncMsg::DataAndWant { data, want } = msg else {
            bail!("expected DataAndWant");
        };
        let out = inner.with_space(&space, |r| gather(r, &want, MAX_FRAME - 1))??;
        send(&mut tx, &SyncMsg::Data { data: out }).await?;
        tx.finish()?;
        inner.ingest(&space, data)?;
        inner.note_path(peer, conn);
        inner.mark_ok(peer);
        return Ok(());
    }
}

/// Tell the client no. (The connection stays up: finishing the stream
/// delivers the reply.)
async fn deny(mut tx: SendStream) -> Result<()> {
    send(&mut tx, &SyncMsg::Denied).await?;
    tx.finish()?;
    Ok(())
}

/// A space pushed to us: accept only if policy allows and the ops prove that
/// both we and the pusher are members.
fn accept_invite(inner: &Inner, from: SignPk, space: SpaceId, ops: Vec<SignedOp>) -> bool {
    if ops.len() > MAX_INVITE_OPS {
        return false;
    }
    let Some(genesis) = ops.iter().find(|o| o.id() == space).cloned() else {
        return false;
    };
    let Ok(mut r) = Replica::join(inner.keys.clone(), genesis, None) else {
        return false;
    };
    r.ingest_batch(ops, vec![]);
    match r.my_role() {
        None => return false,
        Some(Role::Relay) if !inner.accept_relay_invites => return false,
        _ => {}
    }
    if !r.is_member(&from) {
        return false;
    }
    // Policies may durably record consent state: invoke only for a valid
    // invitation, before the membership itself is attached to storage.
    if !(inner.invite_policy)(&from, &space) {
        return false;
    }
    // Serialize the initial admission with subsequent frames and simultaneous invites.
    let mut spaces = inner.spaces.lock();
    if spaces.contains_key(&space) {
        return true;
    }
    let mut quota = inner.keeper_budget.lock();
    if let Some(q) = quota.as_ref()
        && q.invite(&r, inner.keys.sign_pk()).is_err()
    {
        return false;
    }
    // Re-create with the store attached so everything is persisted.
    let all = r.all_ops();
    let Some(genesis) = all.iter().find(|o| o.id() == space).cloned() else {
        return false;
    };
    let Ok(mut r) = Replica::join(inner.keys.clone(), genesis, inner.store.clone()) else {
        return false;
    };
    inner.prepare(&mut r);
    if let Some(q) = quota.as_mut()
        && q.restore_space(space, &all, &[]).is_err()
    {
        return false;
    }
    r.ingest_batch(all, vec![]);
    spaces.insert(space, r);
    drop(quota);
    drop(spaces);
    inner.emit(NetEvent::SpaceAdded { space, from });
    true
}

/// Anyone may ask for our card (it's public and self-signed). It names this
/// device only for those allowed to know the name ([`Inner::card_name_for`]).
async fn serve_card(inner: &Arc<Inner>, peer: SignPk, mut tx: SendStream) -> Result<()> {
    let card = ContactCard::new(&inner.keys, &inner.card_name_for(&peer));
    send(&mut tx, &card).await?;
    tx.finish()?;
    Ok(())
}

async fn serve_eph(inner: &Arc<Inner>, peer: SignPk, mut rx: RecvStream) -> Result<()> {
    let (msg, _permit) = recv_ephemeral(&mut rx, &inner.frames(&peer), inner.max_ephemeral).await?;
    let data = inner.with_space(&msg.space, |r| {
        if !r.is_member(&peer) {
            return None;
        }
        r.open_ephemeral(&msg.epoch, &msg.nonce, &eph_aad(&msg.space, &peer.0), &msg.ciphertext)
    })?;
    if let Some(data) = data {
        inner.mark_ok(peer);
        inner.emit(NetEvent::Ephemeral { space: msg.space, from: peer, data });
    }
    Ok(())
}

// ─────────────────────────────── client side ───────────────────────────────

/// A fresh connection for another protocol ([`Node::connect`]).
async fn connect(inner: &Arc<Inner>, peer: &SignPk, alpn: &[u8]) -> Result<Connection> {
    let addr = inner.addr_of(peer)?;
    match tokio::time::timeout(CONNECT_TIMEOUT, inner.endpoint.connect(addr, alpn)).await {
        Ok(Ok(c)) => {
            inner.watch(&c);
            Ok(c)
        }
        Ok(Err(e)) => Err(e.into()),
        Err(_) => Err(anyhow!("connect timed out")),
    }
}

/// The pooled connection to `peer`, dialed if there is none. One that has
/// already closed is dropped from the pool and redialed.
pub(crate) async fn pooled(inner: &Arc<Inner>, peer: &SignPk) -> Result<PooledConn> {
    let c = inner.pool.get(peer).await?;
    inner.watch(&c);
    Ok(c)
}

/// Run one exchange (`$body`, a future using `$conn`) on the pooled
/// connection to `$peer`. If it fails because that connection died (the
/// peer restarted, moved networks...), drop it and try once more on a
/// freshly dialed one.
macro_rules! on_conn {
    ($inner:expr, $peer:expr, |$conn:ident| $body:expr) => {{
        let mut retried = false;
        loop {
            let $conn = match pooled($inner, $peer).await {
                Ok(c) => c,
                Err(e) => break Err(e),
            };
            match $body.await {
                Err(_) if !retried && $conn.close_reason().is_some() => {
                    retried = true;
                    drop($conn);
                    $inner.pool.forget($peer);
                }
                res => break res,
            }
        }
    }};
}
pub(crate) use on_conn;

/// Open a bi-stream of `kind` (labelled and prioritised). Waits while the
/// peer already has as many of our streams open as it allows.
pub(crate) async fn open_bi(conn: &Connection, kind: StreamKind) -> Result<(SendStream, RecvStream)> {
    let (mut tx, rx) = resources::within(resources::REPLY_TIMEOUT, "no stream", conn.open_bi()).await?;
    tx.set_priority(kind.priority()).ok();
    tx.write_all(&[kind as u8]).await?;
    Ok((tx, rx))
}

async fn sync_session(inner: &Arc<Inner>, peer: SignPk, space: SpaceId, trust_peer: bool) -> Result<SyncStats> {
    let hello =
        inner.with_space(&space, |r| (trust_peer || r.is_member(&peer)).then(|| (inventory(r), r.all_ops())))?;
    let (inv, ops) = hello.ok_or_else(|| anyhow!("peer is not a member of this space"))?;
    inner.flush_inventory(&space)?;
    on_conn!(inner, &peer, |conn| sync_exchange(inner, &conn, peer, space, inv.clone(), ops.clone()))
}

/// One sync session on its own stream of `conn`.
async fn sync_exchange(
    inner: &Arc<Inner>,
    conn: &Connection,
    peer: SignPk,
    space: SpaceId,
    inv: Inventory,
    ops: Vec<SignedOp>,
) -> Result<SyncStats> {
    let (mut tx, mut rx) = open_bi(conn, StreamKind::Sync).await?;
    let len = send_len(&mut tx, &SyncMsg::Hello { space, inv: inv.clone(), invite: None }).await?;
    let (mut reply, mut reply_permit) =
        recv_held::<SyncMsg>(&mut rx, resources::reply_timeout(len), &inner.reply_frames(&peer)).await?;
    if matches!(reply, SyncMsg::NeedInvite) {
        let len = send_len(&mut tx, &SyncMsg::Hello { space, inv, invite: Some(ops) }).await?;
        drop(reply_permit);
        (reply, reply_permit) = recv_held(&mut rx, resources::reply_timeout(len), &inner.reply_frames(&peer)).await?;
    }
    let (their_inv, their_want) = match reply {
        SyncMsg::Accept { inv, want } => (inv, want),
        SyncMsg::Denied => bail!("peer denied sync (we are not a member)"),
        SyncMsg::Removed { ops } => {
            inner.ingest(&space, Data { ops, envelopes: vec![] })?;
            bail!("peer denied sync (we were removed from this space)")
        }
        _ => bail!("unexpected sync reply"),
    };
    inner.note_inventory(&space, peer, &their_inv.envelopes)?;
    let out = inner.with_space(&space, |r| {
        let want = missing(r, &their_inv);
        let overhead = wire::encoded_size(&want, MAX_FRAME - 1)? + 1;
        Ok::<_, anyhow::Error>(SyncMsg::DataAndWant { data: gather(r, &their_want, MAX_FRAME - overhead)?, want })
    })??;
    let len = send_len(&mut tx, &out).await?;
    tx.finish()?;
    drop(out);
    drop(their_inv);
    drop(their_want);
    drop(reply_permit);
    let (msg, _data_permit) = recv_held(&mut rx, resources::reply_timeout(len), &inner.reply_frames(&peer)).await?;
    let SyncMsg::Data { data } = msg else {
        bail!("expected Data");
    };
    inner.note_path(peer, conn);
    inner.ingest(&space, data)
}

/// The owner of one running sync. Dropping `sync_all` aborts its JoinSet,
/// including tasks still waiting for a slot. A cancelled task must release
/// its pair so a later sync can start without restarting the node.
struct InflightEntry<'a> {
    inner: &'a Inner,
    key: (SignPk, SpaceId),
    active: bool,
}

impl Drop for InflightEntry<'_> {
    fn drop(&mut self) {
        if self.active {
            self.inner.inflight.lock().remove(&self.key);
        }
    }
}

async fn sync_once(inner: Arc<Inner>, peer: SignPk, space: SpaceId) {
    {
        let mut inflight = inner.inflight.lock();
        if let Some(again) = inflight.get_mut(&(peer, space)) {
            // One is running: it may have missed this change, so it runs once more.
            *again = true;
            return;
        }
        inflight.insert((peer, space), false);
    }
    let mut entry = InflightEntry { inner: &inner, key: (peer, space), active: true };
    let _slot = inner.sync_slots.acquire().await;
    loop {
        // No total deadline (a large sync over Bluetooth takes minutes):
        // every wait inside is bounded, and a dead connection fails it.
        let session = sync_session(&inner, peer, space, false);
        tokio::pin!(session);
        let res = tokio::select! {
            r = &mut session => r,
            _ = tokio::time::sleep(BUNDLE_AFTER) => {
                inner.offer_bundle(peer, space);
                session.await
            }
        };
        let ok = res.is_ok();
        if ok {
            inner.mark_ok(peer);
        } else {
            inner.mark_fail(peer);
            inner.offer_bundle(peer, space);
        }
        let mut inflight = inner.inflight.lock();
        match inflight.get_mut(&(peer, space)) {
            Some(again) if *again && ok => *again = false,
            _ => {
                // Retire under the same lock as the rerun check. A new caller
                // must not join a finished sync or lose its entry to our Drop.
                inflight.remove(&entry.key);
                entry.active = false;
                return;
            }
        }
    }
}

/// Push dirty spaces to their members; periodically sync everything.
async fn scheduler(inner: Arc<Inner>) {
    let mut last_full = Instant::now();
    loop {
        tokio::select! {
            _ = inner.wake.notified() => {}
            _ = tokio::time::sleep(PERIODIC_SYNC) => {}
        }
        tokio::time::sleep(DEBOUNCE).await;
        let periodic = last_full.elapsed() >= PERIODIC_SYNC;
        let explicit: HashSet<SpaceId> = std::mem::take(&mut *inner.dirty.lock());
        let mut dirty = explicit.clone();
        if periodic {
            last_full = Instant::now();
            let mut spaces = inner.spaces.lock();
            for r in spaces.values_mut() {
                // Reader keys due for replacing or deleting (a no-op for a
                // replica without a key policy). What it authors goes out
                // with this round.
                r.key_upkeep();
            }
            dirty.extend(spaces.keys().copied());
        }
        let me = inner.keys.sign_pk();
        let targets: Vec<(SignPk, SpaceId)> = {
            let spaces = inner.spaces.lock();
            let peers = inner.peers.lock();
            dirty
                .iter()
                .filter_map(|s| spaces.get(s).map(|r| (s, r)))
                // No longer a member: only push explicit local changes (e.g. our
                // own Leave op); periodic syncs would just be refused.
                .filter(|(s, r)| explicit.contains(*s) || r.my_role().is_some())
                .flat_map(|(s, r)| r.members().into_iter().map(move |(k, _)| (k.sign_pk, *s)).collect::<Vec<_>>())
                .filter(|(pk, _)| *pk != me)
                .filter(|(pk, _)| !peers.get(pk).is_some_and(|p| p.backing_off() && !p.nearby))
                .collect()
        };
        for (peer, space) in targets {
            tokio::spawn(sync_once(inner.clone(), peer, space));
        }
    }
}

/// With only loopback up, there may be no interface on which to join
/// multicast. Let profiles open and messages queue while the node's
/// discovery task waits for a usable interface. Shutdown aborts this task.
async fn retry_mdns<T, E: std::fmt::Display>(mut bind: impl FnMut() -> Result<T, E>) -> T {
    let mut delay = Duration::from_secs(1);
    loop {
        match bind() {
            Ok(mdns) => return mdns,
            Err(err) if delay == Duration::from_secs(1) => {
                eprintln!("[mycel] LAN discovery unavailable, retrying: {err}");
            }
            Err(_) => {}
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(30));
    }
}

/// Track nearby peers via mDNS and sync shared spaces when one appears.
async fn watch_mdns(inner: Arc<Inner>) {
    let mdns = retry_mdns(|| MdnsAddressLookup::builder().service_name("mycel").build(inner.endpoint.id())).await;
    let mut events = mdns.subscribe().await;
    let Ok(lookup) = inner.endpoint.address_lookup() else {
        return; // The endpoint closed during startup.
    };
    // Iroh publishes the endpoint's latest addresses to a newly added lookup.
    lookup.add(mdns);
    while let Some(ev) = events.next().await {
        on_lan_discovery(&inner, "raw", ev);
    }
}

fn on_lan_discovery(inner: &Arc<Inner>, source: &'static str, ev: DiscoveryEvent) {
    match ev {
        DiscoveryEvent::Discovered { endpoint_info, .. } => {
            let pk = to_sign_pk(&endpoint_info.endpoint_id);
            if pk == inner.keys.sign_pk() {
                return;
            }

            let name =
                endpoint_info.data.user_data().and_then(|u| u.as_ref().strip_prefix("mycel:").map(str::to_string));
            let newly = {
                let mut sources = inner.lan_sources.lock();
                sources.entry(pk).or_default().insert(source);
                let mut peers = inner.peers.lock();
                let p = peers.entry(pk).or_default();
                // `mycel:` alone: the peer hides its name (forget an old one).
                let name = name.map(|n| (!n.is_empty()).then_some(n));
                let newly = !p.nearby || name.as_ref().is_some_and(|n| p.name != *n);
                p.nearby = true;
                if let Some(name) = name {
                    p.name = name;
                }
                p.failures = 0;
                newly
            };
            inner.update_direct(pk);
            if newly {
                inner.emit(NetEvent::PeersChanged);
                let shared: Vec<SpaceId> =
                    inner.spaces.lock().iter().filter(|(_, r)| r.is_member(&pk)).map(|(s, _)| *s).collect();
                for s in shared {
                    tokio::spawn(sync_once(inner.clone(), pk, s));
                }
            }
        }
        DiscoveryEvent::Expired { endpoint_id } => {
            let pk = to_sign_pk(&endpoint_id);
            let changed = {
                let mut sources = inner.lan_sources.lock();
                if let Some(s) = sources.get_mut(&pk) {
                    s.remove(source);
                }
                let nearby = sources.get(&pk).is_some_and(|s| !s.is_empty());
                if !nearby {
                    sources.remove(&pk);
                }
                if let Some(p) = inner.peers.lock().get_mut(&pk) {
                    let changed = p.nearby != nearby;
                    p.nearby = nearby;
                    changed
                } else {
                    false
                }
            };
            inner.update_direct(pk);
            if changed {
                inner.emit(NetEvent::PeersChanged);
            }
        }
        _ => {}
    }
}

/// The name to advertise to everyone nearby: `name` only if the user chose
/// to show it, else nothing (the advertisement carries only the key).
fn nearby_name(name: &str, show: bool) -> &str {
    if show { name } else { "" }
}

/// `mycel:` and the advertised name (empty when it is hidden).
fn lan_user_data(name: &str) -> Option<UserData> {
    let mut s = format!("mycel:{name}");
    while s.len() > UserData::MAX_LENGTH {
        s.pop();
    }
    UserData::try_from(s).ok()
}

// ─────────────────────────────────── Node ───────────────────────────────────

/// A running Mycel device: identity, Iroh endpoint and its Space replicas.
pub struct Node {
    inner: Arc<Inner>,
    router: Router,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

/// Windows rounds sleeps and timeouts up to its 15.6 ms default timer tick,
/// which skews QUIC's pacing and loss timers, 20 ms call audio and the
/// emulated links' delays (tests ranked a 5 ms link below a slower one).
/// Ask for 1 ms, as browsers do for media; since Windows 10 2004 this only
/// affects this process. A no-op elsewhere.
pub fn fine_timers() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        // SAFETY: a plain winmm call. Never undone: it lasts as long as the process.
        ONCE.call_once(|| unsafe {
            windows_sys::Win32::Media::timeBeginPeriod(1);
        });
    }
}

impl Node {
    pub async fn spawn(keys: Arc<DeviceKeys>, opts: NodeOptions) -> Result<Self> {
        fine_timers();
        // Same Ed25519 key for transport and for Mycel signatures (domain-separated).
        let secret = SecretKey::from_bytes(&keys.seed());
        let memory = MemoryLookup::new();
        let mut alpns: Vec<Vec<u8>> = vec![ALPN.to_vec()];
        alpns.extend(opts.extra_protocols.iter().map(|p| p.alpn.clone()));
        let mesh = opts.mesh.clone().map(|o| Mesh::new(keys.clone(), &opts.name, o));
        if let (Some(mesh), Some(path)) = (&mesh, opts.custody_path.as_deref())
            && let Err(error) = mesh.open_custody(path)
        {
            eprintln!("mycel: carrier storage unavailable: {error:#}");
        }
        let returns = if mesh.is_some() && opts.store.is_some() {
            opts.custody_path.as_ref().and_then(|p| {
                receipts::Queue::open(&p.with_extension("returns.redb"), keys.sign_pk())
                    .map(Arc::new)
                    .map_err(|error| eprintln!("mycel: private delivery receipt queue unavailable: {error:#}"))
                    .ok()
            })
        } else {
            None
        };
        let mut links = opts.links;
        if let Some(m) = &mesh {
            alpns.push(mesh::ALPN.to_vec());
            links.push(Arc::new(m.clone()));
        }
        let builder = match opts.mode {
            // A loopback IPv4 bind alone leaves Iroh's default IPv6
            // wildcard socket in place. Local test profiles need neither
            // wildcard listener.
            NetMode::Local => endpoint_builder()
                .clear_ip_transports()
                .relay_mode(iroh::RelayMode::Disabled)
                .bind_addr(format!("127.0.0.1:{}", opts.port).as_str())?,
            NetMode::Lan => endpoint_builder()
                .relay_mode(iroh::RelayMode::Disabled)
                .bind_addr(format!("0.0.0.0:{}", opts.port).as_str())?,
            NetMode::Internet => services::internet_builder(&opts.services)?,
        };
        let mut builder = builder
            .secret_key(secret)
            .alpns(alpns)
            .path_selector(Arc::new(link::MycelPathSelector::default()))
            .transport_config(link::transport_config());
        if let Some(ud) = lan_user_data(nearby_name(&opts.name, opts.show_name_nearby)) {
            builder = builder.user_data_for_address_lookup(ud);
        }
        if !opts.ip {
            builder = builder.clear_ip_transports();
        }
        for l in &links {
            builder = builder.add_custom_transport(l.transport());
        }
        let endpoint = builder.bind().await?;
        if let Some(m) = &mesh {
            m.attach(endpoint.clone());
        }
        endpoint.address_lookup()?.add(memory.clone());
        let link_lookup = MemoryLookup::new();
        endpoint.address_lookup()?.add(link_lookup.clone());
        // Records: where each device says how to reach it. A test's
        // directory, or on the internet the DHT and n0's DNS server.
        let given = opts.mesh.as_ref().and_then(|o| o.directory.clone());
        let records = services::records(&endpoint, &keys, opts.mode, &opts.services, given);
        if let Some(m) = &mesh {
            // devices beyond our mesh: through gateways or relays
            endpoint.address_lookup()?.add(m.address_lookup());
            if let Some(r) = &records {
                m.set_directory(r.dir.clone());
                m.set_own_record(r.own.clone());
            }
        }
        // LAN discovery (`_mycel._udp`): iroh's mDNS sends its own multicast,
        // which iOS allows only with Apple's multicast entitlement, so on iOS
        // the system's Bonjour responder discovers and advertises instead
        // (native_mdns.rs). Only one of the two runs, or they would claim the
        // same instance name. They interoperate: vendor/swarm-discovery.
        let discover_lan = opts.ip && opts.mode != NetMode::Local;
        let native_lan = cfg!(target_os = "ios")
            || cfg!(target_os = "macos") && std::env::var_os("MYCEL_NATIVE_MDNS").is_some_and(|v| v == "1");
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let native_mdns = if discover_lan && native_lan {
            let sockets = endpoint.bound_sockets();
            let port = sockets.iter().find(|a| a.is_ipv4()).or_else(|| sockets.first()).map_or(0, |a| a.port());
            match native_mdns::NativeMdns::start(endpoint.id(), port) {
                Ok((lookup, events)) => {
                    endpoint.address_lookup()?.add(lookup.clone());
                    Some((lookup, events))
                }
                Err(err) => {
                    eprintln!("[mycel] native Bonjour unavailable: {err}");
                    None
                }
            }
        } else {
            None
        };
        let (events, _) = broadcast::channel(1024);
        let pool = Pool::new(endpoint.clone());
        let chunks = chunks::Chunks::open(opts.blob_dir.as_deref(), opts.cache_budget);
        let inner = Arc::new(Inner {
            keys,
            mode: opts.mode,
            name: Mutex::new(opts.name),
            show_name_nearby: AtomicBool::new(opts.show_name_nearby),
            card_name_to: opts.card_name_to,
            store: opts.store,
            blob_dir: opts.blob_dir,
            invite_policy: opts.invite_policy,
            blob_push_policy: opts.blob_push_policy,
            accept_relay_invites: opts.accept_relay_invites,
            keeper_budget: Mutex::new(opts.keeper_budget),
            returns,
            feed_validator: opts.feed_validator,
            spaces: Mutex::default(),
            peers: Mutex::default(),
            lan_sources: Mutex::default(),
            events,
            memory,
            link_lookup,
            link_addrs: Mutex::default(),
            links,
            mesh: mesh.clone(),
            pkarr: records.as_ref().and_then(|r| r.pkarr.clone()),
            endpoint: endpoint.clone(),
            dirty: Mutex::default(),
            wake: Notify::new(),
            inflight: Mutex::default(),
            sync_slots: Semaphore::new(16),
            pool,
            accepted: AtomicU64::new(0),
            blob_served: AtomicU64::new(0),
            bundled: Mutex::default(),
            max_ephemeral: opts.max_ephemeral.min(wire::MAX_FRAME - wire::max_ephemeral_frame(0)),
            member_frames: resources::Frames::members(),
            stranger_frames: resources::Frames::strangers(),
            chunks,
        });
        let mut router = Router::builder(endpoint).accept(ALPN, Handler { inner: inner.clone() });
        for p in opts.extra_protocols {
            router = router.accept(p.alpn, Forward(p.incoming));
        }
        if let Some(m) = &mesh {
            router = router.accept(mesh::ALPN, m.protocol());
        }
        let router = router.spawn();
        let mut tasks = vec![tokio::spawn(scheduler(inner.clone()))];
        let reaper = inner.clone();
        tasks.push(tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                reaper.pool.reap(POOL_IDLE);
                reaper.expire_reachability(Instant::now());
            }
        }));
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let Some((lookup, mut events)) = native_mdns {
            let native_inner = inner.clone();
            tasks.push(tokio::spawn(async move {
                let _keep_alive = lookup;
                while let Some(ev) = events.recv().await {
                    on_lan_discovery(&native_inner, "native", ev);
                }
            }));
        }
        if discover_lan && !native_lan {
            tasks.push(tokio::spawn(watch_mdns(inner.clone())));
        }
        if let Some(r) = records {
            tasks.push(tokio::spawn(r.own.run()));
            if let (Some(pkarr), Some(m)) = (r.pkarr, &inner.mesh) {
                tasks.push(tokio::spawn(services::watch(pkarr, m.clone(), inner.endpoint.clone())));
            }
        }
        if let Some(m) = &inner.mesh {
            let weak = Arc::downgrade(&inner);
            if let Some(queue) = &inner.returns {
                let observer = Arc::downgrade(queue);
                m.set_receipt_observer(Arc::new(move |event| {
                    if let Some(queue) = observer.upgrade() {
                        match event {
                            mesh::ReceiptEvent::Signed { id, dst, sig } => queue.acknowledge(id, dst, sig),
                            mesh::ReceiptEvent::Preimage(commit) => queue.acknowledge_preimage(commit),
                        }
                    }
                }));
                queue.replay(m);
                let node = Arc::downgrade(&inner);
                tasks.push(tokio::spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_secs(300)).await;
                        let Some(node) = node.upgrade() else { return };
                        if let (Some(queue), Some(mesh)) = (&node.returns, &node.mesh) {
                            queue.replay(mesh);
                        }
                    }
                }));
            }
            let mut handoffs = m.watch_handoffs();
            let node = weak.clone();
            tasks.push(tokio::spawn(async move {
                while let Some((dst, id)) = handoffs.recv().await {
                    let Some(node) = node.upgrade() else { return };
                    node.handed_off(dst, id);
                }
            }));
            m.set_bundle_receiver(Arc::new(move |source, bytes| {
                weak.upgrade().map_or(mesh::BundleAck::Reject, |node| node.deliver_bundle_ack(source, &bytes))
            }));
        }
        let initial_name = inner.nearby_name();
        for l in &inner.links {
            l.set_name(&initial_name);
            let (tx, mut rx) = mpsc::unbounded_channel();
            let kind = l.kind();
            if let Err(e) = l.start(tx) {
                eprintln!("[mycel] {} unavailable: {e:#}", kind.label());
                continue;
            }
            let inner = inner.clone();
            tasks.push(tokio::spawn(async move {
                while let Some(ev) = rx.recv().await {
                    inner.on_link_event(ev);
                }
            }));
        }
        Ok(Node { inner, router, tasks })
    }

    pub fn keys(&self) -> &Arc<DeviceKeys> {
        &self.inner.keys
    }

    pub fn id(&self) -> SignPk {
        self.inner.keys.sign_pk()
    }

    pub fn mode(&self) -> NetMode {
        self.inner.mode
    }

    pub fn subscribe(&self) -> broadcast::Receiver<NetEvent> {
        self.inner.events.subscribe()
    }

    pub fn addr(&self) -> EndpointAddr {
        self.router.endpoint().addr()
    }

    /// Addresses other devices can reach us on (real interface IPs, not
    /// wildcard binds; loopback excluded unless that's all there is).
    pub fn local_addresses(&self) -> Vec<String> {
        let mut addrs: Vec<std::net::SocketAddr> = self.addr().ip_addrs().copied().collect();
        if addrs.iter().any(|a| !a.ip().is_loopback()) {
            addrs.retain(|a| !a.ip().is_loopback());
        }
        addrs.sort();
        addrs.dedup();
        addrs.iter().map(|a| a.to_string()).collect()
    }

    /// Remember direct addresses for a peer (from a contact code), so we can
    /// reach it even on networks where mDNS is blocked.
    pub fn add_peer_hints(&self, peer: SignPk, addrs: &[std::net::SocketAddr]) {
        if addrs.is_empty() {
            return;
        }
        if let Ok(id) = to_endpoint_id(&peer) {
            let mut a = EndpointAddr::new(id);
            for x in addrs {
                a = a.with_ip_addr(*x);
            }
            self.inner.memory.add_endpoint_info(a);
        }
    }

    /// Tell the node how to reach a peer directly (tests / manual pairing).
    pub fn add_peer_addr(&self, addr: EndpointAddr) {
        self.inner.memory.add_endpoint_info(addr);
    }

    /// The mesh router, if this node relays.
    pub fn mesh(&self) -> Option<&Mesh> {
        self.inner.mesh.as_ref()
    }

    /// DHT nodes this device knows now (`ip:port`): keep them for
    /// [`Services::dht_nodes`] on the next start, so joining the DHT then
    /// doesn't depend on its well-known bootstrap hosts. Empty without the
    /// DHT.
    pub async fn dht_nodes(&self) -> Vec<String> {
        match &self.inner.pkarr {
            Some(p) => p.dht_nodes().await,
            None => Vec::new(),
        }
    }

    /// Where holders of files are announced and looked up on the internet:
    /// the DHT node this device already runs for its records. `None` when
    /// the DHT is switched off or this isn't the internet mode.
    #[cfg(feature = "dht")]
    pub fn dht_holders(&self) -> Option<chunks::DhtHolders> {
        Some(chunks::DhtHolders::with(self.inner.pkarr.as_ref()?.dht()?))
    }

    /// What the DHT tells this device about itself; `None` without it.
    pub async fn dht_status(&self) -> Option<mesh::directory::DhtStatus> {
        self.inner.pkarr.as_ref()?.dht_status().await
    }

    /// `peer`'s record as the directory on the internet has it now (our own
    /// too): where to dial it, whether it relays, which devices relay for
    /// it. `None`: no record, or no directory. For diagnostics and tests.
    pub async fn published_record(&self, peer: SignPk) -> Option<mesh::directory::Record> {
        use mesh::directory::Directory;
        let record = self.inner.pkarr.as_ref()?.get(peer).await?;
        mesh::directory::read(&record, Some(&peer))
    }

    /// Health of each link (peer-to-peer Wi-Fi, Bluetooth, each kind of
    /// network interface).
    pub fn link_status(&self) -> Vec<LinkStatus> {
        self.inner.links.iter().flat_map(|l| l.statuses()).collect()
    }

    /// The name in this device's contact card, also advertised nearby when
    /// [`Node::set_show_name_nearby`] allows it.
    pub fn set_name(&self, name: &str) {
        *self.inner.name.lock() = name.to_string();
        self.advertise_name();
    }

    /// Whether everyone nearby (not only people given the contact card)
    /// sees this device's name. Off: advertisements carry only its key.
    pub fn set_show_name_nearby(&self, show: bool) {
        self.inner.show_name_nearby.store(show, Ordering::Release);
        self.advertise_name();
    }

    pub fn shows_name_nearby(&self) -> bool {
        self.inner.show_name_nearby.load(Ordering::Acquire)
    }

    /// Every link and the LAN advertisement get [`Inner::nearby_name`]: the
    /// one way a name reaches them after start.
    fn advertise_name(&self) {
        let name = self.inner.nearby_name();
        for l in &self.inner.links {
            l.set_name(&name);
        }
        if self.inner.mode != NetMode::Local {
            self.router.endpoint().set_user_data_for_address_lookup(lan_user_data(&name));
        }
    }

    pub fn card(&self) -> ContactCard {
        ContactCard::new(&self.inner.keys, &self.inner.name.lock())
    }

    pub fn peers(&self) -> HashMap<SignPk, PeerState> {
        self.inner.peers.lock().clone()
    }

    // ───────────── spaces ─────────────

    /// Found a new Space; returns its id and the genesis op.
    pub fn create_space(&self) -> Result<(SpaceId, SignedOp)> {
        let (mut r, genesis) = Replica::create(self.inner.keys.clone(), self.inner.store.clone())?;
        self.inner.prepare(&mut r);
        let id = r.space_id();
        self.inner.spaces.lock().insert(id, r);
        Ok((id, genesis))
    }

    pub fn join_space(&self, genesis: SignedOp) -> Result<SpaceId> {
        let mut r = Replica::join(self.inner.keys.clone(), genesis, self.inner.store.clone())?;
        self.inner.prepare(&mut r);
        let id = r.space_id();
        self.inner.spaces.lock().entry(id).or_insert(r);
        Ok(id)
    }

    /// Insert a restored replica (from storage at startup).
    pub fn insert_replica(&self, mut r: Replica) -> SpaceId {
        self.inner.prepare(&mut r);
        let id = r.space_id();
        self.inner.spaces.lock().insert(id, r);
        id
    }

    pub fn space_ids(&self) -> Vec<SpaceId> {
        self.inner.spaces.lock().keys().copied().collect()
    }

    /// Run `f` against a Space replica (sync lock: no awaiting inside).
    pub fn with_space<R>(&self, space: &SpaceId, f: impl FnOnce(&mut Replica) -> R) -> Result<R> {
        self.inner.with_space(space, f)
    }

    /// Local change happened: push to members soon and notify the app.
    pub fn changed(&self, space: SpaceId) {
        self.inner.emit(NetEvent::SpaceChanged { space });
        self.inner.schedule(space);
    }

    /// One full bidirectional sync of `space` with `peer`, now.
    ///
    /// `trust_peer` lets a freshly-invited device sync with its inviter before
    /// it has learned (via that very sync) that the inviter is a member.
    pub async fn sync_with(&self, peer: SignPk, space: SpaceId, trust_peer: bool) -> Result<SyncStats> {
        let res = sync_session(&self.inner, peer, space, trust_peer).await;
        match &res {
            Ok(_) => self.inner.mark_ok(peer),
            Err(_) => self.inner.mark_fail(peer),
        }
        res
    }

    /// Sync `space` with every member now and wait (best effort).
    pub async fn sync_all(&self, space: SpaceId) {
        let me = self.id();
        let members: Vec<SignPk> =
            self.with_space(&space, |r| r.members().into_iter().map(|(k, _)| k.sign_pk).collect()).unwrap_or_default();
        let mut set = tokio::task::JoinSet::new();
        for pk in members.into_iter().filter(|p| *p != me) {
            set.spawn(sync_once(self.inner.clone(), pk, space));
        }
        while set.join_next().await.is_some() {}
    }

    /// Open a connection to a device for another protocol (see
    /// [`ExtraProtocol`]): dialed by key over every path the node knows
    /// (network, links, relay), with multipath failover.
    pub async fn connect(&self, peer: SignPk, alpn: &[u8]) -> Result<Connection> {
        let res = connect(&self.inner, &peer, alpn).await;
        match &res {
            Ok(c) => {
                self.inner.note_path(peer, c);
                self.inner.mark_ok(peer);
            }
            Err(_) => self.inner.mark_fail(peer),
        }
        res
    }

    /// QUIC connections (handshakes) this node has dialed and accepted.
    pub fn connection_counts(&self) -> ConnectionCounts {
        ConnectionCounts {
            dialed: self.inner.pool.dialed.load(Ordering::Relaxed),
            accepted: self.inner.accepted.load(Ordering::Relaxed),
        }
    }

    /// Close pooled connections unused for `idle` now (the node does this
    /// itself every few seconds with [`POOL_IDLE`]).
    pub fn close_idle_connections(&self, idle: Duration) {
        self.inner.pool.reap(idle);
    }

    /// A connection of another protocol finished an exchange with `peer`:
    /// count it as the peer being online, and remember the path it used.
    pub fn note_connection(&self, peer: SignPk, conn: &Connection) {
        self.inner.note_path(peer, conn);
        self.inner.mark_ok(peer);
    }

    // ───────────── cards, ephemeral, blobs ─────────────

    /// Fetch a device's self-signed contact card (anyone may ask).
    pub async fn fetch_card(&self, peer: SignPk) -> Result<ContactCard> {
        self.card_fetch(peer).await
    }

    /// [`Node::fetch_card`] as a future that doesn't borrow the node, for a
    /// task that must not keep the node's owner alive while it waits.
    pub fn card_fetch(&self, peer: SignPk) -> impl Future<Output = Result<ContactCard>> + Send + 'static {
        let inner = self.inner.clone();
        async move {
            let inner = &inner;
            let card: ContactCard = on_conn!(inner, &peer, |conn| async {
                let (mut tx, mut rx) = open_bi(&conn, StreamKind::Card).await?;
                tx.finish()?;
                recv_small(&mut rx, resources::REPLY_TIMEOUT, &inner.reply_frames(&peer)).await
            })?;
            card.verify()?;
            if card.keys.sign_pk != peer {
                bail!("card does not belong to peer");
            }
            Ok(card)
        }
    }

    /// Fire-and-forget an encrypted ephemeral message to online members.
    /// Payloads are limited to [`NodeOptions::max_ephemeral`] bytes.
    pub fn send_ephemeral(&self, space: SpaceId, data: Vec<u8>) -> Result<()> {
        anyhow::ensure!(data.len() <= self.inner.max_ephemeral, "ephemeral message too large");
        let me = self.id();
        let (msg, members) = self.with_space(&space, |r| {
            let sealed = r.seal_ephemeral(&eph_aad(&space, &me.0), &data);
            let members: Vec<SignPk> = r
                .members()
                .into_iter()
                .filter(|(_, role)| role.can_read())
                .map(|(k, _)| k.sign_pk)
                .filter(|pk| *pk != me)
                .collect();
            (sealed, members)
        })?;
        let (epoch, nonce, ciphertext) = msg.context("no usable epoch key")?;
        let msg = Arc::new(EphMsg { space, epoch, nonce, ciphertext });
        let online: HashSet<SignPk> = self.peers().into_iter().filter(|(_, p)| p.online()).map(|(pk, _)| pk).collect();
        for pk in members.into_iter().filter(|p| online.contains(p)) {
            let inner = self.inner.clone();
            let msg = msg.clone();
            tokio::spawn(async move {
                let _ = on_conn!(&inner, &pk, |conn| async {
                    let mut tx = resources::within(resources::REPLY_TIMEOUT, "no stream", conn.open_uni()).await?;
                    tx.set_priority(StreamKind::Ephemeral.priority()).ok();
                    tx.write_all(&[StreamKind::Ephemeral as u8]).await?;
                    send(&mut tx, &*msg).await?;
                    tx.finish()?;
                    tx.stopped().await?;
                    anyhow::Ok(())
                });
            });
        }
        Ok(())
    }

    pub async fn shutdown(&self) -> Result<()> {
        for t in &self.tasks {
            t.abort();
        }
        for l in &self.inner.links {
            l.stop();
        }
        self.inner.pool.shutdown();
        // Closing sends every peer a CONNECTION_CLOSE at once, then waits
        // for them to acknowledge it, up to 3 probe timeouts per connection.
        // Over a slow radio, or to peers already gone, that is seconds:
        // don't hold up quitting for it.
        if let Ok(r) = tokio::time::timeout(SHUTDOWN_GRACE, self.router.shutdown()).await {
            r?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod inflight_tests {
    use super::*;

    #[tokio::test]
    async fn cancelling_a_queued_sync_releases_the_pair_for_the_next_attempt() {
        let node =
            Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "cancel")).await.unwrap();
        let peer = DeviceKeys::generate().sign_pk();
        let (space, _) = node.create_space().unwrap();
        let key = (peer, space);
        // Stall before the first network operation without relying on a slow peer.
        let slots = &node.inner.sync_slots;
        let all = u32::try_from(slots.available_permits()).unwrap();
        let permits = slots.acquire_many(all).await.unwrap();
        for _ in 0..2 {
            let mut set = tokio::task::JoinSet::new();
            set.spawn(sync_once(node.inner.clone(), peer, space));
            tokio::time::timeout(Duration::from_secs(5), async {
                while !node.inner.inflight.lock().contains_key(&key) {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();

            // A duplicate requests a rerun, but must not release the owner's entry.
            sync_once(node.inner.clone(), peer, space).await;
            assert_eq!(node.inner.inflight.lock().get(&key), Some(&true));
            // Like a cancelled sync_all, but wait for task destruction before checking.
            set.shutdown().await;
            assert!(!node.inner.inflight.lock().contains_key(&key));
        }
        drop(permits);
        assert_eq!(slots.available_permits(), all as usize);
        node.shutdown().await.unwrap();
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;
    use link::{CustomAddr, TRANSPORT_BLUETOOTH, TRANSPORT_MESH, TRANSPORT_PEER_WIFI};

    #[tokio::test]
    async fn local_mode_only_binds_loopback() {
        let node =
            Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "loopback")).await.unwrap();
        let sockets = node.inner.endpoint.bound_sockets();
        assert!(!sockets.is_empty());
        assert!(sockets.iter().all(|addr| addr.ip().is_loopback()), "{sockets:?}");
        node.shutdown().await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn mdns_retries_until_an_interface_returns_with_bounded_backoff() {
        let start = tokio::time::Instant::now();
        let mut attempts = Vec::new();
        let service = retry_mdns(|| {
            attempts.push(start.elapsed().as_secs());
            if attempts.len() < 8 { Err("no multicast interface") } else { Ok("bound") }
        })
        .await;
        assert_eq!(service, "bound");
        assert_eq!(attempts, [0, 1, 3, 7, 15, 31, 61, 91]);
    }

    #[test]
    fn direct_discovery_excludes_mesh_and_recent_exchanges() {
        let mut state = PeerState { last_ok: Some(Instant::now()), ..Default::default() };
        assert!(state.online());
        assert!(!state.is_directly_discovered());
        state.links.insert(PathKind::Mesh);
        assert!(!state.is_directly_discovered());
        for kind in [PathKind::Bluetooth, PathKind::PeerWifi] {
            state.links.insert(kind);
            assert!(state.is_directly_discovered());
            state.links.remove(&kind);
            assert!(!state.is_directly_discovered());
        }
        state.nearby = true;
        assert!(state.is_directly_discovered());
    }

    #[tokio::test]
    async fn lan_discovery_sources_expire_independently() {
        let node = Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "lan-source-test"))
            .await
            .unwrap();
        let peer = DeviceKeys::generate().sign_pk();
        let id = to_endpoint_id(&peer).unwrap();
        let found = || DiscoveryEvent::Discovered {
            endpoint_info: iroh::address_lookup::EndpointInfo::from_parts(id, Default::default()),
            last_updated: None,
        };
        let lost = || DiscoveryEvent::Expired { endpoint_id: id };
        on_lan_discovery(&node.inner, "native", found());
        on_lan_discovery(&node.inner, "raw", found());
        on_lan_discovery(&node.inner, "raw", lost());
        assert!(node.peers()[&peer].nearby);
        assert!(node.peers()[&peer].is_directly_discovered());
        on_lan_discovery(&node.inner, "native", lost());
        assert!(!node.peers()[&peer].nearby);
        assert!(!node.peers()[&peer].online());
        node.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn recent_reachability_expiry_emits_once_and_preserves_path_history() {
        let node = Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "expiry-test"))
            .await
            .unwrap();
        let gone = DeviceKeys::generate().sign_pk();
        let live = DeviceKeys::generate().sign_pk();
        let last_seen = Instant::now();
        node.inner
            .peers
            .lock()
            .insert(gone, PeerState { last_ok: Some(last_seen), via: Some(PathKind::Relay), ..Default::default() });
        node.inner
            .peers
            .lock()
            .insert(live, PeerState { last_ok: Some(last_seen), nearby: true, ..Default::default() });
        let mut events = node.subscribe();
        node.inner.expire_reachability(last_seen + ONLINE_WINDOW);
        assert!(matches!(events.try_recv(), Ok(NetEvent::PeersChanged)));
        assert!(!node.peers()[&gone].online());
        assert_eq!(node.peers()[&gone].via, Some(PathKind::Relay));
        assert!(node.peers()[&live].online());
        node.inner.expire_reachability(last_seen + ONLINE_WINDOW);
        assert!(events.try_recv().is_err());
        node.shutdown().await.unwrap();
    }

    /// A dial can start while a radio discovery is waiting to update the
    /// peer list. At that point the endpoint must already know the new path.
    #[tokio::test]
    async fn a_dial_can_see_a_second_radio_before_the_peer_list_updates() {
        let opts = NodeOptions::new(NetMode::Local, "dial");
        let node = Node::spawn(Arc::new(DeviceKeys::generate()), opts).await.unwrap();
        let peer = DeviceKeys::generate().sign_pk();
        let id = to_endpoint_id(&peer).unwrap();
        let wifi = CustomAddr::from_parts(TRANSPORT_PEER_WIFI, &peer.0);
        let bt = CustomAddr::from_parts(TRANSPORT_BLUETOOTH, &peer.0);
        node.inner.on_link_event(LinkEvent::Found { peer, addr: wifi.clone(), name: None });

        let inner = node.inner.clone();
        let radio = bt.clone();
        let (update, published) = {
            // Pin discovery between address registration and updating the UI.
            let _peers = node.inner.peers.lock();
            let update = tokio::task::spawn_blocking(move || {
                inner.on_link_event(LinkEvent::Found { peer, addr: radio, name: None });
            });
            let start = Instant::now();
            // Never block on the address lock while holding the peer lock.
            while !node.inner.link_addrs.try_lock().is_some_and(|map| map.get(&peer).is_some_and(|s| s.contains(&bt))) {
                assert!(start.elapsed() < Duration::from_secs(5), "radio registration stalled");
                std::thread::sleep(Duration::from_millis(1));
            }
            (update, node.inner.link_lookup.get_endpoint_info(id).unwrap().into_endpoint_addr())
        };
        update.await.unwrap();
        assert!(published.addrs.contains(&iroh::TransportAddr::Custom(wifi.clone())));
        assert!(published.addrs.contains(&iroh::TransportAddr::Custom(bt.clone())), "backup missing at dial");
        node.inner.on_link_event(LinkEvent::Lost { peer, addr: wifi });
        let only = node.inner.link_lookup.get_endpoint_info(id).unwrap().into_endpoint_addr();
        assert_eq!(only.addrs, BTreeSet::from([iroh::TransportAddr::Custom(bt.clone())]));
        node.inner.on_link_event(LinkEvent::Lost { peer, addr: bt });
        assert!(node.inner.link_lookup.get_endpoint_info(id).is_none());
        node.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn direct_discovery_tracks_found_and_lost_link_addresses() {
        let node = Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "discovery-test"))
            .await
            .unwrap();
        let peer = DeviceKeys::generate().sign_pk();
        let addr = |id, suffix| {
            let mut data = peer.0.to_vec();
            data.push(suffix);
            CustomAddr::from_parts(id, &data)
        };
        let mesh = addr(TRANSPORT_MESH, 0);
        let wifi1 = addr(TRANSPORT_PEER_WIFI, 1);
        let wifi2 = addr(TRANSPORT_PEER_WIFI, 2);
        let bluetooth = addr(TRANSPORT_BLUETOOTH, 0);
        let found =
            |addr| node.inner.on_link_event(LinkEvent::Found { peer, addr, name: Some("Nearby device".into()) });
        let lost = |addr| node.inner.on_link_event(LinkEvent::Lost { peer, addr });
        let state = || node.peers().remove(&peer).unwrap();
        found(mesh);
        node.inner.mark_ok(peer);
        assert!(state().online());
        assert!(!state().is_directly_discovered());
        found(wifi1.clone());
        found(wifi2.clone());
        found(bluetooth.clone());
        assert!(state().is_directly_discovered());
        assert!(!state().nearby, "direct radio discovery must not claim an mDNS/LAN path");
        lost(wifi1);
        assert!(state().links.contains(&PathKind::PeerWifi), "one Wi-Fi address remains");
        lost(wifi2);
        assert!(!state().links.contains(&PathKind::PeerWifi));
        assert!(state().is_directly_discovered(), "Bluetooth remains");
        lost(bluetooth);
        assert!(!state().is_directly_discovered(), "mesh and last_ok cannot retain proximity");
        assert!(state().online(), "a remote reachable peer can remain online");
        node.shutdown().await.unwrap();
    }

    #[test]
    fn fill_route_via_name_reads_direct_peer_name() {
        let mut peers = HashMap::new();
        let via = DeviceKeys::generate().sign_pk();
        peers.insert(via, PeerState { name: Some("Bob".into()), ..Default::default() });
        let filled =
            fill_route_via_name(&peers, Some(mesh::MeshRoute { via, via_name: None, hops: 2, gateway: false }))
                .unwrap();
        assert_eq!(filled.via_name.as_deref(), Some("Bob"));
    }
}

fn fill_route_via_name(peers: &HashMap<SignPk, PeerState>, route: Option<mesh::MeshRoute>) -> Option<mesh::MeshRoute> {
    route.map(|mut r| {
        if r.via_name.is_none() {
            r.via_name = peers.get(&r.via).and_then(|v| v.name.clone());
        }
        r
    })
}

#[cfg(test)]
mod nearby_name_tests {
    use super::*;
    use link::MemNet;

    async fn node(net: &MemNet, name: &str, show: bool) -> Node {
        node_with_keys(net, Arc::new(DeviceKeys::generate()), name, show, Arc::new(|_| false)).await
    }

    async fn node_with_keys(
        net: &MemNet,
        keys: Arc<DeviceKeys>,
        name: &str,
        show: bool,
        card_name_to: CardNamePolicy,
    ) -> Node {
        let mut opts = NodeOptions::new(NetMode::Local, name);
        opts.card_name_to = card_name_to;
        opts.ip = false;
        opts.show_name_nearby = show;
        opts.links = vec![net.link(keys.sign_pk()) as Arc<dyn Link>];
        Node::spawn(keys, opts).await.unwrap()
    }

    async fn name_seen(by: &Node, of: &Node, want: Option<&str>) {
        for _ in 0..200 {
            if by.peers().get(&of.id()).is_some_and(|p| p.name.as_deref() == want) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("expected name {want:?}, got {:?}", by.peers().get(&of.id()).map(|p| p.name.clone()));
    }

    /// Links advertise the name only when the user chose to show it; the
    /// contact card always carries it.
    #[tokio::test]
    async fn links_advertise_the_name_only_when_shown() {
        let net = MemNet::new(0, PathKind::PeerWifi);
        let alice = node(&net, "Alice", false).await;
        let bob = node(&net, "Bob", true).await;
        name_seen(&alice, &bob, Some("Bob")).await;
        name_seen(&bob, &alice, None).await;
        assert!(!alice.shows_name_nearby() && bob.shows_name_nearby());
        assert_eq!(alice.card().name, "Alice");

        // Shown later: links pick it up (here, on the next discovery).
        alice.set_show_name_nearby(true);
        alice.set_name("Alicia");
        net.cut();
        net.restore();
        name_seen(&bob, &alice, Some("Alicia")).await;

        // Hidden again: renaming changes the card, not the advertisement.
        alice.set_show_name_nearby(false);
        alice.set_name("Al");
        assert_eq!(alice.card().name, "Al");
        assert_eq!(alice.inner.nearby_name(), "");
        assert_eq!(lan_user_data(&alice.inner.nearby_name()).unwrap().as_ref(), "mycel:");
        // and peers drop the name they had, not keep it
        net.cut();
        net.restore();
        name_seen(&bob, &alice, None).await;
        for n in [alice, bob] {
            n.shutdown().await.unwrap();
        }
    }

    /// The card served over the network names this device only for the
    /// devices it allows, or for everyone while its name is shown nearby;
    /// the empty name is signed like any other.
    #[tokio::test]
    async fn served_cards_name_the_device_only_for_whom_it_allows() {
        let net = MemNet::new(1, PathKind::PeerWifi);
        let friend_keys = Arc::new(DeviceKeys::generate());
        let friend_pk = friend_keys.sign_pk();
        let alice =
            node_with_keys(&net, Arc::new(DeviceKeys::generate()), "Alice", false, Arc::new(move |p| *p == friend_pk))
                .await;
        let friend = node_with_keys(&net, friend_keys, "Friend", false, Arc::new(|_| false)).await;
        let stranger = node(&net, "Stranger", false).await;
        for n in [&friend, &stranger] {
            name_seen(n, &alice, None).await;
        }
        assert_eq!(friend.fetch_card(alice.id()).await.unwrap().name, "Alice");
        let blank = stranger.fetch_card(alice.id()).await.unwrap();
        assert_eq!(blank.name, "");
        blank.verify().unwrap();
        assert_eq!(blank.keys, alice.keys().public());
        assert_eq!(alice.card().name, "Alice", "the card for codes always names her");
        alice.set_show_name_nearby(true);
        assert_eq!(stranger.fetch_card(alice.id()).await.unwrap().name, "Alice");
        for n in [alice, friend, stranger] {
            n.shutdown().await.unwrap();
        }
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn security_gather_deduplicates_requested_records() {
        let (r, genesis) = Replica::create(Arc::new(DeviceKeys::generate()), None).unwrap();
        let want = Inventory { ops: vec![genesis.id(); 1024], envelopes: vec![] };
        let data = gather(&r, &want, MAX_FRAME - 1).unwrap();
        assert_eq!(data.ops.len(), 1);
    }
}

#[cfg(test)]
mod security_gather_tests {
    use super::*;
    #[test]
    fn security_gather_envelope_duplicates_and_exact_budget() {
        let (mut r, genesis) = Replica::create(Arc::new(DeviceKeys::generate()), None).unwrap();
        let (_, env) = r.append(mycel_sync::StreamId::new_feed(), vec![42; 16 * 1024]).unwrap();
        let want = Inventory { ops: vec![genesis.id(); 1024], envelopes: vec![env.id(); 1024] };
        let expected = Data { ops: vec![genesis], envelopes: vec![env] };
        let size = wire::encoded_size(&expected, MAX_FRAME).unwrap();
        let actual = gather(&r, &want, size).unwrap();
        assert_eq!(actual.ops.len(), 1);
        assert_eq!(actual.envelopes.len(), 1);
        assert_eq!(wire::encoded_size(&actual, MAX_FRAME).unwrap(), size);
        assert!(gather(&r, &want, size - 1).is_err());
        assert!(gather(&r, &want, 128).is_err());
    }
}

#[cfg(test)]
mod security_exchange_tests {
    use super::*;

    #[tokio::test]
    async fn security_responder_deduplicates_want_over_real_quic() {
        let alice =
            Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "alice")).await.unwrap();
        let bob = Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "bob")).await.unwrap();
        let (space, genesis) = bob.create_space().unwrap();
        bob.with_space(&space, |r| r.add_member(alice.keys().public(), Role::Writer)).unwrap().unwrap();
        let conn = alice.inner.endpoint.connect(bob.addr(), ALPN).await.unwrap();
        let (mut tx, mut rx) = open_bi(&conn, StreamKind::Sync).await.unwrap();
        send(&mut tx, &SyncMsg::Hello { space, inv: Inventory::default(), invite: None }).await.unwrap();
        assert!(matches!(recv::<SyncMsg>(&mut rx).await.unwrap(), SyncMsg::Accept { .. }));
        send(
            &mut tx,
            &SyncMsg::DataAndWant {
                data: Data::default(),
                want: Inventory { ops: vec![genesis.id(); 1024], envelopes: vec![] },
            },
        )
        .await
        .unwrap();
        let SyncMsg::Data { data } = recv(&mut rx).await.unwrap() else { panic!("expected data") };
        assert_eq!(data.ops.len(), 1);
        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn security_initiator_deduplicates_want_over_real_quic() {
        let alice =
            Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "alice")).await.unwrap();
        let remote_keys = DeviceKeys::generate();
        let remote = endpoint_builder()
            .secret_key(SecretKey::from_bytes(&remote_keys.seed()))
            .relay_mode(iroh::RelayMode::Disabled)
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .unwrap();
        let (space, genesis) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(remote_keys.public(), Role::Writer)).unwrap().unwrap();
        let id = genesis.id();
        let remote_task = {
            let remote = remote.clone();
            tokio::spawn(async move {
                let conn = remote.accept().await.unwrap().await.unwrap();
                let (mut tx, mut rx) = conn.accept_bi().await.unwrap();
                assert_eq!(stream_kind(&mut rx).await.unwrap(), StreamKind::Sync);
                assert!(matches!(recv::<SyncMsg>(&mut rx).await.unwrap(), SyncMsg::Hello { .. }));
                send(
                    &mut tx,
                    &SyncMsg::Accept {
                        inv: Inventory::default(),
                        want: Inventory { ops: vec![id; 1024], envelopes: vec![] },
                    },
                )
                .await
                .unwrap();
                let SyncMsg::DataAndWant { data, .. } = recv(&mut rx).await.unwrap() else { panic!("expected data") };
                assert_eq!(data.ops.len(), 1);
                send(&mut tx, &SyncMsg::Data { data: Data::default() }).await.unwrap();
                tx.finish().unwrap();
                tx.stopped().await.unwrap();
            })
        };
        let conn = alice.inner.endpoint.connect(remote.addr(), ALPN).await.unwrap();
        let inv = alice.with_space(&space, |r| inventory(r)).unwrap();
        sync_exchange(&alice.inner, &conn, remote_keys.sign_pk(), space, inv, vec![]).await.unwrap();
        remote_task.await.unwrap();
        alice.shutdown().await.unwrap();
        remote.close().await;
    }
    #[tokio::test]
    async fn security_invite_policy_runs_only_after_validation() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut opts = NodeOptions::new(NetMode::Local, "receiver");
        let observed = calls.clone();
        opts.invite_policy = Arc::new(move |_, _| {
            observed.fetch_add(1, Ordering::Relaxed);
            false
        });
        let receiver = Node::spawn(Arc::new(DeviceKeys::generate()), opts).await.unwrap();
        let sender = Arc::new(DeviceKeys::generate());
        let (mut replica, genesis) = Replica::create(sender.clone(), None).unwrap();
        let space = genesis.id();
        assert!(!accept_invite(&receiver.inner, sender.sign_pk(), space, vec![genesis]));
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        replica.add_member(receiver.keys().public(), Role::Writer).unwrap();
        assert!(!accept_invite(&receiver.inner, sender.sign_pk(), space, replica.all_ops()));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert!(!receiver.inner.spaces.lock().contains_key(&space));
        receiver.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn security_ephemeral_plaintext_boundary() {
        let node =
            Node::spawn(Arc::new(DeviceKeys::generate()), NodeOptions::new(NetMode::Local, "ephemeral")).await.unwrap();
        let (space, _) = node.create_space().unwrap();
        assert!(node.send_ephemeral(space, vec![42; MAX_EPHEMERAL]).is_ok());
        assert!(node.send_ephemeral(space, vec![42; MAX_EPHEMERAL + 1]).is_err());
        node.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn on_bundle_accepts_sealed_and_legacy_bundles_and_receipts() {
        let alice_keys = Arc::new(DeviceKeys::generate());
        let bob_keys = Arc::new(DeviceKeys::generate());
        let mallory_keys = Arc::new(DeviceKeys::generate());
        let alice = Node::spawn(alice_keys.clone(), NodeOptions::new(NetMode::Local, "alice")).await.unwrap();
        let bob = Node::spawn(bob_keys.clone(), NodeOptions::new(NetMode::Local, "bob")).await.unwrap();

        let (space, _) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(bob_keys.public(), Role::Writer)).unwrap().unwrap();
        alice.with_space(&space, |r| r.add_member(mallory_keys.public(), Role::Writer)).unwrap().unwrap();
        let env1 = alice
            .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"sealed".to_vec()))
            .unwrap()
            .unwrap()
            .1;
        let env2 = alice
            .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"legacy".to_vec()))
            .unwrap()
            .unwrap()
            .1;
        let ops = alice.with_space(&space, |r| r.all_ops()).unwrap();

        // New MYCEL/DTN/2 sealed bundle works for legitimate sender, fails for spoofed src.
        let sealed_data = sealed_bundle::seal(
            alice_keys.sign_pk(),
            &bob_keys.public(),
            &sealed_bundle::Inner::Data { space, ops: ops.clone(), envelopes: vec![env1.clone()], want_return: false },
        )
        .unwrap();
        assert!(bob.inner.on_bundle(mallory_keys.sign_pk(), &sealed_data).is_err());
        bob.inner.on_bundle(alice_keys.sign_pk(), &sealed_data).unwrap();
        assert!(bob.with_space(&space, |r| r.has_envelope(&env1.id())).unwrap());

        // Legacy unencrypted DtnPayload bundle (with WANT suffix) is still accepted during transition.
        let mut legacy =
            wire::encode_bounded(&DtnPayload { space, data: Data { ops, envelopes: vec![env2.clone()] } }, 200 * 1024)
                .unwrap();
        legacy.extend_from_slice(receipts::WANT);
        bob.inner.on_bundle(alice_keys.sign_pk(), &legacy).unwrap();
        assert!(bob.with_space(&space, |r| r.has_envelope(&env2.id())).unwrap());

        // New MYCEL/DTN/2 return receipt updates Alice's holder tracking for Bob.
        let ret_new = receipts::test_seal_return(&bob_keys, &alice_keys.public(), space, vec![env1.id()]).unwrap();
        alice.inner.on_bundle(bob_keys.sign_pk(), &ret_new).unwrap();
        assert!(alice.with_space(&space, |r| r.holders(&env1.id()).contains(&bob_keys.sign_pk())).unwrap());

        // Legacy MYCEL/SEALED/RX/1 return receipt is still accepted.
        let ret_legacy =
            receipts::test_seal_legacy_return(&bob_keys, &alice_keys.public(), space, vec![env2.id()]).unwrap();
        alice.inner.on_bundle(bob_keys.sign_pk(), &ret_legacy).unwrap();
        assert!(alice.with_space(&space, |r| r.holders(&env2.id()).contains(&bob_keys.sign_pk())).unwrap());

        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn offer_bundle_reuses_sealed_bytes_after_retry_window() {
        let alice_keys = Arc::new(DeviceKeys::generate());
        let bob_keys = DeviceKeys::generate();
        let mut opts = NodeOptions::new(NetMode::Local, "alice");
        opts.mesh = Some(MeshOptions::default());
        let alice = Node::spawn(alice_keys, opts).await.unwrap();

        let (space, _) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(bob_keys.public(), Role::Writer)).unwrap().unwrap();
        alice.with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"msg1".to_vec())).unwrap().unwrap();

        alice.inner.offer_bundle(bob_keys.sign_pk(), space);
        assert_eq!(alice.mesh().unwrap().dtn_stats().originated, 1);
        let first_sealed = alice.inner.bundled.lock().get(&(bob_keys.sign_pk(), space)).unwrap().sealed.clone();

        // Expire the retry deadline without backdating past system startup.
        // Identical content must reuse cached ciphertext and create no duplicate.
        alice.inner.bundled.lock().get_mut(&(bob_keys.sign_pk(), space)).unwrap().retry_at = Instant::now();
        alice.inner.offer_bundle(bob_keys.sign_pk(), space);
        assert_eq!(alice.mesh().unwrap().dtn_stats().originated, 1);
        assert_eq!(alice.inner.bundled.lock().get(&(bob_keys.sign_pk(), space)).unwrap().sealed, first_sealed);

        // New content re-seals and originates a fresh bundle.
        alice.with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"msg2".to_vec())).unwrap().unwrap();
        alice.inner.offer_bundle(bob_keys.sign_pk(), space);
        assert_eq!(alice.mesh().unwrap().dtn_stats().originated, 2);
        assert_ne!(alice.inner.bundled.lock().get(&(bob_keys.sign_pk(), space)).unwrap().sealed, first_sealed);

        alice.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn on_bundle_answers_legacy_want_with_legacy_receipt_and_new_want_with_sealed_receipt() {
        struct NoopStore;
        impl Store for NoopStore {
            fn put_op(&self, _space: &SpaceId, _op: &SignedOp) {}
            fn put_envelope(&self, _space: &SpaceId, _env: &mycel_sync::Envelope) {}
            fn put_secrets(
                &self,
                _space: &SpaceId,
                _sealed: Vec<u8>,
                _durable: bool,
            ) -> std::result::Result<(), String> {
                Ok(())
            }
        }

        struct TempDir(std::path::PathBuf);
        impl TempDir {
            fn new(prefix: &str) -> Self {
                let path = std::env::temp_dir().join(format!("{prefix}-{}", mycel_crypto::random_u64()));
                std::fs::create_dir(&path).unwrap();
                Self(path)
            }
        }
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        let dir = TempDir::new("mycel-legacy-ret");
        let alice_keys = Arc::new(DeviceKeys::generate());
        let bob_keys = Arc::new(DeviceKeys::generate());
        let alice = Node::spawn(alice_keys.clone(), NodeOptions::new(NetMode::Local, "alice")).await.unwrap();
        let mut bob_opts = NodeOptions::new(NetMode::Local, "bob");
        bob_opts.store = Some(Arc::new(NoopStore));
        bob_opts.custody_path = Some(dir.0.join("custody.redb"));
        bob_opts.mesh = Some(MeshOptions::default());
        let bob = Node::spawn(bob_keys.clone(), bob_opts).await.unwrap();

        let (space, _) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(bob_keys.public(), Role::Writer)).unwrap().unwrap();
        let env_legacy = alice
            .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"from-old".to_vec()))
            .unwrap()
            .unwrap()
            .1;
        let env_new = alice
            .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"from-new".to_vec()))
            .unwrap()
            .unwrap()
            .1;
        // The second item on the page already has its immediate predecessor.
        // It must not cause a partial receipt to be cached for the whole page.
        let suffix = alice
            .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"suffix".to_vec()))
            .unwrap()
            .unwrap()
            .1;
        let ops = alice.with_space(&space, |r| r.all_ops()).unwrap();

        let sealed_new = sealed_bundle::seal(
            alice_keys.sign_pk(),
            &bob_keys.public(),
            &sealed_bundle::Inner::Data {
                space,
                ops: ops.clone(),
                envelopes: vec![env_new.clone(), suffix.clone()],
                want_return: true,
            },
        )
        .unwrap();
        // Later pages can arrive first. Clearing custody now would leave no
        // way to return a signed receipt after the previous page arrives.
        assert!(matches!(bob.inner.deliver_bundle_ack(alice_keys.sign_pk(), &sealed_new), mesh::BundleAck::Reject));
        assert!(bob.inner.returns.as_ref().unwrap().queued_packets().is_empty());

        let mut legacy = wire::encode_bounded(
            &DtnPayload { space, data: Data { ops: ops.clone(), envelopes: vec![env_legacy.clone()] } },
            200 * 1024,
        )
        .unwrap();
        legacy.extend_from_slice(receipts::WANT);
        bob.inner.on_bundle(alice_keys.sign_pk(), &legacy).unwrap();

        let packets = bob.inner.returns.as_ref().unwrap().queued_packets();
        assert_eq!(packets.len(), 1);
        let sealed_legacy = packets[0].strip_prefix(receipts::PACKET).expect("legacy sender must get legacy receipt");
        assert_eq!(
            receipts::test_open_legacy_return(&alice_keys, bob_keys.sign_pk(), sealed_legacy).unwrap(),
            vec![env_legacy.id()]
        );

        assert!(matches!(
            bob.inner.deliver_bundle_ack(alice_keys.sign_pk(), &sealed_new),
            mesh::BundleAck::Preimage(_)
        ));
        bob.inner.on_bundle(alice_keys.sign_pk(), &sealed_new).unwrap();
        bob.inner.offer_bundle(alice_keys.sign_pk(), space);
        assert!(!bob.inner.bundled.lock().contains_key(&(alice_keys.sign_pk(), space)), "no data echo");

        let packets = bob.inner.returns.as_ref().unwrap().queued_packets();
        assert_eq!(packets.len(), 2);
        let new_ret = packets.iter().find(|p| p.starts_with(sealed_bundle::PREFIX3)).expect("new receipt");
        assert_eq!(
            receipts::test_return_ids(&alice_keys, bob_keys.sign_pk(), new_ret).unwrap(),
            vec![env_new.id(), suffix.id()]
        );

        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn appends_past_a_full_page_work_on_either_side_of_a_handoff() {
        let bob = DeviceKeys::generate();
        let peer = bob.sign_pk();
        let mut opts = NodeOptions::new(NetMode::Local, "alice");
        opts.mesh = Some(MeshOptions::default());
        let alice = Node::spawn(Arc::new(DeviceKeys::generate()), opts).await.unwrap();
        let (space, _) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(bob.public(), Role::Writer)).unwrap().unwrap();
        let append = || {
            alice
                .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), vec![1; 110 * 1024]))
                .unwrap()
                .unwrap();
            alice.inner.offer_bundle(peer, space);
        };
        let cursor = || alice.inner.bundled.lock()[&(peer, space)].clone();
        append();
        let first = cursor().wire_id;
        alice.inner.handed_off(peer, first);
        append();
        let second = cursor().wire_id;
        assert_ne!(second, first);
        append();
        assert_eq!(cursor().wire_id, second);
        alice.inner.handed_off(peer, second);
        assert_eq!(cursor().pages, 3);
        let last = cursor().wire_id;
        assert_ne!(last, second);
        // Reread the same backlog without a recipient proof. Retained
        // ciphertexts must not take more room on each pass.
        for _ in 0..2 {
            alice.inner.bundled.lock().get_mut(&(peer, space)).unwrap().retry_at = Instant::now();
            alice.inner.offer_bundle(peer, space);
            assert_eq!(cursor().wire_id, first);
            alice.inner.handed_off(peer, first);
            alice.inner.handed_off(peer, second);
            assert_eq!(cursor().wire_id, last);
            assert_eq!(alice.mesh().unwrap().dtn_stats().originated, 3);
        }
        alice.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn only_a_matching_handoff_advances_the_bounded_backlog() {
        let bob = DeviceKeys::generate();
        let mut opts = NodeOptions::new(NetMode::Local, "alice");
        opts.mesh = Some(MeshOptions::default());
        let alice = Node::spawn(Arc::new(DeviceKeys::generate()), opts).await.unwrap();
        let (space, _) = alice.create_space().unwrap();
        alice
            .with_space(&space, |r| {
                r.add_member(bob.public(), Role::Writer).unwrap();
                // One envelope per page by size, independently of the receipt limit.
                for i in 0..=BUNDLE_PAGES {
                    r.append(mycel_sync::StreamId::new_feed(), vec![i as u8; 110 * 1024]).unwrap();
                }
            })
            .unwrap();
        let peer = bob.sign_pk();
        let cursor = || alice.inner.bundled.lock()[&(peer, space)].clone();
        let count = || alice.mesh().unwrap().dtn_stats().originated;
        alice.inner.offer_bundle(peer, space);
        let first = cursor();
        alice.inner.handed_off(alice.inner.keys.sign_pk(), first.wire_id);
        alice.inner.handed_off(peer, Hash32([0; 32]));
        assert_eq!(count(), 1);
        for page in 1..BUNDLE_PAGES {
            let current = cursor();
            alice.inner.handed_off(peer, current.wire_id);
            alice.inner.handed_off(peer, current.wire_id);
            alice.inner.offer_bundle(peer, space);
            assert_eq!(count(), (page + 1) as u64);
            assert_eq!(Some(cursor().start), current.next);
        }
        let last = cursor();
        assert!(last.next.is_some());
        alice.inner.handed_off(peer, last.wire_id);
        assert_eq!(count(), BUNDLE_PAGES as u64);
        alice.inner.bundled.lock().get_mut(&(peer, space)).unwrap().retry_at = Instant::now();
        alice.inner.offer_bundle(peer, space);
        assert_eq!(Some(cursor().start), last.next);
        assert_eq!(cursor().next, None);
        alice.inner.handed_off(peer, cursor().wire_id);
        assert_eq!(count(), (BUNDLE_PAGES + 1) as u64);
        alice.shutdown().await.unwrap();
    }

    /// Without a handoff, a failing sync cannot rush through pages
    /// however often it asks (twice per attempt).
    #[tokio::test]
    async fn offer_bundle_rate_limits_pages_of_a_large_history() {
        let bob_keys = DeviceKeys::generate();
        let mut opts = NodeOptions::new(NetMode::Local, "alice");
        opts.mesh = Some(MeshOptions::default());
        let alice = Node::spawn(Arc::new(DeviceKeys::generate()), opts).await.unwrap();
        let (space, _) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(bob_keys.public(), Role::Writer)).unwrap().unwrap();
        for i in 0..receipts::MAX_IDS + 20 {
            alice
                .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), format!("m{i}").into_bytes()))
                .unwrap()
                .unwrap();
        }
        let key = (bob_keys.sign_pk(), space);
        let originated = || alice.mesh().unwrap().dtn_stats().originated;
        let cursor = || alice.inner.bundled.lock().get(&key).cloned().unwrap();

        for _ in 0..4 {
            alice.inner.offer_bundle(bob_keys.sign_pk(), space);
        }
        assert_eq!(originated(), 1, "one page while its retry window runs");
        let first = cursor();
        assert!(first.next.is_some(), "the history needs more than one page");

        alice.inner.bundled.lock().get_mut(&key).unwrap().retry_at = Instant::now();
        for _ in 0..4 {
            alice.inner.offer_bundle(bob_keys.sign_pk(), space);
        }
        assert_eq!(originated(), 2, "then the next page, once");
        assert_eq!(Some(cursor().start), first.next);
        assert_ne!(cursor().id, first.id);

        alice.shutdown().await.unwrap();
    }

    /// A carried bundle that can never apply is acknowledged (so its carriers
    /// stop offering it); one that failed on our own storage is not.
    #[tokio::test]
    async fn deliver_bundle_acknowledges_permanent_refusals_but_not_storage_failures() {
        struct FailingStore;
        impl Store for FailingStore {
            fn put_op(&self, _space: &SpaceId, _op: &SignedOp) {}
            fn put_envelope(&self, _space: &SpaceId, _env: &mycel_sync::Envelope) {}
            fn put_secrets(
                &self,
                _space: &SpaceId,
                _sealed: Vec<u8>,
                _durable: bool,
            ) -> std::result::Result<(), String> {
                Ok(())
            }
            fn flush(&self) -> std::result::Result<(), String> {
                Err("disk full".into())
            }
        }

        let alice_keys = Arc::new(DeviceKeys::generate());
        let bob_keys = Arc::new(DeviceKeys::generate());
        let mallory_keys = Arc::new(DeviceKeys::generate());
        let alice = Node::spawn(alice_keys.clone(), NodeOptions::new(NetMode::Local, "alice")).await.unwrap();
        let bob = Node::spawn(bob_keys.clone(), NodeOptions::new(NetMode::Local, "bob")).await.unwrap();
        let mut opts = NodeOptions::new(NetMode::Local, "carol");
        opts.store = Some(Arc::new(FailingStore));
        let carol_keys = Arc::new(DeviceKeys::generate());
        let carol = Node::spawn(carol_keys.clone(), opts).await.unwrap();

        let (space, _) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(bob_keys.public(), Role::Writer)).unwrap().unwrap();
        alice.with_space(&space, |r| r.add_member(carol_keys.public(), Role::Writer)).unwrap().unwrap();
        let env = alice
            .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"hi".to_vec()))
            .unwrap()
            .unwrap()
            .1;
        let ops = alice.with_space(&space, |r| r.all_ops()).unwrap();
        let data = |to: &DeviceKeys| {
            let inner = sealed_bundle::Inner::Data {
                space,
                ops: ops.clone(),
                envelopes: vec![env.clone()],
                want_return: false,
            };
            sealed_bundle::seal(alice_keys.sign_pk(), &to.public(), &inner).unwrap()
        };

        // permanent: not a bundle at all, sealed by someone else, a sender who
        // isn't a member of the space (the invitation is declined)
        assert!(bob.inner.deliver_bundle(alice_keys.sign_pk(), b"garbage"));
        assert!(bob.inner.deliver_bundle(mallory_keys.sign_pk(), &data(&bob_keys)));
        let (theirs, genesis) = Replica::create(mallory_keys.clone(), None).unwrap();
        let other = genesis.id();
        let from_mallory = sealed_bundle::seal(
            mallory_keys.sign_pk(),
            &bob_keys.public(),
            &sealed_bundle::Inner::Data { space: other, ops: theirs.all_ops(), envelopes: vec![], want_return: false },
        )
        .unwrap();
        assert!(bob.inner.on_bundle(mallory_keys.sign_pk(), &from_mallory).is_err());
        assert!(bob.inner.deliver_bundle(mallory_keys.sign_pk(), &from_mallory));
        assert!(!bob.inner.spaces.lock().contains_key(&other));
        // applied
        assert!(bob.inner.deliver_bundle(alice_keys.sign_pk(), &data(&bob_keys)));
        // temporary: carol could not commit what she took
        let err = carol.inner.on_bundle(alice_keys.sign_pk(), &data(&carol_keys)).unwrap_err();
        assert!(err.downcast_ref::<Retry>().is_some(), "{err:#}");
        assert!(!carol.inner.deliver_bundle(alice_keys.sign_pk(), &data(&carol_keys)));

        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
        carol.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn dtn3_delivery_emits_preimage_without_recipient_signature() {
        let alice_keys = Arc::new(DeviceKeys::generate());
        let bob_keys = Arc::new(DeviceKeys::generate());
        let alice = Node::spawn(alice_keys.clone(), NodeOptions::new(NetMode::Local, "alice")).await.unwrap();
        let mut bob_opts = NodeOptions::new(NetMode::Local, "bob");
        bob_opts.mesh = Some(MeshOptions::default());
        let bob = Node::spawn(bob_keys.clone(), bob_opts).await.unwrap();

        let (space, _) = alice.create_space().unwrap();
        alice.with_space(&space, |r| r.add_member(bob_keys.public(), Role::Writer)).unwrap().unwrap();
        let env = alice
            .with_space(&space, |r| r.append(mycel_sync::StreamId::new_feed(), b"preimage check".to_vec()))
            .unwrap()
            .unwrap()
            .1;
        let ops = alice.with_space(&space, |r| r.all_ops()).unwrap();

        let payload = sealed_bundle::seal(
            alice_keys.sign_pk(),
            &bob_keys.public(),
            &sealed_bundle::Inner::Data { space, ops, envelopes: vec![env], want_return: false },
        )
        .unwrap();
        let commit = sealed_bundle::receipt_commitment(&payload).expect("DTN/3 commitment");

        let ack = bob.inner.deliver_bundle_ack(alice_keys.sign_pk(), &payload);
        let secret = match ack {
            mesh::BundleAck::Preimage(secret) => secret,
            _ => panic!("expected DTN/3 Preimage ack"),
        };
        assert_eq!(sealed_bundle::receipt_commit(&secret), commit);

        // When Mesh accepts DTN/3 locally, summaries carry only the preimage and no signed receipt.
        let mut carrier = mesh::dtn::Carrier::new(bob_keys.sign_pk(), Default::default());
        carrier.add_preimage(None, commit, secret);
        let summary = carrier.summary(0);
        assert!(summary.receipts.is_empty());
        assert_eq!(summary.preimages, vec![secret]);

        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
    }
}
