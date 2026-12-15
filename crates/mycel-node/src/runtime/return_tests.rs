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
    let courier = radio_profile(&c, "Courier", &here, &directory, true).await;
    let room = command(&alice, "create_conversation", json!({"title":null,"members":[bob_contact["id"]]})).await;
    let id = room["id"].as_str().unwrap().to_owned();
    let sent = command(&alice, "send_message", json!({"id":id,"body":"Across both partitions"})).await;
    let msg = sent["id"].as_str().unwrap().to_owned();
    let delivery =
        |rt: &Runtime| rt.messages(id.clone(), None, None).unwrap().into_iter().find(|m| m.id == msg).unwrap().delivery;
    let envelope = parse_hash(&msg).unwrap();
    until("courier holds this message", || {
        courier.node.mesh().unwrap().carries_test_envelope(&author, &reader, envelope, false)
    })
    .await;
    assert_eq!(delivery(&alice), Delivery::Local);
    assert!(courier.conversations().is_empty());
    alice.shutdown().await.unwrap();
    drop(alice);
    courier.shutdown().await.unwrap();
    drop(courier);

    let courier = radio_profile(&c, "Courier", &there, &directory, true).await;
    let bob = radio_profile(&b, "Bob", &there, &directory, false).await;
    until("Bob commits the message", || {
        bob.messages(id.clone(), None, None).is_ok_and(|v| v.iter().any(|m| m.id == msg))
    })
    .await;
    until("courier accepts the sealed response", || {
        courier.node.mesh().unwrap().carries_test_envelope(&author, &reader, envelope, true)
    })
    .await;
    assert!(courier.conversations().is_empty());
    bob.shutdown().await.unwrap();
    drop(bob);
    courier.shutdown().await.unwrap();
    drop(courier);

    let courier = radio_profile(&c, "Courier", &here, &directory, true).await;
    let alice = radio_profile(&a, "Alice", &here, &directory, false).await;
    until("returning courier supplies the original recipient's durable evidence", || {
        delivery(&alice) == Delivery::Delivered
    })
    .await;
    let rows = command(&alice, "list_messages", json!({"id":id})).await;
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["delivery"], "delivered");
    courier.shutdown().await.unwrap();
    drop(courier);
    alice.shutdown().await.unwrap();
    drop(alice);
    let alone = radio_profile(&a, "Alice", &here, &directory, false).await;
    assert_eq!(delivery(&alone), Delivery::Delivered);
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
