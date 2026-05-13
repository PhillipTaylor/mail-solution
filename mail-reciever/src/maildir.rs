//! Receiver-side Maildir write protocol: tmp/ → new/.

use anyhow::{Context, Result};
use bytes::Bytes;

use crate::storage::{Storage, path};

/// Writes `data` once into each recipient's `INBOX/new/` using the tmp→new
/// rename protocol. Returns the list of stored full storage paths.
pub async fn write_incoming(
    storage: &dyn Storage,
    hostname: &str,
    _from: &str,
    rcpts: &[String],
    data: &Bytes,
) -> Result<Vec<String>> {
    let mut stored = Vec::with_capacity(rcpts.len());
    for rcpt in rcpts {
        let basename = path::new_basename(hostname);
        let tmp = format!("{}/{}", path::inbox_tmp(rcpt), basename);
        let new = format!("{}/{}", path::inbox_new(rcpt), basename);

        if let Err(e) = storage.put(&tmp, data.clone()).await {
            // best-effort cleanup if the put created a partial object
            let _ = storage.delete(&tmp).await;
            return Err(e).with_context(|| format!("put tmp {tmp}"));
        }
        if let Err(e) = storage.move_(&tmp, &new).await {
            let _ = storage.delete(&tmp).await;
            return Err(e).with_context(|| format!("move tmp -> new for {rcpt}"));
        }
        stored.push(new);
    }
    Ok(stored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::filesystem::FsStorage;
    use tempfile::TempDir;

    #[tokio::test]
    async fn writes_to_inbox_new_per_recipient() {
        let td = TempDir::new().unwrap();
        let s = FsStorage::new(td.path());
        let data = Bytes::from_static(b"From: x\r\nTo: y\r\n\r\nhi\r\n");
        let rcpts = vec!["a@x".to_string(), "b@y".to_string()];
        let stored = write_incoming(&s, "h.example", "sender@z", &rcpts, &data).await.unwrap();
        assert_eq!(stored.len(), 2);
        for p in &stored {
            assert!(s.exists(p).await.unwrap(), "missing {p}");
            let got = s.get(p).await.unwrap();
            assert_eq!(&got[..], &data[..]);
        }
    }
}
