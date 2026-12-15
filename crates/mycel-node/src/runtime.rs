//! The Mycel runtime: one device's identity, storage, network node and the
//! app-facing API (docs/RUNTIME_API.md). The Tauri host and the CLI both wrap it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use anyhow::{Context, Result, anyhow, bail};
use mycel_call::{ALPN_CALL, BoxFuture, CallEvent, CallHost, CallManager};
use mycel_crypto::{DeviceKeys, Hash32, MemberKeys, SignPk, SymKey};
use mycel_kit_chat::alerts::{self, AlertPolicy, ChatAlert, Latest, ThreadState};
#[cfg(test)]
use mycel_kit_chat::reduce;
use mycel_kit_chat::thread::{self as chat_thread, Direct, Membership, Source};
use mycel_kit_chat::{
    AttachmentRef, ChatOp, ChatSignal, ChatState, ChatView, PhotoHistory, ProfileHistory, messages_feed,
};
use mycel_net::{ExtraProtocol, NetEvent, NetMode, Node, NodeOptions, PathKind, PeerState};
use mycel_sync::{FeedCursor, Replica};
use mycel_trust::{Role, SpaceId};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::api::*;
use crate::store::DbStore;

mod call_wake;
mod contacts;
mod device_link;
mod downloads;
mod group_invites;
mod keeper;
mod linked_view;
mod mentions;
pub mod privacy;
#[cfg(test)]
mod profile_tests;
pub mod recovery;
mod resources;
#[cfg(test)]
mod return_tests;
mod space_keys;
pub use contacts::{
    ContactCode, ContactStub, decode_contact_code, decode_contact_code_with_hints, encode_contact_code,
    encode_contact_code_with_hints, encode_short_contact_code, parse_contact_code,
};

const SELF_CHAT: &str = "self-chat-v1";
const CARRIER_PREFERENCE: &str = "carrier-consent";
const ATTACHMENT_AAD: &[u8] = b"mycel/v0/attachment";
/// Transfer progress events are throttled to one per this interval.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// Transfer speed is averaged over this long.
const RATE_WINDOW: Duration = Duration::from_secs(3);

/// L4: the chat rules, compiled Rust → WASM (rules/chat-rules), run by every
/// peer on every decrypted chat entry. Pinned by hash.
const CHAT_RULES_WASM: &[u8] = include_bytes!("../../mycel-rules/fixtures/chat_rules.wasm");

struct WasmRules(mycel_rules::RulesEngine);

impl mycel_sync::FeedValidator for WasmRules {
    fn validate(&self, stream: &mycel_sync::StreamId, author: &SignPk, role: Role, body: &[u8]) -> bool {
        use mycel_rules::{RoleTag, RuleInput, StreamKind, StreamTag, Verdict};
        // Only the chat feed is governed by the chat rules.
        if *stream != messages_feed() {
            return true;
        }
        let input = RuleInput {
            author: author.0,
            author_role: match role {
                Role::Relay => RoleTag::Relay,
                Role::Reader => RoleTag::Reader,
                Role::Writer => RoleTag::Writer,
                Role::Admin => RoleTag::Admin,
            },
            stream: StreamTag { kind: StreamKind::Feed, id: stream.id },
            payload: body.to_vec(),
            context: vec![],
        };
        self.0.validate(&input) == Verdict::Accept
    }
}

pub fn chat_rules_hash() -> String {
    mycel_rules::RulesHash::of(CHAT_RULES_WASM).to_string()
}

/// Bound unsolicited request metadata independently of blob consent. Accepted
/// conversations and their sync history are outside these admission limits,
/// and so are contacts: strangers can never lock contacts out.
const MAX_PENDING_REQUESTS: usize = 256;
const MAX_PENDING_PER_INVITER: usize = 32;

/// What to do with an invitation before its membership is stored.
#[derive(Debug, PartialEq, Eq)]
enum Admission {
    Admit,
    /// Admit, declining this older stranger request to make room.
    AdmitEvicting(SpaceId),
    Refuse,
}

/// Contacts are always admitted. A stranger is refused only past its own
/// limit; when strangers fill every slot, the oldest request of whoever has
/// the most pending is declined, so a flood from throwaway keys displaces
/// its own requests first and never refuses everyone new. `order` is this
/// session's arrival order, oldest first; requests not in it are older.
fn admit_request(
    requests: &BTreeMap<SpaceId, SignPk>,
    order: &[SpaceId],
    is_contact: impl Fn(&SignPk) -> bool,
    from: &SignPk,
    space: &SpaceId,
) -> Admission {
    if requests.contains_key(space) || is_contact(from) {
        return Admission::Admit;
    }
    let mut pending: HashMap<SignPk, usize> = HashMap::new();
    for inviter in requests.values().filter(|p| !is_contact(p)) {
        *pending.entry(*inviter).or_default() += 1;
    }
    if pending.get(from).is_some_and(|n| *n >= MAX_PENDING_PER_INVITER) {
        return Admission::Refuse;
    }
    if pending.values().sum::<usize>() < MAX_PENDING_REQUESTS {
        return Admission::Admit;
    }
    let most = pending.values().copied().max().unwrap_or(0);
    let age = |s: &SpaceId| order.iter().position(|o| o == s).map_or((0, 0), |i| (1, i));
    requests
        .iter()
        .filter(|(_, p)| pending.get(*p) == Some(&most) && !is_contact(p))
        .min_by_key(|(s, _)| age(s))
        .map_or(Admission::Refuse, |(s, _)| Admission::AdmitEvicting(*s))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredContact {
    keys: MemberKeys,
    /// Name imported from the authenticated card, used until a signed Profile
    /// supplies a newer name. This is not a user-defined local alias.
    name: String,
}

pub struct RuntimeOptions {
    pub data_dir: PathBuf,
    pub mode: NetworkMode,
    pub name: Option<String>,
    /// The name a brand-new profile gets when `name` is `None`. Without
    /// one it has no name (`""`) until the user picks one: Mycel never
    /// falls back to the computer's or the device's name, and advertises
    /// no name meanwhile. Ignored once the profile has a name.
    pub default_name: Option<String>,
    /// Keeper: accept every space we're added to, never post, just relay.
    pub keeper: bool,
    pub port: u16,
}

pub struct Runtime {
    data_dir: PathBuf,
    _profile_lock: crate::identity::ProfileLock,
    keys: Arc<DeviceKeys>,
    node: Node,
    store: Arc<DbStore>,
    events: broadcast::Sender<Event>,
    name: Mutex<String>,
    /// This device's profile photo (`set_photo`), kept in the chunk store
    /// under [`photo_owner`].
    photo: Mutex<Option<AttachmentRef>>,
    contacts: Arc<Mutex<BTreeMap<SignPk, StoredContact>>>,
    /// Contacts added from a short contact code whose keys (their signed
    /// card) haven't been fetched yet, with the name the code gave.
    awaiting: Arc<Mutex<BTreeMap<SignPk, String>>>,
    /// The fetches of those cards.
    card_fetches: contacts::CardFetches,
    /// This runtime, for the tasks it starts.
    this: Weak<Runtime>,
    mode: NetworkMode,
    /// The mode the next launch will use (`set_network_mode`).
    next_mode: Mutex<NetworkMode>,
    keeper: bool,
    carrier_settings: Mutex<()>,
    resources: Mutex<resources::Preferences>,
    relay_available: bool,
    text_send_lock: Mutex<()>,
    default_keeper: Mutex<keeper::KeeperPlan>,
    /// Reduced chat views, invalidated whenever a space changes.
    views: Mutex<HashMap<SpaceId, Arc<CachedView>>>,
    /// One chat per person: cached per-space facts and the direct-chat index
    /// (rules in `mycel_kit_chat::thread`), so neither events nor listings
    /// reread message history to find a conversation's aliases.
    threads: Mutex<Threads>,
    /// Serializes `settle_threads`, so an older refresh never overwrites a
    /// newer one.
    threads_settle: Mutex<()>,
    /// When this device first saw each space (ms since the epoch; 0 = before
    /// this was recorded). A space that turns up later can't backdate
    /// messages into a merged timeline (`chat_thread::Source::floor_ms`).
    first_seen: Mutex<HashMap<SpaceId, u64>>,
    /// Which conversation and call changes deserve a local alert
    /// (`mycel_kit_chat::alerts`); the host only shows them.
    alerts: Mutex<AlertPolicy>,
    /// Keep local Start chat calls idempotent, including double taps and
    /// concurrent callers. Transport discovery never defines chat identity.
    direct_chat_creation: Mutex<()>,
    self_chat_id: Mutex<Option<SpaceId>>,
    device_link_lock: Mutex<()>,
    /// A hint only. The durable outbox is authoritative after a missed wake or restart.
    linked_outgoing: broadcast::Sender<(SignPk, Hash32)>,
    linked_cache: Mutex<linked_view::Cache>,
    group_invites: Mutex<group_invites::Pending>,
    reserved_rooms: Mutex<Option<BTreeSet<SpaceId>>>,
    continuation_people_cache: Mutex<device_link::PeopleCache>,
    call_wake_receipts: Mutex<()>,
    /// Names people announced (Profile ops), across all conversations.
    announced: Mutex<HashMap<SignPk, String>>,
    /// Prevent an older conversation's Profile from reverting a newer rename.
    announced_versions: Mutex<HashMap<SignPk, (u64, Hash32)>>,
    /// Current display entry is separate from timestamp high-water: a causal
    /// rename after clock rollback must not let stale snapshots win again.
    announced_current: Mutex<HashMap<SignPk, Hash32>>,
    /// Photos people announced (Photo ops), across all conversations, chosen
    /// the way names are.
    announced_photos: Mutex<AnnouncedPhotos>,
    /// Conversations from non-contacts awaiting accept/decline: space → inviter.
    requests: Arc<Mutex<BTreeMap<SpaceId, SignPk>>>,
    /// Just-accepted invites not yet classified (see `invite_policy`).
    arriving: Arc<Mutex<HashSet<SpaceId>>>,
    /// Declined conversations we keep locally but never show.
    hidden: Arc<Mutex<BTreeSet<SpaceId>>>,
    /// Per-device message visibility; never published to conversation peers.
    hidden_messages: Mutex<BTreeSet<(SpaceId, Hash32)>>,
    private_reads: Mutex<privacy::PrivateReads>,
    downloads: downloads::Downloads,
    /// Keys whose invites we refuse at the network layer.
    blocked: Arc<Mutex<BTreeSet<SignPk>>>,
    /// Direct-address hints from contact codes (for networks without mDNS).
    hints: Mutex<BTreeMap<SignPk, Vec<String>>>,
    /// Live voice calls (not on keepers).
    calls: CallManager,
    /// What startup recovered from (see `notices`).
    notices: Mutex<Vec<Notice>>,
    /// Stranger requests declined to make room for newer ones (see
    /// `admit_request`), still to be left.
    evicted: Arc<Mutex<Vec<SpaceId>>>,
    /// Message histories read and reduced (tests: lookups must not).
    #[cfg(test)]
    history_reads: std::sync::atomic::AtomicUsize,
}

/// What calls need from the runtime: membership, names, dialing, events.
struct RuntimeCallHost {
    me: SignPk,
    rt: Weak<Runtime>,
}

impl CallHost for RuntimeCallHost {
    fn me(&self) -> SignPk {
        self.me
    }

    fn members(&self, space: &SpaceId) -> Result<Vec<SignPk>> {
        self.rt.upgrade().context("shutting down")?.call_members(space)
    }

    fn title(&self, space: &SpaceId) -> Option<String> {
        self.rt.upgrade()?.summary(space).ok().map(|s| s.title)
    }

    fn may_call(&self, space: &SpaceId, peer: &SignPk) -> bool {
        self.rt.upgrade().is_some_and(|rt| rt.may_call(space, peer))
    }

    fn name_of(&self, peer: &SignPk) -> String {
        self.rt.upgrade().map(|rt| rt.name_of(peer)).unwrap_or_else(|| peer.short())
    }

    fn connect(&self, peer: SignPk) -> BoxFuture<Result<mycel_net::iroh::endpoint::Connection>> {
        let rt = self.rt.clone();
        Box::pin(async move {
            let rt = rt.upgrade().context("shutting down")?;
            rt.node
                .connect(peer, ALPN_CALL)
                .await
                .map_err(|e| anyhow!("{} can't be reached right now ({e:#})", rt.name_of(&peer)))
        })
    }

    fn note_connection(&self, peer: &SignPk, conn: &mycel_net::iroh::endpoint::Connection) {
        if let Some(rt) = self.rt.upgrade() {
            rt.node.note_connection(*peer, conn);
        }
    }

    fn emit(&self, event: CallEvent) {
        if let Some(rt) = self.rt.upgrade() {
            rt.emit(match event {
                CallEvent::Incoming(call) => Event::CallIncoming { call },
                CallEvent::Updated(call) => Event::CallUpdated { call },
            });
        }
    }
}

fn load_set<T: serde::de::DeserializeOwned + Ord>(store: &DbStore, key: &str) -> Result<BTreeSet<T>> {
    Ok(store.kv_decode::<Vec<T>>(key)?.unwrap_or_default().into_iter().collect())
}

/// A conversation's view, kept up to date entry by entry: a change costs the
/// new entries, not the history (`mycel_kit_chat::ChatState`).
#[derive(Default)]
struct CachedView {
    /// New entries may have arrived (set without waiting for `fold`).
    stale: std::sync::atomic::AtomicBool,
    fold: Mutex<(ChatState, FeedCursor)>,
}

/// What the runtime caches per space to group conversations into logical
/// chats. Updated only when a space changes (`invalidate` marks it dirty;
/// `settle_threads` refreshes it), so lookups are O(1) per space.
#[derive(Default)]
struct Threads {
    spaces: HashMap<SpaceId, SpaceFacts>,
    /// Original direct spaces by (peer, still a member): a logical chat's
    /// aliases. Local consent is checked when reading.
    direct: HashMap<Direct, BTreeSet<SpaceId>>,
    dirty: HashSet<SpaceId>,
}

struct SpaceFacts {
    /// Size of the membership graph the facts were read from.
    ops: usize,
    membership: Membership,
    direct: Option<Direct>,
}

impl Threads {
    fn set(&mut self, space: SpaceId, facts: SpaceFacts) {
        self.unlink(&space);
        if let Some(direct) = facts.direct {
            self.direct.entry(direct).or_default().insert(space);
        }
        self.spaces.insert(space, facts);
    }

    fn remove(&mut self, space: &SpaceId) {
        self.unlink(space);
        self.spaces.remove(space);
    }

    fn unlink(&mut self, space: &SpaceId) {
        if let Some(old) = self.spaces.get(space).and_then(|f| f.direct)
            && let Some(set) = self.direct.get_mut(&old)
        {
            set.remove(space);
            if set.is_empty() {
                self.direct.remove(&old);
            }
        }
    }
}

/// Where a message is in a conversation's histories: (source, index).
fn locate(views: &[Arc<ChatView>], id: &Hash32) -> Option<(usize, usize)> {
    views.iter().enumerate().find_map(|(s, view)| Some((s, view.index_of(id)?)))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

const NOTICES: &str = "notices";
/// The device preference "Show my name to people nearby" (postcard `bool`).
const SHOW_NAME_NEARBY: &str = "show-name-nearby";
/// This device's profile photo (postcard `AttachmentRef`).
const PHOTO: &str = "photo";

/// The chunk-store owner that keeps this device's current profile photo,
/// whatever conversations it is in (each also keeps the ones posted there).
fn photo_owner(me: &SignPk) -> Hash32 {
    Hash32::digest("mycel/v0/profile-photo", &me.0)
}

/// The saved profile photo. An unreadable one is forgotten rather than
/// stopping startup: the photo can be set again.
fn load_photo(store: &DbStore) -> Option<AttachmentRef> {
    store.kv_decode::<AttachmentRef>(PHOTO).unwrap_or_else(|e| {
        eprintln!("mycel: forgetting an unreadable profile photo: {e:#}");
        None
    })
}

/// A JPEG starts with a start-of-image marker and another marker.
fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// The photos people announced, across conversations, chosen like names
/// (`Runtime::learn_profiles`): `photos` holds `None` for a removed photo.
#[derive(Default)]
struct AnnouncedPhotos {
    photos: HashMap<SignPk, Option<AttachmentRef>>,
    versions: HashMap<SignPk, (u64, Hash32)>,
    current: HashMap<SignPk, Hash32>,
}

/// Startup notices last until the user dismisses them (`dismiss_notice`): a
/// phone may start Mycel in the background, where nobody sees this run's
/// banner. Unreadable saved notices are dropped rather than stopping startup.
fn remember_notices(store: &DbStore, new: Vec<Notice>) -> Vec<Notice> {
    let mut all: Vec<Notice> = match store.kv_get(NOTICES) {
        Ok(Some(bytes)) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            eprintln!("mycel: dropping unreadable saved notices: {e}");
            Vec::new()
        }),
        Ok(None) => Vec::new(),
        Err(e) => {
            eprintln!("mycel: couldn't read saved notices: {e:#}");
            Vec::new()
        }
    };
    let before = all.clone();
    for notice in new {
        if let Notice::RecordsSetAside { count } = notice
            && let Some(Notice::RecordsSetAside { count: total }) =
                all.iter_mut().find(|n| matches!(n, Notice::RecordsSetAside { .. }))
        {
            *total += count;
            continue;
        }
        if !all.contains(&notice) {
            all.push(notice);
        }
    }
    if all != before
        && let Err(e) = store_notices(store, &all)
    {
        eprintln!("mycel: couldn't save notices: {e:#}");
    }
    all
}

fn store_notices(store: &DbStore, notices: &[Notice]) -> Result<()> {
    let value = if notices.is_empty() { None } else { Some(serde_json::to_vec(notices)?) };
    store.kv_batch_durable(vec![(NOTICES.into(), value)])
}

/// When each space was first seen here. On the first launch that records it,
/// every space already stored keeps its old ordering (floor 0); so does an
/// unreadable record, which must not stop Mycel from starting.
fn load_first_seen(store: &DbStore, existing: &[SpaceId]) -> Result<HashMap<SpaceId, u64>> {
    match store.kv_decode::<Vec<(SpaceId, u64)>>("first_seen") {
        Ok(Some(list)) => return Ok(list.into_iter().collect()),
        Ok(None) => {}
        Err(e) => eprintln!("mycel: {e:#}; message order falls back to author times"),
    }
    let list: Vec<(SpaceId, u64)> = existing.iter().map(|s| (*s, 0)).collect();
    store.kv_batch_durable(vec![("first_seen".into(), Some(postcard::to_allocvec(&list)?))])?;
    Ok(list.into_iter().collect())
}

// ───────────────────────────── helpers ─────────────────────────────

pub fn hex_id(pk: &SignPk) -> String {
    hex::encode(pk.0)
}

fn parse32(s: &str) -> Result<[u8; 32]> {
    let v = hex::decode(s.trim()).context("invalid id")?;
    v.try_into().map_err(|_| anyhow!("invalid id length"))
}

fn parse_pk(s: &str) -> Result<SignPk> {
    Ok(SignPk(parse32(s)?))
}

fn parse_space(s: &str) -> Result<SpaceId> {
    Ok(Hash32(parse32(s)?))
}

fn parse_hash(s: &str) -> Result<Hash32> {
    Ok(Hash32(parse32(s)?))
}

fn guess_mime(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "weba" => "audio/webm",
        "ogg" | "opus" => "audio/ogg",
        "webm" => "video/webm",
        "wav" => "audio/wav",
        "zip" => "application/zip",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

/// Make a peer-supplied file name safe to use as a single path component:
/// basename only, no separators/drive prefixes/control chars, no leading dots
/// (hidden files like `.zshenv`), bounded length. Security-critical: names
/// come from other people's messages.
pub fn sanitize_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut clean: String =
        base.chars().map(|c| if c.is_alphanumeric() || " .-_()[]+,@&'".contains(c) { c } else { '_' }).collect();
    while clean.starts_with('.') || clean.starts_with(' ') {
        clean.remove(0);
    }
    let clean: String = clean.trim_end_matches([' ', '.']).chars().take(120).collect();
    if clean.is_empty() { "file".into() } else { clean }
}

/// Mark a downloaded file as coming from the internet so macOS Gatekeeper
/// still checks it before anything executes it.
fn quarantine(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let value = format!("0081;{secs:x};Mycel;");
        let _ = xattr::set(path, "com.apple.quarantine", value.as_bytes());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = path;
}

fn role_of(r: Role) -> MemberRole {
    match r {
        Role::Admin => MemberRole::Admin,
        Role::Writer => MemberRole::Member,
        Role::Reader => MemberRole::ReadOnly,
        Role::Relay => MemberRole::Keeper,
    }
}

fn net_mode(m: NetworkMode) -> NetMode {
    match m {
        NetworkMode::Local => NetMode::Local,
        NetworkMode::Lan => NetMode::Lan,
        NetworkMode::Internet => NetMode::Internet,
    }
}

// ───────────────────────────── runtime ─────────────────────────────

impl Runtime {
    pub async fn open(data_dir: impl AsRef<Path>, mode: NetworkMode, name: Option<String>) -> Result<Arc<Runtime>> {
        Self::open_with(RuntimeOptions {
            data_dir: data_dir.as_ref().to_path_buf(),
            mode,
            name,
            default_name: None,
            keeper: false,
            port: 0,
        })
        .await
    }

    pub async fn open_with(opts: RuntimeOptions) -> Result<Arc<Runtime>> {
        Self::open_configured(opts, |_, _| {}).await
    }

    async fn open_configured(
        opts: RuntimeOptions,
        configure: impl FnOnce(SignPk, &mut NodeOptions),
    ) -> Result<Arc<Runtime>> {
        Self::open_inner(opts, false, configure).await
    }

    /// Persist the first native setup choice after provisioning the identity,
    /// before opening the database or starting any discovery or transport.
    /// An existing profile's local-only preference always takes priority.
    pub async fn open_with_initial_mode(opts: RuntimeOptions) -> Result<Arc<Runtime>> {
        anyhow::ensure!(!opts.keeper && opts.mode != NetworkMode::Local, "invalid initial network mode");
        Self::open_inner(opts, true, |_, _| {}).await
    }

