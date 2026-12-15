//! Exercise the same JSON surface used by the native clients.
use mycel_node::{
    Runtime,
    api::{MemberRole, NetworkMode},
    dispatch::dispatch,
};
use serde_json::{Value, json};
use std::time::Duration;

async fn group(rt: &Runtime, title: &str) -> String {
    let result = dispatch(rt, "create_conversation", json!({"title":title,"members":[]})).await.unwrap();
    assert_eq!(result["canInviteByCode"], true);
    result["id"].as_str().unwrap().to_owned()
}

async fn create(rt: &Runtime, id: &str) -> Value {
    dispatch(rt, "group_invite_create", json!({"id":id})).await.unwrap()
}

async fn scan(rt: &Runtime, cmd: &str, token: &Value) -> anyhow::Result<Value> {
    dispatch(rt, cmd, json!({"code":token["code"]})).await
}

const PREVIEW: &str = "group_invite_preview";
const RESPOND: &str = "group_invite_respond";
const APPROVE: &str = "group_invite_approve";

#[tokio::test(flavor = "multi_thread")]
async fn confirm_on_both_sides_then_sync_only_the_approved_group_with_its_history() {
    let home = tempfile::tempdir().unwrap();
    let admin = Runtime::open(home.path().join("a"), NetworkMode::Local, Some("Alice".into())).await.unwrap();
    let guest = Runtime::open(home.path().join("b"), NetworkMode::Local, Some("Bella".into())).await.unwrap();
    let other = Runtime::open(home.path().join("c"), NetworkMode::Local, Some("Charlie".into())).await.unwrap();
    let room = group(&admin, "Photo club").await;
    let private = group(&admin, "Elsewhere").await;
    let before = admin.send_message(room.clone(), "Before the invitation".into(), None, vec![]).await.unwrap();
    let offer = create(&admin, &room).await;
    assert!(offer["code"].as_str().unwrap().starts_with("MG1-"));
    let preview = scan(&guest, PREVIEW, &offer).await.unwrap();
    assert_eq!(preview["step"], "respond");
    assert_eq!(preview["name"], "Alice");
    assert_eq!(preview["id"], admin.profile().id);
    assert_eq!(preview["groupId"], room);
    assert_eq!(preview["title"], "Photo club");
    assert_eq!(preview["reference"], offer["reference"]);
    assert_eq!(preview["expiresAt"], offer["expiresAt"]);
    assert!(guest.contacts().is_empty());
    assert!(scan(&admin, RESPOND, &offer).await.is_err());
    assert!(scan(&guest, APPROVE, &offer).await.is_err());
    let response = scan(&guest, RESPOND, &offer).await.unwrap();
    assert_eq!(guest.contacts()[0].id, admin.profile().id);
    assert!(response["code"].as_str().unwrap().starts_with("MR1-"));
    assert!(scan(&other, APPROVE, &response).await.is_err());
    let review = scan(&admin, PREVIEW, &response).await.unwrap();
    assert_eq!(review["step"], "approve");
    assert_eq!(review["id"], guest.profile().id);
    assert_eq!(review["name"], "Bella");
    assert_eq!(review["reference"], response["reference"]);
    assert_eq!(review["groupId"], room);
    assert_eq!(review["expiresAt"], offer["expiresAt"]);
    assert!(admin.contacts().is_empty());
    assert!(guest.conversation(room.clone()).is_err());
    assert_eq!(admin.conversation(room.clone()).unwrap().members.len(), 1);
    // Race repeated scans, including a replay with a different nickname from
    // the same identity. Each approved key spends one slot, even if removed.
    guest.set_name("Bee".into()).unwrap();
    let changed = scan(&guest, RESPOND, &offer).await.unwrap();
    let a = admin.clone();
    let r = response.clone();
    let concurrent = tokio::spawn(async move { scan(&a, APPROVE, &r).await });
    let first = scan(&admin, APPROVE, &response).await;
    let second = concurrent.await.unwrap();
    assert_ne!(first.is_ok(), second.is_ok());
    assert_eq!(first.or(second).unwrap()["id"], room);
    assert_eq!(admin.contacts()[0].id, guest.profile().id);
    // No direct address between these local nodes is required to issue,
    // preview or approve the codes. Make the connection explicit for sync.
    admin.node().add_peer_addr(guest.node().addr());
    guest.node().add_peer_addr(admin.node().addr());
    // History can arrive before classify_arrival makes the conversation
    // visible. Wait for both, then check the first visible summary's permissions.
    let received = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(summary) = guest.conversation(room.clone())
                && guest
                    .messages(room.clone(), None, None)
                    .is_ok_and(|messages| messages.iter().any(|m| m.id == before.id))
            {
                break summary;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .expect("visible conversation and group history after approval");
    assert_eq!(received.my_role, Some(MemberRole::Member));
    assert!(!received.can_invite_by_code);
    assert!(!received.request);
    assert!(dispatch(&guest, "group_invite_create", json!({"id":room})).await.is_err());
    assert!(guest.conversation(private).is_err());
    let other_response = scan(&other, RESPOND, &offer).await.unwrap();
    scan(&admin, APPROVE, &other_response).await.unwrap();
    assert_eq!(admin.conversation(room.clone()).unwrap().members.len(), 3);
    admin.remove_member(room, guest.profile().id).unwrap();
    for replay in [&response, &changed] {
        assert!(scan(&admin, APPROVE, replay).await.is_err());
    }
    for rt in [admin, guest, other] {
        rt.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn old_screenshots_cannot_admit_after_replacement_revocation_rename_restart_or_loss_of_authority() {
    let home = tempfile::tempdir().unwrap();
    let a = home.path().join("a");
    let mut admin = Runtime::open(&a, NetworkMode::Local, Some("Alice".into())).await.unwrap();
    let guest = Runtime::open(home.path().join("b"), NetworkMode::Local, Some("🍄".repeat(64))).await.unwrap();
    let room = group(&admin, "Hiking").await;
    let first = create(&admin, &room).await;
    let mut response = scan(&guest, RESPOND, &first).await.unwrap();
    assert!(response["code"].as_str().unwrap().len() <= 2300);
    let current = create(&admin, &room).await;
    assert_ne!(first["code"], current["code"]);
    assert!(scan(&admin, APPROVE, &response).await.is_err());
    response = scan(&guest, RESPOND, &current).await.unwrap();
    scan(&admin, PREVIEW, &response).await.unwrap();
    dispatch(&admin, "group_invite_revoke", json!({"id":room})).await.unwrap();
    assert!(scan(&admin, APPROVE, &response).await.is_err());
    response = scan(&guest, RESPOND, &create(&admin, &room).await).await.unwrap();
    admin.rename_conversation(room.clone(), "Outdoors".into()).unwrap();
    assert!(scan(&admin, APPROVE, &response).await.is_err());
    response = scan(&guest, RESPOND, &create(&admin, &room).await).await.unwrap();
    admin.shutdown().await.unwrap();
    drop(admin);
    admin = Runtime::open(&a, NetworkMode::Local, None).await.unwrap();
    assert!(scan(&admin, APPROVE, &response).await.is_err());
    assert_eq!(admin.conversation(room.clone()).unwrap().members.len(), 1);
    response = scan(&guest, RESPOND, &create(&admin, &room).await).await.unwrap();
    // The last admin cannot leave until there is another admin.
    let backup = mycel_node::crypto::DeviceKeys::generate();
    let space = mycel_node::crypto::Hash32(hex::decode(&room).unwrap().try_into().unwrap());
    admin.node().with_space(&space, |r| r.add_member(backup.public(), mycel_node::Role::Admin)).unwrap().unwrap();
    admin.leave_conversation(room).unwrap();
    assert!(scan(&admin, APPROVE, &response).await.is_err());
    assert!(admin.contacts().is_empty());
    admin.shutdown().await.unwrap();
    guest.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn reject_other_code_types_tampering_blocked_devices_and_private_spaces() {
    let home = tempfile::tempdir().unwrap();
    let admin = Runtime::open(home.path().join("a"), NetworkMode::Local, Some("Alice".into())).await.unwrap();
    let guest = Runtime::open(home.path().join("b"), NetworkMode::Local, Some("Bea".into())).await.unwrap();
    let saved = admin.self_chat().unwrap();
    assert!(!saved.can_invite_by_code);
    assert!(dispatch(&admin, "group_invite_create", json!({"id":saved.id})).await.is_err());
    let room = group(&admin, "Hiking").await;
    let offer = create(&admin, &room).await;
    guest.set_peer_blocked(&admin.profile().id, true).unwrap();
    assert!(scan(&guest, RESPOND, &offer).await.is_err());
    assert!(guest.contacts().is_empty());
    guest.set_peer_blocked(&admin.profile().id, false).unwrap();
    let response = scan(&guest, RESPOND, &offer).await.unwrap();
    let corrupt = |value: &Value| {
        let mut code = value["code"].as_str().unwrap().to_owned();
        let replacement = if code.as_bytes()[18] == b'A' { "B" } else { "A" };
        code.replace_range(18..19, replacement);
        json!({"code":code})
    };
    assert!(scan(&guest, RESPOND, &corrupt(&offer)).await.is_err());
    assert!(scan(&admin, APPROVE, &corrupt(&response)).await.is_err());
    for code in ["MG1-".to_owned(), "MR1-".to_owned(), "MG1-".repeat(12_000), guest.profile().contact_code_full] {
        assert!(dispatch(&admin, PREVIEW, json!({"code":code})).await.is_err());
    }
    scan(&admin, PREVIEW, &response).await.unwrap();
    admin.set_peer_blocked(&guest.profile().id, true).unwrap();
    assert!(scan(&admin, APPROVE, &response).await.is_err());
    assert!(admin.contacts().is_empty());
    admin.set_peer_blocked(&guest.profile().id, false).unwrap();
    admin.add_contact(guest.profile().contact_code_full).unwrap();
    let dm = admin.create_conversation(None, vec![guest.profile().id]).unwrap();
    assert!(!dm.can_invite_by_code);
    assert!(dispatch(&admin, "group_invite_create", json!({"id":dm.id})).await.is_err());
    admin.shutdown().await.unwrap();
    guest.shutdown().await.unwrap();
}
