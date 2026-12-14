//! Profile photos and the name people nearby see.
use super::*;
use serde_json::{Value, json};

async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    for _ in 0..400 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for: {what}");
}

fn temp_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("mycel-{tag}-{}", mycel_crypto::random_u64()))
}

/// A JPEG-shaped file of `len` bytes (start and end markers around noise).
fn jpeg(len: usize, seed: u8) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
    bytes.extend((0..len - 6).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)));
    bytes.extend([0xFF, 0xD9]);
    bytes
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> String {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_string_lossy().into_owned()
}

async fn pair() -> (Arc<Runtime>, Arc<Runtime>, PathBuf, PathBuf) {
    let (da, db) = (temp_dir("photo-a"), temp_dir("photo-b"));
    let alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
    let bob = Runtime::open(&db, NetworkMode::Local, Some("Bob".into())).await.unwrap();
    alice.add_contact(bob.profile().contact_code_full).unwrap();
    bob.add_contact(alice.profile().contact_code_full).unwrap();
    alice.node.add_peer_addr(bob.node.addr());
    bob.node.add_peer_addr(alice.node.addr());
    (alice, bob, da, db)
}

/// The photo travels like the name: set before any conversation, it goes
/// out with the first ops of a new one; changes reach every conversation;
/// contacts and members show it, and it opens like an attachment.
#[tokio::test(flavor = "multi_thread")]
async fn profile_photos_travel_like_names() {
    let (alice, bob, da, db) = pair().await;
    let me = alice.keys.sign_pk();
    let first = jpeg(60_000, 1);
    let profile = alice.set_photo(Some(write(&da.join("in"), "me.jpg", &first))).await.unwrap();
    let mine = profile.photo.clone().expect("a photo");
    assert_eq!((mine.mime.as_str(), mine.size, mine.public), ("image/jpeg", first.len() as u64, false));
    assert_eq!(std::fs::read(mine.local_path.as_ref().unwrap()).unwrap(), first, "its own copy is kept");
    assert_eq!(alice.fetch_attachment(mine.blob.clone()).await.unwrap(), *mine.local_path.as_ref().unwrap());
    let blob = parse_hash(&mine.blob).unwrap();
    assert!(alice.node.chunk_store().unwrap().is_pinned(&blob, Some(&photo_owner(&me))));

    // A new conversation starts with the name and the photo.
    let bob_id = bob.profile().id;
    let conv = alice.create_conversation(None, vec![bob_id.clone()]).unwrap();
    let space = parse_space(&conv.id).unwrap();
    let view = alice.view(&space).unwrap();
    assert_eq!(view.photos[&me].blob, blob);
    assert_eq!(view.names[&me], "Alice");
    assert!(alice.node.chunk_store().unwrap().is_pinned(&blob, Some(&space)));
    assert_eq!(
        alice.conversation(conv.id.clone()).unwrap().members.iter().find(|m| m.is_me).unwrap().photo,
        Some(mine)
    );

    let alice_id = alice.profile().id;
    let contact_photo = |rt: &Runtime, id: &str| rt.contacts().into_iter().find(|c| c.id == id).and_then(|c| c.photo);
    eventually("bob learns alice's photo", || contact_photo(&bob, &alice_id).is_some()).await;
    let seen = contact_photo(&bob, &alice_id).unwrap();
    assert_eq!(seen.blob, profile.photo.as_ref().unwrap().blob);
    let got = bob.fetch_attachment(seen.blob.clone()).await.unwrap();
    assert_eq!(std::fs::read(&got).unwrap(), first);
    assert_eq!(contact_photo(&bob, &alice_id).unwrap().local_path, Some(got), "then it has a local path");

    // Bob's photo, through dispatch: members show it.
    let bobs = jpeg(30_000, 2);
    let path = write(&db.join("in"), "bob.jpg", &bobs);
    let shown = crate::dispatch::dispatch(&bob, "set_photo", json!({ "path": path })).await.unwrap();
    assert_eq!(shown["photo"]["mime"], "image/jpeg");
    eventually("alice sees bob's photo on the member", || {
        alice.conversation(conv.id.clone()).unwrap().members.iter().any(|m| m.id == bob_id && m.photo.is_some())
    })
    .await;

    // Only a JPEG of at most 256 KB; `path` must be given.
    let png = write(&da.join("in"), "me.png", b"\x89PNG\r\n\x1a\n0000");
    assert!(alice.set_photo(Some(png)).await.unwrap_err().to_string().contains("JPEG"));
    let big = write(&da.join("in"), "big.jpg", &jpeg(256 * 1024 + 1, 3));
    assert!(alice.set_photo(Some(big)).await.unwrap_err().to_string().contains("256 KB"));
    let at_limit = jpeg(256 * 1024, 4);
    alice.set_photo(Some(write(&da.join("in"), "max.jpg", &at_limit))).await.unwrap();
    assert!(crate::dispatch::dispatch(&alice, "set_photo", json!({})).await.is_err());
    eventually("bob sees the change", || {
        contact_photo(&bob, &alice_id).is_some_and(|p| p.size == at_limit.len() as u64)
    })
    .await;

    // Removed: back to initials everywhere; the old file stays with the
    // conversation it was posted to, not with the profile.
    let removed = crate::dispatch::dispatch(&alice, "set_photo", json!({ "path": null })).await.unwrap();
    assert!(removed["photo"].is_null());
    assert!(!alice.node.chunk_store().unwrap().is_pinned(&blob, Some(&photo_owner(&me))));
    assert!(alice.node.chunk_store().unwrap().is_pinned(&blob, Some(&space)));
    eventually("bob sees it removed", || contact_photo(&bob, &alice_id).is_none()).await;
    assert!(!alice.view(&space).unwrap().photos.contains_key(&me));

    // Saved across restarts.
    alice.set_photo(Some(write(&da.join("in"), "again.jpg", &first))).await.unwrap();
    let saved = alice.profile().photo.unwrap().blob;
    alice.shutdown().await.unwrap();
    drop(alice);
    let alice = Runtime::open(&da, NetworkMode::Local, None).await.unwrap();
    assert_eq!(alice.profile().photo.map(|p| p.blob), Some(saved));
    assert_eq!(alice.profile().name, "Alice");

    for rt in [alice, bob] {
        rt.shutdown().await.unwrap();
    }
    let _ = std::fs::remove_dir_all(da);
    let _ = std::fs::remove_dir_all(db);
}