    async fn open_inner(
        mut opts: RuntimeOptions,
        initial_choice: bool,
        configure: impl FnOnce(SignPk, &mut NodeOptions),
    ) -> Result<Arc<Runtime>> {
        let dir = opts.data_dir;
        let profile_lock = crate::identity::ProfileLock::acquire(&dir)?;
        anyhow::ensure!(
            !dir.join(".private-metadata-v1").try_exists()?,
            "Unsupported protected profile. Open with a compatible version."
        );
        let identity = crate::identity::load(&dir, &profile_lock)?;
        let keys = Arc::new(identity.keys);
        let mut notices = Vec::new();
        if let Some(kept) = identity.replaced {
            notices.push(Notice::IdentityReplaced { kept_in: kept.display().to_string() });
        }
        // Validate persisted mode before opening any network transport.
        let next_mode = match Self::saved_network_mode(&dir) {
            Ok(None) if initial_choice => {
                let word = if opts.mode == NetworkMode::Lan { "lan" } else { "internet" };
                crate::identity::atomic_write(&dir.join("network-mode"), word.as_bytes(), false)?;
                opts.mode
            }
            Ok(mode) => mode.unwrap_or(opts.mode),
            Err(error) => {
                // Never widen to the internet on a guess, and never refuse to
                // start: local paths only until the user chooses again.
                eprintln!("mycel: {error:#}; using local paths only (lan)");
                if let Err(error) = crate::identity::atomic_write(&dir.join("network-mode"), b"lan", true) {
                    eprintln!("mycel: couldn't repair the saved network mode: {error:#}");
                }
                notices.push(Notice::NetworkModeReset);
                NetworkMode::Lan
            }
        };
        if initial_choice {
            opts.mode = next_mode;
        }
        let store = DbStore::open(dir.join("mycel.redb"))?;
        // Set aside malformed persisted rows before spawning any transport task.
        let (stored_spaces, set_aside) = store.load_spaces()?;
        if set_aside > 0 {
            notices.push(Notice::RecordsSetAside { count: set_aside });
        }
        let notices = remember_notices(&store, notices);

        let stored_name = store.kv_get("name")?.and_then(|b| String::from_utf8(b).ok());
        let name = match (opts.name, stored_name) {
            (Some(n), _) => {
                store.kv_put("name", n.clone().into_bytes());
                n
            }
            (None, Some(n)) => n,
            (None, None) => {
                if opts.keeper {
                    "Keeper".to_string()
                } else {
                    opts.default_name.unwrap_or_default()
                }
            }
        };
        let show_name_nearby = store.kv_decode::<bool>(SHOW_NAME_NEARBY)?.unwrap_or(false);
        let photo = load_photo(&store);
        let awaiting: Arc<Mutex<BTreeMap<SignPk, String>>> = Arc::new(Mutex::new(
            store.kv_decode::<Vec<(SignPk, String)>>("contacts-awaiting")?.unwrap_or_default().into_iter().collect(),
        ));
        let contacts: Arc<Mutex<BTreeMap<SignPk, StoredContact>>> = Arc::new(Mutex::new(
            store
                .kv_decode::<Vec<StoredContact>>("contacts")?
                .unwrap_or_default()
                .into_iter()
                .map(|c| (c.keys.sign_pk, c))
                .collect(),
        ));

        let mut nopts = NodeOptions::new(net_mode(opts.mode), name.clone());
        nopts.show_name_nearby = show_name_nearby;
        // The card served over the network names us only to contacts (and
        // devices whose code we added): names are revealed once codes are
        // exchanged. Everyone else learns it from our `Profile` op once we
        // talk. Codes we share (`profile()`) always carry the name.
        nopts.card_name_to = {
            let (contacts, awaiting) = (contacts.clone(), awaiting.clone());
            Arc::new(move |pk| contacts.lock().contains_key(pk) || awaiting.lock().contains_key(pk))
        };
        nopts.store = Some(store.clone());
        nopts.blob_dir = Some(dir.join("blobs"));
        nopts.custody_path = Some(dir.join("custody.redb"));
        nopts.port = opts.port;
        if opts.mode != NetworkMode::Local {
            // (each link gets the name Node advertises: `Node::set_show_name_nearby`)
            nopts.links = crate::links::device_links(keys.sign_pk(), if show_name_nearby { &name } else { "" });
            nopts.mesh = crate::links::mesh_options();
            if let Some(cfg) = nopts.mesh.as_mut().and_then(|m| m.store_and_forward.as_mut()) {
                // Only a missing preference gets the app default. Never override an
                // explicit opt-out or enable carrying on a damaged preference.
                cfg.carry = match crate::identity::read_optional(&dir.join(CARRIER_PREFERENCE), 3) {
                    Ok(None) => !opts.keeper,
                    Ok(Some(value)) => value == b"yes",
                    Err(_) => false,
                };
            }
        }
        // Which outside services the internet mode uses, and the DHT nodes
        // known when this device last ran (see `upkeep`).
        nopts.services = mycel_net::Services::from_env();
        nopts.services.dht_nodes = store.kv_decode::<Vec<String>>(DHT_NODES)?.unwrap_or_default();
        // MYCEL_IP=0: no Wi-Fi/Ethernet IP at all, links only (to test or
        // demonstrate peer-to-peer Wi-Fi and Bluetooth).
        if std::env::var("MYCEL_IP").is_ok_and(|v| v.trim() == "0") {
            nopts.ip = false;
        }
        // Load application consent before starting the network endpoint.
        let blocked: Arc<Mutex<BTreeSet<SignPk>>> = Arc::new(Mutex::new(load_set(&store, "blocked")?));
        let requests: Arc<Mutex<BTreeMap<SpaceId, SignPk>>> = Arc::new(Mutex::new(
            store.kv_decode::<Vec<(SpaceId, SignPk)>>("requests")?.unwrap_or_default().into_iter().collect(),
        ));
        let hidden: Arc<Mutex<BTreeSet<SpaceId>>> = Arc::new(Mutex::new(load_set(&store, "hidden")?));
        let private_reads = Mutex::new(privacy::PrivateReads::load(&store)?);
        let hidden_messages = Mutex::new(load_set(&store, "hidden_messages")?);
        let arriving: Arc<Mutex<HashSet<SpaceId>>> = Arc::default();
        let (blocked_for_policy, hidden_for_policy) = (blocked.clone(), hidden.clone());
        let (arriving_for_policy, requests_for_policy, request_store) =
            (arriving.clone(), requests.clone(), store.clone());
        let (contacts_for_policy, evicted): (_, Arc<Mutex<Vec<SpaceId>>>) = (contacts.clone(), Arc::default());
        let awaiting_for_policy = awaiting.clone();
        let evicted_by_policy = evicted.clone();
        let arrival_order: Mutex<Vec<SpaceId>> = Mutex::default();
        let keeper = opts.keeper;
        nopts.invite_policy = Arc::new(move |from, space| {
            // Serialize refusal checks and admission with accept/decline.
            let mut requests = requests_for_policy.lock();
            let blocked = blocked_for_policy.lock().contains(from);
            let hidden = hidden_for_policy.lock().contains(space);
            if blocked || hidden {
                return false;
            }
            if !keeper {
                // Persist provisional consent *before* network membership can
                // be persisted. A crash before the event bridge classifies this
                // invitation must restore a request, never an accepted chat.
                let mut order = arrival_order.lock();
                order.retain(|s| requests.contains_key(s));
                let admission = {
                    // (a contact still awaited is a contact: see `contacts.rs`)
                    let (contacts, awaiting) = (contacts_for_policy.lock(), awaiting_for_policy.lock());
                    let is_contact = |p: &SignPk| contacts.contains_key(p) || awaiting.contains_key(p);
                    admit_request(&requests, &order, is_contact, from, space)
                };
                let evict = match admission {
                    Admission::Refuse => return false,
                    Admission::Admit => None,
                    Admission::AdmitEvicting(victim) => Some(victim),
                };
                if !requests.contains_key(space) {
                    let mut pending = requests.clone();
                    pending.insert(*space, *from);
                    let mut hidden = hidden_for_policy.lock();
                    let mut hidden_next = hidden.clone();
                    let mut writes = Vec::new();
                    // An evicted request is declined (kept, never shown), in
                    // the same transaction that records the new one.
                    if let Some(victim) = evict {
                        pending.remove(&victim);
                        hidden_next.insert(victim);
                        let list: Vec<_> = hidden_next.iter().copied().collect();
                        writes.push(("hidden".to_string(), postcard::to_allocvec(&list).ok()));
                    }
                    let list: Vec<_> = pending.iter().map(|(a, b)| (*a, *b)).collect();
                    writes.push(("requests".to_string(), postcard::to_allocvec(&list).ok()));
                    if writes.iter().any(|(_, v)| v.is_none()) || request_store.kv_batch_durable(writes).is_err() {
                        return false;
                    }
                    *requests = pending;
                    *hidden = hidden_next;
                    order.push(*space);
                    if let Some(victim) = evict {
                        evicted_by_policy.lock().push(victim);
                    }
                }
                arriving_for_policy.lock().insert(*space);
            }
            true
        });
        let (requests_for_blobs, arriving_for_blobs, hidden_for_blobs) =
            (requests.clone(), arriving.clone(), hidden.clone());
        nopts.blob_push_policy = Arc::new(move |_peer, space| {
            let arriving = arriving_for_blobs.lock().contains(&space);
            let pending = requests_for_blobs.lock().contains_key(&space);
            let hidden = hidden_for_blobs.lock().contains(&space);
            keeper || (!arriving && !pending && !hidden)
        });
        let hints: BTreeMap<SignPk, Vec<String>> =
            store.kv_decode::<Vec<(SignPk, Vec<String>)>>("hints")?.unwrap_or_default().into_iter().collect();
        nopts.accept_relay_invites = opts.keeper;
        if opts.keeper {
            nopts.keeper_budget = Some(keeper::service_budget(&stored_spaces)?);
        }
        // Live calls share the endpoint (and so every path). Keepers relay
        // ciphertext only: no calls.
        let (call_tx, call_rx) = tokio::sync::mpsc::unbounded_channel();
        let (history_tx, history_rx) = tokio::sync::mpsc::unbounded_channel();
        if !opts.keeper {
            nopts
                .extra_protocols
                .push(ExtraProtocol { alpn: device_link::replication::ALPN_HISTORY.to_vec(), incoming: history_tx });
            nopts.extra_protocols.push(ExtraProtocol { alpn: ALPN_CALL.to_vec(), incoming: call_tx });
        }
        let engine =
            mycel_rules::RulesEngine::load(CHAT_RULES_WASM).map_err(|e| anyhow!("chat rules failed to load: {e:?}"))?;
        nopts.feed_validator = Some(Arc::new(WasmRules(engine)));
        configure(keys.sign_pk(), &mut nopts);
        let resources = resources::Preferences::load(&dir);
        let relay_available = nopts.mesh.as_ref().is_some_and(|mesh| mesh.relay);
        if let Some(mesh) = nopts.mesh.as_mut() {
            mesh.relay &= resources.relay;
        }
        nopts.cache_budget = resources.budget();
        let node = Node::spawn(keys.clone(), nopts).await?;
        // Files held for others (docs/TRUST.md §7c): contacts before
        // strangers, nothing from blocked devices; and contacts are who we
        // ask to hold a file for a member we can't reach.
        {
            let (known, refused) = (contacts.clone(), blocked.clone());
            node.set_cache_policy(Arc::new(move |pk| {
                if refused.lock().contains(pk) {
                    mycel_net::chunks::CacheTier::Refuse
                } else if known.lock().contains_key(pk) {
                    mycel_net::chunks::CacheTier::Contact
                } else {
                    mycel_net::chunks::CacheTier::Stranger
                }
            }));
            let known = contacts.clone();
            node.set_replica_candidates(Arc::new(move || known.lock().keys().copied().collect()));
            // With the internet, holders are announced and looked up on
            // the Mainline DHT, through the DHT node this device already
            // runs for its records. Never in the local modes (they don't
            // touch the internet), nor with the DHT switched off.
            if let Some(holders) = node.dht_holders() {
                node.set_holders(Arc::new(holders));
            }
        }

        for (space, (ops, envs)) in stored_spaces {
            let Some(genesis) = ops.iter().find(|o| o.id() == space).cloned() else {
                continue;
            };
            let rest: Vec<_> = ops.into_iter().filter(|o| o.id() != space).collect();
            // (its reader keys and keyring: unreadable means "none kept")
            let secrets = store.space_secrets(&space).ok().flatten();
            match Replica::restore_with_secrets(
                keys.clone(),
                genesis,
                rest,
                envs,
                secrets.as_deref(),
                Some(store.clone()),
            ) {
                Ok(r) => {
                    node.insert_replica(r);
                }
                Err(e) => eprintln!("mycel: could not restore space {space}: {e}"),
            }
        }
        let first_seen = load_first_seen(&store, &node.space_ids())?;

        let (events, _) = broadcast::channel(1024);
        let health_events = events.clone();
        store.on_health_change(Arc::new(move || {
            let _ = health_events.send(Event::NoticesChanged);
        }));
        let me = keys.sign_pk();
        let default_keeper = keeper::KeeperPlan::load(&store)?;
        let self_chat_id = store.kv_decode::<SpaceId>(SELF_CHAT)?;
        let rt = Arc::new_cyclic(|weak| Runtime {
            data_dir: dir,
            _profile_lock: profile_lock,
            keys,
            node,
            store,
            events,
            name: Mutex::new(name),
            photo: Mutex::new(photo),
            contacts,
            awaiting,
            card_fetches: Default::default(),
            this: weak.clone(),
            mode: opts.mode,
            next_mode: Mutex::new(next_mode),
            keeper: opts.keeper,
            carrier_settings: Mutex::new(()),
            resources: Mutex::new(resources),
            relay_available,
            text_send_lock: Mutex::new(()),
            default_keeper: Mutex::new(default_keeper),
            views: Mutex::default(),
            threads: Mutex::default(),
            threads_settle: Mutex::new(()),
            first_seen: Mutex::new(first_seen),
            alerts: Mutex::default(),
            direct_chat_creation: Mutex::new(()),
            self_chat_id: Mutex::new(self_chat_id),
            device_link_lock: Mutex::new(()),
            linked_outgoing: broadcast::channel(64).0,
            linked_cache: Mutex::default(),
            group_invites: Mutex::default(),
            reserved_rooms: Mutex::new(None),
            continuation_people_cache: Mutex::default(),
            call_wake_receipts: Mutex::new(()),
            announced: Mutex::default(),
            announced_versions: Mutex::default(),
            announced_current: Mutex::default(),
            announced_photos: Mutex::default(),
            requests,
            arriving,
            hidden,
            hidden_messages,
            private_reads,
            downloads: Default::default(),
            blocked,
            hints: Mutex::new(hints),
            calls: CallManager::new(Arc::new(RuntimeCallHost { me, rt: weak.clone() })),
            notices: Mutex::new(notices),
            evicted,
            #[cfg(test)]
            history_reads: Default::default(),
        });
        if !rt.keeper {
            rt.calls.serve(call_rx);
            rt.serve_history(history_rx);
            if let Err(error) = rt.publish_previous_continuations() {
                eprintln!("mycel: private chat receipt upgrade will retry on next launch: {error}");
            }
            rt.admit_pending_device_requests();
        }
        for (pk, addrs) in rt.hints.lock().iter() {
            let addrs: Vec<std::net::SocketAddr> = addrs.iter().filter_map(|a| a.parse().ok()).collect();
            rt.node.add_peer_hints(*pk, &addrs);
        }
        // warm caches (also learns everyone's announced names)
        for s in rt.node.space_ids() {
            let _ = rt.view(&s);
        }
        rt.threads.lock().dirty.extend(rt.node.space_ids());
        if !rt.keeper {
            rt.retain_legacy_read_evidence()?;
            rt.seed_alerts();
        }
        tokio::spawn(bridge(Arc::downgrade(&rt), rt.node.subscribe()));
        tokio::spawn(upkeep(Arc::downgrade(&rt)));
        rt.fetch_awaited_cards();
        rt.use_reader_keys_where_taking_part();
        // catch up with everyone right away
        for s in rt.node.space_ids() {
            rt.node.changed(s);
        }
        Ok(rt)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Send an app event with conversation and call IDs projected onto their
    /// logical chat (O(1): cached thread index), followed by any alerts the
    /// chat layer decides it deserves.
    fn emit(&self, e: Event) {
        let canonical = |id: String| parse_space(&id).map(|space| self.logical_id(&space)).unwrap_or(id);
        let e = match e {
            Event::ConversationUpdated { conversation } => {
                Event::ConversationUpdated { conversation: canonical(conversation) }
            }
            Event::ConversationAdded { conversation } => {
                Event::ConversationAdded { conversation: canonical(conversation) }
            }
            Event::Typing { conversation, peer } => Event::Typing { conversation: canonical(conversation), peer },
            Event::CallIncoming { call } => Event::CallIncoming { call: self.logical_call(call) },
            Event::CallUpdated { call } => Event::CallUpdated { call: self.logical_call(call) },
            other => other,
        };
        let alerts = if self.keeper { Vec::new() } else { self.alerts_for(&e) };
        let _ = self.events.send(e);
        for alert in alerts {
            let _ = self.events.send(alert);
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Problems the user should know about (see [`Notice`]).
    pub fn notices(&self) -> Vec<Notice> {
        let mut notices = self.notices.lock().clone();
        if let Some(error) = self.store.failure() {
            notices.push(Notice::StorageFailing { error });
        }
        notices
    }

    /// The user has seen `notice`: stop reporting it, across restarts too.
    /// A failing disk can't be dismissed; it clears when saving works again.
    pub fn dismiss_notice(&self, notice: Notice) -> Result<()> {
        let kept = {
            let mut notices = self.notices.lock();
            let before = notices.len();
            notices.retain(|n| *n != notice);
            if notices.len() == before {
                return Ok(());
            }
            notices.clone()
        };
        self.emit(Event::NoticesChanged);
        store_notices(&self.store, &kept)
    }

    pub fn node(&self) -> &Node {
        &self.node
    }

    pub fn is_keeper(&self) -> bool {
        self.keeper
    }

    /// Durability barrier used when the host enters the background.
    pub fn flush(&self) -> Result<()> {
        self.store.flush()
    }

    pub async fn shutdown(&self) -> Result<()> {
        self.calls.shutdown().await;
        self.node.shutdown().await?;
        self.store.close()?;
        Ok(())
    }

    // ───────────── identity & contacts (more in `contacts.rs`) ─────────────

    pub fn set_name(&self, name: String) -> Result<Profile> {
        let name = name.trim().chars().take(64).collect::<String>();
        if name.is_empty() {
            bail!("name can't be empty");
        }
        *self.name.lock() = name.clone();
        self.store.kv_put("name", name.clone().into_bytes());
        // The contact card's name; advertised nearby only if the user chose
        // that (`set_show_name_nearby`).
        self.node.set_name(&name);
        // Tell every conversation we take part in. Not unanswered message
        // requests, arriving or hidden ones: accepting a request introduces
        // us there with the name we have then (`introduction`).
        for space in self.profile_spaces() {
            let _ = self.post(space, ChatOp::Profile { name: name.clone() });
        }
        Ok(self.profile())
    }

    /// Whether everyone nearby, not only contacts, sees this device's name.
    pub fn show_name_nearby(&self) -> NearbyNamePreference {
        NearbyNamePreference { show_name_nearby: self.node.shows_name_nearby() }
    }

    /// "Show my name to people nearby" (off by default). Off, the nearby
    /// advertisements (LAN, peer-to-peer Wi-Fi, Bluetooth, other interfaces)
    /// carry only this device's key, and the contact card served over the
    /// network has an empty name except for contacts. People it gives its
    /// contact code still get its name. A device preference, like
    /// `set_carrier`.
    pub fn set_show_name_nearby(&self, show: bool) -> Result<NearbyNamePreference> {
        self.store.kv_batch_durable(vec![(SHOW_NAME_NEARBY.into(), Some(postcard::to_allocvec(&show)?))])?;
        self.node.set_show_name_nearby(show);
        Ok(self.show_name_nearby())
    }

    /// Set this device's profile photo (`None` removes it), then announce it
    /// in every conversation it can write in, like `set_name`; new
    /// conversations get it with the name. `path` is a JPEG of at most
    /// 256 KB: the apps crop it to 512 × 512 and strip its metadata first.
    pub async fn set_photo(&self, path: Option<String>) -> Result<Profile> {
        if self.keeper {
            bail!("a keeper has no profile photo");
        }
        self.store.check_writable()?;
        let photo = match path {
            Some(raw) => Some(self.seal_photo(&raw).await?),
            None => None,
        };
        let owner = photo_owner(&self.keys.sign_pk());
        let saved = photo.as_ref().map(postcard::to_allocvec).transpose()?;
        if let Err(error) = self.store.kv_batch_durable(vec![(PHOTO.into(), saved)]) {
            if let (Some(new), Some(store)) = (&photo, self.node.chunk_store()) {
                store.unpin(&new.blob, &owner);
            }
            return Err(error);
        }
        let old = std::mem::replace(&mut *self.photo.lock(), photo.clone());
        // The conversations an old photo was posted to keep their copy.
        if let (Some(old), Some(store)) = (old, self.node.chunk_store())
            && photo.as_ref().is_none_or(|p| p.blob != old.blob)
        {
            store.unpin(&old.blob, &owner);
        }
        for space in self.profile_spaces() {
            if let Some(p) = &photo
                && let Err(error) = self.node.add_file(space, p.blob, Vec::new()).await
            {
                eprintln!("mycel: profile photo not shared with {space}: {error:#}");
                continue;
            }
            let _ = self.post(space, ChatOp::Photo { photo: photo.clone() });
        }
        Ok(self.profile())
    }

    /// Check and seal a profile photo into the chunk store, kept for this
    /// device. What was checked is what is sealed: a copy read once.
    async fn seal_photo(&self, raw: &str) -> Result<AttachmentRef> {
        let path = crate::files::local_path(raw);
        let meta = tokio::fs::metadata(&path).await.map_err(|e| crate::files::read_error(&path, e))?;
        if !meta.is_file() {
            bail!("{} isn't a regular file", path.display());
        }
        if meta.len() > mycel_kit_chat::MAX_PHOTO {
            bail!("The photo is too large: it can be at most 256 KB");
        }
        let bytes = tokio::fs::read(&path).await.map_err(|e| crate::files::read_error(&path, e))?;
        if bytes.len() as u64 > mycel_kit_chat::MAX_PHOTO {
            bail!("The photo is too large: it can be at most 256 KB");
        }
        if !is_jpeg(&bytes) {
            bail!("The photo must be a JPEG");
        }
        let name = "photo.jpg".to_string();
        let staged = self.new_upload_path(&name)?;
        let result = async {
            tokio::fs::write(&staged, &bytes).await?;
            let owner = photo_owner(&self.keys.sign_pk());
            self.encrypt_attachment(owner, None, &staged, name, raw, false).await
        }
        .await;
        if let Some(dir) = staged.parent() {
            let _ = tokio::fs::remove_dir_all(dir).await;
        }
        let photo = result?;
        anyhow::ensure!(mycel_kit_chat::photo_ok(&photo), "The photo must be a JPEG of at most 256 KB");
        Ok(photo)
    }

    /// The conversations this device introduces itself in (name and photo):
    /// those it can write in, except message requests not yet accepted.
    fn profile_spaces(&self) -> Vec<SpaceId> {
        self.node
            .space_ids()
            .into_iter()
            .filter(|space| {
                self.my_role(space).is_some_and(Role::can_write)
                    && !self.requests.lock().contains_key(space)
                    && !self.arriving.lock().contains(space)
                    && !self.hidden.lock().contains(space)
            })
            .collect()
    }

    /// The ops that introduce this device in a conversation: its name and
    /// its photo, whichever it has. Call [`Runtime::share_photo`] for the
    /// conversation once its members are in.
    fn introduction(&self) -> Vec<ChatOp> {
        let mut ops = Vec::new();
        let name = self.name.lock().clone();
        if !name.is_empty() {
            ops.push(ChatOp::Profile { name });
        }
        if let Some(photo) = self.photo.lock().clone() {
            ops.push(ChatOp::Photo { photo: Some(photo) });
        }
        ops
    }

    /// Keep this device's photo for `space`, like an attachment posted
    /// there, and send it to the members in the background (when there is a
    /// Tokio runtime; otherwise they fetch it when they want it).
    fn share_photo(&self, space: SpaceId) {
        let Some(photo) = self.photo.lock().clone() else { return };
        let Some(store) = self.node.chunk_store() else { return };
        store.pin(photo.blob, space);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let (rt, root) = (self.this.clone(), photo.blob);
            handle.spawn(async move {
                let Some(rt) = rt.upgrade() else { return };
                if let Err(error) = rt.node.add_file(space, root, Vec::new()).await {
                    eprintln!("mycel: profile photo not sent to {space} yet: {error:#}");
                }
            });
        }
    }

    /// Someone's profile photo: this device's own, or the one they announced
    /// most recently in a conversation shared with this device.
    pub(super) fn photo_of(&self, pk: &SignPk) -> Option<Attachment> {
        let photo = if *pk == self.keys.sign_pk() {
            self.photo.lock().clone()
        } else {
            self.announced_photos.lock().photos.get(pk).cloned().flatten()
        };
        photo.map(|p| self.attachment_view(&p))
    }

    /// The API's view of an attachment (or a profile photo): fetch it with
    /// `fetch_attachment(blob)` until `local_path` is set.
    fn attachment_view(&self, a: &AttachmentRef) -> Attachment {
        Attachment {
            blob: a.blob.to_string(),
            name: sanitize_file_name(&a.name),
            mime: a.mime.clone(),
            size: a.size,
            local_path: self.file_path(a).filter(|p| p.exists()).map(|p| p.to_string_lossy().into_owned()),
            public: a.chunked_mode() == Some(true),
        }
    }

    /// The devices that might relay for us: contacts, then everyone else in
    /// our conversations (keepers included: an always-on device is the
    /// likeliest to be reachable).
    fn offer_relay_candidates(&self) {
        let Some(mesh) = self.node.mesh() else { return };
        let me = self.keys.sign_pk();
        let mut list: Vec<SignPk> = self.contacts.lock().keys().copied().collect();
        for space in self.node.space_ids() {
            if let Ok(members) = self.node.with_space(&space, |r| r.members()) {
                list.extend(members.into_iter().map(|(k, _)| k.sign_pk));
            }
        }
        let mut seen = HashSet::new();
        list.retain(|k| *k != me && seen.insert(*k));
        mesh.set_relay_candidates(list);
    }

    pub fn nearby(&self) -> Vec<NearbyPeer> {
        self.nearby_from_peers(self.node.peers())
    }

    fn nearby_from_peers(&self, peers: HashMap<SignPk, PeerState>) -> Vec<NearbyPeer> {
        let mut out: Vec<NearbyPeer> = peers
            .into_iter()
            .filter(|(_, p)| p.is_directly_discovered())
            .map(|(pk, p)| NearbyPeer {
                id: hex_id(&pk),
                name: self.nearby_name_of(&pk, p.name.as_deref()),
                is_contact: self.is_contact(&pk),
            })
            .collect();
        out.sort_by_key(|p| p.name.to_lowercase());
        out
    }

    pub fn carrier_status(&self) -> mycel_net::mesh::dtn::CarrierStatus {
        self.node.mesh().map(|mesh| mesh.carrier_status()).unwrap_or_default()
    }

    /// This is a device preference; backups and account migrations do not transfer it.
    pub fn set_carrier(&self, enabled: bool) -> Result<mycel_net::mesh::dtn::CarrierStatus> {
        let _settings = self.carrier_settings.lock();
        let mesh = self.node.mesh().context("nearby carriage is unavailable")?;
        anyhow::ensure!(!enabled || mesh.carrier_status().available, "carrier storage is unavailable");
        crate::identity::atomic_write(
            &self.data_dir.join(CARRIER_PREFERENCE),
            if enabled { b"yes" } else { b"no" },
            true,
        )?;
        mesh.set_carrier(enabled)?;
        Ok(mesh.carrier_status())
    }

    pub fn internet_allowed(&self) -> bool {
        self.mode == NetworkMode::Internet && *self.next_mode.lock() == NetworkMode::Internet
    }

    pub fn network_status(&self) -> NetworkStatus {
        let peers = self.node.peers();
        let me = self.keys.sign_pk();
        let mut paths: Vec<PeerPaths> = peers
            .iter()
            .filter(|(pk, p)| **pk != me && (p.online() || p.via.is_some()))
            .map(|(pk, p)| {
                let mut available: Vec<PathKind> = p.links.iter().copied().collect();
                if p.nearby {
                    available.insert(0, PathKind::Network);
                }
                PeerPaths {
                    id: hex_id(pk),
                    name: self.name_of(pk),
                    online: p.online(),
                    via: p.via,
                    available,
                    mesh: p.mesh.as_ref().map(|m| MeshVia {
                        via: hex_id(&m.via),
                        via_name: m.via_name.clone().unwrap_or_else(|| self.name_of(&m.via)),
                        hops: m.hops,
                        gateway: m.gateway,
                    }),
                }
            })
            .collect();
        paths.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| a.name.cmp(&b.name)));
        NetworkStatus {
            mode: self.mode,
            next_mode: *self.next_mode.lock(),
            online_peers: peers.iter().filter(|(_, p)| p.online()).map(|(pk, _)| hex_id(pk)).collect(),
            nearby_peers: peers.values().filter(|p| p.is_directly_discovered()).count() as u32,
            addresses: self.node.local_addresses(),
            links: self.node.link_status(),
            peers: paths,
            relay: self
                .node
                .mesh()
                .map(|m| {
                    let s = m.relay_status();
                    RelayInfo {
                        relaying: s.relaying,
                        clients: s.clients as u32,
                        relays: s.relays.iter().map(|k| self.name_of(k)).collect(),
                        metered: s.metered,
                    }
                })
                .unwrap_or_default(),
        }
    }

