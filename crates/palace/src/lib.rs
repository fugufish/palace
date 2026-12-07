//! Core types for the Palace temporal memory graph.

#![deny(missing_docs)]
#![doc = include_str!("../../../README.md")]

/// Errors returned by Palace operations.
pub mod error;
/// Request and result types for memory operations.
mod model;
/// The store handle and its private backend.
mod palace;
/// Ordered positions in a temporal memory graph.
pub mod position;
/// Pure plan for a keyed assert.
mod slot;
/// SQLite storage.
#[cfg(feature = "sqlite")]
mod sqlite;

pub use error::PalaceError;
pub use model::{
    AssertRequest, AssertResult, HistoryEntry, HistoryRequest, HistoryResult, Memory, Op,
    RecallAllRequest, RecallAllResult, RecallRequest, RecallResult,
};
pub use palace::Palace;
pub use position::Position;

#[cfg(test)]
mod layout;
