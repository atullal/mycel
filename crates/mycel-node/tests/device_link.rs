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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn empty_offer_needs_local_companions_and_keeps_the_recipients_signed_selection() {
    let home = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(home.path().join(name), NetworkMode::Local, Some("Laptop".into()));
    let (sender, recipient) = (open("sender").await.unwrap(), open("recipient").await.unwrap());
    connect_devices(&sender, &recipient);
    sender.add_contact(recipient.profile().contact_code_full).unwrap();
    recipient.add_contact(sender.profile().contact_code_full).unwrap();
    let source = sender.create_conversation(None, vec![recipient.profile().id]).unwrap().id;
    sender.send_message(source.clone(), "Private".into(), None, vec![]).await.unwrap();
    eventually(|| recipient.conversation(source.clone()).is_ok_and(|c| c.active && c.direct && !c.request)).await;

    // Being linked as a companion does not let us grant access to our owner.
    let owner = open("owner").await.unwrap();
    pair(&owner, &recipient);
    let owner_id = owner.profile().id;
    assert!(recipient.device_link_command("direct_share_offer", json!({"id":source,"devices":[owner_id]})).is_err());
    owner.shutdown().await.unwrap();

    let mut ids = vec![];
    for index in 0..7 {
        let companion = open(&format!("companion-{index}")).await.unwrap();
        pair(&recipient, &companion);
        ids.push(companion.profile().id);
        companion.shutdown().await.unwrap();
    }
    let offer = code(&command(&sender, "direct_share_offer", json!({"id":source,"devices":[]})));
    let preview = command(&recipient, "direct_share_preview", json!({"id":source,"code":offer}));
    assert_eq!(preview["step"], "accept");
    assert_eq!(preview["devices"], json!([]));
    assert!(preview.get("ownDevices").is_none());
    let accept = |selection: &[String]| {
        recipient.device_link_command("direct_share_confirm", json!({"id":source,"code":offer,"devices":selection}))
    };
    assert!(accept(&[]).is_err());
    assert!(accept(&ids).is_err());
    assert!(accept(&[owner_id]).is_err());
    assert!(accept(&[ids[0].clone(), ids[0].clone()]).is_err());
    assert_eq!(command(&recipient, "direct_share_state", json!({"id":source}))["step"], "none");

    // Identical names must not merge distinct approvals. Replaying an offer
    // cannot replace those approvals with a seventh device.
    let response = code(&accept(&ids[..6]).unwrap());
    assert!(recipient.device_link_command("direct_share_preview", json!({"id":source,"code":offer})).is_err());
    assert!(accept(&ids[1..]).is_err());
    assert_eq!(code(&accept(&ids[..6]).unwrap()), response);
    let mut reordered = ids[..6].to_vec();
    reordered.reverse();
    assert_eq!(code(&accept(&reordered).unwrap()), response);
    let approved: Vec<_> = ids[..6].iter().map(|id| json!({"name":"Laptop","id":id})).collect();
    let authorize = command(&sender, "direct_share_preview", json!({"id":source,"code":response}));
    assert_eq!(authorize["step"], "authorize");
    assert_eq!(authorize["devices"], json!(approved));
    assert_eq!(authorize["ownDevices"], json!([]));
    let grant = command(&sender, "direct_share_confirm", json!({"id":source,"code":response}));
    let receipt = code(&grant);
    let finish = command(&recipient, "direct_share_preview", json!({"id":source,"code":receipt}));
    assert_eq!(finish["step"], "finish");
    assert_eq!(finish["devices"], json!([]));
    assert_eq!(finish["ownDevices"], json!(approved));

    // A link revoked after approval must not be added when the receipt arrives.
    command(&recipient, "link_revoke", json!({"id":ids[0]}));
    assert!(accept(&ids[..6]).is_err());
    let room = grant["conversation"].as_str().unwrap().to_owned();
    eventually(|| {
        recipient.conversation(room.clone()).is_ok_and(|c| c.my_role == Some(mycel_node::api::MemberRole::Admin))
    })
    .await;
    command(&recipient, "direct_share_confirm", json!({"id":source,"code":receipt,"devices":[ids[6]]}));
    let members = recipient.conversation(room).unwrap().members;
    for (index, id) in ids.iter().enumerate() {
        assert_eq!(members.iter().any(|member| member.id == *id), (1..6).contains(&index));
    }
    sender.shutdown().await.unwrap();
    recipient.shutdown().await.unwrap();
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
    // The timeline can arrive before invitation processing exposes the chat.
    eventually(|| {
        b.conversation(source.clone()).is_ok_and(|chat| chat.active && chat.direct)
            && b.messages(source.clone(), None, None).is_ok_and(|v| v.iter().any(|m| m.id == old.id))
    })
    .await;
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
    let authorize = command(a, "direct_share_preview", json!({"id":source,"code":reply}));
    assert_eq!(authorize["devices"][0]["id"], did);
    assert_eq!(authorize["ownDevices"], proposal["devices"]);
    assert_eq!(a.conversations().iter().filter(|c| !c.direct).count(), 0);
    let approved = command(a, "direct_share_confirm", json!({"id":source,"code":reply}));
    let receipt = code(&approved);
    let room = approved["conversation"].as_str().unwrap().to_string();
    assert_ne!(room, source);
    // Never expose a new private continuation as an ordinary group, including
    // before the second owner's roster has arrived.
    let outsider = Runtime::open(home.path().join("Other"), NetworkMode::Local, None).await.unwrap();
    let forbid_extra_readers = |admin: &Runtime| {
        assert!(!admin.conversation(room.clone()).unwrap().can_invite_by_code);
        for history in [false, true] {
            assert!(admin.device_link_command("link_offer", json!({"groups":[room],"fullHistory":history})).is_err());
        }
        admin.add_contact(outsider.profile().contact_code_full).unwrap();
        assert!(admin.add_members(room.clone(), vec![outsider.profile().id]).is_err());
        assert!(!admin.conversation(room.clone()).unwrap().members.iter().any(|m| m.id == outsider.profile().id));
    };
    forbid_extra_readers(a);
    assert!(mycel_node::dispatch::dispatch(a, "group_invite_create", json!({"id":room})).await.is_err());
    assert_eq!(command(a, "direct_share_confirm", json!({"id":source,"code":reply}))["conversation"], room);
    eventually(|| b.conversation(room.clone()).is_ok_and(|v| v.my_role == Some(mycel_node::api::MemberRole::Admin)))
        .await;
    let finish = command(b, "direct_share_preview", json!({"id":source,"code":receipt}));
    assert_eq!(finish["devices"], authorize["ownDevices"]);
    assert_eq!(finish["ownDevices"], authorize["devices"]);
    let consent = command(b, "direct_share_confirm", json!({"id":source,"code":receipt}));
    assert_eq!(consent["conversation"], room);
    assert!(!b.conversation(room.clone()).unwrap().request);
    assert_eq!(consent["title"], approved["title"]);
    for admin in [a, b] {
        eventually(|| admin.conversation(room.clone()).is_ok_and(|v| v.members.len() == 4)).await;
        forbid_extra_readers(admin);
    }
    outsider.shutdown().await.unwrap();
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
    // The timeline can arrive before invitation processing exposes the chat.
    eventually(|| {
        b.conversation(source.clone()).is_ok_and(|chat| chat.active && chat.direct && !chat.request)
            && b.messages(source.clone(), None, None).is_ok_and(|v| v.iter().any(|m| m.id == old.id))
    })
    .await;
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

#[tokio::test(flavor = "multi_thread")]
async fn link_two_existing_profiles_without_merging_their_private_history() {
    let root = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, None);
    let (phone, laptop, friend) =
        (open("phone").await.unwrap(), open("laptop").await.unwrap(), open("friend").await.unwrap());
    let connect = |a: &Runtime, b: &Runtime| {
        a.node().add_peer_addr(b.node().addr());
        b.node().add_peer_addr(a.node().addr());
    };
    let has = |app: &Runtime, chat: &String, msg: &String| {
        app.messages(chat.clone(), None, None).is_ok_and(|v| v.iter().any(|m| &m.id == msg))
    };
    let mut originals = vec![];
    for (app, name) in [(&phone, "My phone"), (&laptop, "My laptop")] {
        app.set_name(name.into()).unwrap();
        connect(app, &friend);
        app.add_contact(friend.profile().contact_code_full).unwrap();
        friend.add_contact(app.profile().contact_code_full).unwrap();
        let chat = app.create_conversation(None, vec![friend.profile().id]).unwrap().id;
        let msg = app.send_message(chat.clone(), name.into(), None, vec![]).await.unwrap();
        eventually(|| has(&friend, &chat, &msg.id)).await;
        let notes = app.self_chat().unwrap().id;
        let note = app.send_message(notes.clone(), "Personal note".into(), None, vec![]).await.unwrap();
        originals.push((app.profile().id, name, chat, msg.id, notes, note.id));
    }
    let group = phone.create_conversation(Some("Trip".into()), vec![friend.profile().id]).unwrap().id;
    let old = phone.send_message(group.clone(), "Before linking".into(), None, vec![]).await.unwrap();
    connect(&phone, &laptop);
    let invite = code(&command(&phone, "link_offer", json!({"groups":[group]})));
    let reply = code(&command(&laptop, "link_confirm", json!({"code":invite})));
    let receipt = code(&command(&phone, "link_confirm", json!({"code":reply})));
    assert_eq!(command(&laptop, "link_confirm", json!({"code":receipt}))["step"], "linked");
    eventually(|| has(&laptop, &group, &old.id)).await;
    for app in [phone, laptop] {
        app.shutdown().await.unwrap();
    }
    let (phone, laptop) = (open("phone").await.unwrap(), open("laptop").await.unwrap());
    connect(&phone, &laptop);
    connect(&phone, &friend);
    connect(&laptop, &friend);
    let source = originals[0].2.clone();
    let private_ids = [originals[0].3.clone(), originals[1].3.clone()];
    for ((app, other), (id, name, chat, msg, notes, note)) in
        [(&phone, &laptop), (&laptop, &phone)].into_iter().zip(originals)
    {
        assert_eq!(app.profile().id, id);
        assert_eq!(app.profile().name, name);
        assert_eq!(command(app, "link_devices", json!({}))[0]["id"], other.profile().id);
        assert_eq!(app.create_conversation(None, vec![friend.profile().id]).unwrap().id, chat);
        assert!(has(app, &chat, &msg));
        assert!(other.conversation(chat).is_err());
        assert_eq!(app.self_chat().unwrap().id, notes);
        assert!(has(app, &notes, &note));
        assert!(other.conversation(notes).is_err());
        let sent = app.send_message(group.clone(), "After restart".into(), None, vec![]).await.unwrap();
        eventually(|| has(other, &group, &sent.id)).await;
    }
    // Both devices already talked to this same contact. Consent should
    // open a new conversation without combining either original history.
    let offer = code(&command(&phone, "direct_share_offer", json!({"id":source,"devices":[laptop.profile().id]})));
    let reply = code(&command(&friend, "direct_share_confirm", json!({"id":source,"code":offer,"devices":[]})));
    let granted = command(&phone, "direct_share_confirm", json!({"id":source,"code":reply}));
    let room = granted["conversation"].as_str().unwrap().to_owned();
    eventually(|| {
        friend.conversation(room.clone()).is_ok_and(|c| c.my_role == Some(mycel_node::api::MemberRole::Admin))
    })
    .await;
    command(&friend, "direct_share_confirm", json!({"id":source,"code":code(&granted)}));
    eventually(|| laptop.conversation(room.clone()).is_ok_and(|c| !c.request)).await;
    let new = laptop.send_message(room.clone(), "Shared from here".into(), None, vec![]).await.unwrap();
    for app in [&phone, &laptop, &friend] {
        eventually(|| has(app, &room, &new.id)).await;
        assert!(private_ids.iter().all(|id| !has(app, &room, id)));
    }
    for app in [phone, laptop, friend] {
        app.shutdown().await.unwrap();
    }
}

