//! Object-storage abstraction used by all three components.
//!
//! Identical copy across `mail-reciever`, `mail-processor`, and `mail-client`.
//! Keep these files byte-identical so they can later be lifted into a shared
//! crate without diffs.

#![allow(dead_code)]

use std::sync::Arc;

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use bytes::Bytes;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};

pub mod filesystem;
pub mod gcs;
pub mod path;
pub mod s3;

pub type ByteStream = BoxStream<'static, Result<Bytes>>;

#[async_trait]
pub trait Storage: Send + Sync + 'static {
    async fn put(&self, path: &str, bytes: Bytes) -> Result<()>;
    async fn put_stream(
        &self,
        path: &str,
        stream: ByteStream,
        size_hint: Option<u64>,
    ) -> Result<()>;
    async fn get(&self, path: &str) -> Result<Bytes>;
    async fn get_stream(&self, path: &str) -> Result<ByteStream>;
    async fn exists(&self, path: &str) -> Result<bool>;
    async fn list(&self, prefix: &str) -> Result<Vec<String>>;
    async fn move_(&self, from: &str, to: &str) -> Result<()>;
    async fn copy(&self, from: &str, to: &str) -> Result<()>;
    async fn delete(&self, path: &str) -> Result<()>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub backend: BackendKind,
    #[serde(default)]
    pub filesystem: Option<FilesystemConfig>,
    #[serde(default)]
    pub s3: Option<S3Config>,
    #[serde(default)]
    pub gcs: Option<GcsConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    Filesystem,
    S3,
    Gcs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilesystemConfig {
    pub root: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S3Config {
    pub bucket: String,
    #[serde(default)]
    pub prefix: String,
    pub region: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GcsConfig {
    pub bucket: String,
    #[serde(default)]
    pub prefix: String,
}

pub async fn build(cfg: &StorageConfig) -> Result<Arc<dyn Storage>> {
    match cfg.backend {
        BackendKind::Filesystem => {
            let c = cfg
                .filesystem
                .as_ref()
                .ok_or_else(|| anyhow!("[storage.filesystem] section required"))?;
            Ok(Arc::new(filesystem::FsStorage::new(&c.root)))
        }
        BackendKind::S3 => {
            let c = cfg
                .s3
                .as_ref()
                .ok_or_else(|| anyhow!("[storage.s3] section required"))?;
            Ok(Arc::new(s3::S3Storage::new(c.clone()).await?))
        }
        BackendKind::Gcs => {
            let c = cfg
                .gcs
                .as_ref()
                .ok_or_else(|| anyhow!("[storage.gcs] section required"))?;
            Ok(Arc::new(gcs::GcsStorage::new(c.clone()).await?))
        }
    }
}

pub fn err_not_found(path: &str) -> anyhow::Error {
    anyhow!("storage object not found: {path}")
}
