//! Owned C handles for the platform clients.
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::{Result, anyhow};
use mycel_node::api::{Event, NetworkMode};
use mycel_node::{Runtime, RuntimeOptions, dispatch};
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;

mod video;
mod wake;

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub extern "C" fn mycel_native_enable_mac_keychain() {
    mycel_node::enable_mac_keychain();
}

const EVENT_CAPACITY: usize = 256;

#[derive(Default)]
struct NativeEvents {
    cursor: u64,
    entries: VecDeque<Event>,
}

impl NativeEvents {
    fn push(&mut self, event: Event) {
        self.cursor += 1;
        if self.entries.len() == EVENT_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(event);
    }

    fn invalidate(&mut self) {
        self.cursor += 1;
        self.entries.clear();
    }

    fn since(&self, after: Option<u64>) -> Value {
        let earliest = self.cursor - self.entries.len() as u64;
        let reset = after.is_some_and(|cursor| cursor < earliest || cursor > self.cursor);
        let start = after.unwrap_or(self.cursor).clamp(earliest, self.cursor);
        let events: Vec<_> = self.entries.iter().skip((start - earliest) as usize).collect();
        json!({"cursor": self.cursor, "reset": reset, "events": events})
    }
}

pub struct NativeNode {
    profile: mycel_node::recovery::ActiveProfile,
    restart_required: RwLock<bool>,
    executor: tokio::runtime::Runtime,
    node: Arc<Runtime>,
    revision: Arc<AtomicU64>,
    events: Arc<Mutex<NativeEvents>>,
    video: Mutex<Option<video::Subscription>>,
    wake: Arc<wake::Wake>,
}

impl NativeNode {
    fn open(path: PathBuf, default_mode: NetworkMode) -> Result<Self> {
        Self::start(path, default_mode, false)
    }

    fn open_with_mode(path: PathBuf, word: &str) -> Result<Self> {
        let mode = match word {
            "lan" => NetworkMode::Lan,
            "internet" => NetworkMode::Internet,
            _ => return Err(anyhow!("Choose Local only or Any network.")),
        };
        Self::start(path, mode, true)
    }

    fn start(path: PathBuf, default_mode: NetworkMode, initial_choice: bool) -> Result<Self> {
        mycel_node::install_default_crypto_provider();
        // The Wasm validator is compiled at startup. Swift cooperative workers
        // and platform callback threads can have stacks smaller than its compiler
        // needs. Release this dedicated stack as soon as the node is initialized.
        std::thread::Builder::new()
            .name("mycel-native-open".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || Self::open_on_worker(path, default_mode, initial_choice))?
            .join()
            .map_err(|_| anyhow!("Mycel startup stopped unexpectedly"))?
    }

