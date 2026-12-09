//! Pure replay of one observer-subject pair's log.

use std::collections::HashSet;

use crate::error::PalaceError;
use crate::invalidate::{HeldRange, plan_invalidate};
use crate::model::Op;
use crate::position::Position;
use crate::slot::{SlotFact, plan_keyed_assert};

/// One log row supplied to replay. `recorded_at` is not part of the state.
#[derive(Clone, Debug)]
pub(crate) struct LogEntry {
    /// Sequence number of this entry within its world.
    pub seq: u64,
    /// Operation this entry records.
    pub op: Op,
    /// Sequence of the entry this operation refers to, when it has a target.
    pub target_seq: Option<u64>,
    /// Slot name when the entry is keyed. `None` for an unkeyed entry.
    pub key: Option<String>,
    /// Position the entry takes effect.
    pub at: Position,
    /// Opaque bytes recorded with the entry.
    pub payload: Vec<u8>,
}

/// One fact produced by replaying a pair, including a fact not held at a query position.
#[derive(Clone, Debug)]
pub(crate) struct ReplayedFact {
    /// Fact id, which is the sequence number of the asserting log entry.
    pub id: u64,
    /// Slot name when the fact is keyed. `None` for an unkeyed fact.
    pub key: Option<String>,
    /// Opaque bytes recorded on the asserting entry.
    pub payload: Vec<u8>,
    /// First position at which the fact is held.
    pub valid_from: Position,
    /// First position at which the fact is no longer held. `None` means it is still held.
    pub valid_to: Option<Position>,
}

/// Seqs undone by an active revert. Every revert in `entries` is honored.
pub(crate) fn inactive_seqs(entries: &[LogEntry]) -> Result<HashSet<u64>, PalaceError> {
    let mut present = HashSet::with_capacity(entries.len());
    for entry in entries {
        if !present.insert(entry.seq) {
            return Err(PalaceError::StoreUnavailable);
        }
    }

    let mut reverts: Vec<&LogEntry> = entries
        .iter()
        .filter(|entry| entry.op == Op::Revert)
        .collect();
    reverts.sort_by(|left, right| right.seq.cmp(&left.seq));

    let mut inactive = HashSet::new();
    for revert in reverts {
        let Some(target_seq) = revert.target_seq else {
            return Err(PalaceError::StoreUnavailable);
        };
        if !present.contains(&target_seq) || target_seq >= revert.seq {
            return Err(PalaceError::StoreUnavailable);
        }
        if inactive.contains(&revert.seq) {
            continue;
        }
        inactive.insert(target_seq);
    }
    Ok(inactive)
}

/// Why replaying one pair failed.
///
/// `Conflict` is a planner rejection on an active entry: `plan_keyed_assert` returned
/// `DuplicateStart`, or `plan_invalidate` rejected an invalidate whose fact is present.
/// `Unavailable` is structural corruption, or the two-facts-held branch of `plan_keyed_assert`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReplayError {
    /// An active entry conflicts with another active entry in the same replay.
    Conflict,
    /// The slice is corrupt, or two facts are already held at a keyed assert.
    Unavailable,
}

