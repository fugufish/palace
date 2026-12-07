//! Pure plan for ending a held fact.

use crate::error::PalaceError;
use crate::position::Position;

/// Range of one stored fact the invalidate planner reads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct HeldRange {
    /// Inclusive start of the fact's range.
    pub valid_from: Position,
    /// Exclusive end of the fact's range. `None` means the fact is still open.
    pub valid_to: Option<Position>,
}

/// `Ok` means the caller sets `facts.valid_to` to `at`.
/// `target` is `None` when this world has no active assert with that fact id.
pub(crate) fn plan_invalidate(
    target: Option<&HeldRange>,
    at: &Position,
) -> Result<(), PalaceError> {
    let Some(range) = target else {
        return Err(PalaceError::FactNotFound);
    };
    let held = range.valid_from < *at
        && match &range.valid_to {
            None => true,
            Some(valid_to) => at < valid_to,
        };
    if held {
        Ok(())
    } else {
        Err(PalaceError::InvalidateOutOfRange)
    }
}

#[cfg(test)]
mod tests {
    use super::{HeldRange, plan_invalidate};
    use crate::{PalaceError, Position};

    fn at(components: &[i64]) -> Position {
        Position::from_slice(components)
    }

    #[test]
    fn plan_invalidate_missing_target_is_fact_not_found() {
        let error = plan_invalidate(None, &at(&[5])).unwrap_err();
        assert_eq!(error, PalaceError::FactNotFound);
        assert_eq!(error.code(), "fact_not_found");
    }

    #[test]
    fn plan_invalidate_at_or_before_start_is_out_of_range() {
        let range = HeldRange {
            valid_from: at(&[5]),
            valid_to: None,
        };
        for position in [&[5][..], &[4]] {
            let error = plan_invalidate(Some(&range), &at(position)).unwrap_err();
            assert_eq!(error, PalaceError::InvalidateOutOfRange);
            assert_eq!(error.code(), "invalidate_out_of_range");
        }
    }

    #[test]
    fn plan_invalidate_at_or_after_end_is_out_of_range() {
        let range = HeldRange {
            valid_from: at(&[5]),
            valid_to: Some(at(&[9])),
        };
        for position in [&[9][..], &[10]] {
            let error = plan_invalidate(Some(&range), &at(position)).unwrap_err();
            assert_eq!(error, PalaceError::InvalidateOutOfRange);
            assert_eq!(error.code(), "invalidate_out_of_range");
        }
    }

    #[test]
    fn plan_invalidate_open_and_ended_inside_range_are_ok() {
        let open = HeldRange {
            valid_from: at(&[1]),
            valid_to: None,
        };
        let open_before = open.clone();
        assert_eq!(plan_invalidate(Some(&open), &at(&[5])), Ok(()));
        assert_eq!(open, open_before);

        let ended = HeldRange {
            valid_from: at(&[1]),
            valid_to: Some(at(&[9])),
        };
        let ended_before = ended.clone();
        assert_eq!(plan_invalidate(Some(&ended), &at(&[5])), Ok(()));
        assert_eq!(ended, ended_before);
    }

    #[test]
    fn plan_invalidate_follows_position_order() {
        let open = HeldRange {
            valid_from: at(&[-1]),
            valid_to: None,
        };
        let at_start = plan_invalidate(Some(&open), &at(&[-1])).unwrap_err();
        assert_eq!(at_start, PalaceError::InvalidateOutOfRange);
        assert_eq!(at_start.code(), "invalidate_out_of_range");
        assert_eq!(plan_invalidate(Some(&open), &at(&[2, 5])), Ok(()));

        let ended = HeldRange {
            valid_from: at(&[2, 5]),
            valid_to: Some(at(&[2, 6])),
        };
        for position in [&[2, 5][..], &[2, 6]] {
            let error = plan_invalidate(Some(&ended), &at(position)).unwrap_err();
            assert_eq!(error, PalaceError::InvalidateOutOfRange);
            assert_eq!(error.code(), "invalidate_out_of_range");
        }
        assert_eq!(plan_invalidate(Some(&ended), &at(&[2, 5, 1])), Ok(()));
    }
}
