//! Virus scanning over the clamd INSTREAM TCP protocol.
//!
//! Talks to `clamd` directly: sends `zINSTREAM\0` then a sequence of
//! `<be-u32 chunk-len><chunk-bytes>` and a final `<be-u32 0>`. Reads the
//! response (text terminated by NUL) and parses `OK` / `FOUND <sig>`.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::meta::VirusInfo;

#[async_trait]
pub trait VirusScanner: Send + Sync + 'static {
    async fn scan(&self, bytes: &[u8]) -> VirusInfo;
}

/// Scanner that always returns clean — used in tests and when clamd is disabled.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopScanner;

#[async_trait]
impl VirusScanner for NoopScanner {
    async fn scan(&self, _bytes: &[u8]) -> VirusInfo {
        VirusInfo { scanner: "noop".into(), clean: true, signature: None }
    }
}

/// Scanner that talks INSTREAM to clamd over TCP. Fails closed: scanner errors
/// produce `clean = false` so messages are routed to the virus quarantine.
#[derive(Debug, Clone)]
pub struct ClamdScanner {
    pub addr: String,
    pub max_retries: u32,
    pub timeout: Duration,
}

impl ClamdScanner {
    pub fn new(addr: impl Into<String>, max_retries: u32) -> Self {
        Self { addr: addr.into(), max_retries, timeout: Duration::from_secs(30) }
    }

    async fn try_scan(&self, bytes: &[u8]) -> Result<(bool, Option<String>)> {
        let mut s = TcpStream::connect(&self.addr).await
            .with_context(|| format!("connect {}", self.addr))?;
        s.write_all(b"zINSTREAM\0").await?;
        for chunk in bytes.chunks(64 * 1024) {
            s.write_all(&(chunk.len() as u32).to_be_bytes()).await?;
            s.write_all(chunk).await?;
        }
        s.write_all(&0u32.to_be_bytes()).await?;
        s.flush().await?;

        let mut resp = Vec::with_capacity(128);
        let n = timeout(self.timeout, s.read_to_end(&mut resp))
            .await
            .context("clamd read timeout")??;
        let text = String::from_utf8_lossy(&resp[..n]).trim_end_matches('\0').trim().to_string();
        // typical responses: "stream: OK" or "stream: Eicar-Test-Signature FOUND"
        if let Some(rest) = text.strip_prefix("stream:") {
            let r = rest.trim();
            if r == "OK" {
                return Ok((true, None));
            }
            if let Some(sig) = r.strip_suffix("FOUND") {
                return Ok((false, Some(sig.trim().to_string())));
            }
        }
        bail!("unexpected clamd response: {text}")
    }
}

#[async_trait]
impl VirusScanner for ClamdScanner {
    async fn scan(&self, bytes: &[u8]) -> VirusInfo {
        let mut last: Option<anyhow::Error> = None;
        for attempt in 0..=self.max_retries {
            match self.try_scan(bytes).await {
                Ok((clean, signature)) => {
                    return VirusInfo { scanner: "clamav".into(), clean, signature };
                }
                Err(e) => {
                    tracing::warn!(attempt, error = %e, "clamd scan failed");
                    last = Some(e);
                    let backoff = Duration::from_millis(100u64 << attempt.min(6));
                    tokio::time::sleep(backoff).await;
                }
            }
        }
        // fail-closed: treat scanner failure as a virus so the message is quarantined
        VirusInfo {
            scanner: "clamav".into(),
            clean: false,
            signature: Some(format!(
                "scanner-error: {}",
                last.map(|e| e.to_string()).unwrap_or_else(|| "unknown".into())
            )),
        }
    }
}