    /// The mode to launch with: the one saved by `set_network_mode`, else
    /// `default`. Hosts read it before opening the runtime (the mode is fixed
    /// while running). A saved mode that can't be read (releases before this
    /// one wrote it non-atomically) means local paths only (`lan`), the most
    /// private choice, never a wider one; `open` then repairs the file and
    /// reports [`Notice::NetworkModeReset`].
    pub fn launch_network_mode(data_dir: &Path, default: NetworkMode) -> NetworkMode {
        match Self::saved_network_mode(data_dir) {
            Ok(mode) => mode.unwrap_or(default),
            Err(error) => {
                eprintln!("mycel: {error:#}; using local paths only (lan)");
                NetworkMode::Lan
            }
        }
    }

    /// The network mode saved by `set_network_mode`, if any; an error if the
    /// saved mode can't be read (see `launch_network_mode`).
    pub fn saved_network_mode(data_dir: &Path) -> Result<Option<NetworkMode>> {
        let Some(bytes) = crate::identity::read_optional(&data_dir.join("network-mode"), 64)? else {
            return Ok(None);
        };
        match std::str::from_utf8(&bytes).context("corrupt saved network mode")?.trim() {
            "lan" => Ok(Some(NetworkMode::Lan)),
            "internet" => Ok(Some(NetworkMode::Internet)),
            _ => bail!("corrupt saved network mode"),
        }
    }

    /// Choose the network mode for the next launch (`lan` = local paths only,
    /// `internet` = also relays). Takes effect after a restart.
    pub fn set_network_mode(&self, mode: NetworkMode) -> Result<NetworkStatus> {
        let word = match mode {
            NetworkMode::Lan => "lan",
            NetworkMode::Internet => "internet",
            NetworkMode::Local => bail!("local mode is for tests"),
        };
        crate::identity::atomic_write(&self.data_dir.join("network-mode"), word.as_bytes(), true)?;
        *self.next_mode.lock() = mode;
        self.emit(Event::NetworkChanged);
        Ok(self.network_status())
    }

    /// Signed Profile names supersede the imported card name. Unsigned radio
    /// discovery is only a fallback when no authenticated name is known.
    fn name_of(&self, pk: &SignPk) -> String {
        self.name_with_fallback(pk, None)
    }

    fn name_with_fallback(&self, pk: &SignPk, signed_name: Option<&String>) -> String {
        if *pk == self.keys.sign_pk() {
            return self.name.lock().clone();
        }
        if let Some(n) = self.known_name(pk) {
            return n;
        }
        if let Some(n) = signed_name.filter(|s| !s.is_empty()) {
            return n.clone();
        }
        if let Some(n) = self.node.peers().get(pk).and_then(|p| p.name.clone()) {
            return n;
        }
        pk.short()
    }

    /// The name someone else is known by here: signed in a conversation
    /// shared with this device, else from the contact store.
    fn known_name(&self, pk: &SignPk) -> Option<String> {
        let announced = self.announced.lock().get(pk).cloned();
        if let Some(n) = announced {
            return Some(n);
        }
        let contact_name = self.contacts.lock().get(pk).map(|c| c.name.clone());
        let contact_name = contact_name.or_else(|| self.awaiting.lock().get(pk).cloned());
        contact_name.filter(|n| !n.is_empty())
    }

    /// What the nearby list calls a device: the name it is known by here,
    /// else the name it advertises, else nothing (the apps say "Someone
    /// nearby"). Never its key: a stranger who hides its name stays nameless.
    fn nearby_name_of(&self, pk: &SignPk, advertised: Option<&str>) -> String {
        self.known_name(pk).or_else(|| advertised.filter(|n| !n.is_empty()).map(str::to_string)).unwrap_or_default()
    }

    // ───────────── messaging ─────────────

    fn my_role(&self, space: &SpaceId) -> Option<Role> {
        self.node.with_space(space, |r| r.my_role()).ok().flatten()
    }

    /// A conversation's current view. Catching up folds only the entries that
    /// arrived since; a late entry that belongs before ones already folded
    /// takes those back first (`ChatState::rewind`), and only one older than
    /// the undo window means folding the whole history again.
    fn view(&self, space: &SpaceId) -> Result<Arc<ChatView>> {
        use std::sync::atomic::Ordering::AcqRel;
        let cached = self
            .views
            .lock()
            .entry(*space)
            .or_insert_with(|| Arc::new(CachedView { stale: true.into(), ..Default::default() }))
            .clone();
        let (view, names) = {
            let mut fold = cached.fold.lock();
            if !cached.stale.swap(false, AcqRel) {
                return Ok(fold.0.view().clone());
            }
            let (state, cursor) = &mut *fold;
            let changes = match self.node.with_space(space, |r| r.feed_changes(&messages_feed(), *cursor)) {
                Ok(changes) => changes,
                Err(e) => {
                    // Not (or no longer) a space here: don't keep an entry.
                    drop(fold);
                    self.views.lock().remove(space);
                    return Err(e);
                }
            };
            let mut names = changes.from < state.len();
            if changes.from == 0 || !state.rewind(changes.from) {
                let all = if changes.from == 0 {
                    changes
                } else {
                    self.node.with_space(space, |r| r.feed_changes(&messages_feed(), FeedCursor::default()))?
                };
                #[cfg(test)]
                self.history_reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                *state = ChatState::default();
                names |= state.apply(&all.items);
                *cursor = all.cursor;
            } else {
                names |= state.apply(&changes.items);
                *cursor = changes.cursor;
            }
            (state.view().clone(), names)
        };
        if names && (self.learn_profiles(&view.profiles) | self.learn_photos(&view.photo_history)) {
            self.emit(Event::ContactsChanged);
            self.emit(Event::NearbyChanged);
            self.emit(Event::NetworkChanged);
        }
        Ok(view)
    }

    #[cfg(test)]
    fn learn_profile_names(&self, items: &[mycel_sync::FeedItem]) -> bool {
        self.learn_profiles(&reduce(items).profiles)
    }

    /// Learn the signed names in one conversation. A later name in the same
    /// history wins even when timestamps tie or the clock moved back; an
    /// older history replayed can't undo a newer rename.
    fn learn_profiles(&self, profiles: &HashMap<SignPk, ProfileHistory>) -> bool {
        // Profiles hold writers' authenticated entries only: the signer can
        // change only its own name, never another peer's contact.
        let mut versions = self.announced_versions.lock();
        let mut current = self.announced_current.lock();
        let mut names = self.announced.lock();
        let mut changed = false;
        for (author, history) in profiles {
            let (version, id) = (history.latest, history.latest.1);
            if current.get(author).is_none()
                || versions.get(author).is_none_or(|previous| version > *previous)
                || current.get(author).is_some_and(|previous| id != *previous && history.ids.contains(previous))
            {
                current.insert(*author, id);
                changed |= names.get(author).is_none_or(|previous| previous != &history.name);
                names.insert(*author, history.name.clone());
            }
            let peak = history.high_water;
            versions.entry(*author).and_modify(|previous| *previous = (*previous).max(peak)).or_insert(peak);
        }
        changed
    }

    /// Learn the signed photos in one conversation, exactly as
    /// `learn_profiles` learns names.
    fn learn_photos(&self, histories: &HashMap<SignPk, PhotoHistory>) -> bool {
        let mut announced = self.announced_photos.lock();
        let AnnouncedPhotos { photos, versions, current } = &mut *announced;
        let mut changed = false;
        for (author, history) in histories {
            let (version, id) = (history.latest, history.latest.1);
            if current.get(author).is_none()
                || versions.get(author).is_none_or(|previous| version > *previous)
                || current.get(author).is_some_and(|previous| id != *previous && history.ids.contains(previous))
            {
                current.insert(*author, id);
                changed |= photos.get(author).is_none_or(|previous| *previous != history.photo);
                photos.insert(*author, history.photo.clone());
            }
            let peak = history.high_water;
            versions.entry(*author).and_modify(|previous| *previous = (*previous).max(peak)).or_insert(peak);
        }
        changed
    }

    fn invalidate(&self, space: &SpaceId) {
        if let Some(cached) = self.views.lock().get(space) {
            cached.stale.store(true, std::sync::atomic::Ordering::Release);
        }
        // Reclassified lazily, from the (re)reduced view and, only if a
        // membership op arrived, the membership graph.
        self.threads.lock().dirty.insert(*space);
    }

    /// A local change: drop the cached view now, then sync + notify.
    fn touch(&self, space: SpaceId) {
        self.invalidate(&space);
        self.node.changed(space);
    }

    fn post(&self, space: SpaceId, op: ChatOp) -> Result<Hash32> {
        // Don't sign what can't be saved: a peer could hold it while we lose it.
        self.store.check_writable()?;
        let (_, env) = self.node.with_space(&space, |r| r.append(messages_feed(), op.encode()))??;
        self.touch(space);
        Ok(env.id())
    }

    fn require_member(&self, space: &SpaceId) -> Result<Role> {
        if self.blocked_direct(space) {
            bail!("Unblock this person to send messages");
        }
        if self.requests.lock().contains_key(space) {
            bail!("accept this message request before replying");
        }
        match self.my_role(space) {
            Some(r) if r.can_write() => Ok(r),
            Some(_) => bail!("you can't post in this conversation"),
            None => bail!("you're no longer a member of this conversation"),
        }
    }

    fn require_admin(&self, space: &SpaceId) -> Result<()> {
        anyhow::ensure!(!self.is_self_chat(space), "Your personal chat stays private");
        match self.my_role(space) {
            Some(Role::Admin) => Ok(()),
            _ => bail!("only admins can do that"),
        }
    }

    fn summary(&self, space: &SpaceId) -> Result<ConversationSummary> {
        if self.arriving.lock().contains(space) {
            bail!("unknown conversation");
        }
        let me = self.keys.sign_pk();
        let view = self.view(space)?;
        let (members, my_role, private_room) =
            self.node.with_space(space, |r| (r.members(), r.my_role(), Self::has_private_roster(r)))?;
        let mut members: Vec<Member> = members
            .into_iter()
            .map(|(k, role)| Member {
                photo: if role == Role::Relay { None } else { self.photo_of(&k.sign_pk) },
                id: hex_id(&k.sign_pk),
                name: if role == Role::Relay {
                    format!("{} (keeper)", self.name_of(&k.sign_pk))
                } else {
                    self.name_of(&k.sign_pk)
                },
                role: role_of(role),
                is_me: k.sign_pk == me,
            })
            .collect();
        members.sort_by_key(|m| (!m.is_me, m.name.to_lowercase()));
        let people: Vec<&Member> = members.iter().filter(|m| !m.is_me && m.role != MemberRole::Keeper).collect();
        let self_chat = self.is_self_chat(space);
        let title = match &view.title {
            _ if self_chat => "Message yourself".to_owned(),
            Some(t) => t.clone(),
            None if people.is_empty() => "Just you".to_string(),
            None => people.iter().map(|m| m.name.clone()).collect::<Vec<_>>().join(", "),
        };
        let last = {
            let hidden = self.hidden_messages.lock();
            view.messages.iter().rposition(|m| !m.deleted && !hidden.contains(&(*space, m.id)))
        };
        let last = last.map(|i| self.message_view(space, &view, &view.messages[i], &HashSet::new()));
        let unread = self.unread_in(space, &view);
        // (take the lock once: two guards in one expression would deadlock)
        let inviter = self.requests.lock().get(space).copied();
        let direct = self_chat || view.direct || (view.title.is_none() && people.len() == 1);
        Ok(ConversationSummary {
            linked_copy: false,
            id: space.to_string(),
            aliases: vec![space.to_string()],
            thread_key: space.to_string(),
            title,
            direct,
            can_invite_by_code: !self.keeper
                && !direct
                && !private_room
                && inviter.is_none()
                && my_role == Some(Role::Admin)
                && !self.reserved_private_room(*space)?,
            self_chat,
            members,
            last_message: last,
            unread,
            active: my_role.is_some(),
            my_role: my_role.map(role_of),
            request: inviter.is_some(),
            invited_by: inviter.as_ref().map(hex_id),
        })
    }

    fn message_view(
        &self,
        space: &SpaceId,
        view: &ChatView,
        m: &mycel_kit_chat::Message,
        _hint: &HashSet<SignPk>,
    ) -> MessageView {
        let me = self.keys.sign_pk();
        let is_mine = m.author == me;
        let delivery = if is_mine { self.delivery(space, view, m) } else { Delivery::Delivered };
        let (display_body, mentions) = mentions::display(&m.body);
        MessageView {
            linked_copy: false,
            display_body,
            mentions,
            id: m.id.to_string(),
            conversation: space.to_string(),
            author: hex_id(&m.author),
            author_name: self.name_of(&m.author),
            sent_at: m.ts_ms,
            body: m.body.clone(),
            reply_to: m.reply_to.map(|r| r.to_string()),
            edited: m.edited,
            deleted: m.deleted,
            attachments: m.attachments.iter().map(|a| self.attachment_view(a)).collect(),
            reactions: m
                .reactions
                .iter()
                .map(|(emoji, by)| Reaction { emoji: emoji.clone(), by: by.iter().map(hex_id).collect() })
                .collect(),
            is_mine,
            delivery,
        }
    }

    fn delivery_evidence(
        &self,
        space: &SpaceId,
        view: &ChatView,
        m: &mycel_kit_chat::Message,
    ) -> Result<(BTreeMap<SignPk, Delivery>, bool)> {
        let me = self.keys.sign_pk();
        let (audience, holders) = self.node.with_space(space, |r| {
            let readers = r.original_readers(&m.id);
            let audience = match self.continuation_people(r) {
                Some(scope) => scope.audience(r, &m.id, me, readers),
                None => readers.into_iter().filter(|pk| *pk != me).map(|pk| (pk, vec![pk])).collect(),
            };
            (audience, r.holders(&m.id))
        })?;
        let idx = view.index_of(&m.id).context("unknown message")?;
        let privacy = self.private_reads.lock();
        let by_person = audience
            .into_iter()
            .map(|(owner, devices)| {
                let evidence = if devices.iter().any(|pk| privacy.read_by(space, pk, idx, view)) {
                    Delivery::Read
                } else if devices.iter().any(|pk| holders.contains(pk)) {
                    Delivery::Delivered
                } else {
                    Delivery::Local
                };
                (owner, evidence)
            })
            .collect();
        Ok((by_person, !holders.is_empty()))
    }

    fn delivery(&self, space: &SpaceId, view: &ChatView, m: &mycel_kit_chat::Message) -> Delivery {
        if self.is_self_chat(space) {
            // The local profile is the only intended recipient.
            return Delivery::Delivered;
        }
        let Ok((people, sent)) = self.delivery_evidence(space, view, m) else { return Delivery::Local };
        match people.values().min() {
            Some(Delivery::Read) => Delivery::Read,
            Some(Delivery::Delivered) => Delivery::Delivered,
            _ if sent => Delivery::Sent,
            _ => Delivery::Local,
        }
    }

    pub fn message_delivery_details(&self, id: ConversationId, message: MessageId) -> Result<MessageDeliveryDetails> {
        let hash = parse_hash(&message)?;
        let (spaces, views) = self.timeline(&parse_space(&id)?)?;
        let (s, i) = locate(&views, &hash).context("unknown message")?;
        let space = spaces[s];
        let view = &views[s];
        let m = &view.messages[i];
        anyhow::ensure!(
            m.author == self.keys.sign_pk() && !self.hidden_messages.lock().contains(&(space, hash)),
            "Delivery details are available for your own visible messages"
        );
        let (people, _) = self.delivery_evidence(&space, view, m)?;
        let scope = self.node.with_space(&space, |r| self.continuation_people(r))?;
        let mut recipients = people
            .into_iter()
            .map(|(pk, delivery)| RecipientDelivery {
                name: self.name_with_fallback(&pk, scope.as_ref().and_then(|s| s.names.get(&pk))),
                delivery,
            })
            .collect::<Vec<_>>();
        recipients.sort_by_key(|r| r.name.to_lowercase());
        Ok(MessageDeliveryDetails { recipients })
    }

    pub fn conversations(&self) -> Vec<ConversationSummary> {
        let mut out: Vec<ConversationSummary> = self
            .logical_threads()
            .iter()
            .filter(|spaces| !spaces.first().is_some_and(|s| self.blocked_direct(s)))
            .filter_map(|spaces| self.logical_summary(spaces).ok())
            .collect();
        out.sort_by_key(|c| std::cmp::Reverse(c.last_message.as_ref().map_or(0, |m| m.sent_at)));
        out
    }

    pub fn conversation(&self, id: ConversationId) -> Result<ConversationSummary> {
        let space = parse_space(&id)?;
        if self.blocked_direct(&space) {
            bail!("This person is blocked");
        }
        self.logical_summary(&self.conversation_spaces(&space))
    }

    /// Every conversation this device lists (not spaces it only keeps for
    /// others, nor declined ones), each as its spaces, lowest id first. O(N)
    /// over cached facts: no message history is read.
    fn logical_threads(&self) -> Vec<Vec<SpaceId>> {
        let ids = self.node.space_ids();
        self.settle_threads_with(&ids);
        let kept: HashSet<SpaceId> = {
            let threads = self.threads.lock();
            ids.iter()
                .filter(|s| threads.spaces.get(s).is_some_and(|f| f.membership.my_role == Some(Role::Relay)))
                .copied()
                .collect()
        };
        let mut listed = HashSet::new();
        let mut out = Vec::new();
        for space in ids {
            if kept.contains(&space) || self.hidden.lock().contains(&space) {
                continue;
            }
            let spaces = self.conversation_spaces(&space);
            if listed.insert(spaces[0]) {
                out.push(spaces);
            }
        }
        out
    }

    /// Bring the cached facts of changed spaces up to date. O(changed
    /// spaces): each is reclassified from its cached view and, only if its
    /// membership graph grew, from the graph. Never reads message history.
    fn settle_threads(&self) {
        let _serial = self.threads_settle.lock();
        let dirty: Vec<SpaceId> = self.threads.lock().dirty.drain().collect();
        for space in dirty {
            self.refresh_thread(space);
        }
    }

    /// `settle_threads`, after queueing any of `spaces` not indexed yet.
    fn settle_threads_with(&self, spaces: &[SpaceId]) {
        {
            let mut threads = self.threads.lock();
            let missing: Vec<SpaceId> = spaces.iter().filter(|s| !threads.spaces.contains_key(s)).copied().collect();
            threads.dirty.extend(missing);
        }
        self.settle_threads();
    }

    fn refresh_thread(&self, space: SpaceId) {
        let me = self.keys.sign_pk();
        let known = self.threads.lock().spaces.get(&space).map(|f| f.ops);
        let read = self.node.with_space(&space, |r| {
            let ops = r.graph().len();
            (ops, (known != Some(ops)).then(|| Membership::of(r.graph(), &me)))
        });
        let Ok((ops, fresh)) = read else {
            self.threads.lock().remove(&space);
            return;
        };
        self.note_first_seen(space);
        let view = self.view(&space).ok();
        let mut threads = self.threads.lock();
        let membership = match fresh {
            Some(membership) => membership,
            None => match threads.spaces.get(&space) {
                Some(facts) => facts.membership.clone(),
                None => {
                    threads.dirty.insert(space);
                    return;
                }
            },
        };
        let direct = view.as_deref().and_then(|v| chat_thread::classify(&me, v, &membership));
        threads.set(space, SpaceFacts { ops, membership, direct });
    }

    fn note_first_seen(&self, space: SpaceId) {
        let mut seen = self.first_seen.lock();
        if seen.contains_key(&space) {
            return;
        }
        seen.insert(space, now_ms());
        let list: Vec<(SpaceId, u64)> = seen.iter().map(|(s, t)| (*s, *t)).collect();
        if let Ok(bytes) = postcard::to_allocvec(&list) {
            self.store.kv_put("first_seen", bytes);
        }
    }

    /// Local consent: message requests, declined and still-arriving spaces
    /// never join a logical chat.
    fn admitted(&self, space: &SpaceId) -> bool {
        !self.hidden.lock().contains(space)
            && !self.arriving.lock().contains(space)
            && !self.requests.lock().contains_key(space)
    }

    /// The logical direct chat `space` belongs to, if any.
    fn direct_of(&self, space: &SpaceId) -> Option<Direct> {
        self.settle_threads_with(std::slice::from_ref(space));
        let direct = self.threads.lock().spaces.get(space)?.direct?;
        self.admitted(space).then_some(direct)
    }

    /// The other person, if `space` is a current direct chat.
    #[cfg(test)]
    fn direct_peer(&self, space: &SpaceId) -> Option<SignPk> {
        self.direct_of(space).filter(|d| d.current).map(|d| d.peer)
    }

    /// The spaces of the logical conversation `space` belongs to, lowest id
    /// first: a direct chat's admitted aliases, otherwise just `space`.
    fn conversation_spaces(&self, space: &SpaceId) -> Vec<SpaceId> {
        let Some(direct) = self.direct_of(space) else { return vec![*space] };
        let aliases: Vec<SpaceId> =
            self.threads.lock().direct.get(&direct).map(|set| set.iter().copied().collect()).unwrap_or_default();
        let spaces: Vec<SpaceId> = aliases.into_iter().filter(|s| self.admitted(s)).collect();
        if spaces.is_empty() { vec![*space] } else { spaces }
    }

    /// A logical conversation's stable local identity
    /// (`ConversationSummary::thread_key`).
    fn thread_key(&self, spaces: &[SpaceId]) -> String {
        match self.direct_of(&spaces[0]) {
            Some(direct) => chat_thread::thread_key(&self.keys.sign_pk(), &direct),
            None => spaces[0].to_string(),
        }
    }

    fn logical_id(&self, space: &SpaceId) -> ConversationId {
        self.conversation_spaces(space)[0].to_string()
    }

    /// Unread messages by others in one space: after my read marker,
    /// neither deleted nor hidden on this device.
    fn unread_in(&self, space: &SpaceId, view: &ChatView) -> u32 {
        let me = self.keys.sign_pk();
        let latest = view.read_upto.get(&me).copied().max(self.private_reads.lock().marker(space, view));
        let start = latest.map_or(0, |i| i + 1).min(view.messages.len());
        let hidden = self.hidden_messages.lock();
        view.messages[start..]
            .iter()
            .filter(|m| m.author != me && !m.deleted && !hidden.contains(&(*space, m.id)))
            .count() as u32
    }

