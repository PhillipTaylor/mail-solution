//! Serde types for `.rules.yml`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Rules {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

fn default_version() -> u32 { 1 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    #[serde(default, rename = "if")]
    pub if_: MatchSpec,
    #[serde(default)]
    pub then: Vec<Action>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MatchSpec {
    #[serde(default)]
    pub from_matches: Option<String>,
    #[serde(default)]
    pub to_matches: Option<String>,
    #[serde(default)]
    pub subject_matches: Option<String>,
    #[serde(default)]
    pub header: Option<HeaderMatch>,
    #[serde(default)]
    pub body_contains: Option<String>,
    #[serde(default)]
    pub spam: Option<bool>,
    #[serde(default)]
    pub virus_clean: Option<bool>,
    #[serde(default)]
    pub importance_lt: Option<u8>,
    #[serde(default)]
    pub importance_gt: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeaderMatch {
    pub name: String,
    pub matches: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Action {
    Word(ActionWord),
    Move { move_to: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionWord {
    MarkRead,
    Delete,
    Stop,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_example() {
        let yaml = r#"
version: 1
rules:
  - id: virus-to-quarantine
    if: { virus_clean: false }
    then: [ { move_to: ".Quarantine.Virus" }, stop ]
  - id: spam-to-quarantine
    if: { spam: true }
    then: [ { move_to: ".Quarantine.Spam" }, stop ]
  - id: github-to-work
    if: { from_matches: ".*@github\\.com$" }
    then: [ { move_to: ".Work.GitHub" } ]
  - id: low-importance-archive
    if: { importance_lt: 20 }
    then: [ { move_to: ".Archive" }, mark_read ]
"#;
        let r: Rules = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(r.version, 1);
        assert_eq!(r.rules.len(), 4);
        assert_eq!(r.rules[0].id, "virus-to-quarantine");
        match &r.rules[0].then[0] {
            Action::Move { move_to } => assert_eq!(move_to, ".Quarantine.Virus"),
            _ => panic!("expected move"),
        }
        assert!(matches!(r.rules[0].then[1], Action::Word(ActionWord::Stop)));
    }
}