    fn open_on_worker(path: PathBuf, default_mode: NetworkMode, initial_choice: bool) -> Result<Self> {
        let profile = mycel_node::recovery::ActiveProfile::open(&path)?;
        let path = profile.path()?;
        let executor = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let mode = Runtime::launch_network_mode(&path, default_mode);
        let options = RuntimeOptions {
            data_dir: path,
            mode,
            name: None,
            // Discovery starts before onboarding. Never derive a public name
            // from a fresh device's hostname. Stored names take precedence.
            default_name: Some(String::new()),
            keeper: false,
            port: 0,
        };
        let node = if initial_choice {
            executor.block_on(Runtime::open_with_initial_mode(options))?
        } else {
            executor.block_on(Runtime::open_with(options))?
        };
        let wake = Arc::new(wake::Wake::open(&node));
        let renewal = wake.clone();
        executor.spawn(async move {
            let mut timer = tokio::time::interval(std::time::Duration::from_secs(6 * 3600));
            loop {
                timer.tick().await;
                renewal.refresh().await;
            }
        });
        let mut events = node.subscribe();
        let revision = Arc::new(AtomicU64::new(1));
        let version = revision.clone();
        let journal = Arc::new(Mutex::new(NativeEvents::default()));
        let writer = journal.clone();
        executor.spawn(async move {
            loop {
                match events.recv().await {
                    Ok(event) => {
                        let refresh = matches!(
                            event,
                            Event::ConversationAdded { .. }
                                | Event::ConversationUpdated { .. }
                                | Event::ContactsChanged
                                | Event::BlobReady { .. }
                        );
                        writer.lock().expect("native event queue").push(event);
                        if refresh {
                            version.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        writer.lock().expect("native event queue").invalidate();
                        version.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(RecvError::Closed) => break,
                }
            }
        });
        Ok(Self {
            executor,
            node,
            revision,
            events: journal,
            wake,
            video: Mutex::new(None),
            profile,
            restart_required: RwLock::new(false),
        })
    }
}

impl NativeNode {
    fn invoke(&self, command: &str, args: Value) -> Result<Value> {
        if matches!(command, "restore_backup" | "import_legacy_profile") {
            let mut restart = self.restart_required.write().expect("profile lock");
            anyhow::ensure!(!*restart, "Restart Mycel to use the restored profile.");
            let path = Path::new(args["path"].as_str().ok_or_else(|| anyhow!("Choose a profile or backup."))?);
            if command == "import_legacy_profile" {
                self.profile.import_legacy_profile(path)?;
            } else {
                let key = args["key"].as_str().ok_or_else(|| anyhow!("Enter the recovery key."))?;
                self.profile.restore_backup(path, key)?;
            }
            *restart = true;
            // The switch is already committed. A shutdown error cannot undo it.
            let _ = self.executor.block_on(self.node.shutdown());
            return Ok(json!({"restartRequired": true}));
        }
        let state = self.restart_required.read().expect("profile lock");
        anyhow::ensure!(!*state, "Restart Mycel to use the restored profile.");
        match command {
            "direct_share_retry"
            | "direct_share_offer"
            | "direct_share_state"
            | "direct_share_preview"
            | "direct_share_confirm"
            | "direct_share_clear"
            | "link_offer"
            | "link_pending"
            | "link_devices"
            | "link_cancel"
            | "link_revoke"
            | "link_retry"
            | "link_preview"
            | "link_confirm" => self.node.device_link_command(command, args),
            "native_profile_path" => {
                Ok(json!(self.node.data_dir().to_str().ok_or_else(|| anyhow!("Profile path is not UTF-8."))?))
            }
            #[cfg(target_os = "linux")]
            "enable_desktop_keyring" => {
                mycel_node::enable_desktop_keyring(self.node.data_dir())?;
                Ok(json!(true))
            }
            "export_backup" => {
                let path = Path::new(args["path"].as_str().ok_or_else(|| anyhow!("Choose a backup destination."))?);
                Ok(json!({"key": self.profile.export_backup(&self.node, path)?}))
            }
            "wake_register" | "wake_sender" | "wake_disable" | "wake_confirm" | "wake_status"
            | "wake_voip_register" | "wake_voip_disable" | "wake_open_call" => {
                self.executor.block_on(self.wake.configure(command, args))
            }
            "send_text_once" | "send_message" | "start_call" => {
                let camera = args["video"].as_bool().unwrap_or(false);
                let id = args[if command == "start_call" { "conversation" } else { "id" }].as_str().map(str::to_owned);
                let result = self.executor.block_on(dispatch::dispatch(&self.node, command, args))?;
                if let Some(id) = id
                    && (command != "send_text_once" || result["created"] == true)
                {
                    let call = (command == "start_call")
                        .then(|| result["id"].as_str().map(|s| (s.to_owned(), camera)))
                        .flatten();
                    let wake = self.wake.clone();
                    self.executor.spawn(async move {
                        wake.prompt(id, call).await;
                    });
                }
                Ok(result)
            }
            "add_contact"
            | "add_nearby_contact"
            | "remove_contact"
            | "set_peer_blocked"
            | "accept_request"
            | "decline_request"
            | "group_invite_respond"
            | "group_invite_approve" => {
                let result = self.executor.block_on(dispatch::dispatch(&self.node, command, args))?;
                let wake = self.wake.clone();
                self.executor.spawn(async move {
                    wake.refresh().await;
                });
                Ok(result)
            }
            "native_video_subscribe" | "native_video_unsubscribe" | "video_targets" => {
                let call = args["call"].as_str().ok_or_else(|| anyhow!("Missing call"))?;
                match command {
                    "native_video_subscribe" => {
                        self.subscribe_video(call)?;
                        Ok(json!(true))
                    }
                    "native_video_unsubscribe" => {
                        self.unsubscribe_video(call);
                        Ok(json!(true))
                    }
                    _ => {
                        #[cfg(not(any(target_os = "ios", target_os = "macos")))]
                        if self.camera_active(call) {
                            return Ok(json!(mycel_node::video::web::targets()));
                        }
                        Ok(Value::Null)
                    }
                }
            }
            "native_events" => {
                let after = args
                    .get("after")
                    .filter(|v| !v.is_null())
                    .map(|v| v.as_u64().ok_or_else(|| anyhow!("Invalid event cursor")))
                    .transpose()?;
                Ok(self.events.lock().expect("native event queue").since(after))
            }
            "alert_route" => Ok(json!(
                self.node.alert_route(args["target"].as_str().ok_or_else(|| anyhow!("Missing alert target"))?)
            )),
            "alert_thread" => {
                Ok(json!(self.node.alert_thread(args["id"].as_str().ok_or_else(|| anyhow!("Missing conversation"))?)))
            }
            "preview_invite" => {
                let code = args["code"].as_str().ok_or_else(|| anyhow!("Missing invitation"))?;
                let (invite, hints) = mycel_node::parse_contact_code(code).map_err(|_| {
                    anyhow!("This Mycel code is invalid. Ask the person who sent it to share it again.")
                })?;
                let pk = invite.sign_pk();
                if pk == self.node.node().id() {
                    return Err(anyhow!("This is your own Mycel code."));
                }
                if matches!(invite, mycel_node::ContactCode::Device(_)) {
                    self.node.node().add_peer_hints(pk, &hints);
                    let card = self.executor.block_on(async {
                        tokio::time::timeout(std::time::Duration::from_secs(3), self.node.node().fetch_card(pk)).await
                    });
                    if let Ok(Ok(card)) = card {
                        let hints = hints.iter().map(ToString::to_string).collect::<Vec<_>>();
                        return Ok(
                            json!({"name": card.name, "code": mycel_node::encode_contact_code_with_hints(&card, &hints)}),
                        );
                    }
                }
                Ok(json!({"name": invite.name(), "code": code}))
            }
            "allow_replies" => {
                let id = args["id"].as_str().ok_or_else(|| anyhow!("Missing conversation"))?;
                self.executor
                    .block_on(async { Ok(serde_json::to_value(self.node.allow_request(id.to_owned(), false)?)?) })
            }
            _ => self.executor.block_on(dispatch::dispatch(&self.node, command, args)),
        }
    }
}

fn string_result(value: Value) -> *mut c_char {
    // JSON escapes every embedded NUL.
    CString::new(value.to_string()).expect("JSON contains no NUL").into_raw()
}

/// # Safety
/// `path` is a valid C string. `out` points to writable handle storage.
/// Release the returned string and any successful handle using this API.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_open(path: *const c_char, out: *mut *mut NativeNode) -> *mut c_char {
    let result = (|| -> Result<()> {
        unsafe { *out = ptr::null_mut() };
        let path = unsafe { CStr::from_ptr(path) }.to_str()?;
        let default_mode = match std::env::var("MYCEL_NET").as_deref() {
            Ok("local") => NetworkMode::Local,
            Ok("lan") => NetworkMode::Lan,
            _ => NetworkMode::Internet,
        };
        let handle = NativeNode::open(PathBuf::from(path), default_mode)?;
        unsafe { *out = Box::into_raw(Box::new(handle)) };
        Ok(())
    })();
    string_result(match result {
        Ok(()) => json!({"value":true}),
        Err(e) => json!({"error":format!("{e:#}")}),
    })
}

/// Erase every profile under `path` and this app's device identities. Close
/// the node first: an open profile is refused and left intact.
///
/// # Safety
/// `path` is a valid C string. Release the returned string using this API.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_erase_device(path: *const c_char) -> *mut c_char {
    let result = (|| -> Result<()> {
        let path = unsafe { CStr::from_ptr(path) }.to_str()?;
        mycel_node::recovery::ActiveProfile::erase_device(Path::new(path))
    })();
    string_result(match result {
        Ok(()) => json!({"value":true}),
        Err(e) => json!({"error":format!("{e:#}")}),
    })
}

