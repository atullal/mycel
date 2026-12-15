//! The router on a virtual clock: a tiny deterministic network simulator
//! (per-hop delay, an "internet" any two internet devices can dial, a
//! record directory), functional tests, and convergence measurements.
//! Run with `--nocapture` to see the numbers.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::*;

pub(crate) fn key(i: u32) -> SignPk {
    let mut k = [0u8; 32];
    k[..4].copy_from_slice(&i.to_be_bytes());
    k[31] = 0xa5;
    SignPk(k)
}

const WALL: u64 = 1_700_000_000_000;

#[derive(Clone, Debug)]
enum Msg {
    Ann(Announce),
    Req(SeqReq),
    Frame(Frame),
}

/// A message in flight: (due, order, from, to, message id).
type Due = (Time, u64, usize, usize, u64);

/// Routers joined by links with a fixed one-way delay. Signatures are
/// always valid (they're tested in `wire.rs`).
pub(crate) struct Net {
    pub nodes: Vec<Router>,
    index: BTreeMap<SignPk, usize>,
    links: BTreeSet<(usize, usize)>,
    /// Devices behind a router that lets nothing in: they dial out over
    /// the internet, but nobody can dial them.
    pub nat: BTreeSet<usize>,
    pub now: Time,
    delay: Time,
    queue: BinaryHeap<Reverse<Due>>,
    msgs: BTreeMap<u64, Msg>,
    next_msg: u64,
    pub delivered: Vec<(usize, SignPk, Bytes)>,
    pub records: Vec<(usize, Vec<(SignPk, u32)>)>,
    /// Frames seen per node, to catch a frame visiting a node twice.
    seen: BTreeSet<(usize, SignPk, u32)>,
    pub frame_loops: u64,
    pub sent: Vec<u64>,
}

impl Net {
    pub fn new(n: usize, cfg: impl Fn(usize) -> Config) -> Net {
        let nodes: Vec<Router> = (0..n).map(|i| Router::new(key(i as u32 + 1), cfg(i))).collect();
        let index = nodes.iter().enumerate().map(|(i, r)| (r.me(), i)).collect();
        Net {
            nodes,
            index,
            links: BTreeSet::new(),
            nat: BTreeSet::new(),
            now: 0,
            delay: 5,
            queue: BinaryHeap::new(),
            msgs: BTreeMap::new(),
            next_msg: 0,
            delivered: vec![],
            records: vec![],
            seen: BTreeSet::new(),
            frame_loops: 0,
            sent: vec![0; n],
        }
    }

    pub fn fast(n: usize) -> Net {
        Net::new(n, |i| Config { announce_every: 500, seed: i as u64 + 1, ..Config::default() })
    }

    pub fn k(&self, i: usize) -> SignPk {
        self.nodes[i].me()
    }

    pub fn link(&mut self, a: usize, b: usize) {
        self.links.insert((a.min(b), a.max(b)));
        let (ka, kb, now) = (self.k(a), self.k(b), self.now);
        self.nodes[a].set_direct(kb, true, now);
        self.nodes[b].set_direct(ka, true, now);
        self.nodes[a].hop_up(kb, now);
        self.nodes[b].hop_up(ka, now);
    }

    pub fn cut(&mut self, a: usize, b: usize) {
        self.links.remove(&(a.min(b), a.max(b)));
        let (ka, kb, now) = (self.k(a), self.k(b), self.now);
        self.nodes[a].hop_down(kb, now);
        self.nodes[b].hop_down(ka, now);
        self.nodes[a].set_direct(kb, false, now);
        self.nodes[b].set_direct(ka, false, now);
    }

    fn post(&mut self, from: usize, to: usize, m: Msg) {
        let id = self.next_msg;
        self.next_msg += 1;
        self.msgs.insert(id, m);
        self.queue.push(Reverse((self.now + self.delay, id, from, to, id)));
    }

    fn connected(&self, a: usize, b: usize) -> bool {
        self.links.contains(&(a.min(b), a.max(b))) || (self.nodes[a].internet() && self.nodes[b].internet())
    }

    /// Carry out node `i`'s effects.
    fn effects(&mut self, i: usize) {
        let mut outs = Vec::new();
        self.nodes[i].drain(&mut outs);
        let (me, now) = (self.k(i), self.now);
        for o in outs {
            match o {
                Out::Announce { to, ann } => {
                    self.sent[i] += 1;
                    if let Some(&j) = self.index.get(&to) {
                        self.post(i, j, Msg::Ann(ann));
                    }
                }
                Out::SeqReq { to, req } => {
                    self.sent[i] += 1;
                    if let Some(&j) = self.index.get(&to) {
                        self.post(i, j, Msg::Req(req));
                    }
                }
                Out::Frame { to, frame, .. } => {
                    if let Some(&j) = self.index.get(&to) {
                        self.post(i, j, Msg::Frame(frame));
                    }
                }
                Out::Deliver { src, payload, .. } => self.delivered.push((i, src, payload)),
                Out::Control { .. } => {}
                Out::Dial(peer) => match self.index.get(&peer).copied() {
                    Some(j) if self.nodes[j].internet() && self.nodes[i].internet() && !self.nat.contains(&j) => {
                        self.nodes[i].hop_up(peer, now);
                        self.nodes[j].hop_up(me, now);
                        self.effects(j);
                    }
                    _ => self.nodes[i].dial_failed(peer, now),
                },
                Out::Hangup(peer) => {
                    if let Some(&j) = self.index.get(&peer) {
                        self.nodes[i].hop_down(peer, now);
                        self.nodes[j].hop_down(me, now);
                    }
                }
                Out::Resolve(peer) => {
                    let gws =
                        self.records.iter().rev().find(|(n, _)| self.nodes[*n].me() == peer).map(|(_, g)| g.clone());
                    self.nodes[i].on_resolved(peer, gws, now);
                    self.effects(i);
                }
                Out::PublishReach { gateways } => self.records.push((i, gateways)),
                Out::RouteUp { .. } | Out::RouteDown { .. } => {}
            }
        }
    }

    /// Deliver every message due by `now`.
    fn pump(&mut self) {
        while let Some(Reverse((at, _, from, to, id))) = self.queue.peek().copied() {
            if at > self.now {
                break;
            }
            self.queue.pop();
            let m = self.msgs.remove(&id).expect("message");
            if !self.connected(from, to) {
                continue; // the link went away in flight
            }
            let (f, now) = (self.k(from), self.now);
            match m {
                Msg::Ann(a) => self.nodes[to].on_announce(f, a, now, WALL + now, |_| true),
                Msg::Req(r) => self.nodes[to].on_seqreq(f, r, now),
                Msg::Frame(fr) => {
                    if !self.seen.insert((to, fr.src, fr.id)) {
                        self.frame_loops += 1;
                    }
                    self.nodes[to].on_frame(f, fr, now)
                }
            }
            self.effects(to);
        }
    }

    pub fn step(&mut self) {
        self.now += 5;
        self.pump();
        if self.now.is_multiple_of(10) {
            for i in 0..self.nodes.len() {
                let now = self.now;
                let r = &mut self.nodes[i];
                if r.announce_due(now) {
                    let o = r.next_announce(WALL + now);
                    let a = Announce {
                        hops: 0,
                        cost: 0,
                        origin: r.me(),
                        seq: o.seq,
                        flags: o.flags,
                        scope: o.scope,
                        uplink: o.uplink,
                        name: Arc::from(""),
                        sig: Sig([0; 64]),
                    };
                    r.originate(a, now);
                }
                r.tick(now);
                self.effects(i);
            }
        }
    }

    pub fn run(&mut self, ms: Time) {
        let end = self.now + ms;
        while self.now < end {
            self.step();
        }
    }

    /// Run until `f` holds (checked every step); the time it took.
    pub fn until(&mut self, limit: Time, mut f: impl FnMut(&Net) -> bool) -> Option<Time> {
        let start = self.now;
        while self.now < start + limit {
            if f(self) {
                return Some(self.now - start);
            }
            self.step();
        }
        f(self).then(|| self.now - start)
    }

    pub fn send(&mut self, from: usize, to: usize, via: usize, data: &'static [u8]) {
        let (dst, wp, now) = (self.k(to), self.k(via), self.now);
        self.nodes[from].send(dst, wp, Bytes::from_static(data), false, now);
        self.effects(from);
        self.run(200);
    }

    /// Follow best next hops from every node toward `dst`: any cycle is a
    /// routing loop.
    pub fn loops_toward(&self, dst: usize) -> usize {
        let d = self.k(dst);
        let mut loops = 0;
        for start in 0..self.nodes.len() {
            let mut at = start;
            let mut visited = BTreeSet::new();
            while at != dst {
                if !visited.insert(at) {
                    loops += 1;
                    break;
                }
                match self.nodes[at].next_hop_local(&d, self.now) {
                    Some(n) => at = self.index[&n],
                    None => break,
                }
            }
        }
        loops
    }

    pub fn has_route(&self, from: usize, to: usize) -> bool {
        self.nodes[from].next_hop_local(&self.k(to), self.now).is_some()
    }

