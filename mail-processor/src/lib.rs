//! Library surface for `mail-processor`. The binary in `src/main.rs` wires
//! these modules together; tests use the lib crate directly.

pub mod config;
pub mod logging;
pub mod maildir;
pub mod meta;
pub mod ollama;
pub mod pipeline;
pub mod rules;
pub mod storage;
pub mod virus;
pub mod watcher;