/// Open a native profile with an explicit first-run network selection.
///
/// # Safety
/// `path` and `mode` are valid C strings and `out` points to writable handle storage.
/// Release the returned string and any successful handle using this API.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_open_with_mode(
    path: *const c_char,
    mode: *const c_char,
    out: *mut *mut NativeNode,
) -> *mut c_char {
    let result = (|| -> Result<()> {
        unsafe { *out = ptr::null_mut() };
        let path = unsafe { CStr::from_ptr(path) }.to_str()?;
        let mode = unsafe { CStr::from_ptr(mode) }.to_str()?;
        let handle = NativeNode::open_with_mode(PathBuf::from(path), mode)?;
        unsafe { *out = Box::into_raw(Box::new(handle)) };
        Ok(())
    })();
    string_result(match result {
        Ok(()) => json!({"value":true}),
        Err(e) => json!({"error":format!("{e:#}")}),
    })
}

/// # Safety
/// All pointers must be live, and the strings NUL-terminated.
/// The caller frees the returned string with `mycel_native_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_call(
    handle: *const NativeNode,
    command: *const c_char,
    args: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let handle = unsafe { handle.as_ref() }.ok_or_else(|| anyhow!("Mycel is closed"))?;
        let command = unsafe { CStr::from_ptr(command) }.to_str()?;
        let args: Value = serde_json::from_slice(unsafe { CStr::from_ptr(args) }.to_bytes())?;
        handle.invoke(command, args)
    })();
    string_result(match result {
        Ok(v) => json!({"value":v}),
        Err(e) => json!({"error":format!("{e:#}")}),
    })
}