    /// The histories of a logical conversation as merge sources, each
    /// clamped to when this device first saw its space.
    fn sources<'a>(&self, spaces: &[SpaceId], views: &'a [Arc<ChatView>]) -> Vec<Source<'a>> {
        let seen = self.first_seen.lock();
        spaces
            .iter()
            .zip(views)
            .map(|(space, view)| Source { view, floor_ms: seen.get(space).copied().unwrap_or(0) })
            .collect()
    }

    /// The newest visible message of a logical conversation, as (source,
    /// index): O(spaces), no merge.
    fn merged_last(&self, spaces: &[SpaceId], views: &[Arc<ChatView>]) -> Option<(usize, usize)> {
        let sources = self.sources(spaces, views);
        let hidden = self.hidden_messages.lock();
        chat_thread::last(&sources, |s, m| !m.deleted && !hidden.contains(&(spaces[s], m.id)))
    }

    fn logical_summary(&self, spaces: &[SpaceId]) -> Result<ConversationSummary> {
        let mut result = self.summary(&spaces[0])?;
        result.aliases = spaces.iter().map(ToString::to_string).collect();
        result.thread_key = self.thread_key(spaces);
        if spaces.len() == 1 {
            return Ok(result);
        }
        result.can_invite_by_code = false;
        let views = spaces.iter().map(|s| self.view(s)).collect::<Result<Vec<_>>>()?;
        for (space, view) in spaces[1..].iter().zip(&views[1..]) {
            result.unread = result.unread.saturating_add(self.unread_in(space, view));
        }
        // A logical chat can post if one of its spaces can. Grant only the
        // writer UI capability: admin operations keep each space's own role.
        let writable_alias = {
            let threads = self.threads.lock();
            spaces[1..]
                .iter()
                .any(|s| threads.spaces.get(s).is_some_and(|f| f.membership.my_role.is_some_and(Role::can_write)))
        };
        if result.my_role == Some(MemberRole::ReadOnly) && writable_alias {
            result.my_role = Some(MemberRole::Member);
        }
        result.last_message = self
            .merged_last(spaces, &views)
            .map(|(s, i)| self.message_view(&spaces[s], &views[s], &views[s].messages[i], &HashSet::new()));
        Ok(result)
    }

    fn message_space(&self, space: &SpaceId, target: &Hash32) -> Result<SpaceId> {
        for source in self.conversation_spaces(space) {
            if self.view(&source)?.index_of(target).is_some() {
                return Ok(source);
            }
        }
        bail!("unknown message")
    }

    /// Where a conversation posts and calls: a direct chat's canonical space
    /// (the same on both devices, `chat_thread::canonical_space`), otherwise
    /// the conversation itself. Permission is checked by the caller.
    fn posting_space(&self, space: &SpaceId) -> SpaceId {
        let spaces = self.conversation_spaces(space);
        let Some(direct) = self.direct_of(&spaces[0]) else { return spaces[0] };
        let threads = self.threads.lock();
        let aliases = spaces.iter().filter_map(|s| Some((*s, &threads.spaces.get(s)?.membership)));
        chat_thread::canonical_space(&self.keys.sign_pk(), &direct.peer, aliases).unwrap_or(spaces[0])
    }

    fn logical_call(&self, mut call: CallInfo) -> CallInfo {
        if let Ok(space) = parse_space(&call.conversation) {
            call.conversation = self.logical_id(&space);
        }
        call
    }

    fn existing_direct_conversation(&self, peer: SignPk) -> Option<ConversationSummary> {
        // A stable choice on every device once all spaces have synchronized.
        // Legacy duplicates remain intact so their message history is never
        // discarded by starting another chat.
        self.settle_threads_with(&self.node.space_ids());
        let direct = Direct { peer, current: true };
        let aliases: Vec<SpaceId> =
            self.threads.lock().direct.get(&direct).map(|set| set.iter().copied().collect()).unwrap_or_default();
        let spaces: Vec<SpaceId> = aliases.into_iter().filter(|s| self.admitted(s)).collect();
        let writable = {
            let threads = self.threads.lock();
            spaces
                .iter()
                .any(|s| threads.spaces.get(s).is_some_and(|f| f.membership.my_role.is_some_and(Role::can_write)))
        };
        if !writable {
            return None;
        }
        self.logical_summary(&spaces).ok()
    }

    fn is_self_chat(&self, space: &SpaceId) -> bool {
        self.self_chat_id.lock().as_ref() == Some(space)
    }

    /// Open the one personal chat for this profile. Its identity is local metadata,
    /// never inferred from a title, a peer's name or the size of a former group.
    pub fn self_chat(&self) -> Result<ConversationSummary> {
        let mut id = self.self_chat_id.lock();
        if let Some(space) = *id {
            drop(id);
            let chat = self.summary(&space)?;
            anyhow::ensure!(chat.members.len() == 1 && chat.members[0].is_me && chat.active, "Invalid personal chat");
            return Ok(chat);
        }
        self.store.check_writable()?;
        let (space, _) = self.node.create_space()?;
        // Hold the same lock read by keeper reconciliation until the new space
        // is marked private. No peer, invitation or shared profile is needed.
        self.store.kv_batch_durable(vec![(SELF_CHAT.into(), Some(postcard::to_allocvec(&space)?))])?;
        *id = Some(space);
        drop(id);
        self.use_reader_keys(&space);
        self.touch(space);
        self.emit(Event::ConversationAdded { conversation: space.to_string() });
        self.summary(&space)
    }

    pub fn create_conversation(&self, title: Option<String>, members: Vec<PeerId>) -> Result<ConversationSummary> {
        let keys: Vec<MemberKeys> = members.iter().map(|m| self.contact_keys(m)).collect::<Result<_>>()?;
        self.create_with(title, keys)
    }

    fn create_with(&self, title: Option<String>, keys: Vec<MemberKeys>) -> Result<ConversationSummary> {
        let title = title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        let direct = title.is_none() && keys.len() == 1;
        if direct && self.blocked.lock().contains(&keys[0].sign_pk) {
            bail!("Unblock this person to start a chat");
        }
        let _creation_guard = direct.then(|| self.direct_chat_creation.lock());
        if direct && let Some(existing) = self.existing_direct_conversation(keys[0].sign_pk) {
            return Ok(existing);
        }
        self.store.check_writable()?;
        let (space, _) = self.node.create_space()?;
        self.use_reader_keys(&space);
        let introduction = self.introduction();
        self.node.with_space(&space, |r| -> Result<()> {
            for k in &keys {
                r.add_member(k.clone(), Role::Writer)?;
            }
            r.append(messages_feed(), ChatOp::Meta { title: title.clone(), direct }.encode())?;
            for op in &introduction {
                r.append(messages_feed(), op.encode())?;
            }
            Ok(())
        })??;
        self.share_photo(space);
        self.touch(space);
        if let Err(error) = self.reconcile_keeper(space) {
            eprintln!("mycel: automatic keeper invitation pending: {error:#}");
        }
        self.emit(Event::ConversationAdded { conversation: space.to_string() });
        self.logical_summary(&self.conversation_spaces(&space))
    }

    /// Up to `limit` visible messages (oldest → newest): the newest ones, or
    /// with `before`, the newest older than that message. Costs the page, not
    /// the history: a cursor reaches any depth.
    pub fn messages(
        &self,
        id: ConversationId,
        limit: Option<u32>,
        before: Option<MessageId>,
    ) -> Result<Vec<MessageView>> {
        let (spaces, views) = self.timeline(&parse_space(&id)?)?;
        let sources = self.sources(&spaces, &views);
        let anchor = before.map(|b| parse_hash(&b)).transpose()?.and_then(|b| locate(&views, &b));
        let hidden = self.hidden_messages.lock();
        let visible = |&(s, i): &(usize, usize)| !hidden.contains(&(spaces[s], views[s].messages[i].id));
        // Hidden rows don't shrink pages or keep the UI from older history.
        let mut page: Vec<_> = chat_thread::newest_first(&sources, anchor)
            .filter(visible)
            .take(limit.unwrap_or(200).min(10_000) as usize)
            .collect();
        drop(hidden);
        page.reverse();
        Ok(page
            .into_iter()
            .map(|(s, i)| self.message_view(&spaces[s], &views[s], &views[s].messages[i], &HashSet::new()))
            .collect())
    }

    /// The visible messages around one (it included, unless hidden here):
    /// up to `before` older and `after` newer, and whether more exist on
    /// either side. For opening a conversation at a search hit or a quoted
    /// message, at any depth, for the cost of the window.
    pub fn messages_around(
        &self,
        id: ConversationId,
        message: MessageId,
        before: Option<u32>,
        after: Option<u32>,
    ) -> Result<MessageWindow> {
        let (spaces, views) = self.timeline(&parse_space(&id)?)?;
        let sources = self.sources(&spaces, &views);
        let anchor = locate(&views, &parse_hash(&message)?).context("unknown message")?;
        let (before, after) = (before.unwrap_or(25).min(10_000) as usize, after.unwrap_or(25).min(10_000) as usize);
        let hidden = self.hidden_messages.lock();
        let visible = |&(s, i): &(usize, usize)| !hidden.contains(&(spaces[s], views[s].messages[i].id));
        let mut earlier: Vec<_> =
            chat_thread::newest_first(&sources, Some(anchor)).filter(visible).take(before + 1).collect();
        let mut later: Vec<_> = chat_thread::oldest_first(&sources, anchor).filter(visible).take(after + 1).collect();
        let shown = visible(&anchor);
        drop(hidden);
        let has_earlier = earlier.len() > before;
        let has_later = later.len() > after;
        earlier.truncate(before);
        later.truncate(after);
        earlier.reverse();
        let window = earlier.into_iter().chain(shown.then_some(anchor)).chain(later);
        Ok(MessageWindow {
            messages: window
                .map(|(s, i)| self.message_view(&spaces[s], &views[s], &views[s].messages[i], &HashSet::new()))
                .collect(),
            has_earlier,
            has_later,
        })
    }

    /// A logical conversation's spaces and their current views.
    fn timeline(&self, space: &SpaceId) -> Result<(Vec<SpaceId>, Vec<Arc<ChatView>>)> {
        if self.blocked_direct(space) {
            bail!("This person is blocked");
        }
        let spaces = self.conversation_spaces(space);
        let views = spaces.iter().map(|s| self.view(s)).collect::<Result<Vec<_>>>()?;
        Ok((spaces, views))
    }

    /// A logical conversation's merged timeline (`chat_thread::merge`).
    #[cfg(test)]
    fn message_entries(&self, space: &SpaceId) -> Result<Vec<(SpaceId, Arc<ChatView>, usize)>> {
        let spaces = self.conversation_spaces(space);
        let views = spaces.iter().map(|s| self.view(s)).collect::<Result<Vec<_>>>()?;
        let order = chat_thread::merge(&self.sources(&spaces, &views));
        Ok(order.into_iter().map(|(s, i)| (spaces[s], views[s].clone(), i)).collect())
    }

    /// Search the entire locally synchronized history, newest match first.
    pub fn search_messages(&self, id: ConversationId, query: String, limit: Option<u32>) -> Result<Vec<MessageView>> {
        let terms: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let (spaces, views) = self.timeline(&parse_space(&id)?)?;
        let sources = self.sources(&spaces, &views);
        let hidden = self.hidden_messages.lock();
        let hits: Vec<_> = chat_thread::newest_first(&sources, None)
            .filter(|&(s, i)| {
                let m = &views[s].messages[i];
                !m.deleted && !hidden.contains(&(spaces[s], m.id))
            })
            .filter(|&(s, i)| {
                let m = &views[s].messages[i];
                let content = std::iter::once(m.body.as_str())
                    .chain(m.attachments.iter().map(|a| a.name.as_str()))
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase();
                terms.iter().all(|term| content.contains(term))
            })
            .take(limit.unwrap_or(100).min(1_000) as usize)
            .collect();
        drop(hidden);
        Ok(hits
            .into_iter()
            .map(|(s, i)| self.message_view(&spaces[s], &views[s], &views[s].messages[i], &HashSet::new()))
            .collect())
    }

    /// Idempotent text handoff from a companion that may lose the phone's reply.
    /// The account and exact request content are checked on every attempt.
    pub fn send_text_once(
        &self,
        id: String,
        body: String,
        request_id: String,
        expected_profile: String,
    ) -> Result<(Hash32, bool)> {
        anyhow::ensure!(
            parse_pk(&expected_profile)? == self.keys.sign_pk(),
            "This reply belongs to a different Mycel profile."
        );
        anyhow::ensure!(
            request_id.len() == 36
                && request_id
                    .bytes()
                    .enumerate()
                    .all(|(i, b)| { if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() } }),
            "Invalid send request ID."
        );
        anyhow::ensure!(!body.trim().is_empty() && body.len() <= 4096, "Reply must be between 1 and 4096 bytes.");
        let requested = parse_space(&id)?;
        let fingerprint = Hash32::digest(
            "mycel/v1/text-send-request",
            &postcard::to_allocvec(&(self.keys.sign_pk(), requested, &body))?,
        );
        let slot = format!("text-send-v1/{}", request_id.to_ascii_lowercase());
        let _serial = self.text_send_lock.lock();
        if let Some((recorded, envelope)) = self.store.kv_decode::<(Hash32, Hash32)>(&slot)? {
            anyhow::ensure!(fingerprint == recorded, "This send request already belongs to another reply.");
            return Ok((envelope, false));
        }
        let space = self.posting_space(&requested);
        self.require_member(&space)?;
        let id = self.commit_text_once(space, body, &slot, fingerprint, |_| Ok(()))?;
        Ok((id, true))
    }

    // The caller serializes receipt lookup and append under text_send_lock.
    // Validate any delegation against the same locked graph used for writing.
    fn commit_text_once(
        &self,
        space: SpaceId,
        body: String,
        slot: &str,
        fingerprint: Hash32,
        check: impl FnOnce(&Replica) -> Result<()>,
    ) -> Result<Hash32> {
        self.store.check_writable()?;
        let op = ChatOp::Text { body, reply_to: None, attachments: Vec::new() };
        let (_, envelope) = self.node.with_space(&space, |r| -> Result<_> {
            check(r)?;
            Ok(r.append_with_commit(messages_feed(), op.encode(), |space, env| {
                self.store.record_text_send(space, env, slot, fingerprint).map_err(|e| format!("{e:#}"))
            })?)
        })??;
        self.touch(space);
        Ok(envelope.id())
    }

    pub async fn send_message(
        &self,
        id: ConversationId,
        body: String,
        reply_to: Option<MessageId>,
        attachments: Vec<String>,
    ) -> Result<MessageView> {
        self.send_message_with(id, body, reply_to, attachments, Vec::new()).await
    }

    /// [`Runtime::send_message`], sending those of `attachments` that are
    /// also listed in `public` as public files: sealed by their content, so
    /// the same file is stored and fetched once wherever it is sent, and
    /// findable by anyone who has it (docs/TRUST.md §7c).
    pub async fn send_message_with(
        &self,
        id: ConversationId,
        body: String,
        reply_to: Option<MessageId>,
        attachments: Vec<String>,
        public: Vec<String>,
    ) -> Result<MessageView> {
        let requested = parse_space(&id)?;
        let reply_to = reply_to.map(|r| parse_hash(&r)).transpose()?;
        let space = match reply_to {
            Some(target) => self.message_space(&requested, &target)?,
            None => self.posting_space(&requested),
        };
        self.require_member(&space)?;
        if body.trim().is_empty() && attachments.is_empty() {
            bail!("message is empty");
        }
        let mut refs = Vec::new();
        for path in &attachments {
            refs.push(self.upload(space, path, !self.is_self_chat(&space) && public.contains(path)).await?);
        }
        let msg_id = self.post(space, ChatOp::Text { body, reply_to, attachments: refs })?;
        // Files the HTTP UI staged under uploads/ are now in files/; drop the staging copies.
        let uploads = self.data_dir.join("uploads").canonicalize().ok();
        for raw in &attachments {
            if let (Some(root), Ok(p)) = (&uploads, crate::files::local_path(raw).canonicalize())
                && let Some(dir) = p.parent().filter(|d| d.starts_with(root) && d != root)
            {
                let _ = tokio::fs::remove_dir_all(dir).await;
            }
        }
        let view = self.view(&space)?;
        let m = &view.messages[view.index_of(&msg_id).context("message was rejected")?];
        Ok(self.message_view(&space, &view, m, &HashSet::new()))
    }

    /// A throttled progress reporter emitting `TransferProgress` events,
    /// with the speed over the last [`RATE_WINDOW`].
    fn progress(&self, direction: TransferDirection, id: String) -> mycel_net::Progress {
        let events = self.events.clone();
        let samples: Mutex<std::collections::VecDeque<(Instant, u64)>> = Mutex::new(Default::default());
        Arc::new(move |done, total| {
            let now = Instant::now();
            let rate = {
                let mut s = samples.lock();
                if done < total && s.back().is_some_and(|&(t, _)| now.duration_since(t) < PROGRESS_EVERY) {
                    return;
                }
                sample_rate(&mut s, now, done)
            };
            let _ = events.send(Event::TransferProgress { direction, id: id.clone(), done, total, rate });
        })
    }

    /// A fresh path under `uploads/` for a file the UI hands us as bytes
    /// (browser uploads, pasted images). Its folder is created.
    pub fn new_upload_path(&self, name: &str) -> Result<PathBuf> {
        let dir = self.data_dir.join("uploads").join(format!("{:016x}", mycel_crypto::random_u64()));
        std::fs::create_dir_all(&dir)?;
        Ok(dir.join(sanitize_file_name(name)))
    }

    /// Save bytes (e.g. a pasted image) as an attachable file; returns its path.
    pub async fn stage_upload(&self, name: &str, data: &[u8]) -> Result<String> {
        let path = self.new_upload_path(name)?;
        tokio::fs::write(&path, data).await?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// Encrypt one attachment into the chunk store (streaming, any size) and
    /// keep a plaintext copy in `files/<blob>/`. Folders and macOS packages
    /// (`.app`, `.pages`, `.key`, `.rtfd`, …) are sent as a `.zip`.
    async fn upload(&self, space: SpaceId, raw: &str, public: bool) -> Result<AttachmentRef> {
        let path = crate::files::local_path(raw);
        if let Some(forwarded) = self.forwarded(space, &path).await {
            return Ok(forwarded);
        }
        let meta = tokio::fs::metadata(&path).await.map_err(|e| crate::files::read_error(&path, e))?;
        if meta.is_dir() {
            let base = sanitize_file_name(&path.file_name().unwrap_or_default().to_string_lossy());
            let name = format!("{base}.zip");
            let dir = self.data_dir.join("uploads").join(format!(".zip-{:016x}", mycel_crypto::random_u64()));
            let out = dir.join(&name);
            let (src, dst) = (path.clone(), out.clone());
            let zipped = tokio::task::spawn_blocking(move || crate::files::zip_dir(&src, &dst))
                .await?
                .with_context(|| format!("couldn't zip the folder {}", path.display()));
            let res = match zipped {
                Ok(()) => self.encrypt_attachment(space, Some(space), &out, name, raw, public).await,
                Err(e) => Err(e),
            };
            let _ = tokio::fs::remove_dir_all(&dir).await;
            return res;
        }
        if !meta.is_file() {
            bail!("{} isn't a regular file", path.display());
        }
        let name = sanitize_file_name(&path.file_name().unwrap_or_default().to_string_lossy());
        self.encrypt_attachment(space, Some(space), &path, name, raw, public).await
    }

    /// Seal `src` into the chunk store, kept for `owner`, and keep a
    /// plaintext copy; with `space`, it also belongs to that conversation
    /// and is sent on to its members (`Node::add_file`).
    async fn encrypt_attachment(
        &self,
        owner: Hash32,
        space: Option<SpaceId>,
        src: &Path,
        name: String,
        id: &str,
        public: bool,
    ) -> Result<AttachmentRef> {
        let size = tokio::fs::metadata(src).await.map_err(|e| crate::files::read_error(src, e))?.len();
        // room for the sealed pieces plus our plaintext copy
        mycel_net::ensure_free_space(&self.data_dir, mycel_crypto::sealed_len(size) + size)?;
        let store = self.node.chunk_store().context("blob storage disabled")?;
        let files = self.data_dir.join("files");
        let incoming = files.join(format!(".incoming-{:016x}", mycel_crypto::random_u64()));
        let progress = self.progress(TransferDirection::Upload, id.to_string());
        let job = {
            let (src, copy, progress) = (src.to_path_buf(), incoming.join(&name), progress.clone());
            tokio::task::spawn_blocking(move || {
                // No holders are named in the file: it would show the
                // conversation which devices we know.
                crate::files::seal_chunked(&src, &copy, &store, public, &[], owner, |done| progress(done, size))
            })
        };
        // Kept for the conversation and sent on by the push policy; if a
        // member can't be reached, contacts are asked to hold it.
        let res = match job.await {
            Ok(Ok(sealed)) => match space {
                Some(space) => self.node.add_file(space, sealed.root, Vec::new()).await.map(|()| sealed),
                None => Ok(sealed),
            },
            Ok(Err(e)) => Err(e),
            Err(e) => Err(e.into()),
        };
        let sealed = match res {
            Ok(v) => v,
            Err(e) => {
                let _ = tokio::fs::remove_dir_all(&incoming).await;
                return Err(e);
            }
        };
        if public {
            // a public file is found with whoever has it
            self.node.announce_file(sealed.root);
        }
        progress(sealed.len, sealed.len);
        // our decrypted copy: files/<blob>/<name>
        if tokio::fs::rename(&incoming, files.join(sealed.root.to_string())).await.is_err() {
            let _ = tokio::fs::remove_dir_all(&incoming).await;
        }
        Ok(AttachmentRef::chunked(
            sealed.root,
            sealed.key.0,
            public,
            name.clone(),
            guess_mime(&name).into(),
            sealed.len,
        ))
    }

    /// Forwarding: `path` is our own copy of a chunked attachment
    /// (`files/<blob>/<name>`), unchanged since. It is then the same file
    /// again: the same reference, kept for `space` too and sent on from
    /// the nodes already here, with nothing sealed or stored anew. `None`
    /// for anything else (it is sealed as a new file).
    async fn forwarded(&self, space: SpaceId, path: &Path) -> Option<AttachmentRef> {
        let files = self.data_dir.join("files").canonicalize().ok()?;
        let path = path.canonicalize().ok()?;
        let dir = path.parent()?;
        if dir.parent()? != files {
            return None;
        }
        let blob = parse_hash(dir.file_name()?.to_str()?).ok()?;
        let a = self.node.space_ids().into_iter().find_map(|s| {
            let view = self.view(&s).ok()?;
            view.messages.iter().flat_map(|m| &m.attachments).find(|a| a.blob == blob).cloned()
        })?;
        a.chunked_mode()?;
        if self.file_path(&a)?.canonicalize().ok()? != path {
            return None;
        }
        let store = self.node.chunk_store()?;
        let (key, size) = (SymKey(a.key), a.size);
        let unchanged =
            tokio::task::spawn_blocking(move || crate::files::same_as_chunked(&store, &blob, &key, size, &path)).await;
        if !unchanged.ok()? {
            return None;
        }
        self.node.add_file(space, blob, Vec::new()).await.ok()?;
        Some(a)
    }

    /// Where an attachment's decrypted copy lives. Always inside `files/`.
    fn file_path(&self, a: &AttachmentRef) -> Option<PathBuf> {
        let root = self.data_dir.join("files");
        let path = root.join(a.blob.to_string()).join(sanitize_file_name(&a.name));
        path.starts_with(&root).then_some(path)
    }

    async fn download_attachment(
        &self,
        blob: String,
        hash: Hash32,
        mut paused: tokio::sync::watch::Receiver<bool>,
    ) -> Result<String> {
        // This device's own photo: its plaintext copy is kept.
        let own = self.photo.lock().clone().filter(|p| p.blob == hash);
        if let Some(out) = own.and_then(|p| self.file_path(&p)).filter(|p| p.exists()) {
            return Ok(out.to_string_lossy().into_owned());
        }
        // find the attachment (and its key) in our conversations: in a
        // message, or someone's current profile photo
        let mut found = None;
        for space in self.node.space_ids() {
            if let Ok(view) = self.view(&space)
                && let Some(a) = view
                    .messages
                    .iter()
                    .flat_map(|m| &m.attachments)
                    .chain(view.photos.values())
                    .find(|a| a.blob == hash)
            {
                found = Some((space, a.clone()));
                break;
            }
        }
        let (space, a) = found.context("unknown attachment")?;
        // Consent applies even to already-cached files. Do not require current
        // membership: accepted history remains available after leaving a chat.
        if self.requests.lock().contains_key(&space) {
            bail!("accept this message request before downloading attachments");
        }
        if self.blocked_direct(&space) || self.arriving.lock().contains(&space) || self.hidden.lock().contains(&space) {
            bail!("This conversation is unavailable for downloads");
        }
        let out = self.file_path(&a).context("no file path")?;
        if out.exists() {
            return Ok(out.to_string_lossy().into_owned());
        }
        let progress = self.progress(TransferDirection::Download, blob.clone());
        let dir = out.parent().context("no file path")?.to_path_buf();
        // Decrypt next to the final name, then rename: a half-written file
        // never shows up as the attachment.
        let tmp = dir.join(format!(".{:016x}.part", mycel_crypto::random_u64()));
        let job = if let Some(public) = a.chunked_mode() {
            // every node into the chunk store (from members, then from
            // whoever else holds it), then decrypt from there
            tokio::select! {
                biased;
                _ = paused.wait_for(|v| *v) => bail!("Download paused"),
                result = self.node.fetch_file(space, hash, a.size, Some(SymKey(a.key)), progress.clone()) => result?,
            };
            mycel_net::ensure_free_space(&self.data_dir, a.size)?;
            tokio::fs::create_dir_all(&dir).await?;
            if public {
                self.node.announce_file(hash);
            }
            let store = self.node.chunk_store().context("blob storage disabled")?;
            let (tmp, key, size) = (tmp.clone(), SymKey(a.key), a.size);
            tokio::task::spawn_blocking(move || crate::files::open_chunked(&store, &hash, &key, size, &tmp))
        } else {
            // the older format: one blob, held by the conversation's members
            let blob_path = tokio::select! {
                biased;
                _ = paused.wait_for(|v| *v) => bail!("Download paused"),
                result = self.node.fetch_blob_with_progress(space, hash, progress.clone()) => result?,
            };
            let sealed = tokio::fs::metadata(&blob_path).await?.len();
            mycel_net::ensure_free_space(&self.data_dir, sealed)?;
            tokio::fs::create_dir_all(&dir).await?;
            progress(sealed, sealed);
            let (tmp, key, nonce) = (tmp.clone(), SymKey(a.key), a.nonce);
            tokio::task::spawn_blocking(move || crate::files::open_file(&blob_path, &tmp, &key, &nonce, ATTACHMENT_AAD))
        };
        let res = match job.await {
            Ok(r) => r,
            Err(e) => Err(e.into()),
        };
        if let Err(e) = res {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e);
        }
        if *paused.borrow() {
            let _ = tokio::fs::remove_file(&tmp).await;
            bail!("Download paused");
        }
        if let Err(e) = tokio::fs::rename(&tmp, &out).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e.into());
        }
        quarantine(&out);
        self.emit(Event::BlobReady { blob });
        self.emit(Event::ConversationUpdated { conversation: space.to_string() });
        Ok(out.to_string_lossy().into_owned())
    }

    fn own_message(&self, space: &SpaceId, msg: &str) -> Result<Hash32> {
        let id = parse_hash(msg)?;
        let view = self.view(space)?;
        let m = &view.messages[view.index_of(&id).context("unknown message")?];
        if m.author != self.keys.sign_pk() {
            bail!("you can only change your own messages");
        }
        Ok(id)
    }

    pub fn edit_message(&self, id: ConversationId, message: MessageId, body: String) -> Result<()> {
        let space = self.message_space(&parse_space(&id)?, &parse_hash(&message)?)?;
        self.require_member(&space)?;
        let target = self.own_message(&space, &message)?;
        self.post(space, ChatOp::Edit { target, body })?;
        Ok(())
    }

    pub fn delete_message(&self, id: ConversationId, message: MessageId) -> Result<()> {
        let space = self.message_space(&parse_space(&id)?, &parse_hash(&message)?)?;
        self.require_member(&space)?;
        let target = self.own_message(&space, &message)?;
        self.post(space, ChatOp::Delete { target })?;
        Ok(())
    }

    /// Hide a message only on this device, including messages by other people.
    pub fn delete_message_local(&self, id: ConversationId, message: MessageId) -> Result<()> {
        self.set_message_hidden(id, message, true)
    }

    pub fn restore_message_local(&self, id: ConversationId, message: MessageId) -> Result<()> {
        self.set_message_hidden(id, message, false)
    }

    fn set_message_hidden(&self, id: ConversationId, message: MessageId, hide: bool) -> Result<()> {
        let target = parse_hash(&message)?;
        let space = self.message_space(&parse_space(&id)?, &target)?;
        let view = self.view(&space)?;
        if view.index_of(&target).is_none() {
            bail!("unknown message");
        }
        let mut hidden = self.hidden_messages.lock();
        let mut next = hidden.clone();
        let changed = if hide { next.insert((space, target)) } else { next.remove(&(space, target)) };
        if changed {
            self.store.kv_batch_durable(vec![(
                "hidden_messages".into(),
                Some(postcard::to_allocvec(&next.iter().copied().collect::<Vec<_>>())?),
            )])?;
            *hidden = next;
        }
        drop(hidden);
        if changed {
            self.emit(Event::ConversationUpdated { conversation: id });
        }
        Ok(())
    }

    pub fn toggle_reaction(&self, id: ConversationId, message: MessageId, emoji: String) -> Result<()> {
        let space = self.message_space(&parse_space(&id)?, &parse_hash(&message)?)?;
        self.require_member(&space)?;
        let target = parse_hash(&message)?;
        let view = self.view(&space)?;
        let m = &view.messages[view.index_of(&target).context("unknown message")?];
        let on = !m.reactions.get(&emoji).is_some_and(|by| by.contains(&self.keys.sign_pk()));
        self.post(space, ChatOp::React { target, emoji, on })?;
        Ok(())
    }

    pub fn mark_read(&self, id: ConversationId) -> Result<()> {
        let space = parse_space(&id)?;
        for source in self.conversation_spaces(&space) {
            self.mark_space_read(&source)?;
        }
        Ok(())
    }

    fn mark_space_read(&self, space: &SpaceId) -> Result<()> {
        if self.blocked_direct(space) {
            return Ok(());
        }
        // No read receipts for message requests: the sender learns nothing
        // until we accept.
        if self.requests.lock().contains_key(space) || self.arriving.lock().contains(space) {
            return Ok(());
        }
        let me = self.keys.sign_pk();
        let view = self.view(space)?;
        let Some((idx, last)) = view.messages.iter().enumerate().rev().find(|(_, m)| m.author != me) else {
            return Ok(());
        };
        let mut privacy = self.private_reads.lock();
        if view.explicit_receipts.get(&me).is_some_and(|index| *index >= idx)
            || privacy.marker(space, &view).is_some_and(|i| i >= idx)
        {
            return Ok(());
        }
        if !privacy.prefs.read_receipts || !self.my_role(space).is_some_and(Role::can_write) {
            privacy.advance(&self.store, space, last.id)?;
            drop(privacy);
            self.emit(Event::ConversationUpdated { conversation: space.to_string() });
            return Ok(());
        }
        drop(privacy);
        self.post(*space, ChatOp::Receipt { up_to: last.id })?;
        Ok(())
    }

    pub fn set_typing(&self, id: ConversationId) -> Result<()> {
        if !self.private_reads.lock().prefs.typing {
            return Ok(());
        }
        let space = self.posting_space(&parse_space(&id)?);
        self.require_member(&space)?;
        self.node.send_ephemeral(space, ChatSignal::Typing.encode())
    }

    // Administration of a logical conversation. A direct chat is the
    // private chat of exactly two people, however many spaces (aliases) it
    // spans, and no action may split it into a group and a chat:
    // - add people: starts a new group with both of you and them (as common
    //   messengers do); the direct chat's history is never shared with them;
    // - rename, or remove the other person: refused;
    // - leave: leaves every alias, all or nothing;
    // - add a keeper: to every alias you administer (keepers aren't people).

    // Call with the replica locked, immediately before adding a reader.
    // Local approval can precede the founder's signed roster on the wire.
    fn require_ordinary_group(&self, r: &Replica) -> Result<()> {
        anyhow::ensure!(
            !Self::has_private_roster(r) && !self.reserved_private_room(r.space_id())?,
            "Both people must approve devices for this private chat"
        );
        Ok(())
    }

    /// Add people to a group. In a direct chat this starts a new group with
    /// both of you and them instead (announced by `conversationAdded`).
    pub fn add_members(&self, id: ConversationId, members: Vec<PeerId>) -> Result<()> {
        let space = parse_space(&id)?;
        let keys: Vec<MemberKeys> = members.iter().map(|m| self.contact_keys(m)).collect::<Result<_>>()?;
        if let Some(direct) = self.direct_of(&space).filter(|d| d.current) {
            self.require_member(&self.posting_space(&space))?;
            let peer = self
                .node
                .with_space(&space, |r| {
                    r.members().into_iter().find(|(k, _)| k.sign_pk == direct.peer).map(|(k, _)| k)
                })?
                .context("they're no longer in this chat")?;
            let mut people = vec![peer];
            people.extend(keys.into_iter().filter(|k| k.sign_pk != direct.peer && k.sign_pk != self.keys.sign_pk()));
            if people.len() > 1 {
                self.create_with(None, people)?;
            }
            return Ok(());
        }
        self.require_admin(&space)?;
        self.node.with_space(&space, |r| -> Result<()> {
            self.require_ordinary_group(r)?;
            for k in keys {
                if !r.is_member(&k.sign_pk) {
                    r.add_member(k, Role::Writer)?;
                }
            }
            Ok(())
        })??;
        self.touch(space);
        Ok(())
    }

    /// Add a keeper to every space of the conversation you administer.
    pub fn add_keeper(&self, id: ConversationId, keeper: PeerId) -> Result<()> {
        let k = self.contact_keys(&keeper)?;
        let spaces: Vec<SpaceId> = self
            .conversation_spaces(&parse_space(&id)?)
            .into_iter()
            .filter(|s| self.my_role(s) == Some(Role::Admin))
            .collect();
        if spaces.is_empty() {
            bail!("only admins can do that");
        }
        for space in spaces {
            self.manual_keeper(space, k.clone())?;
            self.touch(space);
        }
        Ok(())
    }

    /// Remove someone (admins), or leave (anyone, when `member` is yourself).
    /// The other person of a direct chat can't be removed.
    pub fn remove_member(&self, id: ConversationId, member: PeerId) -> Result<()> {
        let space = parse_space(&id)?;
        let pk = parse_pk(&member)?;
        if pk == self.keys.sign_pk() {
            return self.leave_conversation(id);
        }
        if self.direct_of(&space).is_some_and(|d| d.peer == pk) {
            bail!("a direct chat always has both of you");
        }
        // A keeper of a direct chat may be in several of its spaces.
        let mut spaces: Vec<SpaceId> = self
            .conversation_spaces(&space)
            .into_iter()
            .filter(|s| self.node.with_space(s, |r| r.is_member(&pk)).unwrap_or(false))
            .collect();
        if spaces.is_empty() {
            spaces.push(space);
        }
        for s in &spaces {
            self.require_admin(s)?;
        }
        for s in spaces {
            self.node.with_space(&s, |r| r.remove_member(pk))??;
            self.touch(s);
        }
        Ok(())
    }

    /// Leave a conversation: every space of it, so a direct chat can't come
    /// back through an alias still joined. All or nothing: if you're the last
    /// admin of any of them, nothing is left.
    pub fn leave_conversation(&self, id: ConversationId) -> Result<()> {
        let me = self.keys.sign_pk();
        let spaces: Vec<SpaceId> =
            self.conversation_spaces(&parse_space(&id)?).into_iter().filter(|s| self.my_role(s).is_some()).collect();
        if spaces.is_empty() {
            bail!("can't leave: you're not a member of this conversation");
        }
        // The trust layer's rule: someone else must remain an admin.
        let last_admin = |s: &SpaceId| {
            self.node
                .with_space(s, |r| !r.graph().state().members.iter().any(|(pk, m)| *pk != me && m.role.is_admin()))
                .unwrap_or(true)
        };
        if spaces.iter().any(last_admin) {
            bail!("can't leave: you're the last admin (the last admin must remove others or promote someone first)");
        }
        for space in spaces {
            self.node.with_space(&space, |r| r.leave())?.map_err(|e| anyhow!("can't leave: {e}"))?;
            // tell everyone before we stop syncing this space
            self.touch(space);
        }
        Ok(())
    }

    /// Accept a message request: the inviter becomes a contact (with the name
    /// they announced) and we introduce ourselves.
    pub fn accept_request(&self, id: ConversationId) -> Result<ConversationSummary> {
        self.allow_request(id, true)
    }

    /// Allow replies without saving the sender. Link-only clients add a
    /// contact separately, when the user opens and confirms a signed invite.
    pub fn allow_request(&self, id: ConversationId, save_contact: bool) -> Result<ConversationSummary> {
        self.allow_request_if_present(id, save_contact)?.context("not a message request")
    }

    fn allow_request_if_present(&self, id: ConversationId, save_contact: bool) -> Result<Option<ConversationSummary>> {
        let space = parse_space(&id)?;
        let inviter = {
            let mut requests = self.requests.lock();
            let Some(inviter) = requests.get(&space).copied() else { return Ok(None) };
            let list: Vec<_> = requests.iter().filter(|(s, _)| **s != space).map(|(s, p)| (*s, *p)).collect();
            self.store.kv_batch_durable(vec![("requests".into(), Some(postcard::to_allocvec(&list)?))])?;
            requests.remove(&space);
            inviter
        };
        let keys = self
            .node
            .with_space(&space, |r| r.members().into_iter().find(|(k, _)| k.sign_pk == inviter).map(|(k, _)| k))?;
        if save_contact
            && let Some(keys) = keys
            && !self.contacts.lock().contains_key(&inviter)
        {
            self.remember(keys, String::new())?;
        }
        // Accepted: this device now answers, starting with its reader key.
        self.use_reader_keys(&space);
        if self.my_role(&space).is_some_and(Role::can_write) {
            self.share_photo(space);
            for op in self.introduction() {
                self.post(space, op)?;
            }
        }
        self.emit(Event::ConversationUpdated { conversation: id.clone() });
        self.logical_summary(&self.conversation_spaces(&space)).map(Some)
    }

    /// Decline a message request (leave it), optionally blocking the inviter.
    pub fn decline_request(&self, id: ConversationId, block: bool) -> Result<()> {
        let space = parse_space(&id)?;
        // Persist all refusal state atomically before relaxing the pending
        // gate. Keep lock order consistent with the push policy.
        {
            let mut requests = self.requests.lock();
            let inviter = *requests.get(&space).context("not a message request")?;
            let mut hidden = self.hidden.lock();
            let mut blocked = self.blocked.lock();
            let request_list: Vec<_> = requests.iter().filter(|(s, _)| **s != space).map(|(s, p)| (*s, *p)).collect();
            let mut hidden_next = hidden.clone();
            hidden_next.insert(space);
            let mut blocked_next = blocked.clone();
            if block {
                blocked_next.insert(inviter);
            }
            self.store.kv_batch_durable(vec![
                ("requests".into(), Some(postcard::to_allocvec(&request_list)?)),
                ("hidden".into(), Some(postcard::to_allocvec(&hidden_next.iter().copied().collect::<Vec<_>>())?)),
                ("blocked".into(), Some(postcard::to_allocvec(&blocked_next.iter().copied().collect::<Vec<_>>())?)),
            ])?;
            *hidden = hidden_next;
            *blocked = blocked_next;
            requests.remove(&space);
        }
        let _ = self.node.with_space(&space, |r| r.leave());
        self.touch(space);
        self.emit(Event::ConversationUpdated { conversation: id });
        Ok(())
    }

    /// An invitation was admitted (see `invite_policy`): a contact's becomes
    /// a conversation, anyone else's stays a request. Either way it stops
    /// being hidden as arriving, even when storage fails.
    fn classify_arrival(&self, space: SpaceId, from: SignPk) {
        self.leave_evicted_requests();
        self.invalidate(&space);
        if !self.keeper {
            let known = self.is_contact(&from);
            if known {
                let cleared = {
                    let mut requests = self.requests.lock();
                    let list: Vec<_> = requests.iter().filter(|(s, _)| **s != space).map(|(s, p)| (*s, *p)).collect();
                    let result = postcard::to_allocvec(&list)
                        .map_err(anyhow::Error::from)
                        .and_then(|bytes| self.store.kv_batch_durable(vec![("requests".into(), Some(bytes))]));
                    if result.is_ok() {
                        requests.remove(&space);
                    }
                    result.is_ok()
                };
                // Storage failure retains the conservative request: it shows
                // as a request to accept, rather than not at all.
                if cleared {
                    self.use_reader_keys(&space);
                }
                // A contact added us: introduce ourselves right away.
                if cleared && self.my_role(&space).is_some_and(Role::can_write) {
                    self.share_photo(space);
                    for op in self.introduction() {
                        let _ = self.post(space, op);
                    }
                }
            }
            // Stranger requests were persisted by invite_policy before
            // admission. A concurrent accept/decline may already have
            // removed one by the time this event is handled.
        }
        self.arriving.lock().remove(&space);
        let _ = self.admit_linked_request(space);
        self.emit(Event::ConversationAdded { conversation: space.to_string() });
    }

    /// Leave the stranger requests the invite policy declined to make room,
    /// as declining one by hand does.
    fn leave_evicted_requests(&self) {
        let evicted = std::mem::take(&mut *self.evicted.lock());
        for space in evicted {
            if self.node.with_space(&space, |r| r.leave()).is_ok() {
                self.touch(space);
            }
            self.emit(Event::ConversationUpdated { conversation: space.to_string() });
        }
    }

    /// Name a group. A direct chat can't be named: that would turn one of
    /// its spaces into a group and split the chat (start a group instead).
    pub fn rename_conversation(&self, id: ConversationId, title: String) -> Result<()> {
        let space = parse_space(&id)?;
        if self.direct_of(&space).is_some() {
            bail!("a direct chat can't be renamed; start a group to give it a name");
        }
        self.require_admin(&space)?;
        let title = Some(title.trim().to_string()).filter(|t| !t.is_empty());
        self.post(space, ChatOp::Meta { title, direct: false })?;
        Ok(())
    }

    // ───────────── calls ─────────────

    /// The live-call engine (tests swap its audio with `calls().set_audio`).
    pub fn calls(&self) -> &CallManager {
        &self.calls
    }

    /// Whom a call in this conversation rings: everyone else in it.
    fn call_members(&self, space: &SpaceId) -> Result<Vec<SignPk>> {
        if self.blocked_direct(space) {
            bail!("Unblock this person before calling");
        }
        if self.keeper {
            bail!("keepers don't make calls");
        }
        if self.requests.lock().contains_key(space) {
            bail!("accept this message request before calling");
        }
        let me = self.keys.sign_pk();
        let (members, my_role) = self.node.with_space(space, |r| (r.members(), r.my_role()))?;
        if my_role.is_none_or(|r| r == Role::Relay) {
            bail!("you're no longer a member of this conversation");
        }
        let people: Vec<SignPk> = members
            .into_iter()
            .filter(|(k, role)| k.sign_pk != me && *role != Role::Relay)
            .map(|(k, _)| k.sign_pk)
            .collect();
        if people.is_empty() {
            bail!("there's nobody else in this conversation to call");
        }
        Ok(people)
    }

    /// May `peer` ring us about `space`? Both must be current members (not
    /// keepers); it must not be a message request we haven't accepted or a
    /// conversation we declined; and they must not be blocked.
    fn may_call(&self, space: &SpaceId, peer: &SignPk) -> bool {
        if self.keeper
            || self.requests.lock().contains_key(space)
            || self.hidden.lock().contains(space)
            || self.blocked.lock().contains(peer)
        {
            return false;
        }
        self.node
            .with_space(space, |r| {
                r.my_role().is_some_and(|m| m != Role::Relay)
                    && r.members().iter().any(|(k, role)| k.sign_pk == *peer && *role != Role::Relay)
            })
            .unwrap_or(false)
    }

    /// Call a conversation: the other person, or everyone in a group (up to
    /// 8 can be in the call at once). Joins the conversation's call instead
    /// if one is ringing you or going on without you. Returns at once (the
    /// call is `connecting`); watch `callUpdated` for ringing / active /
    /// ended (`unavailable` if nobody can be reached).
    pub async fn start_call(&self, conversation: ConversationId) -> Result<CallInfo> {
        // The space new messages go to: the same on both devices.
        let space = self.posting_space(&parse_space(&conversation)?);
        anyhow::ensure!(!self.is_self_chat(&space), "You cannot call yourself");
        self.calls.start(space).await.map(|call| self.logical_call(call))
    }

    /// Answer a ringing call, or join a `joinable` group call.
    pub async fn accept_call(&self, call: String) -> Result<CallInfo> {
        self.calls.accept(&call).await.map(|call| self.logical_call(call))
    }

    pub fn decline_call(&self, call: String) -> Result<()> {
        self.calls.decline(&call)
    }

    /// Hang up (a group call goes on for the others), or cancel an outgoing
    /// call that hasn't been answered.
    pub fn end_call(&self, call: String) -> Result<()> {
        self.calls.end(&call)
    }

    pub fn set_muted(&self, call: String, muted: bool) -> Result<CallInfo> {
        self.calls.set_muted(&call, muted).map(|call| self.logical_call(call))
    }

    /// Turn our camera on or off in a call (before it's answered too). The
    /// first time, this waits for the user to answer the camera prompt.
    pub async fn set_camera(&self, call: String, on: bool) -> Result<CallInfo> {
        self.calls.set_camera(&call, on).await.map(|call| self.logical_call(call))
    }

    /// The app's video decoder needs a fresh start: keyframes, please.
    pub fn video_keyframe(&self, call: String, source: Option<String>) -> Result<()> {
        self.calls.video_keyframe(&call, source.as_deref())
    }

    /// Encoded video frames for the app to decode and show: every call's
    /// remote video and our self-view (binary layout: `mycel_video::UiFrame`).
    pub fn video_frames(&self) -> tokio::sync::broadcast::Receiver<mycel_video::UiFrame> {
        self.calls.video_frames()
    }

    /// Start a call, with our camera on from the start if `video`.
    pub async fn start_call_with(&self, conversation: ConversationId, video: bool) -> Result<CallInfo> {
        let info = self.start_call(conversation).await?;
        if !video {
            return Ok(info);
        }
        // a denied camera doesn't stop the call: `video.error` says why
        Ok(self
            .set_camera(info.id.clone(), true)
            .await
            .unwrap_or_else(|_| self.call_status().into_iter().find(|c| c.id == info.id).unwrap_or(info)))
    }

    /// Answer a call, with our camera on if `video`.
    pub async fn accept_call_with(&self, call: String, video: bool) -> Result<CallInfo> {
        if video {
            let _ = self.set_camera(call.clone(), true).await;
        }
        self.accept_call(call).await
    }

    /// Live calls, plus ones that ended in the last few seconds.
    pub fn call_status(&self) -> Vec<CallInfo> {
        self.calls.status().into_iter().map(|call| self.logical_call(call)).collect()
    }

    // ───────────── alerts ─────────────
    //
    // The chat layer decides what deserves a private local alert
    // (`mycel_kit_chat::alerts`) and emits app-agnostic `Event::Alert` /
    // `Event::AlertWithdrawn`. A native shell only shows generic sentences,
    // routes taps and suppresses alerts about what's on screen.

    /// The alert thread of what an app shows (a conversation id or any of
    /// its aliases): the shell suppresses and withdraws that thread's alerts
    /// while it's on screen.
    pub fn alert_thread(&self, context: &str) -> Option<String> {
        let space = parse_space(context).ok()?;
        self.node.with_space(&space, |_| ()).ok()?;
        Some(self.thread_key(&self.conversation_spaces(&space)))
    }

    /// What a tapped alert's `target` opens now: the conversation's current
    /// id, or `None` once it's declined, gone or no longer active.
    pub fn alert_route(&self, target: &str) -> Option<ConversationId> {
        let space = parse_space(target).ok()?;
        if self.blocked_direct(&space) {
            return None;
        }
        if self.hidden.lock().contains(&space) || self.arriving.lock().contains(&space) {
            return None;
        }
        let spaces = self.conversation_spaces(&space);
        self.my_role(&spaces[0]).is_some().then(|| spaces[0].to_string())
    }

    /// Alerts an (already projected) app event calls for.
    fn alerts_for(&self, event: &Event) -> Vec<Event> {
        match event {
            Event::ConversationUpdated { conversation } | Event::ConversationAdded { conversation } => {
                parse_space(conversation).map(|space| self.conversation_alerts(&space)).unwrap_or_default()
            }
            Event::CallIncoming { call } | Event::CallUpdated { call } if call.direction == CallDirection::Incoming => {
                let actions = {
                    let mut policy = self.alerts.lock();
                    match event {
                        Event::CallIncoming { .. } if call.state == CallPhase::Ringing => policy.call_ringing(&call.id),
                        Event::CallIncoming { .. } => Vec::new(),
                        _ => {
                            let missed = call.end_reason == Some(CallEndReason::Missed)
                                && matches!(call.state, CallPhase::Ended | CallPhase::Joinable);
                            policy.call_changed(&call.id, call.state == CallPhase::Ringing, missed)
                        }
                    }
                };
                if actions.is_empty() {
                    return Vec::new();
                }
                let thread = match parse_space(&call.conversation) {
                    Ok(space) => self.thread_key(&self.conversation_spaces(&space)),
                    Err(_) => call.conversation.clone(),
                };
                alert_events(actions, &thread, &call.conversation)
            }
            _ => Vec::new(),
        }
    }

    fn conversation_alerts(&self, space: &SpaceId) -> Vec<Event> {
        let spaces = self.conversation_spaces(space);
        let thread = self.thread_key(&spaces);
        let previous: Vec<String> = spaces.iter().map(ToString::to_string).collect();
        let snapshot = self.alert_snapshot(&spaces);
        let actions = {
            let mut policy = self.alerts.lock();
            match snapshot {
                Some(s) => policy.conversation(&s.state(&thread, &previous)),
                None => policy.gone(&thread, &previous),
            }
        };
        alert_events(actions, &thread, &previous[0])
    }

    /// Mark what's here at startup as seen.
    fn seed_alerts(&self) {
        for spaces in self.logical_threads() {
            let thread = self.thread_key(&spaces);
            let previous: Vec<String> = spaces.iter().map(ToString::to_string).collect();
            if let Some(s) = self.alert_snapshot(&spaces) {
                self.alerts.lock().seed(&s.state(&thread, &previous));
            }
        }
    }

    /// What the alert policy needs of a logical conversation: O(spaces +
    /// unread) over cached views, no names or members. `None` once declined
    /// or while still arriving.
    fn alert_snapshot(&self, spaces: &[SpaceId]) -> Option<AlertSnapshot> {
        if spaces.first().is_some_and(|s| self.blocked_direct(s)) {
            return None;
        }
        let canonical = &spaces[0];
        if self.hidden.lock().contains(canonical) || self.arriving.lock().contains(canonical) {
            return None;
        }
        let me = self.keys.sign_pk();
        let views = spaces.iter().map(|s| self.view(s)).collect::<Result<Vec<_>>>().ok()?;
        let latest = self.merged_last(spaces, &views).map(|(s, i)| {
            let m = &views[s].messages[i];
            Latest { id: m.id, mine: m.author == me }
        });
        let unread = spaces.iter().zip(&views).fold(0u32, |n, (s, v)| n.saturating_add(self.unread_in(s, v)));
        let (active, others) = {
            let threads = self.threads.lock();
            let facts = threads.spaces.get(canonical)?;
            (facts.membership.my_role.is_some(), facts.membership.people.keys().filter(|k| **k != me).count())
        };
        let view = &views[0];
        Some(AlertSnapshot {
            latest,
            unread,
            active,
            request: self.requests.lock().contains_key(canonical),
            // as `ConversationSummary::direct`
            direct: view.direct || (view.title.is_none() && others == 1),
        })
    }

    /// Sync every conversation with every member now (pull-to-refresh).
    pub async fn sync_now(&self) {
        for s in self.node.space_ids() {
            self.node.sync_all(s).await;
        }
    }
}

