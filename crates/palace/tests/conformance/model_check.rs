//! Slot map that predicts `facts` for the property test.
//!
//! The map and the log are updated with straight loops: an unkeyed assert
//! appends, a keyed assert rejects a duplicate start and otherwise closes the
//! one fact held at `at` and abuts the minimum later start, and an invalidate
//! writes only inside the held range. A revert marks activity with its own
//! high-to-low walk, then rebuilds that pair from the facts the walk has
//! already produced. On that trial, an invalidate outside the restored range
//! or two active keyed asserts with the same start predicts `revert_conflict`
//! and leaves the log unchanged. This is not the library replay.

use std::collections::HashSet;

use palace::{
    AssertRequest, AssertResult, FactRow, InvalidateRequest, InvalidateResult, Op, PalaceError,
    Position, RevertRequest, RevertResult,
};

#[derive(Clone, Debug)]
struct Stored {
    fact_id: u64,
    world: String,
    observer: String,
    subject: String,
    key: Option<String>,
    payload: Vec<u8>,
    valid_from: Position,
    valid_to: Option<Position>,
}

#[derive(Clone, Debug)]
struct Row {
    seq: u64,
    op: Op,
    target_seq: Option<u64>,
    world: String,
    observer: String,
    subject: String,
    key: Option<String>,
    at: Position,
    payload: Vec<u8>,
}

/// One world's predicted cache and append-only log.
pub(super) struct Model {
    head: u64,
    slots: Vec<Stored>,
    log: Vec<Row>,
}

impl Model {
    /// An empty world. Sequences start at 1, so the head is 0.
    pub(super) fn new() -> Self {
        Self {
            head: 0,
            slots: Vec::new(),
            log: Vec::new(),
        }
    }

    /// Log head. A rejected call leaves this unchanged.
    pub(super) fn head(&self) -> u64 {
        self.head
    }

    /// Predicted `facts` rows for `world`, ordered by fact id.
    pub(super) fn facts(&self, world: &str) -> Vec<FactRow> {
        let mut rows: Vec<FactRow> = self
            .slots
            .iter()
            .filter(|fact| fact.world == world)
            .map(|fact| FactRow {
                fact_id: fact.fact_id,
                observer: fact.observer.clone(),
                subject: fact.subject.clone(),
                key: fact.key.clone(),
                timeline: "main".to_string(),
                payload: fact.payload.clone(),
                valid_from: fact.valid_from.clone(),
                valid_to: fact.valid_to.clone(),
            })
            .collect();
        rows.sort_by_key(|row| row.fact_id);
        rows
    }

    /// Records one assert against the current slot map.
    pub(super) fn assert(&mut self, request: &AssertRequest) -> Result<AssertResult, PalaceError> {
        let seq = self.head + 1;
        if let Some(key) = request.key.as_deref() {
            place_keyed(
                &mut self.slots,
                &request.world,
                &request.observer,
                &request.subject,
                key,
                &request.at,
                seq,
                request.payload.clone(),
            )?;
        } else {
            self.slots.push(stored_from_assert(request, seq, None));
        }
        self.log.push(Row {
            seq,
            op: Op::Assert,
            target_seq: None,
            world: request.world.clone(),
            observer: request.observer.clone(),
            subject: request.subject.clone(),
            key: request.key.clone(),
            at: request.at.clone(),
            payload: request.payload.clone(),
        });
        self.head = seq;
        Ok(AssertResult { fact_id: seq, seq })
    }

    /// Ends one fact in the map when `at` is strictly inside its range.
    pub(super) fn invalidate(
        &mut self,
        request: &InvalidateRequest,
    ) -> Result<InvalidateResult, PalaceError> {
        let Some(index) = self
            .slots
            .iter()
            .position(|fact| fact.world == request.world && fact.fact_id == request.fact_id)
        else {
            return Err(PalaceError::FactNotFound);
        };
        if !inside_range(&self.slots[index], &request.at) {
            return Err(PalaceError::InvalidateOutOfRange);
        }
        let world = self.slots[index].world.clone();
        let observer = self.slots[index].observer.clone();
        let subject = self.slots[index].subject.clone();
        let key = self.slots[index].key.clone();
        self.slots[index].valid_to = Some(request.at.clone());
        let seq = self.head + 1;
        self.log.push(Row {
            seq,
            op: Op::Invalidate,
            target_seq: Some(request.fact_id),
            world,
            observer,
            subject,
            key,
            at: request.at.clone(),
            payload: Vec::new(),
        });
        self.head = seq;
        Ok(InvalidateResult { seq })
    }

    /// Appends a revert when the target is active and the trial rebuild is legal.
    /// A trial that conflicts with later entries returns `revert_conflict` and writes nothing.
    pub(super) fn revert(&mut self, request: &RevertRequest) -> Result<RevertResult, PalaceError> {
        let Some(target) = self
            .log
            .iter()
            .find(|row| row.world == request.world && row.seq == request.seq)
            .cloned()
        else {
            return Err(PalaceError::RevertTargetMissing);
        };
        let pair = self.pair_rows(&target.world, &target.observer, &target.subject);
        if marked_inactive(&pair).contains(&request.seq) {
            return Err(PalaceError::RevertTargetInactive);
        }
        let seq = self.head + 1;
        let mut trial = self.log.clone();
        trial.push(Row {
            seq,
            op: Op::Revert,
            target_seq: Some(request.seq),
            world: target.world.clone(),
            observer: target.observer.clone(),
            subject: target.subject.clone(),
            key: target.key.clone(),
            at: target.at.clone(),
            payload: Vec::new(),
        });
        let slots = rebuild_pair(
            &self.slots,
            &trial,
            &target.world,
            &target.observer,
            &target.subject,
        )?;
        self.log = trial;
        self.slots = slots;
        self.head = seq;
        Ok(RevertResult { seq })
    }