/// # Safety
/// `handle` is a live handle returned by `mycel_native_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_revision(handle: *const NativeNode) -> u64 {
    unsafe { &*handle }.revision.load(Ordering::Relaxed)
}

/// # Safety
/// Pass a string returned by this API exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_free(value: *mut c_char) {
    drop(unsafe { CString::from_raw(value) });
}

/// # Safety
/// Pass a successful open handle exactly once, after all calls have returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_close(handle: *mut NativeNode) {
    let handle = unsafe { Box::from_raw(handle) };
    let _ = handle.executor.block_on(handle.node.shutdown());
}

#[cfg(target_os = "android")]
mod android;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_never_defaults_to_the_host_name() {
        let dir = tempfile::tempdir().unwrap();
        let open = || NativeNode::open(dir.path().to_owned(), NetworkMode::Local).unwrap();
        let first = open();
        assert!(first.node.profile().name.is_empty());
        first.invoke("set_name", json!({"name":"Chosen name"})).unwrap();
        first.executor.block_on(first.node.shutdown()).unwrap();
        drop(first);
        let reopened = open();
        assert_eq!(reopened.node.profile().name, "Chosen name");
        reopened.executor.block_on(reopened.node.shutdown()).unwrap();
    }

    #[test]
    fn event_cursors_are_independent_and_report_lost_history() {
        let mut journal = NativeEvents::default();
        journal.push(Event::ContactsChanged);
        assert_eq!(journal.since(None)["events"], json!([]));
        assert_eq!(journal.since(Some(0))["events"], json!([{"type": "contactsChanged"}]));
        assert_eq!(journal.since(Some(0))["reset"], false);
        for _ in 0..EVENT_CAPACITY {
            journal.push(Event::NearbyChanged);
        }
        assert_eq!(journal.since(Some(0))["reset"], true);
        assert_eq!(journal.since(Some(1))["reset"], false);
        journal.invalidate();
        assert_eq!(journal.since(Some(1))["reset"], true);
        assert_eq!(journal.since(Some(1))["events"], json!([]));
    }
}
