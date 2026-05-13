//! Per-message processing pipeline. Strict ordering per the plan §2.5:
//! read source → scan → classify → load rules → decide folder →
//! ensure folder dirs → write meta → copy message → verify → delete source.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use bytes::Bytes;
use chrono::Utc;
use tracing::{info, warn};

use crate::maildir::{self, Flags};
use crate::meta::{self, MetaFile};
use crate::ollama::Classifier;
use crate::rules::{self, Decision, EvalCtx};
use crate::storage::Storage;
use crate::virus::VirusScanner;
use crate::watcher::NewMessage;

pub struct Ctx {
    pub storage: Arc<dyn Storage>,
    pub scanner: Arc<dyn VirusScanner>,
    pub classifier: Arc<dyn Classifier>,
}

pub async fn process_one(ctx: &Ctx, msg: NewMessage) -> Result<()> {
    let received_at = Utc::now().to_rfc3339();
    info!(path = %msg.full_path, "processing");

    // 1. Read source bytes.
    let raw = ctx.storage.get(&msg.full_path).await
        .with_context(|| format!("read source {}", msg.full_path))?;

    // 2. Parse headers/body for ollama and rules.
    let parsed = mailparse::parse_mail(&raw).context("parse mail")?;
    let headers_lower = collect_headers(&parsed);
    let from = first_header(&parsed, "from").unwrap_or_default();
    let to_list = parse_addr_list(&first_header(&parsed, "to").unwrap_or_default());
    let subject = first_header(&parsed, "subject").unwrap_or_default();
    let body_text = body_text(&parsed);

    // 3. Virus scan.
    let virus = ctx.scanner.scan(&raw).await;

    // 4. Classify with ollama (skipped on virus to save resources).
    let verdict = if virus.clean {
        ctx.classifier
            .classify(&from, &to_list.join(", "), &subject, &body_text)
            .await
    } else {
        crate::ollama::Verdict {
            spam: meta::SpamInfo {
                scanner: "ollama".into(),
                is_spam: false,
                confidence: 0.0,
                model: "skipped".into(),
            },
            summary: String::new(),
            importance: 50,
        }
    };

    // 5. Evaluate rules.
    let rules_set = rules::load(ctx.storage.as_ref(), &msg.mailbox).await
        .unwrap_or_else(|_| rules::default_rules());
    let eval = EvalCtx {
        from: &from,
        to: &to_list,
        subject: &subject,
        headers: &headers_lower,
        body_text: &body_text,
        spam: verdict.spam.is_spam,
        virus_clean: virus.clean,
        importance: verdict.importance,
    };
    let decision: Decision = rules::evaluate(&rules_set, &eval);

    let flags = Flags { seen: decision.mark_read };
    let meta_file = MetaFile {
        schema_version: 1,
        received_at,
        processed_at: Utc::now().to_rfc3339(),
        from: from.clone(),
        to: to_list.clone(),
        subject: subject.clone(),
        size_bytes: raw.len() as u64,
        virus,
        spam: verdict.spam,
        summary: verdict.summary,
        importance: verdict.importance,
        applied_rules: decision.applied,
        final_folder: decision.folder.clone(),
    };

    // 6. Write meta sidecar; ensures the cur/ dir is created.
    let meta_dest = maildir::dest_meta_path(&msg.mailbox, &decision.folder, &msg.basename);
    meta::write(ctx.storage.as_ref(), &meta_dest, &meta_file).await
        .with_context(|| format!("write meta {meta_dest}"))?;

    // 7. Copy message to destination.
    let msg_dest = maildir::copy_to_cur(
        ctx.storage.as_ref(),
        &msg.full_path,
        &msg.mailbox,
        &decision.folder,
        &msg.basename,
        flags,
    )
    .await?;

    // 8. Verify both destination files exist before unlinking the source.
    let ok_msg = ctx.storage.exists(&msg_dest).await.unwrap_or(false);
    let ok_meta = ctx.storage.exists(&meta_dest).await.unwrap_or(false);
    if !(ok_msg && ok_meta) {
        warn!(?msg_dest, ?meta_dest, "destination not durable; leaving source for retry");
        return Ok(());
    }

    // 9. Remove source.
    if let Err(e) = ctx.storage.delete(&msg.full_path).await {
        warn!(error = %e, path = %msg.full_path, "failed to delete source after delivery");
    }

    info!(
        path = %msg.full_path,
        final_folder = %decision.folder,
        importance = meta_file.importance,
        spam = meta_file.spam.is_spam,
        virus_clean = meta_file.virus.clean,
        "processed"
    );
    let _ = raw;
    let _ = Bytes::new(); // keep `bytes` use intentional
    Ok(())
}

fn first_header(parsed: &mailparse::ParsedMail<'_>, name: &str) -> Option<String> {
    use mailparse::MailHeaderMap;
    parsed.headers.get_first_value(name)
}

fn collect_headers(parsed: &mailparse::ParsedMail<'_>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for h in &parsed.headers {
        out.insert(h.get_key().to_ascii_lowercase(), h.get_value());
    }
    out
}

fn body_text(parsed: &mailparse::ParsedMail<'_>) -> String {
    if parsed.subparts.is_empty() {
        return parsed.get_body().unwrap_or_default();
    }
    for p in &parsed.subparts {
        let ct = p.ctype.mimetype.to_ascii_lowercase();
        if ct == "text/plain" {
            return p.get_body().unwrap_or_default();
        }
    }
    parsed.get_body().unwrap_or_default()
}

fn parse_addr_list(s: &str) -> Vec<String> {
    mailparse::addrparse(s)
        .map(|list| list.iter().filter_map(|i| match i {
            mailparse::MailAddr::Single(s) => Some(s.addr.clone()),
            mailparse::MailAddr::Group(g) => Some(g.group_name.clone()),
        }).collect())
        .unwrap_or_default()
}
