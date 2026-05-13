//! Ollama classification client.
//!
//! Posts to `<url>/api/generate` with `format: "json"` and parses a defensive
//! JSON envelope with the four fields described in the plan.

use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::meta::SpamInfo;

const SYSTEM: &str = "You are an email triage assistant. You will be given the From, To, Subject, \
and the plain-text body of an email. Respond with ONE JSON object and nothing else.\n\n\
Schema (all keys required, exact types):\n\
{\n  \"is_spam\": boolean,\n  \"confidence\": number,\n  \"summary\": string,\n  \"importance\": integer\n}\n\n\
Rules:\n- Output JSON only. No prose, no code fences, no comments.\n\
- Never invent facts not in the email. If the body is empty, summary = \"\".\n\
- importance for newsletters/marketing < 20; routine notifications 20-50; personal/work 50-80; urgent/security 80-100.";

#[derive(Debug, Clone)]
pub struct OllamaConfig {
    pub url: String,
    pub model: String,
    pub timeout: Duration,
    pub max_body_chars: usize,
}

#[derive(Debug, Clone)]
pub struct Verdict {
    pub spam: SpamInfo,
    pub summary: String,
    pub importance: u8,
}

#[async_trait]
pub trait Classifier: Send + Sync + 'static {
    async fn classify(
        &self,
        from: &str,
        to_joined: &str,
        subject: &str,
        body_text: &str,
    ) -> Verdict;
}

/// Returns a benign verdict; useful for tests and when ollama is disabled.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullClassifier;

#[async_trait]
impl Classifier for NullClassifier {
    async fn classify(&self, _f: &str, _t: &str, _s: &str, _b: &str) -> Verdict {
        Verdict {
            spam: SpamInfo {
                scanner: "noop".into(),
                is_spam: false,
                confidence: 0.0,
                model: "noop".into(),
            },
            summary: String::new(),
            importance: 50,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OllamaClassifier {
    pub cfg: OllamaConfig,
    pub http: reqwest::Client,
}

impl OllamaClassifier {
    pub fn new(cfg: OllamaConfig) -> Result<Self> {
        let http = reqwest::Client::builder().timeout(cfg.timeout).build()?;
        Ok(Self { cfg, http })
    }
}

#[derive(Serialize)]
struct GenerateReq<'a> {
    model: &'a str,
    prompt: String,
    system: &'a str,
    format: &'a str,
    stream: bool,
}

#[derive(Deserialize)]
struct GenerateResp {
    response: String,
}

#[derive(Deserialize)]
struct ModelOut {
    is_spam: Option<bool>,
    confidence: Option<f32>,
    summary: Option<String>,
    importance: Option<i32>,
}

#[async_trait]
impl Classifier for OllamaClassifier {
    async fn classify(&self, from: &str, to: &str, subject: &str, body: &str) -> Verdict {
        let body_trim = if body.len() > self.cfg.max_body_chars {
            &body[..self.cfg.max_body_chars]
        } else {
            body
        };
        let prompt = format!("From: {from}\nTo: {to}\nSubject: {subject}\n\nBody:\n{body_trim}");
        let req = GenerateReq {
            model: &self.cfg.model,
            prompt,
            system: SYSTEM,
            format: "json",
            stream: false,
        };
        let url = format!("{}/api/generate", self.cfg.url.trim_end_matches('/'));
        match self.http.post(&url).json(&req).send().await {
            Ok(resp) => match resp.error_for_status() {
                Ok(ok) => match ok.json::<GenerateResp>().await {
                    Ok(g) => parse_model(&g.response, &self.cfg.model),
                    Err(e) => fallback(format!("decode: {e}"), &self.cfg.model),
                },
                Err(e) => fallback(format!("http: {e}"), &self.cfg.model),
            },
            Err(e) => fallback(format!("send: {e}"), &self.cfg.model),
        }
    }
}

fn fallback(reason: String, model: &str) -> Verdict {
    tracing::warn!(reason = %reason, "ollama classify failed; using fallback");
    Verdict {
        spam: SpamInfo { scanner: "ollama".into(), is_spam: false, confidence: 0.0, model: model.into() },
        summary: String::new(),
        importance: 50,
    }
}

pub fn parse_model(text: &str, model: &str) -> Verdict {
    let parsed: Option<ModelOut> = serde_json::from_str(text).ok().or_else(|| {
        // try to recover by extracting first { ... } block
        let start = text.find('{')?;
        let end = text.rfind('}')?;
        if end <= start { return None; }
        serde_json::from_str(&text[start..=end]).ok()
    });
    let m = parsed.unwrap_or(ModelOut { is_spam: None, confidence: None, summary: None, importance: None });
    let confidence = m.confidence.unwrap_or(0.0).clamp(0.0, 1.0);
    let importance = m.importance.unwrap_or(50).clamp(0, 100) as u8;
    Verdict {
        spam: SpamInfo {
            scanner: "ollama".into(),
            is_spam: m.is_spam.unwrap_or(false),
            confidence,
            model: model.into(),
        },
        summary: m.summary.unwrap_or_default(),
        importance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_clean_json() {
        let v = parse_model(r#"{"is_spam":true,"confidence":0.9,"summary":"hi","importance":85}"#, "m");
        assert!(v.spam.is_spam);
        assert_eq!(v.summary, "hi");
        assert_eq!(v.importance, 85);
        assert!((v.spam.confidence - 0.9).abs() < 1e-6);
    }

    #[test]
    fn parse_clamps_out_of_range_values() {
        let v = parse_model(r#"{"is_spam":false,"confidence":2.5,"summary":"","importance":250}"#, "m");
        assert_eq!(v.importance, 100);
        assert_eq!(v.spam.confidence, 1.0);
    }

    #[test]
    fn parse_with_surrounding_prose_recovers() {
        let v = parse_model(
            "Sure! {\"is_spam\":false,\"confidence\":0.1,\"summary\":\"x\",\"importance\":40} done",
            "m",
        );
        assert_eq!(v.summary, "x");
        assert_eq!(v.importance, 40);
    }

    #[test]
    fn parse_garbage_uses_defaults() {
        let v = parse_model("not json at all", "m");
        assert!(!v.spam.is_spam);
        assert_eq!(v.importance, 50);
        assert!(v.summary.is_empty());
    }
}
