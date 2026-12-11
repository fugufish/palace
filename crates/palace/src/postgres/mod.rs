use std::collections::HashMap;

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

/// Schema creation and version checks.
pub(crate) mod schema;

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
     FROM facts AS f WHERE f.world = $1 AND f.timeline = 'main' AND f.observer = $2 AND f.subject = $3 \
     AND f.valid_from <= $4 AND (f.valid_to IS NULL OR f.valid_to > $4) ORDER BY f.valid_from, f.fact_id";

/// Current-state query executed by `recall_all` for every subject an observer holds.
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
     FROM facts AS f WHERE f.world = $1 AND f.timeline = 'main' AND f.observer = $2 \
     AND f.valid_from <= $3 AND (f.valid_to IS NULL OR f.valid_to > $3) \
     ORDER BY f.subject, f.valid_from, f.fact_id";

const EARLIER_QUERY: &str = "SELECT fact_id, key, payload, valid_from, valid_to \
     FROM facts \
     WHERE world = $1 \
       AND timeline = 'main' \
       AND observer = $2 \
       AND subject = $3 \
       AND key IS NOT NULL \
       AND valid_from < $4";

const LOAD_PAIR_LOG: &str = "SELECT seq, op, target_seq, key, at, payload \
     FROM log \
     WHERE world = $1 AND timeline = 'main' AND observer = $2 AND subject = $3 AND seq <= $4 \
     ORDER BY seq";

const LOAD_OBSERVER_LOG: &str = "SELECT subject, seq, op, target_seq, key, at, payload \
     FROM log \
     WHERE world = $1 AND timeline = 'main' AND observer = $2 AND seq <= $3 \
     ORDER BY subject, seq";

const WORLDS_ROWS_QUERY: &str = "SELECT COUNT(*) FROM worlds WHERE world = $1";

const OVERWRITE_FACT_PAYLOAD: &str =
    "UPDATE facts SET payload = $1 WHERE world = $2 AND fact_id = $3 AND timeline = 'main'";

const LOAD_WORLD_LOG: &str = "SELECT seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at \
     FROM log WHERE world = $1 ORDER BY seq";

const IMPORT_LOG_EXISTS: &str = "SELECT COUNT(*) FROM log WHERE world = $1";

const INSERT_LOG_ENTRY: &str = "INSERT INTO log (world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at) \
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)";

/// Per-address socket cap applied when `open_postgres`'s URL sets no `connect_timeout`.
pub(crate) const OPEN_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Backend over one r2d2 pool of blocking Postgres connections.
pub(crate) struct PostgresBackend {
    pool: r2d2::Pool<r2d2_postgres::PostgresConnectionManager<postgres::NoTls>>,
}

/// Maps a `postgres` or `r2d2` error to a [`PalaceError`], without the connection string or
/// any source text in the result.
pub(crate) fn map(_error: impl std::error::Error) -> PalaceError {
    PalaceError::StoreUnavailable
}

/// Opens the Postgres store at `url` and returns a store handle.
pub(crate) fn open(url: &str) -> Result<Palace, PalaceError> {
    use std::str::FromStr;

    let mut config = postgres::Config::from_str(url).map_err(map)?;
    if config.get_connect_timeout().is_none() {
        config.connect_timeout(OPEN_CONNECT_TIMEOUT);
    }

    let mut client = config.connect(postgres::NoTls).map_err(map)?;
    schema::open_or_migrate(&mut client)?;
    drop(client);

    let manager = r2d2_postgres::PostgresConnectionManager::new(config, postgres::NoTls);
    let pool = r2d2::Pool::builder()
        .max_size(8)
        .min_idle(Some(0))
        .build(manager)
        .map_err(map)?;

    Ok(Palace::from_backend(Box::new(PostgresBackend { pool })))
}

impl Backend for PostgresBackend {
    fn read_log(&self, world: &str) -> Result<Vec<HistoryEntry>, PalaceError> {
        self.read(|tx| {
            let rows = tx.query(LOAD_WORLD_LOG, &[&world]).map_err(map)?;
            rows.into_iter()
                .map(|row| {
                    let op: String = row.get(1);
                    Ok(HistoryEntry {
                        seq: positive(row.get(0))?,
                        op: parse_op(&op)?,
                        target_seq: row.get::<_, Option<i64>>(2).map(positive).transpose()?,
                        timeline: row.get(3),
                        observer: row.get(4),
                        subject: row.get(5),
                        key: row.get(6),
                        at: stored_position(&row.get::<_, Vec<u8>>(7))?,
                        payload: row.get(8),
                        recorded_at: positive(row.get(9))?,
                    })
                })
                .collect()
        })
    }

