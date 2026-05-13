//! Pure path helpers for the Maildir++ layout.
//!
//! Identical copy across all three crates.

#![allow(dead_code)]

use std::time::{SystemTime, UNIX_EPOCH};

use uuid::Uuid;

/// Returns the storage-relative directory for a mailbox keyed by full e-mail address.
pub fn mailbox_dir(addr: &str) -> String {
    addr.to_string()
}

/// `<mailbox>/INBOX/new`
pub fn inbox_new(addr: &str) -> String {
    format!("{}/INBOX/new", mailbox_dir(addr))
}

/// `<mailbox>/INBOX/tmp`
pub fn inbox_tmp(addr: &str) -> String {
    format!("{}/INBOX/tmp", mailbox_dir(addr))
}

/// `<mailbox>/<folder>` — `folder` is `INBOX` or a Maildir++ folder like `.Archive`.
pub fn folder_dir(addr: &str, folder: &str) -> String {
    format!("{}/{}", mailbox_dir(addr), folder)
}

/// New filename used in `tmp/` and `new/`: `<unix-millis>.<uuidv7>.<hostname>`.
pub fn new_basename(hostname: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let uuid = Uuid::now_v7();
    format!("{millis}.{uuid}.{hostname}")
}

/// Returns the basename of a Maildir filename, stripping any `:2,*` flags suffix.
pub fn strip_flags(name: &str) -> &str {
    match name.find(":2,") {
        Some(idx) => &name[..idx],
        None => name,
    }
}

/// Returns the Maildir flag suffix (after `:2,`) if present.
pub fn flags_of(name: &str) -> &str {
    match name.find(":2,") {
        Some(idx) => &name[idx + 3..],
        None => "",
    }
}

/// Builds `<base>:2,<sorted-flags>` from a basename and a flag set.
pub fn with_flags(base: &str, flags: &str) -> String {
    let mut chars: Vec<char> = flags.chars().collect();
    chars.sort_unstable();
    chars.dedup();
    let s: String = chars.into_iter().collect();
    format!("{base}:2,{s}")
}

/// Sidecar metadata path next to a message in `cur/`.
pub fn meta_path_for(folder_cur_dir: &str, base_no_flags: &str) -> String {
    format!("{folder_cur_dir}/{base_no_flags}.meta.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn basename_uniqueness() {
        let mut seen = HashSet::new();
        for _ in 0..10_000 {
            let b = new_basename("host.example");
            assert!(seen.insert(b), "duplicate basename");
        }
    }

    #[test]
    fn mailbox_paths() {
        assert_eq!(mailbox_dir("a@b.com"), "a@b.com");
        assert_eq!(inbox_new("a@b.com"), "a@b.com/INBOX/new");
        assert_eq!(folder_dir("a@b.com", ".Archive"), "a@b.com/.Archive");
    }

    #[test]
    fn flag_helpers() {
        assert_eq!(strip_flags("base.x.y:2,RS"), "base.x.y");
        assert_eq!(strip_flags("base.x.y"), "base.x.y");
        assert_eq!(flags_of("base.x.y:2,RS"), "RS");
        assert_eq!(flags_of("base.x.y"), "");
        assert_eq!(with_flags("base", "SR"), "base:2,RS");
        assert_eq!(with_flags("base", "RSR"), "base:2,RS");
        assert_eq!(with_flags("base", ""), "base:2,");
    }
}
