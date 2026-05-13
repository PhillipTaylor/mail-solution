//! Library surface for `mail-client`. The binary in `src/main.rs` wires
//! these modules together; tests reach in via the lib crate.

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod logging;
pub mod maildir;
pub mod meta;
pub mod static_files;
pub mod storage;
