//! Per-mailbox YAML rules engine.

pub mod schema;

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::Result;
use regex::Regex;

use crate::storage::Storage;
pub use schema::{Action, ActionWord, HeaderMatch, MatchSpec, Rule, Rules};

/// Inputs to evaluating a single message against a `Rules` set.
#[derive(Debug, Clone)]
pub struct EvalCtx<'a> {
    pub from: &'a str,
    pub to: &'a [String],
    pub subject: &'a str,
    pub headers: &'a HashMap<String, String>,
    pub body_text: &'a str,
    pub spam: bool,
    pub virus_clean: bool,
    pub importance: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub folder: String,
    pub mark_read: bool,
    pub applied: Vec<String>,
}

impl Default for Decision {
    fn default() -> Self {
        Self { folder: "INBOX".into(), mark_read: false, applied: Vec::new() }
    }
}

/// Evaluates `rules` against `ctx` per the documented semantics.
pub fn evaluate(rules: &Rules, ctx: &EvalCtx<'_>) -> Decision {
    let mut decision = Decision::default();
    let cache = RegexCache::default();
    for rule in &rules.rules {
        if !matches(&rule.if_, ctx, &cache) {
            continue;
        }
        decision.applied.push(rule.id.clone());
        let mut stop = false;
        for action in &rule.then {
            match action {
                Action::Move { move_to } => decision.folder = move_to.clone(),
                Action::Word(ActionWord::MarkRead) => decision.mark_read = true,
                Action::Word(ActionWord::Delete) => decision.folder = ".Trash".into(),
                Action::Word(ActionWord::Stop) => stop = true,
            }
        }
        if stop {
            break;
        }
    }
    decision
}

/// Loads `<mailbox>/.rules.yml` from storage. Returns an empty rule set on
/// missing file (so the built-in defaults below can route the message).
pub async fn load(storage: &dyn Storage, mailbox: &str) -> Result<Rules> {
    let path = format!("{mailbox}/.rules.yml");
    if !storage.exists(&path).await.unwrap_or(false) {
        return Ok(default_rules());
    }
    let bytes = storage.get(&path).await?;
    let r: Rules = serde_yaml::from_slice(&bytes)?;
    Ok(r)
}

/// Built-in defaults applied when `.rules.yml` is missing.
pub fn default_rules() -> Rules {
    Rules {
        version: 1,
        rules: vec![
            Rule {
                id: "default-virus".into(),
                if_: MatchSpec { virus_clean: Some(false), ..Default::default() },
                then: vec![
                    Action::Move { move_to: ".Quarantine.Virus".into() },
                    Action::Word(ActionWord::Stop),
                ],
            },
            Rule {
                id: "default-spam".into(),
                if_: MatchSpec { spam: Some(true), ..Default::default() },
                then: vec![
                    Action::Move { move_to: ".Quarantine.Spam".into() },
                    Action::Word(ActionWord::Stop),
                ],
            },
        ],
    }
}

#[derive(Default)]
struct RegexCache {
    inner: Mutex<HashMap<String, Regex>>,
}

impl RegexCache {
    fn matches(&self, pat: &str, hay: &str) -> bool {
        let mut g = self.inner.lock().expect("regex cache poisoned");
        let re = g.entry(pat.to_string()).or_insert_with(|| {
            Regex::new(pat).unwrap_or_else(|_| Regex::new("$.^").unwrap())
        });
        re.is_match(hay)
    }
}

fn matches(spec: &MatchSpec, ctx: &EvalCtx<'_>, cache: &RegexCache) -> bool {
    if let Some(p) = &spec.from_matches {
        if !cache.matches(p, ctx.from) { return false; }
    }
    if let Some(p) = &spec.to_matches {
        if !ctx.to.iter().any(|t| cache.matches(p, t)) { return false; }
    }
    if let Some(p) = &spec.subject_matches {
        if !cache.matches(p, ctx.subject) { return false; }
    }
    if let Some(h) = &spec.header {
        let v = ctx.headers.get(&h.name.to_ascii_lowercase()).map(|s| s.as_str()).unwrap_or("");
        if !cache.matches(&h.matches, v) { return false; }
    }
    if let Some(s) = &spec.body_contains {
        if !ctx.body_text.contains(s) { return false; }
    }
    if let Some(b) = spec.spam {
        if ctx.spam != b { return false; }
    }
    if let Some(b) = spec.virus_clean {
        if ctx.virus_clean != b { return false; }
    }
    if let Some(n) = spec.importance_lt {
        if !(ctx.importance < n) { return false; }
    }
    if let Some(n) = spec.importance_gt {
        if !(ctx.importance > n) { return false; }
    }
    true
}