    /// Following next hops from `from` reaches `to`.
    pub fn routed(&self, from: usize, to: usize) -> bool {
        let mut at = from;
        for _ in 0..16 {
            match self.nodes[at].next_hop_local(&self.k(to), self.now) {
                Some(n) if self.index[&n] == to => return true,
                Some(n) => at = self.index[&n],
                None => return false,
            }
        }
        false
    }

    /// Radio hops between two devices (breadth-first over the links).
    pub fn hops(&self, from: usize, to: usize) -> Option<usize> {
        let mut dist = vec![usize::MAX; self.nodes.len()];
        let mut q = std::collections::VecDeque::from([from]);
        dist[from] = 0;
        while let Some(u) = q.pop_front() {
            for &(a, b) in &self.links {
                let v = if a == u {
                    b
                } else if b == u {
                    a
                } else {
                    continue;
                };
                if dist[v] == usize::MAX {
                    dist[v] = dist[u] + 1;
                    q.push_back(v);
                }
            }
        }
        (dist[to] != usize::MAX).then_some(dist[to])
    }
}

/// A random geometric graph: `n` devices in a square, linked within `range`.
fn geometric(n: usize, side: f64, range: f64, seed: u64) -> Vec<(usize, usize)> {
    let mut x = seed | 1;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % 1_000_000) as f64 / 1_000_000.0
    };
    let pos: Vec<(f64, f64)> = (0..n).map(|_| (rnd() * side, rnd() * side)).collect();
    let mut edges = vec![];
    for a in 0..n {
        for b in a + 1..n {
            let (dx, dy) = (pos[a].0 - pos[b].0, pos[a].1 - pos[b].1);
            if (dx * dx + dy * dy).sqrt() <= range {
                edges.push((a, b));
            }
        }
    }
    // keep it connected: chain the components in index order
    let mut comp: Vec<usize> = (0..n).collect();
    fn find(c: &mut Vec<usize>, i: usize) -> usize {
        if c[i] != i {
            let r = find(c, c[i]);
            c[i] = r;
        }
        c[i]
    }
    for (a, b) in &edges {
        let (ra, rb) = (find(&mut comp, *a), find(&mut comp, *b));
        comp[ra] = rb;
    }
    for i in 1..n {
        let (ra, rb) = (find(&mut comp, i - 1), find(&mut comp, i));
        if ra != rb {
            edges.push((i - 1, i));
            comp[ra] = rb;
        }
    }
    edges
}

// ───────────────────────────── behaviour ─────────────────────────────

#[test]
fn a_line_routes_hop_by_hop() {
    let mut net = Net::fast(4);
    for i in 0..3 {
        net.link(i, i + 1);
    }
    net.run(3_000);
    assert_eq!(net.nodes[0].next_hop_local(&net.k(3), net.now), Some(net.k(1)));
    assert_eq!(net.nodes[0].route_hops(&net.k(3), &net.k(1)), Some(3));
    net.send(0, 3, 1, b"hello");
    assert_eq!(net.delivered, vec![(3, net.k(0), Bytes::from_static(b"hello"))]);
    assert_eq!(net.nodes[1].stats().frames_relayed, 1);
    assert_eq!(net.nodes[2].stats().frames_relayed, 1);
}

#[test]
fn forged_stale_and_flooding_announcements_are_rejected() {
    // relayed by a neighbour: one hop, as an honest relay sends it
    let ann = |origin, seq| Announce {
        hops: 1,
        cost: 100,
        origin,
        seq,
        flags: 0,
        scope: 8,
        uplink: 0,
        name: Arc::from(""),
        sig: Sig([0; 64]),
    };
    let mut r = Router::new(key(1), Config::default());
    let n = key(2);
    r.set_direct(n, true, 0);
    r.hop_up(n, 0);
    let victim = key(9);
    r.on_announce(n, ann(victim, WALL), 0, WALL, |_| false);
    assert_eq!(r.stats().announcements_forged, 1);
    assert!(r.origins.is_empty());
    r.on_announce(n, ann(victim, WALL - 3_600_000), 0, WALL, |_| true);
    assert_eq!(r.stats().announcements_stale, 1);
    r.on_announce(n, ann(victim, WALL), 0, WALL, |_| true);
    assert!(r.origins.contains_key(&victim));
    for i in 0..1000 {
        r.on_announce(n, ann(victim, WALL + i), 0, WALL, |_| true);
    }
    assert!(r.stats().announcements_limited >= 1000 - OGM_RATE as u64 * 4, "{:?}", r.stats());
    // and nothing at all is learnt over an internet hop
    let far = key(3);
    r.hop_up(far, 0);
    r.on_announce(far, ann(key(10), WALL), 10_000, WALL, |_| true);
    assert!(!r.origins.contains_key(&key(10)));
}

#[test]
fn fragments_reassemble_at_the_destination() {
    let mut r = Router::new(key(1), Config::default());
    let src = key(2);
    let packet: Vec<u8> = (0..1200u32).map(|i| i as u8).collect();
    for (off, chunk) in [(600usize, &packet[600..]), (0, &packet[..600])] {
        let f = Frame {
            ttl: 8,
            reached: true,
            control: false,
            dst: key(1),
            src,
            waypoint: src,
            id: 7,
            offset: off as u16,
            total: 1200,
            payload: Bytes::copy_from_slice(chunk),
        };
        r.route(f, Some(src), 0);
    }
    let mut outs = Vec::new();
    r.drain(&mut outs);
    assert!(matches!(&outs[..], [Out::Deliver { payload, .. }] if payload[..] == packet[..]));
}

/// A Bluetooth-only device with a gateway two hops away publishes a record
/// naming it; an internet device reads the record and reaches it through
/// that gateway; replies take the default route back out.
#[test]
fn records_gateways_and_the_default_route() {
    // 0 —(ble)— 1 —(ble)— 2 [internet]          3 [internet]
    let mut net = Net::fast(4);
    net.link(0, 1);
    net.link(1, 2);
    net.nodes[2].set_internet(true);
    net.nodes[3].set_internet(true);
    net.run(3_000);
    let (m, g, r) = (net.k(0), net.k(2), net.k(3));
    assert!(net.nodes[0].is_gateway(&g));
    let (who, gws) = net.records.last().cloned().expect("a record");
    assert_eq!((who, gws.iter().map(|(k, _)| *k).collect::<Vec<_>>()), (0, vec![g]));
    assert!(gws[0].1 > 0, "with its mesh cost");
    assert_eq!(net.nodes[0].my_gateways(), &[g]);
    net.send(3, 0, 2, b"to M");
    assert_eq!(net.delivered.last().map(|(i, s, _)| (*i, *s)), Some((0, r)));
    assert_eq!(net.nodes[2].stats().gateway_in, 1);
    net.send(0, 3, 2, b"to R");
    assert_eq!(net.delivered.last().map(|(i, s, _)| (*i, *s)), Some((3, m)));
    assert_eq!(net.nodes[2].stats().gateway_out, 1);
    // to someone M has no route to, through a non-gateway waypoint: the
    // default route still finds the gateway, which dials out
    net.send(0, 3, 1, b"default route");
    assert_eq!(net.delivered.last().map(|(i, _, p)| (*i, p.clone())), Some((3, Bytes::from_static(b"default route"))));
}

/// Two meshes, each with its gateway, each with a Bluetooth-only device
/// three hops behind it: the US device reaches the EU device live,
/// end to end, through both gateways and the internet.
#[test]
fn us_to_eu_through_two_gateways() {
    // US: 0 — 1 — 2 — 3 [gw]      EU: 4 [gw] — 5 — 6 — 7
    let mut net = Net::fast(8);
    for (a, b) in [(0, 1), (1, 2), (2, 3), (4, 5), (5, 6), (6, 7)] {
        net.link(a, b);
    }
    net.nodes[3].set_internet(true);
    net.nodes[4].set_internet(true);
    let t = net.until(10_000, |n| n.records.iter().any(|(i, _)| *i == 0) && n.records.iter().any(|(i, _)| *i == 7));
    eprintln!("both records published after {t:?} ms");
    assert!(t.is_some());
    // the US device's packet: waypoint = its gateway
    let start = net.now;
    net.send(0, 7, 3, b"hello from the US");
    let got = net.delivered.iter().find(|(i, _, p)| *i == 7 && &p[..] == b"hello from the US");
    assert!(got.is_some(), "{:?}", net.nodes[3].stats());
    // the reply, via the US gateway as waypoint, out through the EU gateway
    net.send(7, 0, 3, b"hello from the EU");
    assert!(net.delivered.iter().any(|(i, _, p)| *i == 0 && &p[..] == b"hello from the EU"));
    eprintln!("round trip done within {} ms of virtual time", net.now - start);
    assert_eq!(net.nodes[3].stats().gateway_out, 1);
    assert_eq!(net.nodes[4].stats().gateway_in, 1);
    assert_eq!(net.nodes[4].stats().gateway_out, 1);
    assert_eq!(net.nodes[3].stats().gateway_in, 1);
}

