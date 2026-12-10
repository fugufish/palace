//! Postgres schema creation and version checks.

use crate::error::PalaceError;
use crate::model::PostgresMigration;

/// Schema version this library opens and writes.
#[allow(dead_code)]
pub(crate) const CURRENT_SCHEMA_VERSION: i64 = 2;

/// Advisory lock key `open` takes while migrating (decimal `8097872770524053505`).
#[allow(dead_code)]
pub(crate) const MIGRATION_ADVISORY_KEY: i64 = 0x7061_6C61_6365_0001;

/// Statements that create the version-1 tables and indexes.
const MIGRATION_1: &str = r#"
CREATE TABLE log (
  world       TEXT    COLLATE "C" NOT NULL,
  seq         BIGINT  NOT NULL,
  op          TEXT    COLLATE "C" NOT NULL,
  target_seq  BIGINT,
  timeline    TEXT    COLLATE "C" NOT NULL DEFAULT 'main',
  observer    TEXT    COLLATE "C",
  subject     TEXT    COLLATE "C",
  key         TEXT    COLLATE "C",
  at          bytea,
  payload     bytea,
  recorded_at BIGINT  NOT NULL,
  PRIMARY KEY (world, seq)
);
CREATE INDEX log_pair ON log (world, timeline, observer, subject, seq);

CREATE TABLE facts (
  world      TEXT    COLLATE "C" NOT NULL,
  fact_id    BIGINT  NOT NULL,
  timeline   TEXT    COLLATE "C" NOT NULL,
  observer   TEXT    COLLATE "C" NOT NULL,
  subject    TEXT    COLLATE "C" NOT NULL,
  key        TEXT    COLLATE "C",
  valid_from bytea   NOT NULL,
  valid_to   bytea,
  payload    bytea   NOT NULL,
  PRIMARY KEY (world, fact_id)
);
CREATE INDEX facts_lookup ON facts (world, timeline, observer, subject, valid_from);

CREATE TABLE worlds (
  world    TEXT COLLATE "C" PRIMARY KEY,
  head_seq BIGINT NOT NULL
);

CREATE TABLE meta (
  schema_version BIGINT NOT NULL
);

INSERT INTO meta (schema_version) VALUES (1);
"#;

/// Statements that add the version-2 unique partial index on keyed slot starts.
const MIGRATION_2: &str = r#"
CREATE UNIQUE INDEX facts_slot_start
  ON facts (world, timeline, observer, subject, key, valid_from)
  WHERE key IS NOT NULL;
UPDATE meta SET schema_version = 2;
"#;

/// Forward-only migration batches, applied in order.
const MIGRATIONS: &[PostgresMigration] = &[
    PostgresMigration {
        version: 1,
        statements: MIGRATION_1,
    },
    PostgresMigration {
        version: 2,
        statements: MIGRATION_2,
    },
];

/// Returns the ordered migration batches. See [`PostgresMigration`].
pub(crate) fn migrations() -> &'static [PostgresMigration] {
    MIGRATIONS
}

