//! Core types for the Palace temporal memory graph.

/// Errors returned by Palace operations.
pub mod error;
/// Ordered positions in a temporal memory graph.
pub mod position;

pub use error::PalaceError;
pub use position::Position;

#[cfg(test)]
mod layout;
