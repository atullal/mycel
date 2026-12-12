//! Android owns GATT and L2CAP sockets; Rust owns the same framing, peer and
//! route state as the Apple and BlueZ backends. JNI only moves bounded events
//! and byte chunks. No Java callback occurs on a QUIC task.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, LazyLock, Weak};
use std::time::Instant;

use anyhow::{Result, ensure};
use bytes::Bytes;
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::core::{ChanId, Cmd, Input};
use crate::hub::{ChannelRx, Hub, PING_EVERY, PacketSink, Radio};
use crate::wire::{GattInfo, OutQueue, encode_hello, encode_ping};
use crate::{Backend, OUT_QUEUE_BYTES};

const MAX_CHANNELS: usize = 8;
const MAX_PERIPHERALS: usize = 64;
const MAX_CONTROLS: usize = 256;
pub const MAX_RX: usize = 16 * 1024;

struct Queue(Mutex<OutQueue>);
impl PacketSink for Queue {
    fn send(&self, frame: Bytes) -> bool {
        self.0.lock().push(frame)
    }
}

struct Channel {
    rx: ChannelRx,
    tx: Arc<Queue>,
    ping: Instant,
}

#[derive(Default)]
struct State {
    channels: BTreeMap<ChanId, Channel>,
    peripherals: BTreeSet<String>,
    commands: VecDeque<Value>,
}

pub struct Driver {
    hub: Arc<Hub>,
    state: Mutex<State>,
}

impl Driver {
    fn new(hub: Arc<Hub>) -> Self {
        hub.set_radio(Radio::Off);
        Self { hub, state: Mutex::default() }
    }

    pub fn info(&self, psm: u16) -> Option<Vec<u8>> {
        (psm > 0).then(|| GattInfo { psm, key: self.hub.me, name: self.hub.name() }.encode())
    }

    fn down(&self, state: &mut State, radio: Radio) {
        for id in state.channels.keys() {
            self.hub.remove_sink(*id);
        }
        *state = State::default();
        self.hub.input(Input::RadioDown);
        self.hub.set_radio(radio);
    }

    fn commands(&self, state: &mut State, commands: Vec<Cmd>) {
        for cmd in commands {
            let value = match cmd {
                Cmd::Connect(pid) => json!({"op":"connect","pid":pid}),
                Cmd::Disconnect(pid) => json!({"op":"disconnect","pid":pid}),
                Cmd::Forget(pid) => {
                    state.peripherals.remove(&pid);
                    json!({"op":"forget","pid":pid})
                }
                Cmd::ReadInfo(pid) => json!({"op":"readInfo","pid":pid}),
                Cmd::OpenChannel(pid, psm) => json!({"op":"open","pid":pid,"psm":psm}),
                Cmd::CloseChannel(chan) => {
                    self.hub.remove_sink(chan);
                    state.channels.remove(&chan);
                    json!({"op":"close","chan":chan})
                }
                Cmd::Rescan => json!({"op":"rescan"}),
                // Handled by Hub::input before the platform receives the rest.
                Cmd::Route { .. } | Cmd::Unroute { .. } | Cmd::Found { .. } | Cmd::Lost { .. } => continue,
            };
            if state.commands.len() == MAX_CONTROLS {
                self.down(state, Radio::Resetting);
                state.commands.push_back(json!({"op":"reset"}));
                return;
            }
            state.commands.push_back(value);
        }
    }

    /// A platform event. A false result for opened/bytes means close the socket.
    pub fn event(&self, event: &str, pid: Option<&str>, chan: u64, value: &[u8]) -> bool {
        let mut state = self.state.lock();
        let pid = pid.filter(|p| !p.is_empty() && p.len() <= 72 && p.bytes().all(|c| c.is_ascii_graphic()));
        match event {
            "on" => {
                self.hub.set_radio(Radio::On);
                return true;
            }
            "off" | "denied" | "unavailable" => {
                self.down(
                    &mut state,
                    match event {
                        "off" => Radio::Off,
                        "denied" => Radio::Unauthorized,
                        _ => Radio::Unsupported,
                    },
                );
                return true;
            }
            _ => {}
        }
        if self.hub.radio() != Radio::On {
            return false;
        }
        let input = match event {
            "discovered" => {
                let Some(pid) = pid else { return false };
                if !state.peripherals.contains(pid) && state.peripherals.len() >= MAX_PERIPHERALS {
                    return false;
                }
                state.peripherals.insert(pid.to_owned());
                Input::Discovered(pid.to_owned())
            }
            "opened" => {
                if chan == 0
                    || state.channels.contains_key(&chan)
                    || state.channels.len() >= MAX_CHANNELS
                    || pid.is_some_and(|p| !state.peripherals.contains(p))
                {
                    return false;
                }
                let tx = Arc::new(Queue(Mutex::new(OutQueue::new(OUT_QUEUE_BYTES))));
                tx.send(encode_hello(&self.hub.me, &self.hub.name()));
                self.hub.add_sink(chan, tx.clone());
                state.channels.insert(chan, Channel { rx: Default::default(), tx, ping: Instant::now() });
                Input::ChannelOpened { chan, pid: pid.map(str::to_string) }
            }
            "closed" => {
                if state.channels.remove(&chan).is_none() {
                    return false;
                }
                self.hub.remove_sink(chan);
                Input::ChannelClosed(chan)
            }
            "tick" => {
                let now = Instant::now();
                let mut expired = Vec::new();
                for (id, channel) in &mut state.channels {
                    if channel.rx.silent(now) {
                        expired.push(*id);
                    } else if now.duration_since(channel.ping) >= PING_EVERY {
                        channel.tx.send(encode_ping());
                        channel.ping = now;
                    }
                }
                for id in expired {
                    let mut cmds = self.hub.input(Input::ChannelClosed(id));
                    cmds.push(Cmd::CloseChannel(id));
                    self.commands(&mut state, cmds);
                }
                Input::Tick
            }
            _ => {
                let Some(pid) = pid.filter(|p| state.peripherals.contains(*p)).map(str::to_owned) else {
                    return false;
                };
                match event {
                    "connected" => Input::Connected(pid),
                    "connectFailed" => Input::ConnectFailed(pid),
                    "disconnected" => Input::Disconnected(pid),
                    "info" => match GattInfo::decode(value) {
                        Some(gatt) if gatt.psm > 0 => Input::Info(pid, gatt),
                        _ => Input::InfoFailed(pid),
                    },
                    "infoFailed" => Input::InfoFailed(pid),
                    "openFailed" => Input::OpenFailed(pid),
                    _ => return false,
                }
            }
        };
        self.commands(&mut state, self.hub.input(input));
        true
    }