/// The gateway with the lowest *total* cost wins: one 4 hops away with a
/// fast uplink beats the neighbour on a slow one.
#[test]
fn gateway_choice_by_total_cost() {
    // 0 — 1 [gw, slow uplink]       0 — 2 — 3 — 4 — 5 [gw, fast uplink]
    let mut net = Net::fast(6);
    for (a, b) in [(0, 1), (0, 2), (2, 3), (3, 4), (4, 5)] {
        net.link(a, b);
    }
    for (g, up) in [(1, 20_000), (5, 50)] {
        net.nodes[g].set_internet(true);
        net.nodes[g].set_uplink(up);
    }
    net.run(4_000);
    let gws = net.nodes[0].gateways_with_cost(net.now);
    assert_eq!(gws.first().map(|(g, _)| *g), Some(net.k(5)), "{gws:?}");
    // and the default route follows it
    let r = key(9_999);
    let (k2, now) = (net.k(2), net.now);
    net.nodes[0].send(r, k2, Bytes::from_static(b"x"), false, now);
    let mut outs = vec![];
    net.nodes[0].drain(&mut outs);
    assert!(outs.iter().any(|o| matches!(o, Out::Frame { to, .. } if *to == k2)));
    // a slow gateway that gets faster wins it back
    net.nodes[1].set_uplink(10);
    net.run(4_000);
    assert_eq!(net.nodes[0].gateways(net.now).first(), Some(&net.k(1)));
}

/// Gateways don't relay internet → internet.
#[test]
fn no_open_proxy() {
    let mut net = Net::fast(3);
    for i in 0..3 {
        net.nodes[i].set_internet(true);
    }
    net.run(1_000);
    net.send(0, 2, 1, b"proxy?");
    assert!(net.delivered.is_empty());
    assert!(net.nodes[1].stats().dropped_no_route >= 1);
}

/// ... not even between two hops that happen to be up: only for a device
/// that asked to be relayed for.
#[test]
fn no_relaying_between_live_hops_without_a_client() {
    let mut net = Net::fast(3);
    for i in 0..3 {
        net.nodes[i].set_internet(true);
    }
    let (a, b, c) = (net.k(0), net.k(1), net.k(2));
    let now = net.now;
    // hops 0–1 and 2–1 are up: each talked to 1 a moment ago
    for (x, kx) in [(0, a), (2, c)] {
        net.nodes[x].hop_up(b, now);
        net.nodes[1].hop_up(kx, now);
    }
    net.send(0, 2, 1, b"proxy?");
    assert!(net.delivered.is_empty());
    // a relay doesn't either: neither of them is its client
    net.nodes[1].set_relaying(true);
    net.send(0, 2, 1, b"proxy?");
    assert!(net.delivered.is_empty());
    assert_eq!(net.nodes[1].stats().relayed_internet, 0);
    // for a client it does
    let now = net.now;
    assert!(net.nodes[1].relay_join(c, false, now));
    net.send(0, 2, 1, b"for a client");
    assert_eq!(net.delivered.len(), 1);
    assert_eq!(net.nodes[1].stats().relayed_internet, 1);
}

/// A device the internet can't dial in to names a relay in its record and
/// keeps a hop up to it. Someone else behind a router reaches it through
/// that relay, and the answer comes back the same way.
#[test]
fn a_relay_carries_between_two_devices_behind_routers() {
    // 0 [behind a router]    1 [relay: the internet reaches it]    2 [behind a router]
    let mut net = Net::fast(3);
    for i in 0..3 {
        net.nodes[i].set_internet(true);
    }
    net.nat.extend([0, 2]);
    net.nodes[1].set_relaying(true);
    let (d, r, s) = (net.k(0), net.k(1), net.k(2));
    // nobody reaches 0 without a relay
    net.send(2, 0, 0, b"direct?");
    assert!(net.delivered.is_empty());
    // 0 dials its relay and keeps the hop, asks it (the driver's control
    // message) and names it in its record
    let now = net.now;
    net.nodes[0].set_relays(vec![r], now);
    net.run(100);
    let rec = net.nodes[0].relays_up();
    assert_eq!(rec.iter().map(|(k, _)| *k).collect::<Vec<_>>(), vec![r]);
    let now = net.now;
    assert!(net.nodes[1].relay_join(d, false, now));
    net.records.push((0, rec));
    net.send(2, 0, 1, b"in through the relay");
    assert_eq!(net.delivered.last().map(|(i, src, _)| (*i, *src)), Some((0, s)));
    assert_eq!(net.nodes[1].stats().relayed_internet, 1);
    net.send(0, 2, 1, b"and back");
    assert_eq!(net.delivered.last().map(|(i, src, _)| (*i, *src)), Some((2, d)));
    assert_eq!(net.nodes[1].stats().relayed_internet, 2);
    // the sender needn't know the relay: the record names it (once the
    // "no record" it was told at first has lapsed)
    net.run(NO_RECORD_TTL);
    net.send(2, 0, 0, b"by the record");
    assert_eq!(net.delivered.last().map(|(i, _, p)| (*i, p.clone())), Some((0, Bytes::from_static(b"by the record"))));
}

/// On mobile data a device carries nobody else's traffic over its uplink:
/// it stops announcing itself as a gateway and takes no relay clients.
#[test]
fn a_metered_device_is_no_gateway_and_no_relay() {
    // 0 —(ble)— 1 [internet, metered]        2 [internet]
    let mut net = Net::fast(3);
    net.link(0, 1);
    net.nodes[1].set_internet(true);
    net.nodes[2].set_internet(true);
    net.run(3_000);
    let g = net.k(1);
    assert!(net.nodes[0].is_gateway(&g));
    net.nodes[1].set_metered(true);
    net.run(3_000);
    assert!(!net.nodes[0].is_gateway(&g), "the gateway flag is gone from its announcements");
    // and it won't carry what still arrives for the internet
    net.send(0, 2, 1, b"over your data plan?");
    assert!(net.delivered.is_empty());
    assert_eq!(net.nodes[1].stats().gateway_out, 0);
    // nor relay between internet hops
    net.nodes[1].set_relaying(true);
    assert!(!net.nodes[1].relaying());
    // its own traffic still goes out
    net.send(1, 2, 2, b"mine");
    assert_eq!(net.delivered.len(), 1);
    // unmetered again: a gateway again
    net.nodes[1].set_metered(false);
    net.run(3_000);
    assert!(net.nodes[0].is_gateway(&g));
}

#[test]
fn relay_clients_are_bounded_and_lapse() {
    let mut r = Router::new(key(1), Config { max_relay_clients: 2, ..Config::default() });
    r.set_internet(true);
    for i in 10..13 {
        r.hop_up(key(i), 0);
    }
    assert!(!r.relay_join(key(10), false, 0), "not a relay yet");
    r.set_relaying(true);
    assert!(r.relay_join(key(10), false, 0) && r.relay_join(key(11), false, 0));
    assert!(!r.relay_join(key(12), false, 0), "full");
    assert_eq!(r.stats().relay_refused, 1);
    assert!(r.relay_join(key(10), false, 1_000), "a client asking again isn't refused");
    assert!(!r.relay_join(key(99), false, 0), "no hop to it");
    // someone in radio range needs no relay
    r.set_direct(key(20), true, 0);
    r.hop_up(key(20), 0);
    assert!(!r.relay_join(key(20), false, 0));
    // a client whose hop drops is forgotten, and so is one that stops asking
    r.hop_down(key(10), 2_000);
    assert_eq!(r.relay_clients(), 1);
    r.tick(RELAY_CLIENT_TTL + 1);
    assert_eq!(r.relay_clients(), 0);
    // full of strangers: another stranger is refused, a device we know
    // takes the place of the one that asked longest ago
    let t = RELAY_CLIENT_TTL + 2;
    for i in 30..33 {
        r.hop_up(key(i), t);
    }
    assert!(r.relay_join(key(30), false, t) && r.relay_join(key(31), false, t + 1));
    assert!(!r.relay_join(key(32), false, t + 2));
    assert!(r.relay_join(key(32), true, t + 2));
    assert_eq!(r.relay_clients(), 2);
    assert!(!r.relay_join(key(30), false, t + 3), "the stranger that made room is out");
    // ... and nobody we know is put out for anyone
    r.hop_up(key(33), t);
    assert!(r.relay_join(key(31), true, t + 3));
    assert!(!r.relay_join(key(33), true, t + 4));
    r.hop_down(key(31), t + 5);
    r.hop_down(key(32), t + 5);
    // and all of them when we stop relaying
    assert!(r.relay_join(key(12), false, RELAY_CLIENT_TTL + 2));
    r.set_relaying(false);
    assert_eq!(r.relay_clients(), 0);
    assert!(!r.relay_join(key(12), false, RELAY_CLIENT_TTL + 3));
}

