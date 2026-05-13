//! Minimal SMTP server (RFC 5321). Supports HELO/EHLO, MAIL FROM, RCPT TO,
//! DATA (with dot-stuffing termination), RSET, NOOP, QUIT. No AUTH, no TLS.
//!
//! On a successful DATA, hands off the message to `maildir::write_incoming`
//! and emits the per-message log line required by the spec.

use std::sync::Arc;

use anyhow::{Context, Result};
use bytes::Bytes;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tracing::{debug, info, warn};

use crate::maildir;
use crate::storage::Storage;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub hostname: String,
    pub allowed_domains: Vec<String>,
    pub max_message_bytes: u64,
}

pub async fn run(
    listener: TcpListener,
    storage: Arc<dyn Storage>,
    cfg: Arc<ServerConfig>,
    label: &'static str,
) -> Result<()> {
    info!(label, addr = %listener.local_addr()?, "smtp listener bound");
    loop {
        let (sock, peer) = listener.accept().await.context("accept")?;
        let storage = storage.clone();
        let cfg = cfg.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_session(sock, storage, cfg, peer).await {
                debug!(?peer, error = %e, "smtp session ended with error");
            }
        });
    }
}

#[derive(Default)]
struct Session {
    helo: Option<String>,
    from: Option<String>,
    rcpts: Vec<String>,
}

async fn handle_session(
    sock: TcpStream,
    storage: Arc<dyn Storage>,
    cfg: Arc<ServerConfig>,
    peer: std::net::SocketAddr,
) -> Result<()> {
    let (rd, mut wr) = sock.into_split();
    let mut rd = BufReader::new(rd);
    let mut line = String::new();

    write_line(&mut wr, &format!("220 {} ESMTP ready", cfg.hostname)).await?;

    let mut sess = Session::default();
    loop {
        line.clear();
        let n = rd.read_line(&mut line).await?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        debug!(?peer, cmd = trimmed, "smtp <-");
        let (verb, rest) = split_verb(trimmed);
        match verb.to_ascii_uppercase().as_str() {
            "HELO" => {
                sess.helo = Some(rest.to_string());
                write_line(&mut wr, &format!("250 {}", cfg.hostname)).await?;
            }
            "EHLO" => {
                sess.helo = Some(rest.to_string());
                write_line(&mut wr, &format!("250-{}", cfg.hostname)).await?;
                write_line(&mut wr, &format!("250-SIZE {}", cfg.max_message_bytes)).await?;
                write_line(&mut wr, "250 8BITMIME").await?;
            }
            "MAIL" => match parse_addr_after("FROM:", rest) {
                Some(a) => {
                    sess.from = Some(a);
                    sess.rcpts.clear();
                    write_line(&mut wr, "250 2.1.0 OK").await?;
                }
                None => write_line(&mut wr, "501 5.5.4 syntax: MAIL FROM:<addr>").await?,
            },
            "RCPT" => match parse_addr_after("TO:", rest) {
                Some(a) => {
                    if sess.from.is_none() {
                        write_line(&mut wr, "503 5.5.1 need MAIL first").await?;
                    } else if !is_allowed_rcpt(&a, &cfg.allowed_domains) {
                        write_line(&mut wr, "550 5.7.1 relay denied").await?;
                    } else {
                        sess.rcpts.push(a);
                        write_line(&mut wr, "250 2.1.5 OK").await?;
                    }
                }
                None => write_line(&mut wr, "501 5.5.4 syntax: RCPT TO:<addr>").await?,
            },
            "DATA" => {
                if sess.from.is_none() || sess.rcpts.is_empty() {
                    write_line(&mut wr, "503 5.5.1 need MAIL and RCPT first").await?;
                    continue;
                }
                write_line(&mut wr, "354 end with <CR><LF>.<CR><LF>").await?;
                let data = read_data(&mut rd, cfg.max_message_bytes).await?;
                if data.len() as u64 > cfg.max_message_bytes {
                    write_line(&mut wr, "552 5.3.4 message too big").await?;
                    sess = Session { helo: sess.helo, ..Default::default() };
                    continue;
                }
                let from = sess.from.clone().unwrap_or_default();
                let rcpts = sess.rcpts.clone();
                let bytes = Bytes::from(data);
                match maildir::write_incoming(storage.as_ref(), &cfg.hostname, &from, &rcpts, &bytes).await {
                    Ok(stored) => {
                        for path in &stored {
                            for rcpt in &rcpts {
                                info!(from = %from, to = %rcpt, size = bytes.len(), stored = %path, "received");
                            }
                        }
                        write_line(&mut wr, "250 2.0.0 OK queued").await?;
                    }
                    Err(e) => {
                        warn!(error = %e, "write_incoming failed");
                        write_line(&mut wr, "451 4.3.0 storage error").await?;
                    }
                }
                sess = Session { helo: sess.helo, ..Default::default() };
            }
            "RSET" => {
                sess.from = None;
                sess.rcpts.clear();
                write_line(&mut wr, "250 2.0.0 OK").await?;
            }
            "NOOP" => write_line(&mut wr, "250 2.0.0 OK").await?,
            "QUIT" => {
                write_line(&mut wr, &format!("221 2.0.0 {} closing", cfg.hostname)).await?;
                break;
            }
            "" => {} // ignore stray empty lines
            _ => write_line(&mut wr, "502 5.5.2 command not implemented").await?,
        }
    }
    Ok(())
}

