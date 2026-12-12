//! Coalesce concurrent reads of one attachment and preserve verified chunks when paused.
use super::*;
use tokio::sync::watch;

type Outcome = std::result::Result<String, String>;

struct Active {
    cancel: watch::Sender<bool>,
    result: watch::Sender<Option<Outcome>>,
}

#[derive(Default)]
pub(super) struct Downloads(Mutex<HashMap<Hash32, Arc<Active>>>);

struct Owner<'a> {
    downloads: &'a Downloads,
    hash: Hash32,
    active: Arc<Active>,
}

impl Drop for Owner<'_> {
    fn drop(&mut self) {
        self.downloads.0.lock().remove(&self.hash);
        if self.active.result.borrow().is_none() {
            self.active.result.send_replace(Some(Err("Download interrupted".into())));
        }
    }
}

impl Runtime {
    pub async fn fetch_attachment(&self, blob: String) -> Result<String> {
        let hash = parse_hash(&blob)?;
        let (active, first) = {
            use std::collections::hash_map::Entry;
            let mut downloads = self.downloads.0.lock();
            match downloads.entry(hash) {
                Entry::Occupied(entry) => (entry.get().clone(), false),
                Entry::Vacant(entry) => {
                    let active = Arc::new(Active { cancel: watch::channel(false).0, result: watch::channel(None).0 });
                    entry.insert(active.clone());
                    (active, true)
                }
            }
        };
        if !first {
            let mut result = active.result.subscribe();
            let completed = result.wait_for(Option::is_some).await.context("Download interrupted")?;
            return completed.clone().expect("completed download").map_err(anyhow::Error::msg);
        }
        let _ownership = Owner { downloads: &self.downloads, hash, active: active.clone() };
        let result = self.download_attachment(blob, hash, active.cancel.subscribe()).await;
        active.result.send_replace(Some(result.as_ref().map(Clone::clone).map_err(|e| e.to_string())));
        result
    }

    pub fn pause_attachment(&self, blob: &str) -> Result<()> {
        let hash = parse_hash(blob)?;
        if let Some(active) = self.downloads.0.lock().get(&hash) {
            active.cancel.send_replace(true);
        }
        Ok(())
    }
}
