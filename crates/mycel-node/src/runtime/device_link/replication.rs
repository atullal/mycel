//! Two authenticated, independently paged pulls over a private Iroh connection.
//! No chat space, invitation, keeper, backup, or profile key crosses this channel.
//! Only the receiver advances its cursor, in the transaction that imports a page.
use super::Runtime;
use super::history::{HistoryCursor, HistoryPacket, PageHint};
use super::outbox::{OutboxAck, OutboxText};
use anyhow::{Context, Result, ensure};
use mycel_crypto::{DeviceKeys, Hash32, Sig, SignPk, random};
use mycel_net::iroh::endpoint::{Connection, RecvStream, SendStream};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, timeout};

pub(in crate::runtime) const ALPN_HISTORY: &[u8] = b"mycel/linked-history/2";
const PROOF: &str = "mycel/v2/linked-history/session";
const MAX_CURSOR: usize = 1024;
const MAX_BATCH: usize = 8;
const MAX_FORWARD: usize = 36 * 1024 + 1; // one byte for the request tag
const MAX_ACK: usize = 2 * 1024;
const MAX_PAGE: usize = 512 * 1024;
const POLL: Duration = Duration::from_secs(3);
const HANDSHAKE: Duration = Duration::from_secs(15);
// Time without progress, rather than a deadline for a whole page on a slow link.
const PROGRESS_TIMEOUT: Duration = Duration::from_secs(120);
const CHUNK: usize = 32 * 1024;

// Both the QUIC identity and the signed, directional transcript must match.
// Keep this context distinct from all invitation and receipt signatures.
fn proof(keys: &DeviceKeys, peer: SignPk, generation: Hash32, local: &[u8; 32], remote: &[u8; 32]) -> Sig {
    keys.sign(PROOF, &[&keys.sign_pk().0, &peer.0, &generation.0, local, remote])
}

fn verify(peer: SignPk, me: SignPk, generation: Hash32, remote: &[u8; 32], local: &[u8; 32], sig: Sig) -> Result<()> {
    Ok(peer.verify(PROOF, &[&peer.0, &me.0, &generation.0, remote, local], &sig)?)
}

#[derive(Serialize, Deserialize)]
enum Request {
    History(Option<Box<HistoryCursor>>, Option<PageHint>),
    Forward(Vec<OutboxText>),
}

#[derive(Clone)]
struct Link {
    runtime: Weak<Runtime>,
    peer: SignPk,
    generation: Hash32,
}

impl Link {
    fn runtime(&self) -> Result<Arc<Runtime>> {
        self.runtime.upgrade().context("history sync stopped")
    }

    // Authorize and commit under the same barrier as link_revoke. No guard
    // crosses an await. A re-pair with the same identity has a new generation.
    fn authorized<T>(&self, action: impl FnOnce(&Runtime) -> Result<T>) -> Result<T> {
        let rt = self.runtime()?;
        let _guard = rt.device_link_lock.lock();
        let blocked = rt.blocked.lock().contains(&self.peer);
        ensure!(
            !rt.keeper && !blocked && rt.history_links()?.contains(&(self.peer, self.generation)),
            "history link no longer active"
        );
        action(&rt)
    }

    async fn authenticate(&self, conn: &Connection, inbound: bool) -> Result<()> {
        ensure!(conn.remote_id().as_bytes() == &self.peer.0, "unexpected history peer");
        let (mut tx, mut rx) = if inbound { conn.accept_bi().await? } else { conn.open_bi().await? };
        let local = random::<32>();
        tx.write_all(&local).await?;
        let mut remote = [0; 32];
        rx.read_exact(&mut remote).await?;
        // Fresh challenges prove that both endpoints hold the same current
        // signed consent. The link digest itself never comes from the wire.
        let (me, proof) = self
            .authorized(|rt| Ok((rt.keys.sign_pk(), proof(&rt.keys, self.peer, self.generation, &local, &remote))))?;
        tx.write_all(&proof.0).await?;
        tx.finish()?;
        let mut response = [0; 64];
        rx.read_exact(&mut response).await?;
        verify(self.peer, me, self.generation, &remote, &local, Sig(response))?;
        self.authorized(|_| Ok(()))
    }

