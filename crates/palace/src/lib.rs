//! Core types for the Palace temporal memory graph.

#![deny(missing_docs)]
#![doc = include_str!("../../../README.md")]

/// Earlier facts in a keyed slot, nearest first.
mod chain;
/// Shared timestamp helper.
mod clock;
/// Errors returned by Palace operations.
pub mod error;
/// Pure plan for ending a held fact.
mod invalidate;
/// Request and result types for memory operations.
mod model;
/// The store handle and its private backend.
mod palace;
/// Ordered positions in a temporal memory graph.
pub mod position;
/// Postgres storage.
#[cfg(feature = "postgres")]
mod postgres;
/// Pure replay of one observer-subject pair's log.
mod replay;
/// Pure plan for a keyed assert.
mod slot;
/// SQLite storage.
#[cfg(feature = "sqlite")]
mod sqlite;
/// Versioned export document conversion and validation.
mod transfer;

pub use error::PalaceError;
#[doc(hidden)]
pub use model::FactRow;
#[cfg(feature = "postgres")]
pub use model::PostgresMigration;
pub use model::{
    AssertRequest, AssertResult, Fact, HistoryEntry, HistoryRequest, HistoryResult, ImportResult,
    InvalidateRequest, InvalidateResult, Memory, Op, RecallAllRequest, RecallAllResult,
    RecallRequest, RecallResult, RevertRequest, RevertResult,
};
pub use palace::Palace;
pub use position::Position;

#[cfg(test)]
mod layout;
