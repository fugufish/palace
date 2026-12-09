use crate::error::PalaceError;

/// Schema version this library opens and writes.
const CURRENT_SCHEMA_VERSION: i64 = 2;

/// Statements that create the version-1 tables and indexes.
const MIGRATION_1: &str = r#"
-- Source of truth. Rows are only ever appended.
CREATE TABLE log (
  world       TEXT    NOT NULL,
  seq         INTEGER NOT NULL,      -- transaction order within the world
  op          TEXT    NOT NULL,      -- 'assert' | 'invalidate' | 'revert'
  target_seq  INTEGER,               -- invalidate: the fact; revert: the entry undone
  timeline    TEXT    NOT NULL DEFAULT 'main',
  observer    TEXT,
  subject     TEXT,
  key         TEXT,
  at          BLOB,                  -- position the entry takes effect
  payload     BLOB,                  -- opaque to Palace
  recorded_at INTEGER NOT NULL,      -- wall clock; informational, never used in results
  PRIMARY KEY (world, seq)
);
CREATE INDEX log_pair ON log (world, timeline, observer, subject, seq);

-- Derived from the log. Can be dropped and rebuilt by replay.
CREATE TABLE facts (
  world      TEXT    NOT NULL,
  fact_id    INTEGER NOT NULL,       -- seq of the asserting entry
  timeline   TEXT    NOT NULL,
  observer   TEXT    NOT NULL,
  subject    TEXT    NOT NULL,
  key        TEXT,
  valid_from BLOB    NOT NULL,
  valid_to   BLOB,                   -- NULL = still held
  payload    BLOB    NOT NULL,
  PRIMARY KEY (world, fact_id)
);
CREATE INDEX facts_lookup ON facts (world, timeline, observer, subject, valid_from);

-- One row per world: the head of its log.
CREATE TABLE worlds (
  world    TEXT PRIMARY KEY,
  head_seq INTEGER NOT NULL
);

-- One row: the schema version.
CREATE TABLE meta (
  schema_version INTEGER NOT NULL
);
"#;

/// Statements that add the version-2 unique partial index on keyed slot starts.
const MIGRATION_2: &str = r#"
CREATE UNIQUE INDEX facts_slot_start
  ON facts (world, timeline, observer, subject, key, valid_from)
  WHERE key IS NOT NULL;
"#;

/// Forward-only migrations as `(version, statements)` pairs, applied in order.
const MIGRATIONS: &[(i64, &str)] = &[(1, MIGRATION_1), (2, MIGRATION_2)];

/// Creates the schema on a fresh database, or checks `meta.schema_version` on an existing one.
///
/// A missing `meta` table is a fresh file: every migration in [`MIGRATIONS`] runs, then
/// `schema_version` is inserted at the last applied version. An equal version leaves the
/// database unchanged. A lower version runs each later migration in order, then updates
/// `schema_version`. A stored version greater than [`CURRENT_SCHEMA_VERSION`] returns
/// [`PalaceError::SchemaTooNew`] and writes nothing.
pub(crate) fn open_or_migrate(conn: &rusqlite::Connection) -> Result<(), PalaceError> {
    let meta_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
            [],
            |row| row.get(0),
        )
        .map_err(|_| PalaceError::StoreUnavailable)?;
    if meta_count == 0 {
        let mut version = CURRENT_SCHEMA_VERSION;
        for &(migration_version, statements) in MIGRATIONS {
            conn.execute_batch(statements)
                .map_err(|_| PalaceError::StoreUnavailable)?;
            version = migration_version;
        }
        conn.execute("INSERT INTO meta (schema_version) VALUES (?1)", [version])
            .map_err(|_| PalaceError::StoreUnavailable)?;
        return Ok(());
    }

    let stored: i64 = conn
        .query_row("SELECT schema_version FROM meta", [], |row| row.get(0))
        .map_err(|_| PalaceError::StoreUnavailable)?;
    if stored == CURRENT_SCHEMA_VERSION {
        return Ok(());
    }
    if stored > CURRENT_SCHEMA_VERSION {
        return Err(PalaceError::SchemaTooNew);
    }

    let mut version = stored;
    for &(migration_version, statements) in MIGRATIONS {
        if migration_version > stored {
            conn.execute_batch(statements)
                .map_err(|_| PalaceError::StoreUnavailable)?;
            version = migration_version;
        }
    }
    conn.execute("UPDATE meta SET schema_version = ?1", [version])
        .map_err(|_| PalaceError::StoreUnavailable)?;
    Ok(())
}