/// A hop to a relay is dialed again when it drops and isn't hung up for
/// being idle: it is how traffic for the client gets in.
#[test]
fn relay_hops_are_redialed_and_never_idle_out() {
    let mut net = Net::fast(2);
    net.nodes[0].set_internet(true);
    net.nodes[1].set_internet(true);
    net.nat.insert(0);
    net.nodes[1].set_relaying(true);
    let (d, r) = (net.k(0), net.k(1));
    let now = net.now;
    net.nodes[0].set_relays(vec![r], now);
    net.run(100);
    // unused for four times the idle timeout; the client asks again as
    // the driver does
    for _ in 0..4 * INTERNET_IDLE / RELAY_REFRESH {
        let now = net.now;
        assert!(net.nodes[1].relay_join(d, false, now));
        net.run(RELAY_REFRESH);
    }
    assert_eq!(net.nodes[0].relays_up().len(), 1);
    assert_eq!(net.nodes[1].relay_clients(), 1);
    // the hop drops (the relay restarted): dialed again
    let now = net.now;
    net.nodes[0].hop_down(r, now);
    net.nodes[1].hop_down(d, now);
    assert!(net.nodes[0].relays_up().is_empty());
    net.run(100);
    assert_eq!(net.nodes[0].relays_up().len(), 1);
    // no longer our relay: its hop idles out like any other
    let now = net.now;
    net.nodes[0].set_relays(vec![], now);
    net.run(INTERNET_IDLE + 1_000);
    assert!(!net.nodes[0].is_neighbour(&r));
}

#[test]
fn relaying_between_internet_hops_has_its_own_budget() {
    let mut r = Router::new(key(1), Config { internet_relay_rate: 2_000, ..Config::default() });
    r.set_internet(true);
    r.set_relaying(true);
    r.hop_up(key(10), 0);
    r.hop_up(key(11), 0);
    assert!(r.relay_join(key(11), false, 0));
    for id in 0..3 {
        let f = Frame {
            ttl: 8,
            reached: true,
            control: false,
            dst: key(11),
            src: key(10),
            waypoint: key(1),
            id,
            offset: 0,
            total: 1000,
            payload: Bytes::from(vec![0u8; 1000]),
        };
        r.on_frame(key(10), f, 0);
    }
    let mut outs = Vec::new();
    r.drain(&mut outs);
    assert_eq!(outs.iter().filter(|o| matches!(o, Out::Frame { .. })).count(), 2);
    assert_eq!((r.stats().relayed_internet, r.stats().dropped_budget), (2, 1));
}

#[test]
fn frames_wait_for_a_lookup_and_a_dial_bounded() {
    let mut r = Router::new(key(1), Config::default());
    r.set_internet(true);
    for i in 0..40u8 {
        r.send(key(50), key(50), Bytes::from(vec![i]), false, 0);
    }
    let mut outs = Vec::new();
    r.drain(&mut outs);
    assert_eq!(outs.iter().filter(|o| matches!(o, Out::Resolve(_))).count(), 1, "one lookup");
    assert_eq!(r.stats().dropped_pending, 8, "32 wait");
    r.on_resolved(key(50), None, 10);
    r.drain(&mut outs);
    assert!(outs.iter().any(|o| matches!(o, Out::Dial(k) if *k == key(50))));
    r.hop_up(key(50), 20);
    outs.clear();
    r.drain(&mut outs);
    assert_eq!(outs.iter().filter(|o| matches!(o, Out::Frame { .. })).count(), 32);
    r.tick(20 + INTERNET_IDLE + 1);
    outs.clear();
    r.drain(&mut outs);
    assert!(outs.iter().any(|o| matches!(o, Out::Hangup(k) if *k == key(50))));
}

/// A failed dial isn't retried on every packet: it backs off (doubling),
/// and meanwhile `toward` says the internet doesn't reach the target, so a
/// carrier holding a bundle for it can look for a mesh carrier instead.
#[test]
fn failed_dials_back_off() {
    let mut r = Router::new(key(1), Config::default());
    r.set_internet(true);
    let dials = |r: &mut Router| {
        let mut outs = Vec::new();
        r.drain(&mut outs);
        outs.iter().filter(|o| matches!(o, Out::Dial(k) if *k == key(50))).count()
    };
    r.send(key(50), key(50), Bytes::from_static(b"x"), false, 0);
    r.on_resolved(key(50), None, 10); // no record: dial it directly
    assert_eq!(dials(&mut r), 1);
    r.dial_failed(key(50), 100);
    for t in [200, 500, 1_000, 2_000] {
        r.send(key(50), key(50), Bytes::from_static(b"x"), false, t);
        assert_eq!(r.toward(&key(50), t), Toward::Unreachable);
    }
    assert_eq!(dials(&mut r), 0, "backing off for 2 s");
    assert!(r.stats().dropped_backoff >= 4);
    r.send(key(50), key(50), Bytes::from_static(b"x"), false, 2_200);
    assert_eq!(dials(&mut r), 1, "then once more");
    r.dial_failed(key(50), 2_300);
    r.send(key(50), key(50), Bytes::from_static(b"x"), false, 5_000);
    assert_eq!(dials(&mut r), 0, "now 4 s");
    r.send(key(50), key(50), Bytes::from_static(b"x"), false, 6_400);
    assert_eq!(dials(&mut r), 1);
    // a connection that works clears it
    r.hop_up(key(50), 6_500);
    r.hop_down(key(50), 7_000);
    r.send(key(50), key(50), Bytes::from_static(b"x"), false, 7_100);
    assert_eq!(dials(&mut r), 1);
}

/// A black hole claims every device is right next to it: relayed
/// announcements at no cost (or as the origin itself). No honest relay can
/// send that (each hop adds at least `MIN_HOP_COST`), so the neighbour is
/// distrusted: the routes it gave go, the routes it relays are ignored for
/// a while, and it stays reachable itself. A plausible claim, or a
/// retraction, is never blamed.
#[test]
fn a_neighbour_relaying_impossible_routes_is_not_routed_through() {
    let ann = |origin, seq, hops, cost| Announce {
        hops,
        cost,
        origin,
        seq,
        flags: 0,
        scope: 8,
        uplink: 0,
        name: Arc::from(""),
        sig: Sig([0; 64]),
    };
    let (honest, liar, o, p, q) = (key(2), key(3), key(9), key(10), key(11));
    let mut r = Router::new(key(1), Config::default());
    for n in [honest, liar] {
        r.set_direct(n, true, 0);
        r.hop_up(n, 0);
        r.set_cost(n, 100);
    }
    let ok = |_: &Announce| true;
    r.on_announce(honest, ann(o, WALL, 2, 400), 10, WALL, ok);
    r.on_announce(liar, ann(liar, WALL, 0, 0), 10, WALL, ok);
    r.on_announce(liar, ann(q, WALL, 1, 50), 10, WALL, ok);
    r.tick(20);
    assert_eq!(r.next_hop_local(&o, 20), Some(honest));
    assert_eq!(r.next_hop_local(&q, 20), Some(liar), "plausible: believed");
    // a retraction may carry no hops: never blamed
    r.on_announce(honest, Announce { cost: INFINITY, ..ann(p, WALL, 0, 0) }, 30, WALL, ok);
    assert_eq!(r.stats().neighbours_distrusted, 0);
    // "o is right here": impossible two hops out at no cost
    r.on_announce(liar, ann(o, WALL + 1, 2, 0), 40, WALL, ok);
    assert_eq!(r.stats().neighbours_distrusted, 1);
    r.tick(50);
    assert_eq!(r.next_hop_local(&o, 50), Some(honest));
    assert_eq!(r.next_hop_local(&q, 50), None, "what it gave before goes too");
    // what it relays now is ignored, even if plausible; it stays reachable itself
    r.on_announce(liar, ann(p, WALL + 2, 1, 50), 60, WALL, ok);
    r.on_announce(liar, ann(liar, WALL + 3, 0, 0), 60, WALL, ok);
    r.tick(70);
    assert_eq!(r.next_hop_local(&p, 70), None);
    assert_eq!(r.route_hops(&liar, &liar), Some(1));
    // as the origin, claiming no hops from somewhere else: impossible too
    let mut r2 = Router::new(key(1), Config::default());
    r2.set_direct(liar, true, 0);
    r2.hop_up(liar, 0);
    r2.on_announce(liar, ann(o, WALL, 0, 0), 10, WALL, ok);
    assert_eq!(r2.stats().neighbours_distrusted, 1);
    // after a while it gets another chance
    let later = 40 + DISTRUST + 1;
    r.tick(later);
    r.on_announce(liar, ann(p, WALL + later, 1, 50), later, WALL + later, ok);
    r.tick(later + 10);
    assert_eq!(r.next_hop_local(&p, later + 10), Some(liar));
}

