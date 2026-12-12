use mycel_node::{Runtime, api::NetworkMode};
use std::time::{Duration, Instant};

#[tokio::test(flavor = "multi_thread")]
async fn same_watch_reply_is_committed_once_across_transports_restart_and_profile_switch() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("phone");
    let phone = Runtime::open(&dir, NetworkMode::Local, Some("Phone".into())).await.unwrap();
    let friend = Runtime::open(temp.path().join("friend"), NetworkMode::Local, Some("Friend".into())).await.unwrap();
    let owner = phone.profile().id;
    let peer = phone.add_contact(friend.profile().contact_code_full).unwrap();
    friend.add_contact(phone.profile().contact_code_full).unwrap();
    let chat = phone.create_conversation(None, vec![peer.id]).unwrap().id;
    let token = "ea6bbcc1-f4c5-4d10-8c4b-7ec738319bd4";
    let send = |rt: &Runtime| rt.send_text_once(chat.clone(), "From Watch".into(), token.into(), owner.clone());
    std::thread::scope(|scope| {
        let interactive = scope.spawn(|| send(&phone).unwrap());
        let background = scope.spawn(|| send(&phone).unwrap());
        let (a, b) = (interactive.join().unwrap(), background.join().unwrap());
        assert_eq!(a.0, b.0);
        assert_ne!(a.1, b.1);
    });
    let committed = send(&phone).unwrap();
    assert!(!committed.1);
    assert!(phone.send_text_once(chat.clone(), "Changed".into(), token.into(), owner.clone()).is_err());
    assert!(phone.send_text_once(chat.clone(), "From Watch".into(), token.into(), friend.profile().id).is_err());
    let until = Instant::now() + Duration::from_secs(20);
    while !friend.messages(chat.clone(), None, None).is_ok_and(|ms| ms.iter().any(|m| m.id == committed.0.to_string()))
    {
        assert!(Instant::now() < until, "friend did not receive committed Watch reply");
        tokio::time::sleep(Duration::from_millis(35)).await;
    }
    phone.shutdown().await.unwrap();
    drop(phone);
    let phone = Runtime::open(&dir, NetworkMode::Local, None).await.unwrap();
    assert_eq!(send(&phone).unwrap(), committed);
    let messages = phone.messages(chat.clone(), None, None).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(friend.messages(chat.clone(), None, None).unwrap().len(), 1);
    assert_eq!(messages[0].id, committed.0.to_string());
    let replaced = Runtime::open(temp.path().join("other"), NetworkMode::Local, None).await.unwrap();
    assert!(send(&replaced).is_err(), "a queued handoff bound to another profile must fail");
    assert!(replaced.conversations().is_empty());
    for rt in [phone, friend, replaced] {
        rt.shutdown().await.unwrap();
    }
}