    fn import_log(
        &self,
        world: &str,
        entries: &[HistoryEntry],
        facts: &[FactRow],
    ) -> Result<(), PalaceError> {
        if entries.is_empty() {
            return self.read(|tx| {
                let count: i64 = tx
                    .query_one(IMPORT_LOG_EXISTS, &[&world])
                    .map_err(map)?
                    .get(0);
                if count > 0 {
                    Err(PalaceError::ImportNotEmpty)
                } else {
                    Ok(())
                }
            });
        }

        let mut conn = self.pool.get().map_err(map)?;
        let mut tx = conn.transaction().map_err(map)?;
        tx.execute(
            "INSERT INTO worlds (world, head_seq) VALUES ($1, 0) ON CONFLICT (world) DO NOTHING",
            &[&world],
        )
        .map_err(map)?;
        tx.query_one(
            "SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE",
            &[&world],
        )
        .map_err(map)?;
        let count: i64 = tx
            .query_one(IMPORT_LOG_EXISTS, &[&world])
            .map_err(map)?
            .get(0);
        if count > 0 {
            tx.rollback().map_err(map)?;
            return Err(PalaceError::ImportNotEmpty);
        }

        for entry in entries {
            let seq = i64::try_from(entry.seq).map_err(|_| PalaceError::StoreUnavailable)?;
            let target_seq = entry
                .target_seq
                .map(i64::try_from)
                .transpose()
                .map_err(|_| PalaceError::StoreUnavailable)?;
            let recorded_at =
                i64::try_from(entry.recorded_at).map_err(|_| PalaceError::StoreUnavailable)?;
            let at = entry.at.to_bytes();
            let op = op_name(entry.op)?;
            tx.execute(
                INSERT_LOG_ENTRY,
                &[
                    &world,
                    &seq,
                    &op,
                    &target_seq,
                    &entry.timeline,
                    &entry.observer,
                    &entry.subject,
                    &entry.key,
                    &at,
                    &entry.payload,
                    &recorded_at,
                ],
            )
            .map_err(map)?;
        }

        for fact in facts {
            let fact_id = i64::try_from(fact.fact_id).map_err(|_| PalaceError::StoreUnavailable)?;
            let valid_from = fact.valid_from.to_bytes();
            let valid_to = fact.valid_to.as_ref().map(Position::to_bytes);
            tx.execute(
                INSERT_FACT,
                &[
                    &world,
                    &fact_id,
                    &fact.observer,
                    &fact.subject,
                    &fact.key,
                    &valid_from,
                    &valid_to,
                    &fact.payload,
                ],
            )
            .map_err(map)?;
        }

        // Guarded by the `entries.is_empty()` early return above.
        let head_seq = i64::try_from(entries.last().expect("non-empty").seq)
            .map_err(|_| PalaceError::StoreUnavailable)?;
        if tx
            .execute(
                "UPDATE worlds SET head_seq = $2 WHERE world = $1",
                &[&world, &head_seq],
            )
            .map_err(map)?
            != 1
        {
            return Err(PalaceError::StoreUnavailable);
        }

        tx.commit().map_err(map)?;
        Ok(())
    }

    fn assert(&self, request: &AssertRequest) -> Result<AssertResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        require_non_empty("subject", &request.subject)?;
        request
            .key
            .as_deref()
            .map_or(Ok(()), |key| require_non_empty("key", key))?;
        self.write(&request.world, |tx, seq| insert_assert(tx, request, seq))
    }

    fn invalidate(&self, request: &InvalidateRequest) -> Result<InvalidateResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        self.write(&request.world, |tx, seq| {
            insert_invalidate(tx, request, seq)
        })
    }

    fn revert(&self, request: &RevertRequest) -> Result<RevertResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        self.write(&request.world, |tx, seq| insert_revert(tx, request, seq))
    }

    fn recall(&self, request: &RecallRequest) -> Result<RecallResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        require_non_empty("subject", &request.subject)?;
        self.read(|tx| recall_in(tx, request))
    }

    fn recall_all(&self, request: &RecallAllRequest) -> Result<RecallAllResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        self.read(|tx| recall_all_in(tx, request))
    }

    fn history(&self, request: &HistoryRequest) -> Result<HistoryResult, PalaceError> {
        require_non_empty("world", &request.world)?;
        require_non_empty("observer", &request.observer)?;
        require_non_empty("subject", &request.subject)?;
        self.read(|tx| {
            let head = head_seq(tx, &request.world)?;
            let rows = tx.query("SELECT seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at \
            FROM log WHERE world = $1 AND timeline = 'main' AND observer = $2 AND subject = $3 ORDER BY seq",
            &[&request.world, &request.observer, &request.subject]).map_err(map)?;
            let entries = rows
                .into_iter()
                .map(|row| {
                    let op: String = row.get(1);
                    Ok(HistoryEntry {
                        seq: positive(row.get(0))?,
                        op: parse_op(&op)?,
                        target_seq: row.get::<_, Option<i64>>(2).map(positive).transpose()?,
                        timeline: row.get(3),
                        observer: row.get(4),
                        subject: row.get(5),
                        key: row.get(6),
                        at: stored_position(&row.get::<_, Vec<u8>>(7))?,
                        payload: row.get(8),
                        recorded_at: positive(row.get(9))?,
                    })
                })
                .collect::<Result<Vec<_>, PalaceError>>()?;
            Ok(HistoryResult {
                world: request.world.clone(),
                observer: request.observer.clone(),
                subject: request.subject.clone(),
                as_of_seq: positive(head)?,
                entries,
            })
        })
    }

    fn worlds_rows(&self, world: &str) -> Result<i64, PalaceError> {
        let mut conn = self.pool.get().map_err(map)?;
        let count: i64 = conn
            .query_one(WORLDS_ROWS_QUERY, &[&world])
            .map_err(map)?
            .get(0);
        Ok(count)
    }

    fn fact_rows(&self, world: &str) -> Result<Vec<FactRow>, PalaceError> {
        let mut conn = self.pool.get().map_err(map)?;
        let rows = conn
            .query(
                "SELECT fact_id, observer, subject, key, timeline, payload, valid_from, valid_to \
            FROM facts WHERE world = $1 AND timeline = 'main' ORDER BY fact_id",
                &[&world],
            )
            .map_err(map)?;
        rows.into_iter()
            .map(|row| {
                Ok(FactRow {
                    fact_id: positive(row.get(0))?,
                    observer: row.get(1),
                    subject: row.get(2),
                    key: row.get(3),
                    timeline: row.get(4),
                    payload: row.get(5),
                    valid_from: stored_position(&row.get::<_, Vec<u8>>(6))?,
                    valid_to: row
                        .get::<_, Option<Vec<u8>>>(7)
                        .as_deref()
                        .map(stored_position)
                        .transpose()?,
                })
            })
            .collect()
    }

    fn overwrite_fact_payload(
        &self,
        world: &str,
        fact_id: u64,
        payload: &[u8],
    ) -> Result<(), PalaceError> {
        let fact_id = i64::try_from(fact_id).map_err(|_| PalaceError::StoreUnavailable)?;
        self.locked_write(world, |tx| {
            let changed = tx
                .execute(OVERWRITE_FACT_PAYLOAD, &[&payload, &world, &fact_id])
                .map_err(map)?;
            if changed != 1 {
                return Err(PalaceError::StoreUnavailable);
            }
            Ok(())
        })
    }
}

