/// Schema creation and version checks.
mod schema;

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::chain::{earlier_for, previous_id};
use crate::clock::recorded_at_millis;
use crate::error::PalaceError;
use crate::invalidate::{HeldRange, plan_invalidate};
use crate::model::{
    AssertRequest, AssertResult, Fact, FactRow, HistoryEntry, HistoryRequest, HistoryResult,
    InvalidateRequest, InvalidateResult, Memory, Op, RecallAllRequest, RecallAllResult,
    RecallRequest, RecallResult, RevertRequest, RevertResult,
};
use crate::palace::{Backend, Palace, require_non_empty};
use crate::position::Position;
use crate::replay::{LogEntry, ReplayError, ReplayedFact, held_at, inactive_seqs, replay_pair};
use crate::slot::{KeyedAssertPlan, SlotFact, plan_keyed_assert};

struct SqliteBackend(Mutex<Connection>);

/// Current-state query executed by `recall` for one subject.
pub(crate) const RECALL_QUERY: &str = "SELECT f.fact_id, f.key, f.timeline, f.payload, f.valid_from, f.valid_to, \
     CASE WHEN f.key IS NULL THEN NULL ELSE ( \
       SELECT p.fact_id FROM facts AS p \
       WHERE p.world = f.world \
         AND p.timeline = f.timeline \
         AND p.observer = f.observer \
         AND p.subject = f.subject \
         AND p.key = f.key \
         AND p.valid_from < f.valid_from \
       ORDER BY p.valid_from DESC \
       LIMIT 1 \
     ) END \
     FROM facts AS f WHERE f.world = ? AND f.timeline = 'main' AND f.observer = ? AND f.subject = ? \
     AND f.valid_from <= ? AND (f.valid_to IS NULL OR f.valid_to > ?) ORDER BY f.valid_from, f.fact_id";

const RECALL_ALL_QUERY: &str = "SELECT f.fact_id, f.subject, f.key, f.timeline, f.payload, f.valid_from, f.valid_to, \
     CASE WHEN f.key IS NULL THEN NULL ELSE ( \
       SELECT p.fact_id FROM facts AS p \
       WHERE p.world = f.world \
         AND p.timeline = f.timeline \
         AND p.observer = f.observer \
         AND p.subject = f.subject \
         AND p.key = f.key \
         AND p.valid_from < f.valid_from \
       ORDER BY p.valid_from DESC \
       LIMIT 1 \
     ) END \
     FROM facts AS f WHERE f.world = ? AND f.timeline = 'main' AND f.observer = ? \
     AND f.valid_from <= ? AND (f.valid_to IS NULL OR f.valid_to > ?) \
     ORDER BY f.subject, f.valid_from, f.fact_id";

const EARLIER_QUERY: &str = "SELECT fact_id, key, payload, valid_from, valid_to
     FROM facts
     WHERE world = ?1
       AND timeline = 'main'
       AND observer = ?2
       AND subject = ?3
       AND key IS NOT NULL
       AND valid_from < ?4";

const HISTORY_QUERY: &str = "SELECT seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at \
     FROM log WHERE world = ? AND timeline = 'main' AND observer = ? AND subject = ? \
     ORDER BY seq";

const READ_LOG: &str = "SELECT seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at \
     FROM log WHERE world = ?1 ORDER BY seq";

const IMPORT_LOG: &str = "INSERT INTO log (
        world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
    ) VALUES (?1, ?2, ?3, ?4, 'main', ?5, ?6, ?7, ?8, ?9, ?10)";

const INSERT_LOG: &str = "INSERT INTO log (
        world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
    ) VALUES (?1, ?2, 'assert', NULL, 'main', ?3, ?4, ?5, ?6, ?7, ?8)";

const INSERT_INVALIDATE: &str = "INSERT INTO log (
        world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
    ) VALUES (?1, ?2, 'invalidate', ?3, 'main', ?4, ?5, ?6, ?7, ?8, ?9)";

const INSERT_REVERT: &str = "INSERT INTO log (
        world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
    ) VALUES (?1, ?2, 'revert', ?3, 'main', ?4, ?5, ?6, ?7, ?8, ?9)";

const LOAD_REVERT_TARGET: &str = "SELECT op, target_seq, observer, subject, key, at \
     FROM log WHERE world = ?1 AND seq = ?2 AND timeline = 'main'";

const LOAD_PAIR_LOG: &str = "SELECT seq, op, target_seq, key, at, payload \
     FROM log \
     WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3 AND seq <= ?4 \
     ORDER BY seq";

const LOAD_OBSERVER_LOG: &str = "SELECT subject, seq, op, target_seq, key, at, payload \
     FROM log \
     WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND seq <= ?3 \
     ORDER BY subject, seq";

const DELETE_PAIR_FACTS: &str =
    "DELETE FROM facts WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3";

const INSERT_FACT: &str = "INSERT INTO facts (
        world, fact_id, timeline, observer, subject, key, valid_from, valid_to, payload
    ) VALUES (?1, ?2, 'main', ?3, ?4, ?5, ?6, ?7, ?8)";

const CLOSE_FACT: &str = "UPDATE facts SET valid_to = ?1 WHERE world = ?2 AND fact_id = ?3";

const LOAD_SLOT: &str = "SELECT fact_id, valid_from, valid_to FROM facts \
     WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3 AND key = ?4";

const LOAD_FACT: &str = "SELECT valid_from, valid_to, observer, subject, key FROM facts \
     WHERE world = ?1 AND fact_id = ?2 AND timeline = 'main'";

const UPSERT_WORLD: &str = "INSERT INTO worlds (world, head_seq) VALUES (?1, ?2)
    ON CONFLICT(world) DO UPDATE SET head_seq = excluded.head_seq";

const FACT_ROWS_QUERY: &str = "SELECT fact_id, observer, subject, key, timeline, payload, valid_from, valid_to \
     FROM facts WHERE world = ?1 AND timeline = 'main' ORDER BY fact_id";

const OVERWRITE_FACT_PAYLOAD: &str =
    "UPDATE facts SET payload = ?1 WHERE world = ?2 AND fact_id = ?3 AND timeline = 'main'";

/// Maps a SQLite failure to [`PalaceError::StoreUnavailable`].
fn map(_err: rusqlite::Error) -> PalaceError {
    PalaceError::StoreUnavailable
}

