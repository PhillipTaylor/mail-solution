//! Table-driven coverage of the rules engine.

use std::collections::HashMap;

use mail_processor::rules::{Decision, EvalCtx, evaluate, schema::Rules};

fn yaml(s: &str) -> Rules {
    serde_yaml::from_str(s).unwrap()
}

fn ctx<'a>(
    from: &'a str,
    subject: &'a str,
    spam: bool,
    virus_clean: bool,
    importance: u8,
    body: &'a str,
    headers: &'a HashMap<String, String>,
    to: &'a [String],
) -> EvalCtx<'a> {
    EvalCtx { from, to, subject, headers, body_text: body, spam, virus_clean, importance }
}

#[test]
fn spam_routes_to_quarantine_and_stops() {
    let r = yaml(r#"
rules:
  - id: spam
    if: { spam: true }
    then: [ { move_to: ".Quarantine.Spam" }, stop ]
  - id: should-not-apply
    if: { from_matches: ".*" }
    then: [ { move_to: ".Other" } ]
"#);
    let to = vec!["a@x".to_string()];
    let h = HashMap::new();
    let d = evaluate(&r, &ctx("b@x", "s", true, true, 50, "", &h, &to));
    assert_eq!(d.folder, ".Quarantine.Spam");
    assert_eq!(d.applied, vec!["spam".to_string()]);
}

#[test]
fn virus_routes_to_quarantine() {
    let r = yaml(r#"
rules:
  - id: virus
    if: { virus_clean: false }
    then: [ { move_to: ".Quarantine.Virus" }, stop ]
"#);
    let to = vec!["a@x".to_string()];
    let h = HashMap::new();
    let d = evaluate(&r, &ctx("b@x", "s", false, false, 50, "", &h, &to));
    assert_eq!(d.folder, ".Quarantine.Virus");
}

#[test]
fn importance_lt_routes_to_archive_and_marks_read() {
    let r = yaml(r#"
rules:
  - id: low
    if: { importance_lt: 20 }
    then: [ { move_to: ".Archive" }, mark_read ]
"#);
    let to = vec!["a@x".to_string()];
    let h = HashMap::new();
    let d = evaluate(&r, &ctx("b@x", "s", false, true, 10, "", &h, &to));
    assert_eq!(d.folder, ".Archive");
    assert!(d.mark_read);
}

#[test]
fn from_matches_regex_routes() {
    let r = yaml(r#"
rules:
  - id: github
    if: { from_matches: ".*@github\\.com$" }
    then: [ { move_to: ".Work.GitHub" } ]
"#);
    let to = vec!["a@x".to_string()];
    let h = HashMap::new();
    let d = evaluate(&r, &ctx("noreply@github.com", "s", false, true, 50, "", &h, &to));
    assert_eq!(d.folder, ".Work.GitHub");
}

#[test]
fn no_match_keeps_inbox() {
    let r = yaml("rules: []");
    let to = vec!["a@x".to_string()];
    let h = HashMap::new();
    let d = evaluate(&r, &ctx("b@x", "s", false, true, 50, "", &h, &to));
    assert_eq!(d, Decision::default());
}

#[test]
fn delete_routes_to_trash() {
    let r = yaml(r#"
rules:
  - id: del
    if: { subject_matches: "(?i)^drop$" }
    then: [ delete ]
"#);
    let to = vec!["a@x".to_string()];
    let h = HashMap::new();
    let d = evaluate(&r, &ctx("b@x", "DROP", false, true, 50, "", &h, &to));
    assert_eq!(d.folder, ".Trash");
}

#[test]
fn header_match_uses_lowercased_lookup() {
    let r = yaml(r#"
rules:
  - id: mailer
    if: { header: { name: "X-Mailer", matches: "Outlook" } }
    then: [ { move_to: ".Outlook" } ]
"#);
    let to = vec!["a@x".to_string()];
    let mut h = HashMap::new();
    h.insert("x-mailer".to_string(), "Outlook 12".to_string());
    let d = evaluate(&r, &ctx("b@x", "s", false, true, 50, "", &h, &to));
    assert_eq!(d.folder, ".Outlook");
}

#[test]
fn body_contains_filters() {
    let r = yaml(r#"
rules:
  - id: cat
    if: { body_contains: "kitten" }
    then: [ { move_to: ".Cute" } ]
"#);
    let to = vec!["a@x".to_string()];
    let h = HashMap::new();
    let d_match = evaluate(&r, &ctx("b@x", "s", false, true, 50, "behold the kitten", &h, &to));
    let d_no = evaluate(&r, &ctx("b@x", "s", false, true, 50, "no animals here", &h, &to));
    assert_eq!(d_match.folder, ".Cute");
    assert_eq!(d_no.folder, "INBOX");
}
