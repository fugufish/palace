//! Request and result types for memory operations.

use crate::position::Position;

/// A request to record one memory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssertRequest {
    /// World the memory belongs to.
    pub world: String,
    /// Observer who holds the memory.
    pub observer: String,
    /// Subject the memory is about.
    pub subject: String,
    /// Slot name when the memory is keyed. `None` records an unkeyed memory.
    pub key: Option<String>,
    /// Position where the memory takes effect.
    pub at: Position,
    /// Opaque bytes stored and returned unchanged.
    pub payload: Vec<u8>,
}

/// The fact id and sequence number assigned to one assert.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AssertResult {
    /// Sequence number of the log entry that asserted this fact.
    pub fact_id: u64,
    /// Sequence number assigned to this assert.
    pub seq: u64,
}

/// A request to end one fact at a position.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvalidateRequest {
    /// World that holds the fact.
    pub world: String,
    /// Identifier of the fact to end.
    pub fact_id: u64,
    /// Position at which the fact stops being held.
    pub at: Position,
}

/// The sequence number assigned to one invalidate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidateResult {
    /// Sequence number assigned to this invalidate.
    pub seq: u64,
}

/// A request to undo one log entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RevertRequest {
    /// World that holds the entry.
    pub world: String,
    /// Sequence number of the entry to undo.
    pub seq: u64,
}

/// The sequence number assigned to one revert.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RevertResult {
    /// Sequence number assigned to this revert.
    pub seq: u64,
}

/// A request for the memories one observer holds about one subject.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecallRequest {
    /// World to read.
    pub world: String,
    /// Observer whose memories are read.
    pub observer: String,
    /// Subject the memories are about.
    pub subject: String,
    /// Position at which held memories are selected.
    pub at: Position,
    /// When `true`, each memory includes its earlier facts.
    pub with_previous: bool,
    /// Log sequence to read.
    ///
    /// `None` reads current state. `Some(0)` returns no memories with result
    /// `as_of_seq` 0. `Some(n)` with `n` past the log head returns
    /// `seq_out_of_range`. `Some(head)` reads the facts cache exactly like
    /// `None`. `Some(n)` with `n` below the head replays the log up to `n`,
    /// honouring only reverts recorded by `n`, so a recorded `as_of_seq`
    /// reproduces the earlier answer.
    pub as_of_seq: Option<u64>,
}

/// Memories held for one subject at one position.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecallResult {
    /// World that was read.
    pub world: String,
    /// Observer whose memories were read.
    pub observer: String,
    /// Subject the memories are about.
    pub subject: String,
    /// Timeline the result was read from.
    pub timeline: String,
    /// Position the caller asked about.
    pub at: Position,
    /// Log head the result was read at. `0` when the world has no entries.
    pub as_of_seq: u64,
    /// Memories held at [`Self::at`], ordered by valid-from and then id.
    pub memories: Vec<Memory>,
}

/// A request for every subject one observer holds in a world.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecallAllRequest {
    /// World to read.
    pub world: String,
    /// Observer whose memories are read.
    pub observer: String,
    /// Position at which held memories are selected.
    pub at: Position,
    /// Log sequence to read.
    ///
    /// `None` reads current state. `Some(0)` returns no memories with result
    /// `as_of_seq` 0. `Some(n)` with `n` past the log head returns
    /// `seq_out_of_range`. `Some(head)` reads the facts cache exactly like
    /// `None`. `Some(n)` with `n` below the head replays the log up to `n`,
    /// honouring only reverts recorded by `n`, so a recorded `as_of_seq`
    /// reproduces the earlier answer.
    pub as_of_seq: Option<u64>,
}

/// Memories held for every subject an observer knows at one position.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecallAllResult {
    /// World that was read.
    pub world: String,
    /// Observer whose memories were read.
    pub observer: String,
    /// Timeline the result was read from.
    pub timeline: String,
    /// Position the caller asked about.
    pub at: Position,
    /// Log head the result was read at. `0` when the world has no entries.
    pub as_of_seq: u64,
    /// Held memories, ordered by subject, valid-from, and then id.
    pub memories: Vec<Memory>,
}

