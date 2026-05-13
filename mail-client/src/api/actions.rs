//! POST /messages/:id/move, /mark-read, DELETE /messages/:id (soft → .Trash).

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{delete, post};
use serde::Deserialize;

use crate::api::{AppState, internal};
use crate::api::messages::decode_id;
use crate::auth::AuthSession;
use crate::maildir::{self, Flags};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/messages/{id}/move", post(move_msg))
        .route("/messages/{id}/mark-read", post(mark_read))
        .route("/messages/{id}", delete(delete_msg))
}

#[derive(Deserialize)]
struct MoveBody { to_folder: String }

#[derive(Deserialize)]
struct ReadBody { read: bool }

async fn move_msg(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<String>,
    Json(body): Json<MoveBody>,
) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    let Some((folder, basename)) = decode_id(&id) else {
        return (StatusCode::BAD_REQUEST, "bad id").into_response();
    };
    if !valid_folder(&body.to_folder) {
        return (StatusCode::BAD_REQUEST, "bad target folder").into_response();
    }
    let entry = match maildir::find_cur(&*state.storage, &user, &folder, &basename).await {
        Ok(Some(e)) => e,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return internal(e),
    };
    if folder == body.to_folder {
        return StatusCode::NO_CONTENT.into_response();
    }
    match maildir::move_to_folder(&*state.storage, &user, &entry, &body.to_folder).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => internal(e),
    }
}

async fn mark_read(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<String>,
    Json(body): Json<ReadBody>,
) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    let Some((folder, basename)) = decode_id(&id) else {
        return (StatusCode::BAD_REQUEST, "bad id").into_response();
    };
    let entry = match maildir::find_cur(&*state.storage, &user, &folder, &basename).await {
        Ok(Some(e)) => e,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return internal(e),
    };
    let mut flags = Flags::parse(&entry.flags_suffix);
    flags.seen = body.read;
    match maildir::set_flags(&*state.storage, &entry, flags).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => internal(e),
    }
}

async fn delete_msg(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<String>,
) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    let Some((folder, basename)) = decode_id(&id) else {
        return (StatusCode::BAD_REQUEST, "bad id").into_response();
    };
    let entry = match maildir::find_cur(&*state.storage, &user, &folder, &basename).await {
        Ok(Some(e)) => e,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return internal(e),
    };
    if folder == ".Trash" {
        // hard delete from trash
        if let Err(e) = state.storage.delete(&entry.message_path).await {
            return internal(e);
        }
        let _ = state.storage.delete(&entry.meta_path).await;
        return StatusCode::NO_CONTENT.into_response();
    }
    match maildir::move_to_folder(&*state.storage, &user, &entry, ".Trash").await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => internal(e),
    }
}

fn valid_folder(name: &str) -> bool {
    if name.is_empty() || name.contains('/') || name.contains("..") { return false; }
    name == "INBOX" || name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_validation() {
        assert!(valid_folder("INBOX"));
        assert!(valid_folder(".Archive"));
        assert!(valid_folder(".Quarantine.Spam"));
        assert!(!valid_folder(""));
        assert!(!valid_folder("Random"));
        assert!(!valid_folder("../etc"));
        assert!(!valid_folder(".a/b"));
    }
}