/// An older conversation's Photo can't undo a newer change, even when the
/// clock moved back between them (the same rule as names).
#[tokio::test]
async fn photos_follow_the_signed_history_like_names() {
    let dir = temp_dir("photo-clock");
    let runtime = Runtime::open(&dir, NetworkMode::Local, Some("Clock test".into())).await.unwrap();
    let peer = DeviceKeys::generate().sign_pk();
    let photo =
        |n: u8| AttachmentRef::chunked(Hash32([n; 32]), [n; 32], false, "photo.jpg".into(), "image/jpeg".into(), 1000);
    let item = |ts_ms: u64, id: u8, photo: Option<AttachmentRef>| mycel_sync::FeedItem {
        id: Hash32([id; 32]),
        author: peer,
        author_role: Role::Writer,
        ts_ms,
        deps: vec![],
        body: ChatOp::Photo { photo }.encode(),
    };
    let learn = |items: &[mycel_sync::FeedItem]| runtime.learn_photos(&mycel_kit_chat::reduce(items).photo_history);
    let blob = |rt: &Runtime| rt.photo_of(&peer).map(|p| p.blob);
    let old = item(1000, 1, Some(photo(1)));
    let new = item(900, 2, Some(photo(2)));
    assert!(learn(std::slice::from_ref(&old)));
    assert!(learn(&[old.clone(), new.clone()]));
    assert_eq!(blob(&runtime), Some(Hash32([2; 32]).to_string()));
    assert!(!learn(std::slice::from_ref(&old)), "a stale history can't bring the old photo back");
    assert_eq!(blob(&runtime), Some(Hash32([2; 32]).to_string()));
    let removed = item(800, 3, None);
    assert!(learn(&[old.clone(), new, removed]));
    assert_eq!(blob(&runtime), None);
    assert!(!learn(&[old]));
    assert_eq!(blob(&runtime), None);
    // A reader's photo never counts.
    let reader = mycel_sync::FeedItem { author_role: Role::Reader, ..item(5000, 4, Some(photo(4))) };
    assert!(!learn(&[reader]));
    runtime.shutdown().await.unwrap();
    drop(runtime);
    std::fs::remove_dir_all(dir).unwrap();
}

