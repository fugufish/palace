//! Earlier facts in a keyed slot, nearest first.

use crate::model::Fact;
use crate::position::Position;

/// Facts in one slot that start strictly before `held_from` and at or before `at`.
///
/// Nearest `valid_from` comes first. Equal starts break ties by descending id.
/// `valid_to` is not read.
pub(crate) fn earlier_for(facts: &[Fact], held_from: &Position, at: &Position) -> Vec<Fact> {
    let mut earlier: Vec<Fact> = facts
        .iter()
        .filter(|fact| fact.valid_from < *held_from && fact.valid_from <= *at)
        .cloned()
        .collect();
    earlier.sort_by(|left, right| {
        right
            .valid_from
            .cmp(&left.valid_from)
            .then(right.id.cmp(&left.id))
    });
    earlier
}

#[cfg(test)]
mod tests {
    use super::earlier_for;
    use crate::{Fact, Position};

    fn at(components: &[i64]) -> Position {
        Position::from_slice(components)
    }

    fn fact(id: u64, valid_from: &[i64], valid_to: Option<&[i64]>, payload: &[u8]) -> Fact {
        Fact {
            id,
            key: Some("trust".to_string()),
            payload: payload.to_vec(),
            valid_from: at(valid_from),
            valid_to: valid_to.map(at),
        }
    }

    #[test]
    fn earlier_for_orders_nearest_first() {
        let first = fact(1, &[1], Some(&[3]), b"a");
        let middle = fact(2, &[3], Some(&[5]), b"b");
        let held = fact(3, &[5], None, b"c");
        let result = earlier_for(
            &[first.clone(), middle.clone(), held.clone()],
            &at(&[5]),
            &at(&[5]),
        );
        assert_eq!(result, vec![middle, first]);
        assert!(result.iter().all(|fact| fact.id != held.id));
    }

    #[test]
    fn earlier_for_drops_starts_after_at() {
        let first = fact(1, &[1], Some(&[3]), b"a");
        let held = fact(2, &[3], Some(&[5]), b"b");
        let later = fact(3, &[5], None, b"c");
        let result = earlier_for(&[first.clone(), held, later], &at(&[3]), &at(&[3]));
        assert_eq!(result, vec![first]);
        assert!(result.iter().all(|fact| fact.valid_from != at(&[5])));
    }

    #[test]
    fn earlier_for_keeps_ended_fact_across_gap() {
        let ended = fact(1, &[1], Some(&[3]), b"ended");
        let later = fact(2, &[5], None, b"later");
        let result = earlier_for(&[ended.clone(), later], &at(&[5]), &at(&[5]));
        assert_eq!(result, vec![ended]);
        assert_eq!(result[0].valid_to, Some(at(&[3])));
    }

    #[test]
    fn earlier_for_keeps_start_equal_to_at_when_before_held() {
        let boundary = fact(7, &[3], None, b"at-boundary");
        let held = fact(8, &[5], None, b"held");
        let after = fact(9, &[9], None, b"after");
        let result = earlier_for(&[boundary.clone(), held, after], &at(&[5]), &at(&[3]));
        assert_eq!(result, vec![boundary]);
    }

    #[test]
    fn earlier_for_id_tie_break_is_descending() {
        let low = fact(1, &[1], None, b"id-1");
        let high = fact(2, &[1], None, b"id-2");
        let result = earlier_for(&[low.clone(), high.clone()], &at(&[5]), &at(&[5]));
        assert_eq!(result, vec![high, low]);
    }
}