/// A black hole that lies plausibly can't be refuted from announcements,
/// but the destination's acknowledgements don't come back through it: two
/// timeouts in a row with nothing acknowledged through one next hop, and the
/// source takes the next route for that destination. One acknowledgement in
/// between clears the count (a slow or lossy link isn't dropped), and the
/// suspicion runs out.
#[test]
fn unacknowledged_packets_move_a_destination_off_its_next_hop() {
    let ann = |origin, seq, hops, cost| Announce {
        hops,
        cost,
        origin,
        seq,
        flags: 0,
        scope: 8,
        uplink: 0,
        name: Arc::from(""),
        sig: Sig([0; 64]),
    };
    let (liar, honest, d) = (key(2), key(3), key(9));
    let mut r = Router::new(key(1), Config::default());
    for n in [liar, honest] {
        r.set_direct(n, true, 0);
        r.hop_up(n, 0);
        r.set_cost(n, 100);
    }
    let ok = |_: &Announce| true;
    r.on_announce(liar, ann(d, WALL, 1, 21), 10, WALL, ok);
    r.on_announce(honest, ann(d, WALL, 3, 500), 10, WALL, ok);
    r.tick(20);
    let send = |r: &mut Router, t: Time| {
        r.send(d, key(1), Bytes::from_static(b"x"), false, t);
        outcome(r).2
    };
    assert_eq!(send(&mut r, 100), vec![liar], "the cheapest claim wins");
    r.feedback(d, false, 1_100);
    r.feedback(d, true, 1_500); // an ack: the count starts again
    r.feedback(d, false, 2_100);
    assert_eq!(send(&mut r, 2_200), vec![liar], "one timeout at a time is a slow link");
    r.feedback(d, false, 4_200);
    assert_eq!(r.stats().hops_suspected, 1);
    assert_eq!(send(&mut r, 4_300), vec![honest]);
    // the honest route works; nothing more is suspected
    r.feedback(d, true, 4_400);
    r.feedback(d, false, 6_000);
    assert_eq!(send(&mut r, 6_100), vec![honest]);
    // every route suspected: still the best (dropping can't deliver)
    r.feedback(d, false, 9_000);
    assert_eq!(r.stats().hops_suspected, 2);
    assert_eq!(send(&mut r, 9_100), vec![liar]);
    // suspicion runs out
    let later = 9_000 + SUSPECT_FOR + 1;
    r.on_announce(liar, ann(d, WALL + later, 1, 21), later, WALL + later, ok);
    r.tick(later + 10);
    assert_eq!(send(&mut r, later + 20), vec![liar]);
}

/// The node's evidence comes per QUIC path: `mesh(d, via)` silent while
/// we send on it. Two such silences, long enough for the route, and the
/// route offered for `d` moves to another first hop (RouteDown, RouteUp);
/// a path that isn't a mesh route through a neighbour isn't judged.
#[test]
fn a_silent_path_moves_the_offered_route() {
    let ann = |origin, seq, hops, cost| Announce {
        hops,
        cost,
        origin,
        seq,
        flags: 0,
        scope: 8,
        uplink: 0,
        name: Arc::from(""),
        sig: Sig([0; 64]),
    };
    let (liar, honest, d, stranger) = (key(2), key(3), key(9), key(7));
    let mut r = Router::new(key(1), Config { routes: 1, ..Config::default() });
    for n in [liar, honest] {
        r.set_direct(n, true, 0);
        r.hop_up(n, 0);
        r.set_cost(n, 100);
    }
    let ok = |_: &Announce| true;
    r.on_announce(liar, ann(d, WALL, 1, 21), 10, WALL, ok);
    r.on_announce(honest, ann(d, WALL, 3, 500), 10, WALL, ok);
    r.tick(20);
    assert_eq!(r.offered(&d), vec![liar]);
    assert!(!r.path_feedback(d, stranger, Some(100), 3_100), "not a route of ours");
    assert!(r.path_feedback(d, liar, Some(100), 3_100));
    r.path_feedback(d, liar, None, 3_200); // it answered: start again
    r.path_feedback(d, liar, Some(4_000), 7_000);
    r.tick(7_010);
    assert_eq!(r.offered(&d), vec![liar], "one silence isn't enough");
    r.path_feedback(d, liar, Some(4_000), 9_000); // it closed, still silent
    let mut outs = Vec::new();
    r.drain(&mut outs);
    // we advertised the cheap route, so the other is infeasible: a fresh
    // seqno is asked for (not through the suspect) ...
    assert!(outs.iter().any(|o| matches!(o, Out::SeqReq { to, req } if *to == honest && req.origin == d)));
    assert!(!outs.iter().any(|o| matches!(o, Out::SeqReq { to, .. } if *to == liar)));
    // ... and once it comes, the route moves
    r.on_announce(honest, ann(d, WALL + 9_005, 3, 500), 9_005, WALL + 9_005, ok);
    r.tick(9_010);
    r.drain(&mut outs);
    assert_eq!(r.offered(&d), vec![honest]);
    assert!(outs.iter().any(|o| matches!(o, Out::RouteDown { dst, via } if *dst == d && *via == liar)));
    assert!(outs.iter().any(|o| matches!(o, Out::RouteUp { dst, via, .. } if *dst == d && *via == honest)));
    // when the suspicion runs out, the cheaper route is offered again
    let later = 9_000 + SUSPECT_FOR + 1;
    r.on_announce(liar, ann(d, WALL + later, 1, 21), later, WALL + later, ok);
    r.on_announce(honest, ann(d, WALL + later, 3, 500), later, WALL + later, ok);
    r.tick(later + 10);
    assert_eq!(r.offered(&d), vec![liar]);
}

/// What a router did with one packet of ours: (dials, lookups, frames sent to).
fn outcome(r: &mut Router) -> (Vec<SignPk>, usize, Vec<SignPk>) {
    let mut outs = Vec::new();
    r.drain(&mut outs);
    let dials = outs.iter().filter_map(|o| if let Out::Dial(k) = o { Some(*k) } else { None }).collect();
    let resolves = outs.iter().filter(|o| matches!(o, Out::Resolve(_))).count();
    let frames = outs.iter().filter_map(|o| if let Out::Frame { to, .. } = o { Some(*to) } else { None }).collect();
    (dials, resolves, frames)
}

/// A gateway carrying our traffic to a device behind it is kept: the
/// record's other gateways, not tried yet, are costed like the one we have
/// measured (they sit in the same mesh), not as a flat guess far below any
/// measured internet hop. Before, each packet after the first measurement
/// dialled the other gateway and waited for it.
#[test]
fn a_working_gateway_is_kept_over_untried_ones() {
    let (t, g1, g2) = (key(50), key(60), key(61));
    let mut r = Router::new(key(1), Config::default());
    r.set_internet(true);
    r.send(t, key(1), Bytes::from_static(b"1"), false, 0);
    assert_eq!(outcome(&mut r).1, 1, "a lookup");
    r.on_resolved(t, Some(vec![(g1, 300), (g2, 300)]), 150);
    let (dials, _, _) = outcome(&mut r);
    assert_eq!(dials, vec![g1], "equal cost: the first");
    r.hop_up(g1, 300);
    r.set_cost(g1, 3_000); // a 150 ms round trip and the time to move 64 KiB
    assert_eq!(outcome(&mut r).2, vec![g1], "the waiting frame goes");
    r.send(t, key(1), Bytes::from_static(b"2"), false, 1_000);
    assert_eq!(outcome(&mut r), (vec![], 0, vec![g1]), "no dial to the other gateway");
    // one that is clearly closer to the target is still worth a dial
    r.on_resolved(t, Some(vec![(g1, 3_000), (g2, 300)]), 2_000);
    r.send(t, key(1), Bytes::from_static(b"3"), false, 2_000);
    assert_eq!(outcome(&mut r).0, vec![g2]);
}

/// A looked-up record goes out of date after a minute. Traffic through a
/// gateway of it that is up doesn't wait for the new lookup (it used to
/// stall on every expiry); a gateway that isn't up isn't dialled from an
/// out-of-date record; and a record long out of date is looked up first.
#[test]
fn an_out_of_date_record_keeps_a_working_gateway_while_it_is_looked_up() {
    let (t, g1, g2) = (key(50), key(60), key(61));
    let mut r = Router::new(key(1), Config::default());
    r.set_internet(true);
    r.send(t, key(1), Bytes::from_static(b"1"), false, 0);
    r.on_resolved(t, Some(vec![(g1, 300), (g2, 300)]), 100);
    r.hop_up(g1, 200);
    r.set_cost(g1, 3_000);
    outcome(&mut r);
    let stale = 100 + REACH_TTL + 1;
    r.tick(stale);
    r.send(t, key(1), Bytes::from_static(b"2"), false, stale);
    assert_eq!(outcome(&mut r), (vec![], 1, vec![g1]), "sent at once, looked up again");
    r.send(t, key(1), Bytes::from_static(b"3"), false, stale + 10);
    assert_eq!(outcome(&mut r), (vec![], 0, vec![g1]), "one lookup at a time");
    r.on_resolved(t, Some(vec![(g2, 100), (g1, 300)]), stale + 200);
    outcome(&mut r);
    // without a hop up, an out-of-date record waits for its lookup
    r.hop_down(g1, stale + 300);
    let later = stale + 200 + REACH_TTL + 1;
    r.tick(later);
    r.send(t, key(1), Bytes::from_static(b"4"), false, later);
    assert_eq!(outcome(&mut r), (vec![], 1, vec![]), "no dial from an out-of-date record");
    r.on_resolved(t, Some(vec![(g2, 100), (g1, 300)]), later + 100);
    assert_eq!(outcome(&mut r).0, vec![g2], "then the fresh one's best");
    // long out of date: forgotten, looked up before anything moves
    r.hop_up(g2, later + 200);
    outcome(&mut r);
    let gone = later + 100 + REACH_TTL + REACH_STALE + 1;
    r.tick(gone);
    r.send(t, key(1), Bytes::from_static(b"5"), false, gone);
    assert_eq!(outcome(&mut r), (vec![], 1, vec![]));
}

