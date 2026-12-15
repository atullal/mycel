//! Exercise the same Runtime, redb, command dispatcher and delivery view as the native apps.
use super::*;
use mycel_net::{
    MeshOptions,
    link::{Link, MemNet},
    mesh::directory::MemDirectory,
};
use serde_json::{Value, json};

async fn radio_profile(
    dir: &Path,
    name: &str,
    radio: &MemNet,
    directory: &MemDirectory,
    carrying: bool,
) -> Arc<Runtime> {
    Runtime::open_configured(
        RuntimeOptions {
            data_dir: dir.to_owned(),
            name: Some(name.to_string()),
            default_name: None,
            mode: NetworkMode::Local,
            keeper: false,
            port: 0,
        },
        |pk, options| {
            options.ip = false;
            options.links = vec![radio.link(pk) as Arc<dyn Link>];
            let mut mesh = MeshOptions {
                announce_every: Duration::from_millis(450),
                internet: Some(false),
                directory: Some(Arc::new(directory.clone())),
                ..MeshOptions::default()
            };
            mesh.store_and_forward.as_mut().unwrap().carry = carrying;
            options.mesh = Some(mesh);
        },
    )
    .await
    .unwrap()
}

async fn until(label: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(50);
    while !f() {
        assert!(Instant::now() < end, "timed out: {label}");
        tokio::time::sleep(Duration::from_millis(65)).await;
    }
}
async fn command(r: &Arc<Runtime>, name: &str, args: Value) -> Value {
    crate::dispatch::dispatch(r, name, args).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn native_chat_gets_durable_delivered_through_the_returning_courier() {
    courier_round_trip(1).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "release check with 1,000 durable sends and several profile restarts"]
async fn disconnected_courier_delivers_a_thousand_texts_once() {
    courier_round_trip(1_000).await;
}

async fn wait_for_custody(
    courier: &Runtime,
    author: &DeviceKeys,
    reader: &DeviceKeys,
    ids: &HashSet<Hash32>,
    returning: bool,
) {
    let count = ids.len();
    let start = Instant::now();
    let mut last = 0;
    loop {
        let held = courier.node.mesh().unwrap().carried_test_ids(author, reader, returning);
        let found = ids.intersection(&held).count();
        if found != last {
            eprintln!("returning={returning} {found}/{count} after {:?}", start.elapsed());
            last = found;
        }
        if found == count {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(90), "returning={returning}: {found}/{count} in custody");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

async fn courier_round_trip(count: usize) {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b, c) = (tmp.path().join("A"), tmp.path().join("B"), tmp.path().join("C"));
    let directory = MemDirectory::new();
    let here = MemNet::radio(901, PathKind::Bluetooth);
    let there = MemNet::radio(902, PathKind::Bluetooth);
    let alice = radio_profile(&a, "Alice", &here, &directory, false).await;
    let bob = radio_profile(&b, "Bob", &there, &directory, false).await;
    let bob_contact = command(&alice, "add_contact", json!({"code":bob.profile().contact_code_full})).await;
    command(&bob, "add_contact", json!({"code":alice.profile().contact_code_full})).await;
    let reader = bob.keys.clone();
    let author = alice.keys.clone();
    bob.shutdown().await.unwrap();
    drop(bob);
    let room = command(&alice, "create_conversation", json!({"title":null,"members":[bob_contact["id"]]})).await;
    let id = room["id"].as_str().unwrap().to_owned();
    let mut expected = BTreeMap::new();
    for i in 0..count {
        let body = format!("Across both partitions {i}");
        let sent = command(&alice, "send_message", json!({"id":id,"body":body})).await;
        assert!(expected.insert(sent["id"].as_str().unwrap().to_owned(), body).is_none());
    }
    let ids: HashSet<_> = expected.keys().map(|id| parse_hash(id).unwrap()).collect();
    let rows = |rt: &Runtime| rt.messages(id.clone(), Some(count as u32 + 1), None).unwrap();
    let check = |rt: &Runtime, state: Option<Delivery>| {
        let messages = rows(rt);
        assert_eq!(messages.len(), count);
        if let Some(state) = state {
            assert!(messages.iter().all(|m| m.delivery == state));
        }
        assert_eq!(messages.into_iter().map(|m| (m.id, m.body)).collect::<BTreeMap<_, _>>(), expected);
    };
    // Reopen the sender with a complete backlog before the first encounter.
    let alice = if count > 1 {
        alice.shutdown().await.unwrap();
        drop(alice);
        radio_profile(&a, "Alice", &here, &directory, false).await
    } else {
        alice
    };
    let courier = radio_profile(&c, "Courier", &here, &directory, true).await;
    wait_for_custody(&courier, &author, &reader, &ids, false).await;
    check(&alice, Some(Delivery::Local));
    assert!(courier.conversations().is_empty());
    alice.shutdown().await.unwrap();
    drop(alice);
    courier.shutdown().await.unwrap();
    drop(courier);

    let courier = radio_profile(&c, "Courier", &there, &directory, true).await;
    let bob = radio_profile(&b, "Bob", &there, &directory, false).await;
    wait_for_custody(&courier, &author, &reader, &ids, true).await;
    until("Bob commits every message", || {
        bob.messages(id.clone(), Some(count as u32 + 1), None).is_ok_and(|v| v.len() >= count)
    })
    .await;
    check(&bob, None);
    assert!(courier.conversations().is_empty());
    bob.shutdown().await.unwrap();
    drop(bob);
    courier.shutdown().await.unwrap();
    drop(courier);

    let bob = radio_profile(&b, "Bob", &there, &directory, false).await;
    check(&bob, None);
    bob.shutdown().await.unwrap();
    drop(bob);

    let alice = radio_profile(&a, "Alice", &here, &directory, false).await;
    check(&alice, Some(Delivery::Local));
    let courier = radio_profile(&c, "Courier", &here, &directory, true).await;
    until("returning courier supplies the original recipient's durable evidence", || {
        rows(&alice).iter().all(|m| m.delivery == Delivery::Delivered)
    })
    .await;
    check(&alice, Some(Delivery::Delivered));
    let listed = command(&alice, "list_messages", json!({"id":id,"limit":count+1})).await;
    assert_eq!(listed.as_array().unwrap().len(), count);
    assert!(listed.as_array().unwrap().iter().all(|m| m["delivery"] == "delivered"));
    courier.shutdown().await.unwrap();
    drop(courier);
    alice.shutdown().await.unwrap();
    drop(alice);
    let alone = radio_profile(&a, "Alice", &here, &directory, false).await;
    check(&alone, Some(Delivery::Delivered));
    alone.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn delivery_help_defaults_on_and_respects_saved_choices() {
    let dir = tempfile::tempdir().unwrap();
    let radio = MemNet::radio(903, PathKind::Bluetooth);
    let open = || {
        Runtime::open_configured(
            RuntimeOptions {
                data_dir: dir.path().to_owned(),
                name: None,
                default_name: None,
                mode: NetworkMode::Lan,
                keeper: false,
                port: 0,
            },
            |pk, options| {
                // Retain the app's store-and-forward config but isolate the transports.
                options.mode = NetMode::Local;
                options.ip = false;
                options.links = vec![radio.link(pk) as Arc<dyn Link>];
                let mesh = options.mesh.as_mut().unwrap();
                mesh.internet = Some(false);
                mesh.directory = Some(Arc::new(MemDirectory::new()));
            },
        )
    };
    for (expected, choice) in [(true, false), (false, true), (true, true)] {
        let app = open().await.unwrap();
        let status = command(&app, "carrier_status", json!({})).await;
        assert_eq!(status["available"], true);
        assert_eq!(status["enabled"], expected);
        assert!(!app.show_name_nearby().show_name_nearby);
        assert_eq!(command(&app, "set_carrier", json!({"enabled": choice})).await["enabled"], choice);
        app.shutdown().await.unwrap();
    }
    for invalid in [b"bad".as_slice(), b"oversized"] {
        std::fs::write(dir.path().join("carrier-consent"), invalid).unwrap();
        let app = open().await.unwrap();
        assert!(!app.carrier_status().enabled);
        app.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn resource_settings_are_live_independent_and_durable() {
    let dir = tempfile::tempdir().unwrap();
    let radio = MemNet::radio(904, PathKind::Bluetooth);
    let directory = MemDirectory::new();
    let open = || radio_profile(dir.path(), "Courier", &radio, &directory, true);
    let app = open().await;
    let status = command(&app, "resource_settings", json!({})).await;
    assert_eq!(status["relay"], true);
    assert_eq!(status["relayAvailable"], true);
    assert_eq!(status["cacheAvailable"], true);
    assert_eq!(status["usedBytes"], 0);
    assert!(app.carrier_status().enabled);
    for invalid in [
        json!({}),
        json!({"relay":false, "cacheMiB":1025}),
        json!({"cacheMiB":-1}),
        json!({"relay":1}),
        json!({"cacheMB":2}),
    ] {
        assert!(crate::dispatch::dispatch(&app, "set_resource_settings", invalid).await.is_err());
        assert!(app.resource_settings().relay);
    }
    let applied = command(&app, "set_resource_settings", json!({"relay":false,"cacheMiB":64})).await;
    assert_eq!(applied["cacheMiB"], 64);
    assert_eq!(applied["relay"], false);
    assert!(!app.node.mesh().unwrap().forwarding());
    assert!(app.carrier_status().enabled);
    app.shutdown().await.unwrap();
    drop(app);

    let app = open().await;
    assert_eq!(command(&app, "resource_settings", json!({})).await, applied);
    let disabled = command(&app, "set_resource_settings", json!({"cacheMiB":0})).await;
    assert_eq!(disabled["relay"], false);
    assert_eq!(app.node.chunk_store().unwrap().stats().budget, 0);
    assert!(app.set_resource_settings(Some(true), None).unwrap().relay);
    assert_eq!(app.node.chunk_store().unwrap().stats().budget, 0);
    app.shutdown().await.unwrap();
    drop(app);

    std::fs::write(dir.path().join("resource-settings.json"), b"{").unwrap();
    let app = open().await;
    assert!(!app.resource_settings().relay);
    assert_eq!(app.resource_settings().cache_mib, 0);
    assert!(app.carrier_status().enabled);
    app.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn initial_local_choice_precedes_transports_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut identity = None;
    for choice in [NetworkMode::Lan, NetworkMode::Internet] {
        let app = Runtime::open_inner(
            RuntimeOptions {
                data_dir: dir.path().into(),
                name: None,
                default_name: Some(String::new()),
                mode: choice,
                keeper: false,
                port: 0,
            },
            true,
            |_, options| {
                assert_eq!(Runtime::saved_network_mode(dir.path()).unwrap(), Some(NetworkMode::Lan));
                assert!(matches!(options.mode, NetMode::Lan));
                options.mode = NetMode::Local;
                options.ip = true;
                options.links.clear();
                options.mesh = None;
            },
        )
        .await
        .unwrap();
        assert!(!app.internet_allowed());
        assert_eq!(app.network_status().mode, NetworkMode::Lan);
        assert!(app.notices().is_empty());
        assert_eq!(identity.get_or_insert(app.profile().id), &app.profile().id);
        app.shutdown().await.unwrap();
    }
}
