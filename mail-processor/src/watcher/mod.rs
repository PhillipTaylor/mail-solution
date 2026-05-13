//! Detects new messages dropped into `<mailbox>/INBOX/new/`.
//!
//! Two backends:
//! * `notify_fs::FsWatcher` — `notify` recursive watcher for filesystem storage.
//! * `poll::PollWatcher`   — periodic `Storage::list` for object stores.

pub mod notify_fs;
pub mod poll;

use anyhow::Result;
use async_trait::async_trait;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct NewMessage {
    /// Full e-mail address (also the mailbox directory name).
    pub mailbox: String,
    /// Basename without any `:2,*` flag suffix.
    pub basename: String,
    /// Storage-relative path: `<mailbox>/INBOX/new/<basename>`.
    pub full_path: String,
}

#[async_trait]
pub trait NewMailWatcher: Send + 'static {
    async fn run(self: Box<Self>, tx: mpsc::Sender<NewMessage>) -> Result<()>;
}

/// Parses a storage-relative path of the form `<mailbox>/INBOX/new/<basename>`
/// into a `NewMessage`. Returns `None` when the path doesn't match the layout.
pub fn parse_inbox_new_path(path: &str) -> Option<NewMessage> {
    let mut parts = path.split('/');
    let mailbox = parts.next()?.to_string();
    if mailbox.is_empty() { return None; }
    if parts.next()? != "INBOX" { return None; }
    if parts.next()? != "new" { return None; }
    let basename = parts.next()?.to_string();
    if parts.next().is_some() { return None; }
    Some(NewMessage {
        full_path: format!("{mailbox}/INBOX/new/{basename}"),
        mailbox,
        basename,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_inbox_new_path() {
        let m = parse_inbox_new_path("alice@x/INBOX/new/1.uuid.h").unwrap();
        assert_eq!(m.mailbox, "alice@x");
        assert_eq!(m.basename, "1.uuid.h");
        assert_eq!(m.full_path, "alice@x/INBOX/new/1.uuid.h");
    }

    #[test]
    fn rejects_non_inbox_paths() {
        assert!(parse_inbox_new_path("alice@x/INBOX/cur/1").is_none());
        assert!(parse_inbox_new_path("alice@x/.Archive/new/1").is_none());
        assert!(parse_inbox_new_path("alice@x/INBOX/new/1/extra").is_none());
    }
}
