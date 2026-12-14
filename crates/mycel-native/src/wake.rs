//! Opt-in OS wake hints. A vendor response never changes a message's delivery state.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, ensure};
use mycel_node::Runtime;
use mycel_node::api::MemberRole;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

const DOMAIN: &str = "mycel/v1/os-wake";
const FILENAME: &str = "native-wake.json";

#[derive(Clone, Default, Serialize, Deserialize)]
struct Preferences {
    endpoint: String,
    platform: Option<String>,
    token: Option<String>,
    #[serde(default)]
    voip_token: Option<String>,
    #[serde(default)]
    disabling: bool,
}

pub(super) struct Wake {
    prefs: Mutex<Option<Preferences>>,
    voip_allowed: AtomicBool,
    unreadable: AtomicBool,
    path: PathBuf,
    node: Weak<Runtime>,
}

fn internet(node: &Runtime) -> bool {
    node.internet_allowed()
}

fn origin(raw: &str) -> Result<String> {
    let url = Url::parse(raw)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Choose a secure HTTPS broker origin"
    );
    Ok(url.origin().ascii_serialization())
}

const STORAGE: &str = "mycel/v1/native-wake-preferences";
const SEALED: &[u8] = b"MW2\0";

fn read_prefs(path: &Path, node: &Runtime) -> Result<Option<Preferences>> {
    let raw = match std::fs::read(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let plain;
    let bytes = if let Some(ct) = raw.strip_prefix(SEALED) {
        plain = mycel_crypto::Zeroizing::new(node.node().keys().open_stored(STORAGE, FILENAME.as_bytes(), ct)?);
        plain.as_slice()
    } else {
        raw.as_slice()
    };
    let value: Value = serde_json::from_slice(bytes)?;
    if let Some(account) = value.get("private").filter(|v| !v.is_null()) {
        ensure!(raw.starts_with(SEALED) && account.is_object(), "Invalid wake account");
        anyhow::bail!("This wake account requires private wake support");
    }
    Ok(serde_json::from_value(value)?)
}

fn persist(path: &Path, prefs: &Option<Preferences>, node: &Runtime) -> Result<()> {
    let dir = path.parent().context("missing profile directory")?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    let data = mycel_crypto::Zeroizing::new(serde_json::to_vec(prefs)?);
    file.write_all(SEALED)?;
    file.write_all(&node.node().keys().seal_stored(STORAGE, FILENAME.as_bytes(), &data)?)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

impl Wake {
    pub(super) fn open(node: &Arc<Runtime>) -> Self {
        let path = node.data_dir().join(FILENAME);
        let read = read_prefs(&path, node);
        let unreadable = AtomicBool::new(read.is_err());
        let prefs = read.unwrap_or_else(|_| {
            eprintln!("mycel: wake preferences unavailable, leaving wake notifications off");
            None
        });
        let voip_allowed = AtomicBool::new(
            prefs
                .as_ref()
                .is_some_and(|p| !p.disabling && p.platform.as_deref() == Some("apns") && p.voip_token.is_some()),
        );
        Self { prefs: Mutex::new(prefs), unreadable, voip_allowed, path, node: Arc::downgrade(node) }
    }

    async fn request(&self, p: &Preferences, action: &str, fields: Value) -> Result<()> {
        let node = self.node.upgrade().context("Mycel closed")?;
        ensure!(internet(&node), "Internet access is turned off");
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let id = hex::encode(node.node().id().0);
        let body = json!({"version":1,"aud":p.endpoint,"action":action,"device":id,"time":now,
            "nonce":hex::encode(mycel_crypto::random::<16>()),"data":fields})
        .to_string();
        let signature = node.node().keys().sign(DOMAIN, &[body.as_bytes()]);
        post(&p.endpoint, "v1/request", json!({"body":body,"signature":hex::encode(signature.0)})).await
    }

    async fn enroll(&self, p: &Preferences, node: &Runtime) -> Result<()> {
        if p.platform.is_none() {
            return Ok(());
        }
        let allowed = node.wake_contacts();
        self.request(p, "register", json!({"platform":p.platform,"token":p.token,"allow":allowed,"voip":p.voip_token}))
            .await
    }

    pub(super) async fn configure(&self, cmd: &str, args: Value) -> Result<Value> {
        let node = self.node.upgrade().context("Mycel closed")?;
        if cmd == "wake_open_call" {
            // CallKit has a short deadline. Local verification never waits on a broker request.
            ensure!(self.voip_allowed.load(Ordering::Acquire) && internet(&node), "Call notifications are off");
            return node.open_call_notice(args["box"].as_str().context("Missing call invitation")?);
        }
        if matches!(cmd, "wake_voip_disable" | "wake_disable") {
            self.voip_allowed.store(false, Ordering::Release);
        }
        let mut slot = self.prefs.lock().await;
        if cmd == "wake_status" {
            return Ok(json!({"enabled":slot.as_ref().is_some_and(|p| !p.disabling)}));
        }
        if self.unreadable.load(Ordering::Acquire) {
            // Never silently register with a different scheme after a downgrade or
            // failed decryption. Only an explicit local reset permits new enrollment.
            ensure!(cmd == "wake_disable", "Reset wake notifications before registering this device again.");
            persist(&self.path, &None, &node)?;
            self.unreadable.store(false, Ordering::Release);
            return Ok(Value::Null);
        }
        if cmd == "wake_disable" {
            if let Some(p) = slot.as_mut() {
                p.disabling = true;
                persist(&self.path, &slot, &node)?;
                if let Some(p) = slot.as_ref()
                    && (p.platform.is_none() || self.request(p, "disable", json!({})).await.is_ok())
                {
                    persist(&self.path, &None, &node)?;
                    *slot = None;
                }
            }
            return Ok(Value::Null);
        }
        if cmd != "wake_voip_disable" {
            ensure!(internet(&node), "Enable internet access to use wake notifications");
        }
        if matches!(cmd, "wake_voip_register" | "wake_voip_disable") {
            let p = slot
                .as_mut()
                .filter(|p| !p.disabling && p.platform.as_deref() == Some("apns"))
                .context("Enable regular Apple push notifications first")?;
            p.voip_token = if cmd == "wake_voip_disable" {
                None
            } else {
                let token = args["token"]
                    .as_str()
                    .filter(|s| {
                        (32..=512).contains(&s.len()) && s.len() % 2 == 0 && s.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    .context("Invalid Apple VoIP token")?;
                Some(token.to_ascii_lowercase())
            };
            let updated = p.clone();
            persist(&self.path, &slot, &node)?;
            self.voip_allowed.store(updated.voip_token.is_some(), Ordering::Release);
            if internet(&node) {
                self.enroll(&updated, &node).await?;
            }
            return Ok(Value::Null);
        }
        if cmd == "wake_confirm" {
            let p =
                slot.as_ref().filter(|p| !p.disabling && p.token.is_some()).context("Wake enrollment is disabled")?;
            let challenge = args["challenge"]
                .as_str()
                .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                .context("Invalid challenge")?;
            self.request(p, "confirm", json!({"challenge":challenge})).await?;
            return Ok(Value::Null);
        }
        let endpoint = origin(args["endpoint"].as_str().context("Missing wake endpoint")?)?;
        if let Some(previous) = slot.as_ref() {
            ensure!(previous.endpoint == endpoint, "Disable the previous wake service before switching");
        }
        let (platform, token) = if cmd == "wake_register" {
            let platform =
                args["platform"].as_str().filter(|s| matches!(*s, "apns" | "fcm")).context("Invalid push platform")?;
            let token = args["token"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 4096 && s.bytes().all(|b| b.is_ascii_graphic()))
                .context("Invalid push token")?;
            (Some(platform.to_owned()), Some(token.to_owned()))
        } else {
            (None, None)
        };
        let voip_token = if platform.as_deref() == Some("apns") {
            slot.as_ref().filter(|p| !p.disabling).and_then(|p| p.voip_token.clone())
        } else {
            None
        };
        let p = Preferences { endpoint, platform, token, voip_token, disabling: false };
        if p.platform.is_none() && slot.as_ref().is_some_and(|s| s.platform.is_some()) {
            anyhow::bail!("Disable receiving before switching to sender only");
        }
        let new = Some(p.clone());
        persist(&self.path, &new, &node)?;
        *slot = new;
        self.voip_allowed.store(p.voip_token.is_some(), Ordering::Release);
        self.enroll(&p, &node).await?;
        Ok(json!({"enabled":true}))
    }

    pub(super) async fn refresh(&self) {
        let mut slot = self.prefs.lock().await;
        let Some(p) = slot.as_ref() else {
            return;
        };
        let Some(node) = self.node.upgrade() else {
            return;
        };
        if !internet(&node) {
            return;
        }
        if p.disabling {
            if self.request(p, "disable", json!({})).await.is_ok() && persist(&self.path, &None, &node).is_ok() {
                *slot = None;
            }
        } else {
            let _ = self.enroll(p, &node).await;
        }
    }

    pub(super) async fn prompt(&self, id: String, call: Option<(String, bool)>) {
        let p = self.prefs.lock().await.clone();
        let Some(p) = p.filter(|p| !p.disabling) else {
            return;
        };
        let Some(node) = self.node.upgrade() else {
            return;
        };
        if !internet(&node) {
            return;
        }
        let Ok(chat) = node.conversation(id) else {
            return;
        };
        if !chat.active || chat.request {
            return;
        }
        if let Some((call, video)) = call {
            if let Ok(calls) = node.outgoing_call_notices(&call, video) {
                for batch in calls.chunks(8) {
                    let _ = self.request(&p, "call", json!({"recipients":batch})).await;
                }
            }
            return;
        }
        let ids: Vec<_> =
            chat.members.into_iter().filter(|m| !m.is_me && m.role != MemberRole::Keeper).map(|m| m.id).collect();
        for ids in ids.chunks(128) {
            let _ = self.request(&p, "wake", json!({"recipients":ids})).await;
        }
    }
}

async fn post(endpoint: &str, route: &str, envelope: Value) -> Result<()> {
    // Pin the public root set, including on platforms without a process-wide TLS provider.
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[cfg(feature = "pq-tls")]
    let provider = mycel_node::transport_crypto();
    #[cfg(not(feature = "pq-tls"))]
    #[expect(deprecated, reason = "The non-PQ build intentionally uses ring without aws-lc-rs.")]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let client = Client::builder()
        .timeout(Duration::from_secs(8))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .tls_backend_preconfigured(tls)
        .build()?;
    let response = client
        .post(format!("{}/{route}", origin(endpoint)?))
        .json(&envelope)
        .send()
        .await
        .map_err(|_| anyhow!("Wake service could not be reached"))?;
    ensure!(response.status().is_success(), "Wake service returned {}", response.status().as_u16());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mycel_node::api::NetworkMode;

    #[tokio::test]
    async fn wake_preferences_upgrade_without_exposing_tokens_or_reusing_another_identity() {
        let profiles = tempfile::tempdir().unwrap();
        let local = Runtime::open(profiles.path().join("a"), NetworkMode::Local, None).await.unwrap();
        let other = Runtime::open(profiles.path().join("b"), NetworkMode::Local, None).await.unwrap();
        let path = local.data_dir().join(FILENAME);
        let token = "a".repeat(64);
        std::fs::write(&path, json!({"endpoint":"https://wake.example","platform":"apns","token":token}).to_string())
            .unwrap();
        let p = read_prefs(&path, &local).unwrap();
        assert_eq!(p.as_ref().unwrap().token.as_ref(), Some(&token));
        persist(&path, &p, &local).unwrap();
        let mut raw = std::fs::read(&path).unwrap();
        assert!(raw.starts_with(SEALED));
        assert!(!raw.windows(token.len()).any(|w| w == token.as_bytes()));
        assert!(read_prefs(&path, &other).is_err());
        assert_eq!(read_prefs(&path, &local).unwrap().unwrap().token.unwrap(), token);
        let wake = Wake::open(&local);
        assert!(
            wake.configure("wake_register", json!({"endpoint":"https://wake.example","platform":"apns","token":token}))
                .await
                .is_err()
        );
        wake.configure("wake_disable", json!({})).await.unwrap();
        assert!(read_prefs(&path, &local).unwrap().unwrap().disabling);
        raw[10] ^= 1;
        std::fs::write(&path, raw).unwrap();
        assert!(read_prefs(&path, &local).is_err());
        assert!(!Wake::open(&local).configure("wake_status", json!({})).await.unwrap()["enabled"].as_bool().unwrap());
        local.shutdown().await.unwrap();
        other.shutdown().await.unwrap();
    }
}
