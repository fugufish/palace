//! Shared timestamp helper.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::PalaceError;

/// Returns the current wall-clock time as Unix epoch milliseconds.
pub(crate) fn recorded_at_millis() -> Result<i64, PalaceError> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| PalaceError::StoreUnavailable)?
        .as_millis();
    i64::try_from(millis).map_err(|_| PalaceError::StoreUnavailable)
}