/// Opens the SQLite file at `path` and returns a store handle.
pub(crate) fn open(path: &std::path::Path) -> Result<Palace, PalaceError> {
    Ok(Palace::from_backend(Box::new(open_backend(path)?)))
}

fn open_backend(path: &std::path::Path) -> Result<SqliteBackend, PalaceError> {
    let mut conn = Connection::open(path).map_err(map)?;
    conn.execute_batch("PRAGMA busy_timeout = 5000;")
        .map_err(map)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map)?;
    let migrated = schema::open_or_migrate(&tx);
    end_tx(tx, migrated)?;
    Ok(SqliteBackend(Mutex::new(conn)))
}

impl SqliteBackend {
    fn lock(&self) -> Result<MutexGuard<'_, Connection>, PalaceError> {
        self.0.lock().map_err(|_| PalaceError::StoreUnavailable)
    }
}

impl Backend for SqliteBackend {
    fn read_log(&self, world: &str) -> Result<Vec<HistoryEntry>, PalaceError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(READ_LOG).map_err(map)?;
        let rows = stmt
            .query_map([world], |row| {
                Ok(StoredEntry {
                    seq: row.get(0)?,
                    op: row.get(1)?,
                    target_seq: row.get(2)?,
                    timeline: row.get(3)?,
                    observer: row.get(4)?,
                    subject: row.get(5)?,
                    key: row.get(6)?,
                    at: row.get(7)?,
                    payload: row.get(8)?,
                    recorded_at: row.get(9)?,
                })
            })
            .map_err(map)?;
        collect_query(rows)?.into_iter().map(entry_from).collect()
    }

    fn import_log(
        &self,
        world: &str,
        entries: &[HistoryEntry],
        facts: &[FactRow],
    ) -> Result<(), PalaceError> {
        let mut conn = self.lock()?;
        with_immediate(&mut conn, |tx| {
            let count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM log WHERE world = ?1",
                    [world],
                    |row| row.get(0),
                )
                .map_err(map)?;
            if count != 0 {
                return Err(PalaceError::ImportNotEmpty);
            }
            for entry in entries {
                let seq = i64::try_from(entry.seq).map_err(|_| PalaceError::StoreUnavailable)?;
                let target_seq = entry
                    .target_seq
                    .map(|seq| i64::try_from(seq).map_err(|_| PalaceError::StoreUnavailable))
                    .transpose()?;
                let recorded_at =
                    i64::try_from(entry.recorded_at).map_err(|_| PalaceError::StoreUnavailable)?;
                let op = match entry.op {
                    Op::Assert => "assert",
                    Op::Invalidate => "invalidate",
                    Op::Revert => "revert",
                };
                tx.execute(
                    IMPORT_LOG,
                    params![
                        world,
                        seq,
                        op,
                        target_seq,
                        entry.observer,
                        entry.subject,
                        entry.key,
                        entry.at.to_bytes(),
                        entry.payload,
                        recorded_at,
                    ],
                )
                .map_err(map)?;
            }
            for fact in facts {
                let fact_id =
                    i64::try_from(fact.fact_id).map_err(|_| PalaceError::StoreUnavailable)?;
                tx.execute(
                    INSERT_FACT,
                    params![
                        world,
                        fact_id,
                        fact.observer,
                        fact.subject,
                        fact.key,
                        fact.valid_from.to_bytes(),
                        fact.valid_to.as_ref().map(Position::to_bytes),
                        fact.payload,
                    ],
                )
                .map_err(map)?;
            }
            if let Some(last) = entries.last() {
                let head = i64::try_from(last.seq).map_err(|_| PalaceError::StoreUnavailable)?;
                tx.execute(UPSERT_WORLD, params![world, head])
                    .map_err(map)?;
            }
            Ok(())
        })
    }

    fn assert(&self, request: &AssertRequest) -> Result<AssertResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        require_non_empty("subject", &request.subject)?;
        request
            .key
            .as_deref()
            .map_or(Ok(()), |key| require_non_empty("key", key))?;
        let mut conn = self.lock()?;
        with_immediate(&mut conn, |tx| insert_assert(tx, request))
    }

    fn invalidate(&self, request: &InvalidateRequest) -> Result<InvalidateResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        let mut conn = self.lock()?;
        with_immediate(&mut conn, |tx| insert_invalidate(tx, request))
    }

    fn revert(&self, request: &RevertRequest) -> Result<RevertResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        let mut conn = self.lock()?;
        with_immediate(&mut conn, |tx| insert_revert(tx, request))
    }

    fn recall(&self, request: &RecallRequest) -> Result<RecallResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        require_non_empty("subject", &request.subject)?;
        let mut conn = self.lock()?;
        with_deferred(&mut conn, |tx| recall_in(tx, request))
    }

    fn recall_all(&self, request: &RecallAllRequest) -> Result<RecallAllResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        let mut conn = self.lock()?;
        with_deferred(&mut conn, |tx| recall_all_in(tx, request))
    }

    fn history(&self, request: &HistoryRequest) -> Result<HistoryResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        require_non_empty("subject", &request.subject)?;
        let mut conn = self.lock()?;
        with_deferred(&mut conn, |tx| history_in(tx, request))
    }

    fn worlds_rows(&self, world: &str) -> Result<i64, PalaceError> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT COUNT(*) FROM worlds WHERE world = ?1",
            [world],
            |row| row.get(0),
        )
        .map_err(map)
    }

    fn fact_rows(&self, world: &str) -> Result<Vec<FactRow>, PalaceError> {
        let mut conn = self.lock()?;
        with_deferred(&mut conn, |tx| fact_rows_in(tx, world))
    }

    fn overwrite_fact_payload(
        &self,
        world: &str,
        fact_id: u64,
        payload: &[u8],
    ) -> Result<(), PalaceError> {
        let fact_id = i64::try_from(fact_id).map_err(|_| PalaceError::StoreUnavailable)?;
        let mut conn = self.lock()?;
        with_immediate(&mut conn, |tx| {
            let changed = tx
                .execute(OVERWRITE_FACT_PAYLOAD, params![payload, world, fact_id])
                .map_err(map)?;
            if changed != 1 {
                return Err(PalaceError::StoreUnavailable);
            }
            Ok(())
        })
    }
}