#[cfg(test)]
fn temp_sqlite() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite3");
    (dir, path)
}

#[cfg(test)]
fn schema_version(conn: &rusqlite::Connection) -> i64 {
    conn.query_row("SELECT schema_version FROM meta", [], |row| row.get(0))
        .unwrap()
}

#[cfg(test)]
#[derive(Debug, PartialEq)]
struct FactRow {
    world: String,
    fact_id: i64,
    timeline: String,
    observer: String,
    subject: String,
    key: Option<String>,
    valid_from: Vec<u8>,
    valid_to: Option<Vec<u8>>,
    payload: Vec<u8>,
}

#[cfg(test)]
fn fact_rows(conn: &rusqlite::Connection) -> Vec<FactRow> {
    let mut stmt = conn
        .prepare(
            "SELECT world, fact_id, timeline, observer, subject, key, valid_from, valid_to, payload
             FROM facts ORDER BY fact_id",
        )
        .unwrap();
    stmt.query_map([], |row| {
        Ok(FactRow {
            world: row.get(0)?,
            fact_id: row.get(1)?,
            timeline: row.get(2)?,
            observer: row.get(3)?,
            subject: row.get(4)?,
            key: row.get(5)?,
            valid_from: row.get(6)?,
            valid_to: row.get(7)?,
            payload: row.get(8)?,
        })
    })
    .unwrap()
    .collect::<Result<Vec<_>, _>>()
    .unwrap()
}

#[cfg(test)]
fn index_exists(conn: &rusqlite::Connection, name: &str) -> bool {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
            [name],
            |row| row.get(0),
        )
        .unwrap();
    count == 1
}

#[cfg(test)]
fn insert_fact(
    conn: &rusqlite::Connection,
    fact_id: i64,
    key: Option<&str>,
    valid_from: &[u8],
    payload: &[u8],
) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO facts (
            world, fact_id, timeline, observer, subject, key, valid_from, valid_to, payload
         ) VALUES ('wheel-of-time', ?1, 'main', 'rand', 'moiraine', ?2, ?3, NULL, ?4)",
        rusqlite::params![fact_id, key, valid_from, payload],
    )
}

#[test]
fn creates_tables_on_first_open() {
    let (_dir, path) = temp_sqlite();
    let conn = rusqlite::Connection::open(&path).unwrap();
    open_or_migrate(&conn).unwrap();

    let mut names = Vec::new();
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    let mut rows = stmt.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        names.push(row.get::<_, String>(0).unwrap());
    }
    assert_eq!(
        names,
        vec![
            "facts".to_string(),
            "log".to_string(),
            "meta".to_string(),
            "worlds".to_string(),
        ]
    );

    let meta_rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM meta", [], |row| row.get(0))
        .unwrap();
    assert_eq!(meta_rows, 1);
    assert_eq!(schema_version(&conn), CURRENT_SCHEMA_VERSION);
}

#[test]
fn reopen_leaves_schema_version_unchanged() {
    let (_dir, path) = temp_sqlite();
    let first = rusqlite::Connection::open(&path).unwrap();
    open_or_migrate(&first).unwrap();
    let first_version = schema_version(&first);
    drop(first);

    let second = rusqlite::Connection::open(&path).unwrap();
    open_or_migrate(&second).unwrap();
    let second_version = schema_version(&second);
    assert_eq!(first_version, second_version);
    assert_eq!(first_version, CURRENT_SCHEMA_VERSION);
}

