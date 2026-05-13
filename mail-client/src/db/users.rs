//! User CRUD with argon2id password hashing.

use anyhow::{Context, Result, anyhow};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng};
use argon2::Argon2;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub username: String,
    pub password_hash: String,
    pub created_at: String,
}

pub fn hash_password(plain: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow!("hash password: {e}"))
}

pub fn verify_password(plain: &str, encoded_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(encoded_hash) else { return false };
    Argon2::default().verify_password(plain.as_bytes(), &parsed).is_ok()
}

pub async fn create(pool: &SqlitePool, username: &str, plain_password: &str) -> Result<User> {
    let id = Uuid::now_v7().to_string();
    let hash = hash_password(plain_password)?;
    sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(username)
        .bind(&hash)
        .execute(pool)
        .await
        .with_context(|| format!("insert user {username}"))?;
    find_by_username(pool, username)
        .await?
        .ok_or_else(|| anyhow!("user vanished after insert: {username}"))
}

pub async fn find_by_username(pool: &SqlitePool, username: &str) -> Result<Option<User>> {
    let row = sqlx::query_as::<_, User>(
        "SELECT id, username, password_hash, created_at FROM users WHERE username = ?",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn find_by_id(pool: &SqlitePool, id: &str) -> Result<Option<User>> {
    let row = sqlx::query_as::<_, User>(
        "SELECT id, username, password_hash, created_at FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn mempool() -> SqlitePool {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn create_then_find_and_verify() {
        let pool = mempool().await;
        let u = create(&pool, "alice@example.com", "hunter2").await.unwrap();
        assert_eq!(u.username, "alice@example.com");
        let found = find_by_username(&pool, "alice@example.com").await.unwrap().unwrap();
        assert_eq!(found.id, u.id);
        assert!(verify_password("hunter2", &found.password_hash));
        assert!(!verify_password("wrong", &found.password_hash));
    }

    #[tokio::test]
    async fn duplicate_username_fails() {
        let pool = mempool().await;
        create(&pool, "a@x", "p").await.unwrap();
        assert!(create(&pool, "a@x", "p2").await.is_err());
    }
}