fn end_tx<T>(tx: Transaction<'_>, result: Result<T, PalaceError>) -> Result<T, PalaceError> {
    match result {
        Ok(value) => {
            tx.commit().map_err(map)?;
            Ok(value)
        }
        Err(error) => {
            tx.rollback().map_err(map)?;
            Err(error)
        }
    }
}

fn with_immediate<T>(
    conn: &mut Connection,
    body: impl FnOnce(&Connection) -> Result<T, PalaceError>,
) -> Result<T, PalaceError> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map)?;
    let result = body(&tx);
    end_tx(tx, result)
}

fn with_deferred<T>(
    conn: &mut Connection,
    body: impl FnOnce(&Connection) -> Result<T, PalaceError>,
) -> Result<T, PalaceError> {
    let tx = conn.transaction().map_err(map)?;
    let result = body(&tx);
    end_tx(tx, result)
}

fn head_seq(conn: &Connection, world: &str) -> Result<i64, PalaceError> {
    let head = conn
        .query_row(
            "SELECT head_seq FROM worlds WHERE world = ?1",
            [world],
            |row| row.get(0),
        )
        .optional()
        .map_err(map)?;
    match head {
        None => Ok(0),
        Some(head) if head >= 0 => Ok(head),
        Some(_) => Err(PalaceError::StoreUnavailable),
    }
}

fn u64_from_i64(value: i64) -> Result<u64, PalaceError> {
    u64::try_from(value).map_err(|_| PalaceError::StoreUnavailable)
}

fn insert_assert(conn: &Connection, request: &AssertRequest) -> Result<AssertResult, PalaceError> {
    let keyed = match &request.key {
        None => None,
        Some(key) => Some(keyed_plan(conn, request, key)?),
    };
    let head = head_seq(conn, &request.world)?;
    let new_seq = head.checked_add(1).ok_or(PalaceError::StoreUnavailable)?;
    let recorded_at = recorded_at_millis()?;
    let at = request.at.to_bytes();
    conn.execute(
        INSERT_LOG,
        params![
            request.world,
            new_seq,
            request.observer,
            request.subject,
            request.key,
            at,
            request.payload,
            recorded_at,
        ],
    )
    .map_err(map)?;
    let valid_to = keyed
        .as_ref()
        .and_then(|plan| plan.valid_to.as_ref().map(Position::to_bytes));
    conn.execute(
        INSERT_FACT,
        params![
            request.world,
            new_seq,
            request.observer,
            request.subject,
            request.key,
            at,
            valid_to,
            request.payload,
        ],
    )
    .map_err(map)?;
    if let Some(fact_id) = keyed.and_then(|plan| plan.close) {
        let fact_id = i64::try_from(fact_id).map_err(|_| PalaceError::StoreUnavailable)?;
        let changed = conn
            .execute(CLOSE_FACT, params![at, request.world, fact_id])
            .map_err(map)?;
        if changed != 1 {
            return Err(PalaceError::StoreUnavailable);
        }
    }
    conn.execute(UPSERT_WORLD, params![request.world, new_seq])
        .map_err(map)?;
    let seq = u64_from_i64(new_seq)?;
    Ok(AssertResult { fact_id: seq, seq })
}

struct LoadedFact {
    valid_from: Vec<u8>,
    valid_to: Option<Vec<u8>>,
    observer: String,
    subject: String,
    key: Option<String>,
}

fn insert_invalidate(
    conn: &Connection,
    request: &InvalidateRequest,
) -> Result<InvalidateResult, PalaceError> {
    let fact_id = i64::try_from(request.fact_id).map_err(|_| PalaceError::StoreUnavailable)?;
    let row = conn
        .query_row(LOAD_FACT, params![request.world, fact_id], |row| {
            Ok(LoadedFact {
                valid_from: row.get(0)?,
                valid_to: row.get(1)?,
                observer: row.get(2)?,
                subject: row.get(3)?,
                key: row.get(4)?,
            })
        })
        .optional()
        .map_err(map)?;
    let range = match &row {
        None => None,
        Some(row) => Some(HeldRange {
            valid_from: stored_position(&row.valid_from)?,
            valid_to: row.valid_to.as_deref().map(stored_position).transpose()?,
        }),
    };
    plan_invalidate(range.as_ref(), &request.at)?;
    let Some(row) = row else {
        return Err(PalaceError::FactNotFound);
    };

    let head = head_seq(conn, &request.world)?;
    let new_seq = head.checked_add(1).ok_or(PalaceError::StoreUnavailable)?;
    let recorded_at = recorded_at_millis()?;
    let at = request.at.to_bytes();
    // Empty blob, not NULL: history decodes `payload` into `Vec<u8>`.
    let payload: Vec<u8> = Vec::new();
    conn.execute(
        INSERT_INVALIDATE,
        params![
            request.world,
            new_seq,
            fact_id,
            row.observer,
            row.subject,
            row.key,
            at,
            payload,
            recorded_at,
        ],
    )
    .map_err(map)?;
    let changed = conn
        .execute(CLOSE_FACT, params![at, request.world, fact_id])
        .map_err(map)?;
    if changed != 1 {
        return Err(PalaceError::StoreUnavailable);
    }
    conn.execute(UPSERT_WORLD, params![request.world, new_seq])
        .map_err(map)?;
    let seq = u64_from_i64(new_seq)?;
    Ok(InvalidateResult { seq })
}

struct RevertTarget {
    observer: String,
    subject: String,
    key: Option<String>,
    at: Position,
}