/// Creates the schema on a fresh database, or checks `meta.schema_version` on an existing one.
///
/// Takes advisory lock [`MIGRATION_ADVISORY_KEY`] for the whole transaction, released on
/// commit or rollback. A missing `meta` table runs every batch in order. An equal version
/// commits with no further statements. A greater version rolls back with no `CREATE`,
/// `INSERT`, or `UPDATE` issued and returns [`PalaceError::SchemaTooNew`]. A lower version
/// runs each batch newer than the stored one, in order.
pub(crate) fn open_or_migrate(client: &mut postgres::Client) -> Result<(), PalaceError> {
    let mut tx = client
        .transaction()
        .map_err(|_| PalaceError::StoreUnavailable)?;
    tx.execute(
        "SELECT pg_advisory_xact_lock($1)",
        &[&MIGRATION_ADVISORY_KEY],
    )
    .map_err(|_| PalaceError::StoreUnavailable)?;

    let meta_exists: bool = tx
        .query_one("SELECT to_regclass('meta') IS NOT NULL", &[])
        .map_err(|_| PalaceError::StoreUnavailable)?
        .get(0);

    if !meta_exists {
        for migration in MIGRATIONS {
            tx.batch_execute(migration.statements)
                .map_err(|_| PalaceError::StoreUnavailable)?;
        }
        tx.commit().map_err(|_| PalaceError::StoreUnavailable)?;
        return Ok(());
    }

    let stored: i64 = tx
        .query_one("SELECT schema_version FROM meta", &[])
        .map_err(|_| PalaceError::StoreUnavailable)?
        .get(0);

    if stored == CURRENT_SCHEMA_VERSION {
        tx.commit().map_err(|_| PalaceError::StoreUnavailable)?;
        return Ok(());
    }
    if stored > CURRENT_SCHEMA_VERSION {
        tx.rollback().map_err(|_| PalaceError::StoreUnavailable)?;
        return Err(PalaceError::SchemaTooNew);
    }

    for migration in MIGRATIONS {
        if migration.version > stored {
            tx.batch_execute(migration.statements)
                .map_err(|_| PalaceError::StoreUnavailable)?;
        }
    }
    tx.commit().map_err(|_| PalaceError::StoreUnavailable)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::CURRENT_SCHEMA_VERSION;
    use crate::{Palace, PalaceError};

    fn require_test_url() -> String {
        match std::env::var("PALACE_TEST_POSTGRES_URL") {
            Ok(value) if !value.is_empty() => value,
            _ => panic!("PALACE_TEST_POSTGRES_URL must be set to run Postgres tests"),
        }
    }

    fn admin_client(url: &str) -> postgres::Client {
        postgres::Client::connect(url, postgres::NoTls).unwrap()
    }

    static SCHEMA_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn unique_schema() -> String {
        let n = SCHEMA_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("palace_schema_{}_{n}", std::process::id())
    }

    fn schema_url(base: &str, schema: &str) -> String {
        let sep = if base.contains('?') { "&" } else { "?" };
        format!("{base}{sep}options=-csearch_path={schema}")
    }

    fn create_schema(admin: &mut postgres::Client, schema: &str) {
        admin.batch_execute(&format!("CREATE SCHEMA {schema}")).unwrap();
    }

    fn drop_schema(admin: &mut postgres::Client, schema: &str) {
        admin
            .batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
            .unwrap();
    }

    fn schema_version_in(admin: &mut postgres::Client, schema: &str) -> i64 {
        admin
            .query_one(&format!("SELECT schema_version FROM {schema}.meta"), &[])
            .unwrap()
            .get(0)
    }

    fn fact_payload_and_valid_to(
        admin: &mut postgres::Client,
        schema: &str,
    ) -> (Vec<u8>, Option<Vec<u8>>) {
        let row = admin
            .query_one(
                &format!("SELECT payload, valid_to FROM {schema}.facts WHERE fact_id = 1"),
                &[],
            )
            .unwrap();
        (row.get(0), row.get(1))
    }

    #[test]
    fn host_applied_migrations_match_library_open() {
        let base_url = require_test_url();
        let mut admin = admin_client(&base_url);
        let host_schema = unique_schema();
        let library_schema = unique_schema();
        create_schema(&mut admin, &host_schema);
        create_schema(&mut admin, &library_schema);

        admin
            .batch_execute(&format!("SET search_path TO {host_schema}"))
            .unwrap();
        for migration in crate::postgres::schema::migrations() {
            admin.batch_execute(migration.statements).unwrap();
        }
        admin.batch_execute("SET search_path TO public").unwrap();
        let host_version = schema_version_in(&mut admin, &host_schema);

        let library_url = schema_url(&base_url, &library_schema);
        let palace = Palace::open_postgres(&library_url).unwrap();
        drop(palace);
        let library_version = schema_version_in(&mut admin, &library_schema);

        assert_eq!(host_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(library_version, CURRENT_SCHEMA_VERSION);

        for relation in [
            "log",
            "facts",
            "worlds",
            "meta",
            "facts_lookup",
            "log_pair",
            "facts_slot_start",
        ] {
            let exists: bool = admin
                .query_one(
                    "SELECT to_regclass($1) IS NOT NULL",
                    &[&format!("{host_schema}.{relation}")],
                )
                .unwrap()
                .get(0);
            assert!(exists, "host schema missing relation {relation}");
        }

        drop_schema(&mut admin, &host_schema);
        drop_schema(&mut admin, &library_schema);
    }

    #[test]
    fn reopen_runs_no_migration() {
        let base_url = require_test_url();
        let mut admin = admin_client(&base_url);
        let schema = unique_schema();
        create_schema(&mut admin, &schema);
        let url = schema_url(&base_url, &schema);

        let first = Palace::open_postgres(&url).unwrap();
        admin
            .execute(
                &format!(
                    "INSERT INTO {schema}.worlds (world, head_seq) VALUES ('wheel-of-time', 1)"
                ),
                &[],
            )
            .unwrap();
        admin
            .execute(
                &format!(
                    "INSERT INTO {schema}.log (world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at) \
                     VALUES ('wheel-of-time', 1, 'assert', NULL, 'main', 'rand', 'moiraine', NULL, '\\x01', '\\x70', 0)"
                ),
                &[],
            )
            .unwrap();
        admin
            .execute(
                &format!(
                    "INSERT INTO {schema}.facts (world, fact_id, timeline, observer, subject, key, valid_from, valid_to, payload) \
                     VALUES ('wheel-of-time', 1, 'main', 'rand', 'moiraine', NULL, '\\x01', NULL, '\\x70')"
                ),
                &[],
            )
            .unwrap();
        drop(first);

        let before_version = schema_version_in(&mut admin, &schema);
        let (before_payload, before_valid_to) = fact_payload_and_valid_to(&mut admin, &schema);

        let second = Palace::open_postgres(&url).unwrap();
        drop(second);

        let after_version = schema_version_in(&mut admin, &schema);
        let (after_payload, after_valid_to) = fact_payload_and_valid_to(&mut admin, &schema);

        assert_eq!(before_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(after_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(before_payload, after_payload);
        assert_eq!(before_valid_to, after_valid_to);

        drop_schema(&mut admin, &schema);
    }

    #[test]
    fn newer_schema_version_is_rejected() {
        let base_url = require_test_url();
        let mut admin = admin_client(&base_url);
        let schema = unique_schema();
        create_schema(&mut admin, &schema);
        let url = schema_url(&base_url, &schema);

        let palace = Palace::open_postgres(&url).unwrap();
        admin
            .execute(
                &format!(
                    "INSERT INTO {schema}.worlds (world, head_seq) VALUES ('wheel-of-time', 1)"
                ),
                &[],
            )
            .unwrap();
        admin
            .execute(
                &format!(
                    "INSERT INTO {schema}.log (world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at) \
                     VALUES ('wheel-of-time', 1, 'assert', NULL, 'main', 'rand', 'moiraine', NULL, '\\x01', '\\x70', 0)"
                ),
                &[],
            )
            .unwrap();
        admin
            .execute(
                &format!(
                    "INSERT INTO {schema}.facts (world, fact_id, timeline, observer, subject, key, valid_from, valid_to, payload) \
                     VALUES ('wheel-of-time', 1, 'main', 'rand', 'moiraine', NULL, '\\x01', NULL, '\\x70')"
                ),
                &[],
            )
            .unwrap();
        drop(palace);

        admin
            .execute(
                &format!(
                    "UPDATE {schema}.meta SET schema_version = {}",
                    CURRENT_SCHEMA_VERSION + 1
                ),
                &[],
            )
            .unwrap();

        let error = match Palace::open_postgres(&url) {
            Ok(_) => panic!("expected SchemaTooNew"),
            Err(error) => error,
        };
        assert_eq!(error, PalaceError::SchemaTooNew);
        assert_eq!(error.code(), "schema_too_new");

        let version = schema_version_in(&mut admin, &schema);
        assert_eq!(version, CURRENT_SCHEMA_VERSION + 1);
        let (payload, valid_to) = fact_payload_and_valid_to(&mut admin, &schema);
        assert_eq!(payload, vec![0x70]);
        assert_eq!(valid_to, None);

        drop_schema(&mut admin, &schema);
    }

    #[test]
    fn concurrent_opens_on_a_fresh_schema_succeed() {
        let base_url = require_test_url();
        let mut admin = admin_client(&base_url);
        let schema = unique_schema();
        create_schema(&mut admin, &schema);
        let url = schema_url(&base_url, &schema);

        let url_a = url.clone();
        let url_b = url.clone();
        let a = std::thread::spawn(move || Palace::open_postgres(&url_a));
        let b = std::thread::spawn(move || Palace::open_postgres(&url_b));
        let result_a = a.join().unwrap();
        let result_b = b.join().unwrap();
        assert!(result_a.is_ok());
        assert!(result_b.is_ok());

        let count: i64 = admin
            .query_one(&format!("SELECT COUNT(*) FROM {schema}.meta"), &[])
            .unwrap()
            .get(0);
        assert_eq!(count, 1);
        let version = schema_version_in(&mut admin, &schema);
        assert_eq!(version, CURRENT_SCHEMA_VERSION);

        drop_schema(&mut admin, &schema);
    }
}