#[test]
fn newer_schema_version_is_rejected() {
    use crate::model::{AssertRequest, HistoryRequest, Op, RecallRequest};
    use crate::{Palace, PalaceError, Position};

    let (_dir, path) = temp_sqlite();
    let world = "wheel-of-time";
    let at = Position::from_slice(&[1]);
    let payload = b"p".to_vec();

    let palace = Palace::open_sqlite(&path).unwrap();
    palace
        .assert(AssertRequest {
            world: world.to_string(),
            observer: "rand".to_string(),
            subject: "moiraine".to_string(),
            key: None,
            at: at.clone(),
            payload: payload.clone(),
        })
        .unwrap();
    let recall = palace
        .recall(RecallRequest {
            world: world.to_string(),
            observer: "rand".to_string(),
            subject: "moiraine".to_string(),
            at: at.clone(),
            with_previous: false,
            as_of_seq: None,
        })
        .unwrap();
    let history = palace
        .history(HistoryRequest {
            world: world.to_string(),
            observer: "rand".to_string(),
            subject: "moiraine".to_string(),
        })
        .unwrap();
    let rows = palace.probe_worlds_rows(world).unwrap();
    assert_eq!(rows, 1);
    assert_eq!(recall.as_of_seq, 1);
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(history.as_of_seq, 1);
    assert_eq!(history.entries.len(), 1);
    drop(palace);

    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        let stored = CURRENT_SCHEMA_VERSION + 1;
        let updated = conn
            .execute("UPDATE meta SET schema_version = ?1", [stored])
            .unwrap();
        assert_eq!(updated, 1);
    }

    let error = match Palace::open_sqlite(&path) {
        Ok(_) => panic!("expected SchemaTooNew"),
        Err(error) => error,
    };
    assert_eq!(error, PalaceError::SchemaTooNew);
    assert_eq!(error.code(), "schema_too_new");

    let conn = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(schema_version(&conn), CURRENT_SCHEMA_VERSION + 1);

    let mut log_stmt = conn
        .prepare(
            "SELECT seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
             FROM log WHERE world = ?1 ORDER BY seq",
        )
        .unwrap();
    let log_rows: Vec<_> = log_stmt
        .query_map([world], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Vec<u8>>(7)?,
                row.get::<_, Vec<u8>>(8)?,
                row.get::<_, i64>(9)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(log_rows.len(), history.entries.len());
    for (row, entry) in log_rows.iter().zip(&history.entries) {
        let (
            seq,
            op,
            target_seq,
            timeline,
            observer,
            subject,
            key,
            at_bytes,
            row_payload,
            recorded_at,
        ) = row;
        let op_text = match entry.op {
            Op::Assert => "assert",
            Op::Invalidate => "invalidate",
            Op::Revert => "revert",
        };
        assert_eq!(*seq as u64, entry.seq);
        assert_eq!(op, op_text);
        assert_eq!(target_seq.map(|value| value as u64), entry.target_seq);
        assert_eq!(timeline, &entry.timeline);
        assert_eq!(observer, &entry.observer);
        assert_eq!(subject, &entry.subject);
        assert_eq!(key, &entry.key);
        assert_eq!(at_bytes, &entry.at.to_bytes());
        assert_eq!(row_payload, &entry.payload);
        assert_eq!(*recorded_at as u64, entry.recorded_at);
    }

    let mut fact_stmt = conn
        .prepare(
            "SELECT fact_id, timeline, observer, subject, key, valid_from, valid_to, payload
             FROM facts WHERE world = ?1 ORDER BY fact_id",
        )
        .unwrap();
    let fact_rows: Vec<_> = fact_stmt
        .query_map([world], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Vec<u8>>(5)?,
                row.get::<_, Option<Vec<u8>>>(6)?,
                row.get::<_, Vec<u8>>(7)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(fact_rows.len(), recall.memories.len());
    for (row, memory) in fact_rows.iter().zip(&recall.memories) {
        let (fact_id, timeline, observer, subject, key, valid_from, valid_to, row_payload) = row;
        assert_eq!(*fact_id as u64, memory.id);
        assert_eq!(timeline, &memory.timeline);
        assert_eq!(observer, &recall.observer);
        assert_eq!(subject, &memory.subject);
        assert_eq!(key, &memory.key);
        assert_eq!(valid_from, &memory.valid_from.to_bytes());
        match (valid_to, &memory.valid_to) {
            (None, None) => {}
            (Some(bytes), Some(position)) => assert_eq!(bytes, &position.to_bytes()),
            (stored, returned) => {
                panic!("valid_to mismatch: stored {stored:?}, returned {returned:?}")
            }
        }
        assert_eq!(row_payload, &memory.payload);
    }

    let head: i64 = conn
        .query_row(
            "SELECT head_seq FROM worlds WHERE world = ?1",
            [world],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(head as u64, recall.as_of_seq);
    assert_eq!(head as u64, history.as_of_seq);
    let worlds_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM worlds WHERE world = ?1",
            [world],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(worlds_count, rows);
}

#[test]
fn slot_index_exists_on_fresh_open() {
    let (_dir, path) = temp_sqlite();
    let conn = rusqlite::Connection::open(&path).unwrap();
    open_or_migrate(&conn).unwrap();
    assert_eq!(schema_version(&conn), 2);
    assert!(
        index_exists(&conn, "facts_slot_start"),
        "sqlite_master should contain facts_slot_start"
    );
}

#[test]
fn upgrades_version_1_store_adding_slot_index() {
    let (_dir, path) = temp_sqlite();
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(MIGRATION_1).unwrap();
    conn.execute("INSERT INTO meta (schema_version) VALUES (1)", [])
        .unwrap();
    let valid_from = crate::Position::from_slice(&[1]).to_bytes();
    insert_fact(&conn, 1, Some("trust"), &valid_from, b"kept").unwrap();
    let facts_before = fact_rows(&conn);
    assert_eq!(facts_before.len(), 1);
    assert_eq!(schema_version(&conn), 1);

    open_or_migrate(&conn).unwrap();

    assert_eq!(schema_version(&conn), 2);
    assert!(
        index_exists(&conn, "facts_slot_start"),
        "sqlite_master should contain facts_slot_start"
    );
    assert_eq!(fact_rows(&conn), facts_before);
}

#[test]
fn open_sqlite_rejects_version_1_duplicate_keyed_starts() {
    use crate::{Palace, PalaceError, Position};

    let (_dir, path) = temp_sqlite();
    let valid_from = Position::from_slice(&[5]).to_bytes();
    let (facts_before, version_before) = {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(MIGRATION_1).unwrap();
        conn.execute("INSERT INTO meta (schema_version) VALUES (1)", [])
            .unwrap();
        insert_fact(&conn, 1, Some("trust"), &valid_from, b"one").unwrap();
        insert_fact(&conn, 2, Some("trust"), &valid_from, b"two").unwrap();
        (fact_rows(&conn), schema_version(&conn))
    };
    assert_eq!(version_before, 1);
    assert_eq!(facts_before.len(), 2);

    let error = match Palace::open_sqlite(&path) {
        Ok(_) => panic!("expected StoreUnavailable"),
        Err(error) => error,
    };
    assert_eq!(error, PalaceError::StoreUnavailable);

    let conn = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(schema_version(&conn), 1);
    assert_eq!(fact_rows(&conn), facts_before);
    assert!(!index_exists(&conn, "facts_slot_start"));
}

#[test]
fn facts_slot_start_is_unique_for_keyed_starts_only() {
    let (_dir, path) = temp_sqlite();
    let conn = rusqlite::Connection::open(&path).unwrap();
    open_or_migrate(&conn).unwrap();

    let at_five = crate::Position::from_slice(&[5]).to_bytes();
    let at_nine = crate::Position::from_slice(&[9]).to_bytes();
    insert_fact(&conn, 1, Some("trust"), &at_five, b"first").unwrap();
    insert_fact(&conn, 2, Some("trust"), &at_nine, b"later").unwrap();
    insert_fact(&conn, 3, None, &at_five, b"plain-a").unwrap();
    insert_fact(&conn, 4, None, &at_five, b"plain-b").unwrap();

    let duplicate = insert_fact(&conn, 5, Some("trust"), &at_five, b"second").unwrap_err();
    match duplicate {
        rusqlite::Error::SqliteFailure(error, _) => {
            assert_eq!(error.code, rusqlite::ErrorCode::ConstraintViolation);
        }
        other => panic!("expected a constraint failure, got {other}"),
    }
}
