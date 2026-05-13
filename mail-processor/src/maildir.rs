//! Helpers for moving a message into a folder's `cur/` with Maildir flags.

use anyhow::{Context, Result};

use crate::storage::{Storage, path};

#[derive(Debug, Clone, Copy, Default)]
pub struct Flags {
    pub seen: bool,
}

impl Flags {
    pub fn to_suffix(self) -> String {
        let mut s = String::new();
        if self.seen { s.push('S'); }
        s
    }
}

/// Returns the per-folder `cur/` directory.
pub fn folder_cur(addr: &str, folder: &str) -> String {
    format!("{}/cur", path::folder_dir(addr, folder))
}

/// Returns the message destination path inside `<folder>/cur/`.
pub fn dest_message_path(addr: &str, folder: &str, basename: &str, flags: Flags) -> String {
    format!("{}/{}", folder_cur(addr, folder), path::with_flags(basename, &flags.to_suffix()))
}

/// Returns the sidecar `.meta.json` path inside `<folder>/cur/`.
pub fn dest_meta_path(addr: &str, folder: &str, basename: &str) -> String {
    path::meta_path_for(&folder_cur(addr, folder), basename)
}

/// Copies a message currently in `<addr>/INBOX/new/<basename>` to its
/// destination `<addr>/<folder>/cur/<basename>:2,<flags>`. Returns the new
/// full path. The source is **not** deleted; callers verify destination
/// presence first and then delete the source separately.
pub async fn copy_to_cur(
    storage: &dyn Storage,
    src_path: &str,
    addr: &str,
    folder: &str,
    basename: &str,
    flags: Flags,
) -> Result<String> {
    let dest = dest_message_path(addr, folder, basename, flags);
    storage
        .copy(src_path, &dest)
        .await
        .with_context(|| format!("copy {src_path} -> {dest}"))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dest_paths_compose_correctly() {
        let p = dest_message_path("alice@x", "INBOX", "1.uuid.h", Flags { seen: true });
        assert_eq!(p, "alice@x/INBOX/cur/1.uuid.h:2,S");
        let m = dest_meta_path("alice@x", ".Archive", "1.uuid.h");
        assert_eq!(m, "alice@x/.Archive/cur/1.uuid.h.meta.json");
    }

    #[test]
    fn flags_default_is_empty() {
        assert_eq!(Flags::default().to_suffix(), "");
    }
}
