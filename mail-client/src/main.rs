//! `mail-client` — Axum web server with SQLite-backed sessions and a React SPA.

use std::path::PathBuf;

use anyhow::{Context, Result};
use axum::Router;
use clap::{Parser, Subcommand};
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tower_sessions::cookie::time::Duration as CookieDuration;
use tower_sessions::{Expiry, SessionManagerLayer};
use tower_sessions_sqlx_store::SqliteStore;
use tracing::info;

use mail_client::{api, auth, config, db, logging, static_files, storage};

#[derive(Parser, Debug)]
#[command(name = "mail-client", about = "Web mail client (API + SPA)")]
struct Args {
    #[arg(long, default_value = "config.toml")]
    config: PathBuf,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Create a user with the given e-mail address and password.
    CreateUser { username: String, password: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let cfg = config::Config::load(&args.config)?;
    logging::init(&cfg.log_format);

    let pool = db::pool(&cfg.sqlite.path).await?;

    if let Some(Cmd::CreateUser { username, password }) = args.cmd {
        let user = db::users::create(&pool, &username, &password).await?;
        println!("created user {} (id={})", user.username, user.id);
        return Ok(());
    }

    let storage = storage::build(&cfg.storage).await.context("build storage")?;
    let backend = auth::Backend::new(pool.clone());
    let session_store = SqliteStore::new(pool.clone());
    session_store.migrate().await.context("session store migrate")?;

    let secret = std::env::var(&cfg.session_secret_env)
        .with_context(|| format!("env {} not set", cfg.session_secret_env))?;
    if secret.len() < 32 {
        anyhow::bail!("{} must be at least 32 bytes", cfg.session_secret_env);
    }

    let session_layer = SessionManagerLayer::new(session_store)
        .with_secure(cfg.secure_cookies)
        .with_expiry(Expiry::OnInactivity(CookieDuration::seconds(cfg.session_ttl_secs as i64)));
    let auth_layer = axum_login::AuthManagerLayerBuilder::new(backend, session_layer).build();

    let state = api::AppState { storage, pool };
    let api_router = api::router(state.clone()).layer(auth_layer);

    let app: Router = Router::new()
        .nest("/api", api_router)
        .merge(static_files::router(&cfg.static_dir))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = cfg.bind_socket();
    info!(%addr, "mail-client listening");
    let listener = TcpListener::bind(addr).await
        .with_context(|| format!("bind {addr}"))?;
    axum::serve(listener, app).await?;
    Ok(())
}