fn insert_revert(conn: &Connection, request: &RevertRequest) -> Result<RevertResult, PalaceError> {
    let seq = i64::try_from(request.seq).map_err(|_| PalaceError::StoreUnavailable)?;
    let target = load_revert_target(conn, &request.world, seq)?;
    let head = head_seq(conn, &request.world)?;
    // The row exists, so a seq past `worlds.head_seq` means the log and worlds disagree.
    if seq > head {
        return Err(PalaceError::StoreUnavailable);
    }

    let mut entries = load_pair_log(
        conn,
        &request.world,
        &target.observer,
        &target.subject,
        head,
    )?;
    let inactive = inactive_seqs(&entries).map_err(|_| PalaceError::StoreUnavailable)?;
    if inactive.contains(&request.seq) {
        return Err(PalaceError::RevertTargetInactive);
    }

    let new_seq = head.checked_add(1).ok_or(PalaceError::StoreUnavailable)?;
    let new_seq_u64 = u64_from_i64(new_seq)?;
    entries.push(LogEntry {
        seq: new_seq_u64,
        op: Op::Revert,
        target_seq: Some(request.seq),
        key: target.key.clone(),
        at: target.at.clone(),
        payload: Vec::new(),
    });
    let facts = match replay_pair(&entries) {
        Ok(facts) => facts,
        Err(ReplayError::Conflict) => return Err(PalaceError::RevertConflict),
        Err(ReplayError::Unavailable) => return Err(PalaceError::StoreUnavailable),
    };

    let recorded_at = recorded_at_millis()?;
    let at = target.at.to_bytes();
    // Empty blob, not NULL: history decodes `payload` into `Vec<u8>`.
    let payload: Vec<u8> = Vec::new();
    conn.execute(
        INSERT_REVERT,
        params![
            request.world,
            new_seq,
            seq,
            target.observer,
            target.subject,
            target.key,
            at,
            payload,
            recorded_at,
        ],
    )
    .map_err(map)?;
    conn.execute(
        DELETE_PAIR_FACTS,
        params![request.world, target.observer, target.subject],
    )
    .map_err(map)?;
    for fact in facts {
        let fact_id = i64::try_from(fact.id).map_err(|_| PalaceError::StoreUnavailable)?;
        let valid_from = fact.valid_from.to_bytes();
        let valid_to = fact.valid_to.as_ref().map(Position::to_bytes);
        conn.execute(
            INSERT_FACT,
            params![
                request.world,
                fact_id,
                target.observer,
                target.subject,
                fact.key,
                valid_from,
                valid_to,
                fact.payload,
            ],
        )
        .map_err(map)?;
    }
    conn.execute(UPSERT_WORLD, params![request.world, new_seq])
        .map_err(map)?;
    Ok(RevertResult { seq: new_seq_u64 })
}

fn load_revert_target(
    conn: &Connection,
    world: &str,
    seq: i64,
) -> Result<RevertTarget, PalaceError> {
    let row = conn
        .query_row(LOAD_REVERT_TARGET, params![world, seq], |row| {
            Ok((
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<Vec<u8>>>(5)?,
            ))
        })
        .optional()
        .map_err(map)?;
    let Some((observer, subject, key, at)) = row else {
        return Err(PalaceError::RevertTargetMissing);
    };
    let Some(observer) = observer.filter(|value| !value.is_empty()) else {
        return Err(PalaceError::StoreUnavailable);
    };
    let Some(subject) = subject.filter(|value| !value.is_empty()) else {
        return Err(PalaceError::StoreUnavailable);
    };
    if key.as_deref().is_some_and(str::is_empty) {
        return Err(PalaceError::StoreUnavailable);
    }
    let Some(at) = at else {
        return Err(PalaceError::StoreUnavailable);
    };
    Ok(RevertTarget {
        observer,
        subject,
        key,
        at: stored_position(&at)?,
    })
}

fn load_pair_log(
    conn: &Connection,
    world: &str,
    observer: &str,
    subject: &str,
    head: i64,
) -> Result<Vec<LogEntry>, PalaceError> {
    let mut stmt = conn.prepare(LOAD_PAIR_LOG).map_err(map)?;
    let rows = stmt
        .query_map(params![world, observer, subject, head], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Vec<u8>>(4)?,
                row.get::<_, Vec<u8>>(5)?,
            ))
        })
        .map_err(map)?;
    collect_query(rows)?
        .into_iter()
        .map(|(seq, op, target_seq, key, at, payload)| {
            if key.as_deref().is_some_and(str::is_empty) {
                return Err(PalaceError::StoreUnavailable);
            }
            Ok(LogEntry {
                seq: u64_from_i64(seq)?,
                op: parse_op(&op)?,
                target_seq: target_seq.map(u64_from_i64).transpose()?,
                key,
                at: stored_position(&at)?,
                payload,
            })
        })
        .collect()
}

fn load_observer_log(
    conn: &Connection,
    world: &str,
    observer: &str,
    seq: i64,
) -> Result<Vec<(String, LogEntry)>, PalaceError> {
    let mut stmt = conn.prepare(LOAD_OBSERVER_LOG).map_err(map)?;
    let rows = stmt
        .query_map(params![world, observer, seq], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<Vec<u8>>>(5)?,
                row.get::<_, Option<Vec<u8>>>(6)?,
            ))
        })
        .map_err(map)?;
    collect_query(rows)?
        .into_iter()
        .map(|(subject, seq, op, target_seq, key, at, payload)| {
            let Some(subject) = subject.filter(|value| !value.is_empty()) else {
                return Err(PalaceError::StoreUnavailable);
            };
            let Some(at) = at else {
                return Err(PalaceError::StoreUnavailable);
            };
            let Some(payload) = payload else {
                return Err(PalaceError::StoreUnavailable);
            };
            if key.as_deref().is_some_and(str::is_empty) {
                return Err(PalaceError::StoreUnavailable);
            }
            Ok((
                subject,
                LogEntry {
                    seq: u64_from_i64(seq)?,
                    op: parse_op(&op)?,
                    target_seq: target_seq.map(u64_from_i64).transpose()?,
                    key,
                    at: stored_position(&at)?,
                    payload,
                },
            ))
        })
        .collect()
}

fn replay_for_read(entries: &[LogEntry]) -> Result<Vec<ReplayedFact>, PalaceError> {
    match replay_pair(entries) {
        Ok(facts) => Ok(facts),
        Err(ReplayError::Conflict | ReplayError::Unavailable) => Err(PalaceError::StoreUnavailable),
    }
}

fn previous_and_earlier(
    fact: &ReplayedFact,
    slots: &HashMap<String, Vec<Fact>>,
    at: &Position,
    with_previous: bool,
) -> (Option<u64>, Option<Vec<Fact>>) {
    let Some(key) = fact.key.as_deref() else {
        let earlier = if with_previous {
            Some(Vec::new())
        } else {
            None
        };
        return (None, earlier);
    };
    let slot = slots.get(key).map(Vec::as_slice).unwrap_or(&[]);
    let previous = previous_id(slot, &fact.valid_from);
    let earlier = if with_previous {
        Some(earlier_for(slot, &fact.valid_from, at))
    } else {
        None
    };
    (previous, earlier)
}

