use crate::error::PalaceError;
use crate::model::{
    AssertRequest, AssertResult, FactRow, HistoryRequest, HistoryResult, InvalidateRequest,
    InvalidateResult, RecallAllRequest, RecallAllResult, RecallRequest, RecallResult,
    RevertRequest, RevertResult,
};
use crate::palace::{Backend, Palace};

/// Schema creation and version checks.
pub(crate) mod schema;

/// Current-state query executed by `recall` for one subject.
#[allow(dead_code)]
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

/// Per-address socket cap applied when `open_postgres`'s URL sets no `connect_timeout`.
#[allow(dead_code)]
pub(crate) const OPEN_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Backend over one r2d2 pool of blocking Postgres connections.
#[allow(dead_code)]
pub(crate) struct PostgresBackend {
    #[allow(dead_code)]
    pool: r2d2::Pool<r2d2_postgres::PostgresConnectionManager<postgres::NoTls>>,
}

/// Maps a `postgres` or `r2d2` error to a [`PalaceError`], without the connection string or
/// any source text in the result.
#[allow(dead_code)]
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
    fn assert(&self, _request: &AssertRequest) -> Result<AssertResult, PalaceError> {
        unimplemented!("postgres assert")
    }

    fn invalidate(&self, _request: &InvalidateRequest) -> Result<InvalidateResult, PalaceError> {
        unimplemented!("postgres invalidate")
    }

    fn revert(&self, _request: &RevertRequest) -> Result<RevertResult, PalaceError> {
        unimplemented!("postgres revert")
    }

    fn recall(&self, _request: &RecallRequest) -> Result<RecallResult, PalaceError> {
        unimplemented!("postgres recall")
    }

    fn recall_all(&self, _request: &RecallAllRequest) -> Result<RecallAllResult, PalaceError> {
        unimplemented!("postgres recall_all")
    }

    fn history(&self, _request: &HistoryRequest) -> Result<HistoryResult, PalaceError> {
        unimplemented!("postgres history")
    }

    fn worlds_rows(&self, _world: &str) -> Result<i64, PalaceError> {
        unimplemented!("postgres worlds_rows")
    }

    fn fact_rows(&self, _world: &str) -> Result<Vec<FactRow>, PalaceError> {
        unimplemented!("postgres fact_rows")
    }

    fn overwrite_fact_payload(
        &self,
        _world: &str,
        _fact_id: u64,
        _payload: &[u8],
    ) -> Result<(), PalaceError> {
        unimplemented!("postgres overwrite_fact_payload")
    }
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
        assert!(poll_failure.is_none(), "poll query failed: {poll_failure:?}");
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
        baseline_pids: &[i32],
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
                       AND waiting.pid <> $1 \
                       AND waiting.pid <> ALL($2)",
                    &[&raw_pid, &baseline_pids],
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
        let raw_pid: i32 = raw.query_one("SELECT pg_backend_pid()", &[]).unwrap().get(0);
        let mut raw_tx = raw.transaction().unwrap();
        raw_tx
            .query_one(
                "SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE",
                &[&"world-a"],
            )
            .unwrap();

        let mut poll_admin = postgres::Client::connect(&base_url, postgres::NoTls).unwrap();
        let baseline_rows = poll_admin
            .query(
                "SELECT pid FROM pg_stat_activity WHERE datname = current_database() AND pid <> $1",
                &[&raw_pid],
            )
            .unwrap();
        let baseline_pids: Vec<i32> = baseline_rows.iter().map(|row| row.get(0)).collect();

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

        let waiting_pid = poll_waiter(
            &mut poll_admin,
            raw_pid,
            &baseline_pids,
            std::time::Duration::from_secs(5),
        );
        let blocking: bool = poll_admin
            .query_one(
                "SELECT $1 = ANY(pg_blocking_pids($2))",
                &[&raw_pid, &waiting_pid],
            )
            .unwrap()
            .get(0);
        assert!(blocking, "raw session should be blocking the world-A writer");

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
