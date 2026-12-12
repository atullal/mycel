use mycel_node::{Runtime, api::NetworkMode};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

fn command(rt: &Runtime, cmd: &str, args: Value) -> Value {
    rt.device_link_command(cmd, args).unwrap()
}
fn code(value: &Value) -> String {
    value["code"].as_str().unwrap().to_string()
}
async fn eventually(mut found: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(15), async {
        while !found() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("expected peer state");
}

#[tokio::test(flavor = "multi_thread")]
async fn separately_keyed_companion_gets_only_approved_group_and_loses_access_on_revoke() {
    let home = tempfile::tempdir().unwrap();
    let path = |name: &str| home.path().join(name);
    let owner = Runtime::open(path("owner"), NetworkMode::Local, Some("Owner".into())).await.unwrap();
    let friend = Runtime::open(path("friend"), NetworkMode::Local, Some("Friend".into())).await.unwrap();
    let mut companion = Runtime::open(path("companion"), NetworkMode::Local, Some("Companion".into())).await.unwrap();
    let outsider = Runtime::open(path("outsider"), NetworkMode::Local, Some("Other".into())).await.unwrap();
    for a in [&owner, &friend, &companion] {
        for b in [&owner, &friend, &companion] {
            if !Arc::ptr_eq(a, b) {
                a.node().add_peer_addr(b.node().addr());
            }
        }
    }
    owner.add_contact(friend.profile().contact_code_full).unwrap();
    let dm = owner.create_conversation(None, vec![friend.profile().id]).unwrap();
    let group = owner.create_conversation(Some("Chosen group".into()), vec![friend.profile().id]).unwrap();
    let other = owner.create_conversation(Some("Private group".into()), vec![friend.profile().id]).unwrap();
    let before = owner.send_message(group.id.clone(), "Shared history".into(), None, vec![]).await.unwrap();
    let peer = companion.profile().id.clone();
    assert_ne!(owner.profile().id, peer);
    assert!(owner.device_link_command("link_offer", json!({"groups":[dm.id]})).is_err());
    let invitation = code(&command(&owner, "link_offer", json!({"groups":[group.id]})));
    let view = command(&companion, "link_preview", json!({"code":invitation}));
    assert_eq!(view["step"], "accept");
    assert_eq!(view["groups"][0]["title"], "Chosen group");
    assert!(owner.device_link_command("link_confirm", json!({"code":invitation})).is_err());
    let response = code(&command(&companion, "link_confirm", json!({"code":invitation})));
    assert!(!owner.conversation(group.id.clone()).unwrap().members.iter().any(|m| m.id == peer));
    assert!(outsider.device_link_command("link_confirm", json!({"code":response})).is_err());
    assert_eq!(command(&owner, "link_preview", json!({"code":response}))["name"], "Companion");
    let receipt = code(&command(&owner, "link_confirm", json!({"code":response})));
    assert_eq!(code(&command(&owner, "link_confirm", json!({"code":response}))), receipt);
    assert!(outsider.device_link_command("link_confirm", json!({"code":receipt})).is_err());
    assert_eq!(command(&companion, "link_confirm", json!({"code":receipt}))["step"], "linked");
    eventually(|| companion.messages(group.id.clone(), None, None).is_ok_and(|m| m.iter().any(|v| v.id == before.id)))
        .await;
    eventually(|| companion.conversation(group.id.clone()).is_ok_and(|c| !c.request)).await;
    let posted = companion.send_message(group.id.clone(), "From my own identity".into(), None, vec![]).await.unwrap();
    eventually(|| {
        owner.messages(group.id.clone(), None, None).unwrap().iter().any(|m| m.id == posted.id && m.author == peer)
    })
    .await;
    assert!(companion.conversation(dm.id.clone()).is_err());
    assert!(companion.conversation(other.id.clone()).is_err());
    companion.shutdown().await.unwrap();
    drop(companion);
    companion = Runtime::open(path("companion"), NetworkMode::Local, None).await.unwrap();
    owner.node().add_peer_addr(companion.node().addr());
    companion.node().add_peer_addr(owner.node().addr());
    assert_eq!(companion.profile().id, peer);
    assert_eq!(command(&companion, "link_devices", json!({}))[0]["id"], owner.profile().id);
    assert_eq!(command(&owner, "link_revoke", json!({"id":peer}))["remaining"], json!([]));
    assert!(!owner.conversation(group.id.clone()).unwrap().members.iter().any(|m| m.id == peer));
    assert!(owner.device_link_command("link_confirm", json!({"code":response})).is_err());
    assert!(companion.device_link_command("link_confirm", json!({"code":receipt})).is_err());
    assert!(command(&owner, "link_devices", json!({})).as_array().unwrap().is_empty());
    for rt in [owner, companion, friend, outsider] {
        rt.shutdown().await.unwrap();
    }
}

fn pair(owner: &Runtime, companion: &Runtime) {
    let invitation = code(&command(owner, "link_offer", json!({"groups":[]})));
    let response = code(&command(companion, "link_confirm", json!({"code":invitation})));
    let receipt = code(&command(owner, "link_confirm", json!({"code":response})));
    command(companion, "link_confirm", json!({"code":receipt}));
}

#[tokio::test(flavor = "multi_thread")]
async fn both_people_consent_to_separate_forward_only_private_continuation_and_revoke_devices() {
    let home = tempfile::tempdir().unwrap();
    let mut peers = vec![];
    for name in ["Alice", "Bob", "Alice tablet", "Bob laptop"] {
        peers.push(Runtime::open(home.path().join(name), NetworkMode::Local, Some(name.into())).await.unwrap());
    }
    let [a, b, c, d] = &peers[..] else { unreachable!() };
    for x in &peers {
        for y in &peers {
            if !Arc::ptr_eq(x, y) {
                x.node().add_peer_addr(y.node().addr());
            }
        }
    }
    a.add_contact(b.profile().contact_code_full).unwrap();
    // Bob allows the original chat without adding Alice as a saved contact.
    // The new room can consequently arrive as a provisional stranger request.
    pair(a, c);
    pair(b, d);
    let source = a.create_conversation(None, vec![b.profile().id]).unwrap().id;
    let old = a.send_message(source.clone(), "Original private message".into(), None, vec![]).await.unwrap();
    eventually(|| b.messages(source.clone(), None, None).is_ok_and(|v| v.iter().any(|m| m.id == old.id))).await;
    if b.conversation(source.clone()).unwrap().request {
        b.allow_request(source.clone(), false).unwrap();
    }
    let cid = c.profile().id;
    let did = d.profile().id;
    let offer = code(&command(a, "direct_share_offer", json!({"id":source,"devices":[cid]})));
    let proposal = command(b, "direct_share_preview", json!({"id":source,"code":offer}));
    assert_eq!(proposal["step"], "accept");
    assert_eq!(proposal["devices"][0]["id"], cid);
    assert!(c.device_link_command("direct_share_confirm", json!({"id":source,"code":offer})).is_err());
    let reply = code(&command(b, "direct_share_confirm", json!({"id":source,"code":offer,"devices":[did]})));
    assert_eq!(command(a, "direct_share_preview", json!({"id":source,"code":reply}))["devices"][0]["id"], did);
    assert_eq!(a.conversations().iter().filter(|c| !c.direct).count(), 0);
    let approved = command(a, "direct_share_confirm", json!({"id":source,"code":reply}));
    let receipt = code(&approved);
    let room = approved["conversation"].as_str().unwrap().to_string();
    assert_ne!(room, source);
    assert_eq!(command(a, "direct_share_confirm", json!({"id":source,"code":reply}))["conversation"], room);
    eventually(|| b.conversation(room.clone()).is_ok_and(|v| v.my_role == Some(mycel_node::api::MemberRole::Admin)))
        .await;
    let consent = command(b, "direct_share_confirm", json!({"id":source,"code":receipt}));
    assert_eq!(consent["conversation"], room);
    assert!(!b.conversation(room.clone()).unwrap().request);
    assert_eq!(consent["title"], approved["title"]);
    let post = a.send_message(room.clone(), "From here on".into(), None, vec![]).await.unwrap();
    for companion in [c, d] {
        eventually(|| companion.messages(room.clone(), None, None).is_ok_and(|v| v.iter().any(|m| m.id == post.id)))
            .await;
        eventually(|| companion.conversation(room.clone()).is_ok_and(|c| !c.request)).await;
        assert!(companion.conversation(source.clone()).is_err());
        assert!(!companion.messages(room.clone(), None, None).unwrap().iter().any(|m| m.id == old.id));
        let sent = companion.send_message(room.clone(), "My own signature".into(), None, vec![]).await.unwrap();
        eventually(|| {
            a.messages(room.clone(), None, None)
                .unwrap()
                .iter()
                .any(|m| m.id == sent.id && m.author == companion.profile().id)
        })
        .await;
    }
    assert_eq!(command(a, "link_devices", json!({}))[0]["groups"][0]["id"], room);
    eventually(|| {
        command(c, "link_devices", json!({}))[0]["groups"].as_array().unwrap().iter().any(|g| g["id"] == room)
    })
    .await;
    assert!(a.conversation(source.clone()).unwrap().direct);
    assert!(b.conversation(source.clone()).unwrap().direct);
    assert_eq!(command(b, "link_revoke", json!({"id":did}))["state"], "revoked");
    eventually(|| !a.conversation(room.clone()).unwrap().members.iter().any(|m| m.id == did)).await;
    assert_eq!(command(a, "link_revoke", json!({"id":cid}))["state"], "revoked");
    assert!(!a.conversation(room.clone()).unwrap().members.iter().any(|m| m.id == cid));
    command(a, "direct_share_confirm", json!({"id":source,"code":reply}));
    command(b, "direct_share_confirm", json!({"id":source,"code":receipt}));
    assert!(!a.conversation(room.clone()).unwrap().members.iter().any(|m| m.id == cid || m.id == did));
    let future = a.send_message(room.clone(), "After removal".into(), None, vec![]).await.unwrap();
    eventually(|| b.messages(room.clone(), None, None).unwrap().iter().any(|m| m.id == future.id)).await;
    for companion in [c, d] {
        assert!(!companion.messages(room.clone(), None, None).unwrap().iter().any(|m| m.id == future.id));
    }
    assert!(a.messages(source, None, None).unwrap().iter().any(|m| m.id == old.id));
    for rt in peers {
        rt.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_persons_one_linked_recipient_satisfies_delivery_and_read_across_restart() {
    use mycel_node::api::Delivery;
    let home = tempfile::tempdir().unwrap();
    let open = |name: &'static str| Runtime::open(home.path().join(name), NetworkMode::Local, Some(name.into()));
    let (a, b, c, d) =
        (open("A").await.unwrap(), open("B").await.unwrap(), open("C").await.unwrap(), open("D").await.unwrap());
    for x in [&a, &b, &c, &d] {
        for y in [&a, &b, &c, &d] {
            if !Arc::ptr_eq(x, y) {
                x.node().add_peer_addr(y.node().addr());
            }
        }
    }
    a.add_contact(b.profile().contact_code_full).unwrap();
    b.add_contact(a.profile().contact_code_full).unwrap();
    pair(&a, &c);
    pair(&b, &d);
    let source = a.create_conversation(None, vec![b.profile().id]).unwrap().id;
    let old = a.send_message(source.clone(), "Only the original pair".into(), None, vec![]).await.unwrap();
    eventually(|| b.messages(source.clone(), None, None).is_ok_and(|v| v.iter().any(|m| m.id == old.id))).await;
    let offer = code(&command(&a, "direct_share_offer", json!({"id":source,"devices":[c.profile().id]})));
    let response =
        code(&command(&b, "direct_share_confirm", json!({"id":source,"code":offer,"devices":[d.profile().id]})));
    let approved = command(&a, "direct_share_confirm", json!({"id":source,"code":response}));
    let room = approved["conversation"].as_str().unwrap().to_string();
    eventually(|| b.conversation(room.clone()).is_ok_and(|v| v.my_role == Some(mycel_node::api::MemberRole::Admin)))
        .await;
    command(&b, "direct_share_confirm", json!({"id":source,"code":code(&approved)}));
    for rt in [&a, &b, &c, &d] {
        eventually(|| rt.conversation(room.clone()).is_ok_and(|v| !v.request && v.members.len() == 4)).await;
    }
    for rt in [b, d] {
        rt.shutdown().await.unwrap();
    }
    // The sender's own primary stores a copy. Neither of the other person's devices is online.
    let post = c.send_message(room.clone(), "Only my primary at first".into(), None, vec![]).await.unwrap();
    let delivery = |rt: &Runtime| {
        rt.messages(room.clone(), None, None).unwrap().into_iter().find(|m| m.id == post.id).unwrap().delivery
    };
    eventually(|| delivery(&c) == Delivery::Sent).await;
    a.mark_read(room.clone()).unwrap();
    let ack = a.send_message(room.clone(), "Own side also read it".into(), None, vec![]).await.unwrap();
    eventually(|| c.messages(room.clone(), None, None).unwrap().iter().any(|m| m.id == ack.id)).await;
    assert_eq!(delivery(&c), Delivery::Sent);
    let details = |rt: &Runtime| {
        serde_json::to_value(rt.message_delivery_details(room.clone(), post.id.clone()).unwrap()).unwrap()
    };
    assert_eq!(details(&c), json!({"recipients":[{"name":"B","delivery":"local"}]}));
    a.shutdown().await.unwrap();
    drop(a);
    let d = open("D").await.unwrap();
    d.node().add_peer_addr(c.node().addr());
    c.node().add_peer_addr(d.node().addr());
    eventually(|| delivery(&c) == Delivery::Delivered).await;
    assert!(d.messages(room.clone(), None, None).unwrap().iter().any(|m| m.id == post.id));
    assert!(d.conversation(source.clone()).is_err() && c.conversation(source.clone()).is_err());
    assert_eq!(details(&c), json!({"recipients":[{"name":"B","delivery":"delivered"}]}));
    assert!(d.message_delivery_details(room.clone(), post.id.clone()).is_err());
    d.mark_read(room.clone()).unwrap();
    eventually(|| delivery(&c) == Delivery::Read).await;
    d.shutdown().await.unwrap();
    drop(d);
    c.shutdown().await.unwrap();
    drop(c);
    let c = open("C").await.unwrap();
    assert_eq!(delivery(&c), Delivery::Read);
    let response = mycel_node::dispatch::dispatch(&c, "message_delivery_details", json!({"id":room,"message":post.id}))
        .await
        .unwrap();
    assert_eq!(response, json!({"recipients":[{"name":"B","delivery":"read"}]}));
    c.shutdown().await.unwrap();
}