async fn write_line<W: AsyncWriteExt + Unpin>(w: &mut W, s: &str) -> std::io::Result<()> {
    w.write_all(s.as_bytes()).await?;
    w.write_all(b"\r\n").await?;
    w.flush().await
}

fn split_verb(s: &str) -> (&str, &str) {
    match s.find(|c: char| c == ' ' || c == '\t') {
        Some(i) => (&s[..i], s[i..].trim_start()),
        None => (s, ""),
    }
}

/// Parses `<addr>` after a leading `prefix` like "FROM:" or "TO:" (case-insensitive),
/// stripping `<…>` and ignoring trailing ESMTP parameters.
fn parse_addr_after(prefix: &str, rest: &str) -> Option<String> {
    let lower = rest.to_ascii_lowercase();
    let p = prefix.to_ascii_lowercase();
    let i = lower.find(&p)?;
    let after = rest[i + prefix.len()..].trim_start();
    let after = after.split_whitespace().next().unwrap_or("");
    let inner = after.trim_start_matches('<').trim_end_matches('>');
    if inner.is_empty() { Some(String::new()) } else { Some(inner.to_string()) }
}

fn is_allowed_rcpt(addr: &str, allowed: &[String]) -> bool {
    if let Some((_, dom)) = addr.rsplit_once('@') {
        return allowed.iter().any(|d| d.eq_ignore_ascii_case(dom));
    }
    false
}

/// Reads a DATA payload terminated by `\r\n.\r\n`, performing dot-unstuffing.
/// Stops reading once `cap` bytes are buffered (the caller decides what to do then).
async fn read_data<R: AsyncBufReadExt + Unpin>(r: &mut R, cap: u64) -> std::io::Result<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        let n = r.read_line(&mut line).await?;
        if n == 0 {
            break; // peer closed
        }
        if line == ".\r\n" || line == ".\n" {
            break;
        }
        let bytes = if let Some(rest) = line.strip_prefix('.') {
            rest.as_bytes()
        } else {
            line.as_bytes()
        };
        if (out.len() as u64).saturating_add(bytes.len() as u64) > cap.saturating_add(1) {
            // keep reading to consume the message but don't grow indefinitely
            continue;
        }
        out.extend_from_slice(bytes);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_from_strips_brackets() {
        assert_eq!(parse_addr_after("FROM:", "FROM:<a@b.com>").as_deref(), Some("a@b.com"));
        assert_eq!(parse_addr_after("FROM:", "from:<a@b.com> SIZE=100").as_deref(), Some("a@b.com"));
        assert_eq!(parse_addr_after("TO:", "TO:<>").as_deref(), Some(""));
    }

    #[test]
    fn allowed_rcpt_matches_domain() {
        let d = vec!["example.com".to_string()];
        assert!(is_allowed_rcpt("alice@example.com", &d));
        assert!(is_allowed_rcpt("alice@EXAMPLE.com", &d));
        assert!(!is_allowed_rcpt("alice@other.com", &d));
        assert!(!is_allowed_rcpt("not-an-addr", &d));
    }

    #[test]
    fn split_verb_basic() {
        assert_eq!(split_verb("EHLO foo"), ("EHLO", "foo"));
        assert_eq!(split_verb("QUIT"), ("QUIT", ""));
        assert_eq!(split_verb("MAIL FROM:<a@b>"), ("MAIL", "FROM:<a@b>"));
    }
}