    pub fn poll(&self) -> Option<String> {
        self.state.lock().commands.pop_front().map(|value| value.to_string())
    }

    pub fn rx(&self, chan: ChanId, data: &[u8]) -> bool {
        if data.is_empty() || data.len() > MAX_RX {
            return false;
        }
        let mut state = self.state.lock();
        let Some(ch) = state.channels.get_mut(&chan) else { return false };
        match ch.rx.on_bytes(&self.hub, chan, data) {
            Ok(commands) => {
                self.commands(&mut state, commands);
                true
            }
            Err(_) => {
                state.channels.remove(&chan);
                self.hub.remove_sink(chan);
                self.commands(&mut state, self.hub.input(Input::ChannelClosed(chan)));
                false
            }
        }
    }

    pub fn tx(&self, chan: ChanId) -> Option<Vec<u8>> {
        let state = self.state.lock();
        let mut queue = state.channels.get(&chan)?.tx.0.lock();
        let frame = queue.peek()?.to_vec();
        queue.advance(frame.len());
        Some(frame)
    }
}

static ACTIVE: LazyLock<Mutex<Weak<Driver>>> = LazyLock::new(|| Mutex::new(Weak::new()));
pub fn active() -> Option<Arc<Driver>> {
    ACTIVE.lock().upgrade()
}

#[derive(Default)]
pub(crate) struct Android {
    driver: Mutex<Option<Arc<Driver>>>,
}
impl Backend for Android {
    fn start(&self, hub: Arc<Hub>) -> Result<()> {
        let mut owner = self.driver.lock();
        if owner.is_some() {
            return Ok(());
        }
        let mut active = ACTIVE.lock();
        ensure!(active.upgrade().is_none(), "Android Bluetooth is in use by another local node");
        let driver = Arc::new(Driver::new(hub));
        *active = Arc::downgrade(&driver);
        *owner = Some(driver);
        Ok(())
    }