fn connect_devices(a: &Runtime, b: &Runtime) {
    a.node().add_peer_addr(b.node().addr());
    b.node().add_peer_addr(a.node().addr());
}

fn history_pair(a: &Runtime, b: &Runtime) {
    let mut token = code(&command(a, "link_offer", json!({"groups":[],"fullHistory":true})));
    for (rt, stage) in [(b, "accept"), (a, "approve"), (b, "finish")] {
        let preview = command(rt, "link_preview", json!({"code":token}));
        assert_eq!(preview["fullHistory"], true, "{stage}");
        assert!(rt.device_link_command("link_confirm", json!({"code":token})).is_err());
        let result = command(rt, "link_confirm", json!({"code":token,"fullHistory":true}));
        if stage == "finish" {
            assert_eq!(result["step"], "linked");
        } else {
            token = code(&result);
        }
    }
}

async fn ui(rt: &Runtime, action: &str, args: Value) -> Value {
    mycel_node::dispatch::dispatch(rt, action, args).await.unwrap()
}

async fn wait_for_text(rt: &Runtime, body: &str) -> String {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let chats = ui(rt, "list_conversations", json!({})).await;
            for row in chats.as_array().unwrap() {
                let messages = ui(rt, "list_messages", json!({"id":row["id"]})).await;
                if messages.as_array().unwrap().iter().any(|m| m["body"] == body) {
                    return row["id"].as_str().unwrap().to_string();
                }
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("missing {body}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn linked_devices_continue_one_original_contact_thread_and_merge_existing_notes() {
    let root = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, Some(name.into()));
    let (phone, laptop, contact) =
        (open("phone").await.unwrap(), open("laptop").await.unwrap(), open("friend").await.unwrap());
    connect_devices(&phone, &contact);
    phone.add_contact(contact.profile().contact_code_full).unwrap();
    contact.add_contact(phone.profile().contact_code_full).unwrap();
    let original = phone.create_conversation(None, vec![contact.profile().id]).unwrap().id;
    phone.send_message(original.clone(), "Before linking".into(), None, vec![]).await.unwrap();
    assert_eq!(wait_for_text(&contact, "Before linking").await, original);
    let a = phone.self_chat().unwrap().id;
    let b = laptop.self_chat().unwrap().id;
    phone.send_message(a.clone(), "phone note".into(), None, vec![]).await.unwrap();
    laptop.send_message(b.clone(), "laptop note".into(), None, vec![]).await.unwrap();
    connect_devices(&phone, &laptop);
    history_pair(&phone, &laptop);
    let mirror = wait_for_text(&laptop, "Before linking").await;
    assert_eq!(phone.contacts().len(), 1);
    assert_eq!(contact.contacts().len(), 1);
    assert!(laptop.contacts().is_empty());
    assert_ne!(mirror, original);
    assert_eq!(ui(&laptop, "get_conversation", json!({"id":mirror})).await["linkedCopy"], true);
    assert_eq!(wait_for_text(&phone, "laptop note").await, a);
    assert_eq!(wait_for_text(&laptop, "phone note").await, b);
    contact.send_message(original.clone(), "Only addressed to phone".into(), None, vec![]).await.unwrap();
    assert_eq!(wait_for_text(&laptop, "Only addressed to phone").await, mirror);
    assert_eq!(ui(&laptop, "get_conversation", json!({"id":mirror})).await["unread"], 1);
    ui(&laptop, "mark_read", json!({"id":mirror})).await;
    assert_eq!(ui(&laptop, "get_conversation", json!({"id":mirror})).await["unread"], 0);
    phone.shutdown().await.unwrap();
    drop(phone);
    let draft = json!({"id":mirror,"body":"Sent offline"});
    ui(&laptop, "send_message", draft).await;
    assert_eq!(wait_for_text(&laptop, "Sent offline").await, mirror);
    laptop.shutdown().await.unwrap();
    drop(laptop);
    let laptop = open("laptop").await.unwrap();
    assert_eq!(wait_for_text(&laptop, "Sent offline").await, mirror);
    let phone = open("phone").await.unwrap();
    connect_devices(&phone, &contact);
    connect_devices(&phone, &laptop);
    assert_eq!(wait_for_text(&contact, "Sent offline").await, original);
    let sent = contact
        .messages(original.clone(), None, None)
        .unwrap()
        .into_iter()
        .filter(|m| m.body == "Sent offline")
        .collect::<Vec<_>>();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].author, phone.profile().id);
    assert_eq!(contact.conversation(original).unwrap().members.len(), 2);
    command(&laptop, "link_revoke", json!({"id":phone.profile().id}));
    for action in ["list_messages", "send_message"] {
        assert!(mycel_node::dispatch::dispatch(&laptop, action, json!({"id":mirror,"body":"Denied"})).await.is_err());
    }
    assert_eq!(ui(&laptop, "list_messages", json!({"id":b})).await.as_array().unwrap().len(), 1);
    for rt in [phone, laptop, contact] {
        rt.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_previous_chats_with_one_peer_merge_by_key_with_stable_pagination() {
    let root = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, Some(name.into()));
    let (a, b, c) = (open("phone").await.unwrap(), open("laptop").await.unwrap(), open("friend").await.unwrap());
    for (app, text) in [(&a, "old phone"), (&b, "old laptop")] {
        app.add_contact(c.profile().contact_code_full).unwrap();
        let id = app.create_conversation(None, vec![c.profile().id]).unwrap().id;
        app.send_message(id, text.into(), None, vec![]).await.unwrap();
    }
    connect_devices(&a, &b);
    history_pair(&a, &b);
    for (app, expected) in [(&a, "old laptop"), (&b, "old phone")] {
        let id = wait_for_text(app, expected).await;
        let chats = ui(app, "list_conversations", json!({})).await;
        assert_eq!(
            chats.as_array().unwrap().iter().filter(|r| r["direct"] == true && r["selfChat"] != true).count(),
            1
        );
        let last = ui(app, "list_messages", json!({"id":id,"limit":1})).await;
        let before = ui(app, "list_messages", json!({"id":id,"before":last[0]["id"]})).await;
        assert_eq!(before.as_array().unwrap().len(), 1);
        assert_ne!(before[0]["id"], last[0]["id"]);
        let results = ui(app, "search_messages", json!({"id":id,"query":"old"})).await;
        assert_eq!(results.as_array().unwrap().len(), 2);
    }
    for rt in [a, b, c] {
        rt.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_history_receipt_cannot_upgrade_a_new_group_only_pairing() {
    let root = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, None);
    let (a, b) = (open("a").await.unwrap(), open("b").await.unwrap());
    let approve = |rt: &Runtime, token: &str, history: bool| {
        let preview = command(rt, "link_preview", json!({"code":token}));
        assert_eq!(preview["fullHistory"], history);
        assert!(rt.device_link_command("link_confirm", json!({"code":token, "fullHistory":!history})).is_err());
        command(rt, "link_confirm", json!({"code":token, "fullHistory":history}))
    };
    let offer = code(&command(&a, "link_offer", json!({"groups":[],"fullHistory":true})));
    let reply = code(&approve(&b, &offer, true));
    let cancelled = code(&approve(&a, &reply, true));
    // Owner approval alone cannot make the companion read or send as the owner.
    assert_eq!(command(&b, "link_devices", json!({})), json!([]));
    command(&b, "link_cancel", json!({}));
    command(&a, "link_revoke", json!({"id":b.profile().id}));
    b.shutdown().await.unwrap();
    drop(b);
    let b = open("b").await.unwrap();
    assert!(b.device_link_command("link_confirm", json!({"code":offer,"fullHistory":true})).is_err());
    let groups = code(&command(&a, "link_offer", json!({"groups":[]})));
    let response = code(&approve(&b, &groups, false));
    let receipt = code(&approve(&a, &response, false));
    for consent in [false, true] {
        assert!(b.device_link_command("link_confirm", json!({"code":cancelled,"fullHistory":consent})).is_err());
        assert!(a.device_link_command("link_confirm", json!({"code":reply,"fullHistory":consent})).is_err());
    }
    assert_eq!(approve(&b, &receipt, false)["step"], "linked");
    for rt in [a, b] {
        let devices = command(&rt, "link_devices", json!({}));
        assert_eq!(devices.as_array().unwrap().len(), 1);
        assert_eq!(devices[0]["fullHistory"], false);
        rt.shutdown().await.unwrap();
    }
}

fn upgrade_offer(from: &Runtime, to: &Runtime) -> String {
    let args = json!({"upgrade":to.profile().id,"groups":[],"fullHistory":true});
    let offer = code(&command(from, "link_offer", args));
    assert_eq!(code(&command(from, "link_pending", json!({}))), offer);
    offer
}

fn approve_upgrade(rt: &Runtime, peer: &Runtime, token: &str, step: &str) -> Value {
    let preview = command(rt, "link_preview", json!({"code":token}));
    assert_eq!(preview["step"], step);
    assert_eq!(preview["id"], peer.profile().id);
    assert_eq!(preview["upgrade"], true);
    assert_eq!(preview["fullHistory"], true);
    assert_eq!(preview["groups"], json!([]));
    for args in [json!({"code":token}), json!({"code":token,"fullHistory":false})] {
        assert!(rt.device_link_command("link_confirm", args).is_err());
    }
    assert_eq!(command(rt, "link_devices", json!({}))[0]["fullHistory"], false);
    command(rt, "link_confirm", json!({"code":token,"fullHistory":true}))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn companion_initiated_upgrade_preserves_groups_contacts_and_original_sender_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, Some(name.into()));
    let (owner, companion, friend) =
        (open("owner").await.unwrap(), open("companion").await.unwrap(), open("friend").await.unwrap());
    connect_devices(&owner, &friend);
    connect_devices(&owner, &companion);
    owner.add_contact(friend.profile().contact_code_full).unwrap();
    friend.add_contact(owner.profile().contact_code_full).unwrap();
    let original = owner.create_conversation(None, vec![friend.profile().id]).unwrap().id;
    owner.send_message(original.clone(), "Private before renewal".into(), None, vec![]).await.unwrap();
    assert_eq!(wait_for_text(&friend, "Private before renewal").await, original);
    let group = owner.create_conversation(Some("Selected".into()), vec![friend.profile().id]).unwrap().id;
    let initial = owner.send_message(group.clone(), "Old group post".into(), None, vec![]).await.unwrap();
    let invitation = code(&command(&owner, "link_offer", json!({"groups":[group]})));
    let response = code(&command(&companion, "link_confirm", json!({"code":invitation})));
    let receipt = code(&command(&owner, "link_confirm", json!({"code":response})));
    command(&companion, "link_confirm", json!({"code":receipt}));
    eventually(|| companion.conversation(group.clone()).is_ok_and(|g| g.active && !g.request)).await;
    eventually(|| companion.messages(group.clone(), None, None).unwrap().iter().any(|m| m.id == initial.id)).await;
    assert!(
        owner
            .device_link_command(
                "link_offer",
                json!({"upgrade":companion.profile().id,"groups":[group],"fullHistory":true})
            )
            .is_err()
    );
    let contacts = |rt: &Runtime| rt.contacts().into_iter().map(|c| c.id).collect::<std::collections::BTreeSet<_>>();
    let saved = [contacts(&owner), contacts(&companion), contacts(&friend)];
    let check = |rt: &Runtime, peer: &Runtime, role: &str, full: bool| {
        let devices = command(rt, "link_devices", json!({}));
        assert_eq!(devices.as_array().unwrap().len(), 1);
        let link = &devices[0];
        assert_eq!(link["id"], peer.profile().id);
        assert_eq!(link["role"], role);
        assert_eq!(link["state"], "linked");
        assert_eq!(link["fullHistory"], full);
        assert_eq!(link["upgraded"], full);
        assert_eq!(link["groups"].as_array().unwrap().len(), 1);
        assert_eq!(link["groups"][0]["id"], group);
        assert!(rt.conversation(group.clone()).unwrap().members.iter().any(|m| m.id == peer.profile().id));
    };
    // The original companion starts the upgrade. This must not invert authority over the shared group.
    let offer = upgrade_offer(&companion, &owner);
    let reply = code(&approve_upgrade(&owner, &companion, &offer, "accept"));
    check(&owner, &companion, "companion", false);
    check(&companion, &owner, "owner", false);
    let grant = code(&approve_upgrade(&companion, &owner, &reply, "authorize"));
    assert_eq!(command(&companion, "link_devices", json!({}))[0]["canRetryUpgrade"], true);
    assert_eq!(code(&command(&companion, "link_retry", json!({"id":owner.profile().id}))), grant);
    assert_eq!(approve_upgrade(&owner, &companion, &grant, "finish")["step"], "linked");
    let mirror = wait_for_text(&companion, "Private before renewal").await;
    for rt in [owner, companion] {
        rt.shutdown().await.unwrap();
    }
    let (owner, companion) = (open("owner").await.unwrap(), open("companion").await.unwrap());
    connect_devices(&owner, &companion);
    connect_devices(&owner, &friend);
    // Replaying the old group-only response must not reissue a legacy certificate or downgrade either side.
    assert!(owner.device_link_command("link_confirm", json!({"code":response})).is_err());
    assert!(command(&owner, "link_retry", json!({"id":companion.profile().id}))["code"].is_null());
    assert_eq!(command(&owner, "link_devices", json!({}))[0]["canRetryUpgrade"], false);
    check(&owner, &companion, "companion", true);
    check(&companion, &owner, "owner", true);
    assert_eq!([contacts(&owner), contacts(&companion), contacts(&friend)], saved);
    assert_eq!(wait_for_text(&companion, "Private before renewal").await, mirror);
    ui(&companion, "send_message", json!({"id":mirror,"body":"Sent after renewal"})).await;
    assert_eq!(wait_for_text(&friend, "Sent after renewal").await, original);
    let inbox = friend.messages(original.clone(), None, None).unwrap();
    assert_eq!(inbox.iter().find(|m| m.body == "Sent after renewal").unwrap().author, owner.profile().id);
    assert_eq!(friend.conversation(original).unwrap().members.len(), 2);
    assert!(companion.messages(group.clone(), None, None).unwrap().iter().any(|m| m.id == initial.id));
    let sent = companion.send_message(group.clone(), "Still a writer".into(), None, vec![]).await.unwrap();
    eventually(|| owner.messages(group.clone(), None, None).unwrap().iter().any(|m| m.id == sent.id)).await;
    assert_eq!(command(&owner, "link_revoke", json!({"id":companion.profile().id}))["state"], "revoked");
    assert!(!owner.conversation(group).unwrap().members.iter().any(|m| m.id == companion.profile().id));
    command(&companion, "link_revoke", json!({"id":owner.profile().id}));
    assert!(mycel_node::dispatch::dispatch(&companion, "list_messages", json!({"id":mirror})).await.is_err());
    for rt in [owner, companion, friend] {
        rt.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn upgrade_requires_existing_pair_and_cannot_replay_across_revocation() {
    let root = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, Some(name.into()));
    let (a, b, other) = (open("a").await.unwrap(), open("b").await.unwrap(), open("other").await.unwrap());
    pair(&a, &b);
    for args in [
        json!({"upgrade":other.profile().id,"groups":[],"fullHistory":true}),
        json!({"upgrade":b.profile().id,"groups":[]}),
    ] {
        assert!(a.device_link_command("link_offer", args).is_err());
    }
    let reject = |rt: &Runtime, token: &str| {
        assert!(rt.device_link_command("link_confirm", json!({"code":token,"fullHistory":true})).is_err());
    };
    // A fresh full-history invitation is not consent to replace an existing restricted link.
    let unrelated = code(&command(&a, "link_offer", json!({"groups":[],"fullHistory":true})));
    reject(&b, &unrelated);
    command(&a, "link_cancel", json!({}));
    let offer = upgrade_offer(&a, &b);
    reject(&other, &offer);
    let reply = code(&approve_upgrade(&b, &a, &offer, "accept"));
    assert_eq!(code(&command(&b, "link_pending", json!({}))), reply);
    command(&a, "link_cancel", json!({}));
    command(&b, "link_cancel", json!({}));
    reject(&a, &reply);
    reject(&b, &offer);
    let offer = upgrade_offer(&a, &b);
    let reply = code(&approve_upgrade(&b, &a, &offer, "accept"));
    let receipt = code(&approve_upgrade(&a, &b, &reply, "authorize"));
    assert_eq!(command(&b, "link_devices", json!({}))[0]["fullHistory"], false);
    // Revoke while the last confirmation is outstanding, then reuse both keys in a new pairing.
    for (rt, peer) in [(&a, &b), (&b, &a)] {
        assert_eq!(command(rt, "link_revoke", json!({"id":peer.profile().id}))["state"], "revoked");
    }
    pair(&a, &b);
    let fresh = upgrade_offer(&a, &b);
    let response = code(&approve_upgrade(&b, &a, &fresh, "accept"));
    reject(&b, &offer);
    reject(&a, &reply);
    reject(&b, &receipt);
    let grant = code(&approve_upgrade(&a, &b, &response, "authorize"));
    assert_eq!(approve_upgrade(&b, &a, &grant, "finish")["step"], "linked");
    for rt in [a, b] {
        let devices = command(&rt, "link_devices", json!({}));
        assert_eq!(devices.as_array().unwrap().len(), 1);
        assert_eq!(devices[0]["fullHistory"], true);
        rt.shutdown().await.unwrap();
    }
    other.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancelled_upgrade_can_be_reapproved_without_losing_private_room_revocation() {
    let root = tempfile::tempdir().unwrap();
    let open = |name: &str| Runtime::open(root.path().join(name), NetworkMode::Local, Some(name.into()));
    let (a, b, contact) = (open("a").await.unwrap(), open("b").await.unwrap(), open("contact").await.unwrap());
    connect_devices(&a, &b);
    connect_devices(&a, &contact);
    connect_devices(&b, &contact);
    pair(&a, &b);
    a.add_contact(contact.profile().contact_code_full).unwrap();
    contact.add_contact(a.profile().contact_code_full).unwrap();
    let dm = a.create_conversation(None, vec![contact.profile().id]).unwrap().id;
    a.send_message(dm.clone(), "Original message".into(), None, vec![]).await.unwrap();
    eventually(|| contact.conversation(dm.clone()).is_ok_and(|chat| !chat.request && chat.active)).await;
    let offer = code(&command(&a, "direct_share_offer", json!({"id":dm,"devices":[b.profile().id]})));
    let reply = code(&command(&contact, "direct_share_confirm", json!({"id":dm,"code":offer})));
    let receipt = command(&a, "direct_share_confirm", json!({"id":dm,"code":reply}));
    let room = receipt["conversation"].as_str().unwrap().to_owned();
    eventually(|| {
        contact.conversation(room.clone()).is_ok_and(|c| c.my_role == Some(mycel_node::api::MemberRole::Admin))
    })
    .await;
    command(&contact, "direct_share_confirm", json!({"id":dm,"code":code(&receipt)}));
    eventually(|| b.conversation(room.clone()).is_ok_and(|chat| !chat.request && chat.active)).await;
    let offer = upgrade_offer(&a, &b);
    let response = code(&approve_upgrade(&b, &a, &offer, "accept"));
    let cancelled = code(&approve_upgrade(&a, &b, &response, "authorize"));
    command(&b, "link_cancel", json!({}));
    assert!(b.device_link_command("link_confirm", json!({"code":cancelled,"fullHistory":true})).is_err());
    assert_eq!(command(&b, "link_devices", json!({}))[0]["fullHistory"], false);
    // Only fresh consent may reconnect the asymmetric pair. The existing direct-share grant
    // remains scoped to the original group-only certificate, independently of history sharing.
    let fresh = upgrade_offer(&b, &a);
    let reply = code(&command(&a, "link_confirm", json!({"code":fresh,"fullHistory":true})));
    let grant = code(&approve_upgrade(&b, &a, &reply, "authorize"));
    assert_eq!(command(&a, "link_confirm", json!({"code":grant,"fullHistory":true}))["step"], "linked");
    wait_for_text(&b, "Original message").await;
    for rt in [&a, &b] {
        assert_eq!(command(rt, "link_devices", json!({}))[0]["groups"][0]["id"], room);
    }
    assert_eq!(command(&b, "link_revoke", json!({"id":a.profile().id}))["state"], "revoked");
    eventually(|| !a.conversation(room.clone()).unwrap().members.iter().any(|m| m.id == b.profile().id)).await;
    for rt in [a, b, contact] {
        rt.shutdown().await.unwrap();
    }
}
