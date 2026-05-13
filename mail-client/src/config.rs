//! TOML + env config for `mail-client`.

use std::net::SocketAddr;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::storage::StorageConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_bind_addr")]
    pub bind_addr: String,
    #[serde(default = "default_static_dir")]
    pub static_dir: String,
    #[serde(default)]
    pub secure_cookies: bool,
    #[serde(default = "default_session_secret_env")]
    pub session_secret_env: String,
    #[serde(default = "default_session_ttl_secs")]
    pub session_ttl_secs: u64,
    #[serde(default = "default_log_format")]
    pub log_format: String,
    pub sqlite: SqliteConfig,
    pub storage: StorageConfig,
}

fn default_bind_addr() -> String { "127.0.0.1:8080".into() }
fn default_static_dir() -> String { "web/dist".into() }
fn default_session_secret_env() -> String { "SESSION_SECRET".into() }
fn default_session_ttl_secs() -> u64 { 60 * 60 * 24 * 14 }
fn default_log_format() -> String { "pretty".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SqliteConfig {
    pub path: String,
}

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
        if let Ok(v) = std::env::var("MAIL_CLIENT_BIND_ADDR") { self.bind_addr = v; }
        if let Ok(v) = std::env::var("MAIL_CLIENT_STATIC_DIR") { self.static_dir = v; }
        if let Ok(v) = std::env::var("LOG_FORMAT") { self.log_format = v; }
    }

    fn validate(&self) -> Result<()> {
        let _: SocketAddr = self.bind_addr.parse()
            .with_context(|| format!("invalid bind_addr: {}", self.bind_addr))?;
        if self.sqlite.path.trim().is_empty() {
            bail!("[sqlite].path is required");
        }
        Ok(())
    }

    pub fn bind_socket(&self) -> SocketAddr {
        self.bind_addr.parse().expect("validated in load()")
    }
}