fn positive(value: i64) -> Result<u64, PalaceError> {
    u64::try_from(value).map_err(|_| PalaceError::StoreUnavailable)
}

fn stored_position(bytes: &[u8]) -> Result<Position, PalaceError> {
    Position::from_bytes(bytes).map_err(|_| PalaceError::StoreUnavailable)
}

fn parse_op(op: &str) -> Result<Op, PalaceError> {
    match op {
        "assert" => Ok(Op::Assert),
        "invalidate" => Ok(Op::Invalidate),
        "revert" => Ok(Op::Revert),
        _ => Err(PalaceError::StoreUnavailable),
    }
}

fn op_name(op: Op) -> Result<&'static str, PalaceError> {
    match op {
        Op::Assert => Ok("assert"),
        Op::Invalidate => Ok("invalidate"),
        Op::Revert => Ok("revert"),
    }
}

impl PostgresBackend {
    fn read<T>(
        &self,
        body: impl FnOnce(&mut postgres::Transaction<'_>) -> Result<T, PalaceError>,
    ) -> Result<T, PalaceError> {
        let mut conn = self.pool.get().map_err(map)?;
        let mut tx = conn
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(map)?;
        let result = body(&mut tx);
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

    fn write<T>(
        &self,
        world: &str,
        body: impl FnOnce(&mut postgres::Transaction<'_>, i64) -> Result<T, PalaceError>,
    ) -> Result<T, PalaceError> {
        let mut conn = self.pool.get().map_err(map)?;
        let mut tx = conn.transaction().map_err(map)?;
        tx.execute(
            "INSERT INTO worlds (world, head_seq) VALUES ($1, 0) ON CONFLICT (world) DO NOTHING",
            &[&world],
        )
        .map_err(map)?;
        let head: i64 = tx
            .query_one(
                "SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE",
                &[&world],
            )
            .map_err(map)?
            .get(0);
        let seq = head
            .checked_add(1)
            .filter(|n| *n > 0)
            .ok_or(PalaceError::StoreUnavailable)?;
        let result = body(&mut tx, seq)?;
        if tx
            .execute(
                "UPDATE worlds SET head_seq = $2 WHERE world = $1",
                &[&world, &seq],
            )
            .map_err(map)?
            != 1
        {
            return Err(PalaceError::StoreUnavailable);
        }
        tx.commit().map_err(map)?;
        Ok(result)
    }

    /// Runs `body` inside one transaction holding the existing world row's lock,
    /// without creating the world or advancing `head_seq`. A probe that mutates
    /// `facts` outside the write path still serializes with concurrent writers.
    fn locked_write<T>(
        &self,
        world: &str,
        body: impl FnOnce(&mut postgres::Transaction<'_>) -> Result<T, PalaceError>,
    ) -> Result<T, PalaceError> {
        let mut conn = self.pool.get().map_err(map)?;
        let mut tx = conn.transaction().map_err(map)?;
        tx.query_one(
            "SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE",
            &[&world],
        )
        .map_err(map)?;
        let result = body(&mut tx)?;
        tx.commit().map_err(map)?;
        Ok(result)
    }
}

const INSERT_FACT: &str = "INSERT INTO facts (world, fact_id, timeline, observer, subject, key, valid_from, valid_to, payload) \
    VALUES ($1, $2, 'main', $3, $4, $5, $6, $7, $8)";
const CLOSE_FACT: &str = "UPDATE facts SET valid_to = $1 WHERE world = $2 AND fact_id = $3";

fn keyed_plan(
    tx: &mut postgres::Transaction<'_>,
    request: &AssertRequest,
    key: &str,
) -> Result<KeyedAssertPlan, PalaceError> {
    let rows = tx
        .query(
            "SELECT fact_id, valid_from, valid_to FROM facts \
        WHERE world = $1 AND timeline = 'main' AND observer = $2 AND subject = $3 AND key = $4",
            &[&request.world, &request.observer, &request.subject, &key],
        )
        .map_err(map)?;
    let slot = rows
        .into_iter()
        .map(|row| {
            Ok(SlotFact {
                fact_id: positive(row.get(0))?,
                valid_from: stored_position(&row.get::<_, Vec<u8>>(1))?,
                valid_to: row
                    .get::<_, Option<Vec<u8>>>(2)
                    .as_deref()
                    .map(stored_position)
                    .transpose()?,
            })
        })
        .collect::<Result<Vec<_>, PalaceError>>()?;
    plan_keyed_assert(&slot, &request.at)
}

fn insert_assert(
    tx: &mut postgres::Transaction<'_>,
    request: &AssertRequest,
    seq: i64,
) -> Result<AssertResult, PalaceError> {
    let keyed = request
        .key
        .as_deref()
        .map(|key| keyed_plan(tx, request, key))
        .transpose()?;
    let at = request.at.to_bytes();
    let recorded_at = recorded_at_millis()?;
    tx.execute("INSERT INTO log (world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at) \
        VALUES ($1, $2, 'assert', NULL, 'main', $3, $4, $5, $6, $7, $8)",
        &[&request.world, &seq, &request.observer, &request.subject, &request.key, &at, &request.payload, &recorded_at]).map_err(map)?;
    let valid_to = keyed
        .as_ref()
        .and_then(|plan| plan.valid_to.as_ref().map(Position::to_bytes));
    tx.execute(
        INSERT_FACT,
        &[
            &request.world,
            &seq,
            &request.observer,
            &request.subject,
            &request.key,
            &at,
            &valid_to,
            &request.payload,
        ],
    )
    .map_err(map)?;
    if let Some(id) = keyed.and_then(|plan| plan.close) {
        let id = i64::try_from(id).map_err(|_| PalaceError::StoreUnavailable)?;
        if tx
            .execute(CLOSE_FACT, &[&at, &request.world, &id])
            .map_err(map)?
            != 1
        {
            return Err(PalaceError::StoreUnavailable);
        }
    }
    let seq = positive(seq)?;
    Ok(AssertResult { fact_id: seq, seq })
}

fn insert_invalidate(
    tx: &mut postgres::Transaction<'_>,
    request: &InvalidateRequest,
    seq: i64,
) -> Result<InvalidateResult, PalaceError> {
    let fact_id = i64::try_from(request.fact_id).map_err(|_| PalaceError::StoreUnavailable)?;
    let row = tx
        .query_opt(
            "SELECT valid_from, valid_to, observer, subject, key FROM facts \
        WHERE world = $1 AND fact_id = $2 AND timeline = 'main'",
            &[&request.world, &fact_id],
        )
        .map_err(map)?;
    let range = row
        .as_ref()
        .map(|row| {
            Ok(HeldRange {
                valid_from: stored_position(&row.get::<_, Vec<u8>>(0))?,
                valid_to: row
                    .get::<_, Option<Vec<u8>>>(1)
                    .as_deref()
                    .map(stored_position)
                    .transpose()?,
            })
        })
        .transpose()?;
    plan_invalidate(range.as_ref(), &request.at)?;
    let row = row.ok_or(PalaceError::FactNotFound)?;
    let observer: String = row.get(2);
    let subject: String = row.get(3);
    let key: Option<String> = row.get(4);
    let at = request.at.to_bytes();
    let recorded_at = recorded_at_millis()?;
    let payload: Vec<u8> = Vec::new();
    tx.execute("INSERT INTO log (world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at) \
        VALUES ($1, $2, 'invalidate', $3, 'main', $4, $5, $6, $7, $8, $9)",
        &[&request.world, &seq, &fact_id, &observer, &subject, &key, &at, &payload, &recorded_at]).map_err(map)?;
    if tx
        .execute(CLOSE_FACT, &[&at, &request.world, &fact_id])
        .map_err(map)?
        != 1
    {
        return Err(PalaceError::StoreUnavailable);
    }
    Ok(InvalidateResult {
        seq: positive(seq)?,
    })
}

fn insert_revert(
    tx: &mut postgres::Transaction<'_>,
    request: &RevertRequest,
    new_seq: i64,
) -> Result<RevertResult, PalaceError> {
    let target_seq = i64::try_from(request.seq).map_err(|_| PalaceError::StoreUnavailable)?;
    let target = tx
        .query_opt(
            "SELECT op, target_seq, observer, subject, key, at FROM log \
        WHERE world = $1 AND seq = $2 AND timeline = 'main'",
            &[&request.world, &target_seq],
        )
        .map_err(map)?
        .ok_or(PalaceError::RevertTargetMissing)?;
    let observer: Option<String> = target.get(2);
    let subject: Option<String> = target.get(3);
    let key: Option<String> = target.get(4);
    let at: Option<Vec<u8>> = target.get(5);
    let observer = observer
        .filter(|v| !v.is_empty())
        .ok_or(PalaceError::StoreUnavailable)?;
    let subject = subject
        .filter(|v| !v.is_empty())
        .ok_or(PalaceError::StoreUnavailable)?;
    if key.as_deref().is_some_and(str::is_empty) {
        return Err(PalaceError::StoreUnavailable);
    }
    let at = at.ok_or(PalaceError::StoreUnavailable)?;
    let position = stored_position(&at)?;
    if target_seq >= new_seq {
        return Err(PalaceError::StoreUnavailable);
    }

    let rows = tx.query("SELECT seq, op, target_seq, key, at, payload FROM log \
        WHERE world = $1 AND timeline = 'main' AND observer = $2 AND subject = $3 AND seq < $4 ORDER BY seq",
        &[&request.world, &observer, &subject, &new_seq]).map_err(map)?;
    let mut entries = rows
        .into_iter()
        .map(|row| {
            let key: Option<String> = row.get(3);
            if key.as_deref().is_some_and(str::is_empty) {
                return Err(PalaceError::StoreUnavailable);
            }
            let op: String = row.get(1);
            Ok(LogEntry {
                seq: positive(row.get(0))?,
                op: parse_op(&op)?,
                target_seq: row.get::<_, Option<i64>>(2).map(positive).transpose()?,
                key,
                at: stored_position(&row.get::<_, Vec<u8>>(4))?,
                payload: row.get(5),
            })
        })
        .collect::<Result<Vec<_>, PalaceError>>()?;
    let inactive = inactive_seqs(&entries).map_err(|_| PalaceError::StoreUnavailable)?;
    if inactive.contains(&request.seq) {
        return Err(PalaceError::RevertTargetInactive);
    }
    let new_seq_u64 = positive(new_seq)?;
    entries.push(LogEntry {
        seq: new_seq_u64,
        op: Op::Revert,
        target_seq: Some(request.seq),
        key: key.clone(),
        at: position,
        payload: Vec::new(),
    });
    let facts = match replay_pair(&entries) {
        Ok(facts) => facts,
        Err(ReplayError::Conflict) => return Err(PalaceError::RevertConflict),
        Err(ReplayError::Unavailable) => return Err(PalaceError::StoreUnavailable),
    };
    let recorded_at = recorded_at_millis()?;
    let payload: Vec<u8> = Vec::new();
    tx.execute("INSERT INTO log (world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at) \
        VALUES ($1, $2, 'revert', $3, 'main', $4, $5, $6, $7, $8, $9)",
        &[&request.world, &new_seq, &target_seq, &observer, &subject, &key, &at, &payload, &recorded_at]).map_err(map)?;
    tx.execute("DELETE FROM facts WHERE world = $1 AND timeline = 'main' AND observer = $2 AND subject = $3",
        &[&request.world, &observer, &subject]).map_err(map)?;
    for fact in facts {
        let fact_id = i64::try_from(fact.id).map_err(|_| PalaceError::StoreUnavailable)?;
        let valid_from = fact.valid_from.to_bytes();
        let valid_to = fact.valid_to.as_ref().map(Position::to_bytes);
        tx.execute(
            INSERT_FACT,
            &[
                &request.world,
                &fact_id,
                &observer,
                &subject,
                &fact.key,
                &valid_from,
                &valid_to,
                &fact.payload,
            ],
        )
        .map_err(map)?;
    }
    Ok(RevertResult { seq: new_seq_u64 })
}

fn head_seq(tx: &mut postgres::Transaction<'_>, world: &str) -> Result<i64, PalaceError> {
    let head = tx
        .query_opt("SELECT head_seq FROM worlds WHERE world = $1", &[&world])
        .map_err(map)?
        .map(|row| row.get::<_, i64>(0));
    match head {
        None => Ok(0),
        Some(head) if head >= 0 => Ok(head),
        Some(_) => Err(PalaceError::StoreUnavailable),
    }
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

struct StoredFact {
    fact_id: i64,
    key: Option<String>,
    timeline: String,
    payload: Vec<u8>,
    valid_from: Vec<u8>,
    valid_to: Option<Vec<u8>>,
    previous: Option<i64>,
}

fn memory_from_fact(subject: &str, row: StoredFact) -> Result<Memory, PalaceError> {
    Ok(Memory {
        id: positive(row.fact_id)?,
        subject: subject.to_string(),
        key: row.key,
        timeline: row.timeline,
        payload: row.payload,
        valid_from: stored_position(&row.valid_from)?,
        valid_to: row.valid_to.as_deref().map(stored_position).transpose()?,
        previous: row.previous.map(positive).transpose()?,
        earlier: None,
    })
}

fn load_pair_log(
    tx: &mut postgres::Transaction<'_>,
    world: &str,
    observer: &str,
    subject: &str,
    head: i64,
) -> Result<Vec<LogEntry>, PalaceError> {
    let rows = tx
        .query(LOAD_PAIR_LOG, &[&world, &observer, &subject, &head])
        .map_err(map)?;
    rows.into_iter()
        .map(|row| {
            let key: Option<String> = row.get(3);
            if key.as_deref().is_some_and(str::is_empty) {
                return Err(PalaceError::StoreUnavailable);
            }
            let op: String = row.get(1);
            Ok(LogEntry {
                seq: positive(row.get(0))?,
                op: parse_op(&op)?,
                target_seq: row.get::<_, Option<i64>>(2).map(positive).transpose()?,
                key,
                at: stored_position(&row.get::<_, Vec<u8>>(4))?,
                payload: row.get(5),
            })
        })
        .collect()
}

fn load_observer_log(
    tx: &mut postgres::Transaction<'_>,
    world: &str,
    observer: &str,
    seq: i64,
) -> Result<Vec<(String, LogEntry)>, PalaceError> {
    let rows = tx
        .query(LOAD_OBSERVER_LOG, &[&world, &observer, &seq])
        .map_err(map)?;
    rows.into_iter()
        .map(|row| {
            let subject: Option<String> = row.get(0);
            let Some(subject) = subject.filter(|value| !value.is_empty()) else {
                return Err(PalaceError::StoreUnavailable);
            };
            let at: Option<Vec<u8>> = row.get(5);
            let Some(at) = at else {
                return Err(PalaceError::StoreUnavailable);
            };
            let payload: Option<Vec<u8>> = row.get(6);
            let Some(payload) = payload else {
                return Err(PalaceError::StoreUnavailable);
            };
            let key: Option<String> = row.get(4);
            if key.as_deref().is_some_and(str::is_empty) {
                return Err(PalaceError::StoreUnavailable);
            }
            let op: String = row.get(2);
            Ok((
                subject,
                LogEntry {
                    seq: positive(row.get(1))?,
                    op: parse_op(&op)?,
                    target_seq: row.get::<_, Option<i64>>(3).map(positive).transpose()?,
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
    tx: &mut postgres::Transaction<'_>,
    request: &RecallRequest,
    n: u64,
) -> Result<Vec<Memory>, PalaceError> {
    let seq = i64::try_from(n).map_err(|_| PalaceError::StoreUnavailable)?;
    let entries = load_pair_log(tx, &request.world, &request.observer, &request.subject, seq)?;
    let facts = replay_for_read(&entries)?;
    Ok(memories_from_replay(
        &request.subject,
        &facts,
        &request.at,
        request.with_previous,
    ))
}

fn recall_all_replayed(
    tx: &mut postgres::Transaction<'_>,
    request: &RecallAllRequest,
    n: u64,
) -> Result<Vec<Memory>, PalaceError> {
    let seq = i64::try_from(n).map_err(|_| PalaceError::StoreUnavailable)?;
    let rows = load_observer_log(tx, &request.world, &request.observer, seq)?;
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

fn attach_earlier(
    tx: &mut postgres::Transaction<'_>,
    request: &RecallRequest,
    memories: &mut [Memory],
) -> Result<(), PalaceError> {
    let at = request.at.to_bytes();
    let rows = tx
        .query(
            EARLIER_QUERY,
            &[&request.world, &request.observer, &request.subject, &at],
        )
        .map_err(map)?;
    let mut groups: HashMap<String, Vec<Fact>> = HashMap::new();
    for row in rows {
        let fact_id: i64 = row.get(0);
        let key: String = row.get(1);
        let payload: Vec<u8> = row.get(2);
        let valid_from: Vec<u8> = row.get(3);
        let valid_to: Option<Vec<u8>> = row.get(4);
        let fact = Fact {
            id: positive(fact_id)?,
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

fn recall_in(
    tx: &mut postgres::Transaction<'_>,
    request: &RecallRequest,
) -> Result<RecallResult, PalaceError> {
    let head = positive(head_seq(tx, &request.world)?)?;
    let as_of = resolve_as_of(request.as_of_seq, head)?;
    let memories = if as_of == 0 {
        Vec::new()
    } else if request.as_of_seq.is_some_and(|n| n < head) {
        recall_replayed(tx, request, as_of)?
    } else {
        let at = request.at.to_bytes();
        let rows = tx
            .query(
                RECALL_QUERY,
                &[&request.world, &request.observer, &request.subject, &at],
            )
            .map_err(map)?;
        let mut memories = rows
            .into_iter()
            .map(|row| {
                memory_from_fact(
                    &request.subject,
                    StoredFact {
                        fact_id: row.get(0),
                        key: row.get(1),
                        timeline: row.get(2),
                        payload: row.get(3),
                        valid_from: row.get(4),
                        valid_to: row.get(5),
                        previous: row.get(6),
                    },
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        if request.with_previous {
            attach_earlier(tx, request, &mut memories)?;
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
    tx: &mut postgres::Transaction<'_>,
    request: &RecallAllRequest,
) -> Result<RecallAllResult, PalaceError> {
    let head = positive(head_seq(tx, &request.world)?)?;
    let as_of = resolve_as_of(request.as_of_seq, head)?;
    let memories = if as_of == 0 {
        Vec::new()
    } else if request.as_of_seq.is_some_and(|n| n < head) {
        recall_all_replayed(tx, request, as_of)?
    } else {
        let at = request.at.to_bytes();
        let rows = tx
            .query(RECALL_ALL_QUERY, &[&request.world, &request.observer, &at])
            .map_err(map)?;
        rows.into_iter()
            .map(|row| {
                let subject: String = row.get(1);
                memory_from_fact(
                    &subject,
                    StoredFact {
                        fact_id: row.get(0),
                        key: row.get(2),
                        timeline: row.get(3),
                        payload: row.get(4),
                        valid_from: row.get(5),
                        valid_to: row.get(6),
                        previous: row.get(7),
                    },
                )
            })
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

#[cfg(test)]
mod tests {
    use super::RECALL_QUERY;
    use crate::{AssertRequest, HistoryRequest, Palace, PalaceError, Position};

    fn require_test_url() -> String {
        match std::env::var("PALACE_TEST_POSTGRES_URL") {
            Ok(value) if !value.is_empty() => value,
            _ => panic!("PALACE_TEST_POSTGRES_URL must be set to run Postgres tests"),
        }
    }

    fn fresh_schema_url(base_url: &str, label: &str) -> (postgres::Client, String, String) {
        let mut admin = postgres::Client::connect(base_url, postgres::NoTls).unwrap();
        let schema = format!("palace_{label}_{}", std::process::id());
        admin
            .batch_execute(&format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};"
            ))
            .unwrap();
        let sep = if base_url.contains('?') { "&" } else { "?" };
        let url = format!("{base_url}{sep}options=-csearch_path={schema}");
        (admin, schema, url)
    }

    #[test]
    fn history_snapshot_is_consistent_under_concurrent_writes() {
        let base_url = require_test_url();
        let (mut admin, schema, url) = fresh_schema_url(&base_url, "history_snapshot");
        let palace = std::sync::Arc::new(Palace::open_postgres(&url).unwrap());
        let start = std::sync::Arc::new(std::sync::Barrier::new(4));

        let writers: Vec<_> = (0..2)
            .map(|_| {
                let palace = palace.clone();
                let start = start.clone();
                std::thread::spawn(move || {
                    start.wait();
                    for _ in 0..25 {
                        palace
                            .assert(AssertRequest {
                                world: "history-world".to_string(),
                                observer: "reader".to_string(),
                                subject: "subject".to_string(),
                                key: None,
                                at: Position::from_slice(&[1]),
                                payload: vec![1],
                            })
                            .unwrap();
                    }
                })
            })
            .collect();
        let readers: Vec<_> = (0..2)
            .map(|_| {
                let palace = palace.clone();
                let start = start.clone();
                std::thread::spawn(move || {
                    start.wait();
                    for _ in 0..75 {
                        let history = palace
                            .history(HistoryRequest {
                                world: "history-world".to_string(),
                                observer: "reader".to_string(),
                                subject: "subject".to_string(),
                            })
                            .unwrap();
                        let seqs: Vec<_> = history.entries.iter().map(|entry| entry.seq).collect();
                        assert_eq!(seqs, (1..=history.as_of_seq).collect::<Vec<_>>());
                    }
                })
            })
            .collect();

        for thread in writers.into_iter().chain(readers) {
            thread.join().unwrap();
        }
        drop(palace);
        admin
            .batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE;"))
            .unwrap();
    }

    #[test]
    fn open_closed_port_is_store_unavailable() {
        let start = std::time::Instant::now();
        let error = match Palace::open_postgres("postgres://127.0.0.1:1/palace") {
            Ok(_) => panic!("expected StoreUnavailable"),
            Err(error) => error,
        };
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
        assert_eq!(error, PalaceError::StoreUnavailable);
        assert_eq!(error.code(), "store_unavailable");
    }

    #[test]
    fn current_state_recall_uses_facts_lookup_index() {
        let base_url = require_test_url();
        let (mut admin, schema, url) = fresh_schema_url(&base_url, "explain");

        let palace = Palace::open_postgres(&url).unwrap();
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

        let mut raw = postgres::Client::connect(&url, postgres::NoTls).unwrap();
        let mut tx = raw.transaction().unwrap();
        tx.batch_execute("SET LOCAL enable_seqscan = off").unwrap();
        let at = Position::from_slice(&[1000]).to_bytes();
        let rows = tx
            .query(
                &format!("EXPLAIN {RECALL_QUERY}"),
                &[&"wheel-of-time", &"rand", &"moiraine", &at],
            )
            .unwrap();
        let mut plan = String::new();
        for row in &rows {
            let line: String = row.get(0);
            plan.push_str(&line);
            plan.push('\n');
        }
        tx.rollback().unwrap();

        assert!(
            plan.contains("facts_lookup"),
            "plan should name facts_lookup: {plan}"
        );
        assert!(plan.contains("facts"), "plan should read facts: {plan}");
        assert!(!plan.contains("log"), "plan should not read log: {plan}");

        drop(palace);
        admin
            .batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE;"))
            .unwrap();
    }

    #[test]
    fn twenty_writers_store_every_assert() {
        let base_url = require_test_url();
        let (mut admin, schema, url) = fresh_schema_url(&base_url, "writers");

        // Force the schema to exist before the poller's first query, so an
        // unmigrated-schema race can't make that query fail spuriously.
        drop(Palace::open_postgres(&url).unwrap());

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen_gap = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let poll_error: std::sync::Arc<std::sync::Mutex<Option<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let observed_while_active = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        // One party per writer plus the poller, so both start their work together.
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(21));

        let poll_url = url.clone();
        let poll_stop = stop.clone();
        let poll_gap = seen_gap.clone();
        let poll_err = poll_error.clone();
        let poll_observed = observed_while_active.clone();
        let poll_finished = finished.clone();
        let poll_barrier = barrier.clone();
        let poller = std::thread::spawn(move || {
            let mut reader = postgres::Client::connect(&poll_url, postgres::NoTls).unwrap();
            poll_barrier.wait();
            while !poll_stop.load(std::sync::atomic::Ordering::Relaxed) {
                let still_active = poll_finished.load(std::sync::atomic::Ordering::Relaxed) < 20;
                match reader.query(
                    "SELECT seq FROM log WHERE world = $1 ORDER BY seq",
                    &[&"wheel-of-time"],
                ) {
                    Ok(rows) => {
                        for (index, row) in rows.iter().enumerate() {
                            let seq: i64 = row.get(0);
                            if seq != index as i64 + 1 {
                                poll_gap.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                        if still_active {
                            poll_observed.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    Err(err) => {
                        *poll_err.lock().unwrap() = Some(err.to_string());
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });

        let handles: Vec<_> = (0..20)
            .map(|_| {
                let url = url.clone();
                let finished = finished.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let palace = Palace::open_postgres(&url).unwrap();
                    barrier.wait();
                    let result = palace.assert(AssertRequest {
                        world: "wheel-of-time".to_string(),
                        observer: "rand".to_string(),
                        subject: "moiraine".to_string(),
                        key: None,
                        at: Position::from_slice(&[1]),
                        payload: b"writer".to_vec(),
                    });
                    finished.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    result
                })
            })
            .collect();

        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        poller.join().unwrap();

        let poll_failure = poll_error.lock().unwrap().clone();
        assert!(
            poll_failure.is_none(),
            "poll query failed: {poll_failure:?}"
        );
        assert!(
            !seen_gap.load(std::sync::atomic::Ordering::Relaxed),
            "committed seqs had a gap"
        );
        assert!(
            observed_while_active.load(std::sync::atomic::Ordering::Relaxed),
            "no committed-prefix observation was taken while writers were still active"
        );

        let mut seqs: Vec<u64> = Vec::new();
        for result in &results {
            let asserted = result.as_ref().expect("writer should succeed");
            assert_eq!(asserted.fact_id, asserted.seq, "fact_id should equal seq");
            seqs.push(asserted.seq);
        }
        seqs.sort_unstable();
        assert_eq!(seqs, (1..=20).collect::<Vec<_>>());

        let palace = Palace::open_postgres(&url).unwrap();
        let history = palace
            .history(HistoryRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
            })
            .unwrap();
        assert_eq!(history.entries.len(), 20);

        let fact_rows = palace.probe_fact_rows("wheel-of-time").unwrap();
        assert_eq!(fact_rows.len(), 20);

        let entries: Vec<crate::replay::LogEntry> = history
            .entries
            .iter()
            .map(|entry| crate::replay::LogEntry {
                seq: entry.seq,
                op: entry.op,
                target_seq: entry.target_seq,
                key: entry.key.clone(),
                at: entry.at.clone(),
                payload: entry.payload.clone(),
            })
            .collect();
        let replayed = crate::replay::replay_pair(&entries).unwrap();
        let mut replayed_ids: Vec<u64> = replayed.iter().map(|fact| fact.id).collect();
        replayed_ids.sort_unstable();
        let mut fact_ids: Vec<u64> = fact_rows.iter().map(|row| row.fact_id).collect();
        fact_ids.sort_unstable();
        assert_eq!(replayed_ids, fact_ids);
        for replayed_fact in &replayed {
            let stored = fact_rows
                .iter()
                .find(|row| row.fact_id == replayed_fact.id)
                .unwrap();
            assert_eq!(stored.payload, replayed_fact.payload);
            assert_eq!(stored.valid_from, replayed_fact.valid_from);
            assert_eq!(stored.valid_to, replayed_fact.valid_to);
        }

        admin
            .batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE;"))
            .unwrap();
    }

    fn poll_waiter(
        admin: &mut postgres::Client,
        raw_pid: i32,
        timeout: std::time::Duration,
    ) -> i32 {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let rows = admin
                .query(
                    "SELECT waiting.pid \
                     FROM pg_locks waiting \
                     JOIN pg_locks holding \
                       ON holding.locktype = 'transactionid' \
                      AND holding.transactionid = waiting.transactionid \
                      AND holding.granted = true \
                      AND holding.pid = $1 \
                     WHERE waiting.locktype = 'transactionid' \
                       AND waiting.granted = false \
                       AND waiting.pid <> $1",
                    &[&raw_pid],
                )
                .unwrap();
            if let Some(row) = rows.into_iter().next() {
                return row.get(0);
            }
            if std::time::Instant::now() > deadline {
                panic!("timed out waiting for the world-A writer to block on pg_locks");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn world_lock_blocks_only_that_world() {
        let base_url = require_test_url();
        let (mut admin, schema, url) = fresh_schema_url(&base_url, "lock");

        let palace = std::sync::Arc::new(Palace::open_postgres(&url).unwrap());
        palace
            .assert(AssertRequest {
                world: "world-a".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: Position::from_slice(&[1]),
                payload: b"seed".to_vec(),
            })
            .unwrap();

        let mut raw = postgres::Client::connect(&url, postgres::NoTls).unwrap();
        let raw_pid: i32 = raw
            .query_one("SELECT pg_backend_pid()", &[])
            .unwrap()
            .get(0);
        let mut raw_tx = raw.transaction().unwrap();
        raw_tx
            .query_one(
                "SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE",
                &[&"world-a"],
            )
            .unwrap();

        let mut poll_admin = postgres::Client::connect(&base_url, postgres::NoTls).unwrap();

        let done_a: std::sync::Arc<std::sync::Mutex<Option<std::time::Instant>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let done_a_thread = done_a.clone();
        // Same handle as the world-B write below: the criterion is that one handle's
        // write to B is not blocked by a lock held on A, not that two handles differ.
        let palace_a = palace.clone();
        let thread_a = std::thread::spawn(move || {
            let result = palace_a.assert(AssertRequest {
                world: "world-a".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: Position::from_slice(&[2]),
                payload: b"blocked".to_vec(),
            });
            *done_a_thread.lock().unwrap() = Some(std::time::Instant::now());
            result
        });

        // A pooled connection may have existed before this write; the lock edge
        // to raw_pid identifies the waiter even when its connection is reused.
        let waiting_pid = poll_waiter(&mut poll_admin, raw_pid, std::time::Duration::from_secs(5));
        let blocking: bool = poll_admin
            .query_one(
                "SELECT $1 = ANY(pg_blocking_pids($2))",
                &[&raw_pid, &waiting_pid],
            )
            .unwrap()
            .get(0);
        assert!(
            blocking,
            "raw session should be blocking the world-A writer"
        );

        palace
            .assert(AssertRequest {
                world: "world-b".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: Position::from_slice(&[1]),
                payload: b"world-b".to_vec(),
            })
            .unwrap();

        assert!(
            done_a.lock().unwrap().is_none(),
            "world-A write should still be blocked"
        );

        let pre_commit_instant = std::time::Instant::now();
        raw_tx.commit().unwrap();

        let result_a = thread_a.join().unwrap();
        result_a.unwrap();
        let completed_at = done_a
            .lock()
            .unwrap()
            .expect("world-A write should have recorded completion");
        assert!(
            completed_at > pre_commit_instant,
            "world-A write should complete only after the lock releases"
        );

        admin
            .batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE;"))
            .unwrap();
    }
}