fn memories_from_replay(
    subject: &str,
    facts: &[ReplayedFact],
    at: &Position,
    with_previous: bool,
) -> Vec<Memory> {
    let mut slots: HashMap<String, Vec<Fact>> = HashMap::new();
    for fact in facts {
        if let Some(key) = &fact.key {
            slots.entry(key.clone()).or_default().push(Fact {
                id: fact.id,
                key: Some(key.clone()),
                payload: fact.payload.clone(),
                valid_from: fact.valid_from.clone(),
                valid_to: fact.valid_to.clone(),
            });
        }
    }
    let mut memories: Vec<Memory> = facts
        .iter()
        .filter(|fact| held_at(&fact.valid_from, &fact.valid_to, at))
        .map(|fact| {
            let (previous, earlier) = previous_and_earlier(fact, &slots, at, with_previous);
            Memory {
                id: fact.id,
                subject: subject.to_string(),
                key: fact.key.clone(),
                timeline: "main".to_string(),
                payload: fact.payload.clone(),
                valid_from: fact.valid_from.clone(),
                valid_to: fact.valid_to.clone(),
                previous,
                earlier,
            }
        })
        .collect();
    memories.sort_by(|left, right| {
        left.valid_from
            .cmp(&right.valid_from)
            .then(left.id.cmp(&right.id))
    });
    memories
}

fn recall_replayed(
    conn: &Connection,
    request: &RecallRequest,
    n: u64,
) -> Result<Vec<Memory>, PalaceError> {
    let seq = i64::try_from(n).map_err(|_| PalaceError::StoreUnavailable)?;
    let entries = load_pair_log(
        conn,
        &request.world,
        &request.observer,
        &request.subject,
        seq,
    )?;
    let facts = replay_for_read(&entries)?;
    Ok(memories_from_replay(
        &request.subject,
        &facts,
        &request.at,
        request.with_previous,
    ))
}

fn recall_all_replayed(
    conn: &Connection,
    request: &RecallAllRequest,
    n: u64,
) -> Result<Vec<Memory>, PalaceError> {
    let seq = i64::try_from(n).map_err(|_| PalaceError::StoreUnavailable)?;
    let rows = load_observer_log(conn, &request.world, &request.observer, seq)?;
    let mut groups: HashMap<String, Vec<LogEntry>> = HashMap::new();
    for (subject, entry) in rows {
        groups.entry(subject).or_default().push(entry);
    }
    let mut memories = Vec::new();
    for (subject, entries) in groups {
        let facts = replay_for_read(&entries)?;
        memories.extend(memories_from_replay(&subject, &facts, &request.at, false));
    }
    memories.sort_by(|left, right| {
        left.subject
            .cmp(&right.subject)
            .then(left.valid_from.cmp(&right.valid_from))
            .then(left.id.cmp(&right.id))
    });
    Ok(memories)
}

fn keyed_plan(
    conn: &Connection,
    request: &AssertRequest,
    key: &str,
) -> Result<KeyedAssertPlan, PalaceError> {
    let mut stmt = conn.prepare(LOAD_SLOT).map_err(map)?;
    let rows = stmt
        .query_map(
            params![request.world, request.observer, request.subject, key],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, Option<Vec<u8>>>(2)?,
                ))
            },
        )
        .map_err(map)?;
    let mut slot = Vec::new();
    for row in rows {
        let (fact_id, valid_from, valid_to) = row.map_err(map)?;
        slot.push(SlotFact {
            fact_id: u64_from_i64(fact_id)?,
            valid_from: stored_position(&valid_from)?,
            valid_to: valid_to.as_deref().map(stored_position).transpose()?,
        });
    }
    plan_keyed_assert(&slot, &request.at)
}

struct StoredFact {
    fact_id: i64,
    subject: String,
    key: Option<String>,
    timeline: String,
    payload: Vec<u8>,
    valid_from: Vec<u8>,
    valid_to: Option<Vec<u8>>,
    previous: Option<i64>,
}

fn stored_position(bytes: &[u8]) -> Result<Position, PalaceError> {
    Position::from_bytes(bytes).map_err(|_| PalaceError::StoreUnavailable)
}

fn memory_from_fact(row: StoredFact) -> Result<Memory, PalaceError> {
    Ok(Memory {
        id: u64_from_i64(row.fact_id)?,
        subject: row.subject,
        key: row.key,
        timeline: row.timeline,
        payload: row.payload,
        valid_from: stored_position(&row.valid_from)?,
        valid_to: row.valid_to.as_deref().map(stored_position).transpose()?,
        previous: row.previous.map(u64_from_i64).transpose()?,
        earlier: None,
    })
}

fn collect_query<T>(
    rows: impl Iterator<Item = rusqlite::Result<T>>,
) -> Result<Vec<T>, PalaceError> {
    rows.collect::<Result<Vec<_>, _>>().map_err(map)
}

fn attach_earlier(
    conn: &Connection,
    request: &RecallRequest,
    memories: &mut [Memory],
) -> Result<(), PalaceError> {
    let mut stmt = conn.prepare(EARLIER_QUERY).map_err(map)?;
    let at = request.at.to_bytes();
    let rows = stmt
        .query_map(
            params![request.world, request.observer, request.subject, at],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                    row.get::<_, Option<Vec<u8>>>(4)?,
                ))
            },
        )
        .map_err(map)?;
    let mut groups: HashMap<String, Vec<Fact>> = HashMap::new();
    for row in rows {
        let (fact_id, key, payload, valid_from, valid_to) = row.map_err(map)?;
        let fact = Fact {
            id: u64_from_i64(fact_id)?,
            key: Some(key.clone()),
            payload,
            valid_from: stored_position(&valid_from)?,
            valid_to: valid_to.as_deref().map(stored_position).transpose()?,
        };
        groups.entry(key).or_default().push(fact);
    }
    for memory in memories {
        let earlier = match memory.key.as_deref() {
            None => Vec::new(),
            Some(key) => earlier_for(
                groups.get(key).map(Vec::as_slice).unwrap_or(&[]),
                &memory.valid_from,
                &request.at,
            ),
        };
        memory.earlier = Some(earlier);
    }
    Ok(())
}

// `n` is compared as `u64`, so a value above `i64::MAX` and above the head is
// `SeqOutOfRange`. `Some(0)` skips the facts and log queries. `Some(n)` below
// the head returns that `n` so the caller replays; `None` and `n == head`
// return the head and read `facts`.
fn resolve_as_of(requested: Option<u64>, head: u64) -> Result<u64, PalaceError> {
    match requested {
        Some(n) if n > head => Err(PalaceError::SeqOutOfRange),
        Some(0) => Ok(0),
        Some(n) => Ok(n),
        None => Ok(head),
    }
}

