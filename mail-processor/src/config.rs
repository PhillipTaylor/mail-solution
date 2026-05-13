//! TOML + env config for `mail-processor`.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::storage::StorageConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub hostname: String,
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
    #[serde(default = "default_log_format")]
    pub log_format: String,
    pub storage: StorageConfig,
    #[serde(default)]
    pub clamav: ClamavConfig,
    #[serde(default)]
    pub ollama: OllamaConfig,
    #[serde(default = "default_poll_interval")]
    pub poll_interval_secs: u64,
    #[serde(default = "default_seen_capacity")]
    pub poll_seen_capacity: usize,
}

fn default_concurrency() -> usize { 4 }
fn default_log_format() -> String { "pretty".into() }
fn default_poll_interval() -> u64 { 10 }
fn default_seen_capacity() -> usize { 10_000 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClamavConfig {
    /// Set to `disabled` to bypass clamav and treat all messages as clean.
    #[serde(default = "default_clamav_addr")]
    pub addr: String,
    #[serde(default = "default_clamav_retries")]
    pub max_retries: u32,
}

impl Default for ClamavConfig {
    fn default() -> Self {
        Self { addr: default_clamav_addr(), max_retries: default_clamav_retries() }
    }
}

fn default_clamav_addr() -> String { "disabled".into() }
fn default_clamav_retries() -> u32 { 3 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaConfig {
    /// Set to `disabled` to skip ollama and use a benign verdict for all messages.
    #[serde(default = "default_ollama_url")]
    pub url: String,
    #[serde(default = "default_ollama_model")]
    pub model: String,
    #[serde(default = "default_ollama_timeout")]
    pub request_timeout_secs: u64,
    #[serde(default = "default_max_body_chars")]
    pub max_body_chars: usize,
}

impl Default for OllamaConfig {
    fn default() -> Self {
        Self {
            url: default_ollama_url(),
            model: default_ollama_model(),
            request_timeout_secs: default_ollama_timeout(),
            max_body_chars: default_max_body_chars(),
        }
    }
}

fn default_ollama_url() -> String { "disabled".into() }
fn default_ollama_model() -> String { "llama3.1:8b".into() }
fn default_ollama_timeout() -> u64 { 60 }
fn default_max_body_chars() -> usize { 8000 }

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("read config {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&raw).context("parse config TOML")?;
        cfg.apply_env_overrides();
        cfg.validate()?;
        Ok(cfg)
    }

    fn apply_env_overrides(&mut self) {
        if let Ok(v) = std::env::var("MAIL_PROCESSOR_HOSTNAME") {
            self.hostname = v;
        }
        if let Ok(v) = std::env::var("LOG_FORMAT") {
            self.log_format = v;
        }
    }

    fn validate(&self) -> Result<()> {
        if self.hostname.trim().is_empty() {
            bail!("hostname must not be empty");
        }
        if self.concurrency == 0 {
            bail!("concurrency must be >= 1");
        }
        Ok(())
    }

    pub fn ollama_timeout(&self) -> Duration {
        Duration::from_secs(self.ollama.request_timeout_secs)
    }

    pub fn poll_interval(&self) -> Duration {
        Duration::from_secs(self.poll_interval_secs)
    }
}
