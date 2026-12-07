//! Pure plan for a keyed assert.

use crate::PalaceError;
use crate::Position;

/// One fact already stored in a keyed slot.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SlotFact {
    /// Identifier of the stored fact.
    pub fact_id: u64,
    /// Inclusive start of the fact's range.
    pub valid_from: Position,
    /// Exclusive end of the fact's range. `None` means the fact is still open.
    pub valid_to: Option<Position>,
}

/// What a keyed assert should write.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct KeyedAssertPlan {
    /// Fact whose `valid_to` becomes `at`. `None` when no fact is held at `at`.
    pub close: Option<u64>,
    /// `valid_to` of the fact being inserted. `None` when the slot has no strictly later start.
    pub valid_to: Option<Position>,
}

/// Plans a keyed assert at `at` over the facts in one slot.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn plan_keyed_assert(
    slot: &[SlotFact],
    at: &Position,
) -> Result<KeyedAssertPlan, PalaceError> {
    if slot.iter().any(|fact| fact.valid_from == *at) {
        return Err(PalaceError::DuplicateStart);
    }

    let mut close = None;
    for fact in slot {
        let held = fact.valid_from < *at
            && match &fact.valid_to {
                None => true,
                Some(valid_to) => valid_to > at,
            };
        if !held {
            continue;
        }
        if close.is_some() {
            return Err(PalaceError::StoreUnavailable);
        }
        close = Some(fact.fact_id);
    }

    let valid_to = slot
        .iter()
        .map(|fact| &fact.valid_from)
        .filter(|valid_from| *valid_from > at)
        .min()
        .cloned();

    Ok(KeyedAssertPlan { close, valid_to })
}

#[cfg(test)]
mod tests {
    use super::{KeyedAssertPlan, SlotFact, plan_keyed_assert};
    use crate::{PalaceError, Position};

    fn at(components: &[i64]) -> Position {
        Position::from_slice(components)
    }

    fn fact(fact_id: u64, valid_from: &[i64], valid_to: Option<&[i64]>) -> SlotFact {
        SlotFact {
            fact_id,
            valid_from: at(valid_from),
            valid_to: valid_to.map(at),
        }
    }

    #[test]
    fn equal_open_start_is_duplicate_start() {
        let slot = [fact(1, &[1], None), fact(2, &[5], None)];
        let result = plan_keyed_assert(&slot, &at(&[5]));
        assert_eq!(result, Err(PalaceError::DuplicateStart));

        let overlapping = [
            fact(1, &[1], None),
            fact(2, &[3], None),
            fact(3, &[5], None),
        ];
        let result = plan_keyed_assert(&overlapping, &at(&[5]));
        assert_eq!(result, Err(PalaceError::DuplicateStart));
    }

    #[test]
    fn equal_closed_start_is_duplicate_start() {
        let slot = [fact(1, &[1], Some(&[5])), fact(2, &[5], Some(&[9]))];
        let result = plan_keyed_assert(&slot, &at(&[5]));
        assert_eq!(result, Err(PalaceError::DuplicateStart));
    }

    #[test]
    fn one_held_fact_and_later_start_closes_held_and_abuts() {
        let slot = [fact(1, &[1], Some(&[9])), fact(2, &[9], None)];
        let before = slot.clone();
        let plan = plan_keyed_assert(&slot, &at(&[5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: Some(1),
                valid_to: Some(at(&[9])),
            }
        );
        assert_eq!(slot, before);
    }

    #[test]
    fn no_held_fact_yields_no_close() {
        let before_only = [fact(1, &[9], None)];
        let plan = plan_keyed_assert(&before_only, &at(&[5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: None,
                valid_to: Some(at(&[9])),
            }
        );

        let gap = [fact(1, &[1], Some(&[3])), fact(2, &[9], None)];
        let plan = plan_keyed_assert(&gap, &at(&[5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: None,
                valid_to: Some(at(&[9])),
            }
        );
    }

    #[test]
    fn no_later_start_yields_open_valid_to() {
        let slot = [fact(1, &[1], None)];
        let plan = plan_keyed_assert(&slot, &at(&[5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: Some(1),
                valid_to: None,
            }
        );

        let empty: [SlotFact; 0] = [];
        let plan = plan_keyed_assert(&empty, &at(&[5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: None,
                valid_to: None,
            }
        );
    }

    #[test]
    fn fact_that_ends_at_at_is_not_held() {
        let slot = [fact(1, &[1], Some(&[5]))];
        let plan = plan_keyed_assert(&slot, &at(&[5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: None,
                valid_to: None,
            }
        );
    }

    #[test]
    fn valid_to_is_the_minimum_later_start() {
        let slot = [
            fact(1, &[1], None),
            fact(3, &[9], None),
            fact(2, &[7], None),
        ];
        let plan = plan_keyed_assert(&slot, &at(&[5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: Some(1),
                valid_to: Some(at(&[7])),
            }
        );
    }

    #[test]
    fn comparisons_follow_position_order() {
        let slot = [fact(1, &[-1], Some(&[2, 6])), fact(2, &[2, 6], None)];
        let plan = plan_keyed_assert(&slot, &at(&[2, 5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: Some(1),
                valid_to: Some(at(&[2, 6])),
            }
        );

        let prefix = [fact(1, &[2], None)];
        let plan = plan_keyed_assert(&prefix, &at(&[2, 5])).unwrap();
        assert_eq!(
            plan,
            KeyedAssertPlan {
                close: Some(1),
                valid_to: None,
            }
        );
    }

    #[test]
    fn two_held_facts_are_store_unavailable() {
        let slot = [fact(1, &[1], None), fact(2, &[3], None)];
        let result = plan_keyed_assert(&slot, &at(&[5]));
        assert_eq!(result, Err(PalaceError::StoreUnavailable));
    }
}
