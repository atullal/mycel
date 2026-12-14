//! Device-local budgets. Neither a conversation nor an imported backup may
//! opt this device in to forwarding or storing other people's traffic.
use super::{CARRIER_PREFERENCE, ResourceSettings, Runtime};
use crate::identity::{atomic_write, read_optional};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "resource-settings.json";
const MIB: u64 = 1024 * 1024;
const MAX_MIB: u64 = 1024;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Preferences {
    pub(super) relay: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    cache_mib: Option<u64>,
}

impl Preferences {
    pub(super) fn load(dir: &Path) -> Self {
        let off = Self { relay: false, cache_mib: Some(0) };
        match read_optional(&dir.join(FILE), 256) {
            Ok(None) => Self { relay: true, cache_mib: None },
            Ok(Some(bytes)) => serde_json::from_slice::<Self>(&bytes)
                .ok()
                .filter(|p| p.cache_mib.is_none_or(|size| size <= MAX_MIB))
                .unwrap_or(off),
            Err(_) => off,
        }
    }

    pub(super) fn budget(self) -> u64 {
        let configured = std::env::var("MYCEL_FILE_CACHE_MB").ok().and_then(|v| v.parse::<u64>().ok());
        match (self.cache_mib, configured) {
            (Some(mb), limit) => mb.min(limit.unwrap_or(mb)).saturating_mul(MIB),
            (None, Some(mb)) => mb.saturating_mul(MIB),
            (None, None) => mycel_net::chunks::DEFAULT_CACHE_BUDGET,
        }
    }

    fn save(self, dir: &Path) -> Result<()> {
        atomic_write(&dir.join(FILE), &serde_json::to_vec(&self)?, true)
    }
}

pub(super) fn retain_device_choices(current: &Path, staged: &Path) -> Result<()> {
    Preferences::load(current).save(staged)?;
    let consent = match read_optional(&current.join(CARRIER_PREFERENCE), 3) {
        Ok(None) => return Ok(()),
        Ok(Some(value)) if value == b"yes" => "yes",
        _ => "no",
    };
    atomic_write(&staged.join(CARRIER_PREFERENCE), consent.as_bytes(), true)
}

impl Runtime {
    fn live_resources(&self) -> ResourceSettings {
        let mesh = self.node.mesh();
        let chunks = self.node.chunk_store();
        let stats = chunks.as_ref().map(|c| c.stats()).unwrap_or_default();
        ResourceSettings {
            relay: mesh.is_some_and(|m| m.forwarding()),
            relay_available: self.relay_available && mesh.is_some(),
            cache_available: chunks.is_some(),
            cache_mib: stats.budget / MIB,
            used_bytes: stats.cache_bytes,
        }
    }

    pub fn resource_settings(&self) -> ResourceSettings {
        let _settings = self.resources.lock();
        self.live_resources()
    }

    pub fn set_resource_settings(&self, relay: Option<bool>, cache_mib: Option<u64>) -> Result<ResourceSettings> {
        ensure!(relay.is_some() || cache_mib.is_some(), "Choose a setting to change.");
        let mut saved = self.resources.lock();
        let mut next = *saved;
        if let Some(on) = relay {
            ensure!(!on || self.relay_available && self.node.mesh().is_some(), "Forwarding is unavailable.");
            next.relay = on;
        }
        if let Some(mb) = cache_mib {
            ensure!(mb <= MAX_MIB, "Choose a file cache between 0 and 1024 MiB.");
            self.node.chunk_store().context("File storage is unavailable.")?;
            next.cache_mib = Some(mb);
        }
        next.save(&self.data_dir)?;
        *saved = next;
        if let (Some(mesh), Some(on)) = (self.node.mesh(), relay) {
            mesh.set_forwarding(on);
        }
        if cache_mib.is_some() {
            self.node.set_cache_budget(next.budget());
        }
        let status = self.live_resources();
        drop(saved);
        self.emit(crate::api::Event::NetworkChanged);
        Ok(status)
    }
}

#[test]
fn incomplete_resource_preferences_never_expand_donations() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(FILE), br#"{"relay":true}"#).unwrap();
    let prefs = Preferences::load(dir.path());
    assert!(!prefs.relay);
    assert_eq!(prefs.budget(), 0);
}
