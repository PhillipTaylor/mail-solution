//! Login / logout / me endpoints.

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;
use serde::Serialize;

use crate::auth::{AuthSession, Credentials};

pub fn router() -> Router<crate::api::AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
}

#[derive(Serialize)]
struct Me {
    username: String,
}

async fn login(mut auth: AuthSession, Json(creds): Json<Credentials>) -> impl IntoResponse {
    let user = match auth.authenticate(creds).await {
        Ok(Some(u)) => u,
        Ok(None) => return StatusCode::UNAUTHORIZED.into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "auth backend error");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if let Err(e) = auth.login(&user).await {
        tracing::error!(error = %e, "auth.login failed");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn logout(mut auth: AuthSession) -> impl IntoResponse {
    if let Err(e) = auth.logout().await {
        tracing::error!(error = %e, "auth.logout failed");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn me(auth: AuthSession) -> impl IntoResponse {
    match auth.user {
        Some(u) => Json(Me { username: u.0.username }).into_response(),
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}