fn recall_in(conn: &Connection, request: &RecallRequest) -> Result<RecallResult, PalaceError> {
    let head = u64_from_i64(head_seq(conn, &request.world)?)?;
    let as_of = resolve_as_of(request.as_of_seq, head)?;
    let memories = if as_of == 0 {
        Vec::new()
    } else if request.as_of_seq.is_some_and(|n| n < head) {
        recall_replayed(conn, request, as_of)?
    } else {
        let mut stmt = conn.prepare(RECALL_QUERY).map_err(map)?;
        let at = request.at.to_bytes();
        let rows = stmt
            .query_map(
                params![request.world, request.observer, request.subject, at, at],
                |row| {
                    Ok(StoredFact {
                        fact_id: row.get(0)?,
                        subject: request.subject.clone(),
                        key: row.get(1)?,
                        timeline: row.get(2)?,
                        payload: row.get(3)?,
                        valid_from: row.get(4)?,
                        valid_to: row.get(5)?,
                        previous: row.get(6)?,
                    })
                },
            )
            .map_err(map)?;
        let mut memories = collect_query(rows)?
            .into_iter()
            .map(memory_from_fact)
            .collect::<Result<Vec<_>, _>>()?;
        if request.with_previous {
            attach_earlier(conn, request, &mut memories)?;
        }
        memories
    };
    Ok(RecallResult {
        world: request.world.clone(),
        observer: request.observer.clone(),
        subject: request.subject.clone(),
        timeline: "main".to_string(),
        at: request.at.clone(),
        as_of_seq: as_of,
        memories,
    })
}

