//! `/api` router. Composed of sub-routers for folders, messages, actions, and
//! rules. All routes here are protected by `require_auth`; auth handlers
//! mounted at the parent layer are excluded.

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use serde_json::json;
use sqlx::SqlitePool;

use crate::auth::AuthSession;
use crate::storage::Storage;

pub mod actions;
pub mod folders;
pub mod messages;
pub mod rules;

#[derive(Clone)]
pub struct AppState {
    pub storage: Arc<dyn Storage>,
    pub pool: SqlitePool,
}

/// Returns the `/api` router. The caller is responsible for mounting the
/// session/auth layers on top.
pub fn router(state: AppState) -> Router<AppState> {
    let auth = crate::auth::handlers::router();
    let protected = Router::new()
        .merge(folders::router())
        .merge(messages::router())
        .merge(actions::router())
        .merge(rules::router())
        .route_layer(middleware::from_fn(require_auth));
    Router::new()
        .merge(auth)
        .merge(protected)
        .with_state(state)
}

/// Middleware: returns 401 JSON for any unauthenticated request.
pub async fn require_auth(auth: AuthSession, req: Request, next: Next) -> Response {
    if auth.user.is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" }))).into_response();
    }
    next.run(req).await
}

/// Convenience: maps `anyhow::Error` to a 500 JSON response.
pub fn internal(e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "api internal error");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": e.to_string() })),
    ).into_response()
}
