//! Backend-neutral conformance suite.
//!
//! Shared cases live in [`cases`] and see only the public Palace API plus [`cases::Harness`].
//! Integration-test crate roots load submodules from `tests/`, so these paths point at the
//! `conformance/` directory the suite lives in.

#[path = "conformance/canonical.rs"]
mod canonical;
#[path = "conformance/cases.rs"]
mod cases;
#[path = "conformance/model_check.rs"]
mod model_check;
#[path = "conformance/postgres.rs"]
mod postgres;
#[path = "conformance/sqlite.rs"]
mod sqlite;
#[path = "conformance/suite.rs"]
mod suite;