    fn stop(&self) {
        if let Some(driver) = self.driver.lock().take() {
            driver.down(&mut driver.state.lock(), Radio::NotStarted);
            let mut active = ACTIVE.lock();
            if active.upgrade().is_some_and(|other| Arc::ptr_eq(&other, &driver)) {
                *active = Weak::new();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BleLink;
    use mycel_crypto::DeviceKeys;
    use mycel_net::link::{Link, PathKind};
    use mycel_net::{NetMode, Node, NodeOptions};
    use mycel_sync::{
        Replica,
        automerge::{ROOT, transaction::Transactable},
    };
    use mycel_trust::Role;
    use std::sync::OnceLock;
    use std::time::Duration;

    struct Host(Arc<OnceLock<Arc<Driver>>>);
    impl Backend for Host {
        fn start(&self, hub: Arc<Hub>) -> Result<()> {
            self.0.get_or_init(|| Arc::new(Driver::new(hub)));
            Ok(())
        }
    }

    async fn node(name: &str) -> (Node, Arc<Driver>) {
        let keys = Arc::new(DeviceKeys::generate());
        let driver = Arc::new(OnceLock::new());
        let link = BleLink::new(keys.sign_pk(), name, Box::new(Host(driver.clone())));
        let mut opts = NodeOptions::new(NetMode::Local, name);
        opts.ip = false;
        opts.links = vec![link as Arc<dyn Link>];
        let n = Node::spawn(keys, opts).await.unwrap();
        (n, driver.get().unwrap().clone())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn two_android_drivers_exchange_quic_over_binary_java_boundary() {
        let (a, left) = node("Android A").await;
        let (b, right) = node("Android B").await;
        assert!(left.event("on", None, 0, &[]));
        assert!(right.event("on", None, 0, &[]));
        let air = tokio::spawn({
            let (left, right) = (left.clone(), right.clone());
            async move {
                let pid = Some("02:00:00:00:00:02");
                left.event("discovered", pid, 0, &[]);
                let mut open = false;
                let mut tick = Instant::now() - Duration::from_secs(1);
                loop {
                    if tick.elapsed() >= Duration::from_millis(100) {
                        for d in [&left, &right] {
                            d.event("tick", None, 0, &[]);
                        }
                        tick = Instant::now();
                    }
                    while let Some(s) = left.poll() {
                        let command: Value = serde_json::from_str(&s).unwrap();
                        match command["op"].as_str().unwrap() {
                            "connect" => assert!(left.event("connected", pid, 0, &[])),
                            "readInfo" => assert!(left.event("info", pid, 0, &right.info(131).unwrap())),
                            "open" => {
                                assert_eq!(command["psm"], 131);
                                assert!(left.event("opened", pid, 1, &[]));
                                assert!(right.event("opened", None, 2, &[]));
                                open = true;
                            }
                            "rescan" => {
                                left.event("discovered", pid, 0, &[]);
                            }
                            _ => {}
                        }
                    }
                    if open {
                        for (from, c1, to, c2) in [(&left, 1, &right, 2), (&right, 2, &left, 1)] {
                            while let Some(bytes) = from.tx(c1) {
                                // Simulate arbitrary socket read boundaries and smaller BLE frames.
                                for fragment in bytes.chunks(247) {
                                    assert!(to.rx(c2, fragment));
                                }
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
        });
        tokio::time::timeout(Duration::from_secs(35), async {
            while !a.peers().get(&b.id()).is_some_and(|p| p.links.contains(&PathKind::Bluetooth))
                || !b.peers().get(&a.id()).is_some_and(|p| p.links.contains(&PathKind::Bluetooth))
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let (space, genesis) = a.create_space().unwrap();
            a.with_space(&space, |r| r.add_member(b.keys().public(), Role::Writer)).unwrap().unwrap();
            b.join_space(genesis).unwrap();
            b.sync_with(a.id(), space, true).await.unwrap();
            let doc = Replica::new_doc_id();
            a.with_space(&space, |r| r.change(doc, |d| d.put(ROOT, "first", "from Android A"))).unwrap().unwrap();
            b.sync_with(a.id(), space, false).await.unwrap();
            b.with_space(&space, |r| r.change(doc, |d| d.put(ROOT, "reply", "from Android B"))).unwrap().unwrap();
            a.sync_with(b.id(), space, false).await.unwrap();
            assert_eq!(
                a.with_space(&space, |r| r.doc_json(&doc)).unwrap(),
                json!({"first":"from Android A","reply":"from Android B"})
            );
            assert_eq!(b.peers()[&a.id()].via, Some(PathKind::Bluetooth));
        })
        .await
        .unwrap();
        air.abort();
        let _ = air.await;
        assert!(left.event("denied", None, 0, &[]));
        assert!(left.tx(1).is_none());
        assert!(left.hub.route(&b.id()).is_none());
        a.shutdown().await.unwrap();
        b.shutdown().await.unwrap();
    }

    #[test]
    fn closing_native_session_releases_the_java_bridge_and_peer_identity() {
        let first = Android::default();
        let other = Android::default();
        let (a, _) = Hub::new(DeviceKeys::generate().sign_pk(), "A");
        let (b, _) = Hub::new(DeviceKeys::generate().sign_pk(), "B");
        first.start(a.clone()).unwrap();
        assert_eq!(GattInfo::decode(&active().unwrap().info(129).unwrap()).unwrap().key, a.me);
        assert!(other.start(b.clone()).is_err());
        first.stop();
        assert!(active().is_none());
        other.start(b.clone()).unwrap();
        assert_eq!(GattInfo::decode(&active().unwrap().info(129).unwrap()).unwrap().key, b.me);
        other.stop();
    }

    #[test]
    fn off_radio_invalid_frames_and_channel_caps_fail_closed() {
        let (hub, _) = Hub::new(DeviceKeys::generate().sign_pk(), "Android");
        let driver = Driver::new(hub);
        assert!(!driver.event("opened", None, 1, &[]));
        driver.event("on", None, 0, &[]);
        for i in 1..=MAX_CHANNELS as u64 {
            assert!(driver.event("opened", None, i, &[]));
        }
        assert!(!driver.event("opened", None, 99, &[]));
        assert!(!driver.rx(1, &crate::wire::encode_packet(b"before hello").unwrap()));
        assert!(driver.tx(1).is_none());
        assert!(driver.event("opened", None, 99, &[]));
        driver.event("off", None, 0, &[]);
        assert!(driver.state.lock().channels.is_empty());
    }
}
