//! Local-filesystem `Storage` backend.
//!
//! All paths are joined under `root`. `move_` is atomic on the same filesystem
//! via `rename`; on `EXDEV` we fall back to copy + remove.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use futures::stream::{self, BoxStream};
use tokio::fs;
use tokio::io::AsyncWriteExt;

use super::{ByteStream, Storage, err_not_found};

#[derive(Debug, Clone)]
pub struct FsStorage {
    root: PathBuf,
}

impl FsStorage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn join(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    async fn ensure_parent(&self, p: &Path) -> Result<()> {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)
                .await
                .with_context(|| format!("create_dir_all {}", parent.display()))?;
        }
        Ok(())
    }
}

#[async_trait]
impl Storage for FsStorage {
    async fn put(&self, path: &str, bytes: Bytes) -> Result<()> {
        let p = self.join(path);
        self.ensure_parent(&p).await?;
        fs::write(&p, &bytes)
            .await
            .with_context(|| format!("write {}", p.display()))
    }

    async fn put_stream(
        &self,
        path: &str,
        mut stream: ByteStream,
        _size_hint: Option<u64>,
    ) -> Result<()> {
        let p = self.join(path);
        self.ensure_parent(&p).await?;
        let mut file = fs::File::create(&p)
            .await
            .with_context(|| format!("create {}", p.display()))?;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(())
    }

    async fn get(&self, path: &str) -> Result<Bytes> {
        let p = self.join(path);
        match fs::read(&p).await {
            Ok(v) => Ok(Bytes::from(v)),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(err_not_found(path)),
            Err(e) => Err(e).with_context(|| format!("read {}", p.display())),
        }
    }

    async fn get_stream(&self, path: &str) -> Result<ByteStream> {
        let bytes = self.get(path).await?;
        let s: BoxStream<'static, Result<Bytes>> = stream::once(async move { Ok(bytes) }).boxed();
        Ok(s)
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        Ok(fs::try_exists(self.join(path)).await.unwrap_or(false))
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        let root = self.join(prefix);
        let mut out = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let mut rd = match fs::read_dir(&dir).await {
                Ok(rd) => rd,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e).with_context(|| format!("read_dir {}", dir.display())),
            };
            while let Some(ent) = rd.next_entry().await? {
                let ft = ent.file_type().await?;
                let p = ent.path();
                if ft.is_dir() {
                    stack.push(p);
                } else if ft.is_file() {
                    let rel = p
                        .strip_prefix(&self.root)
                        .map(|x| x.to_string_lossy().into_owned())
                        .unwrap_or_else(|_| p.to_string_lossy().into_owned());
                    out.push(rel);
                }
            }
        }
        out.sort();
        Ok(out)
    }

    async fn move_(&self, from: &str, to: &str) -> Result<()> {
        let src = self.join(from);
        let dst = self.join(to);
        self.ensure_parent(&dst).await?;
        match fs::rename(&src, &dst).await {
            Ok(()) => Ok(()),
            Err(e) if e.raw_os_error() == Some(libc_exdev()) => {
                fs::copy(&src, &dst).await?;
                fs::remove_file(&src).await?;
                Ok(())
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Err(err_not_found(from)),
            Err(e) => Err(e).with_context(|| format!("rename {} -> {}", src.display(), dst.display())),
        }
    }

    async fn copy(&self, from: &str, to: &str) -> Result<()> {
        let src = self.join(from);
        let dst = self.join(to);
        self.ensure_parent(&dst).await?;
        match fs::copy(&src, &dst).await {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(err_not_found(from)),
            Err(e) => Err(e).with_context(|| format!("copy {} -> {}", src.display(), dst.display())),
        }
    }

    async fn delete(&self, path: &str) -> Result<()> {
        let p = self.join(path);
        match fs::remove_file(&p).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).with_context(|| format!("remove {}", p.display())),
        }
    }
}

fn libc_exdev() -> i32 {
    18 // EXDEV on linux/macos
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn fs() -> (FsStorage, TempDir) {
        let td = TempDir::new().unwrap();
        (FsStorage::new(td.path()), td)
    }

    #[tokio::test]
    async fn put_get_exists_delete_roundtrip() {
        let (s, _td) = fs();
        s.put("a/b/c.txt", Bytes::from_static(b"hello")).await.unwrap();
        assert!(s.exists("a/b/c.txt").await.unwrap());
        let got = s.get("a/b/c.txt").await.unwrap();
        assert_eq!(&got[..], b"hello");
        s.delete("a/b/c.txt").await.unwrap();
        assert!(!s.exists("a/b/c.txt").await.unwrap());
    }

    #[tokio::test]
    async fn move_creates_parent() {
        let (s, _td) = fs();
        s.put("alice@x/INBOX/tmp/m1", Bytes::from_static(b"data")).await.unwrap();
        s.move_("alice@x/INBOX/tmp/m1", "alice@x/INBOX/new/m1").await.unwrap();
        assert!(!s.exists("alice@x/INBOX/tmp/m1").await.unwrap());
        assert!(s.exists("alice@x/INBOX/new/m1").await.unwrap());
    }

    #[tokio::test]
    async fn list_recurses() {
        let (s, _td) = fs();
        s.put("a/x", Bytes::from_static(b"1")).await.unwrap();
        s.put("a/b/y", Bytes::from_static(b"2")).await.unwrap();
        let v = s.list("a").await.unwrap();
        assert_eq!(v, vec!["a/b/y".to_string(), "a/x".to_string()]);
    }
}