/// Active entries applied in `seq` order. `entries` are one pair, already limited to `seq <= N`.
pub(crate) fn replay_pair(entries: &[LogEntry]) -> Result<Vec<ReplayedFact>, ReplayError> {
    let mut ordered: Vec<&LogEntry> = entries.iter().collect();
    ordered.sort_by_key(|entry| entry.seq);
    let inactive = inactive_seqs(entries).map_err(|_| ReplayError::Unavailable)?;

    let mut facts = Vec::new();
    for entry in ordered {
        if inactive.contains(&entry.seq) {
            continue;
        }
        match entry.op {
            Op::Assert if entry.key.is_none() => facts.push(ReplayedFact {
                id: entry.seq,
                key: None,
                payload: entry.payload.clone(),
                valid_from: entry.at.clone(),
                valid_to: None,
            }),
            Op::Assert => {
                let slot = slot_for_key(&facts, entry.key.as_deref());
                let plan = match plan_keyed_assert(&slot, &entry.at) {
                    Ok(plan) => plan,
                    Err(PalaceError::DuplicateStart) => return Err(ReplayError::Conflict),
                    Err(_) => return Err(ReplayError::Unavailable),
                };
                if let Some(close_id) = plan.close {
                    close_fact(&mut facts, close_id, entry.at.clone());
                }
                facts.push(ReplayedFact {
                    id: entry.seq,
                    key: entry.key.clone(),
                    payload: entry.payload.clone(),
                    valid_from: entry.at.clone(),
                    valid_to: plan.valid_to,
                });
            }
            Op::Invalidate => {
                let Some(target_seq) = entry.target_seq else {
                    return Err(ReplayError::Unavailable);
                };
                let Some(index) = facts.iter().position(|fact| fact.id == target_seq) else {
                    continue;
                };
                let range = HeldRange {
                    valid_from: facts[index].valid_from.clone(),
                    valid_to: facts[index].valid_to.clone(),
                };
                if plan_invalidate(Some(&range), &entry.at).is_err() {
                    return Err(ReplayError::Conflict);
                }
                facts[index].valid_to = Some(entry.at.clone());
            }
            Op::Revert => {}
        }
    }

    facts.sort_by_key(|fact| fact.id);
    Ok(facts)
}

/// `valid_from <= at` and (`valid_to` is absent or `at < valid_to`).
pub(crate) fn held_at(valid_from: &Position, valid_to: &Option<Position>, at: &Position) -> bool {
    *valid_from <= *at
        && match valid_to {
            None => true,
            Some(valid_to) => at < valid_to,
        }
}

fn slot_for_key(facts: &[ReplayedFact], key: Option<&str>) -> Vec<SlotFact> {
    facts
        .iter()
        .filter(|fact| fact.key.as_deref() == key)
        .map(|fact| SlotFact {
            fact_id: fact.id,
            valid_from: fact.valid_from.clone(),
            valid_to: fact.valid_to.clone(),
        })
        .collect()
}

