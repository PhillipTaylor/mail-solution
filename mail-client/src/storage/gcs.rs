//! GCS `Storage` backend.
//!
//! v1 stub: same shape as `s3.rs`. Wire up `google-cloud-storage` calls in v1.1.

#![allow(dead_code)]

use anyhow::{Result, bail};
use async_trait::async_trait;
use bytes::Bytes;

use super::{ByteStream, GcsConfig, Storage};

#[derive(Debug, Clone)]
pub struct GcsStorage {
    cfg: GcsConfig,
}

impl GcsStorage {
    pub async fn new(cfg: GcsConfig) -> Result<Self> {
        Ok(Self { cfg })
    }

    fn key(&self, path: &str) -> String {
        if self.cfg.prefix.is_empty() {
            path.to_string()
        } else {
            format!(
                "{}{}{}",
                self.cfg.prefix.trim_end_matches('/'),
                "/",
                path.trim_start_matches('/')
            )
        }
    }
}

#[async_trait]
impl Storage for GcsStorage {
    async fn put(&self, _path: &str, _bytes: Bytes) -> Result<()> {
        bail!("gcs backend not implemented in v1 (bucket={})", self.cfg.bucket)
    }
    async fn put_stream(
        &self,
        _path: &str,
        _stream: ByteStream,
        _size_hint: Option<u64>,
    ) -> Result<()> {
        bail!("gcs backend not implemented in v1")
    }
    async fn get(&self, _path: &str) -> Result<Bytes> {
        bail!("gcs backend not implemented in v1")
    }
    async fn get_stream(&self, _path: &str) -> Result<ByteStream> {
        bail!("gcs backend not implemented in v1")
    }
    async fn exists(&self, _path: &str) -> Result<bool> {
        bail!("gcs backend not implemented in v1")
    }
    async fn list(&self, _prefix: &str) -> Result<Vec<String>> {
        bail!("gcs backend not implemented in v1")
    }
    async fn move_(&self, _from: &str, _to: &str) -> Result<()> {
        bail!("gcs backend not implemented in v1")
    }
    async fn copy(&self, _from: &str, _to: &str) -> Result<()> {
        bail!("gcs backend not implemented in v1")
    }
    async fn delete(&self, _path: &str) -> Result<()> {
        bail!("gcs backend not implemented in v1")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_with_prefix() {
        let s = GcsStorage {
            cfg: GcsConfig { bucket: "b".into(), prefix: "maildirs/".into() },
        };
        assert_eq!(s.key("alice@x/INBOX/new/m1"), "maildirs/alice@x/INBOX/new/m1");
    }
}
