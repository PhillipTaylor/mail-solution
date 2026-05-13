//! Filesystem watcher built on `notify`. Emits one `NewMessage` per file
//! that appears under `<root>/<mailbox>/INBOX/new/`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use async_trait::async_trait;
use notify::{Event, EventKind, RecursiveMode, Watcher};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::{NewMailWatcher, NewMessage, parse_inbox_new_path};
use crate::storage::Storage;

pub struct FsWatcher {
    pub root: PathBuf,
    pub storage: Arc<dyn Storage>,
}

impl FsWatcher {
    pub fn new(root: impl Into<PathBuf>, storage: Arc<dyn Storage>) -> Self {
        Self { root: root.into(), storage }
    }
}

#[async_trait]
impl NewMailWatcher for FsWatcher {
    async fn run(self: Box<Self>, tx: mpsc::Sender<NewMessage>) -> Result<()> {
        // Bridge notify's sync callback into a tokio mpsc.
        let (raw_tx, mut raw_rx) = mpsc::unbounded_channel::<Event>();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            match res {
                Ok(ev) => {
                    let _ = raw_tx.send(ev);
                }
                Err(e) => warn!(error = %e, "notify error"),
            }
        })
        .context("create fs watcher")?;
        std::fs::create_dir_all(&self.root).ok();
        watcher
            .watch(&self.root, RecursiveMode::Recursive)
            .with_context(|| format!("watch {}", self.root.display()))?;

        // Initial scan: anything already in INBOX/new/ should be emitted at startup.
        emit_existing(&*self.storage, &tx).await;

        while let Some(ev) = raw_rx.recv().await {
            if !matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                continue;
            }
            for p in ev.paths {
                if let Some(rel) = p.strip_prefix(&self.root).ok().map(Path::to_path_buf) {
                    let rel_s = rel.to_string_lossy().into_owned();
                    if let Some(msg) = parse_inbox_new_path(&rel_s) {
                        debug!(path = %rel_s, "fs watcher: new mail");
                        if tx.send(msg).await.is_err() {
                            return Ok(());
                        }
                    }
                }
            }
        }
        // Keep the watcher alive until the channel closes.
        drop(watcher);
        Ok(())
    }
}

async fn emit_existing(storage: &dyn Storage, tx: &mpsc::Sender<NewMessage>) {
    let entries = storage.list("").await.unwrap_or_default();
    for e in entries {
        if let Some(m) = parse_inbox_new_path(&e) {
            if tx.send(m).await.is_err() {
                return;
            }
        }
    }
}
