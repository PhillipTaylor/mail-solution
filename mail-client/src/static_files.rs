//! Serves the built SPA out of `static_dir` with `index.html` fallback for
//! client-side routing.

use std::path::PathBuf;

use axum::Router;
use tower_http::services::{ServeDir, ServeFile};

pub fn router(static_dir: &str) -> Router<crate::api::AppState> {
    let dir = PathBuf::from(static_dir);
    let index = dir.join("index.html");
    let serve = ServeDir::new(&dir).not_found_service(ServeFile::new(index));
    Router::new().fallback_service(serve)
}
