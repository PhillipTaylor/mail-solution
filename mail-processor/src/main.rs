//! `mail-processor` — watches `INBOX/new/`, scans + classifies each message,
//! evaluates per-mailbox rules, and atomically delivers to the destination.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;
use tokio::signal;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use mail_processor::{
    config, logging, ollama, pipeline, storage, virus, watcher,
};

#[derive(Parser, Debug)]
#[command(name = "mail-processor", about = "Scan, classify, route incoming mail")]
struct Args {
    #[arg(long, default_value = "config.toml")]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let cfg = config::Config::load(&args.config)?;
    logging::init(&cfg.log_format);

    info!(hostname = %cfg.hostname, concurrency = cfg.concurrency, "starting mail-processor");
    let storage = storage::build(&cfg.storage).await.context("build storage")?;

    let scanner: Arc<dyn virus::VirusScanner> = if cfg.clamav.addr == "disabled" {
        warn!("clamav disabled — all messages treated as clean");
        Arc::new(virus::NoopScanner)
    } else {
        Arc::new(virus::ClamdScanner::new(cfg.clamav.addr.clone(), cfg.clamav.max_retries))
    };

    let classifier: Arc<dyn ollama::Classifier> = if cfg.ollama.url == "disabled" {
        warn!("ollama disabled — using null classifier");
        Arc::new(ollama::NullClassifier)
    } else {
        let oc = ollama::OllamaConfig {
            url: cfg.ollama.url.clone(),
            model: cfg.ollama.model.clone(),
            timeout: cfg.ollama_timeout(),
            max_body_chars: cfg.ollama.max_body_chars,
        };
        Arc::new(ollama::OllamaClassifier::new(oc).context("build ollama client")?)
    };

    let ctx = Arc::new(pipeline::Ctx {
        storage: storage.clone(),
        scanner,
        classifier,
    });

    let (tx, mut rx) = mpsc::channel::<watcher::NewMessage>(1024);
    let watcher_box: Box<dyn watcher::NewMailWatcher> = match cfg.storage.backend {
        storage::BackendKind::Filesystem => {
            let root = cfg
                .storage
                .filesystem
                .as_ref()
                .map(|f| f.root.clone())
                .unwrap_or_default();
            Box::new(watcher::notify_fs::FsWatcher::new(root, storage.clone()))
        }
        _ => Box::new(watcher::poll::PollWatcher::new(
            storage.clone(),
            cfg.poll_interval(),
            cfg.poll_seen_capacity,
        )),
    };
    let tx_w = tx.clone();
    let watcher_task = tokio::spawn(async move { watcher_box.run(tx_w).await });
    drop(tx);

    // Worker pool. We use a single shared receiver behind a Mutex; the simplest
    // way is to spawn N tasks all draining via a Mutex<mpsc::Receiver>.
    let rx = Arc::new(tokio::sync::Mutex::new(rx_take(&mut rx)));
    let mut workers = Vec::with_capacity(cfg.concurrency);
    for i in 0..cfg.concurrency {
        let ctx = ctx.clone();
        let rx = rx.clone();
        workers.push(tokio::spawn(async move {
            loop {
                let item = { rx.lock().await.recv().await };
                let Some(msg) = item else { break; };
                if let Err(e) = pipeline::process_one(&ctx, msg.clone()).await {
                    error!(worker = i, error = %e, path = %msg.full_path, "process_one failed");
                }
            }
        }));
    }

    tokio::select! {
        _ = signal::ctrl_c() => info!("shutdown signal received"),
        r = watcher_task => match r {
            Ok(Ok(())) => info!("watcher exited"),
            Ok(Err(e)) => error!(error = %e, "watcher errored"),
            Err(e) => error!(error = %e, "watcher join error"),
        },
    }
    for w in workers {
        let _ = w.await;
    }
    Ok(())
}

/// Owns the existing receiver so it can be moved into a Mutex.
fn rx_take<T>(r: &mut mpsc::Receiver<T>) -> mpsc::Receiver<T> {
    std::mem::replace(r, mpsc::channel::<T>(1).1)
}
