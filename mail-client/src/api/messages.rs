//! GET /folders/:folder/messages — list summaries; GET /messages/:id (+ /raw, /part/:idx).

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow};
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use serde::{Deserialize, Serialize};

use crate::api::{AppState, internal};
use crate::auth::AuthSession;
use crate::maildir;
use crate::meta::MetaFile;
use crate::storage::{Storage, path as spath};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/folders/{folder}/messages", get(list_in_folder))
        .route("/messages/{id}", get(get_one))
        .route("/messages/{id}/raw", get(get_raw))
        .route("/messages/{id}/part/{idx}", get(get_part))
}

#[derive(Deserialize, Default)]
struct ListQuery {
    #[serde(default = "default_limit")]
    limit: usize,
    cursor: Option<String>,
}
fn default_limit() -> usize { 50 }

#[derive(Serialize)]
struct ListResp { items: Vec<MessageSummary>, next_cursor: Option<String> }

#[derive(Serialize)]
pub struct MessageSummary {
    pub id: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub flags: String,
    pub size_bytes: u64,
    pub summary: String,
    pub importance: u8,
    pub is_spam: bool,
}

#[derive(Serialize)]
pub struct PartInfo {
    pub idx: usize,
    pub content_type: String,
    pub filename: Option<String>,
    pub size_bytes: u64,
}

#[derive(Serialize)]
pub struct MessageDetail {
    #[serde(flatten)]
    pub summary: MessageSummary,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub headers: HashMap<String, String>,
    pub parts: Vec<PartInfo>,
    pub body_text: String,
    pub body_html: String,
}

/// `<folder>:<basename>` message id; `folder` is URL-encoded by callers.
pub fn encode_id(folder: &str, basename: &str) -> String {
    format!("{}:{}", urlencoding_encode(folder), basename)
}
pub fn decode_id(id: &str) -> Option<(String, String)> {
    let (f, b) = id.split_once(':')?;
    Some((urlencoding_decode(f), b.to_string()))
}

// Minimal percent-encoding that escapes `/` and `:` so the id stays unambiguous.
fn urlencoding_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '/' => out.push_str("%2F"),
            ':' => out.push_str("%3A"),
            '%' => out.push_str("%25"),
            _ => out.push(c),
        }
    }
    out
}
fn urlencoding_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i+1]), hex(bytes[i+2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}
fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[derive(Debug, Clone)]
struct ListedEntry {
    pub basename: String,
    pub flags: String,
    pub message_path: String,
    pub meta_path: String,
}

async fn enumerate(storage: &dyn Storage, mailbox: &str, folder: &str) -> Result<Vec<ListedEntry>> {
    let dir = format!("{}/{}", spath::mailbox_dir(mailbox), folder);
    let entries = storage.list(&dir).await?;
    let mut out = Vec::new();
    for rel in entries {
        let Some(name) = rel.rsplit('/').next() else { continue };
        if name.ends_with(".meta.json") { continue; }
        let basename = spath::strip_flags(name).to_string();
        let flags = spath::flags_of(name).to_string();
        let meta = format!("{}/cur/{}.meta.json", dir, basename);
        out.push(ListedEntry { basename, flags, message_path: rel, meta_path: meta });
    }
    out.sort_by(|a, b| b.basename.cmp(&a.basename)); // newest first (millis-prefixed)
    Ok(out)
}

async fn list_in_folder(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(folder): Path<String>,
    Query(q): Query<ListQuery>,
) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    let folder = urlencoding_decode(&folder);
    let entries = match enumerate(&*state.storage, &user, &folder).await {
        Ok(v) => v,
        Err(e) => return internal(e),
    };
    let limit = q.limit.clamp(1, 200);
    let start = match q.cursor.as_deref() {
        None => 0,
        Some(c) => entries.iter().position(|e| e.basename == c).map(|i| i + 1).unwrap_or(entries.len()),
    };
    let slice = &entries[start..entries.len().min(start + limit)];
    let next_cursor = if start + limit < entries.len() {
        slice.last().map(|e| e.basename.clone())
    } else { None };
    let mut items = Vec::with_capacity(slice.len());
    for e in slice {
        match summarize(&*state.storage, &user, &folder, e).await {
            Ok(s) => items.push(s),
            Err(err) => tracing::warn!(error = %err, basename = %e.basename, "summarize failed"),
        }
    }
    Json(ListResp { items, next_cursor }).into_response()
}

