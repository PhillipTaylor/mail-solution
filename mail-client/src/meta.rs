//! Sidecar `meta.json` types and storage helpers.
//!
//! Identical copy of the type definitions in `mail-client/src/meta.rs`.

use anyhow::{Context, Result};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::storage::Storage;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MetaFile {
    pub schema_version: u32,
    pub received_at: String,
    pub processed_at: String,
    pub from: String,
    pub to: Vec<String>,
    pub subject: String,
    pub size_bytes: u64,
    pub virus: VirusInfo,
    pub spam: SpamInfo,
    pub summary: String,
    pub importance: u8,
    pub applied_rules: Vec<String>,
    pub final_folder: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct VirusInfo {
    pub scanner: String,
    pub clean: bool,
    pub signature: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SpamInfo {
    pub scanner: String,
    pub is_spam: bool,
    pub confidence: f32,
    pub model: String,
}

pub async fn read(storage: &dyn Storage, path: &str) -> Result<MetaFile> {
    let bytes = storage.get(path).await?;
    let m: MetaFile = serde_json::from_slice(&bytes)
        .with_context(|| format!("parse meta json {path}"))?;
    Ok(m)
}

pub async fn write(storage: &dyn Storage, path: &str, m: &MetaFile) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(m).context("serialize meta json")?;
    storage.put(path, Bytes::from(bytes)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> MetaFile {
        MetaFile {
            schema_version: 1,
            received_at: "2026-05-05T10:11:12Z".into(),
            processed_at: "2026-05-05T10:11:14Z".into(),
            from: "bob@example.org".into(),
            to: vec!["alice@example.com".into()],
            subject: "Re: lunch".into(),
            size_bytes: 12345,
            virus: VirusInfo { scanner: "clamav".into(), clean: true, signature: None },
            spam: SpamInfo {
                scanner: "ollama".into(),
                is_spam: false,
                confidence: 0.07,
                model: "llama3.1:8b".into(),
            },
            summary: "Bob confirms lunch.".into(),
            importance: 42,
            applied_rules: vec!["github-to-work".into()],
            final_folder: "INBOX".into(),
        }
    }

    #[test]
    fn roundtrip_json() {
        let m = sample();
        let s = serde_json::to_string(&m).unwrap();
        let back: MetaFile = serde_json::from_str(&s).unwrap();
        assert_eq!(back, m);
    }
}
