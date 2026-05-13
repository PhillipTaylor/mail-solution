//! S3 `Storage` backend.
//!
//! v1 stub: the type and constructor exist so the binary builds with the
//! backend selected, but read/write methods return an error. Wire up real
//! `aws-sdk-s3` calls in v1.1.

#![allow(dead_code)]

use anyhow::{Result, bail};
use async_trait::async_trait;
use bytes::Bytes;

use super::{ByteStream, S3Config, Storage};

#[derive(Debug, Clone)]
pub struct S3Storage {
    cfg: S3Config,
}

impl S3Storage {
    pub async fn new(cfg: S3Config) -> Result<Self> {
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
impl Storage for S3Storage {
    async fn put(&self, _path: &str, _bytes: Bytes) -> Result<()> {
        bail!("s3 backend not implemented in v1 (bucket={})", self.cfg.bucket)
    }
    async fn put_stream(
        &self,
        _path: &str,
        _stream: ByteStream,
        _size_hint: Option<u64>,
    ) -> Result<()> {
        bail!("s3 backend not implemented in v1")
    }
    async fn get(&self, _path: &str) -> Result<Bytes> {
        bail!("s3 backend not implemented in v1")
    }
    async fn get_stream(&self, _path: &str) -> Result<ByteStream> {
        bail!("s3 backend not implemented in v1")
    }
    async fn exists(&self, _path: &str) -> Result<bool> {
        bail!("s3 backend not implemented in v1")
    }
    async fn list(&self, _prefix: &str) -> Result<Vec<String>> {
        bail!("s3 backend not implemented in v1")
    }
    async fn move_(&self, _from: &str, _to: &str) -> Result<()> {
        bail!("s3 backend not implemented in v1")
    }
    async fn copy(&self, _from: &str, _to: &str) -> Result<()> {
        bail!("s3 backend not implemented in v1")
    }
    async fn delete(&self, _path: &str) -> Result<()> {
        bail!("s3 backend not implemented in v1")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_with_prefix() {
        let s = S3Storage {
            cfg: S3Config { bucket: "b".into(), prefix: "maildirs/".into(), region: "r".into() },
        };
        assert_eq!(s.key("alice@x/INBOX/new/m1"), "maildirs/alice@x/INBOX/new/m1");
    }
    #[test]
    fn key_without_prefix() {
        let s = S3Storage {
            cfg: S3Config { bucket: "b".into(), prefix: "".into(), region: "r".into() },
        };
        assert_eq!(s.key("a/b"), "a/b");
    }
}