    fn pair_rows(&self, world: &str, observer: &str, subject: &str) -> Vec<Row> {
        self.log
            .iter()
            .filter(|row| row.world == world && row.observer == observer && row.subject == subject)
            .cloned()
            .collect()
    }
}

fn stored_from_assert(request: &AssertRequest, fact_id: u64, valid_to: Option<Position>) -> Stored {
    Stored {
        fact_id,
        world: request.world.clone(),
        observer: request.observer.clone(),
        subject: request.subject.clone(),
        key: request.key.clone(),
        payload: request.payload.clone(),
        valid_from: request.at.clone(),
        valid_to,
    }
}

fn same_slot(fact: &Stored, world: &str, observer: &str, subject: &str, key: &str) -> bool {
    fact.world == world
        && fact.observer == observer
        && fact.subject == subject
        && fact.key.as_deref() == Some(key)
}

fn held(valid_from: &Position, valid_to: &Option<Position>, at: &Position) -> bool {
    valid_from < at
        && match valid_to {
            None => true,
            Some(end) => at < end,
        }
}

fn inside_range(fact: &Stored, at: &Position) -> bool {
    held(&fact.valid_from, &fact.valid_to, at)
}

/// Rejects a duplicate start, closes the single fact held at `at`, and sets the
/// new fact's end to the earliest strictly later start in this slot.
fn place_keyed(
    slots: &mut Vec<Stored>,
    world: &str,
    observer: &str,
    subject: &str,
    key: &str,
    at: &Position,
    fact_id: u64,
    payload: Vec<u8>,
) -> Result<(), PalaceError> {
    if slots
        .iter()
        .any(|fact| same_slot(fact, world, observer, subject, key) && fact.valid_from == *at)
    {
        return Err(PalaceError::DuplicateStart);
    }
    let mut close_id = None;
    for fact in slots
        .iter()
        .filter(|fact| same_slot(fact, world, observer, subject, key))
    {
        if !held(&fact.valid_from, &fact.valid_to, at) {
            continue;
        }
        if close_id.is_some() {
            return Err(PalaceError::StoreUnavailable);
        }
        close_id = Some(fact.fact_id);
    }
    let abut = slots
        .iter()
        .filter(|fact| same_slot(fact, world, observer, subject, key) && fact.valid_from > *at)
        .map(|fact| fact.valid_from.clone())
        .min();
    if let Some(id) = close_id {
        let fact = slots
            .iter_mut()
            .find(|fact| fact.fact_id == id)
            .expect("held fact");
        fact.valid_to = Some(at.clone());
    }
    slots.push(Stored {
        fact_id,
        world: world.to_string(),
        observer: observer.to_string(),
        subject: subject.to_string(),
        key: Some(key.to_string()),
        payload,
        valid_from: at.clone(),
        valid_to: abut,
    });
    Ok(())
}

/// High-to-low walk. A revert whose own seq is already inactive is skipped, and
/// its target is left unmarked.
fn marked_inactive(rows: &[Row]) -> HashSet<u64> {
    let mut reverts: Vec<&Row> = rows.iter().filter(|row| row.op == Op::Revert).collect();
    reverts.sort_by_key(|row| std::cmp::Reverse(row.seq));
    let mut inactive = HashSet::new();
    for revert in reverts {
        if inactive.contains(&revert.seq) {
            continue;
        }
        if let Some(target) = revert.target_seq {
            inactive.insert(target);
        }
    }
    inactive
}

fn rebuild_pair(
    slots: &[Stored],
    log: &[Row],
    world: &str,
    observer: &str,
    subject: &str,
) -> Result<Vec<Stored>, PalaceError> {
    let rows: Vec<&Row> = log
        .iter()
        .filter(|row| row.world == world && row.observer == observer && row.subject == subject)
        .collect();
    let inactive = marked_inactive_refs(&rows);
    let mut kept: Vec<Stored> = slots
        .iter()
        .filter(|fact| {
            !(fact.world == world && fact.observer == observer && fact.subject == subject)
        })
        .cloned()
        .collect();
    let mut produced = Vec::new();
    for row in rows {
        if inactive.contains(&row.seq) {
            continue;
        }
        match row.op {
            Op::Assert => {
                if let Some(key) = row.key.as_deref() {
                    place_keyed(
                        &mut produced,
                        world,
                        observer,
                        subject,
                        key,
                        &row.at,
                        row.seq,
                        row.payload.clone(),
                    )
                    .map_err(|error| match error {
                        PalaceError::DuplicateStart => PalaceError::RevertConflict,
                        other => other,
                    })?;
                } else {
                    produced.push(Stored {
                        fact_id: row.seq,
                        world: world.to_string(),
                        observer: observer.to_string(),
                        subject: subject.to_string(),
                        key: None,
                        payload: row.payload.clone(),
                        valid_from: row.at.clone(),
                        valid_to: None,
                    });
                }
            }
            Op::Invalidate => {
                let Some(target) = row.target_seq else {
                    return Err(PalaceError::StoreUnavailable);
                };
                if let Some(fact) = produced.iter_mut().find(|fact| fact.fact_id == target) {
                    if !inside_range(fact, &row.at) {
                        return Err(PalaceError::RevertConflict);
                    }
                    fact.valid_to = Some(row.at.clone());
                }
            }
            Op::Revert => {}
            _ => return Err(PalaceError::StoreUnavailable),
        }
    }
    kept.extend(produced);
    Ok(kept)
}

fn marked_inactive_refs(rows: &[&Row]) -> HashSet<u64> {
    let owned: Vec<Row> = rows.iter().map(|row| (*row).clone()).collect();
    marked_inactive(&owned)
}
