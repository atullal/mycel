//! Recover a real conversation and its attachment while the original sender is offline.
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mycel_node::Runtime;
use mycel_node::api::NetworkMode;
use mycel_node::recovery::ActiveProfile;

async fn open(path: &Path, name: Option<&str>) -> Arc<Runtime> {
    Runtime::open(path, NetworkMode::Local, name.map(str::to_owned)).await.unwrap()
}

async fn eventually(mut check: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !check() {
        assert!(Instant::now() < until, "timed out waiting for peer");
        tokio::time::sleep(Duration::from_millis(35)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn recovery_preserves_identity_messages_contacts_and_attachment_and_leaves_the_previous_profile_intact() {
    let temp = tempfile::tempdir().unwrap();
    let source = ActiveProfile::open(&temp.path().join("old-phone")).unwrap();
    let destination_path = temp.path().join("replacement");
    let recipient_path = temp.path().join("friend");
    let backup = temp.path().join("phone.mycelbackup");
    let a = open(&source.path().unwrap(), Some("Alice")).await;
    let friend = open(&recipient_path, Some("Friend")).await;
    let original = a.profile();
    let contact = a.add_contact(friend.profile().contact_code_full).unwrap();
    friend.add_contact(original.contact_code_full.clone()).unwrap();
    let chat = a.create_conversation(None, vec![contact.id.clone()]).unwrap();
    let photo = temp.path().join("notes.txt");
    std::fs::write(&photo, b"locally available attachment").unwrap();
    let sent = a
        .send_message(
            chat.id.clone(),
            "private backup message".into(),
            None,
            vec![photo.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    eventually(|| friend.messages(chat.id.clone(), None, None).is_ok_and(|v| v.iter().any(|m| m.id == sent.id))).await;
    let notes = a.self_chat().unwrap();
    let file = photo.to_string_lossy().into_owned();
    let private =
        a.send_message_with(notes.id.clone(), "Keep this".into(), None, vec![file.clone()], vec![file]).await.unwrap();
    assert!(!private.attachments[0].public);
    let key = source.export_backup(&a, &backup).unwrap();
    assert!(source.export_backup(&a, &backup).is_err(), "never replace an existing backup");
    let bytes = std::fs::read(&backup).unwrap();
    assert!(!bytes.windows(15).any(|s| s == b"private backup "));
    assert!(!bytes.windows(12).any(|s| s == b"locally avai"));
    a.shutdown().await.unwrap();
    drop(a);
    drop(source);

    let target = ActiveProfile::open(&destination_path).unwrap();
    let previous = open(&target.path().unwrap(), Some("Previous profile")).await;
    let old_id = previous.profile().id;
    let old = target.path().unwrap();
    previous.shutdown().await.unwrap();
    drop(previous);
    let mut wrong = key.clone().into_bytes();
    wrong[4] = if wrong[4] == b'A' { b'B' } else { b'A' };
    assert!(target.restore_backup(&backup, std::str::from_utf8(&wrong).unwrap()).is_err());
    let damaged = temp.path().join("damaged.mycelbackup");
    std::fs::write(&damaged, &bytes[..bytes.len() - 1]).unwrap();
    assert!(target.restore_backup(&damaged, &key).is_err());
    assert_eq!(target.path().unwrap(), old);
    target.restore_backup(&backup, &key).unwrap();
    drop(target);

    let target = ActiveProfile::open(&destination_path).unwrap();
    let restored = open(&target.path().unwrap(), None).await;
    assert_eq!(restored.profile().id, original.id);
    assert_eq!(restored.profile().name, "Alice");
    let recovered = restored.self_chat().unwrap();
    assert_eq!(recovered.id, notes.id);
    assert!(recovered.self_chat);
    let note = recovered.last_message.unwrap();
    assert_eq!(note.id, private.id);
    assert_eq!(
        std::fs::read(note.attachments[0].local_path.as_ref().unwrap()).unwrap(),
        b"locally available attachment"
    );
    assert!(restored.contacts().iter().any(|c| c.id == contact.id));
    let messages = restored.messages(chat.id.clone(), None, None).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].id, sent.id);
    let path = messages[0].attachments[0].local_path.as_ref().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"locally available attachment");
    friend.node().add_peer_addr(restored.node().addr());
    restored.node().add_peer_addr(friend.node().addr());
    let reply =
        friend.send_message(chat.id.clone(), "after replacement".into(), Some(sent.id.clone()), vec![]).await.unwrap();
    eventually(|| restored.messages(chat.id.clone(), None, None).unwrap().iter().any(|m| m.id == reply.id)).await;
    restored.shutdown().await.unwrap();
    friend.shutdown().await.unwrap();
    let old = open(&old, None).await;
    assert_eq!(old.profile().id, old_id);
    old.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn old_file_profile_import_is_read_only_and_atomic() {
    use std::fs;
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("older-client");
    let base = temp.path().join("native-client");
    let target = ActiveProfile::open(&base).unwrap();
    let before = target.path().unwrap();
    let missing = temp.path().join("missing");
    assert!(target.import_legacy_profile(&missing).is_err());
    assert!(!missing.exists());
    let other = temp.path().join("unrelated");
    fs::create_dir(&other).unwrap();
    assert!(target.import_legacy_profile(&other).is_err());
    assert_eq!(fs::read_dir(&other).unwrap().count(), 0);

    let a = open(&source, Some("Older client")).await;
    let friend = open(&temp.path().join("friend"), Some("Friend")).await;
    let contact = a.add_contact(friend.profile().contact_code_full).unwrap();
    let original = a.profile();
    friend.add_contact(original.contact_code_full.clone()).unwrap();
    let chat = a.create_conversation(None, vec![contact.id.clone()]).unwrap();
    let file = temp.path().join("letter.txt");
    fs::write(&file, b"legacy file contents").unwrap();
    let sent = a
        .send_message(chat.id.clone(), "Before migration".into(), None, vec![file.to_str().unwrap().to_owned()])
        .await
        .unwrap();
    eventually(|| friend.messages(chat.id.clone(), None, None).is_ok_and(|xs| xs.iter().any(|m| m.id == sent.id)))
        .await;
    assert!(target.import_legacy_profile(&source).is_err(), "an open runtime must be refused");
    a.shutdown().await.unwrap();
    drop(a);

    // This generation used a raw seed, no identity lease and no delivery-holder table.
    fs::remove_file(source.join("identity-state.json")).unwrap();
    fs::remove_file(source.join(".identity.lock")).unwrap();
    let db_path = source.join("mycel.redb");
    {
        let db = redb::Database::open(&db_path).unwrap();
        let txn = db.begin_write().unwrap();
        txn.delete_table(redb::TableDefinition::<&[u8], u8>::new("delivery_holders")).unwrap();
        txn.commit().unwrap();
        assert!(target.import_legacy_profile(&source).is_err(), "a legacy redb writer must be refused");
    }
    let bytes = fs::read(&db_path).unwrap();
    let seed = fs::read(source.join("identity.key")).unwrap();
    // An interrupted provisioning or missing key can never select a fresh identity.
    fs::write(source.join("identity.tmp"), &seed).unwrap();
    assert!(target.import_legacy_profile(&source).is_err());
    assert_eq!(target.path().unwrap(), before);
    fs::remove_file(source.join("identity.tmp")).unwrap();
    fs::write(source.join("identity.key"), [1u8; 32]).unwrap();
    assert!(target.import_legacy_profile(&source).is_err());
    fs::write(source.join("identity.key"), &seed).unwrap();
    // Fail after staging and keep the active selection on the previous profile.
    fs::write(source.join("network-mode"), b"damaged").unwrap();
    assert!(target.import_legacy_profile(&source).is_err());
    assert_eq!(target.path().unwrap(), before);
    assert!(
        fs::read_dir(&before).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with(".importing-"))
    );
    fs::write(source.join("network-mode"), b"lan").unwrap();
    fs::write(source.join("files").join("android-platform-file"), b"unrelated").unwrap();

    target.import_legacy_profile(&source).unwrap();
    assert_eq!(fs::read(&db_path).unwrap(), bytes);
    assert_eq!(fs::read(source.join("identity.key")).unwrap(), seed);
    assert!(!source.join("identity-state.json").exists());
    assert!(!source.join(".identity.lock").exists());
    let active = target.path().unwrap();
    assert!(!active.join("files/android-platform-file").exists());
    let imported = open(&active, None).await;
    assert_eq!(imported.profile().id, original.id);
    assert_eq!(imported.profile().name, original.name);
    assert!(imported.contacts().iter().any(|c| c.id == contact.id));
    let history = imported.messages(chat.id.clone(), None, None).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, sent.id);
    assert_eq!(fs::read(history[0].attachments[0].local_path.as_ref().unwrap()).unwrap(), b"legacy file contents");
    friend.node().add_peer_addr(imported.node().addr());
    imported.node().add_peer_addr(friend.node().addr());
    let reply = friend.send_message(chat.id.clone(), "After migration".into(), None, vec![]).await.unwrap();
    eventually(|| imported.messages(chat.id.clone(), None, None).unwrap().iter().any(|m| m.id == reply.id)).await;
    imported.shutdown().await.unwrap();
    friend.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn restore_keeps_local_only_and_the_devices_donation_limits() {
    let temp = tempfile::tempdir().unwrap();
    let source = ActiveProfile::open(&temp.path().join("source")).unwrap();
    let target = ActiveProfile::open(&temp.path().join("receiver")).unwrap();
    let backup = temp.path().join("device.mycelbackup");
    let old = open(&source.path().unwrap(), Some("Old")).await;
    old.set_network_mode(NetworkMode::Internet).unwrap();
    let key = source.export_backup(&old, &backup).unwrap();
    old.shutdown().await.unwrap();
    drop(old);
    let current = open(&target.path().unwrap(), Some("Here")).await;
    current.set_network_mode(NetworkMode::Lan).unwrap();
    current.set_resource_settings(Some(false), Some(0)).unwrap();
    std::fs::write(target.path().unwrap().join("carrier-consent"), "no").unwrap();
    current.shutdown().await.unwrap();
    drop(current);
    target.restore_backup(&backup, &key).unwrap();
    let path = target.path().unwrap();
    assert_eq!(Runtime::saved_network_mode(&path).unwrap(), Some(NetworkMode::Lan));
    assert_eq!(std::fs::read(path.join("carrier-consent")).unwrap(), b"no");
    let restored = open(&path, None).await;
    assert_eq!(restored.profile().name, "Old");
    assert_eq!(restored.resource_settings().cache_mib, 0);
    restored.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn erase_device_refuses_open_profiles_then_removes_every_profile_but_not_backups() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("phone");
    let backup = temp.path().join("phone.mycelbackup");

    // An original profile and a restored one, with the pointer between them.
    let session = ActiveProfile::open(&base).unwrap();
    let a = open(&session.path().unwrap(), Some("Alice")).await;
    let original = a.profile().id;
    let key = session.export_backup(&a, &backup).unwrap();
    a.shutdown().await.unwrap();
    drop(a);
    session.restore_backup(&backup, &key).unwrap();
    let restored = session.path().unwrap();
    assert_ne!(restored, base.canonicalize().unwrap());

    // The native session is open: nothing may change.
    assert!(ActiveProfile::erase_device(&base).is_err());
    drop(session);

    // A runtime holds the restored profile: still nothing may change.
    let running = open(&restored, None).await;
    assert_eq!(running.profile().id, original);
    let before: Vec<_> = std::fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(ActiveProfile::erase_device(&base).is_err());
    let after: Vec<_> = std::fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(before.len(), after.len());
    assert!(restored.join("mycel.redb").exists());
    running.shutdown().await.unwrap();
    drop(running);

    ActiveProfile::erase_device(&base).unwrap();
    let left: Vec<String> =
        std::fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(left.iter().all(|n| n == ".native-session" || n == ".identity.lock"), "left behind: {left:?}");
    assert!(backup.exists(), "exported backups stay where the person put them");
    // Repeating an erase is harmless.
    ActiveProfile::erase_device(&base).unwrap();

    // The next start is a new person on this device.
    let session = ActiveProfile::open(&base).unwrap();
    assert_eq!(session.path().unwrap(), base.canonicalize().unwrap());
    let fresh = open(&session.path().unwrap(), Some("New")).await;
    assert_ne!(fresh.profile().id, original);
    fresh.shutdown().await.unwrap();
}