/// No name is made up: a profile without one has `""`, advertises nothing
/// and introduces itself without one. The nearby setting is off by
/// default, saved, and never changes the contact card.
#[tokio::test]
async fn no_fallback_name_and_the_nearby_name_is_a_choice() {
    let dir = temp_dir("nearby-name");
    let runtime = Runtime::open(&dir, NetworkMode::Local, None).await.unwrap();
    assert_eq!(runtime.profile().name, "");
    assert_eq!(runtime.node.card().name, "");
    assert!(!runtime.show_name_nearby().show_name_nearby);
    let get = crate::dispatch::dispatch(&runtime, "show_name_nearby", Value::Null).await.unwrap();
    assert_eq!(get, json!({ "showNameNearby": false }));

    // Introducing itself without a name posts nothing name-bearing.
    let friend = DeviceKeys::generate();
    runtime.contacts.lock().insert(friend.sign_pk(), StoredContact { keys: friend.public(), name: "Friend".into() });
    let conv = runtime.create_conversation(None, vec![hex_id(&friend.sign_pk())]).unwrap();
    let view = runtime.view(&parse_space(&conv.id).unwrap()).unwrap();
    assert!(view.names.is_empty() && view.photos.is_empty());

    runtime.set_name("Dana".into()).unwrap();
    assert_eq!(runtime.node.card().name, "Dana", "the card always carries the name");
    assert!(!runtime.node.shows_name_nearby());
    let set =
        crate::dispatch::dispatch(&runtime, "set_show_name_nearby", json!({ "showNameNearby": true })).await.unwrap();
    assert_eq!(set, json!({ "showNameNearby": true }));
    assert!(crate::dispatch::dispatch(&runtime, "set_show_name_nearby", json!({ "show": true })).await.is_err());
    runtime.shutdown().await.unwrap();
    drop(runtime);

    let runtime = Runtime::open(&dir, NetworkMode::Local, None).await.unwrap();
    assert!(runtime.show_name_nearby().show_name_nearby, "the choice is saved");
    assert!(runtime.node.shows_name_nearby());
    assert_eq!(runtime.profile().name, "Dana");
    runtime.set_show_name_nearby(false).unwrap();
    assert!(!runtime.node.shows_name_nearby());
    runtime.shutdown().await.unwrap();
    drop(runtime);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Strangers nearby who hide their name stay nameless ("Someone nearby"):
/// never a key. Contacts keep the name they are known by.
#[tokio::test]
async fn strangers_nearby_without_a_name_are_nameless() {
    let dir = temp_dir("nearby-strangers");
    let runtime = Runtime::open(&dir, NetworkMode::Local, Some("Me".into())).await.unwrap();
    let (hidden, shown, contact) =
        (DeviceKeys::generate().sign_pk(), DeviceKeys::generate().sign_pk(), DeviceKeys::generate().public());
    runtime.contacts.lock().insert(contact.sign_pk, StoredContact { keys: contact.clone(), name: "Erin".into() });
    let near = |name: Option<&str>| PeerState {
        name: name.map(str::to_string),
        links: BTreeSet::from([PathKind::Bluetooth]),
        ..Default::default()
    };
    let nearby = runtime.nearby_from_peers(HashMap::from([
        (hidden, near(None)),
        (shown, near(Some("Carol's phone"))),
        (contact.sign_pk, near(None)),
    ]));
    let name = |pk: &SignPk| nearby.iter().find(|p| p.id == hex_id(pk)).unwrap().name.clone();
    assert_eq!(name(&hidden), "");
    assert_eq!(name(&shown), "Carol's phone");
    assert_eq!(name(&contact.sign_pk), "Erin");
    runtime.shutdown().await.unwrap();
    drop(runtime);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The bundle in the published beta (commit 303d7110), from before `Photo`.
const CHAT_RULES_BETA: &[u8] = include_bytes!("../../../mycel-rules/fixtures/chat_rules_beta.wasm");

/// A peer still on the beta's rules refuses every Photo op as malformed.
/// That costs it the photo and nothing else: a refused entry is still a
/// valid, stored envelope (so it is never asked for again), and later
/// entries that list it as a dep are placed by the deps it does have.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_on_older_rules_keeps_receiving_messages_after_a_photo() {
    let (da, db) = (temp_dir("photo-new"), temp_dir("photo-old"));
    let alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
    let options = RuntimeOptions {
        data_dir: db.clone(),
        mode: NetworkMode::Local,
        name: Some("Bob".into()),
        default_name: None,
        keeper: false,
        port: 0,
    };
    let bob = Runtime::open_configured(options, |_, nopts| {
        let beta = mycel_rules::RulesEngine::load(CHAT_RULES_BETA).unwrap();
        nopts.feed_validator = Some(Arc::new(WasmRules(beta)));
    })
    .await
    .unwrap();
    alice.add_contact(bob.profile().contact_code_full).unwrap();
    bob.add_contact(alice.profile().contact_code_full).unwrap();
    alice.node.add_peer_addr(bob.node.addr());
    bob.node.add_peer_addr(alice.node.addr());
    let (alice_pk, bob_id) = (alice.keys.sign_pk(), bob.profile().id);
    let has = |rt: &Arc<Runtime>, id: &str, body: &'static str| {
        let (rt, id) = (rt.clone(), id.to_string());
        move || rt.messages(id.clone(), None, None).is_ok_and(|ms| ms.iter().any(|m| m.body == body))
    };

    let chat = alice.create_conversation(None, vec![bob_id.clone()]).unwrap();
    let space = parse_space(&chat.id).unwrap();
    eventually("bob has the chat", || bob.conversations().iter().any(|c| c.id == chat.id && !c.request)).await;

    // A photo set, then messages: the old peer gets every message.
    alice.set_photo(Some(write(&da.join("in"), "me.jpg", &jpeg(40_000, 5)))).await.unwrap();
    alice.send_message(chat.id.clone(), "after the photo".into(), None, vec![]).await.unwrap();
    eventually("bob gets the message after the photo", has(&bob, &chat.id, "after the photo")).await;
    alice.set_photo(None).await.unwrap();
    alice.send_message(chat.id.clone(), "after removing it".into(), None, vec![]).await.unwrap();
    eventually("bob gets the message after the removal", has(&bob, &chat.id, "after removing it")).await;

    // Bob's replies (after entries he refused) reach Alice.
    bob.send_message(chat.id.clone(), "reply from the old build".into(), None, vec![]).await.unwrap();
    eventually("alice gets bob's reply", has(&alice, &chat.id, "reply from the old build")).await;

    // A conversation that starts with the photo works the same.
    alice.set_photo(Some(write(&da.join("in"), "again.jpg", &jpeg(40_000, 6)))).await.unwrap();
    let group = alice.create_conversation(Some("Group".into()), vec![bob_id]).unwrap();
    let group_space = parse_space(&group.id).unwrap();
    assert!(alice.view(&group_space).unwrap().photos.contains_key(&alice_pk));
    eventually("bob has the group", || bob.conversations().iter().any(|c| c.id == group.id)).await;
    alice.send_message(group.id.clone(), "hello group".into(), None, vec![]).await.unwrap();
    eventually("bob gets the group message", has(&bob, &group.id, "hello group")).await;
    bob.send_message(group.id.clone(), "hi from bob".into(), None, vec![]).await.unwrap();
    eventually("alice gets bob's group message", has(&alice, &group.id, "hi from bob")).await;

    // Bob refused the four Photo ops (set, removed and set again in the
    // chat, and the group's first one), shows no photo, and keeps the
    // refused envelopes: syncing again transfers nothing.
    let refused = |s: &SpaceId| bob.node.with_space(s, |r| r.rule_rejected()).unwrap();
    assert_eq!((refused(&space), refused(&group_space)), (3, 1));
    assert!(bob.view(&space).unwrap().photos.is_empty());
    assert_eq!(bob.view(&space).unwrap().names[&alice_pk], "Alice");
    for s in [space, group_space] {
        assert_eq!(bob.node.sync_with(alice_pk, s, true).await.unwrap().envelopes, 0);
        assert_eq!(alice.node.sync_with(bob.keys.sign_pk(), s, true).await.unwrap().envelopes, 0);
    }

    for rt in [alice, bob] {
        rt.shutdown().await.unwrap();
    }
    let _ = std::fs::remove_dir_all(da);
    let _ = std::fs::remove_dir_all(db);
}

