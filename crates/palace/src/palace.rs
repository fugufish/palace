use crate::error::PalaceError;
use crate::model::{
    AssertRequest, AssertResult, HistoryRequest, HistoryResult, InvalidateRequest,
    InvalidateResult, RecallAllRequest, RecallAllResult, RecallRequest, RecallResult,
};

pub(crate) trait Backend: Send + Sync {
    fn assert(&self, request: &AssertRequest) -> Result<AssertResult, PalaceError>;
    fn invalidate(&self, request: &InvalidateRequest) -> Result<InvalidateResult, PalaceError>;
    fn recall(&self, request: &RecallRequest) -> Result<RecallResult, PalaceError>;
    fn recall_all(&self, request: &RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    fn history(&self, request: &HistoryRequest) -> Result<HistoryResult, PalaceError>;
    fn worlds_rows(&self, world: &str) -> Result<i64, PalaceError>;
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

    /// Records one memory and returns its fact id and sequence number.
    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError> {
        self.backend.assert(&request)
    }

    /// Ends one fact at the requested position and returns the new sequence number.
    pub fn invalidate(&self, request: InvalidateRequest) -> Result<InvalidateResult, PalaceError> {
        self.backend.invalidate(&request)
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

    /// Not part of the stable API; used by the conformance suite.
    #[doc(hidden)]
    pub fn probe_worlds_rows(&self, world: &str) -> Result<i64, PalaceError> {
        self.backend.worlds_rows(world)
    }
}
