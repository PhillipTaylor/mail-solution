//! `mail-reciever` — minimal SMTP server that writes RFC822 messages to
//! `<mailbox>/INBOX/new/` via the `Storage` trait.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;
use tokio::net::TcpListener;
use tokio::signal;
use tracing::info;

use mail_reciever::{config, logging, smtp, storage};

#[derive(Parser, Debug)]
#[command(name = "mail-reciever", about = "Minimal SMTP receiver writing to maildir storage")]
struct Args {
    #[arg(long, default_value = "config.toml")]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let cfg = config::Config::load(&args.config)?;
    logging::init(&cfg.log_format);

    info!(hostname = %cfg.hostname, "starting mail-reciever");
    let storage = storage::build(&cfg.storage).await.context("build storage")?;

    let server_cfg = Arc::new(smtp::ServerConfig {
        hostname: cfg.hostname.clone(),
        allowed_domains: cfg.allowed_domains.clone(),
        max_message_bytes: cfg.max_message_bytes,
    });

    let l_smtp = TcpListener::bind(&cfg.bind_smtp).await
        .with_context(|| format!("bind smtp {}", cfg.bind_smtp))?;
    let l_sub = TcpListener::bind(&cfg.bind_submission).await
        .with_context(|| format!("bind submission {}", cfg.bind_submission))?;

    let s1 = storage.clone();
    let c1 = server_cfg.clone();
    let task_smtp = tokio::spawn(async move { smtp::run(l_smtp, s1, c1, "smtp").await });
    let s2 = storage.clone();
    let c2 = server_cfg.clone();
    let task_sub = tokio::spawn(async move { smtp::run(l_sub, s2, c2, "submission").await });

    tokio::select! {
        _ = signal::ctrl_c() => { info!("shutdown signal received"); }
        r = task_smtp => { r??; }
        r = task_sub => { r??; }
    }
    Ok(())
}
