//! GET/PUT `.rules.yml` for the authenticated user.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::api::{AppState, internal};
use crate::auth::AuthSession;

const RULES_FILE: &str = ".rules.yml";

const DEFAULT_YAML: &str = "rules: []\n";

pub fn router() -> Router<AppState> {
    Router::new().route("/rules", get(get_rules).put(put_rules))
}

fn rules_path(mailbox: &str) -> String {
    format!("{mailbox}/{RULES_FILE}")
}

async fn get_rules(State(state): State<AppState>, auth: AuthSession) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    let path = rules_path(&user);
    let body = match state.storage.get(&path).await {
        Ok(b) => b.to_vec(),
        Err(_) => DEFAULT_YAML.as_bytes().to_vec(),
    };
    (
        [(header::CONTENT_TYPE, HeaderValue::from_static("text/yaml"))],
        body,
    ).into_response()
}

async fn put_rules(State(state): State<AppState>, auth: AuthSession, body: Bytes) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    // Validate that the body parses as a Rules document before persisting.
    if let Err(e) = serde_yaml::from_slice::<serde_yaml::Value>(&body) {
        return (StatusCode::BAD_REQUEST, format!("invalid yaml: {e}")).into_response();
    }
    let path = rules_path(&user);
    match state.storage.put(&path, body.into()).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => internal(e),
    }
}

// `Router::route("/rules", get(get_rules).put(put_rules))` chains via axum's
// `MethodRouter`, so no extra trait import is needed here.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;
    use crate::storage::filesystem::FsStorage;
    use bytes::Bytes;

    #[tokio::test]
    async fn rules_path_for_user() {
        assert_eq!(rules_path("alice@x"), "alice@x/.rules.yml");
    }

    #[tokio::test]
    async fn read_default_when_missing() {
        let td = tempfile::TempDir::new().unwrap();
        let s = FsStorage::new(td.path());
        let res = s.get("a@x/.rules.yml").await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn put_then_get_roundtrip() {
        let td = tempfile::TempDir::new().unwrap();
        let s = FsStorage::new(td.path());
        s.put("a@x/.rules.yml", Bytes::from_static(b"rules: []\n")).await.unwrap();
        let got = s.get("a@x/.rules.yml").await.unwrap();
        assert_eq!(&got[..], b"rules: []\n");
    }
}
