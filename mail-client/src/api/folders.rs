//! GET /folders — list Maildir++ folders for the logged-in user.

use std::collections::BTreeMap;

use axum::Router;
use axum::extract::State;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use serde::Serialize;

use crate::api::{AppState, internal};
use crate::auth::AuthSession;
use crate::storage::path;

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub unread: u32,
    pub total: u32,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/folders", get(list))
}

async fn list(State(state): State<AppState>, auth: AuthSession) -> Response {
    let Some(user) = auth.user else { unreachable!("require_auth middleware") };
    let mailbox = path::mailbox_dir(&user.0.username);
    match collect(&*state.storage, &mailbox).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => internal(e),
    }
}

pub async fn collect(
    storage: &dyn crate::storage::Storage,
    mailbox: &str,
) -> anyhow::Result<Vec<Folder>> {
    let entries = storage.list(mailbox).await?;
    let mut counts: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for rel in entries {
        // Expect <mailbox>/<folder>/(cur|new|tmp)/<name>
        let suffix = match rel.strip_prefix(&format!("{mailbox}/")) {
            Some(s) => s,
            None => continue,
        };
        let mut parts = suffix.splitn(3, '/');
        let folder = parts.next().unwrap_or("");
        let sub = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("");
        if folder.is_empty() || name.is_empty() { continue; }
        if name.ends_with(".meta.json") { continue; }
        if sub == "tmp" { continue; }
        let entry = counts.entry(folder.to_string()).or_insert((0, 0));
        entry.1 += 1; // total
        let unread_here = match sub {
            "new" => true,
            "cur" => !path::flags_of(name).contains('S'),
            _ => false,
        };
        if unread_here { entry.0 += 1; }
    }
    Ok(counts.into_iter()
        .map(|(name, (unread, total))| Folder { name, unread, total })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;
    use crate::storage::filesystem::FsStorage;
    use bytes::Bytes;

    #[tokio::test]
    async fn counts_inbox_unread_total() {
        let td = tempfile::TempDir::new().unwrap();
        let s = FsStorage::new(td.path());
        // INBOX/cur/{seen, unseen}, INBOX/new/{1}, .Archive/cur/{seen}
        s.put("a@x/INBOX/cur/m1:2,S", Bytes::from_static(b"x")).await.unwrap();
        s.put("a@x/INBOX/cur/m2:2,", Bytes::from_static(b"x")).await.unwrap();
        s.put("a@x/INBOX/new/m3", Bytes::from_static(b"x")).await.unwrap();
        s.put("a@x/.Archive/cur/m4:2,S", Bytes::from_static(b"x")).await.unwrap();
        s.put("a@x/.Archive/cur/m4.meta.json", Bytes::from_static(b"{}")).await.unwrap();
        let v = collect(&s, "a@x").await.unwrap();
        let by: std::collections::HashMap<_, _> = v.iter().map(|f| (f.name.clone(), f)).collect();
        assert_eq!(by["INBOX"], &Folder { name: "INBOX".into(), unread: 2, total: 3 });
        assert_eq!(by[".Archive"], &Folder { name: ".Archive".into(), unread: 0, total: 1 });
    }
}