/// A new name or photo isn't posted into a message request the user hasn't
/// answered (that would answer it); accepting the request introduces this
/// device with the name and photo it has then.
#[tokio::test(flavor = "multi_thread")]
async fn names_and_photos_wait_for_a_request_to_be_accepted() {
    let (da, db) = (temp_dir("request-a"), temp_dir("request-b"));
    let alice = Runtime::open(&da, NetworkMode::Local, Some("Alice".into())).await.unwrap();
    let bob = Runtime::open(&db, NetworkMode::Local, Some("Bob".into())).await.unwrap();
    // Bob knows Alice; she doesn't know him: his chat is a request for her.
    let a = bob.add_contact(alice.profile().contact_code_full).unwrap();
    bob.node.add_peer_addr(alice.node.addr());
    let conv = bob.create_conversation(None, vec![a.id]).unwrap();
    bob.send_message(conv.id.clone(), "hi".into(), None, vec![]).await.unwrap();
    eventually("alice gets the request", || alice.conversations().iter().any(|c| c.id == conv.id && c.request)).await;
    let space = parse_space(&conv.id).unwrap();
    let me = alice.keys.sign_pk();

    alice.set_name("Alicia".into()).unwrap();
    let photo = alice.set_photo(Some(write(&da.join("in"), "me.jpg", &jpeg(20_000, 7)))).await.unwrap().photo.unwrap();
    let view = alice.view(&space).unwrap();
    assert!(!view.names.contains_key(&me) && !view.photos.contains_key(&me), "nothing posted into the request");
    assert!(alice.conversations().iter().any(|c| c.id == conv.id && c.request), "still a request");

    alice.accept_request(conv.id.clone()).unwrap();
    let view = alice.view(&space).unwrap();
    assert_eq!(view.names[&me], "Alicia");
    assert_eq!(view.photos[&me].blob, parse_hash(&photo.blob).unwrap());
    let alice_id = alice.profile().id;
    eventually("bob learns her current name and photo", || {
        bob.contacts().iter().any(|c| c.id == alice_id && c.name == "Alicia" && c.photo.is_some())
    })
    .await;
    for rt in [alice, bob] {
        rt.shutdown().await.unwrap();
    }
}