#[test]
fn relay_budgets_hold() {
    let cfg = Config { relay_rate_per_neighbour: 1000, relay_rate_total: 1500, ..Config::default() };
    let mut r = Router::new(key(1), cfg);
    for k in [key(2), key(3)] {
        r.set_direct(k, true, 0);
        r.hop_up(k, 0);
    }
    let f = |dst: SignPk, src: SignPk| Frame {
        ttl: 8,
        reached: true,
        control: false,
        dst,
        src,
        waypoint: key(1),
        id: 0,
        offset: 0,
        total: 400,
        payload: Bytes::from(vec![0; 400]),
    };
    for _ in 0..5 {
        r.on_frame(key(2), f(key(3), key(2)), 0);
    }
    assert_eq!(r.stats().frames_relayed, 2, "1000 B/s per neighbour");
    assert_eq!(r.stats().dropped_budget, 3);
    assert!(r.admit_record(key(9), 0));
    assert!(!r.admit_record(key(9), 1_000), "one record per origin per 10 s");
    assert!(r.admit_record(key(9), RECORD_MIN_GAP));
}

// ───────────────────────────── convergence ─────────────────────────────

/// Two lines of 6 joined by a new link: how long until every device has a
/// route to every device on the other side (near ones within a period,
/// far ones within the fisheye's full-scope period).
#[test]
fn convergence_time_to_learn_new_routes() {
    let mut net = Net::fast(12);
    for i in 0..5 {
        net.link(i, i + 1);
        net.link(6 + i, 7 + i);
    }
    net.run(5_000);
    net.link(5, 6);
    // every pair within the 8-hop scope
    let all = |n: &Net| (0..6).all(|a| (6..12).filter(|b| b - a <= 8).all(|b| n.has_route(a, b) && n.has_route(b, a)));
    let near = |n: &Net| n.has_route(4, 6) && n.has_route(6, 4);
    let start = net.now;
    let mut t_near = None;
    let t_all = net.until(20_000, |n| {
        if t_near.is_none() && near(n) {
            t_near = Some(n.now - start);
        }
        all(n)
    });
    eprintln!(
        "learn: 2-hop neighbours across the new link after {t_near:?} ms; all routes up to 8 hops after {t_all:?} ms (period 500 ms)"
    );
    assert!(t_all.is_some_and(|t| t <= 4 * 500 * 2), "{t_all:?}");
}

/// Babel-like timing (16 s periods): a device meeting a mesh learns its
/// neighbours' routes from the greeting and announces itself to the full
/// scope at once, so nobody waits for a period.
#[test]
fn new_neighbours_are_greeted_and_lone_devices_announce_fully() {
    for greet in [Greet::Near, Greet::Own] {
        let mut net =
            Net::new(7, |i| Config { announce_every: 16_000, greet, seed: i as u64 + 1, ..Config::default() });
        for i in 0..5 {
            net.link(i, i + 1);
        }
        // node 6 is alone for a while: its announcements reach nobody, and
        // the latest ones are near-scope (fisheye)
        net.run(100_000);
        assert!(net.has_route(0, 5) && net.has_route(5, 0));
        net.link(6, 5);
        let start = net.now;
        let (mut t_far, mut t_near) = (None, None);
        net.until(16_000, |n| {
            if t_far.is_none() && n.has_route(0, 6) {
                t_far = Some(n.now - start);
            }
            if t_near.is_none() && n.has_route(6, 4) {
                t_near = Some(n.now - start);
            }
            t_far.is_some() && t_near.is_some()
        });
        eprintln!(
            "greet {greet:?}: 5 hops away learns the newcomer in {t_far:?} ms, the newcomer learns 2 hops away in {t_near:?} ms"
        );
        assert!(t_far.is_some_and(|t| t <= 600), "a lone device's first neighbour: full scope at once ({t_far:?})");
        match greet {
            Greet::Near => assert!(t_near.is_some_and(|t| t <= 100), "{t_near:?}"),
            _ => assert!(t_near.is_none_or(|t| t > 1_000), "without a greeting it waits for a period ({t_near:?})"),
        }
        assert_eq!(net.loops_toward(6), 0);
        assert_eq!(net.loops_toward(0), 0);
    }
}

/// A device announcing every 10 ms (a storm) reaches its neighbours; relays
/// pass on at most one of its seqnos per 250 ms.
#[test]
fn an_announcement_storm_stops_at_the_first_relays() {
    let mut net = Net::new(3, |i| Config { announce_every: 16_000, seed: i as u64 + 1, ..Config::default() });
    net.link(0, 1);
    net.link(1, 2);
    net.run(1_000);
    let received = |n: &Net| n.nodes[2].stats().announcements_received;
    let before = received(&net);
    for _ in 0..200 {
        let now = net.now;
        let r = &mut net.nodes[0];
        let o = r.next_announce(WALL + now);
        let a = Announce {
            hops: 0,
            cost: 0,
            origin: r.me(),
            seq: o.seq,
            flags: o.flags,
            scope: o.scope,
            uplink: o.uplink,
            name: Arc::from(""),
            sig: Sig([0; 64]),
        };
        r.originate(a, now);
        net.effects(0);
        net.run(10);
    }
    net.run(200);
    let through = received(&net) - before;
    eprintln!("storm: 200 announcements in 2 s, {through} reached 2 hops away");
    assert!(through <= 10, "{through}");
    assert!(net.nodes[1].stats().announcements_limited > 0);
    assert!(net.has_route(2, 0), "the storming device stays reachable");
}

/// Over unicast hops, the broadcast-style flood reduction (skip a
/// rebroadcast after hearing 3 equal copies) leaves devices out: those
/// copies reached their senders' neighbours, not ours. Off by default.
#[test]
fn flood_reduction_is_off_and_floods_reach_everyone() {
    assert!(!Config::default().flood_reduction);
    let edges = geometric(60, 100.0, 24.0, 7);
    let coverage = |reduction: bool| {
        let mut net = Net::new(60, |i| Config {
            announce_every: 500,
            flood_reduction: reduction,
            seed: i as u64 + 1,
            ..Config::default()
        });
        for (a, b) in &edges {
            net.link(*a, *b);
        }
        net.run(3_000);
        let mut ok = 0;
        let mut all = 0;
        for a in 0..60 {
            for b in 0..60 {
                if a != b && net.hops(a, b).is_some_and(|h| h <= 6) {
                    all += 1;
                    ok += net.routed(a, b) as usize;
                }
            }
        }
        ok as f64 / all as f64
    };
    let (off, on) = (coverage(false), coverage(true));
    eprintln!("pairs within 8 hops routed after 3 s: reduction off {:.1}%, on {:.1}%", 100.0 * off, 100.0 * on);
    assert!(off >= 0.99, "{off}");
    assert!(off >= on);
}

/// A link in the middle of a line dies: with retractions, nobody keeps
/// using the dead route; there is no alternative, so it stops at once.
#[test]
fn convergence_dead_route_stops_being_used() {
    let mut net = Net::fast(8);
    for i in 0..7 {
        net.link(i, i + 1);
    }
    net.run(5_000);
    assert!(net.has_route(0, 7));
    net.cut(3, 4);
    let t = net.until(10_000, |n| (0..4).all(|a| (4..8).all(|b| !n.has_route(a, b))));
    eprintln!("dead route: no device uses it after {t:?} ms (one-way hop delay 5 ms; timeout would be 1750–7000 ms)");
    assert!(t.is_some_and(|t| t <= 100), "{t:?}");
    assert_eq!(net.nodes[0].stats().announcements_forged, 0);
    assert!(net.nodes.iter().map(|r| r.stats().retractions_sent).sum::<u64>() > 0);
}

/// A ring loses one link: every pair finds the way round the other side,
/// with zero loops at any instant during convergence.
#[test]
fn convergence_heals_around_a_ring_without_loops() {
    const N: usize = 9; // cut, it's a line of 8 hops: within scope
    let mut net = Net::fast(N);
    for i in 0..N {
        net.link(i, (i + 1) % N);
    }
    net.run(6_000);
    for d in 0..N {
        assert_eq!(net.loops_toward(d), 0);
    }
    net.cut(0, 1);
    let mut loops = 0;
    let t = net.until(20_000, |n| {
        loops += (0..N).map(|d| n.loops_toward(d)).sum::<usize>();
        (0..N).all(|a| (0..N).all(|b| a == b || n.has_route(a, b)))
    });
    if t.is_none() {
        for a in 0..N {
            let missing: Vec<usize> = (0..N).filter(|b| *b != a && !net.has_route(a, *b)).collect();
            eprintln!("  {a} has no route to {missing:?}");
        }
    }
    let reqs: u64 = net.nodes.iter().map(|r| r.stats().seqreqs_sent).sum();
    eprintln!("ring heal: every pair routed again after {t:?} ms, {loops} loops seen, {reqs} seqno requests");
    assert_eq!(loops, 0);
    assert!(t.is_some_and(|t| t <= 3_000), "{t:?}");
}