fn close_fact(facts: &mut [ReplayedFact], fact_id: u64, at: Position) {
    if let Some(fact) = facts.iter_mut().find(|fact| fact.id == fact_id) {
        fact.valid_to = Some(at);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{LogEntry, ReplayError, held_at, inactive_seqs, replay_pair};
    use crate::{Op, PalaceError, Position};

    fn at(components: &[i64]) -> Position {
        Position::from_slice(components)
    }

    fn entry(
        seq: u64,
        op: Op,
        target_seq: Option<u64>,
        key: Option<&str>,
        position: &[i64],
        payload: &[u8],
    ) -> LogEntry {
        LogEntry {
            seq,
            op,
            target_seq,
            key: key.map(str::to_string),
            at: at(position),
            payload: payload.to_vec(),
        }
    }

    fn assert_at(seq: u64, key: Option<&str>, position: &[i64], payload: &[u8]) -> LogEntry {
        entry(seq, Op::Assert, None, key, position, payload)
    }

    fn invalidate_at(seq: u64, target: u64, key: Option<&str>, position: &[i64]) -> LogEntry {
        entry(seq, Op::Invalidate, Some(target), key, position, b"")
    }

    fn revert_at(seq: u64, target: u64, key: Option<&str>, position: &[i64]) -> LogEntry {
        entry(seq, Op::Revert, Some(target), key, position, b"")
    }

    fn assert_store_unavailable(error: PalaceError) {
        assert_eq!(error, PalaceError::StoreUnavailable);
        assert_eq!(error.code(), "store_unavailable");
        assert_ne!(error, PalaceError::RevertTargetMissing);
        assert_ne!(error, PalaceError::RevertTargetInactive);
        assert_ne!(error, PalaceError::InvalidateOutOfRange);
        assert_ne!(error, PalaceError::FactNotFound);
        assert_ne!(error, PalaceError::DuplicateStart);
    }

    #[test]
    fn inactive_seqs_hides_target_until_that_revert_is_reverted() {
        let hidden = inactive_seqs(&[
            assert_at(1, None, &[1], b"trust"),
            revert_at(2, 1, None, &[1]),
        ])
        .unwrap();
        assert_eq!(hidden, HashSet::from([1]));

        let restored = inactive_seqs(&[
            assert_at(1, None, &[1], b"trust"),
            revert_at(2, 1, None, &[1]),
            revert_at(3, 2, None, &[1]),
        ])
        .unwrap();
        assert_eq!(restored, HashSet::from([2]));
    }

    #[test]
    fn inactive_seqs_revert_of_revert_of_invalidate_marks_only_the_outer() {
        let inactive = inactive_seqs(&[
            assert_at(1, None, &[1], b"trust"),
            invalidate_at(2, 1, None, &[5]),
            revert_at(3, 2, None, &[5]),
            revert_at(4, 3, None, &[5]),
        ])
        .unwrap();
        assert_eq!(inactive, HashSet::from([3]));
    }

    #[test]
    fn inactive_seqs_second_active_revert_stays_ok() {
        let result = inactive_seqs(&[
            assert_at(1, None, &[1], b"trust"),
            revert_at(2, 1, None, &[1]),
            revert_at(3, 1, None, &[1]),
        ]);
        assert_ne!(result, Err(PalaceError::StoreUnavailable));
        let inactive = result.expect("two active reverts are defined");
        assert!(inactive.contains(&1));
    }

    #[test]
    fn inactive_seqs_corrupt_slice_is_store_unavailable() {
        let cases = [
            vec![
                assert_at(1, None, &[1], b"a"),
                assert_at(1, None, &[2], b"b"),
            ],
            vec![entry(2, Op::Revert, None, None, &[1], b"")],
            vec![assert_at(1, None, &[1], b"a"), revert_at(2, 9, None, &[1])],
            vec![revert_at(1, 1, None, &[1])],
            vec![assert_at(3, None, &[1], b"a"), revert_at(2, 3, None, &[1])],
        ];
        for entries in cases {
            let error = inactive_seqs(&entries).unwrap_err();
            assert_store_unavailable(error);
            assert_ne!(error, PalaceError::RevertTargetMissing);
            assert_ne!(error, PalaceError::RevertTargetInactive);
        }
    }

    #[test]
    fn replay_pair_skips_invalidate_while_assert_is_inactive() {
        let hidden = [
            assert_at(1, None, &[1], b"trust"),
            invalidate_at(2, 1, None, &[5]),
            revert_at(3, 1, None, &[1]),
        ];
        let facts = replay_pair(&hidden).expect("inactive invalidate has no effect");
        assert!(facts.is_empty());

        let mut restored = hidden.to_vec();
        restored.push(revert_at(4, 3, None, &[1]));
        let facts = replay_pair(&restored).unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].id, 1);
        assert_eq!(facts[0].valid_to, Some(at(&[5])));
        assert_eq!(facts[0].payload, b"trust");
    }

    #[test]
    fn replay_pair_inactive_invalidate_of_missing_assert_has_no_effect() {
        let facts = replay_pair(&[invalidate_at(4, 1, None, &[5])]).unwrap();
        assert!(facts.is_empty());
    }

    #[test]
    fn replay_pair_reapply_invalidate_ends_at_invalidate_at() {
        let chain = [
            assert_at(1, None, &[1], b"trust"),
            invalidate_at(2, 1, None, &[5]),
            revert_at(3, 2, None, &[5]),
            revert_at(4, 3, None, &[5]),
        ];
        let facts = replay_pair(&chain).unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].id, 1);
        assert_eq!(facts[0].valid_to, Some(at(&[5])));

        let prefix = replay_pair(&chain[..3]).unwrap();
        assert_eq!(prefix.len(), 1);
        assert_eq!(prefix[0].id, 1);
        assert_eq!(prefix[0].valid_to, None);
    }

    #[test]
    fn replay_pair_prefix_without_later_revert_keeps_fact() {
        let facts = replay_pair(&[assert_at(1, None, &[1], b"trust")]).unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].id, 1);
        assert_eq!(facts[0].payload, b"trust");
        assert_eq!(facts[0].valid_from, at(&[1]));
        assert_eq!(facts[0].valid_to, None);
    }

    #[test]
    fn replay_pair_keyed_drop_later_start_opens_remaining() {
        let facts = replay_pair(&[
            assert_at(1, Some("trust"), &[9], b"later"),
            assert_at(2, Some("trust"), &[5], b"earlier"),
            revert_at(3, 1, Some("trust"), &[9]),
        ])
        .unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].id, 2);
        assert_eq!(facts[0].valid_to, None);
        assert!(held_at(&facts[0].valid_from, &facts[0].valid_to, &at(&[5])));
        assert!(held_at(&facts[0].valid_from, &facts[0].valid_to, &at(&[9])));
    }

    #[test]
    fn replay_pair_keyed_retarget_middle_start() {
        let facts = replay_pair(&[
            assert_at(1, Some("trust"), &[1], b"start"),
            assert_at(2, Some("trust"), &[9], b"later"),
            assert_at(3, Some("trust"), &[5], b"middle"),
            revert_at(4, 3, Some("trust"), &[5]),
        ])
        .unwrap();
        assert_eq!(facts.len(), 2);
        assert_eq!(facts[0].id, 1);
        assert_eq!(facts[0].valid_to, Some(at(&[9])));
        assert_eq!(facts[1].id, 2);
        assert_eq!(facts[1].valid_to, None);
        assert!(facts.iter().all(|fact| fact.id != 3));
    }

    #[test]
    fn replay_pair_keyed_reclose_across_reverted_invalidate() {
        let facts = replay_pair(&[
            assert_at(1, Some("trust"), &[1], b"start"),
            invalidate_at(2, 1, Some("trust"), &[5]),
            assert_at(3, Some("trust"), &[7], b"later"),
            revert_at(4, 2, Some("trust"), &[5]),
        ])
        .unwrap();
        assert_eq!(facts.len(), 2);
        assert_eq!(facts[0].id, 1);
        assert_eq!(facts[0].valid_to, Some(at(&[7])));
        assert_eq!(facts[1].id, 3);
        assert_eq!(facts[1].valid_to, None);
    }

    #[test]
    fn replay_pair_illegal_range_or_duplicate_start_is_store_unavailable() {
        let outside = replay_pair(&[
            assert_at(1, None, &[5], b"trust"),
            invalidate_at(2, 1, None, &[5]),
        ])
        .unwrap_err();
        assert_eq!(outside, ReplayError::Conflict);

        let missing_target =
            replay_pair(&[entry(1, Op::Invalidate, None, None, &[5], b"")]).unwrap_err();
        assert_eq!(missing_target, ReplayError::Unavailable);

        let duplicate = replay_pair(&[
            assert_at(1, Some("trust"), &[1], b"a"),
            assert_at(2, Some("trust"), &[1], b"b"),
        ])
        .unwrap_err();
        assert_eq!(duplicate, ReplayError::Conflict);
    }

    #[test]
    fn held_at_is_half_open() {
        let start = at(&[1]);
        let end = Some(at(&[5]));
        assert!(held_at(&start, &end, &at(&[1])));
        assert!(held_at(&start, &end, &at(&[4])));
        assert!(!held_at(&start, &end, &at(&[5])));
        assert!(held_at(&start, &None, &at(&[9])));
        assert!(!held_at(&start, &None, &at(&[0])));
        assert!(!held_at(&at(&[5]), &None, &at(&[1])));
    }
}
