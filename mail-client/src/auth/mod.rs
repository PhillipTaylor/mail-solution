//! axum-login backend wrapping `db::users` with argon2 verification.

use axum_login::{AuthUser, AuthnBackend, UserId};
use serde::Deserialize;
use sqlx::SqlitePool;

use crate::db::users;

#[derive(Clone, Debug)]
pub struct AppUser(pub users::User);

impl AuthUser for AppUser {
    type Id = String;

    fn id(&self) -> Self::Id {
        self.0.id.clone()
    }

    fn session_auth_hash(&self) -> &[u8] {
        // Bound to the password hash so changing the password invalidates sessions.
        self.0.password_hash.as_bytes()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug)]
pub struct Backend {
    pool: SqlitePool,
}

impl Backend {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error("internal: {0}")]
    Internal(String),
}

impl AuthnBackend for Backend {
    type User = AppUser;
    type Credentials = Credentials;
    type Error = AuthError;

    async fn authenticate(
        &self,
        creds: Self::Credentials,
    ) -> Result<Option<Self::User>, Self::Error> {
        let user = users::find_by_username(&self.pool, &creds.username)
            .await
            .map_err(|e| AuthError::Internal(e.to_string()))?;
        let Some(u) = user else { return Ok(None) };
        // Argon2 verification is CPU-bound; offload it.
        let hash = u.password_hash.clone();
        let pw = creds.password;
        let ok = tokio::task::spawn_blocking(move || users::verify_password(&pw, &hash))
            .await
            .map_err(|e| AuthError::Internal(e.to_string()))?;
        Ok(if ok { Some(AppUser(u)) } else { None })
    }

    async fn get_user(&self, user_id: &UserId<Self>) -> Result<Option<Self::User>, Self::Error> {
        let u = users::find_by_id(&self.pool, user_id)
            .await
            .map_err(|e| AuthError::Internal(e.to_string()))?;
        Ok(u.map(AppUser))
    }
}

pub type AuthSession = axum_login::AuthSession<Backend>;

pub mod handlers;

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup() -> (Backend, SqlitePool) {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        users::create(&pool, "alice@x", "hunter2").await.unwrap();
        (Backend::new(pool.clone()), pool)
    }

    #[tokio::test]
    async fn authenticate_happy_and_wrong() {
        let (b, _) = setup().await;
        let ok = b.authenticate(Credentials { username: "alice@x".into(), password: "hunter2".into() })
            .await.unwrap();
        assert!(ok.is_some());
        let bad = b.authenticate(Credentials { username: "alice@x".into(), password: "wrong".into() })
            .await.unwrap();
        assert!(bad.is_none());
        let missing = b.authenticate(Credentials { username: "nobody@x".into(), password: "x".into() })
            .await.unwrap();
        assert!(missing.is_none());
    }
}