/// A request for the log of one observer-subject pair.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryRequest {
    /// World to read.
    pub world: String,
    /// Observer whose log is read.
    pub observer: String,
    /// Subject the log is about.
    pub subject: String,
}

/// Log entries for one observer-subject pair.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryResult {
    /// World that was read.
    pub world: String,
    /// Observer whose log was read.
    pub observer: String,
    /// Subject the log is about.
    pub subject: String,
    /// Log head the result was read at. `0` when the world has no entries.
    pub as_of_seq: u64,
    /// Log entries in sequence order.
    pub entries: Vec<HistoryEntry>,
}

/// One fact value, with no nested chain.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fact {
    /// Fact id, which is the sequence number of the asserting log entry.
    pub id: u64,
    /// Slot name when the fact is keyed. `None` for an unkeyed fact.
    pub key: Option<String>,
    /// Opaque bytes supplied to the asserting call.
    pub payload: Vec<u8>,
    /// First position at which the fact is held.
    pub valid_from: Position,
    /// First position at which the fact is no longer held. `None` means it is still held.
    pub valid_to: Option<Position>,
}

/// One held memory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Memory {
    /// Fact id, which is the sequence number of the asserting log entry.
    pub id: u64,
    /// Subject this memory is about.
    pub subject: String,
    /// Slot name when the memory is keyed. `None` for an unkeyed memory.
    pub key: Option<String>,
    /// Timeline this memory belongs to.
    pub timeline: String,
    /// Opaque bytes supplied to the asserting call.
    pub payload: Vec<u8>,
    /// First position at which the memory is held.
    pub valid_from: Position,
    /// First position at which the memory is no longer held. `None` means it is still held.
    pub valid_to: Option<Position>,
    /// Id of the nearest earlier fact in the same slot, if any.
    pub previous: Option<u64>,
    /// Earlier facts in the same slot, nearest first. `None` when the caller did not ask.
    pub earlier: Option<Vec<Fact>>,
}

/// A recorded log operation.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Op {
    /// Records a fact.
    Assert,
    /// Ends a fact at a position.
    Invalidate,
    /// Undoes an earlier log entry.
    Revert,
}

/// One log entry returned by history.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryEntry {
    /// Sequence number of this entry within its world.
    pub seq: u64,
    /// Operation this entry records.
    pub op: Op,
    /// Sequence of the entry this operation refers to, when it has a target.
    pub target_seq: Option<u64>,
    /// Timeline this entry belongs to.
    pub timeline: String,
    /// Observer who recorded the entry.
    pub observer: String,
    /// Subject the entry is about.
    pub subject: String,
    /// Slot name when the entry is keyed. `None` for an unkeyed entry.
    pub key: Option<String>,
    /// Position the entry takes effect.
    pub at: Position,
    /// Opaque bytes recorded with the entry.
    pub payload: Vec<u8>,
    /// Wall-clock time the entry was recorded, as Unix epoch milliseconds.
    pub recorded_at: u64,
}

/// The outcome of a successful import.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImportResult {
    /// Log head after import, or zero for an empty document.
    pub head_seq: u64,
}

/// One ordered Postgres migration batch.
#[cfg(feature = "postgres")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PostgresMigration {
    /// Schema version this batch leaves the database at.
    pub version: i64,
    /// SQL statements this batch runs, in order.
    pub statements: &'static str,
}

/// One `facts` row, including a row that is not held at a query position.
///
/// Not part of the stable API. The conformance suite compares these rows with
/// an independent prediction of the cache.
#[doc(hidden)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactRow {
    /// Fact id, which is the sequence number of the asserting log entry.
    pub fact_id: u64,
    /// Observer who holds the fact.
    pub observer: String,
    /// Subject the fact is about.
    pub subject: String,
    /// Slot name when the fact is keyed. `None` for an unkeyed fact.
    pub key: Option<String>,
    /// Timeline this fact belongs to.
    pub timeline: String,
    /// Opaque bytes stored for the fact.
    pub payload: Vec<u8>,
    /// First position at which the fact is held.
    pub valid_from: Position,
    /// First position at which the fact is no longer held. `None` means it is still held.
    pub valid_to: Option<Position>,
}
