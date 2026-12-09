use std::fmt;

/// An error from a Palace operation.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PalaceError {
    /// The stored schema is newer than this library.
    SchemaTooNew,
    /// A required argument was empty.
    EmptyArgument,
    /// The position encoding was invalid.
    InvalidPosition,
    /// A keyed fact already starts here.
    DuplicateStart,
    /// The requested fact was not found.
    FactNotFound,
    /// The invalidation position is outside the fact's range.
    InvalidateOutOfRange,
    /// The requested revert target is missing.
    RevertTargetMissing,
    /// The requested revert target is inactive.
    RevertTargetInactive,
    /// The requested sequence is past the log head.
    SeqOutOfRange,
    /// The revert conflicts with later entries.
    RevertConflict,
    /// The import document is invalid.
    ImportInvalid,
    /// The import destination is not empty.
    ImportNotEmpty,
    /// The store is unavailable.
    StoreUnavailable,
}

impl PalaceError {
    /// Returns the stable error code.
    pub fn code(&self) -> &'static str {
        match self {
            PalaceError::SchemaTooNew => "schema_too_new",
            PalaceError::EmptyArgument => "empty_argument",
            PalaceError::InvalidPosition => "invalid_position",
            PalaceError::DuplicateStart => "duplicate_start",
            PalaceError::FactNotFound => "fact_not_found",
            PalaceError::InvalidateOutOfRange => "invalidate_out_of_range",
            PalaceError::RevertTargetMissing => "revert_target_missing",
            PalaceError::RevertTargetInactive => "revert_target_inactive",
            PalaceError::SeqOutOfRange => "seq_out_of_range",
            PalaceError::RevertConflict => "revert_conflict",
            PalaceError::ImportInvalid => "import_invalid",
            PalaceError::ImportNotEmpty => "import_not_empty",
            PalaceError::StoreUnavailable => "store_unavailable",
        }
    }
}

impl fmt::Display for PalaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            PalaceError::SchemaTooNew => "schema is newer than this library",
            PalaceError::EmptyArgument => "argument is empty",
            PalaceError::InvalidPosition => "position encoding is invalid",
            PalaceError::DuplicateStart => "keyed fact already starts at this position",
            PalaceError::FactNotFound => "fact was not found",
            PalaceError::InvalidateOutOfRange => "invalidate position is outside the held range",
            PalaceError::RevertTargetMissing => "revert target is missing",
            PalaceError::RevertTargetInactive => "revert target is inactive",
            PalaceError::SeqOutOfRange => "sequence is past the log head",
            PalaceError::RevertConflict => "revert conflicts with later entries",
            PalaceError::ImportInvalid => "import document is invalid",
            PalaceError::ImportNotEmpty => "import destination is not empty",
            PalaceError::StoreUnavailable => "store is unavailable",
        };
        f.write_str(message)
    }
}

impl std::error::Error for PalaceError {}

#[cfg(test)]
fn expected(error: PalaceError) -> (&'static str, &'static str) {
    match error {
        PalaceError::SchemaTooNew => ("schema_too_new", "schema is newer than this library"),
        PalaceError::EmptyArgument => ("empty_argument", "argument is empty"),
        PalaceError::InvalidPosition => ("invalid_position", "position encoding is invalid"),
        PalaceError::DuplicateStart => (
            "duplicate_start",
            "keyed fact already starts at this position",
        ),
        PalaceError::FactNotFound => ("fact_not_found", "fact was not found"),
        PalaceError::InvalidateOutOfRange => (
            "invalidate_out_of_range",
            "invalidate position is outside the held range",
        ),
        PalaceError::RevertTargetMissing => ("revert_target_missing", "revert target is missing"),
        PalaceError::RevertTargetInactive => {
            ("revert_target_inactive", "revert target is inactive")
        }
        PalaceError::SeqOutOfRange => ("seq_out_of_range", "sequence is past the log head"),
        PalaceError::RevertConflict => ("revert_conflict", "revert conflicts with later entries"),
        PalaceError::ImportInvalid => ("import_invalid", "import document is invalid"),
        PalaceError::ImportNotEmpty => ("import_not_empty", "import destination is not empty"),
        PalaceError::StoreUnavailable => ("store_unavailable", "store is unavailable"),
    }
}

#[test]
fn palace_error_codes_match_q3() {
    let source = include_str!("error.rs");
    assert!(source.lines().any(|line| line == "#[non_exhaustive]"));
    for error in [
        PalaceError::SchemaTooNew,
        PalaceError::EmptyArgument,
        PalaceError::InvalidPosition,
        PalaceError::DuplicateStart,
        PalaceError::FactNotFound,
        PalaceError::InvalidateOutOfRange,
        PalaceError::RevertTargetMissing,
        PalaceError::RevertTargetInactive,
        PalaceError::SeqOutOfRange,
        PalaceError::RevertConflict,
        PalaceError::ImportInvalid,
        PalaceError::ImportNotEmpty,
        PalaceError::StoreUnavailable,
    ] {
        let (code, message) = expected(error);
        let _: &dyn std::error::Error = &error;
        assert_eq!(error.code(), code, "code for {error:?}");
        assert_eq!(error.to_string(), message, "display for {error:?}");
    }
}
