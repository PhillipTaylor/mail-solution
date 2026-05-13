//! Library surface for `mail-reciever`. The binary in `src/main.rs` is a thin
//! wrapper around these modules; integration tests use the lib crate.

pub mod config;
pub mod logging;
pub mod maildir;
pub mod smtp;
pub mod storage;
