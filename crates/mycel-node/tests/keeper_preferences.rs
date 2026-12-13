//! Private keeper consent acts only on signed relay memberships this setting created.
use mycel_node::api::NetworkMode;
use mycel_node::{Runtime, RuntimeOptions};
use mycel_trust::Role;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

async fn open(dir: &Path, name: &str, keeper: bool) -> Arc<Runtime> {
    Runtime::open_with(RuntimeOptions {
        data_dir: dir.to_owned(),
        mode: NetworkMode::Local,
        name: Some(name.to_owned()),
        keeper,
        default_name: None,
        port: 0,
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn automatic_keeper_only_revokes_its_own_grants_and_survives_restart() {
    let root = tempfile::tempdir().unwrap();
    let admin_path = root.path().join("admin");
    let a = open(&admin_path, "Alice", false).await;
    let friend = open(&root.path().join("friend"), "Friend", false).await;
    let keeper = open(&root.path().join("keeper"), "Private keeper", true).await;
    let replacement = open(&root.path().join("replacement"), "Second keeper", true).await;
    let peer = a.add_contact(friend.profile().contact_code_full).unwrap();
    let card = keeper.profile().contact_code_full;
    let keeper_id = a.add_contact(card.clone()).unwrap().id;
    let pk = keeper.node().id();
    let second = replacement.node().id();
    let space = |id: &str| mycel_crypto::Hash32(hex::decode(id).unwrap().try_into().unwrap());
    let role = |a: &Runtime, id: &str, pk| a.node().with_space(&space(id), |r| r.graph().state().role(&pk)).unwrap();
    let before = a.create_conversation(Some("Before".into()), vec![peer.id.clone()]).unwrap().id;
    let manual = a.create_conversation(Some("Manual".into()), vec![peer.id.clone()]).unwrap().id;
    a.add_keeper(manual.clone(), keeper_id.clone()).unwrap();
    assert!(a.set_default_keeper(true, Some(keeper.profile().contact_code)).is_err());
    assert!(a.set_default_keeper(true, Some(a.profile().contact_code_full)).is_err());
    assert!(a.set_default_keeper(true, None).is_err());
    let config = serde_json::to_value(a.set_default_keeper(true, Some(card.clone())).unwrap()).unwrap();
    assert_eq!(config["managedConversations"], 1);
    assert_eq!(role(&a, &before, pk), Some(Role::Relay));
    assert_eq!(role(&a, &manual, pk), Some(Role::Relay));
    let after = a.create_conversation(Some("After".into()), vec![peer.id.clone()]).unwrap().id;
    let claimed = a.create_conversation(Some("Manually adopted".into()), vec![peer.id.clone()]).unwrap().id;
    a.add_keeper(claimed.clone(), keeper_id.clone()).unwrap();
    assert_eq!(role(&a, &after, pk), Some(Role::Relay));
    // A promoted member must never be removed by cleanup of the superseded relay grant.
    let promoted = a.create_conversation(Some("Promoted".into()), vec![peer.id.clone()]).unwrap().id;
    a.node().with_space(&space(&promoted), |r| r.set_role(pk, Role::Reader)).unwrap().unwrap();
    let until = Instant::now() + Duration::from_secs(15);
    while !keeper.node().space_ids().contains(&space(&after)) {
        assert!(Instant::now() < until, "keeper did not join the automatically granted room");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let msg = a.send_message(after.clone(), "private".into(), None, vec![]).await.unwrap();
    let id = space(&msg.id);
    while !keeper.node().with_space(&space(&after), |r| r.has_envelope(&id)).unwrap() {
        assert!(Instant::now() < until, "keeper did not obtain the ciphertext");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(keeper.conversations().is_empty());
    a.shutdown().await.unwrap();
    drop(a);
    let a = open(&admin_path, "Alice", false).await;
    let cfg = serde_json::to_value(a.keeper_preferences()).unwrap();
    assert_eq!(cfg["keeperId"], keeper_id);
    a.set_default_keeper(true, Some(replacement.profile().contact_code_full)).unwrap();
    for id in [&before, &after] {
        assert_eq!(role(&a, id, pk), None);
        assert_eq!(role(&a, id, second), Some(Role::Relay));
    }
    assert_eq!(role(&a, &claimed, pk), Some(Role::Relay));
    assert_eq!(role(&a, &manual, pk), Some(Role::Relay));
    assert_eq!(role(&a, &promoted, pk), Some(Role::Reader));
    let cfg = serde_json::to_value(a.set_default_keeper(false, None).unwrap()).unwrap();
    assert_eq!(cfg["enabled"], false);
    assert_eq!(cfg["managedConversations"], 0);
    assert_eq!(cfg["pendingRemovals"], 0);
    for id in [&before, &after, &manual, &claimed, &promoted] {
        assert_eq!(role(&a, id, second), None);
    }
    for rt in [a, friend, keeper, replacement] {
        rt.shutdown().await.unwrap();
    }
}
