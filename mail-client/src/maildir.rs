//! Tiny Maildir helpers used by the API for move/mark-read/delete actions.
//! Kept structurally close to `mail-processor::maildir` so the two modules
//! can be unified into a shared crate later without diffing.

use anyhow::{Context, Result};

use crate::storage::{Storage, path};

#[derive(Debug, Clone, Copy, Default)]
pub struct Flags {
    pub seen: bool,
}

impl Flags {
    pub fn parse(suffix: &str) -> Self {
        Self { seen: suffix.contains('S') }
    }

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

/// Builds the destination message path inside `<folder>/cur/`.
pub fn dest_message_path(addr: &str, folder: &str, basename: &str, flags: Flags) -> String {
    format!("{}/{}", folder_cur(addr, folder), path::with_flags(basename, &flags.to_suffix()))
}

/// Sidecar `.meta.json` path inside `<folder>/cur/`.
pub fn meta_path(addr: &str, folder: &str, basename: &str) -> String {
    path::meta_path_for(&folder_cur(addr, folder), basename)
}

/// Result of locating a message currently sitting in some folder's `cur/`.
#[derive(Debug, Clone)]
pub struct CurEntry {
    pub folder: String,
    pub basename: String,
    pub flags_suffix: String,
    pub message_path: String,
    pub meta_path: String,
}

/// Finds a `<basename>(:2,*)?` entry under `<addr>/<folder>/cur/`.
pub async fn find_cur(
    storage: &dyn Storage,
    addr: &str,
    folder: &str,
    basename: &str,
) -> Result<Option<CurEntry>> {
    let dir = folder_cur(addr, folder);
    let entries = storage.list(&dir).await?;
    for rel in entries {
        let Some(name) = rel.rsplit('/').next() else { continue };
        if name.ends_with(".meta.json") { continue; }
        if path::strip_flags(name) == basename {
            return Ok(Some(CurEntry {
                folder: folder.to_string(),
                basename: basename.to_string(),
                flags_suffix: path::flags_of(name).to_string(),
                message_path: rel.clone(),
                meta_path: meta_path(addr, folder, basename),
            }));
        }
    }
    Ok(None)
}

/// Updates the Maildir flag suffix on a message in `cur/`. The sidecar name is
/// flag-independent so we only need to rename the message file.
pub async fn set_flags(
    storage: &dyn Storage,
    entry: &CurEntry,
    flags: Flags,
) -> Result<String> {
    let new_suffix = flags.to_suffix();
    if entry.flags_suffix == new_suffix {
        return Ok(entry.message_path.clone());
    }
    let parent = entry.message_path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    let new_name = path::with_flags(&entry.basename, &new_suffix);
    let dst = if parent.is_empty() { new_name } else { format!("{parent}/{new_name}") };
    storage
        .move_(&entry.message_path, &dst)
        .await
        .with_context(|| format!("rename flags {} -> {}", entry.message_path, dst))?;
    Ok(dst)
}

/// Moves a message + its meta sidecar from one folder's `cur/` to another.
/// Atomic per-file (rename) and leaves the source folder clean on success.
pub async fn move_to_folder(
    storage: &dyn Storage,
    addr: &str,
    src: &CurEntry,
    dst_folder: &str,
) -> Result<CurEntry> {
    let flags = Flags::parse(&src.flags_suffix);
    let dst_msg = dest_message_path(addr, dst_folder, &src.basename, flags);
    let dst_meta = meta_path(addr, dst_folder, &src.basename);
    storage.move_(&src.message_path, &dst_msg).await
        .with_context(|| format!("move {} -> {}", src.message_path, dst_msg))?;
    if storage.exists(&src.meta_path).await.unwrap_or(false) {
        storage.move_(&src.meta_path, &dst_meta).await
            .with_context(|| format!("move {} -> {}", src.meta_path, dst_meta))?;
    }
    Ok(CurEntry {
        folder: dst_folder.to_string(),
        basename: src.basename.clone(),
        flags_suffix: flags.to_suffix(),
        message_path: dst_msg,
        meta_path: dst_meta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_roundtrip() {
        assert_eq!(Flags::parse("S").to_suffix(), "S");
        assert_eq!(Flags::parse("").to_suffix(), "");
        assert_eq!(Flags::parse("RS").to_suffix(), "S");
    }

    #[test]
    fn paths_compose() {
        assert_eq!(folder_cur("a@x", "INBOX"), "a@x/INBOX/cur");
        assert_eq!(
            dest_message_path("a@x", ".Archive", "1.uuid.h", Flags { seen: true }),
            "a@x/.Archive/cur/1.uuid.h:2,S"
        );
        assert_eq!(meta_path("a@x", ".Archive", "1.uuid.h"), "a@x/.Archive/cur/1.uuid.h.meta.json");
    }
}