    async fn connect_authenticated(&self, incoming: Option<Connection>) -> Result<Connection> {
        let inbound = incoming.is_some();
        let conn = match incoming {
            Some(conn) => conn,
            None => self.runtime()?.node.connect(self.peer, ALPN_HISTORY).await?,
        };
        timeout(HANDSHAKE, self.authenticate(&conn, inbound)).await??;
        self.runtime()?.node.note_connection(self.peer, &conn);
        Ok(conn)
    }

    async fn pull(&self, conn: &Connection) -> Result<()> {
        let (mut tx, mut rx) = timeout(HANDSHAKE, conn.open_bi()).await??;
        // Avoid opening a whole encrypted page on every unchanged poll.
        // A new cursor, link or connection always reloads the active hint.
        // Subscribe before reading the queue so a send while a history page is
        // in flight also wakes this session. Do not keep the runtime alive.
        let mut outgoing = self.runtime()?.linked_outgoing.subscribe();
        let mut cached = None;
        loop {
            // This is the only pull stream from this device to this peer.
            // Persist each outbox acknowledgement before the next pull, even on
            // reconnect, so the owner's copy never races the local pending row.
            let request = self.authorized(|rt| {
                let pending = rt.outbox_batch(self.peer, self.generation)?;
                if pending.is_empty() {
                    let cursor = rt.history_cursor(self.peer, self.generation)?;
                    let hint = match &cached {
                        Some((previous, hint)) if previous == &cursor => *hint,
                        _ => rt.history_hint(self.peer, self.generation)?,
                    };
                    cached = Some((cursor.clone(), hint));
                    Ok(Request::History(cursor.map(Box::new), hint))
                } else {
                    ensure!(pending.len() <= MAX_BATCH, "too many pending messages");
                    Ok(Request::Forward(pending))
                }
            })?;
            if let Request::Forward(batch) = &request {
                self.write(&mut tx, &request, MAX_FORWARD).await?;
                let replies: Vec<OutboxAck> = read(&mut rx, MAX_ACK).await?;
                ensure!(
                    replies.iter().map(|r| r.id).eq(batch.iter().map(|item| item.id)),
                    "mismatched linked message receipt"
                );
                let link = self.clone();
                tokio::task::spawn_blocking(move || {
                    link.authorized(|rt| rt.ack_outbox(link.peer, link.generation, replies))
                })
                .await??;
                continue;
            }
            self.write(&mut tx, &request, MAX_CURSOR).await?;
            let packet: HistoryPacket = read(&mut rx, MAX_PAGE).await?;
            let more = packet.more();
            let hint = cached.as_ref().and_then(|(_, hint)| *hint);
            let link = self.clone();
            tokio::task::spawn_blocking(move || {
                link.authorized(|rt| rt.import_packet(link.peer, link.generation, hint, packet))
            })
            .await??;
            if !more {
                let _ = timeout(POLL, wait_for_send(&mut outgoing, (self.peer, self.generation))).await;
            }
        }
    }

    async fn reply(&self, conn: &Connection) -> Result<()> {
        let (mut tx, mut rx) = timeout(HANDSHAKE, conn.accept_bi()).await??;
        loop {
            let link = self.clone();
            let (cursor, hint) = match read(&mut rx, MAX_FORWARD).await? {
                Request::History(cursor, hint) => (cursor.map(|c| *c), hint),
                Request::Forward(batch) => {
                    let count = batch.len();
                    ensure!((1..=MAX_BATCH).contains(&count), "invalid linked message count");
                    let replies = tokio::task::spawn_blocking(move || {
                        link.authorized(|rt| rt.receive_outbox(link.peer, link.generation, batch))
                    })
                    .await??;
                    ensure!(replies.len() == count, "incomplete linked message receipt");
                    self.write(&mut tx, &replies, MAX_ACK).await?;
                    continue;
                }
            };
            let page = tokio::task::spawn_blocking(move || {
                link.authorized(|_| Ok(()))?;
                // Building a page can read a long history. Do not block an
                // unlink while reading. write() checks the generation again.
                let page = link.runtime()?.export_history(link.peer, link.generation, cursor)?;
                HistoryPacket::encode(page, hint)
            })
            .await??;
            self.write(&mut tx, &page, MAX_PAGE).await?;
        }
    }