/// What the alert policy sees of a logical conversation.
struct AlertSnapshot {
    latest: Option<Latest>,
    unread: u32,
    active: bool,
    request: bool,
    direct: bool,
}

impl AlertSnapshot {
    fn state<'a>(&self, thread: &'a str, previous: &'a [String]) -> ThreadState<'a> {
        ThreadState {
            thread,
            previous,
            latest: self.latest,
            unread: self.unread,
            active: self.active,
            request: self.request,
            direct: self.direct,
        }
    }
}

/// The chat layer's alert decisions as app-agnostic shell events.
fn alert_events(actions: Vec<alerts::Action>, thread: &str, target: &str) -> Vec<Event> {
    actions
        .into_iter()
        .map(|action| match action {
            alerts::Action::Alert { kind, key } => Event::Alert {
                alert: Alert {
                    kind: match kind {
                        ChatAlert::Message => AlertKind::Message,
                        ChatAlert::MessageRequest => AlertKind::MessageRequest,
                        ChatAlert::GroupInvitation => AlertKind::GroupInvitation,
                        ChatAlert::IncomingCall => AlertKind::IncomingCall,
                        ChatAlert::MissedCall => AlertKind::MissedCall,
                    },
                    thread: thread.into(),
                    key,
                    target: target.into(),
                    // The app rings incoming calls itself while it's in front.
                    foreground: kind != ChatAlert::IncomingCall,
                },
            },
            alerts::Action::WithdrawThread(thread) => Event::AlertWithdrawn { thread, key: None },
            alerts::Action::Withdraw(key) => Event::AlertWithdrawn { thread: thread.into(), key: Some(key) },
        })
        .collect()
}