/// Random meshes with links appearing and vanishing all the time, packets
/// flowing: no frame ever visits a device twice, and no best-route cycle
/// ever exists.
#[test]
fn churn_never_loops() {
    const N: usize = 30;
    let edges = geometric(N, 100.0, 30.0, 7);
    let mut net = Net::fast(N);
    for (a, b) in &edges {
        net.link(*a, *b);
    }
    net.run(5_000);
    let mut x: u64 = 99;
    let mut rnd = |m: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % m as u64) as usize
    };
    let mut route_loops = 0;
    let mut down: Vec<(usize, usize)> = vec![];
    for round in 0..60 {
        // flap a link
        if round % 2 == 0 {
            let (a, b) = edges[rnd(edges.len())];
            if !down.contains(&(a, b)) {
                net.cut(a, b);
                down.push((a, b));
            }
        } else if !down.is_empty() {
            let (a, b) = down.remove(rnd(down.len()));
            net.link(a, b);
        }
        // traffic between random pairs that have a route
        for _ in 0..5 {
            let (s, d) = (rnd(N), rnd(N));
            if s != d
                && let Some(via) = net.nodes[s].next_hop_local(&net.k(d), net.now)
            {
                let (dst, now) = (net.k(d), net.now);
                if !net.nodes[s].is_neighbour(&dst) {
                    net.nodes[s].send(dst, via, Bytes::from_static(b"p"), false, now);
                    net.effects(s);
                }
            }
        }
        for _ in 0..40 {
            net.step();
            route_loops += (0..N).map(|d| net.loops_toward(d)).sum::<usize>();
        }
    }
    let delivered = net.delivered.len();
    eprintln!(
        "churn: 60 link flaps, {delivered} packets delivered, {} frame loops, {route_loops} route loops",
        net.frame_loops
    );
    assert_eq!(net.frame_loops, 0);
    assert_eq!(route_loops, 0);
    assert!(delivered > 100);
    // honest relays never send a route the plausibility check refuses
    assert!(net.nodes.iter().all(|r| r.stats().neighbours_distrusted == 0 && r.stats().announcements_implausible == 0));
}

/// Announcements each device sends per second, against mesh size, with
/// fisheye and flood reduction on and off (random geometric graphs).
fn overhead(sizes: &[(usize, f64)]) {
    let mut rows = vec![];
    for &(n, range) in sizes {
        let edges = geometric(n, 100.0, range, n as u64);
        let mut per = vec![];
        for scoped in [false, true] {
            let mut net = Net::new(n, |i| Config {
                announce_every: 500,
                seed: i as u64 + 1,
                fisheye: scoped,
                flood_reduction: scoped,
                ..Config::default()
            });
            for (a, b) in &edges {
                net.link(*a, *b);
            }
            net.run(3_000);
            let before: u64 = net.sent.iter().sum();
            net.run(4_000);
            let after: u64 = net.sent.iter().sum();
            per.push((after - before) as f64 / n as f64 / 4.0);
        }
        let degree = edges.len() as f64 * 2.0 / n as f64;
        rows.push((n, degree, per[0], per[1]));
    }
    for (n, d, flat, scoped) in &rows {
        eprintln!(
            "overhead n={n:>3} mean degree {d:>4.1}: {flat:>6.1} msgs/s per device flat, {scoped:>6.1} with fisheye + flood reduction ({:.0}% less)",
            100.0 * (1.0 - scoped / flat)
        );
        assert!(scoped < flat);
    }
}

#[test]
fn overhead_per_device_against_mesh_size() {
    overhead(&[(25, 30.0), (50, 22.0), (100, 16.0)]);
}

/// The same at 200 and 400 devices (slow in a debug build).
#[test]
#[ignore]
fn overhead_per_device_large_meshes() {
    overhead(&[(200, 11.5), (400, 8.2)]);
}

#[test]
fn security_verified_cache_binds_every_signed_field() {
    use crate::mesh::wire::{sign_announce, verify_announce};
    let owner = mycel_crypto::DeviceKeys::generate();
    for field in 0..7 {
        let mut router = Router::new(key(1), Config::default());
        let neighbour = key(2);
        router.set_direct(neighbour, true, 0);
        router.hop_up(neighbour, 0);
        let mut ann = sign_announce(&owner, Origination { seq: WALL, flags: 0, scope: 8, uplink: 0 });
        ann.cost = INFINITY;
        router.on_announce(neighbour, ann.clone(), 0, WALL, verify_announce);
        // relayed: one hop (hops and cost aren't signed)
        ann.hops = 1;
        ann.cost = 100;
        match field {
            0 => ann.name = Arc::from("forged"),
            1 => ann.flags = F_GATEWAY,
            2 => ann.scope = 7,
            3 => ann.uplink = 1,
            4 => ann.sig.0[0] ^= 1,
            5 => ann.seq += 1,
            _ => ann.origin = mycel_crypto::DeviceKeys::generate().sign_pk(),
        }
        assert!(!verify_announce(&ann));
        let origin = ann.origin;
        router.on_announce(neighbour, ann, 1, WALL, verify_announce);
        assert!(!router.origins.contains_key(&origin), "field {field} bypassed verification");
        assert_eq!(router.stats().announcements_forged, 1);
    }
}

#[test]
fn security_verified_cache_allows_forwarded_hops_and_cost() {
    use crate::mesh::wire::{sign_announce, verify_announce};
    let owner = mycel_crypto::DeviceKeys::generate();
    let mut router = Router::new(key(1), Config::default());
    let neighbour = key(2);
    router.set_direct(neighbour, true, 0);
    router.hop_up(neighbour, 0);
    let mut ann = sign_announce(&owner, Origination { seq: WALL, flags: 0, scope: 8, uplink: 0 });
    ann.cost = INFINITY;
    router.on_announce(neighbour, ann.clone(), 0, WALL, verify_announce);
    ann.cost = 123;
    ann.hops = 2;
    assert!(verify_announce(&ann));
    router.on_announce(neighbour, ann, 1, WALL, |_| panic!("same signed announcement reverified"));
    assert!(router.origins.contains_key(&owner.sign_pk()));
}

#[test]
fn security_verified_cache_stays_bounded_and_can_be_disabled() {
    use crate::mesh::wire::{sign_announce, verify_announce};
    for limit in [0, 1, 2] {
        let owner = mycel_crypto::DeviceKeys::generate();
        let mut router = Router::new(key(1), Config { verified_max: limit, ..Config::default() });
        let neighbour = key(2);
        router.set_direct(neighbour, true, 0);
        router.hop_up(neighbour, 0);
        for i in 0..5 {
            let mut ann = sign_announce(&owner, Origination { seq: WALL + i, flags: 0, scope: 8, uplink: 0 });
            ann.hops = 1;
            ann.cost = 100;
            router.on_announce(neighbour, ann, i, WALL, verify_announce);
            assert!(router.verified.len() <= limit);
        }
    }
}

#[test]
fn coarse_seq_hides_subminute_clock_and_stays_monotonic() {
    let cfg = Config { seed: 42, ..Config::default() };
    let mut a = Router::new(key(1), cfg.clone());
    let mut b = Router::new(key(1), cfg);
    let shift = (WALL + a.seq_phase()) % SEQ_BUCKET_MS;
    let base = WALL - shift;
    let s_a = a.next_announce(base + 1_234).seq;
    let s_b = b.next_announce(base + 19_999).seq;
    // With the same phase and walls inside the same shifted bucket, seqs are equal.
    assert_eq!(s_a, s_b);
    assert_eq!(s_a % SEQ_BUCKET_MS, 0);

    // Strictly monotonic within the same bucket and across bucket rollovers.
    let mut prev = s_a;
    for step in [1, 2, 100, SEQ_BUCKET_MS / 2, SEQ_BUCKET_MS, SEQ_BUCKET_MS * 2 + 17] {
        let next = a.next_announce(base + 1_234 + step).seq;
        assert!(next > prev, "seq did not increase monotonically: {prev} -> {next}");
        prev = next;
    }
}

#[test]
fn hostile_seqreq_is_clamped_without_ratchet_and_accepted_by_receivers() {
    use crate::mesh::wire::{sign_announce, verify_announce};
    let owner = mycel_crypto::DeviceKeys::generate();
    let mut victim = Router::new(owner.sign_pk(), Config { seed: 202, ..Config::default() });
    victim.set_direct(key(2), true, 0);
    victim.hop_up(key(2), 0);

    let mut receiver = Router::new(key(2), Config::default());
    receiver.set_direct(owner.sign_pk(), true, 0);
    receiver.hop_up(owner.sign_pk(), 0);

    let wall = WALL;
    let coarse = (wall + victim.seq_phase()) / SEQ_BUCKET_MS * SEQ_BUCKET_MS;
    for i in 0..4u64 {
        victim.on_seqreq(key(2), SeqReq { origin: owner.sign_pk(), seq: u64::MAX, hops: 1 }, i * 1_000);
        let o = victim.next_announce(wall + i * 10);
        // Never exceeds coarse + SEQ_CATCHUP_SLACK_MS (+ at most i in-bucket increments).
        assert!(o.seq <= coarse + SEQ_CATCHUP_SLACK_MS + i, "ratcheted seq={}", o.seq);
        assert!(o.seq <= wall + SEQ_UPPER_SKEW_MS);
        let ann = sign_announce(&owner, o);
        receiver.on_announce(owner.sign_pk(), ann, i * 10, wall + i * 10, verify_announce);
        assert_eq!(receiver.origins.get(&owner.sign_pk()).map(|o| o.newest), Some(ann_seq(o)));
    }
}