    async fn write(&self, tx: &mut SendStream, value: &impl Serialize, limit: usize) -> Result<()> {
        let frame = encode(value, limit)?;
        // A slow radio can leave a partially written page pending. Check
        // consent again before QUIC can enqueue any further bytes.
        for chunk in frame.chunks(CHUNK) {
            let mut send = std::pin::pin!(tx.write_all(chunk));
            let write = std::future::poll_fn(|cx| match self.authorized(|_| Ok(send.as_mut().poll(cx))) {
                Ok(result) => result.map_err(anyhow::Error::from),
                Err(error) => std::task::Poll::Ready(Err(error)),
            });
            timeout(PROGRESS_TIMEOUT, write).await??;
        }
        Ok(())
    }
}

fn encode(value: &impl Serialize, limit: usize) -> Result<Vec<u8>> {
    let mut frame = vec![0; limit + 4];
    let len = postcard::to_slice(value, &mut frame[4..])?.len();
    frame.truncate(len + 4);
    frame[..4].copy_from_slice(&u32::try_from(len)?.to_le_bytes());
    Ok(frame)
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let (value, tail) = postcard::take_from_bytes(bytes)?;
    ensure!(tail.is_empty(), "invalid history frame");
    Ok(value)
}

async fn read<T: DeserializeOwned>(rx: &mut RecvStream, limit: usize) -> Result<T> {
    let mut len = [0; 4];
    timeout(PROGRESS_TIMEOUT, rx.read_exact(&mut len)).await??;
    let len = usize::try_from(u32::from_le_bytes(len))?;
    ensure!(len <= limit, "history frame too large");
    let mut bytes = vec![0; len];
    for chunk in bytes.chunks_mut(CHUNK) {
        timeout(PROGRESS_TIMEOUT, rx.read_exact(chunk)).await??;
    }
    decode(&bytes)
}

// A lagged receiver must check its own queue. Other links never postpone
// the periodic pull because the timeout wraps this entire loop.
async fn wait_for_send(rx: &mut broadcast::Receiver<(SignPk, Hash32)>, link: (SignPk, Hash32)) {
    while let Ok(wake) = rx.recv().await {
        if wake == link {
            break;
        }
    }
}

struct Peer {
    link: Link,
    active: Option<JoinHandle<bool>>,
    incoming: bool,
    retry_at: Instant,
    backoff: Duration,
}

impl Drop for Peer {
    fn drop(&mut self) {
        if let Some(task) = &self.active {
            task.abort();
        }
    }
}

impl Peer {
    fn start(&mut self, conn: Option<Connection>) {
        if let Some(task) = self.active.take() {
            task.abort();
        }
        self.incoming = conn.is_some();
        let link = self.link.clone();
        self.active = Some(tokio::spawn(async move {
            // Dropping a failed connection is intentional. Retry from the
            // last durable cursor without logging identifiers or contents.
            let Ok(conn) = link.connect_authenticated(conn).await else { return false };
            // A large backfill cannot block reverse traffic. Only a mutually
            // authenticated session resets the dial backoff on disconnect.
            let _ = tokio::try_join!(link.pull(&conn), link.reply(&conn));
            true
        }));
    }

    async fn tick(&mut self) {
        if self.active.as_ref().is_some_and(JoinHandle::is_finished) {
            let finished = self.active.take().expect("checked the active session");
            if finished.await.unwrap_or(false) {
                self.backoff = Duration::from_secs(1);
            }
            self.retry_at = Instant::now() + self.backoff;
            self.backoff = (self.backoff * 2).min(Duration::from_secs(30));
        }
        if self.active.is_none() && Instant::now() >= self.retry_at {
            self.start(None);
        }
    }
}

