//! Receipt evidence must still be usable with the other devices offline.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mycel_node::api::{Delivery, NetworkMode};
use mycel_node::{Runtime, RuntimeOptions};

struct Profiles(PathBuf);

impl Profiles {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("mycel-delivery-{}", mycel_node::crypto::random_u64())))
    }
}

impl Drop for Profiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn open(root: &Path, name: &str, keeper: bool) -> Arc<Runtime> {
    Runtime::open_with(RuntimeOptions {
        data_dir: root.join(name),
        mode: NetworkMode::Local,
        name: Some(name.into()),
        default_name: None,
        keeper,
        port: 0,
    })
    .await
    .unwrap()
}

async fn eventually(mut check: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !check() {
        assert!(Instant::now() < end, "timed out waiting for receipt");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

fn status(a: &Runtime, room: &str, msg: &str) -> Delivery {
    a.messages(room.into(), None, None).unwrap().into_iter().find(|m| m.id == msg).unwrap().delivery
}

#[tokio::test(flavor = "multi_thread")]
async fn sent_and_delivered_remain_earned_across_offline_restart_and_new_group_members() {
    let profiles = Profiles::new();
    let root = &profiles.0;
    let a = open(root, "sender", false).await;
    let b = open(root, "reader", false).await;
    let k = open(root, "keeper", true).await;
    let reader = a.add_contact(b.profile().contact_code_full).unwrap().id;
    let keeper = a.add_contact(k.profile().contact_code_full).unwrap().id;
    let room = a.create_conversation(Some("Team".into()), vec![reader]).unwrap().id;
    a.add_keeper(room.clone(), keeper).unwrap();
    let m1 = a.send_message(room.clone(), "delivered".into(), None, vec![]).await.unwrap();
    eventually(|| status(&a, &room, &m1.id) == Delivery::Delivered).await;
    b.shutdown().await.unwrap();
    drop(b);
    let m2 = a.send_message(room.clone(), "held by keeper".into(), None, vec![]).await.unwrap();
    eventually(|| status(&a, &room, &m2.id) == Delivery::Sent).await;
    let details = a.message_delivery_details(room.clone(), m2.id.clone()).unwrap().recipients;
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].name, "reader");
    assert_eq!(details[0].delivery, Delivery::Local);
    k.shutdown().await.unwrap();
    drop(k);
    a.shutdown().await.unwrap();
    drop(a);
    let a = open(root, "sender", false).await;
    assert_eq!(status(&a, &room, &m1.id), Delivery::Delivered);
    assert_eq!(status(&a, &room, &m2.id), Delivery::Sent);
    let c = open(root, "later reader", false).await;
    let card = c.profile().contact_code_full;
    c.shutdown().await.unwrap();
    let newcomer = a.add_contact(card).unwrap().id;
    a.add_members(room.clone(), vec![newcomer]).unwrap();
    assert_eq!(status(&a, &room, &m1.id), Delivery::Delivered);
    assert_eq!(status(&a, &room, &m2.id), Delivery::Sent);
    a.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn disabling_receipts_clears_unread_locally_and_survives_restart() {
    let profiles = Profiles::new();
    let sender = open(&profiles.0, "sender", false).await;
    let reader = open(&profiles.0, "reader", false).await;
    let other = sender.add_contact(reader.profile().contact_code_full).unwrap().id;
    reader.add_contact(sender.profile().contact_code_full).unwrap();
    reader.set_chat_privacy(Some(false), Some(false)).unwrap();
    let chat = sender.create_conversation(None, vec![other]).unwrap().id;
    let first = sender.send_message(chat.clone(), "first".into(), None, vec![]).await.unwrap();
    eventually(|| reader.conversation(chat.clone()).is_ok_and(|c| c.unread == 1)).await;
    reader.mark_read(chat.clone()).unwrap();
    eventually(|| reader.conversation(chat.clone()).unwrap().unread == 0).await;
    eventually(|| status(&sender, &chat, &first.id) == Delivery::Delivered).await;
    let reply = reader.send_message(chat.clone(), "reply with private reads".into(), None, vec![]).await.unwrap();
    eventually(|| sender.messages(chat.clone(), None, None).unwrap().iter().any(|m| m.id == reply.id)).await;
    assert_eq!(status(&sender, &chat, &first.id), Delivery::Delivered);
    reader.shutdown().await.unwrap();
    drop(reader);
    let reader = open(&profiles.0, "reader", false).await;
    assert!(!reader.chat_privacy().read_receipts && !reader.chat_privacy().typing);
    assert_eq!(reader.conversation(chat.clone()).unwrap().unread, 0);
    assert_eq!(status(&sender, &chat, &first.id), Delivery::Delivered);
    reader.set_chat_privacy(Some(true), None).unwrap();
    let second = sender.send_message(chat.clone(), "second".into(), None, vec![]).await.unwrap();
    eventually(|| reader.conversation(chat.clone()).unwrap().unread == 1).await;
    reader.mark_read(chat.clone()).unwrap();
    eventually(|| status(&sender, &chat, &second.id) == Delivery::Read).await;
    reader.shutdown().await.unwrap();
    sender.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pair_can_compare_keys_and_block_an_established_chat() {
    let dir = Profiles::new();
    let a = open(&dir.0, "alpha", false).await;
    let b = open(&dir.0, "beta", false).await;
    let alice = a.profile().id;
    let bob = a.add_contact(b.profile().contact_code_full).unwrap().id;
    let room = a.create_conversation(None, vec![bob.clone()]).unwrap().id;
    eventually(|| b.conversations().iter().any(|c| c.id == room)).await;
    b.allow_request(room.clone(), false).unwrap();
    let code = a.contact_verification(&bob, None).unwrap();
    assert_eq!(b.contact_verification(&alice, None).unwrap(), code);
    assert!(b.contact_verification(&alice, Some("wrong code")).is_err());
    assert_eq!(b.contact_verification(&alice, code["fingerprint"].as_str()).unwrap()["verified"], true);
    b.set_peer_blocked(&alice, true).unwrap();
    assert!(b.conversations().is_empty());
    assert!(b.alert_route(&room).is_none());
    assert!(b.send_message(room.clone(), "blocked".into(), None, vec![]).await.is_err());
    b.set_peer_blocked(&alice, false).unwrap();
    assert_eq!(b.conversation(room).unwrap().title, "alpha");
    a.shutdown().await.unwrap();
    b.shutdown().await.unwrap();
}