fn ann_seq(o: Origination) -> u64 {
    o.seq
}

#[test]
fn direct_relayed_and_double_restarts_recover_via_seqreq() {
    // 1) Direct restart right after `after_loss` (< SEQREQ_GAP ago): last_direct_req
    // must not be blocked by after_loss's last_req, so direct neighbour catches up at once.
    let mut net = Net::new(3, |i| Config { announce_every: 16_000, seed: i as u64 + 10, ..Config::default() });
    net.link(0, 1);
    net.link(1, 2);
    assert!(net.until(2_000, |n| n.has_route(2, 0)).is_some());
    net.run(500);
    let old_newest = net.nodes[1].origins[&key(1)].newest;

    net.cut(0, 1);
    net.run(20); // triggers after_loss on node 1 (`last_req` just set!)

    // Reboot node 0 with a seed likely giving an earlier phase/seq, plus force newest ahead
    // so both same-phase and cross-phase restarts are tested.
    let target = ((WALL + net.now) / SEQ_BUCKET_MS + 1) * SEQ_BUCKET_MS + 5;
    let target = target.max(old_newest + 5);
    net.nodes[1].origins.get_mut(&key(1)).unwrap().newest = target;
    net.nodes[2].origins.get_mut(&key(1)).unwrap().newest = target;

    let mut boot2 = Router::new(key(1), Config { announce_every: 16_000, seed: 555, ..Config::default() });
    boot2.set_direct(key(2), true, net.now);
    boot2.hop_up(key(2), net.now);
    net.nodes[0] = boot2;
    net.link(0, 1);
    net.nodes[0].next_announce = net.now;
    net.run(1_000);
    assert!(net.nodes[1].origins[&key(1)].newest > target);
    assert!(net.nodes[2].origins[&key(1)].newest > target);
    assert!(net.has_route(2, 0));

    // 2) Double restart into yet another boot phase (2-bucket deficit possible),
    // STILL within SEQ_CATCHUP_SLACK_MS = 3 buckets.
    net.run(500);
    let after_boot2 = net.nodes[1].origins[&key(1)].newest;
    net.cut(0, 1);
    net.run(20);
    let mut boot3 = Router::new(key(1), Config { announce_every: 16_000, seed: 777, ..Config::default() });
    boot3.set_direct(key(2), true, net.now);
    boot3.hop_up(key(2), net.now);
    net.nodes[0] = boot3;
    net.link(0, 1);
    net.nodes[0].next_announce = net.now;
    net.run(1_000);
    assert!(net.nodes[1].origins[&key(1)].newest > after_boot2);
    assert!(net.has_route(2, 0));

    // 3) Relayed-only restart: disconnect 0 from 1, reboot 0 attached ONLY to
    // neighbour 3 (which has no route to 0 after the cut) connected to 2 (0 -- 3 -- 2). Node 2
    // receives 0's lower seqno relayed from 3 while holding no route, sends
    // relayed SeqReq through 3, and recovers a route within 1.5s.
    let mut rnet = Net::new(4, |i| Config { announce_every: 16_000, seed: i as u64 + 1, ..Config::default() });
    rnet.link(0, 1);
    rnet.link(1, 2);
    rnet.link(2, 3);
    assert!(rnet.until(2_000, |n| n.has_route(2, 0)).is_some());
    rnet.run(500);
    let stale_target = ((WALL + rnet.now) / SEQ_BUCKET_MS + 1) * SEQ_BUCKET_MS + 5;
    let stale_target = stale_target.max(rnet.nodes[2].origins[&key(1)].newest + 5);
    rnet.nodes[2].origins.get_mut(&key(1)).unwrap().newest = stale_target;
    rnet.cut(0, 1);
    rnet.run(1_100); // expire node 2's SEQREQ_GAP after_loss cooldown
    assert!(!rnet.has_route(2, 0));

    rnet.nodes[0] = Router::new(key(1), Config { announce_every: 16_000, seed: 9_876, ..Config::default() });
    rnet.link(0, 3);
    rnet.nodes[0].next_announce = rnet.now;
    rnet.run(1_500);
    assert!(rnet.nodes[2].origins[&key(1)].newest > stale_target);
    assert!(rnet.has_route(2, 0));
}

#[test]
fn nearby_route_stays_fresh_when_seq_jumps_across_bucket_rollover() {
    let mut r = Router::new(key(1), Config { announce_every: 500, ..Config::default() });
    let nb_good = key(2);
    let nb_lag = key(3);
    r.set_direct(nb_good, true, 0);
    r.hop_up(nb_good, 0);
    r.set_direct(nb_lag, true, 0);
    r.hop_up(nb_lag, 0);

    let bucket = WALL;
    let ann_at = |origin, seq, hops| Announce {
        hops,
        cost: 100,
        origin,
        seq,
        flags: 0,
        scope: 8,
        uplink: 0,
        name: Arc::from(""),
        sig: Sig([0; 64]),
    };
    let target = key(9);
    // Both neighbours deliver bucket k announcement at t=0.
    r.on_announce(nb_good, ann_at(target, bucket, 1), 0, WALL, |_| true);
    r.on_announce(nb_lag, ann_at(target, bucket, 1), 0, WALL, |_| true);
    // Bucket rolls over (+SEQ_BUCKET_MS) 400ms later; nb_good gets it, nb_lag missed once
    // (still within real-time 3.5 * 500ms = 1750ms). Both vias must stay fresh.
    r.on_announce(nb_good, ann_at(target, bucket + SEQ_BUCKET_MS, 1), 400, WALL + 400, |_| true);
    let o = &r.origins[&target];
    let v_lag = o.via.iter().find(|(k, _)| *k == nb_lag).unwrap().1;
    assert!(r.fresh(o, &v_lag, 400));
    // Once real elapsed time exceeds 3.5 * announce_every, nb_lag expires.
    assert!(!r.fresh(o, &v_lag, 2_000));
}

#[test]
fn relayed_signed_announcement_keeps_empty_name_and_valid_signature() {
    use crate::mesh::wire::{decode_announce, encode_announce, sign_announce, verify_announce};
    let owner = mycel_crypto::DeviceKeys::generate();
    let mut relay = Router::new(key(2), Config { announce_every: 16_000, ..Config::default() });
    relay.set_direct(owner.sign_pk(), true, 0);
    relay.hop_up(owner.sign_pk(), 0);
    relay.set_direct(key(3), true, 0);
    relay.hop_up(key(3), 0);

    let o = Origination { seq: WALL, flags: F_GATEWAY, scope: 8, uplink: 42 };
    let wire_bytes = encode_announce(&sign_announce(&owner, o));
    let decoded = decode_announce(&wire_bytes).unwrap();
    assert!(decoded.name.is_empty());

    relay.on_announce(owner.sign_pk(), decoded, 0, WALL, verify_announce);
    relay.tick(100);
    let mut out = Vec::new();
    relay.drain(&mut out);
    let relayed = out
        .into_iter()
        .find_map(|o| match o {
            Out::Announce { to, ann } if to == key(3) => Some(ann),
            _ => None,
        })
        .expect("relay must forward to key(3)");
    assert!(relayed.name.is_empty());
    assert!(verify_announce(&relayed));
    assert_eq!(relayed.hops, 1);
}

#[test]
fn forwarding_switch_only_stops_other_peoples_traffic() {
    let mut net = Net::fast(4);
    net.link(0, 1);
    net.link(1, 2);
    net.link(2, 3);
    net.run(3_000);
    net.send(0, 2, 1, b"before");
    assert_eq!(net.delivered.len(), 1);
    net.nodes[1].set_forwarding(false);
    net.send(0, 2, 1, b"blocked despite cached route");
    assert_eq!(net.delivered.len(), 1);
    net.send(1, 3, 2, b"origin");
    net.send(3, 1, 2, b"destination");
    assert_eq!(net.delivered.len(), 3);
    net.run(8_000);
    net.nodes[1].set_forwarding(true);
    net.run(3_000);
    net.send(0, 2, 1, b"again");
    assert_eq!(net.delivered.len(), 4);
    assert_eq!(net.frame_loops, 0);
}

// Keep slow routes expensive even when computing the weighted average.
#[test]
fn smoothing_a_very_slow_hop_cost_does_not_overflow() {
    let mut r = Router::new(key(1), Config::default());
    let n = key(2);
    r.set_direct(n, true, 0);
    r.hop_up(n, 0);
    let slow = u32::MAX / 2; // the driver's cap (`mesh::hop_cost`)
    r.set_cost(n, slow);
    r.set_cost(n, slow);
    assert_eq!(r.nbs[&n].cost, slow);
    r.set_cost(n, 100);
    assert!(r.nbs[&n].cost > slow / 2, "one fast sample doesn't make a slow hop cheap");
    let before = r.nbs[&n].cost;
    r.set_cost(n, u32::MAX);
    assert!(r.nbs[&n].cost > before && r.nbs[&n].cost <= slow, "capped as the driver caps it");
    assert!(r.nbs[&n].hop_cost() > r.nbs[&n].cost, "the hop penalty still adds");
    r.nbs.get_mut(&n).unwrap().cost = u32::MAX;
    assert_eq!(r.nbs[&n].hop_cost(), u32::MAX, "and saturates");
}