impl Runtime {
    pub(in crate::runtime) fn serve_history(self: &Arc<Self>, mut incoming: mpsc::UnboundedReceiver<Connection>) {
        let runtime = self.this.clone();
        let me = self.keys.sign_pk();
        tokio::spawn(async move {
            let mut peers = BTreeMap::<SignPk, Peer>::new();
            let mut timer = tokio::time::interval(Duration::from_secs(1));
            timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = timer.tick() => {
                        let Some(rt) = runtime.upgrade() else { break };
                        let links = {
                            let _guard = rt.device_link_lock.lock();
                            rt.history_links().unwrap_or_default()
                        };
                        // Remove expired grants first; abort pending sessions even
                        // when the destination key reappears in a new pairing.
                        peers.retain(|peer, state| links.contains(&(*peer, state.link.generation)));
                        for (peer, generation) in links {
                            peers.entry(peer).or_insert_with(|| Peer {
                                link: Link { runtime: runtime.clone(), peer, generation },
                                active: None,
                                incoming: false,
                                retry_at: Instant::now() + Duration::from_secs(u64::from(peer < me)),
                                backoff: Duration::from_secs(1),
                            }).tick().await;
                        }
                    }
                    connection = incoming.recv() => {
                        let Some(conn) = connection else { break };
                        let peer = SignPk(*conn.remote_id().as_bytes());
                        // No per-connection task for strangers. During simultaneous
                        // dials both sides prefer the connection from the lower key.
                        if let Some(state) = peers.get_mut(&peer)
                            && (state.active.as_ref().is_none_or(JoinHandle::is_finished) || (!state.incoming && peer < me))
                        {
                            state.start(Some(conn));
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proof_is_bound_to_both_endpoints_generation_and_fresh_challenges() {
        let keys = DeviceKeys::generate();
        let from = keys.sign_pk();
        let to = SignPk([3; 32]);
        let live = Hash32([1; 32]);
        let (ours, theirs) = ([2; 32], [4; 32]);
        let sig = proof(&keys, to, live, &ours, &theirs);
        assert!(verify(from, to, live, &ours, &theirs, sig).is_ok());
        assert!(verify(from, to, Hash32([9; 32]), &ours, &theirs, sig).is_err());
        assert!(verify(from, from, live, &ours, &theirs, sig).is_err());
        assert!(verify(from, to, live, &ours, &[5; 32], sig).is_err());
        assert!(verify(from, to, live, &theirs, &ours, sig).is_err());
    }

    #[tokio::test]
    async fn only_the_intended_live_pair_wakes_before_the_next_poll() {
        let (tx, mut rx) = broadcast::channel(4);
        let link = (SignPk([1; 32]), Hash32([2; 32]));
        tx.send((link.0, Hash32([3; 32]))).unwrap();
        tx.send((SignPk([4; 32]), link.1)).unwrap();
        tx.send(link).unwrap();
        drop(tx);
        wait_for_send(&mut rx, link).await;
        assert!(rx.is_empty());
    }

    #[tokio::test]
    async fn retry_delay_resets_after_authentication_only() {
        let mut state = Peer {
            link: Link { runtime: Weak::new(), peer: SignPk([1; 32]), generation: Hash32([2; 32]) },
            active: None,
            incoming: false,
            retry_at: Instant::now(),
            backoff: Duration::from_secs(30),
        };
        for (connected, next) in [(false, 30), (true, 2), (false, 4)] {
            let task = tokio::spawn(async move { connected });
            while !task.is_finished() {
                tokio::task::yield_now().await;
            }
            state.active = Some(task);
            state.tick().await;
            assert_eq!(state.backoff, Duration::from_secs(next));
            assert!(state.active.is_none());
        }
    }

    #[test]
    fn framed_history_is_bounded_and_exact() {
        let bytes = encode(&Some(17u64), MAX_CURSOR).unwrap();
        assert_eq!(decode::<Option<u64>>(&bytes[4..]).unwrap(), Some(17));
        assert!(encode(&[0u8; 12], 11).is_err());
        assert!(decode::<u8>(&[1, 0]).is_err());
    }
}
