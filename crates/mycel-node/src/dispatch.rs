//! JSON command dispatcher: the RUNTIME_API.md command table over any
//! transport (local HTTP for browsers/CLI). The Tauri host has typed
//! commands of its own; both call the same `Runtime` methods.

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::Runtime;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Id {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DefaultKeeper {
    enabled: bool,
    code: Option<String>,
}

#[derive(Deserialize)]
struct Enabled {
    enabled: bool,
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ShowNameNearby {
    show_name_nearby: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Code {
    code: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Create {
    title: Option<String>,
    members: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListMessages {
    id: String,
    limit: Option<u32>,
    before: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessagesAround {
    id: String,
    message: String,
    before: Option<u32>,
    after: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchMessages {
    id: String,
    query: String,
    limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TextOnce {
    id: String,
    body: String,
    request_id: String,
    expected_profile: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Send {
    id: String,
    body: String,
    reply_to: Option<String>,
    attachments: Option<Vec<String>>,
    public_attachments: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edit {
    id: String,
    message: String,
    body: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Msg {
    id: String,
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct React {
    id: String,
    message: String,
    emoji: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Members {
    id: String,
    members: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemberArg {
    id: String,
    member: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Keeper {
    id: String,
    keeper: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Title {
    id: String,
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Decline {
    id: String,
    #[serde(default)]
    block: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mode {
    mode: crate::api::NetworkMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Blob {
    blob: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CallArg {
    call: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyframeArg {
    call: String,
    /// "local" (our self-view), "remote" (from the others), or both.
    #[serde(default)]
    source: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartCall {
    conversation: String,
    #[serde(default)]
    video: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AcceptCall {
    call: String,
    #[serde(default)]
    video: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Camera {
    call: String,
    on: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mute {
    call: String,
    muted: bool,
}

#[derive(Deserialize)]
struct DismissNotice {
    notice: crate::api::Notice,
}

fn args<T: DeserializeOwned>(v: Value) -> Result<T> {
    let v = if v.is_null() { json!({}) } else { v };
    serde_json::from_value(v).map_err(|e| anyhow!("bad arguments: {e}"))
}

fn ok<T: serde::Serialize>(v: T) -> Result<Value> {
    Ok(serde_json::to_value(v)?)
}

/// Run one command by name with JSON args (camelCase), returning JSON.
pub async fn dispatch(rt: &Runtime, cmd: &str, a: Value) -> Result<Value> {
    match cmd {
        "get_profile" => ok(rt.profile()),
        "set_name" => ok(rt.set_name(args::<Name>(a)?.name)?),
        "set_photo" => {
            // `path` must be given: a JPEG, or `null` to remove the photo.
            let path = match a.get("path") {
                Some(Value::String(path)) => Some(path.clone()),
                Some(Value::Null) => None,
                _ => return Err(anyhow!("bad arguments: set_photo takes {{\"path\": string | null}}")),
            };
            ok(rt.set_photo(path).await?)
        }
        "show_name_nearby" => ok(rt.show_name_nearby()),
        "set_show_name_nearby" => ok(rt.set_show_name_nearby(args::<ShowNameNearby>(a)?.show_name_nearby)?),
        "add_contact" => ok(rt.add_contact(args::<Code>(a)?.code)?),
        "add_nearby_contact" => ok(rt.add_nearby_contact(args::<Id>(a)?.id).await?),
        "remove_contact" => ok(rt.remove_contact(args::<Id>(a)?.id)?),
        "list_contacts" => ok(rt.contacts()),
        "list_nearby" => ok(rt.nearby()),
        "keeper_preferences" => ok(rt.keeper_preferences()),
        "set_default_keeper" => {
            let choice = args::<DefaultKeeper>(a)?;
            ok(rt.set_default_keeper(choice.enabled, choice.code)?)
        }
        "resource_settings" => ok(rt.resource_settings()),
        "set_resource_settings" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Resources {
                relay: Option<bool>,
                #[serde(rename = "cacheMiB")]
                cache_mib: Option<u64>,
            }
            let choice: Resources = args(a)?;
            ok(rt.set_resource_settings(choice.relay, choice.cache_mib)?)
        }
        "carrier_status" => ok(rt.carrier_status()),
        "set_carrier" => ok(rt.set_carrier(args::<Enabled>(a)?.enabled)?),
        "network_status" => ok(rt.network_status()),
        "list_notices" => ok(rt.notices()),
        "dismiss_notice" => ok(rt.dismiss_notice(args::<DismissNotice>(a)?.notice)?),
        "set_network_mode" => ok(rt.set_network_mode(args::<Mode>(a)?.mode)?),
        "self_chat" => ok(rt.self_chat()?),
        "list_conversations" => ok(rt.combined_chats()?),
        "get_conversation" => ok(rt.combined_chat(args::<Id>(a)?.id)?),
        "create_conversation" => {
            let c: Create = args(a)?;
            ok(rt.create_conversation(c.title, c.members)?)
        }
        "list_messages" => {
            let l: ListMessages = args(a)?;
            ok(rt.combined_messages(l.id, l.limit, l.before)?)
        }
        "message_delivery_details" => {
            let m: MessagesAround = args(a)?;
            ok(rt.message_delivery_details(m.id, m.message)?)
        }
        "messages_around" => {
            let m: MessagesAround = args(a)?;
            ok(rt.combined_window(m.id, m.message, m.before, m.after)?)
        }
        "search_messages" => {
            let s: SearchMessages = args(a)?;
            ok(rt.combined_search(s.id, s.query, s.limit)?)
        }
        "send_text_once" => {
            let s = args::<TextOnce>(a)?;
            let (message, created) = rt.send_text_once(s.id, s.body, s.request_id, s.expected_profile)?;
            Ok(json!({"messageId": message.to_string(), "created": created}))
        }
        "send_message" => {
            let s: Send = args(a)?;
            let (files, public) = (s.attachments.unwrap_or_default(), s.public_attachments.unwrap_or_default());
            if let Some(message) =
                rt.linked_send(&s.id, &s.body, s.reply_to.is_none() && files.is_empty() && public.is_empty())?
            {
                return ok(message);
            }
            ok(rt.send_message_with(s.id, s.body, s.reply_to, files, public).await?)
        }
        "edit_message" => {
            let e: Edit = args(a)?;
            ok(rt.edit_message(e.id, e.message, e.body)?)
        }
        "delete_message" => {
            let m: Msg = args(a)?;
            ok(rt.delete_message(m.id, m.message)?)
        }
        "delete_message_local" => {
            let m: Msg = args(a)?;
            ok(rt.delete_message_local(m.id, m.message)?)
        }
        "restore_message_local" => {
            let m: Msg = args(a)?;
            ok(rt.restore_message_local(m.id, m.message)?)
        }
        "toggle_reaction" => {
            let r: React = args(a)?;
            ok(rt.toggle_reaction(r.id, r.message, r.emoji)?)
        }
        "blocked_contacts" => ok(rt.blocked_people()),
        "set_peer_blocked" => {
            let b: Decline = args(a)?;
            ok(rt.set_peer_blocked(&b.id, b.block)?)
        }
        "contact_verification" | "verify_contact" => {
            let id = a["id"].as_str().context("Choose a contact")?;
            let check = if cmd == "verify_contact" {
                Some(a["fingerprint"].as_str().context("Compare the verification code first")?)
            } else {
                None
            };
            ok(rt.contact_verification(id, check)?)
        }
        "mention_text" => {
            let m: MemberArg = args(a)?;
            ok(rt.mention_text(m.id, m.member)?)
        }
        "chat_privacy" => ok(rt.chat_privacy()),
        "set_chat_privacy" => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Settings {
                read_receipts: Option<bool>,
                typing: Option<bool>,
            }
            let s: Settings = args(a)?;
            ok(rt.set_chat_privacy(s.read_receipts, s.typing)?)
        }
        "mark_read" => ok(rt.combined_read(args::<Id>(a)?.id)?),
        "set_typing" => ok(rt.set_typing(args::<Id>(a)?.id)?),
        "group_invite_create" => rt.create_group_invite(&args::<Id>(a)?.id),
        "group_invite_revoke" => ok(rt.revoke_group_invite(&args::<Id>(a)?.id)?),
        "group_invite_preview" => rt.preview_group_invite(&args::<Code>(a)?.code),
        "group_invite_respond" => rt.respond_group_invite(&args::<Code>(a)?.code),
        "group_invite_approve" => rt.approve_group_invite(&args::<Code>(a)?.code),
        "add_members" => {
            let m: Members = args(a)?;
            ok(rt.add_members(m.id, m.members)?)
        }
        "remove_member" => {
            let m: MemberArg = args(a)?;
            ok(rt.remove_member(m.id, m.member)?)
        }
        "add_keeper" => {
            let k: Keeper = args(a)?;
            ok(rt.add_keeper(k.id, k.keeper)?)
        }
        "rename_conversation" => {
            let t: Title = args(a)?;
            ok(rt.rename_conversation(t.id, t.title)?)
        }
        "pause_attachment" => ok(rt.pause_attachment(&args::<Blob>(a)?.blob)?),
        "fetch_attachment" => ok(rt.fetch_attachment(args::<Blob>(a)?.blob).await?),
        "accept_request" => ok(rt.accept_request(args::<Id>(a)?.id)?),
        "decline_request" => {
            let d: Decline = args(a)?;
            ok(rt.decline_request(d.id, d.block)?)
        }
        "start_call" => {
            let s: StartCall = args(a)?;
            ok(rt.start_call_with(s.conversation, s.video).await?)
        }
        "accept_call" => {
            let s: AcceptCall = args(a)?;
            ok(rt.accept_call_with(s.call, s.video).await?)
        }
        "set_camera" => {
            let c: Camera = args(a)?;
            ok(rt.set_camera(c.call, c.on).await?)
        }
        "video_keyframe" => {
            let k: KeyframeArg = args(a)?;
            ok(rt.video_keyframe(k.call, k.source)?)
        }
        "decline_call" => ok(rt.decline_call(args::<CallArg>(a)?.call)?),
        "end_call" => ok(rt.end_call(args::<CallArg>(a)?.call)?),
        "set_muted" => {
            let m: Mute = args(a)?;
            ok(rt.set_muted(m.call, m.muted)?)
        }
        "call_status" => ok(rt.call_status()),
        "sync_now" => {
            rt.sync_now().await;
            ok(())
        }
        other => Err(anyhow!("unknown command: {other}")),
    }
}