/// Translate network events into app events (and react to invites).
/// DHT nodes known when the device last ran (`ip:port` strings).
const DHT_NODES: &str = "dht_nodes";
/// How many of them are kept.
const DHT_NODES_KEPT: usize = 32;
const UPKEEP_EVERY: Duration = Duration::from_secs(60);

/// Every minute, while the runtime lives:
/// - tell the mesh which devices might relay for this one when the
///   internet can't dial in to it: contacts first, then the people and
///   keepers in its conversations (each is asked only if its own record
///   says it relays);
/// - remember the DHT nodes it knows, so the next start joins the DHT
///   through them and doesn't depend on the DHT's well-known bootstrap
///   hosts.
async fn upkeep(rt: Weak<Runtime>) {
    let mut saved: Vec<String> = Vec::new();
    loop {
        {
            let Some(rt) = rt.upgrade() else { return };
            for space in rt.node.space_ids() {
                if let Err(error) = rt.reconcile_keeper(space) {
                    eprintln!("mycel: automatic keeper update pending: {error:#}");
                }
            }
            rt.offer_relay_candidates();
            let mut nodes = rt.node.dht_nodes().await;
            nodes.truncate(DHT_NODES_KEPT);
            if !nodes.is_empty()
                && nodes != saved
                && let Ok(bytes) = postcard::to_allocvec(&nodes)
            {
                rt.store.kv_put(DHT_NODES, bytes);
                saved = nodes;
            }
        }
        tokio::time::sleep(UPKEEP_EVERY).await;
    }
}