fn recall_all_in(
    conn: &Connection,
    request: &RecallAllRequest,
) -> Result<RecallAllResult, PalaceError> {
    let head = u64_from_i64(head_seq(conn, &request.world)?)?;
    let as_of = resolve_as_of(request.as_of_seq, head)?;
    let memories = if as_of == 0 {
        Vec::new()
    } else if request.as_of_seq.is_some_and(|n| n < head) {
        recall_all_replayed(conn, request, as_of)?
    } else {
        let mut stmt = conn.prepare(RECALL_ALL_QUERY).map_err(map)?;
        let at = request.at.to_bytes();
        let rows = stmt
            .query_map(params![request.world, request.observer, at, at], |row| {
                Ok(StoredFact {
                    fact_id: row.get(0)?,
                    subject: row.get(1)?,
                    key: row.get(2)?,
                    timeline: row.get(3)?,
                    payload: row.get(4)?,
                    valid_from: row.get(5)?,
                    valid_to: row.get(6)?,
                    previous: row.get(7)?,
                })
            })
            .map_err(map)?;
        collect_query(rows)?
            .into_iter()
            .map(memory_from_fact)
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(RecallAllResult {
        world: request.world.clone(),
        observer: request.observer.clone(),
        timeline: "main".to_string(),
        at: request.at.clone(),
        as_of_seq: as_of,
        memories,
    })
}

struct StoredFactRow {
    fact_id: i64,
    observer: String,
    subject: String,
    key: Option<String>,
    timeline: String,
    payload: Vec<u8>,
    valid_from: Vec<u8>,
    valid_to: Option<Vec<u8>>,
}

fn fact_rows_in(conn: &Connection, world: &str) -> Result<Vec<FactRow>, PalaceError> {
    let mut stmt = conn.prepare(FACT_ROWS_QUERY).map_err(map)?;
    let rows = stmt
        .query_map(params![world], |row| {
            Ok(StoredFactRow {
                fact_id: row.get(0)?,
                observer: row.get(1)?,
                subject: row.get(2)?,
                key: row.get(3)?,
                timeline: row.get(4)?,
                payload: row.get(5)?,
                valid_from: row.get(6)?,
                valid_to: row.get(7)?,
            })
        })
        .map_err(map)?;
    collect_query(rows)?
        .into_iter()
        .map(fact_row_from)
        .collect()
}

fn fact_row_from(row: StoredFactRow) -> Result<FactRow, PalaceError> {
    Ok(FactRow {
        fact_id: u64_from_i64(row.fact_id)?,
        observer: row.observer,
        subject: row.subject,
        key: row.key,
        timeline: row.timeline,
        payload: row.payload,
        valid_from: stored_position(&row.valid_from)?,
        valid_to: row.valid_to.as_deref().map(stored_position).transpose()?,
    })
}

struct StoredEntry {
    seq: i64,
    op: String,
    target_seq: Option<i64>,
    timeline: String,
    observer: String,
    subject: String,
    key: Option<String>,
    at: Vec<u8>,
    payload: Vec<u8>,
    recorded_at: i64,
}

fn parse_op(text: &str) -> Result<Op, PalaceError> {
    match text {
        "assert" => Ok(Op::Assert),
        "invalidate" => Ok(Op::Invalidate),
        "revert" => Ok(Op::Revert),
        _ => Err(PalaceError::StoreUnavailable),
    }
}

fn entry_from(row: StoredEntry) -> Result<HistoryEntry, PalaceError> {
    Ok(HistoryEntry {
        seq: u64_from_i64(row.seq)?,
        op: parse_op(&row.op)?,
        target_seq: row.target_seq.map(u64_from_i64).transpose()?,
        timeline: row.timeline,
        observer: row.observer,
        subject: row.subject,
        key: row.key,
        at: stored_position(&row.at)?,
        payload: row.payload,
        recorded_at: u64_from_i64(row.recorded_at)?,
    })
}

fn history_in(conn: &Connection, request: &HistoryRequest) -> Result<HistoryResult, PalaceError> {
    let head = head_seq(conn, &request.world)?;
    let entries = if head == 0 {
        Vec::new()
    } else {
        let mut stmt = conn.prepare(HISTORY_QUERY).map_err(map)?;
        let rows = stmt
            .query_map(
                params![request.world, request.observer, request.subject],
                |row| {
                    Ok(StoredEntry {
                        seq: row.get(0)?,
                        op: row.get(1)?,
                        target_seq: row.get(2)?,
                        timeline: row.get(3)?,
                        observer: row.get(4)?,
                        subject: row.get(5)?,
                        key: row.get(6)?,
                        at: row.get(7)?,
                        payload: row.get(8)?,
                        recorded_at: row.get(9)?,
                    })
                },
            )
            .map_err(map)?;
        collect_query(rows)?
            .into_iter()
            .map(entry_from)
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(HistoryResult {
        world: request.world.clone(),
        observer: request.observer.clone(),
        subject: request.subject.clone(),
        as_of_seq: u64_from_i64(head)?,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::{Backend, RECALL_QUERY, open_backend};
    use crate::{
        AssertRequest, FactRow, HistoryEntry, Op, Palace, PalaceError, Position, RecallAllRequest,
        RecallRequest, RecallResult,
    };

    #[test]
    fn import_log_writes_entries_facts_and_head() {
        let dir = tempfile::tempdir().unwrap();
        let backend = open_backend(&dir.path().join("store.sqlite3")).unwrap();
        let at = Position::from_slice(&[3, 5]);
        let first = HistoryEntry {
            seq: 1,
            op: Op::Assert,
            target_seq: None,
            timeline: "main".into(),
            observer: "observer".into(),
            subject: "subject".into(),
            key: Some("slot".into()),
            at: at.clone(),
            payload: b"data".to_vec(),
            recorded_at: 123456,
        };
        let second = HistoryEntry {
            seq: 2,
            observer: "another-observer".into(),
            subject: "another-subject".into(),
            recorded_at: 123457,
            ..first.clone()
        };
        let entries = vec![first, second];
        let first_fact = FactRow {
            fact_id: 1,
            observer: "observer".into(),
            subject: "subject".into(),
            key: Some("slot".into()),
            timeline: "main".into(),
            payload: b"data".to_vec(),
            valid_from: at,
            valid_to: None,
        };
        let second_fact = FactRow {
            fact_id: 2,
            observer: "another-observer".into(),
            subject: "another-subject".into(),
            ..first_fact.clone()
        };
        let facts = vec![first_fact, second_fact];

        backend.import_log("destination", &entries, &facts).unwrap();
        assert_eq!(backend.read_log("destination").unwrap(), entries);
        assert_eq!(backend.fact_rows("destination").unwrap(), facts);
        assert_eq!(
            super::head_seq(&backend.lock().unwrap(), "destination").unwrap(),
            2
        );
        assert_eq!(backend.read_log("other").unwrap(), Vec::new());
    }

    #[test]
    fn import_log_rolls_back_after_conversion_failure() {
        let dir = tempfile::tempdir().unwrap();
        let backend = open_backend(&dir.path().join("store.sqlite3")).unwrap();
        let first = HistoryEntry {
            seq: 1,
            op: Op::Assert,
            target_seq: None,
            timeline: "main".into(),
            observer: "o".into(),
            subject: "s".into(),
            key: None,
            at: Position::from_slice(&[1]),
            payload: b"data".to_vec(),
            recorded_at: 99,
        };
        let second = HistoryEntry {
            seq: 2,
            recorded_at: u64::MAX,
            ..first.clone()
        };
        assert_eq!(
            backend.import_log("destination", &[first, second], &[]),
            Err(PalaceError::StoreUnavailable)
        );
        assert!(backend.read_log("destination").unwrap().is_empty());
        assert_eq!(backend.worlds_rows("destination").unwrap(), 0);
    }

    #[test]
    fn import_log_rejects_non_empty_world_without_changes() {
        let dir = tempfile::tempdir().unwrap();
        let backend = open_backend(&dir.path().join("store.sqlite3")).unwrap();
        let entry = HistoryEntry {
            seq: 1,
            op: Op::Assert,
            target_seq: None,
            timeline: "main".into(),
            observer: "o".into(),
            subject: "s".into(),
            key: None,
            at: Position::from_slice(&[1]),
            payload: b"original".to_vec(),
            recorded_at: 99,
        };
        backend
            .import_log("destination", &[entry.clone()], &[])
            .unwrap();
        assert_eq!(
            backend.import_log("destination", &[], &[]),
            Err(PalaceError::ImportNotEmpty)
        );
        assert_eq!(backend.read_log("destination").unwrap(), vec![entry]);
        assert_eq!(
            super::head_seq(&backend.lock().unwrap(), "destination").unwrap(),
            1
        );
    }

    #[test]
    fn empty_import_and_read_do_not_create_world() {
        let dir = tempfile::tempdir().unwrap();
        let backend = open_backend(&dir.path().join("store.sqlite3")).unwrap();
        assert!(backend.read_log("destination").unwrap().is_empty());
        backend.import_log("destination", &[], &[]).unwrap();
        assert_eq!(backend.worlds_rows("destination").unwrap(), 0);
        assert!(backend.read_log("destination").unwrap().is_empty());
    }

    fn recall_at(palace: &Palace, at: &[i64]) -> RecallResult {
        palace
            .recall(RecallRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                at: Position::from_slice(at),
                with_previous: false,
                as_of_seq: None,
            })
            .unwrap()
    }

    #[test]
    fn recall_respects_half_open_valid_to() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        palace
            .assert(AssertRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: Position::from_slice(&[1]),
                payload: b"held".to_vec(),
            })
            .unwrap();

        let valid_to = Position::from_slice(&[5]);
        let conn = rusqlite::Connection::open(&path).unwrap();
        let updated = conn
            .execute(
                "UPDATE facts SET valid_to = ?1 WHERE world = ?2 AND fact_id = 1",
                rusqlite::params![valid_to.to_bytes(), "wheel-of-time"],
            )
            .unwrap();
        assert_eq!(updated, 1);
        drop(conn);

        let held = recall_at(&palace, &[4]);
        assert_eq!(held.memories.len(), 1);
        assert_eq!(held.memories[0].id, 1);
        assert_eq!(held.memories[0].payload, b"held");
        assert_eq!(held.memories[0].valid_from, Position::from_slice(&[1]));
        assert_eq!(held.memories[0].valid_to, Some(valid_to));
        assert!(recall_at(&palace, &[5]).memories.is_empty());
        assert!(recall_at(&palace, &[6]).memories.is_empty());
    }

    #[test]
    fn recall_maps_corrupt_valid_from_to_store_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        palace
            .assert(AssertRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: Position::from_slice(&[1]),
                payload: b"held".to_vec(),
            })
            .unwrap();

        let conn = rusqlite::Connection::open(&path).unwrap();
        let updated = conn
            .execute(
                "UPDATE facts SET valid_from = ?1 WHERE world = ?2 AND fact_id = 1",
                rusqlite::params![vec![1_u8, 2, 3], "wheel-of-time"],
            )
            .unwrap();
        assert_eq!(updated, 1);
        drop(conn);

        let error = palace
            .recall(RecallRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                at: Position::from_slice(&[1]),
                with_previous: false,
                as_of_seq: None,
            })
            .unwrap_err();
        assert_eq!(error, PalaceError::StoreUnavailable);
    }

    fn assert_unkeyed(palace: &Palace, subject: &str, at: i64, payload: &str) {
        palace
            .assert(AssertRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: subject.to_string(),
                key: None,
                at: Position::from_slice(&[at]),
                payload: payload.as_bytes().to_vec(),
            })
            .unwrap();
    }

    #[test]
    fn historical_recall_all_matches_recorded_facts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        for (subject, at, payload) in [
            ("moiraine", 3, "m3"),
            ("lan", 2, "l2"),
            ("lan", 1, "l1"),
            ("lan", 1, "l1b"),
            ("alanna", 4, "a4"),
        ] {
            assert_unkeyed(&palace, subject, at, payload);
        }
        let recorded = palace
            .recall_all(RecallAllRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                at: Position::from_slice(&[4]),
                as_of_seq: None,
            })
            .unwrap();
        assert_unkeyed(&palace, "moiraine", 9, "later");

        let historical = palace
            .recall_all(RecallAllRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                at: Position::from_slice(&[4]),
                as_of_seq: Some(recorded.as_of_seq),
            })
            .unwrap();
        assert_eq!(historical, recorded);
    }

    #[test]
    fn historical_recall_maps_replay_conflict_to_store_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        for at in 1..=3 {
            assert_unkeyed(&palace, "moiraine", at, "x");
        }
        let at = Position::from_slice(&[1]).to_bytes();
        let conn = rusqlite::Connection::open(&path).unwrap();
        let updated = conn
            .execute(
                "UPDATE log SET key = 'trust', at = ?1 WHERE seq IN (1, 2)",
                rusqlite::params![at],
            )
            .unwrap();
        assert_eq!(updated, 2);
        drop(conn);

        let error = palace
            .recall(RecallRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                at: Position::from_slice(&[1]),
                with_previous: true,
                as_of_seq: Some(2),
            })
            .unwrap_err();
        assert_eq!(error, PalaceError::StoreUnavailable);
        assert_ne!(error, PalaceError::RevertConflict);
    }

    #[test]
    fn historical_recall_all_maps_replay_unavailable_to_store_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        for at in 1..=3 {
            assert_unkeyed(&palace, "moiraine", at, "x");
        }
        let conn = rusqlite::Connection::open(&path).unwrap();
        let updated = conn
            .execute(
                "UPDATE log SET op = 'revert', target_seq = NULL WHERE seq = 2",
                [],
            )
            .unwrap();
        assert_eq!(updated, 1);
        drop(conn);

        let error = palace
            .recall_all(RecallAllRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                at: Position::from_slice(&[1]),
                as_of_seq: Some(2),
            })
            .unwrap_err();
        assert_eq!(error, PalaceError::StoreUnavailable);
        assert_ne!(error, PalaceError::RevertConflict);
    }

    #[test]
    fn current_state_recall_uses_facts_lookup_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        for seq in 1_i64..=1000 {
            palace
                .assert(AssertRequest {
                    world: "wheel-of-time".to_string(),
                    observer: "rand".to_string(),
                    subject: "moiraine".to_string(),
                    key: None,
                    at: Position::from_slice(&[seq]),
                    payload: vec![1, 2, 3],
                })
                .unwrap();
        }

        let recalled = recall_at(&palace, &[1000]);
        assert_eq!(recalled.memories.len(), 1000);
        for (index, memory) in recalled.memories.iter().enumerate() {
            let seq = index as i64 + 1;
            assert_eq!(memory.id, seq as u64);
            assert_eq!(memory.valid_from, Position::from_slice(&[seq]));
        }

        let conn = rusqlite::Connection::open(&path).unwrap();
        let mut stmt = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {RECALL_QUERY}"))
            .unwrap();
        let at = Position::from_slice(&[1000]).to_bytes();
        let mut rows = stmt
            .query(rusqlite::params![
                "wheel-of-time",
                "rand",
                "moiraine",
                at.clone(),
                at,
            ])
            .unwrap();
        let mut plan = String::new();
        while let Some(row) = rows.next().unwrap() {
            let detail: String = row.get(3).unwrap();
            plan.push_str(&detail);
            plan.push('\n');
        }
        assert!(
            plan.contains("facts_lookup"),
            "plan should name facts_lookup: {plan}"
        );
        assert!(plan.contains("facts"), "plan should read facts: {plan}");
        assert!(!plan.contains("log"), "plan should not read log: {plan}");
    }

    #[test]
    fn busy_timeout_is_at_least_5000() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let backend = super::open_backend(&path).unwrap();
        let conn = backend.lock().unwrap();
        let timeout: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert!(timeout >= 5000, "busy_timeout {timeout} is below 5000");
    }

    #[test]
    fn assert_succeeds_after_held_immediate_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        let mut holder = rusqlite::Connection::open(&path).unwrap();
        let transaction = holder
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();

        let (sender, receiver) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let result = palace.assert(AssertRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: Position::from_slice(&[1]),
                payload: b"after-lock".to_vec(),
            });
            sender.send(result).expect("send assert result");
        });

        std::thread::sleep(std::time::Duration::from_millis(200));
        transaction.commit().unwrap();

        let result = receiver
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("assert result after the holder commits");
        worker.join().expect("assert thread");
        let asserted = match result {
            Ok(value) => value,
            Err(PalaceError::StoreUnavailable) => {
                panic!("assert returned StoreUnavailable after the holder committed")
            }
            Err(error) => panic!("assert failed: {error}"),
        };

        let palace = Palace::open_sqlite(&path).unwrap();
        let recalled = recall_at(&palace, &[1]);
        assert_eq!(recalled.memories.len(), 1);
        assert_eq!(recalled.memories[0].id, asserted.fact_id);
        assert_eq!(recalled.memories[0].payload, b"after-lock");
        assert_eq!(recalled.memories[0].valid_from, Position::from_slice(&[1]));
    }
}
