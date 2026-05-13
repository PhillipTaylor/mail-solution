//! Polling watcher for object stores. Periodically lists the storage and
//! emits unseen entries that match `<mailbox>/INBOX/new/<basename>`.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use lru::LruCache;
use tokio::sync::mpsc;
use tokio::time::sleep;

use super::{NewMailWatcher, NewMessage, parse_inbox_new_path};
use crate::storage::Storage;

pub struct PollWatcher {
    pub storage: Arc<dyn Storage>,
    pub interval: Duration,
    pub seen_capacity: usize,
}

impl PollWatcher {
    pub fn new(storage: Arc<dyn Storage>, interval: Duration, seen_capacity: usize) -> Self {
        Self { storage, interval, seen_capacity }
    }
}

#[async_trait]
impl NewMailWatcher for PollWatcher {
    async fn run(self: Box<Self>, tx: mpsc::Sender<NewMessage>) -> Result<()> {
        let cap = NonZeroUsize::new(self.seen_capacity.max(1)).unwrap();
        let mut seen: LruCache<String, ()> = LruCache::new(cap);
        loop {
            match self.storage.list("").await {
                Ok(entries) => {
                    for e in entries {
                        if seen.contains(&e) { continue; }
                        if let Some(m) = parse_inbox_new_path(&e) {
                            seen.put(e, ());
                            if tx.send(m).await.is_err() {
                                return Ok(());
                            }
                        }
                    }
                }
                Err(err) => tracing::warn!(error = %err, "poll list failed"),
            }
            sleep(self.interval).await;
        }
    }
}