async fn summarize(
    storage: &dyn Storage,
    _mailbox: &str,
    folder: &str,
    e: &ListedEntry,
) -> Result<MessageSummary> {
    let raw = storage.get(&e.message_path).await?;
    let parsed = mailparse::parse_mail(&raw).context("parse mail")?;
    let from = first_header(&parsed, "from").unwrap_or_default();
    let subject = first_header(&parsed, "subject").unwrap_or_default();
    let date = first_header(&parsed, "date").unwrap_or_default();
    let meta: Option<MetaFile> = match storage.get(&e.meta_path).await {
        Ok(b) => serde_json::from_slice(&b).ok(),
        Err(_) => None,
    };
    let (summary, importance, is_spam) = match meta.as_ref() {
        Some(m) => (m.summary.clone(), m.importance, m.spam.is_spam),
        None => (String::new(), 50, false),
    };
    Ok(MessageSummary {
        id: encode_id(folder, &e.basename),
        from, subject, date,
        flags: e.flags.clone(),
        size_bytes: raw.len() as u64,
        summary, importance, is_spam,
    })
}

async fn get_one(State(state): State<AppState>, auth: AuthSession, Path(id): Path<String>) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    match build_detail(&*state.storage, &user, &id).await {
        Ok(d) => Json(d).into_response(),
        Err(e) => not_found_or_internal(e),
    }
}

async fn get_raw(State(state): State<AppState>, auth: AuthSession, Path(id): Path<String>) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    let (folder, basename) = match decode_id(&id) {
        Some(v) => v,
        None => return (StatusCode::BAD_REQUEST, "bad id").into_response(),
    };
    let entry = match maildir::find_cur(&*state.storage, &user, &folder, &basename).await {
        Ok(Some(e)) => e,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return internal(e),
    };
    match state.storage.get(&entry.message_path).await {
        Ok(bytes) => {
            let mut h = HeaderMap::new();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static("message/rfc822"));
            (h, bytes.to_vec()).into_response()
        }
        Err(e) => internal(e),
    }
}

async fn get_part(
    State(state): State<AppState>,
    auth: AuthSession,
    Path((id, idx)): Path<(String, usize)>,
) -> Response {
    let user = auth.user.as_ref().expect("require_auth").0.username.clone();
    let (folder, basename) = match decode_id(&id) {
        Some(v) => v,
        None => return (StatusCode::BAD_REQUEST, "bad id").into_response(),
    };
    let entry = match maildir::find_cur(&*state.storage, &user, &folder, &basename).await {
        Ok(Some(e)) => e,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return internal(e),
    };
    let bytes = match state.storage.get(&entry.message_path).await {
        Ok(b) => b,
        Err(e) => return internal(e),
    };
    let parsed = match mailparse::parse_mail(&bytes) {
        Ok(p) => p,
        Err(e) => return internal(e),
    };
    let parts = flatten_parts(&parsed);
    let Some(p) = parts.get(idx) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut h = HeaderMap::new();
    if let Ok(v) = HeaderValue::from_str(&p.content_type) {
        h.insert(header::CONTENT_TYPE, v);
    }
    let body = p.bytes.clone();
    (h, body).into_response()
}

fn not_found_or_internal(e: anyhow::Error) -> Response {
    let s = e.to_string();
    if s.contains("not found") {
        return StatusCode::NOT_FOUND.into_response();
    }
    internal(e)
}