async fn bridge(rt: Weak<Runtime>, mut rx: broadcast::Receiver<NetEvent>) {
    loop {
        let ev = match rx.recv().await {
            Ok(ev) => ev,
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => return,
        };
        let Some(rt) = rt.upgrade() else { return };
        match ev {
            NetEvent::SpaceChanged { space } => {
                rt.invalidate(&space);
                let _ = rt.admit_linked_request(space);
                let _ = rt.view(&space);
                rt.emit(Event::ConversationUpdated { conversation: space.to_string() });
            }
            NetEvent::SpaceAdded { space, from } => rt.classify_arrival(space, from),
            NetEvent::Ephemeral { space, from, data } => {
                if let Some(ChatSignal::Typing) = ChatSignal::decode(&data) {
                    rt.emit(Event::Typing { conversation: space.to_string(), peer: hex_id(&from) });
                }
            }
            NetEvent::PeersChanged => {
                rt.emit(Event::NearbyChanged);
                rt.emit(Event::NetworkChanged);
                rt.emit(Event::ContactsChanged);
            }
            NetEvent::BlobStored { .. } => {}
        }
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn is<T: Send + Sync>() {}
    is::<Runtime>();
    let _ = HashMap::<u8, u8>::new();
}

/// Add a progress sample (`done` bytes at `now`) and return the speed in
/// bytes per second over the last [`RATE_WINDOW`].
fn sample_rate(s: &mut std::collections::VecDeque<(Instant, u64)>, now: Instant, done: u64) -> u64 {
    if s.back().is_some_and(|&(_, d)| done < d) {
        s.clear(); // restarted from scratch
    }
    // Only samples that moved: completion can be reported more than once (by
    // each source, then after the file is checked and synced, which can take
    // seconds), and a window holding only "all done" samples said 0 B/s for
    // a finished transfer.
    if s.back().is_none_or(|&(_, d)| done > d) {
        s.push_back((now, done));
    }
    while s.len() > 2 && s.front().is_some_and(|&(t, _)| now.duration_since(t) > RATE_WINDOW) {
        s.pop_front();
    }
    let ((t0, d0), (t1, d1)) = (s[0], s[s.len() - 1]);
    let secs = t1.duration_since(t0).as_secs_f64();
    if secs > 0.0 { ((d1 - d0) as f64 / secs) as u64 } else { 0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn notices_last_until_dismissed() {
        use super::*;
        let path =
            std::env::temp_dir().join(format!("mycel-notices-{}.redb", hex::encode(mycel_crypto::random::<16>())));
        let store = DbStore::open(&path).unwrap();
        let first = remember_notices(&store, vec![Notice::NetworkModeReset, Notice::RecordsSetAside { count: 2 }]);
        assert_eq!(first, vec![Notice::NetworkModeReset, Notice::RecordsSetAside { count: 2 }]);
        // A later start that sees nothing new still reports them, and adds
        // newly set-aside records to the same notice.
        let again = remember_notices(&store, vec![Notice::NetworkModeReset, Notice::RecordsSetAside { count: 3 }]);
        assert_eq!(again, vec![Notice::NetworkModeReset, Notice::RecordsSetAside { count: 5 }]);
        store_notices(&store, &[Notice::RecordsSetAside { count: 5 }]).unwrap();
        assert_eq!(remember_notices(&store, vec![]), vec![Notice::RecordsSetAside { count: 5 }]);
        store_notices(&store, &[]).unwrap();
        assert!(remember_notices(&store, vec![]).is_empty());
        drop(store);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn signed_profile_clock_rollback_keeps_new_name_after_stale_snapshot_replay() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("mycel-name-clock-{}", mycel_crypto::random_u64()));
        let runtime = Runtime::open(&dir, NetworkMode::Local, Some("Clock test".into())).await.unwrap();
        let peer = DeviceKeys::generate().sign_pk();
        let profile = |timestamp: u64, id: u8, name: &str| mycel_sync::FeedItem {
            id: Hash32([id; 32]),
            author: peer,
            author_role: Role::Writer,
            ts_ms: timestamp,
            deps: vec![],
            body: ChatOp::Profile { name: name.into() }.encode(),
        };
        // The helper consumes authenticated, causally ordered feed snapshots;
        // synthetic item clocks exercise ordering independent of OS time.
        let old = profile(1000, 1, "Old name");
        let new = profile(900, 2, "New name after clock rollback");
        assert!(runtime.learn_profile_names(std::slice::from_ref(&old)));
        assert!(runtime.learn_profile_names(&[old.clone(), new.clone()]));
        assert_eq!(runtime.name_of(&peer), "New name after clock rollback");
        assert!(!runtime.learn_profile_names(std::slice::from_ref(&old)));
        assert_eq!(runtime.name_of(&peer), "New name after clock rollback");
        let intermediate = profile(1100, 3, "Intermediate name");
        let latest = profile(800, 4, "Newest causal name");
        assert!(runtime.learn_profile_names(&[old.clone(), new, intermediate.clone(), latest]));
        assert_eq!(runtime.name_of(&peer), "Newest causal name");
        assert!(!runtime.learn_profile_names(&[old, intermediate]));
        assert_eq!(runtime.name_of(&peer), "Newest causal name");
        assert_eq!(runtime.announced_versions.lock()[&peer].0, 1100);
        runtime.shutdown().await.unwrap();
        drop(runtime);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_profile_rename_refreshes_imported_contact_nearby_network_and_chat_names() {
        use super::*;
        async fn eventually(mut check: impl FnMut() -> bool) {
            for _ in 0..300 {
                if check() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("signed profile rename timed out");
        }
        let da = std::env::temp_dir().join(format!("mycel-name-a-{}", mycel_crypto::random_u64()));
        let db = std::env::temp_dir().join(format!("mycel-name-b-{}", mycel_crypto::random_u64()));
        let mut alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
        let bob = Runtime::open(&db, NetworkMode::Local, Some("iPhone".into())).await.unwrap();
        let imported_code = bob.profile().contact_code_full;
        let contact = alice.add_contact(imported_code.clone()).unwrap();
        assert_eq!(contact.name, "iPhone", "authenticated card is the initial fallback");
        bob.add_contact(alice.profile().contact_code_full).unwrap();
        alice.node.add_peer_addr(bob.node.addr());
        bob.node.add_peer_addr(alice.node.addr());
        let conversation = alice.create_conversation(None, vec![contact.id.clone()]).unwrap();
        eventually(|| bob.conversations().iter().any(|c| c.id == conversation.id && !c.request)).await;
        eventually(|| {
            alice.view(&parse_space(&conversation.id).unwrap()).unwrap().names.contains_key(&bob.keys.sign_pk())
        })
        .await;
        let old_items =
            alice.node.with_space(&parse_space(&conversation.id).unwrap(), |r| r.feed(&messages_feed())).unwrap();
        let mut events = alice.subscribe();
        bob.set_name("Bob's iPhone".into()).unwrap();
        // Contact refresh must happen from the sync bridge itself; this poll
        // deliberately does not read the conversation to warm its view.
        eventually(|| alice.contacts().iter().any(|c| c.id == contact.id && c.name == "Bob's iPhone")).await;
        let changed = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if matches!(events.recv().await, Ok(Event::ContactsChanged)) {
                    return;
                }
            }
        })
        .await;
        assert!(changed.is_ok(), "signed rename refreshes contact subscribers");
        assert_eq!(alice.conversation(conversation.id.clone()).unwrap().title, "Bob's iPhone");
        assert_eq!(alice.create_conversation(None, vec![contact.id.clone()]).unwrap().id, conversation.id);
        let nearby = alice.nearby_from_peers(HashMap::from([(
            bob.keys.sign_pk(),
            PeerState {
                name: Some("Unsigned discovery label".into()),
                links: BTreeSet::from([PathKind::Bluetooth]),
                ..Default::default()
            },
        )]));
        assert_eq!(nearby[0].name, "Bob's iPhone");
        assert!(alice.network_status().peers.iter().any(|p| p.id == contact.id && p.name == "Bob's iPhone"));
        assert!(!alice.learn_profile_names(&old_items), "reading old signed history cannot undo the rename");
        alice.add_contact(imported_code).unwrap();
        assert_eq!(
            alice.contacts()[0].name,
            "Bob's iPhone",
            "reimporting an old card cannot override a newer signed profile"
        );
        assert_eq!(alice.contacts()[0].id, contact.id, "display-name changes preserve authenticated identity");
        alice.shutdown().await.unwrap();
        drop(alice);
        alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
        assert_eq!(
            alice.contacts()[0].name,
            "Bob's iPhone",
            "signed name is restored from encrypted history after restart"
        );
        assert_eq!(alice.conversation(conversation.id).unwrap().title, "Bob's iPhone");
        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
        drop((alice, bob));
        std::fs::remove_dir_all(da).unwrap();
        std::fs::remove_dir_all(db).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn direct_chat_wire_identity_survives_bluetooth_wifi_mesh_and_direct_path_change() {
        use super::*;
        use mycel_net::MeshOptions;
        use mycel_net::link::{Link, MemNet};
        async fn eventually(mut check: impl FnMut() -> bool) {
            for _ in 0..400 {
                if check() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("mixed-medium mesh test timed out");
        }
        async fn device(name: &str, radios: &[&MemNet]) -> Node {
            let keys = Arc::new(DeviceKeys::generate());
            let mut options = NodeOptions::new(NetMode::Local, name);
            options.ip = false;
            options.links = radios.iter().map(|radio| radio.link(keys.sign_pk()) as Arc<dyn Link>).collect();
            options.mesh = Some(MeshOptions { announce_every: Duration::from_millis(500), ..Default::default() });
            Node::spawn(keys, options).await.unwrap()
        }
        let bluetooth = MemNet::new(0, PathKind::Bluetooth);
        let wifi = MemNet::new(1, PathKind::PeerWifi);
        let direct = MemNet::new(2, PathKind::PeerWifi);
        let alice = device("Alice", &[&bluetooth, &direct]).await;
        let bob = device("Bob", &[&wifi, &direct]).await;
        // MemLink::start announces peers even when its net is already cut;
        // cut after startup so the test emits the matching Lost events.
        direct.cut();
        eventually(|| {
            !alice.peers().get(&bob.id()).is_some_and(|p| p.links.contains(&PathKind::PeerWifi))
                && !bob.peers().get(&alice.id()).is_some_and(|p| p.links.contains(&PathKind::PeerWifi))
        })
        .await;
        let mac = device("Mac relay", &[&bluetooth, &wifi]).await;
        eventually(|| {
            alice.peers().get(&bob.id()).is_some_and(|p| p.links.contains(&PathKind::Mesh))
                && bob.peers().get(&alice.id()).is_some_and(|p| p.links.contains(&PathKind::Mesh))
        })
        .await;
        assert!(!alice.peers()[&bob.id()].is_directly_discovered());
        let (space, genesis) = alice.create_space().unwrap();
        alice
            .with_space(&space, |r| -> Result<()> {
                r.add_member(bob.keys().public(), Role::Writer)?;
                r.append(messages_feed(), ChatOp::Meta { title: None, direct: true }.encode())?;
                r.append(
                    messages_feed(),
                    ChatOp::Text { body: "Bluetooth to WiFi through Mac".into(), reply_to: None, attachments: vec![] }
                        .encode(),
                )?;
                Ok(())
            })
            .unwrap()
            .unwrap();
        bob.join_space(genesis).unwrap();
        bob.sync_with(alice.id(), space, true).await.unwrap();
        bob.with_space(&space, |r| {
            r.append(
                messages_feed(),
                ChatOp::Text { body: "WiFi to Bluetooth through Mac".into(), reply_to: None, attachments: vec![] }
                    .encode(),
            )
        })
        .unwrap()
        .unwrap();
        alice.sync_with(bob.id(), space, false).await.unwrap();
        assert_eq!(alice.peers()[&bob.id()].via, Some(PathKind::Mesh));
        for node in [&alice, &bob] {
            assert_eq!(node.space_ids(), vec![space]);
            assert_eq!(node.with_space(&space, |r| reduce(&r.feed(&messages_feed())).messages.len()).unwrap(), 2);
        }
        assert!(mac.space_ids().is_empty(), "transport relay is not invited into either chat");

        direct.restore();
        eventually(|| {
            alice.peers().get(&bob.id()).is_some_and(|p| p.links.contains(&PathKind::PeerWifi))
                && bob.peers().get(&alice.id()).is_some_and(|p| p.links.contains(&PathKind::PeerWifi))
        })
        .await;
        // End the relay route after direct discovery. The existing chat now
        // travels over peer WiFi without changing the signed space identity.
        bluetooth.cut();
        wifi.cut();
        alice
            .with_space(&space, |r| {
                r.append(
                    messages_feed(),
                    ChatOp::Text {
                        body: "Same chat after direct path change".into(),
                        reply_to: None,
                        attachments: vec![],
                    }
                    .encode(),
                )
            })
            .unwrap()
            .unwrap();
        bob.sync_with(alice.id(), space, false).await.unwrap();
        assert_eq!(bob.peers()[&alice.id()].via, Some(PathKind::PeerWifi));
        for node in [&alice, &bob] {
            assert_eq!(node.space_ids(), vec![space]);
            assert_eq!(node.with_space(&space, |r| reduce(&r.feed(&messages_feed())).messages.len()).unwrap(), 3);
        }
        assert!(mac.space_ids().is_empty());
        alice.shutdown().await.unwrap();
        mac.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn direct_chats_created_independently_converge_without_moving_signed_messages() {
        use super::*;
        async fn eventually(mut check: impl FnMut() -> bool) {
            for _ in 0..300 {
                if check() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("direct chat convergence timed out");
        }
        let da = std::env::temp_dir().join(format!("mycel-direct-a-{}", mycel_crypto::random_u64()));
        let db = std::env::temp_dir().join(format!("mycel-direct-b-{}", mycel_crypto::random_u64()));
        let alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
        let bob = Runtime::open(&db, NetworkMode::Local, Some("Bob".into())).await.unwrap();
        // Exchange only authenticated identity keys. Deliberately install no
        // address hints yet: both devices start a direct chat before meeting.
        alice.contacts.lock().insert(bob.keys.sign_pk(), StoredContact { keys: bob.keys.public(), name: "Bob".into() });
        bob.contacts
            .lock()
            .insert(alice.keys.sign_pk(), StoredContact { keys: alice.keys.public(), name: "Alice".into() });
        alice.save_contacts();
        bob.save_contacts();
        let ac = alice.create_conversation(None, vec![bob.profile().id]).unwrap();
        let bc = bob.create_conversation(None, vec![alice.profile().id]).unwrap();
        assert_ne!(ac.id, bc.id);
        assert_eq!(ac.thread_key, bc.thread_key, "logical identity is the same before either space synchronizes");
        let am = alice.send_message(ac.id.clone(), "Alice original".into(), None, vec![]).await.unwrap();
        let file = db.join("voice-note.m4a");
        std::fs::write(&file, b"synthetic voice note attachment").unwrap();
        let bm = bob
            .send_message(bc.id.clone(), "Bob original".into(), None, vec![file.to_string_lossy().into_owned()])
            .await
            .unwrap();
        assert_eq!(alice.node.space_ids().len(), 1);
        assert_eq!(bob.node.space_ids().len(), 1);

        alice.node.add_peer_addr(bob.node.addr());
        bob.node.add_peer_addr(alice.node.addr());
        eventually(|| {
            [alice.as_ref(), bob.as_ref()].iter().all(|rt| {
                let list = rt.conversations();
                list.len() == 1
                    && list[0].aliases.len() == 2
                    && rt.messages(list[0].id.clone(), None, None).is_ok_and(|messages| messages.len() == 2)
            })
        })
        .await;
        let canonical = ac.id.clone().min(bc.id.clone());
        for rt in [alice.as_ref(), bob.as_ref()] {
            assert_eq!(rt.node.space_ids().len(), 2, "both original wire spaces remain");
            assert_eq!(rt.conversations()[0].id, canonical);
            assert_eq!(rt.conversations()[0].thread_key, ac.thread_key);
            assert_eq!(rt.conversations()[0].unread, 1);
            for alias in [&ac.id, &bc.id] {
                assert_eq!(rt.conversation(alias.clone()).unwrap().id, canonical);
                let messages = rt.messages(alias.clone(), None, None).unwrap();
                assert!(messages.iter().any(|m| m.id == am.id && m.conversation == ac.id));
                assert!(messages.iter().any(|m| m.id == bm.id && m.conversation == bc.id));
            }
            let last = rt.messages(canonical.clone(), Some(1), None).unwrap();
            let earlier = rt.messages(canonical.clone(), Some(1), Some(last[0].id.clone())).unwrap();
            assert_eq!(last.len(), 1);
            assert_eq!(earlier.len(), 1);
            assert_ne!(last[0].id, earlier[0].id);
            assert_eq!(rt.search_messages(canonical.clone(), "original".into(), None).unwrap().len(), 2);
            assert_eq!(
                rt.create_conversation(
                    None,
                    vec![if rt.keys.sign_pk() == alice.keys.sign_pk() { bob.profile().id } else { alice.profile().id }]
                )
                .unwrap()
                .id,
                canonical
            );
        }
        assert!(alice.edit_message(canonical.clone(), bm.id.clone(), "unauthorized".into()).is_err());
        alice.edit_message(bc.id.clone(), am.id.clone(), "Alice original edited".into()).unwrap();
        bob.toggle_reaction(ac.id.clone(), bm.id.clone(), "ok".into()).unwrap();
        let reply = bob
            .send_message(bc.id.clone(), "Reply across old chat alias".into(), Some(am.id.clone()), vec![])
            .await
            .unwrap();
        assert_eq!(reply.conversation, ac.id, "reply uses its target's original signed feed");
        let downloaded = alice.fetch_attachment(bm.attachments[0].blob.clone()).await.unwrap();
        assert_eq!(std::fs::read(downloaded).unwrap(), b"synthetic voice note attachment");
        alice.delete_message_local(ac.id.clone(), bm.id.clone()).unwrap();
        assert!(!alice.messages(canonical.clone(), None, None).unwrap().iter().any(|m| m.id == bm.id));
        assert!(bob.messages(canonical.clone(), None, None).unwrap().iter().any(|m| m.id == bm.id));
        alice.restore_message_local(ac.id.clone(), bm.id.clone()).unwrap();
        eventually(|| {
            let messages = alice.messages(canonical.clone(), None, None).unwrap();
            messages.iter().any(|m| m.id == reply.id)
                && messages.iter().any(|m| m.id == bm.id && m.reactions.iter().any(|r| r.emoji == "ok"))
                && bob.messages(canonical.clone(), None, None).unwrap().iter().any(|m| m.id == am.id && m.edited)
        })
        .await;
        bob.delete_message(ac.id.clone(), bm.id.clone()).unwrap();
        eventually(|| {
            alice.messages(canonical.clone(), None, None).unwrap().iter().any(|m| m.id == bm.id && m.deleted)
        })
        .await;
        assert_eq!(alice.search_messages(canonical.clone(), "original".into(), None).unwrap().len(), 1);
        alice.mark_read(bc.id.clone()).unwrap();
        bob.mark_read(ac.id.clone()).unwrap();
        assert_eq!(alice.conversations()[0].unread, 0);
        assert_eq!(bob.conversations()[0].unread, 0);
        eventually(|| {
            alice
                .messages(canonical.clone(), None, None)
                .unwrap()
                .iter()
                .any(|m| m.id == am.id && m.delivery == Delivery::Read)
        })
        .await;
        // Calls arriving on a legacy source retain that wire identity while
        // events/status present the canonical logical chat to the app.
        use mycel_call::audio::{TestAudio, TestSource};
        for rt in [&alice, &bob] {
            rt.calls.set_audio(Arc::new(TestAudio::new(TestSource::Sine { hz: 440.0, amp: 0.1 })));
        }
        let noncanonical = ac.id.clone().max(bc.id.clone());
        let raw_call = bob.calls.start(parse_space(&noncanonical).unwrap()).await.unwrap();
        assert_eq!(raw_call.conversation, noncanonical);
        eventually(|| {
            alice.call_status().iter().any(|call| call.id == raw_call.id && call.state == CallPhase::Ringing)
        })
        .await;
        assert!(alice.call_status().iter().any(|call| call.id == raw_call.id && call.conversation == canonical));
        assert!(bob.call_status().iter().any(|call| call.id == raw_call.id && call.conversation == canonical));
        assert_eq!(alice.accept_call(raw_call.id.clone()).await.unwrap().conversation, canonical);
        eventually(|| {
            [alice.as_ref(), bob.as_ref()]
                .iter()
                .all(|rt| rt.call_status().iter().any(|call| call.id == raw_call.id && call.state == CallPhase::Active))
        })
        .await;
        alice.end_call(raw_call.id.clone()).unwrap();
        eventually(|| bob.call_status().iter().any(|call| call.id == raw_call.id && call.state == CallPhase::Ended))
            .await;
        let canonical_call = alice.start_call(noncanonical).await.unwrap();
        assert_eq!(canonical_call.conversation, canonical);
        assert!(
            alice.calls.status().iter().any(|call| call.id == canonical_call.id && call.conversation == canonical),
            "new calls through old aliases choose the same canonical wire space on both devices"
        );
        eventually(|| {
            bob.call_status().iter().any(|call| call.id == canonical_call.id && call.state == CallPhase::Ringing)
        })
        .await;
        bob.decline_call(canonical_call.id).unwrap();
        // Read projection never copied a signed message into another feed.
        assert!(
            !alice
                .view(&parse_space(&bc.id).unwrap())
                .unwrap()
                .messages
                .iter()
                .any(|m| m.id == parse_hash(&am.id).unwrap())
        );
        assert!(
            !bob.view(&parse_space(&ac.id).unwrap())
                .unwrap()
                .messages
                .iter()
                .any(|m| m.id == parse_hash(&bm.id).unwrap())
        );
        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
        drop((alice, bob));
        let alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
        assert_eq!(alice.conversations().len(), 1);
        assert_eq!(alice.conversations()[0].aliases.len(), 2);
        assert_eq!(alice.messages(canonical, None, None).unwrap().len(), 3);
        alice.shutdown().await.unwrap();
        drop(alice);
        std::fs::remove_dir_all(da).unwrap();
        std::fs::remove_dir_all(db).unwrap();
    }

    #[tokio::test]
    async fn direct_chat_reuse_preserves_legacy_histories_and_respects_admission() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("mycel-direct-{}", mycel_crypto::random_u64()));
        let runtime = Runtime::open(&dir, NetworkMode::Local, Some("Direct test".into())).await.unwrap();
        let peer = DeviceKeys::generate().public();
        runtime.contacts.lock().insert(peer.sign_pk, StoredContact { keys: peer.clone(), name: "Peer".into() });
        let create_legacy = || {
            let (space, _) = runtime.node.create_space().unwrap();
            runtime
                .node
                .with_space(&space, |r| -> Result<()> {
                    r.add_member(peer.clone(), Role::Writer)?;
                    r.append(messages_feed(), ChatOp::Meta { title: None, direct: true }.encode())?;
                    Ok(())
                })
                .unwrap()
                .unwrap();
            runtime.touch(space);
            space
        };
        let first = create_legacy();
        let second = create_legacy();
        let first_message = runtime
            .post(first, ChatOp::Text { body: "First history".into(), reply_to: None, attachments: vec![] })
            .unwrap()
            .to_string();
        let second_message = runtime
            .post(second, ChatOp::Text { body: "Second history".into(), reply_to: None, attachments: vec![] })
            .unwrap()
            .to_string();
        let selected = first.min(second);
        let other = first.max(second);
        let peer_id = hex_id(&peer.sign_pk);
        assert_eq!(runtime.create_conversation(None, vec![peer_id.clone()]).unwrap().id, selected.to_string());
        assert_eq!(runtime.conversations().len(), 1, "duplicates share one logical row");
        assert_eq!(runtime.node.space_ids().len(), 2, "both original encrypted spaces remain intact");
        assert_eq!(runtime.conversation(first.to_string()).unwrap().aliases.len(), 2);
        for alias in [first, second] {
            let history = runtime.messages(alias.to_string(), None, None).unwrap();
            assert_eq!(history.len(), 2);
            assert!(history.iter().any(|m| m.id == first_message && m.conversation == first.to_string()));
            assert!(history.iter().any(|m| m.id == second_message && m.conversation == second.to_string()));
        }

        // Admission gates must not be bypassed by reusing a pending/hidden chat.
        runtime.requests.lock().insert(selected, peer.sign_pk);
        assert_eq!(runtime.create_conversation(None, vec![peer_id.clone()]).unwrap().id, other.to_string());
        runtime.requests.lock().remove(&selected);
        runtime.hidden.lock().insert(selected);
        assert_eq!(runtime.create_conversation(None, vec![peer_id.clone()]).unwrap().id, other.to_string());
        runtime.hidden.lock().remove(&selected);
        runtime.arriving.lock().insert(selected);
        assert_eq!(runtime.create_conversation(None, vec![peer_id.clone()]).unwrap().id, other.to_string());
        runtime.arriving.lock().remove(&selected);

        // Keeper membership adds a transport/storage participant, not a person.
        let keeper = DeviceKeys::generate().public();
        runtime.node.with_space(&selected, |r| r.add_member(keeper.clone(), Role::Relay)).unwrap().unwrap();
        runtime.touch(selected);
        assert_eq!(runtime.create_conversation(None, vec![peer_id]).unwrap().id, selected.to_string());

        let former_group = create_legacy();
        let third = DeviceKeys::generate().public();
        runtime
            .node
            .with_space(&former_group, |r| -> Result<()> {
                r.add_member(third.clone(), Role::Writer)?;
                r.append(
                    messages_feed(),
                    ChatOp::Text { body: "Former group history".into(), reply_to: None, attachments: vec![] }.encode(),
                )?;
                r.remove_member(third.sign_pk)?;
                // Even an admin explicitly relabelling it cannot erase the fact
                // that a third person once had access to this space.
                r.append(messages_feed(), ChatOp::Meta { title: None, direct: true }.encode())?;
                Ok(())
            })
            .unwrap()
            .unwrap();
        runtime.touch(former_group);
        assert!(runtime.direct_peer(&former_group).is_none());
        assert_eq!(runtime.conversations().len(), 2);
        assert_eq!(runtime.messages(selected.to_string(), None, None).unwrap().len(), 2);
        assert_eq!(runtime.messages(former_group.to_string(), None, None).unwrap().len(), 1);

        let promoted_keeper = create_legacy();
        runtime
            .node
            .with_space(&promoted_keeper, |r| -> Result<()> {
                r.add_member(third.clone(), Role::Relay)?;
                r.set_role(third.sign_pk, Role::Reader)?;
                r.set_role(third.sign_pk, Role::Relay)?;
                Ok(())
            })
            .unwrap()
            .unwrap();
        runtime.touch(promoted_keeper);
        assert!(
            runtime.direct_peer(&promoted_keeper).is_none(),
            "a former reader must not be treated as a ciphertext-only keeper"
        );
        let thread_key = runtime.conversation(selected.to_string()).unwrap().thread_key;
        runtime
            .node
            .with_space(&selected, |r| -> Result<()> {
                r.set_role(peer.sign_pk, Role::Admin)?;
                r.set_role(runtime.keys.sign_pk(), Role::Reader)?;
                Ok(())
            })
            .unwrap()
            .unwrap();
        runtime.touch(selected);
        let logical = runtime.conversation(selected.to_string()).unwrap();
        assert_eq!(
            logical.my_role,
            Some(MemberRole::Member),
            "writable alias enables posting without granting canonical admin authority"
        );
        assert_eq!(logical.thread_key, thread_key);
        let posted =
            runtime.send_message(selected.to_string(), "Writable source only".into(), None, vec![]).await.unwrap();
        assert_eq!(posted.conversation, other.to_string());
        let read_only_target = if selected == first { first_message } else { second_message };
        assert!(
            runtime
                .edit_message(other.to_string(), read_only_target, "cannot bypass source permissions".into())
                .is_err()
        );
        runtime.shutdown().await.unwrap();
        drop(runtime);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn nearby_list_includes_direct_radios_but_excludes_remote_reachability() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("mycel-nearby-{}", mycel_crypto::random_u64()));
        let runtime = Runtime::open(&dir, NetworkMode::Local, Some("Discovery test".into())).await.unwrap();
        let bluetooth = DeviceKeys::generate().public();
        let wifi = DeviceKeys::generate().sign_pk();
        let lan = DeviceKeys::generate().sign_pk();
        let mesh = DeviceKeys::generate().sign_pk();
        let recent = DeviceKeys::generate().sign_pk();
        runtime
            .contacts
            .lock()
            .insert(bluetooth.sign_pk, StoredContact { keys: bluetooth.clone(), name: "Alice's phone".into() });
        runtime.announced.lock().insert(wifi, "Bob's phone".into());
        let mut peers = HashMap::from([
            (bluetooth.sign_pk, PeerState { links: BTreeSet::from([PathKind::Bluetooth]), ..Default::default() }),
            (wifi, PeerState { links: BTreeSet::from([PathKind::PeerWifi]), ..Default::default() }),
            (lan, PeerState { nearby: true, ..Default::default() }),
            (
                mesh,
                PeerState {
                    links: BTreeSet::from([PathKind::Mesh]),
                    last_ok: Some(Instant::now()),
                    ..Default::default()
                },
            ),
            (recent, PeerState { last_ok: Some(Instant::now()), ..Default::default() }),
        ]);
        // This is the same filtering/name construction called by nearby(),
        // whose old mDNS-only filter omitted both radio-discovered phones.
        let nearby = runtime.nearby_from_peers(peers.clone());
        assert_eq!(nearby.len(), 3);
        let alice = nearby.iter().find(|p| p.id == hex_id(&bluetooth.sign_pk)).unwrap();
        assert_eq!(alice.name, "Alice's phone");
        assert!(alice.is_contact);
        let bob = nearby.iter().find(|p| p.id == hex_id(&wifi)).unwrap();
        assert_eq!(bob.name, "Bob's phone");
        assert!(!bob.is_contact);
        assert!(nearby.iter().any(|p| p.id == hex_id(&lan)));
        assert!(!nearby.iter().any(|p| p.id == hex_id(&mesh) || p.id == hex_id(&recent)));
        // A successful exchange or mesh fallback after the direct radio is
        // lost keeps online status, but must remove it from Nearby/pickers.
        let lost = peers.get_mut(&wifi).unwrap();
        lost.links = BTreeSet::from([PathKind::Mesh]);
        lost.last_ok = Some(Instant::now());
        assert!(lost.online());
        assert!(!runtime.nearby_from_peers(peers).iter().any(|p| p.id == hex_id(&wifi)));
        runtime.shutdown().await.unwrap();
        drop(runtime);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn voice_note_mime_types() {
        assert_eq!(super::guess_mime("Voice note.m4a"), "audio/mp4");
        assert_eq!(super::guess_mime("Voice note.WEBA"), "audio/webm");
        assert_eq!(super::guess_mime("Voice note.ogg"), "audio/ogg");
        assert_eq!(super::guess_mime("Movie.webm"), "video/webm");
    }

    #[tokio::test]
    async fn a_contacts_invite_shows_as_a_request_when_storage_fails() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("mycel-arrival-{}", mycel_crypto::random_u64()));
        let runtime = Runtime::open(&dir, NetworkMode::Local, Some("Arrival test".into())).await.unwrap();
        let peer = DeviceKeys::generate().public();
        runtime.contacts.lock().insert(peer.sign_pk, StoredContact { keys: peer.clone(), name: "Peer".into() });
        let (space, _) = runtime.node.create_space().unwrap();
        runtime.node.with_space(&space, |r| r.add_member(peer.clone(), Role::Writer)).unwrap().unwrap();
        // As invite_policy leaves an admitted invitation.
        runtime.requests.lock().insert(space, peer.sign_pk);
        runtime.arriving.lock().insert(space);
        runtime.store.fail_commits(usize::MAX);
        runtime.classify_arrival(space, peer.sign_pk);
        assert!(!runtime.arriving.lock().contains(&space), "never stuck hidden");
        assert!(runtime.requests.lock().contains_key(&space), "the conservative request is kept");
        assert!(runtime.conversations().iter().any(|c| c.id == space.to_string() && c.request));
        runtime.store.fail_commits(0);
        // Once storage works, the same arrival becomes the conversation.
        for _ in 0..200 {
            if runtime.store.failure().is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        runtime.classify_arrival(space, peer.sign_pk);
        assert!(runtime.conversations().iter().any(|c| c.id == space.to_string() && !c.request));
        runtime.shutdown().await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn request_limits_never_refuse_contacts_or_everyone_new() {
        use super::*;
        fn space(n: usize) -> SpaceId {
            let mut bytes = [0; 32];
            bytes[..8].copy_from_slice(&(n as u64).to_be_bytes());
            Hash32(bytes)
        }
        let stranger = |n: usize| {
            let mut bytes = [0xA0; 32];
            bytes[..8].copy_from_slice(&(n as u64).to_be_bytes());
            SignPk(bytes)
        };
        let contact = SignPk([0xC0; 32]);
        let is_contact = |p: &SignPk| *p == contact;
        let (mut pending, mut order) = (BTreeMap::new(), Vec::new());
        fn record(pending: &mut BTreeMap<SpaceId, SignPk>, order: &mut Vec<SpaceId>, from: SignPk, at: SpaceId) {
            pending.insert(at, from);
            order.push(at);
        }
        for n in 0..MAX_PENDING_PER_INVITER {
            assert_eq!(admit_request(&pending, &[], is_contact, &stranger(0), &space(n)), Admission::Admit);
            record(&mut pending, &mut order, stranger(0), space(n));
        }
        assert_eq!(admit_request(&pending, &order, is_contact, &stranger(0), &space(999)), Admission::Refuse);
        assert_eq!(
            admit_request(&pending, &order, is_contact, &stranger(0), &space(0)),
            Admission::Admit,
            "repeats are idempotent"
        );
        // Eight throwaway keys fill every slot.
        for n in MAX_PENDING_PER_INVITER..MAX_PENDING_REQUESTS {
            record(&mut pending, &mut order, stranger(n / MAX_PENDING_PER_INVITER), space(n));
        }
        // Contacts are always admitted, and their requests never count.
        assert_eq!(admit_request(&pending, &order, is_contact, &contact, &space(1000)), Admission::Admit);
        let mut with_contact = pending.clone();
        with_contact.insert(space(1000), contact);
        // A new stranger displaces the oldest request of a top inviter.
        assert_eq!(
            admit_request(&with_contact, &order, is_contact, &stranger(9), &space(1001)),
            Admission::AdmitEvicting(space(0))
        );
        // A heavy inviter loses its own requests first, even its newest.
        let mut fair = BTreeMap::new();
        let mut fair_order = Vec::new();
        for n in 0..MAX_PENDING_REQUESTS - MAX_PENDING_PER_INVITER {
            fair.insert(space(n), stranger(100 + n));
            fair_order.push(space(n));
        }
        for n in 0..MAX_PENDING_PER_INVITER {
            fair.insert(space(500 + n), stranger(7));
            fair_order.push(space(500 + n));
        }
        assert_eq!(
            admit_request(&fair, &fair_order, is_contact, &stranger(8), &space(2000)),
            Admission::AdmitEvicting(space(500))
        );
        // A profile already holding more requests than the limit (loaded
        // from disk, so no arrival order) still admits newcomers.
        let legacy: BTreeMap<_, _> = (0..300).map(|n| (space(n), stranger(n))).collect();
        assert_eq!(
            admit_request(&legacy, &[], is_contact, &stranger(5000), &space(3000)),
            Admission::AdmitEvicting(space(0))
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn full_request_slots_never_lock_out_contacts_or_new_strangers() {
        use super::*;
        async fn eventually(mut check: impl FnMut() -> bool) {
            for _ in 0..300 {
                if check() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("condition did not become true");
        }
        let dirs: Vec<_> = (0..3)
            .map(|n| std::env::temp_dir().join(format!("mycel-request-slots-{n}-{}", mycel_crypto::random_u64())))
            .collect();
        let alice = Runtime::open(&dirs[0], NetworkMode::Local, Some("Alice".into())).await.unwrap();
        let bob = Runtime::open(&dirs[1], NetworkMode::Local, Some("Bob".into())).await.unwrap();
        let carol = Runtime::open(&dirs[2], NetworkMode::Local, Some("Carol".into())).await.unwrap();
        for a in [&alice, &bob, &carol] {
            for b in [&alice, &bob, &carol] {
                if a.profile().id != b.profile().id {
                    a.node.add_peer_addr(b.node.addr());
                }
            }
        }
        // Eight throwaway stranger keys already fill every request slot.
        let fake = |n: usize| {
            let mut bytes = [0; 32];
            bytes[..8].copy_from_slice(&(n as u64).to_be_bytes());
            Hash32(bytes)
        };
        for n in 0..MAX_PENDING_REQUESTS {
            let inviter = SignPk([0xE0 + (n / MAX_PENDING_PER_INVITER) as u8; 32]);
            alice.requests.lock().insert(fake(n), inviter);
        }
        let alice_id = alice.profile().id;
        alice.add_contact(bob.profile().contact_code_full).unwrap();
        bob.add_contact(alice.profile().contact_code_full).unwrap();
        carol.add_contact(alice.profile().contact_code_full).unwrap();

        let from_bob = bob.create_conversation(Some("From a contact".into()), vec![alice_id.clone()]).unwrap();
        eventually(|| alice.conversations().iter().any(|c| c.id == from_bob.id && !c.request)).await;
        assert!(alice.hidden.lock().is_empty(), "a contact never displaces anyone");

        let from_carol = carol.create_conversation(Some("From a stranger".into()), vec![alice_id]).unwrap();
        eventually(|| alice.conversations().iter().any(|c| c.id == from_carol.id && c.request)).await;
        assert_eq!(alice.hidden.lock().iter().copied().collect::<Vec<_>>(), vec![fake(0)]);
        assert_eq!(alice.requests.lock().len(), MAX_PENDING_REQUESTS);
        let saved: Vec<(SpaceId, SignPk)> = alice.store.kv_decode("requests").unwrap().unwrap();
        assert!(saved.iter().any(|(s, _)| s.to_string() == from_carol.id) && !saved.iter().any(|(s, _)| *s == fake(0)));
        let hidden: Vec<SpaceId> = alice.store.kv_decode("hidden").unwrap().unwrap();
        assert_eq!(hidden, vec![fake(0)]);
        for rt in [alice, bob, carol] {
            rt.shutdown().await.unwrap();
        }
        for dir in dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// A direct chat with `peer` as this device creates one, plus a contact.
    fn direct_space(runtime: &super::Runtime, peer: &super::MemberKeys) -> super::SpaceId {
        use super::*;
        runtime.contacts.lock().insert(peer.sign_pk, StoredContact { keys: peer.clone(), name: "Peer".into() });
        let (space, _) = runtime.node.create_space().unwrap();
        runtime
            .node
            .with_space(&space, |r| -> Result<()> {
                r.add_member(peer.clone(), Role::Writer)?;
                r.append(messages_feed(), ChatOp::Meta { title: None, direct: true }.encode())?;
                Ok(())
            })
            .unwrap()
            .unwrap();
        runtime.touch(space);
        space
    }

    fn say(runtime: &super::Runtime, space: super::SpaceId, body: &str) -> String {
        use super::*;
        runtime
            .post(space, ChatOp::Text { body: body.into(), reply_to: None, attachments: vec![] })
            .unwrap()
            .to_string()
    }

    async fn scratch_runtime(tag: &str) -> (super::Arc<super::Runtime>, std::path::PathBuf) {
        use super::*;
        let dir = std::env::temp_dir().join(format!("mycel-{tag}-{}", mycel_crypto::random_u64()));
        let runtime = Runtime::open(&dir, NetworkMode::Local, Some("Me".into())).await.unwrap();
        (runtime, dir)
    }

    async fn finish(runtime: super::Arc<super::Runtime>, dir: std::path::PathBuf) {
        runtime.shutdown().await.unwrap();
        drop(runtime);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn merged_direct_chat_posts_where_both_people_can_write() {
        use super::*;
        let (runtime, dir) = scratch_runtime("canonical").await;
        let peer = DeviceKeys::generate().public();
        let (a, b) = (direct_space(&runtime, &peer), direct_space(&runtime, &peer));
        let (low, high) = (a.min(b), a.max(b));
        assert_eq!(runtime.posting_space(&high), low, "both can write everywhere: the lowest space");
        // The peer can't write in the lowest space any more (made a reader
        // there). Its history still belongs to the chat, but choosing by my
        // own role would post where they can't answer and split new history;
        // both devices instead choose from the same replicated membership.
        runtime.node.with_space(&low, |r| r.set_role(peer.sign_pk, Role::Reader)).unwrap().unwrap();
        runtime.touch(low);
        assert_eq!(runtime.conversations().len(), 1);
        for alias in [low, high] {
            assert_eq!(runtime.posting_space(&alias), high);
        }
        let sent = runtime.send_message(low.to_string(), "next".into(), None, vec![]).await.unwrap();
        assert_eq!(sent.conversation, high.to_string());
        assert_eq!(runtime.conversation(high.to_string()).unwrap().id, low.to_string(), "the chat keeps its id");
        let mine = runtime.keys.sign_pk();
        let peers_choice = {
            let threads = runtime.threads.lock();
            chat_thread::canonical_space(
                &peer.sign_pk,
                &mine,
                [low, high].iter().map(|s| (*s, &threads.spaces[s].membership)),
            )
        };
        assert_eq!(peers_choice, Some(high), "the other device picks the same space");
        finish(runtime, dir).await;
    }

    #[tokio::test]
    async fn admin_actions_on_a_merged_direct_chat_never_split_it() {
        use super::*;
        let (runtime, dir) = scratch_runtime("admin").await;
        let peer = DeviceKeys::generate().public();
        let third = DeviceKeys::generate().public();
        runtime.contacts.lock().insert(third.sign_pk, StoredContact { keys: third.clone(), name: "Third".into() });
        let (a, b) = (direct_space(&runtime, &peer), direct_space(&runtime, &peer));
        say(&runtime, a, "in one alias");
        say(&runtime, b, "in the other");
        let (low, high) = (a.min(b), a.max(b));
        let id = low.to_string();
        let before = runtime.conversation(high.to_string()).unwrap();
        assert_eq!((before.id.as_str(), before.aliases.len()), (id.as_str(), 2));

        assert!(runtime.rename_conversation(high.to_string(), "Team".into()).is_err(), "a direct chat isn't named");
        assert!(runtime.remove_member(id.clone(), hex_id(&peer.sign_pk)).is_err(), "nor loses its other person");
        // Adding someone starts a new group: no alias gains a member, and the
        // private history isn't shared with the newcomer.
        runtime.add_members(high.to_string(), vec![hex_id(&third.sign_pk)]).unwrap();
        for alias in [low, high] {
            assert!(!runtime.node.with_space(&alias, |r| r.is_member(&third.sign_pk)).unwrap());
        }
        let list = runtime.conversations();
        assert_eq!(list.len(), 2);
        let group = list.iter().find(|c| c.id != id).unwrap();
        assert!(!group.direct);
        for who in [peer.sign_pk, third.sign_pk] {
            assert!(group.members.iter().any(|m| m.id == hex_id(&who)));
        }
        assert!(runtime.messages(group.id.clone(), None, None).unwrap().is_empty());
        let after = runtime.conversation(id.clone()).unwrap();
        assert_eq!(
            (after.aliases, after.thread_key.clone(), after.direct),
            (before.aliases.clone(), before.thread_key.clone(), true)
        );

        // Leaving is all or nothing: I created both spaces, so I'm the last
        // admin of each and nothing is left; nor when only one has another.
        assert!(runtime.leave_conversation(id.clone()).is_err());
        runtime.node.with_space(&low, |r| r.set_role(peer.sign_pk, Role::Admin)).unwrap().unwrap();
        runtime.touch(low);
        assert!(runtime.leave_conversation(id.clone()).is_err());
        assert!(runtime.my_role(&low).is_some() && runtime.my_role(&high).is_some());
        runtime.node.with_space(&high, |r| r.set_role(peer.sign_pk, Role::Admin)).unwrap().unwrap();
        runtime.touch(high);
        runtime.leave_conversation(high.to_string()).unwrap();
        for alias in [low, high] {
            assert!(runtime.my_role(&alias).is_none(), "every alias is left");
        }
        // One read-only history of the chat (not a row per alias), which
        // never comes back as the current chat.
        let list = runtime.conversations();
        let history: Vec<_> = list.iter().filter(|c| c.aliases.contains(&id)).collect();
        assert_eq!(history.len(), 1);
        assert!(!history[0].active && history[0].aliases.len() == 2);
        assert_ne!(history[0].thread_key, before.thread_key);
        assert_eq!(runtime.messages(id.clone(), None, None).unwrap().len(), 2);
        let again = runtime.create_conversation(None, vec![hex_id(&peer.sign_pk)]).unwrap();
        assert!(again.id != low.to_string() && again.id != high.to_string());
        assert_eq!(again.thread_key, before.thread_key, "a new chat with the same person");
        finish(runtime, dir).await;
    }

    #[tokio::test]
    async fn an_alias_seen_later_cannot_backdate_into_existing_history() {
        use super::*;
        let (runtime, dir) = scratch_runtime("backdate").await;
        let peer = DeviceKeys::generate().public();
        // Written first (the earliest timestamps)...
        let late = direct_space(&runtime, &peer);
        say(&runtime, late, "claims to come first");
        std::thread::sleep(Duration::from_millis(5));
        let original = direct_space(&runtime, &peer);
        say(&runtime, original, "old one");
        std::thread::sleep(Duration::from_millis(5));
        say(&runtime, original, "old two");
        // ...but only reached this device after that history was here.
        runtime.first_seen.lock().extend([(original, 0), (late, now_ms() + 1)]);
        let id = runtime.logical_id(&original);
        let bodies =
            || runtime.messages(id.clone(), None, None).unwrap().into_iter().map(|m| m.body).collect::<Vec<_>>();
        assert_eq!(bodies(), ["old one", "old two", "claims to come first"]);
        let summary = runtime.conversation(id.clone()).unwrap();
        assert_eq!(summary.last_message.unwrap().body, "claims to come first", "the preview agrees with the timeline");
        // Each history keeps its own order; only the late space is clamped.
        assert_eq!(runtime.messages(id.clone(), Some(2), None).unwrap()[0].body, "old two");
        runtime.first_seen.lock().insert(late, 0);
        assert_eq!(bodies()[0], "claims to come first", "spaces from before the record keep author order");
        finish(runtime, dir).await;
    }

    #[tokio::test]
    async fn first_seen_is_recorded_once_and_older_spaces_keep_their_order() {
        use super::*;
        let (runtime, dir) = scratch_runtime("first-seen").await;
        let peer = DeviceKeys::generate().public();
        let started = now_ms();
        let space = direct_space(&runtime, &peer);
        runtime.conversations();
        let seen = runtime.first_seen.lock()[&space];
        assert!(seen >= started);
        runtime.shutdown().await.unwrap();
        drop(runtime);
        let runtime = Runtime::open(&dir, NetworkMode::Local, None).await.unwrap();
        assert_eq!(runtime.first_seen.lock()[&space], seen, "persisted");
        // A profile from before the record: its spaces keep author order.
        runtime.store.kv_batch_durable(vec![("first_seen".into(), None)]).unwrap();
        runtime.shutdown().await.unwrap();
        drop(runtime);
        let runtime = Runtime::open(&dir, NetworkMode::Local, None).await.unwrap();
        assert_eq!(runtime.first_seen.lock()[&space], 0);
        // An unreadable record doesn't stop Mycel from starting.
        runtime.store.kv_batch_durable(vec![("first_seen".into(), Some(vec![0xff; 3]))]).unwrap();
        runtime.shutdown().await.unwrap();
        drop(runtime);
        let runtime = Runtime::open(&dir, NetworkMode::Local, None).await.unwrap();
        assert_eq!(runtime.first_seen.lock()[&space], 0);
        finish(runtime, dir).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn chat_layer_raises_private_alerts_and_withdraws_them_once_read() {
        use super::*;
        async fn next(events: &mut broadcast::Receiver<Event>, mut want: impl FnMut(&Event) -> bool) -> Event {
            tokio::time::timeout(Duration::from_secs(15), async {
                loop {
                    if let Ok(event) = events.recv().await
                        && want(&event)
                    {
                        return event;
                    }
                }
            })
            .await
            .expect("expected event")
        }
        let (alice, da) = scratch_runtime("alert-a").await;
        let (bob, db) = scratch_runtime("alert-b").await;
        alice.contacts.lock().insert(bob.keys.sign_pk(), StoredContact { keys: bob.keys.public(), name: "Bob".into() });
        bob.contacts
            .lock()
            .insert(alice.keys.sign_pk(), StoredContact { keys: alice.keys.public(), name: "Alice".into() });
        alice.node.add_peer_addr(bob.node.addr());
        bob.node.add_peer_addr(alice.node.addr());
        let mut events = bob.subscribe();
        let conversation = alice.create_conversation(None, vec![bob.profile().id]).unwrap();
        next(&mut events, |e| matches!(e, Event::ConversationAdded { .. })).await;
        alice.send_message(conversation.id.clone(), "Sensitive text".into(), None, vec![]).await.unwrap();
        let shown = next(&mut events, |e| matches!(e, Event::Alert { .. })).await;
        let Event::Alert { alert } = &shown else { unreachable!() };
        let summary = bob.conversation(conversation.id.clone()).unwrap();
        assert_eq!(alert.kind, AlertKind::Message);
        assert_eq!((&alert.thread, &alert.target), (&summary.thread_key, &summary.id));
        assert!(alert.foreground);
        let json = serde_json::to_string(&shown).unwrap();
        for private in ["Sensitive text", "Alice", &alice.profile().id] {
            assert!(!json.contains(private), "alert exposes {private}");
        }
        assert_eq!(bob.alert_thread(&conversation.id), Some(summary.thread_key.clone()));
        assert_eq!(bob.alert_route(&alert.target), Some(summary.id.clone()));
        // Read here: withdrawn, once.
        bob.mark_read(conversation.id.clone()).unwrap();
        next(
            &mut events,
            |e| matches!(e, Event::AlertWithdrawn { thread, key: None } if *thread == summary.thread_key),
        )
        .await;
        alice.send_message(conversation.id.clone(), "another".into(), None, vec![]).await.unwrap();
        let again = next(&mut events, |e| matches!(e, Event::Alert { .. } | Event::AlertWithdrawn { .. })).await;
        assert!(matches!(again, Event::Alert { .. }), "no repeated withdrawal before the next alert");
        finish(alice, da).await;
        finish(bob, db).await;
    }

    /// `chats` direct chats of `messages` messages each (every fourth person
    /// started a second chat too), built straight into replicas (in parallel:
    /// signing dominates).
    fn crowd(runtime: &super::Runtime, chats: usize, messages: usize) {
        use super::*;
        let peers: Vec<(MemberKeys, bool)> =
            (0..chats).map(|n| (DeviceKeys::generate().public(), n % 4 == 0)).collect();
        let jobs: Vec<MemberKeys> =
            peers.iter().flat_map(|(p, two)| std::iter::repeat_n(p.clone(), 1 + usize::from(*two))).collect();
        let build = |peer: &MemberKeys| {
            let (mut r, _) = Replica::create(runtime.keys.clone(), None).unwrap();
            r.add_member(peer.clone(), Role::Writer).unwrap();
            r.append(messages_feed(), ChatOp::Meta { title: None, direct: true }.encode()).unwrap();
            for i in 0..messages {
                let body = format!("message {i}");
                r.append(messages_feed(), ChatOp::Text { body, reply_to: None, attachments: vec![] }.encode()).unwrap();
            }
            r
        };
        let replicas: Vec<Replica> = std::thread::scope(|scope| {
            let workers: Vec<_> = jobs
                .chunks(jobs.len().div_ceil(4).max(1))
                .map(|chunk| scope.spawn(move || chunk.iter().map(build).collect::<Vec<_>>()))
                .collect();
            workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
        });
        for r in replicas {
            let space = runtime.node.insert_replica(r);
            runtime.invalidate(&space);
        }
    }

    /// Finding a chat's aliases, listing chats and handling events must not
    /// reread message histories: O(1) per event, O(chats) per listing.
    #[tokio::test]
    async fn thread_lookups_and_events_never_reread_history() {
        use super::*;
        use std::sync::atomic::Ordering::Relaxed;
        let (runtime, dir) = scratch_runtime("lookups").await;
        crowd(&runtime, 24, 20);
        let list = runtime.conversations();
        assert_eq!(list.len(), 24);
        assert_eq!(list.iter().filter(|c| c.aliases.len() == 2).count(), 6);
        let reads = runtime.history_reads.load(Relaxed);
        for _ in 0..3 {
            assert_eq!(runtime.conversations().len(), 24);
        }
        for space in runtime.node.space_ids() {
            runtime.emit(Event::ConversationUpdated { conversation: space.to_string() });
            runtime.emit(Event::Typing { conversation: space.to_string(), peer: String::new() });
            assert!(runtime.message_entries(&space).is_ok());
        }
        assert_eq!(runtime.history_reads.load(Relaxed), reads, "no history was reread");
        // A new message is folded in on its own: no history is reread.
        let space = runtime.node.space_ids()[0];
        say(&runtime, space, "new");
        runtime.emit(Event::ConversationUpdated { conversation: space.to_string() });
        runtime.conversations();
        let latest = runtime.messages(space.to_string(), Some(1), None).unwrap();
        assert_eq!(latest[0].body, "new");
        assert_eq!(runtime.history_reads.load(Relaxed), reads);
        finish(runtime, dir).await;
    }

    #[tokio::test]
    async fn cursors_page_through_merged_aliases_at_any_depth() {
        use super::*;
        let (runtime, dir) = scratch_runtime("paging").await;
        let peer = DeviceKeys::generate().public();
        let (a, b) = (direct_space(&runtime, &peer), direct_space(&runtime, &peer));
        let mut hidden = String::new();
        for n in 0..30 {
            let id = say(&runtime, if n % 3 == 0 { b } else { a }, &format!("m{n}"));
            if n == 17 {
                hidden = id;
            }
        }
        let id = runtime.logical_id(&a);
        runtime.delete_message_local(id.clone(), hidden.clone()).unwrap();
        let full: Vec<String> = runtime
            .message_entries(&a)
            .unwrap()
            .into_iter()
            .map(|(_, view, i)| view.messages[i].body.clone())
            .collect();
        let expected: Vec<String> = full.iter().filter(|body| *body != "m17").cloned().collect();
        assert_eq!(expected.len(), 29);
        // "Show earlier messages", one page at a time, to the beginning.
        let mut paged: Vec<MessageView> = vec![];
        loop {
            let before = paged.first().map(|m| m.id.clone());
            let page = runtime.messages(id.clone(), Some(7), before).unwrap();
            if page.is_empty() {
                break;
            }
            assert!(page.len() == 7 || paged.len() + page.len() == 29);
            paged.splice(0..0, page);
        }
        assert_eq!(paged.iter().map(|m| m.body.clone()).collect::<Vec<_>>(), expected);
        // A window around any message, through either alias.
        for (at, message) in paged.iter().enumerate() {
            let window = runtime.messages_around(b.to_string(), message.id.clone(), Some(3), Some(4)).unwrap();
            let start = at.saturating_sub(3);
            let end = (at + 5).min(paged.len());
            assert_eq!(window.messages, paged[start..end].to_vec(), "around {}", message.body);
            assert_eq!((window.has_earlier, window.has_later), (start > 0, end < paged.len()));
        }
        // Around a message hidden on this device: its neighbours, without it.
        let window = runtime.messages_around(id.clone(), hidden, Some(1), Some(1)).unwrap();
        let at = full.iter().position(|body| body == "m17").unwrap();
        assert_eq!(
            window.messages.iter().map(|m| m.body.clone()).collect::<Vec<_>>(),
            [full[at - 1].clone(), full[at + 1].clone()]
        );
        assert!(runtime.messages_around(id, "00".repeat(32), None, None).is_err());
        finish(runtime, dir).await;
    }

    /// A long chat built straight into a replica (signing dominates).
    fn long_chat(runtime: &super::Runtime, messages: usize) -> super::SpaceId {
        use super::*;
        let peer = DeviceKeys::generate().public();
        let (mut r, _) = Replica::create(runtime.keys.clone(), None).unwrap();
        r.add_member(peer.clone(), Role::Writer).unwrap();
        r.append(messages_feed(), ChatOp::Meta { title: None, direct: true }.encode()).unwrap();
        for n in 0..messages {
            r.append(
                messages_feed(),
                ChatOp::Text { body: format!("message {n}"), reply_to: None, attachments: vec![] }.encode(),
            )
            .unwrap();
        }
        let space = runtime.node.insert_replica(r);
        runtime.invalidate(&space);
        space
    }

    /// Pages at any depth and a new message cost the page and the message:
    /// neither rereads the history.
    #[tokio::test]
    async fn deep_pages_and_new_messages_never_reread_history() {
        use super::*;
        use std::sync::atomic::Ordering::Relaxed;
        let (runtime, dir) = scratch_runtime("deep").await;
        let space = long_chat(&runtime, 1_500);
        let id = space.to_string();
        let newest = runtime.messages(id.clone(), Some(50), None).unwrap();
        let reads = runtime.history_reads.load(Relaxed);
        let all = runtime.message_entries(&space).unwrap();
        let deep = all[40].1.messages[40].id.to_string();
        let page = runtime.messages(id.clone(), Some(50), Some(deep.clone())).unwrap();
        assert_eq!(page.len(), 40);
        let window = runtime.messages_around(id.clone(), deep, Some(10), Some(10)).unwrap();
        assert_eq!((window.messages.len(), window.has_earlier, window.has_later), (21, true, true));
        for _ in 0..20 {
            say(&runtime, space, "new");
            runtime.emit(Event::ConversationUpdated { conversation: id.clone() });
        }
        let latest = runtime.messages(id.clone(), Some(50), None).unwrap();
        assert_eq!(latest[49].body, "new");
        assert_eq!(latest[29].id, newest[49].id);
        assert_eq!(runtime.history_reads.load(Relaxed), reads);
        finish(runtime, dir).await;
    }

    /// `MYCEL_BENCH_MESSAGES=100000 cargo test -p mycel-node --lib
    /// a_huge_chat -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "benchmark"]
    async fn a_huge_chat_pages_and_takes_messages_in_constant_time() {
        use super::*;
        let messages = std::env::var("MYCEL_BENCH_MESSAGES").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
        let (runtime, dir) = scratch_runtime("huge").await;
        let built = Instant::now();
        let space = long_chat(&runtime, messages);
        let id = space.to_string();
        runtime.messages(id.clone(), Some(1), None).unwrap();
        let built = built.elapsed();
        let view = runtime.view(&space).unwrap();
        let time = |f: &mut dyn FnMut()| {
            let started = Instant::now();
            for _ in 0..20 {
                f();
            }
            started.elapsed() / 20
        };
        let mut pages = vec![];
        for depth in [100, messages / 2, messages - 100] {
            let cursor = view.messages[depth].id.to_string();
            let page = time(&mut || {
                assert_eq!(runtime.messages(id.clone(), Some(50), Some(cursor.clone())).unwrap().len(), 50)
            });
            let around = time(&mut || {
                assert_eq!(
                    runtime.messages_around(id.clone(), cursor.clone(), Some(25), Some(25)).unwrap().messages.len(),
                    51
                )
            });
            pages.push(format!("depth {depth}: page {page:?}, window {around:?}"));
        }
        drop(view);
        let incoming = time(&mut || {
            say(&runtime, space, "new");
            runtime.view(&space).unwrap();
        });
        eprintln!(
            "{messages} messages (built and folded in {built:?}): {}; new message + fold {incoming:?}",
            pages.join("; ")
        );
        finish(runtime, dir).await;
    }

    /// `MYCEL_BENCH_CHATS=200 MYCEL_BENCH_MESSAGES=1000 cargo test -p mycel-node
    /// --lib many_large_chats -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "benchmark"]
    async fn many_large_chats_list_and_emit_quickly() {
        use super::*;
        let size = |var: &str, default: usize| std::env::var(var).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
        let (chats, messages) = (size("MYCEL_BENCH_CHATS", 200), size("MYCEL_BENCH_MESSAGES", 1000));
        let (runtime, dir) = scratch_runtime("bench").await;
        let built = Instant::now();
        crowd(&runtime, chats, messages);
        let built = built.elapsed();
        let first = Instant::now();
        assert_eq!(runtime.conversations().len(), chats);
        let first = first.elapsed();
        let rounds = size("MYCEL_BENCH_ROUNDS", 10).max(1);
        let listing = Instant::now();
        for _ in 0..rounds {
            runtime.conversations();
        }
        let listing = listing.elapsed() / rounds as u32;
        let spaces = runtime.node.space_ids();
        let emitting = Instant::now();
        for space in &spaces {
            runtime.emit(Event::ConversationUpdated { conversation: space.to_string() });
        }
        let per_event = emitting.elapsed() / spaces.len() as u32;
        eprintln!(
            "{chats} chats ({} spaces) x {messages} messages: built in {built:?}; first listing {first:?}; \
            conversations() {listing:?}; ConversationUpdated emit {per_event:?} per event",
            spaces.len()
        );
        finish(runtime, dir).await;
    }

    use super::sanitize_file_name as s;

    #[test]
    fn hostile_attachment_names_are_neutralized() {
        for evil in [
            "../../../../Library/LaunchAgents/x.plist",
            "/etc/passwd",
            "..\\..\\x.bat",
            "C:\\Windows\\x.exe",
            "..",
            ".",
            ".zshenv",
            "a/../../b",
            "\0x\n",
            "",
        ] {
            let n = s(evil);
            assert!(!n.contains('/') && !n.contains('\\') && !n.starts_with('.'), "{evil:?} -> {n:?}");
            assert!(!n.is_empty() && n != "..");
        }
        assert_eq!(s("Photo 1 (final).PNG"), "Photo 1 (final).PNG");
        assert_eq!(s("résumé.pdf"), "résumé.pdf");
        assert_eq!(s("../../x.plist"), "x.plist");
    }

    /// 100 MB in 2 s, then "done" again 5 s later (the file was being
    /// checked): still 50 MB/s, not 0.
    #[test]
    fn a_late_repeat_of_done_keeps_the_speed() {
        use super::{Duration, Instant, sample_rate};
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut s = Default::default();
        for i in 0..=8u64 {
            sample_rate(&mut s, at(i * 250), i * 12_500_000);
        }
        let rate = sample_rate(&mut s, at(7_000), 100_000_000);
        assert_eq!(rate, 50_000_000);
    }
}

#[cfg(test)]
mod chunked_attachment_tests {
    use super::*;

    async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
        for _ in 0..400 {
            if check() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("timed out waiting for: {what}");
    }

    fn pseudo_random(len: usize, seed: u64) -> Vec<u8> {
        let mut x = seed | 1;
        let mut out = Vec::with_capacity(len + 8);
        while out.len() < len {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            out.extend_from_slice(&x.to_le_bytes());
        }
        out.truncate(len);
        out
    }

    /// New attachments are chunked files (private unless asked otherwise);
    /// one sealed the old way, as every attachment sent before was, still
    /// downloads and opens.
    #[tokio::test(flavor = "multi_thread")]
    async fn new_attachments_are_chunked_and_old_ones_still_open() {
        let da = std::env::temp_dir().join(format!("mycel-chunked-a-{}", mycel_crypto::random_u64()));
        let db = std::env::temp_dir().join(format!("mycel-chunked-b-{}", mycel_crypto::random_u64()));
        let alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
        let bob = Runtime::open(&db, NetworkMode::Local, Some("Bob".into())).await.unwrap();
        alice.contacts.lock().insert(bob.keys.sign_pk(), StoredContact { keys: bob.keys.public(), name: "Bob".into() });
        bob.contacts
            .lock()
            .insert(alice.keys.sign_pk(), StoredContact { keys: alice.keys.public(), name: "Alice".into() });
        alice.node.add_peer_addr(bob.node.addr());
        bob.node.add_peer_addr(alice.node.addr());
        let conv = alice.create_conversation(None, vec![bob.profile().id]).unwrap();
        let space = parse_space(&conv.id).unwrap();
        eventually("bob has the conversation", || bob.conversations().len() == 1).await;
        let bob_has = |body: &'static str| {
            let (bob, id) = (bob.clone(), conv.id.clone());
            move || bob.messages(id.clone(), None, None).is_ok_and(|ms| ms.iter().any(|m| m.body == body))
        };

        // A new attachment: a chunked file, private.
        let content = pseudo_random(3 * 1024 * 1024 + 17, 1);
        let file = da.join("clip.mp4");
        std::fs::write(&file, &content).unwrap();
        let path = file.to_string_lossy().into_owned();
        let sent = alice.send_message(conv.id.clone(), "new".into(), None, vec![path.clone()]).await.unwrap();
        assert!(!sent.attachments[0].public);
        assert_eq!(sent.attachments[0].size, content.len() as u64);
        let view = alice.view(&space).unwrap();
        let attached = &view.messages.last().unwrap().attachments[0];
        assert_eq!(attached.chunked_mode(), Some(false));
        assert!(alice.node.file_complete(attached.blob).await);
        eventually("bob sees it", bob_has("new")).await;
        let got = bob.fetch_attachment(sent.attachments[0].blob.clone()).await.unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), content);
        assert!(bob.node.chunk_store().unwrap().is_pinned(&attached.blob, Some(&space)));

        // The same file again: nothing in common with the first copy ...
        let again = alice.send_message(conv.id.clone(), "again".into(), None, vec![path.clone()]).await.unwrap();
        assert_ne!(again.attachments[0].blob, sent.attachments[0].blob);
        // ... unless it is sent as a public file: then it is one file, whoever sends it.
        let public = |rt: Arc<Runtime>, path: String, body: &'static str| {
            let id = conv.id.clone();
            async move { rt.send_message_with(id, body.into(), None, vec![path.clone()], vec![path]).await.unwrap() }
        };
        let p1 = public(alice.clone(), path.clone(), "public").await;
        assert!(p1.attachments[0].public);
        eventually("bob sees the public one", bob_has("public")).await;
        let copy = db.join("same-clip.mp4");
        std::fs::write(&copy, &content).unwrap();
        let p2 = public(bob.clone(), copy.to_string_lossy().into_owned(), "public too").await;
        assert_eq!(p2.attachments[0].blob, p1.attachments[0].blob, "the same content is the same file");
        let shown = bob.messages(conv.id.clone(), None, None).unwrap();
        assert!(shown.iter().find(|m| m.body == "public").unwrap().attachments[0].public);
        let got = bob.fetch_attachment(p1.attachments[0].blob.clone()).await.unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), content);

        // Forwarding (sending our own copy of an attachment on) reuses its
        // reference: the same file, kept for the other conversation too.
        let group = alice.create_conversation(Some("Group".into()), vec![bob.profile().id]).unwrap();
        let group_space = parse_space(&group.id).unwrap();
        eventually("bob has the group", || bob.conversations().len() == 2).await;
        let mine = sent.attachments[0].local_path.clone().unwrap();
        let forwarded =
            alice.send_message(group.id.clone(), "forwarded".into(), None, vec![mine.clone()]).await.unwrap();
        assert_eq!(forwarded.attachments[0].blob, sent.attachments[0].blob);
        assert_eq!(forwarded.attachments[0].name, "clip.mp4");
        assert!(alice.node.chunk_store().unwrap().is_pinned(&attached.blob, Some(&group_space)));
        eventually("bob keeps it for the group too", || {
            bob.node.chunk_store().unwrap().is_pinned(&attached.blob, Some(&group_space))
        })
        .await;
        assert_eq!(alice.node.chunk_store().unwrap().owners(&attached.blob).len(), 2, "one copy, two conversations");
        // ... unless our copy was changed since: then it is a new file.
        let mut edited = std::fs::read(&mine).unwrap();
        edited[100] ^= 1;
        std::fs::write(&mine, &edited).unwrap();
        let changed = alice.send_message(group.id.clone(), "edited".into(), None, vec![mine]).await.unwrap();
        assert_ne!(changed.attachments[0].blob, sent.attachments[0].blob);

        // An attachment in the older format (one blob, a random nonce).
        let old_content = pseudo_random(300_000, 2);
        let src = da.join("old.bin");
        std::fs::write(&src, &old_content).unwrap();
        let staged = alice.node.blob_staging_path().unwrap();
        let (key, nonce) = (SymKey::generate(), mycel_crypto::random::<24>());
        let (blob, len) =
            crate::files::seal_file(&src, &da.join("old-copy.bin"), &staged, &key, &nonce, ATTACHMENT_AAD, |_| {})
                .unwrap();
        alice.node.add_blob(space, &staged, blob).await.unwrap();
        let old = AttachmentRef {
            blob,
            key: key.0,
            nonce,
            name: "old.bin".into(),
            mime: "application/octet-stream".into(),
            size: len,
        };
        assert_eq!(old.chunked_mode(), None);
        alice.post(space, ChatOp::Text { body: "old".into(), reply_to: None, attachments: vec![old] }).unwrap();
        eventually("bob sees the old one", bob_has("old")).await;
        let shown = bob.messages(conv.id.clone(), None, None).unwrap();
        assert!(!shown.iter().find(|m| m.body == "old").unwrap().attachments[0].public);
        let got = bob.fetch_attachment(blob.to_string()).await.unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), old_content);

        alice.shutdown().await.unwrap();
        bob.shutdown().await.unwrap();
        drop((alice, bob));
        let _ = std::fs::remove_dir_all(da);
        let _ = std::fs::remove_dir_all(db);
    }

    /// Whose files a device holds: its contacts' willingly, strangers'
    /// within a small share, a blocked device's never.
    #[tokio::test(flavor = "multi_thread")]
    async fn files_are_held_for_contacts_and_never_for_blocked_devices() {
        use mycel_crypto::chunked::{Mode, seal_file};
        let dh = std::env::temp_dir().join(format!("mycel-chunked-h-{}", mycel_crypto::random_u64()));
        let holder = Runtime::open(&dh, NetworkMode::Local, Some("Holder".into())).await.unwrap();
        let sender = |name: &'static str| async move {
            let dir = std::env::temp_dir().join(format!("mycel-chunked-s-{}", mycel_crypto::random_u64()));
            let mut opts = NodeOptions::new(NetMode::Local, name);
            opts.blob_dir = Some(dir.clone());
            (Node::spawn(Arc::new(DeviceKeys::generate()), opts).await.unwrap(), dir)
        };
        let (friend, d1) = sender("friend").await;
        let (stranger, d2) = sender("stranger").await;
        let (blocked, d3) = sender("blocked").await;
        holder
            .contacts
            .lock()
            .insert(friend.id(), StoredContact { keys: friend.keys().public(), name: "Friend".into() });
        holder.blocked.lock().insert(blocked.id());
        holder.node.set_cache_budget(64 * 1024 * 1024);
        // 6 MiB: more than a stranger's share (a sixteenth: 4 MiB)
        let data = pseudo_random(6 * 1024 * 1024, 3);
        let mut roots = Vec::new();
        for n in [&friend, &stranger, &blocked] {
            n.add_peer_addr(holder.node.addr());
            let store = n.chunk_store().unwrap();
            let mut session = store.begin_seal();
            let f = seal_file(&Mode::private(), &[], &mut &data[..], |id, b| session.put(id, b), |_| {}).unwrap();
            session.finish(f.root, Hash32([1; 32]));
            roots.push(f.root);
        }
        friend.push_file(holder.keys.sign_pk(), None, roots[0]).await.unwrap();
        assert!(holder.node.file_complete(roots[0]).await);
        assert!(stranger.push_file(holder.keys.sign_pk(), None, roots[1]).await.is_err());
        assert!(blocked.push_file(holder.keys.sign_pk(), None, roots[2]).await.is_err());
        assert!(!holder.node.chunk_store().unwrap().has(&roots[1]));
        assert!(!holder.node.chunk_store().unwrap().has(&roots[2]));
        holder.shutdown().await.unwrap();
        for n in [&friend, &stranger, &blocked] {
            n.shutdown().await.unwrap();
        }
        drop(holder);
        for d in [dh, d1, d2, d3] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}
