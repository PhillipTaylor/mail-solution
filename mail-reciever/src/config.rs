//! TOML + env config for `mail-reciever`.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::storage::StorageConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub hostname: String,
    pub bind_smtp: String,
    pub bind_submission: String,
    #[serde(default = "default_max_message_bytes")]
    pub max_message_bytes: u64,
    pub allowed_domains: Vec<String>,
    pub storage: StorageConfig,
    #[serde(default = "default_log_format")]
    pub log_format: String,
}

fn default_max_message_bytes() -> u64 {
    26_214_400
}
fn default_log_format() -> String {
    "pretty".into()
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("read config {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&raw).with_context(|| "parse config TOML")?;
        cfg.apply_env_overrides();
        cfg.validate()?;
        Ok(cfg)
    }

    fn apply_env_overrides(&mut self) {
        if let Ok(v) = std::env::var("MAIL_RECIEVER_HOSTNAME") {
            self.hostname = v;
        }
        if let Ok(v) = std::env::var("MAIL_RECIEVER_BIND_SMTP") {
            self.bind_smtp = v;
        }
        if let Ok(v) = std::env::var("MAIL_RECIEVER_BIND_SUBMISSION") {
            self.bind_submission = v;
        }
        if let Ok(v) = std::env::var("LOG_FORMAT") {
            self.log_format = v;
        }
    }

    fn validate(&self) -> Result<()> {
        if self.hostname.trim().is_empty() {
            bail!("hostname must not be empty");
        }
        if self.allowed_domains.is_empty() {
            bail!("allowed_domains must contain at least one domain");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::BackendKind;

    #[test]
    fn parses_filesystem_backend() {
        let toml = r#"
hostname = "h.example"
bind_smtp = "0.0.0.0:25"
bind_submission = "0.0.0.0:587"
allowed_domains = ["example.com"]
[storage]
backend = "filesystem"
[storage.filesystem]
root = "/var/mail"
"#;
        let cfg: Config = toml::from_str(toml).unwrap();
        assert_eq!(cfg.hostname, "h.example");
        assert_eq!(cfg.storage.backend, BackendKind::Filesystem);
        assert_eq!(cfg.storage.filesystem.as_ref().unwrap().root, "/var/mail");
        cfg.validate().unwrap();
    }

    #[test]
    fn rejects_empty_allowed_domains() {
        let toml = r#"
hostname = "h"
bind_smtp = ""
bind_submission = ""
allowed_domains = []
[storage]
backend = "filesystem"
[storage.filesystem]
root = "/x"
"#;
        let cfg: Config = toml::from_str(toml).unwrap();
        assert!(cfg.validate().is_err());
    }
}