async fn build_detail(storage: &dyn Storage, mailbox: &str, id: &str) -> Result<MessageDetail> {
    let (folder, basename) = decode_id(id).ok_or_else(|| anyhow!("bad id"))?;
    let entry = maildir::find_cur(storage, mailbox, &folder, &basename)
        .await?
        .ok_or_else(|| anyhow!("not found: {id}"))?;
    let raw = storage.get(&entry.message_path).await?;
    let parsed = mailparse::parse_mail(&raw).context("parse mail")?;
    let mut headers = HashMap::new();
    for h in &parsed.headers {
        headers.insert(h.get_key().to_ascii_lowercase(), h.get_value());
    }
    let from = headers.get("from").cloned().unwrap_or_default();
    let subject = headers.get("subject").cloned().unwrap_or_default();
    let date = headers.get("date").cloned().unwrap_or_default();
    let to = parse_addr_list(&headers.get("to").cloned().unwrap_or_default());
    let cc = parse_addr_list(&headers.get("cc").cloned().unwrap_or_default());

    let parts = flatten_parts(&parsed);
    let mut body_text = String::new();
    let mut body_html = String::new();
    let mut part_infos = Vec::with_capacity(parts.len());
    for (idx, p) in parts.iter().enumerate() {
        part_infos.push(PartInfo {
            idx,
            content_type: p.content_type.clone(),
            filename: p.filename.clone(),
            size_bytes: p.bytes.len() as u64,
        });
        if body_text.is_empty() && p.content_type.eq_ignore_ascii_case("text/plain") {
            body_text = String::from_utf8_lossy(&p.bytes).into_owned();
        } else if body_html.is_empty() && p.content_type.eq_ignore_ascii_case("text/html") {
            body_html = String::from_utf8_lossy(&p.bytes).into_owned();
        }
    }

    let meta: Option<MetaFile> = match storage.get(&entry.meta_path).await {
        Ok(b) => serde_json::from_slice(&b).ok(),
        Err(_) => None,
    };
    let (summary, importance, is_spam) = match meta.as_ref() {
        Some(m) => (m.summary.clone(), m.importance, m.spam.is_spam),
        None => (String::new(), 50, false),
    };
    Ok(MessageDetail {
        summary: MessageSummary {
            id: encode_id(&folder, &basename),
            from, subject, date,
            flags: entry.flags_suffix.clone(),
            size_bytes: raw.len() as u64,
            summary, importance, is_spam,
        },
        to, cc, headers, parts: part_infos, body_text, body_html,
    })
}

#[derive(Debug, Clone)]
struct FlatPart {
    content_type: String,
    filename: Option<String>,
    bytes: Vec<u8>,
}

fn flatten_parts(parsed: &mailparse::ParsedMail<'_>) -> Vec<FlatPart> {
    let mut out = Vec::new();
    walk(parsed, &mut out);
    out
}
fn walk(p: &mailparse::ParsedMail<'_>, out: &mut Vec<FlatPart>) {
    if p.subparts.is_empty() {
        out.push(FlatPart {
            content_type: p.ctype.mimetype.clone(),
            filename: p.get_content_disposition().params.get("filename").cloned(),
            bytes: p.get_body_raw().unwrap_or_default(),
        });
    } else {
        for sp in &p.subparts {
            walk(sp, out);
        }
    }
}

fn first_header(parsed: &mailparse::ParsedMail<'_>, name: &str) -> Option<String> {
    use mailparse::MailHeaderMap;
    parsed.headers.get_first_value(name)
}

fn parse_addr_list(s: &str) -> Vec<String> {
    if s.trim().is_empty() { return Vec::new(); }
    mailparse::addrparse(s)
        .map(|list| list.iter().map(|i| match i {
            mailparse::MailAddr::Single(s) => s.addr.clone(),
            mailparse::MailAddr::Group(g) => g.group_name.clone(),
        }).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_roundtrip() {
        let id = encode_id(".Archive", "1.uuid.h");
        assert_eq!(id, ".Archive:1.uuid.h");
        assert_eq!(decode_id(&id), Some((".Archive".into(), "1.uuid.h".into())));
        let weird = encode_id("Sent/2026", "1.uuid.h");
        assert_eq!(weird, "Sent%2F2026:1.uuid.h");
        assert_eq!(decode_id(&weird), Some(("Sent/2026".into(), "1.uuid.h".into())));
    }

    #[test]
    fn url_decode_handles_percent() {
        assert_eq!(urlencoding_decode("a%2Fb%3Ac"), "a/b:c");
        assert_eq!(urlencoding_decode("plain"), "plain");
    }

    #[test]
    fn parse_addrs() {
        assert_eq!(parse_addr_list(""), Vec::<String>::new());
        assert_eq!(
            parse_addr_list("a@x, b@y"),
            vec!["a@x".to_string(), "b@y".to_string()]
        );
    }

    #[test]
    fn flatten_simple() {
        let raw = b"From: a@x\r\nTo: b@y\r\nSubject: s\r\nContent-Type: text/plain\r\n\r\nhello";
        let p = mailparse::parse_mail(raw).unwrap();
        let parts = flatten_parts(&p);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].content_type, "text/plain");
        assert_eq!(parts[0].bytes, b"hello");
    }
}
