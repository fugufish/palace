use crate::error::PalaceError;
use crate::model::{
    AssertRequest, AssertResult, FactRow, HistoryEntry, HistoryRequest, HistoryResult,
    ImportResult, InvalidateRequest, InvalidateResult, RecallAllRequest, RecallAllResult,
    RecallRequest, RecallResult, RevertRequest, RevertResult,
};

pub(crate) trait Backend: Send + Sync {
    fn assert(&self, request: &AssertRequest) -> Result<AssertResult, PalaceError>;
    fn invalidate(&self, request: &InvalidateRequest) -> Result<InvalidateResult, PalaceError>;
    fn revert(&self, request: &RevertRequest) -> Result<RevertResult, PalaceError>;
    fn recall(&self, request: &RecallRequest) -> Result<RecallResult, PalaceError>;
    fn recall_all(&self, request: &RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    fn history(&self, request: &HistoryRequest) -> Result<HistoryResult, PalaceError>;
    fn read_log(&self, world: &str) -> Result<Vec<HistoryEntry>, PalaceError>;
    fn import_log(
        &self,
        world: &str,
        entries: &[HistoryEntry],
        facts: &[FactRow],
    ) -> Result<(), PalaceError>;
    fn worlds_rows(&self, world: &str) -> Result<i64, PalaceError>;
    fn fact_rows(&self, world: &str) -> Result<Vec<FactRow>, PalaceError>;
    fn overwrite_fact_payload(
        &self,
        world: &str,
        fact_id: u64,
        payload: &[u8],
    ) -> Result<(), PalaceError>;
}

/// A handle to one opened Palace store.
pub struct Palace {
    backend: Box<dyn Backend>,
}

impl Palace {
    #[allow(dead_code)]
    pub(crate) fn from_backend(backend: Box<dyn Backend>) -> Self {
        Palace { backend }
    }

    /// Opens a SQLite store at `path`, creating the file and schema when needed.
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError> {
        crate::sqlite::open(path.as_ref())
    }

    /// Opens a Postgres store at `url`, creating the schema when needed.
    #[cfg(feature = "postgres")]
    pub fn open_postgres(url: &str) -> Result<Palace, PalaceError> {
        crate::postgres::open(url)
    }

    /// Returns the ordered Postgres migration batches.
    ///
    /// Each batch is forward-only and includes the `schema_version` write. Open takes
    /// advisory lock `8097872770524053505` before applying them; a host running these
    /// batches itself should take that same lock in its own transaction.
    #[cfg(feature = "postgres")]
    pub fn postgres_migrations() -> &'static [crate::model::PostgresMigration] {
        crate::postgres::schema::migrations()
    }

    /// Records one memory and returns its fact id and sequence number.
    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError> {
        self.backend.assert(&request)
    }

    /// Ends one fact at the requested position and returns the new sequence number.
    pub fn invalidate(&self, request: InvalidateRequest) -> Result<InvalidateResult, PalaceError> {
        self.backend.invalidate(&request)
    }

    /// Undoes one log entry and returns the new sequence number.
    ///
    /// # Errors
    ///
    /// - `revert_target_missing` when `world` has no log entry at `seq`.
    /// - `revert_target_inactive` when that entry is already undone.
    /// - `revert_conflict` when the revert conflicts with later entries.
    ///   Nothing is appended.
    /// - `empty_argument` when `world` is empty.
    /// - `store_unavailable` when the store cannot complete the revert.
    pub fn revert(&self, request: RevertRequest) -> Result<RevertResult, PalaceError> {
        self.backend.revert(&request)
    }

    /// Returns memories for one subject held at the requested position.
    pub fn recall(&self, request: RecallRequest) -> Result<RecallResult, PalaceError> {
        self.backend.recall(&request)
    }

    /// Returns every memory an observer holds at the requested position.
    pub fn recall_all(&self, request: RecallAllRequest) -> Result<RecallAllResult, PalaceError> {
        self.backend.recall_all(&request)
    }

    /// Returns the log entries for one observer-subject pair in sequence order.
    pub fn history(&self, request: HistoryRequest) -> Result<HistoryResult, PalaceError> {
        self.backend.history(&request)
    }

    /// Exports one world's complete log as a version-1 JSON document.
    pub fn export(&self, world: &str) -> Result<Vec<u8>, PalaceError> {
        require_non_empty("world", world)?;
        let entries = self.backend.read_log(world)?;
        Ok(crate::transfer::encode(&entries))
    }

    /// Imports a version-1 JSON log into an empty world.
    pub fn import(&self, world: &str, document: &[u8]) -> Result<ImportResult, PalaceError> {
        require_non_empty("world", world)?;
        let (entries, facts) = crate::transfer::decode_and_validate(document)?;
        self.backend.import_log(world, &entries, &facts)?;
        let head_seq = entries.iter().map(|entry| entry.seq).max().unwrap_or(0);
        Ok(ImportResult { head_seq })
    }

    /// Not part of the stable API; used by the conformance suite.
    #[doc(hidden)]
    pub fn probe_worlds_rows(&self, world: &str) -> Result<i64, PalaceError> {
        self.backend.worlds_rows(world)
    }

    /// Not part of the stable API; used by the conformance suite.
    #[doc(hidden)]
    pub fn probe_fact_rows(&self, world: &str) -> Result<Vec<FactRow>, PalaceError> {
        self.backend.fact_rows(world)
    }

    /// Not part of the stable API; used by the conformance suite.
    #[doc(hidden)]
    pub fn probe_overwrite_fact_payload(
        &self,
        world: &str,
        fact_id: u64,
        payload: &[u8],
    ) -> Result<(), PalaceError> {
        self.backend.overwrite_fact_payload(world, fact_id, payload)
    }
}

/// Returns `EmptyArgument` when `value` is empty; `name` is unused but documents the field.
pub(crate) fn require_non_empty(_name: &str, value: &str) -> Result<(), PalaceError> {
    if value.is_empty() {
        Err(PalaceError::EmptyArgument)
    } else {
        Ok(())
    }
}
