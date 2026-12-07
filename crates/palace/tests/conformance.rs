//! Backend-neutral conformance suite.
//!
//! Shared cases live in [`cases`] and see only the public Palace API plus [`cases::Harness`].
//! Integration-test crate roots load submodules from `tests/`, so these paths point at the
//! `conformance/` directory the suite lives in.

#[path = "conformance/cases.rs"]
mod cases;
#[path = "conformance/sqlite.rs"]
mod sqlite;
