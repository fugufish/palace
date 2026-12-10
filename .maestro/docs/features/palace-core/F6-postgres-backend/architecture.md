# Postgres backend
**Status:** Approved
**Feature:** F6 Postgres backend (#10)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@2d15c2d4dd989ccb0eef409b7e90240fd1d7ba64
**User-visible:** no — library API and contributor tooling only; the PRD says F6 changes no user interface

F6 stores the same log and facts cache on Postgres and runs the F2–F5 conformance bodies against it. The PRD section is "F6. Postgres backend". Lock and sequence allocation stay the design's: one transaction per write, `SELECT ... FOR UPDATE` on the world's `worlds` row, `seq` taken from `head_seq`, no Postgres sequence. The design's [Writes and ordering](../../../../../docs/design.md#writes-and-ordering) and [Migrations](../../../../../docs/design.md#migrations) own that mechanism. This document is how F6 builds it on the F5 store.

Depends on F5 (`Palace`, the private `Backend` trait, schema version 2, `replay_pair`, `plan_keyed_assert`, `plan_invalidate`, and `tests/conformance/`). F7 exports a world from this backend. F8 binds `open_postgres`. F10 times current-state recall on it. No UX document and no sign-off sheet follow from the user-visible line. Every product scenario is an automated library test. QA reaches them by starting `compose.yaml` (Postgres 16), setting `PALACE_TEST_POSTGRES_URL` to that database, and running plain `cargo test`. Each test creates and drops its own schema. `docker compose down -v` drops leftover schemas after a killed run. No seed data, throwaway accounts, feature flags, or product reset step.

Verified on this tree at `2d15c2d`: `Backend` is the private object-safe trait in `crates/palace/src/palace.rs` (lines 8–23) with `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `worlds_rows`, `fact_rows`, and `overwrite_fact_payload`. `Palace::from_backend` is `pub(crate)` (line 32). `open_sqlite` is the only constructor (lines 37–40). `postgres = []` in `crates/palace/Cargo.toml` (line 19) and `default = ["sqlite"]` (line 17). `CURRENT_SCHEMA_VERSION` is 2 and `facts_slot_start` is the partial unique index (`crates/palace/src/sqlite/schema.rs`, lines 4 and 52–57). `replay_pair` is crate-private (`crates/palace/src/replay.rs`). `.github/workflows/ci.yml` runs `cargo test` and does not start a database. `crates/palace/src/layout.rs` (lines 76–86) fails if `ci.yml` contains `services:`, `compose`, `PALACE_TEST_POSTGRES_URL`, or `--features`. `.maestro/config.yml` line 7 is `test_command: cargo test`.

Verified outside the tree, for this draft: PostgreSQL 16 `byteacmp` (`src/backend/utils/adt/varlena.c` on `REL_16_STABLE`) compares `bytea` with `memcmp` and, when the common prefix is equal, sorts the shorter value first. `postgres` 0.19.15 (crates.io, 2026-12-03) is a synchronous client with MSRV 1.85. Its `Config::connect_timeout` takes a `Duration`, `get_connect_timeout` returns `Option<&Duration>`, and an unset timeout means no client-side cap, applied per resolved address (`config.rs`). `r2d2_postgres` 0.18.2 depends on `postgres` 0.19 and `r2d2` 0.8. r2d2 0.8.10's builder defaults are `max_size` 10, `min_idle` `None` (which means `min_idle` equals `max_size`), and `connection_timeout` 30 seconds (`config.rs`). `Pool::build` waits only until `min_idle` connections exist, so `min_idle` 0 returns without connecting (`lib.rs`, `wait_for_initialization`). A failed `ManageConnection::connect` is rescheduled by the pool worker: the first retry waits at least 200ms, then the delay doubles, capped at `connection_timeout / 2`, and that loop has no deadline of its own (`lib.rs`, `add_connection`). `Pool::get` is what stops, after `connection_timeout`, and returns a timeout error carrying the last connect error. A local `cargo test` of a crate that dev-depends on itself with an optional feature enabled that feature for both the unit-test build and the integration-test build.

## Decisions

### One r2d2 pool of blocking `postgres` connections per handle

`Palace::open_postgres` is the Postgres constructor. It is `#[cfg(feature = "postgres")]`, next to `open_sqlite`. The `postgres` cargo feature stays off by default and gains the client and the pool:

```toml
postgres = { version = "0.19", optional = true }
r2d2 = { version = "0.8", optional = true }
r2d2_postgres = { version = "0.18", optional = true }

[features]
default = ["sqlite"]
sqlite = ["dep:rusqlite"]
postgres = ["dep:postgres", "dep:r2d2", "dep:r2d2_postgres"]
```

The backend holds `r2d2::Pool<r2d2_postgres::PostgresConnectionManager<postgres::NoTls>>`. The pool is `Send + Sync`, so `Backend: Send + Sync` holds without a mutex around it. Each operation on the returned handle checks out one connection, runs one transaction, and returns the connection when the guard drops. `open` does not check out of the pool. Two operations on one handle run at the same time when the pool has a free connection. Writes to different worlds do not share a Rust lock. They block each other only when Postgres row locks conflict, which is the same world.

The pool is built with `max_size` 8 and `min_idle` `Some(0)`. Eight is enough for the two-world lock test on one handle (one checked-out connection blocked on world A, a second checked out for world B). Zero idle means `Pool::build` returns without opening a connection. r2d2's `connection_timeout` stays at the builder default, 30 seconds. It is how long a later `Pool::get` waits when every connection is checked out, or when a replacement connection cannot be established. It is not the timeout for `open`. SQL waits are unbounded: the session sets neither `statement_timeout` nor `lock_timeout`. The PRD sets no statement timeout, and the world-A lock test has to wait until the raw session commits.

`open_postgres(&str)` parses the string with `postgres::Config::from_str`. The string is a `postgres://` or `postgresql://` URL, or any other form `Config::from_str` accepts. The library does not read `PALACE_TEST_POSTGRES_URL`. That variable is test-only. A parse failure becomes `store_unavailable` before any socket is opened. `PalaceError`'s display text stays "store is unavailable" and does not include the URL or the password.

After a successful parse, if `get_connect_timeout()` is `None`, open calls `connect_timeout(Duration::from_secs(3))`. The constant is `OPEN_CONNECT_TIMEOUT` in `crates/palace/src/postgres/mod.rs`, next to the pool sizes. A URL or keyword string that already sets `connect_timeout` keeps that value. The same `Config` is what the pool manager uses, so later connections share it. The 3-second default is a per-address socket cap. `127.0.0.1` is one address. A hostname that resolves to several addresses can spend the cap on each.

Open then calls `config.connect(postgres::NoTls)` once and runs the migration transaction on that `Client`. A refused connection, an authentication failure, `sslmode=require`, and a connect timeout all become `store_unavailable` from that single call. There is no second attempt and no `Pool::get`. The client is dropped when the transaction finishes. Open builds the pool only after that transaction commits: `PostgresConnectionManager::new(config, NoTls)`, `max_size(8)`, `min_idle(Some(0))`, and `connection_timeout` left at 30 seconds. With `min_idle` 0, `Pool::build` does not connect. A failed connect, a migration error, or `SchemaTooNew` returns `Err` and does not construct a pool, so no r2d2 worker keeps retrying after `open` has returned.

`open_postgres` takes no pool builder and no TLS mode. The sizes and `OPEN_CONNECT_TIMEOUT` are constants in `crates/palace/src/postgres/mod.rs`.

Rejected: an async client (`tokio-postgres`, `deadpool-postgres`, `sqlx`). The public API is blocking and the host must not start a runtime. The PRD and the design both say the Postgres client is blocking.
Rejected: one connection in a `Mutex`, which is what SQLite does. SQLite has one writer for the whole file. Postgres does not. A mutex would make a write to world B wait for a write to world A on the same handle, and the `pg_locks` criterion would fail.
Rejected: a fresh connection per call. Migration checks and pool setup would run on every operation, and the handle would not match F2's "opened once" shape.
Rejected: `Pool::new`, the r2d2 default. `min_idle` defaults to `max_size` (10), so every `open` would connect ten times. Parallel `cargo test` would exhaust Postgres `max_connections`.
Rejected: migrating through the first `Pool::get`. With `min_idle` 0, `Pool::build` does not connect, and `get` waits the full 30-second `connection_timeout` while the worker retries a refused `connect` (first retry at least 200ms, then doubling, capped at 15 seconds, with no deadline on the worker). A closed port would return `store_unavailable` only after 30 seconds, and a down database would hang host startup for the same 30 seconds.
Rejected: shortening r2d2's `connection_timeout` to a few seconds. That duration is also how long `Pool::get` waits for a free connection when the pool is saturated. A healthy database with more than eight concurrent operations on one handle would then become `store_unavailable` after a few seconds. The 30-second checkout wait stays.
Rejected: setting `connect_timeout` on the `Config` and still migrating through `Pool::get`. The postgres timeout bounds each TCP attempt. It does not stop the r2d2 worker, which reschedules after every failure until `Pool::get` hits `connection_timeout`. A refused port would still take 30 seconds.
Rejected: `min_idle` of 1 so that `Pool::build` is the proving connection. `build` waits on the same `connection_timeout` and the same retry loop, and every successful open would keep an idle connection that `min_idle` 0 is there to avoid.
Rejected: inserting the migration `Client` into the pool. r2d2 has no supported way to donate an existing connection. Open drops the client, and the pool connects on first use.
Rejected: a public pool-size or TLS argument on `open_postgres`. It would put `r2d2` or a TLS crate in the signature F8 has to bind. Hosts that need a different size or TLS are a later change. The risk is recorded below.
Rejected: `postgres-native-tls` in v1. Compose and CI do not use TLS. A URL that requires TLS fails as `store_unavailable`.

### The existing private `Backend`, with Postgres SQL and the shared Rust planners

`PostgresBackend` implements the `Backend` trait already declared in `palace.rs`. No public `Store` trait, no backend enum, and no generic `Palace<B>`. Those alternatives were rejected in F2 and stay rejected. `Palace` methods forward as they do today.

The Postgres module does not re-encode keyed abutment, invalidate range checks, revert activity, or historical `previous` and `earlier`. It loads rows, calls `plan_keyed_assert`, `plan_invalidate`, `inactive_seqs`, `replay_pair`, `held_at`, `previous_id`, and `earlier_for`, and writes the rows those functions describe. SQL placeholders are `$1` style. The statement text is not shared with SQLite. The rules are.

`recorded_at_millis` moves from `sqlite/mod.rs` to a new `crates/palace/src/clock.rs` (`pub(crate)`). Both backends call it. `require_non_empty` moves to `palace.rs` as `pub(crate)` and both backends call it before taking a connection. Empty `world`, `observer`, `subject`, or a present empty `key` still returns `EmptyArgument` with no transaction opened.

Current-state `recall` and `recall_all` keep the indexed `facts` query, including the `previous` subselect, and do not read `log`. `None` and `Some(head)` take that path. `Some(0)` returns an empty list and reads neither table. `Some(n)` with `0 < n < head` loads the same log columns F5 loads and calls `replay_pair`. `recall_all` still groups by subject in Rust after one statement. `n > head` returns `SeqOutOfRange` and writes nothing.

Reads open `BEGIN ISOLATION LEVEL REPEATABLE READ` and do not take `FOR UPDATE`. One read's `head_seq` and its `facts` or `log` query then share a snapshot. Writes open a plain `BEGIN` (read committed) and take the row lock below. A read never inserts a `worlds` row.

`ReplayError::Conflict` on `revert` is `RevertConflict`. `ReplayError::Unavailable` on `revert` is `StoreUnavailable`. Both replay errors on a historical read are `StoreUnavailable`. That is the F5 mapping, unchanged.

Rejected: a second planner in SQL (`WITH RECURSIVE`, or abutment written as `UPDATE`). F5 rejected that so both backends would call one Rust module. F6 is that second backend.
Rejected: serializable isolation for writes. The row lock already makes commit order match sequence order. Serializable would add `40001` failures the API has no code for, and those would surface as `store_unavailable` under the 20-writer test.
Rejected: read committed for reads. In that isolation each statement sees a new snapshot, so `head_seq` and the following `facts` query can observe different commits. SQLite's deferred read is one snapshot. Repeatable read is the Postgres match, and a read-only repeatable-read transaction does not raise a serialization error.

### A write locks the world row and takes `seq` from `head_seq`

Every write (`assert`, `invalidate`, `revert`, and the payload-overwrite probe) checks out one connection and runs one transaction. Before any log or facts change:

```sql
INSERT INTO worlds (world, head_seq) VALUES ($1, 0)
ON CONFLICT (world) DO NOTHING;

SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE;
```

`new_seq` is `head_seq + 1`, via `checked_add`. Overflow is `StoreUnavailable`. The id of a new fact is that same `new_seq`. The transaction then does the work SQLite does inside `BEGIN IMMEDIATE`: the keyed or invalidate plan, the log insert, the facts update or the pair delete-and-replay, and then:

```sql
UPDATE worlds SET head_seq = $2 WHERE world = $1;
```

Commit makes the log row, the facts change, and the new head visible together. Rollback, including a domain error after the `INSERT ... ON CONFLICT`, removes the `head_seq` 0 row if this transaction inserted it. A rejected call on a world that had no committed entry still leaves the worlds probe at 0.

No statement calls `nextval`. There is no `SEQUENCE` and no `SERIAL` column. `seq` and `fact_id` are the `BIGINT` values the transaction just computed.

The lock is one row. A transaction locks only the world it is writing. A write to world B does not wait on a lock held on world A. Lock order is a single row, so two worlds cannot deadlock. The first writer of a world inserts the row and locks it in the same transaction; a second writer blocks in `SELECT ... FOR UPDATE` until the first commits, then reads the committed head. Sequence order equals commit order because the head is incremented under that lock and the log row commits with it.

`assert` and `invalidate` stay incremental, as in F5. `revert` still validates the target, trial-replays the pair, and on `Ok` inserts one `log` row, deletes that pair's `facts`, inserts the replayed facts, and updates the head. `facts_slot_start` is the same backstop as on SQLite: the planner returns `duplicate_start` before the insert, and a unique-index violation is `StoreUnavailable`.

Rejected: a Postgres sequence or `INSERT ... RETURNING` from a sequence. The design says sequences can commit out of order and would break reproducible reads. The PRD points at that section.
Rejected: locking with `LOCK TABLE worlds`. That would block every world. The design's lock is the one world's row.
Rejected: skipping the `INSERT ... ON CONFLICT` and using a savepoint when the row is missing. The insert-then-lock is one shape for the first writer and every later writer, and it does not depend on catching a Postgres error code to discover that the world is new.

### Positions stay `bytea`; text order is the C collation

`Position::to_bytes` is stored in `bytea` for `log.at`, `facts.valid_from`, and `facts.valid_to`. Payloads are `bytea`. PostgreSQL 16 compares `bytea` with `memcmp` and orders a shorter value first when it is a prefix. That is the position order the design states (`docs/design.md`, line 62): sign-bit-flipped big-endian components, shorter prefix first. Current-state `ORDER BY valid_from, fact_id` therefore matches Rust `Position` order. The historical path still decodes and compares `Position` in Rust. F6 does not add a second position encoding.

Every `TEXT` column is declared `COLLATE "C"`: `world`, `op`, `timeline`, `observer`, `subject`, `key`, and `worlds.world`. The C collation is built into every database, independent of the locale Compose or a host database was initialized with. Under C, `=` and `ORDER BY` on text are byte order, which is Rust's `Ord` for `str`. `recall_all`'s current-state `ORDER BY subject, valid_from, fact_id` then matches the historical path, which sorts subjects in Rust. The F5 risk that a host collation would disagree with Rust is closed by the column definition, not by the Compose locale.

Integer columns are `BIGINT`, not `INTEGER`. Postgres `INTEGER` is int4. `recorded_at` is Unix milliseconds and does not fit in int4. `seq`, `fact_id`, `target_seq`, `head_seq`, and `schema_version` are i64 in Rust, the same width SQLite's `INTEGER` already has.

The version-2 index is the same predicate as SQLite, in Postgres syntax:

```sql
CREATE UNIQUE INDEX facts_slot_start
  ON facts (world, timeline, observer, subject, key, valid_from)
  WHERE key IS NOT NULL;
```

`facts_lookup` and `log_pair` keep the design's column lists. Index names stay `facts_lookup`, `log_pair`, and `facts_slot_start` so the explain test can name `facts_lookup`.

Rejected: sorting current-state `recall_all` in Rust after an unordered fetch. The indexed query already has an `ORDER BY`. The column collation makes that `ORDER BY` match Rust, including non-ASCII subjects. The F5 cases only use ASCII; the column is what makes a host database agree too.
Rejected: relying on the Compose database locale (`en_US.UTF-8` or C). A host database would not inherit it, and the shared cases would pass in CI while ordering differently for that host.
Rejected: `INTEGER` to mirror the design's word. The design says the backends differ in column types. int4 overflows on `recorded_at` and truncates a `u64` seq the API already treats as `i64`.

### Migrations are ordered SQL the host can run; open takes one advisory lock

Postgres schema version is 2, the same logical schema as SQLite. F6 adds no column and no third migration. SQLite's `MIGRATION_1` and `MIGRATION_2` stay as they are. The Postgres text is a separate list because the types differ and because each batch also writes `schema_version`. SQLite's runner writes the version itself; the host never sees those statements. The Postgres host does. Putting the version write inside the batch means running the batches, in order, is the whole migration.

`CURRENT_SCHEMA_VERSION` in `crates/palace/src/postgres/schema.rs` is `2`. The public surface is:

```rust
pub struct PostgresMigration {
    pub version: i64,
    pub statements: &'static str,
}

impl Palace {
    #[cfg(feature = "postgres")]
    pub fn postgres_migrations() -> &'static [PostgresMigration];
}
```

Batch 1 creates `log`, `facts`, `worlds`, and `meta`, the `log_pair` and `facts_lookup` indexes, and `INSERT INTO meta (schema_version) VALUES (1)`. Batch 2 creates `facts_slot_start` and `UPDATE meta SET schema_version = 2`. There is no `IF NOT EXISTS` and no `CREATE INDEX CONCURRENTLY`. `CONCURRENTLY` cannot run inside the transaction open uses. A second run of batch 1 fails with "relation already exists", which is how a test shows that a later open did not run it.

`open` runs the migration on the `Client` from the single `Config::connect` above. It sets no search path of its own and does not check a connection out of the pool. The pool is built only after this transaction commits, so the client is gone before any pooled connection exists. A rollback drops the client and returns `Err` with no pool. The transaction is:

1. `SELECT pg_advisory_xact_lock(8097872770524053505)`. The constant is `MIGRATION_ADVISORY_KEY` in `postgres/schema.rs` (`0x7061_6C61_6365_0001`). It is released on commit or rollback. The decimal value is part of the doc comment on `postgres_migrations` so a host can take the same lock.
2. `SELECT to_regclass('meta')`. Null means a fresh schema. Run every batch in order and commit.
3. Otherwise `SELECT schema_version FROM meta`. Equal to 2: commit with no further statements. Greater than 2: roll back and return `SchemaTooNew`. The transaction has not issued `CREATE`, `INSERT`, or `UPDATE`. Less than 2: run each batch whose `version` is greater than the stored one, in order, and commit. No F6 database is created at version 1 by the library (batch 1 and 2 run together). The branch exists so a later migration can append a batch, and so a test can apply batch 1 by hand and watch open apply batch 2.

Two opens of one fresh schema both take the advisory lock. The second waits, then sees `schema_version` 2 and runs nothing. Tables are created once. The lock key is one constant for the whole database, so opens of different schemas also wait, but only for the duration of this DDL transaction, not for later operations. Writes do not take the advisory lock.

The library does not create schemas and does not change `search_path`. Unqualified names land in the connection's `search_path`, which is `public` unless the URL sets it. Tests set it. A host that wants a private schema sets `search_path` on the URL (`options=-csearch_path=...`) or in their own session before applying `postgres_migrations()`. A host that applies the batches itself should take `pg_advisory_xact_lock(8097872770524053505)` in that same transaction. A migration step that runs while nothing else is opening the database is still correct without the lock. Open remains correct either way.

Rejected: a migration crate (`refinery`, `sqlx::migrate`). F2 rejected that for SQLite. The host contract is the statement list, which Ecto or any other runner can execute without linking `postgres`.
Rejected: `pg_advisory_lock` (session-scoped). Open's migration client is dropped, so a session lock on that client would end with the drop. The statement in the `postgres_migrations` doc is the one a host copies, and a session lock in the host's session would survive the host's transaction and block later opens until that session disconnects. `pg_advisory_xact_lock` ends with the transaction for both.
Rejected: per-schema lock keys. A single constant is the value the host doc can print. DDL is short. Parallel tests wait only while two opens migrate.
Rejected: sharing SQLite's SQL strings. The dialects differ (`BLOB` versus `BYTEA`, `?` versus `$1`, and the version write). Sharing them would make one backend's migration text lie about the other.

### Plain `cargo test` enables `postgres` by depending on this crate

`crates/palace/Cargo.toml` gains a dev-dependency on itself:

```toml
palace = { path = ".", features = ["postgres"] }
postgres = { version = "0.19" }
```

`postgres` is also a dev-dependency so `tests/conformance/postgres.rs` can open an admin connection. Integration tests cannot name a normal dependency of the library. The path dev-dependency has no `version` key.

Verified locally: a crate that dev-depends on itself with `features = ["extra"]` sees that feature in `cargo test` unit tests and integration tests. Cargo does not use dev-dependencies when compiling the library for `cargo build`, so a consumer who depends on `palace` with default features still builds SQLite only. The `postgres` feature stays available and disabled in that build. This matches the PRD's "Plain cargo test" risk: a Cargo alias cannot shadow `test`, and the test build is the arrangement that turns the feature on.

`layout.rs` today asserts `cfg!(not(feature = "postgres"))` and exact manifest tables. Under `cargo test` the `postgres` feature is on, so that assertion is false and the test fails. The same change that adds the dev-dependency updates the test: the manifest text still requires `default = ["sqlite"]` and a `postgres` feature that is not in the default list, and the `cfg` assertion records that the test build has both `sqlite` and `postgres`. The F1 criterion is about the default build. The manifest is what a consumer resolves. The `cfg` inside `cargo test` is the test build, and after this feature it is supposed to include Postgres.

`cargo publish` of a self dev-dependency is a known Cargo failure (cargo issue 15151, since 1.84, when a version key is present). This line has no version key. Path-only dev-dependencies are omitted from a published package. v1 does not publish to crates.io. A later publishing PRD replaces this line with a workspace test member before the first publish. That is a risk, not an F6 alternative.

Rejected: a workspace member such as `crates/palace-postgres-tests`. It cannot call `cases::` functions without moving the suite out of `crates/palace/tests/conformance/`, which is where F2 put the shared bodies. The self dev-dependency keeps `conformance_suite!(Postgres)` in that crate.
Rejected: `[[test]] required-features = ["postgres"]` and `#[ignore]`. Cargo skips `required-features` tests when the feature is off. The PRD says an ignored Postgres case does not meet the criterion. Plain `cargo test` with the variable unset must run those cases and fail.
Rejected: `cargo test --features postgres` in CI. `layout.rs` forbids `--features` in `ci.yml`, and the PRD's CI criterion is plain `cargo test`.

### Each test uses its own schema; an unset URL fails the process

`PALACE_TEST_POSTGRES_URL` is read only by tests. The helper panics if the variable is missing or empty. The panic message contains the exact text `PALACE_TEST_POSTGRES_URL`. Every Postgres conformance case and every Postgres unit test that needs the database calls the helper from setup. None of those tests is `#[ignore]`, and none is `cfg`-gated on the variable. `cargo test` then exits non-zero, and the output names the variable. SQLite tests still run; the process fails because the Postgres tests fail.

The helper lives in two places that cannot share a `pub(crate)` function: `crates/palace/src/postgres/mod.rs` under `#[cfg(test)]` for unit tests, and `crates/palace/tests/conformance/postgres.rs` for the harness. Both messages contain `PALACE_TEST_POSTGRES_URL`.

`Harness::new` for Postgres creates a schema named `palace_<pid>_<n>` using the process id and an atomic counter. The name is `[a-z0-9_]+`. An admin connection on the base URL runs `CREATE SCHEMA`. `open` calls `Palace::open_postgres` with the same URL plus `options=-csearch_path=<schema>` (appended with `?` or `&`). The contributed URL must not already set `options`. `CONTRIBUTING.md` and CI use a URL without `options`. `Drop` runs `DROP SCHEMA IF EXISTS <schema> CASCADE` on the admin connection, including when a test panics. A killed process can leave a schema. `CONTRIBUTING.md` says `docker compose down -v` removes them.

One schema per test is what lets `cargo test` run cases in parallel against one database. A shared `public` schema would make two cases see each other's worlds.

The closed-port test does not read the variable. It calls `open_postgres("postgres://127.0.0.1:1/palace")` and expects `Err(PalaceError::StoreUnavailable)` with `code()` `store_unavailable`, and it asserts that the call returns in under 3 seconds. Port 1 on `127.0.0.1` is closed, so the one `Config::connect` returns connection-refused without waiting out `OPEN_CONNECT_TIMEOUT`. The 3-second bound is a literal in the test, separate from the library constant, so a regression that waits on r2d2's 30-second `connection_timeout` fails it. The URL sets no `connect_timeout`. Port 1 is not the Compose port. The "given" in the PRD is the situation `open` is in, which the test builds by passing that URL. Pointing the shared variable at a closed port would fail the rest of the suite for a different reason.

Rejected: one database per test (`CREATE DATABASE`). It is slower, it cannot run inside a transaction, and it needs `CREATEDB`. A schema is the isolation the suite needs.
Rejected: truncating `public` between tests. Parallel tests would delete each other's rows.
Rejected: skipping Postgres tests when the variable is unset. That is the ignore behaviour the PRD rejects.

### CI starts `compose.yaml`, and the layout test allows that in the same change

`compose.yaml` at the repository root:

```yaml
services:
  postgres:
    image: postgres:16
    environment:
      POSTGRES_USER: palace
      POSTGRES_PASSWORD: palace
      POSTGRES_DB: palace
    ports:
      - "${PALACE_PG_PORT:-5432}:5432"
    command: ["postgres", "-c", "max_connections=200"]
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U palace -d palace"]
      interval: 2s
      timeout: 5s
      retries: 20
```

The image tag is the Postgres 16 major, which is the Q5 floor. `max_connections` is 200 so parallel tests plus the 20-writer spike stay under the limit. The default of 100 is the risk this number removes. The host port is `${PALACE_PG_PORT:-5432}`: Compose substitutes the `PALACE_PG_PORT` environment variable when the contributor's shell has it set and falls back to `5432` otherwise. The container's own port stays `5432`; only the host-side mapping is configurable. No Rust code reads `PALACE_PG_PORT` — it is a shell-and-Compose-only variable, same as `PALACE_TEST_POSTGRES_URL` is test-only.

`CONTRIBUTING.md` at the repository root tells a contributor to start that file (`docker compose up -d --wait`), and that if port 5432 is already in use on their machine, to export `PALACE_PG_PORT` to a free port before starting Compose, e.g. `PALACE_PG_PORT=5433 docker compose up -d --wait`, then export `PALACE_TEST_POSTGRES_URL` using that same port:

```text
PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace
```

and run `cargo test` from the repository root with no extra flags. It says an unset variable fails the run and names `PALACE_TEST_POSTGRES_URL`. It says `docker compose down` stops the server and `docker compose down -v` drops leftover schemas. Docker is the PRD's external dependency for the Compose file.

`.github/workflows/ci.yml` keeps the F1 job (pull request and push to `main`, `ubuntu-latest`, `actions/checkout@v7`, `dtolnay/rust-toolchain@1.91`). It adds a step `docker compose up -d --wait` and sets `PALACE_TEST_POSTGRES_URL` on the existing `run: cargo test` step. CI sets no `PALACE_PG_PORT`, so Compose's default applies and the runner's port 5432 is always free; the URL on that step stays the literal `postgres://palace:palace@127.0.0.1:5432/palace`. The workflow text does not contain `services:`, `--features`, `--all-features`, `mix test`, or `elixir`. The database comes from the repository's Compose file, not from a GitHub Actions service container.

`layout.rs` is updated in that same change. The CI test still requires the F1 clauses and `run: cargo test`. It starts requiring `compose` and `PALACE_TEST_POSTGRES_URL`. It stops forbidding those two strings. It still forbids `services:`, `--features`, `--all-features`, `mix test`, and `elixir`. It also reads `compose.yaml` and requires `image: postgres:16` — it does not assert any literal host-port text, so the `${PALACE_PG_PORT:-5432}:5432` mapping satisfies it unchanged — reads `CONTRIBUTING.md` and requires the variable name and `cargo test`, and reads `.maestro/config.yml` and requires `test_command: cargo test`. `config.yml` is not edited. The dependency and feature tables in `workspace_matches_f1_floor` and `default_features_enable_sqlite_only` gain the new manifest lines; those tests compare the whole table body and would fail if left on the F1 text.

Rejected: a fixed host port (`5432:5432`). Port 5432 is commonly already bound by another local Postgres instance (as it is on at least one contributor's machine), and `docker compose up` would fail outright rather than degrade gracefully. A variable host port with a default keeps a fresh checkout working with zero configuration while letting a contributor whose port is taken override it with one environment variable.
Rejected: a GitHub Actions `services:` block. It would not run `compose.yaml`, so the CI criterion ("the workflow starts `compose.yaml`") would be unmet, and the layout test keeps `services:` forbidden for that reason.
Rejected: delaying the layout-test edit to a follow-up. The F1 test fails the moment `ci.yml` contains `compose` or the variable. The edit lands in the same change as the workflow.
Rejected: changing `.maestro/config.yml`. The PRD says that command stays `cargo test` until F8 adds `mix test`.

## Reuse

- F2's `Palace`, `Backend`, `from_backend`, and the hidden probes `probe_worlds_rows`, `probe_fact_rows`, and `probe_overwrite_fact_payload`. Postgres implements the same trait methods. The probes stay `#[doc(hidden)]`.
- F5's `replay_pair`, `inactive_seqs`, `held_at`, and `ReplayError`, and F4's `earlier_for` and `previous_id`, and F3's `plan_keyed_assert`, and F4's `plan_invalidate`. The Postgres writer calls them. It does not edit them.
- F5's `conformance_suite` case functions, including `replay_matches_facts_property` and `recall_as_of_canonical_bytes_match_after_later_writes`. The macro moves so both harnesses invoke one list. The case bodies stay free of SQL.
- F2's error variants and display strings. F6 adds no `PalaceError` variant. `StoreUnavailable` and `SchemaTooNew` gain their Postgres callers.
- F1's `Position` encoding. No change to `position.rs`.
- F1's feature names. `default` stays `["sqlite"]`. Only the `postgres` feature's dependency list changes.
- `recorded_at_millis` and `require_non_empty`, moved so both backends call one function.
- none for a public `Store` trait, a Postgres sequence, a third schema version, or a copy of the planners in SQL — those are rejected above.

## Interfaces

`Backend` gains no methods. `PostgresBackend` implements the nine that exist.

```rust
impl Palace {
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError>;

    #[cfg(feature = "postgres")]
    pub fn open_postgres(url: &str) -> Result<Palace, PalaceError>;

    #[cfg(feature = "postgres")]
    pub fn postgres_migrations() -> &'static [PostgresMigration];
}
```

`lib.rs` re-exports `PostgresMigration` under the same `cfg`. `#![deny(missing_docs)]` stays satisfied by documenting `open_postgres`, `postgres_migrations`, and `PostgresMigration`'s fields. The doc comment on `postgres_migrations` includes the advisory-lock constant in decimal and says the batches are forward-only, ordered, and include the `schema_version` write.

Crate-private modules:

- `crates/palace/src/postgres/mod.rs`: `PostgresBackend`, `open`, `OPEN_CONNECT_TIMEOUT`, statement constants (`RECALL_QUERY` and the rest), `map`, the write preamble, and `#[cfg(test)]` helpers and tests.
- `crates/palace/src/postgres/schema.rs`: `CURRENT_SCHEMA_VERSION`, `MIGRATION_ADVISORY_KEY`, the two batches, `open_or_migrate` (takes the `Client` from the direct `Config::connect`; it does not check out of the pool).
- `crates/palace/src/clock.rs`: `recorded_at_millis`.
- `crates/palace/src/lib.rs`: `mod clock` and `#[cfg(feature = "postgres")] mod postgres`.

`tests/conformance.rs` declares `postgres` the same way it declares `sqlite` (`#[path = "conformance/postgres.rs"]`). The `conformance_suite!` macro moves out of `sqlite.rs` into `tests/conformance/suite.rs` and is invoked as `suite::conformance_suite!(Sqlite)` and `suite::conformance_suite!(Postgres)`. `suite.rs` exports it with `pub(crate) use` so both sibling modules call one list. Adding a case remains one line in the macro and one function in `cases.rs`.

`Postgres` in the harness implements `Harness` (`new`, `open`, `worlds_rows`, `fact_rows`, `overwrite_fact_payload`) by calling the public probes. `cases.rs` is not edited except if a literal must still compile, which it does: the public request types do not change.

Boundaries. F6 does not implement `export` or `import`. It does not add an error variant, a schema version above 2, or a column. It does not edit `replay.rs`, `slot.rs`, `invalidate.rs`, `chain.rs`, `position.rs`, or `error.rs`. It does not change SQLite statement text or SQLite's migration runner, apart from calling the moved clock and validation helpers. It does not edit `.maestro/config.yml`. It does not add a postgres example to the root `README.md` doctest: that doctest would need a live server, and the root example stays the SQLite one. `docs/README.md` loses the sentence that F6 is still planned and gains a short paragraph that `open_postgres` exists, that the feature is off by default, and that `cargo test` needs the Compose database.

Files added: `crates/palace/src/postgres/mod.rs`, `crates/palace/src/postgres/schema.rs`, `crates/palace/src/clock.rs`, `crates/palace/tests/conformance/suite.rs`, `crates/palace/tests/conformance/postgres.rs`, `compose.yaml`, `CONTRIBUTING.md`.

Files changed: `crates/palace/Cargo.toml`, `Cargo.lock` (by the manifest resolve, not by hand), `crates/palace/src/lib.rs`, `crates/palace/src/palace.rs`, `crates/palace/src/sqlite/mod.rs` (call the moved helpers), `crates/palace/src/layout.rs`, `crates/palace/tests/conformance.rs`, `crates/palace/tests/conformance/sqlite.rs` (macro invocation only), `.github/workflows/ci.yml`, `docs/README.md`.

## Data flow

A host calls `Palace::open_postgres(url)`. The backend parses the URL, applies the 3-second `connect_timeout` when the URL has none, and calls `Config::connect(NoTls)` once. That client runs the migration transaction under the advisory lock. When the transaction commits, the client is dropped and open builds the pool with the same `Config`, `NoTls`, `max_size` 8, and `min_idle` 0, which does not open another connection. A failed connect, a migration error, or `SchemaTooNew` returns `Err` and builds no pool. The handle keeps the pool and no world, seq, or fact cache. That is the same reading of "no state between calls" as SQLite's single connection: the resource is a connection, not a cached result.

`assert` validates, checks out a connection, inserts the world row if needed, locks it, plans a keyed assert in Rust when `key` is set, inserts the log row and the fact row, updates `head_seq`, and commits. `fact_id` equals `seq`. `invalidate` and `revert` use the same preamble and then the F4 and F5 steps. A revert's trial replay runs after the lock and before the insert. `Conflict` rolls back with `RevertConflict`. `Unavailable` rolls back with `StoreUnavailable`.

Current-state `recall` validates, starts a repeatable-read transaction, reads `head_seq` (0 when the world row is absent), and either returns an empty result or runs `RECALL_QUERY` with `request.at.to_bytes()`. `previous` comes from the subselect. `with_previous` loads earlier facts and calls `earlier_for`. Historical `recall` loads `seq <= n` and calls `replay_pair`, `held_at`, `previous_id`, and `earlier_for`. `recall_all` is the same split, ordered by subject under collation C on the current-state path and by Rust `str` order on the historical path.

Worked example, two worlds, one handle. A raw session has run `SELECT ... FOR UPDATE` on world A's existing `worlds` row and has not committed. The handle's write to A checks out connection 1, passes the `INSERT ... ON CONFLICT`, and waits in `SELECT ... FOR UPDATE`. The handle's write to B checks out connection 2, inserts B's row, locks that row, commits, and returns. `pg_locks` shows A's waiter before the raw session commits. After the raw session commits, A's write reads the locked head, stores `head + 1`, and returns. B's committed seq is unaffected.

Worked example, 20 writers. Twenty handles, one schema, one world, one unkeyed assert each. Each transaction locks the same `worlds` row, so the commits are serial. A committed `seq` is visible only together with its log row. A reader that polls `SELECT seq FROM log WHERE world = $1 ORDER BY seq` in autocommit therefore sees `1..=max` with no gaps, during the run and after it. The twenty results are `fact_id == seq` and the set `1..=20`. `replay_pair` on that pair's log equals `probe_fact_rows`.

Invariants:

- A committed `worlds` row exists only if that world has at least one committed log entry. A rolled-back insert of `head_seq` 0 does not count.
- For one world, committed seqs are a prefix `1..=max(seq)` with no gaps, during a run and after it. `fact_id` of an assert equals its `seq`.
- A write transaction locks at most one `worlds` row. Different worlds do not block each other.
- No Postgres sequence object is read or written.
- Current-state recall reads `facts` and does not read `log`. Historical recall below the head reads `log` and does not read `facts` for the memory list.
- `replay_pair` is the facts written by `revert` and the facts read by a historical recall. `assert` and `invalidate` stay incremental.
- `schema_version` after a successful open is 2. A stored version above 2 leaves every row as it was.
- Two successful opens of one fresh schema create each table once.
- Text order for `subject` is byte order on both the SQL path and the Rust path. `bytea` order for positions is `memcmp` order, shorter prefix first.
- The pool is the only thing the handle keeps between calls. Domain state lives in the database.

## Failure handling

`EmptyArgument`: returned by `require_non_empty` before checkout. No transaction. The log head is unchanged.

`SchemaTooNew`: `meta.schema_version` is greater than 2. The migration transaction has run no `CREATE`, `INSERT`, or `UPDATE`. It rolls back. The advisory lock is released with the rollback. `open` drops the direct client, builds no pool, and returns `Err` with no handle. Rows, including the newer version, stay as they were. `code()` is `schema_too_new`. A migration statement that fails is `StoreUnavailable` on the same path: rollback, drop the client, no pool.

`StoreUnavailable`: URL parse failure; the single `Config::connect` failing (connection refused, authentication failure, TLS required under `NoTls`, or the connect timeout); pool build failure after a successful migration; a later checkout that hits the 30-second `connection_timeout`; a Postgres error that is not one of the domain outcomes; `seq` or a stored id that does not fit in `i64`; `head_seq + 1` overflow; a `facts_slot_start` violation; `replay_pair` returning `Unavailable` on a write; a facts delete-and-insert that hits a constraint; or a payload overwrite whose row count is not 1. A refused connection during `open` is that direct `connect` error, mapped and returned with no retry and no pool. A checkout timeout is a later call, after `open` has returned a handle. `map` is the one translation from `postgres::Error` and `r2d2::Error`. Display text does not include the connection string.

Domain errors from the planners stay the SQLite codes: `duplicate_start`, `fact_not_found`, `invalidate_out_of_range`, `revert_target_missing`, `revert_target_inactive`, `revert_conflict`, `seq_out_of_range`. Each is decided inside the write or read transaction and followed by rollback on a write. A historical read does not return `revert_conflict`.

A crashed connection rolls the in-flight transaction back. Postgres does not commit a prefix of the transaction. On a write, the previous head, log, and facts stay in place. On `open`, the in-flight migration rolls back and no pool is built.

An unset `PALACE_TEST_POSTGRES_URL` is not a `PalaceError`. The test process panics with that name in the message and exits non-zero.

## Risks

- `max_size` 8 and `min_idle` 0 are fixed. A host with more than eight concurrent operations on one handle waits at checkout for up to the 30-second pool timeout, then sees `store_unavailable`, even when Postgres itself is healthy. That wait is `Pool::get` after a successful open. `open` does not use it. The 20-writer test uses twenty handles so it does not depend on this cap. A later API can take a size. This draft does not add one.
- `NoTls` rejects a URL that requires TLS. Hosted databases often require it. Compose does not. The failure looks like any other `store_unavailable`. A later change adds a TLS feature on the optional dependency without turning it on for default consumers.
- The connection string is discarded at the error boundary, but `postgres` may include the host in its own `Debug` if a future caller logs the raw error before `map`. `map` must drop the source error. Tests should not print the URL.
- The self dev-dependency enables `postgres` for every test target of this package, including SQLite unit tests, which then compile the Postgres module as well. That is intended. `cargo build` for a default-features consumer does not. `layout.rs` has to replace `cfg!(not(feature = "postgres"))` with an assertion that the test build has both `sqlite` and `postgres`, and keep the manifest assertion that `default` is sqlite only. Leaving the old `cfg` fails under `cargo test`.
- Publishing the crate with a self dev-dependency is broken or strips the line (Cargo 1.84, issue 15151). v1 does not publish. The publishing PRD has to replace the line with a workspace test member first, or `cargo publish` fails.
- `min_idle` 0 means a successful open holds no pooled connection. The migration client is dropped before the pool is built, so open's extra cost is one short-lived connection, not an idle one. The 20-writer test holds about twenty connections, plus whatever parallel cases hold. `max_connections=200` on Compose is the margin. A contributor running a stock Postgres with `max_connections` 100 can still pass; a much lower cap will fail with `store_unavailable` and look like a test bug.
- The 3-second `connect_timeout` applies only when the URL leaves it unset, and postgres applies it per resolved address. A URL that sets a long `connect_timeout` can still block `open` for that long on a host that drops packets. A refused port still returns immediately, which is what the closed-port test checks. A hostname with several addresses can spend the cap on each.
- Fail-fast is a property of `open`. After a handle exists, a database that then stops accepting connections is a `Pool::get` against the 30-second `connection_timeout`, with the worker retrying in between. The per-attempt `connect_timeout` bounds each of those attempts and does not shorten the checkout wait.
- The property test is 64 trials with a long suffix, now on both backends, each step a network round trip. F5 already set `Config::with_cases(64)`. This draft does not lower it. Wall time of `cargo test` grows by roughly the Postgres half of that body.
- The advisory lock is global to the database. Parallel opens serialize for the DDL transaction only. That is short. A host migration that forgets the lock can race an `open` and produce `store_unavailable` ("relation already exists") rather than a corrupt schema, because DDL is transactional and the batches are not `IF NOT EXISTS`. Retrying open after the host commits succeeds.
- `SET LOCAL enable_seqscan = off` must not leak onto a pooled connection. The explain test uses a raw client and rolls the setting back. A session-level `SET` on a pooled connection would change later plans.
- GitHub-hosted `ubuntu-latest` provides Docker Compose v2. The workflow does not install it. If a runner does not, the fix is a setup step that still does not add `services:` to `ci.yml`.
- Collation C is byte order for UTF-8, matching Rust `str`. It is not linguistic order. Identifiers compare as bytes. That is the F5 requirement ("subject ordering must match Rust's"), not a display collation.
- `PALACE_PG_PORT` and `PALACE_TEST_POSTGRES_URL` are two separate environment variables a contributor must keep in agreement by hand: Compose reads the first for the host-side port mapping, the test helper reads the second as a full URL. Setting one without the other leaves `cargo test` pointed at the wrong port (or at a stray `5432` if another Postgres is already listening there), surfacing as `store_unavailable` or a connection to the wrong database rather than a clear mismatch error. `CONTRIBUTING.md` shows both exports together for that reason. CI sets neither, which is why it is not exposed to this risk.

### Open questions

None. The client, the pool sizes, the single `Config::connect` on open, the 3-second `connect_timeout` default when the URL sets none, the 30-second checkout timeout left in place, the lack of a pool argument on `open`, `NoTls`, the world-row lock, `bytea` and collation C, the host-visible batches, the advisory-lock constant, the self dev-dependency, schema-per-test cleanup, and the layout-test edit are decided above. A reviewer who wants TLS in v1 or a pool argument on `open_postgres` can say so before approval. The implementer follows this draft as written.

## Acceptance tests

`cargo test` at the repository root runs the SQLite suite and the Postgres suite. Postgres cases call the same functions in `cases.rs` as SQLite, including the property test and the reproducibility test. `PALACE_TEST_POSTGRES_URL` unset makes those cases panic with that name. No `--features` flag. `.maestro/config.yml` stays `test_command: cargo test`.

`suite::conformance_suite!(Postgres)` is the shared list. Postgres-only tests, which need `pg_locks`, `EXPLAIN`, or raw `seq` reads, live in `src/postgres/mod.rs` and `src/postgres/schema.rs` so they can use the private query constants and `replay_pair`.

| PRD | Test |
| --- | --- |
| Line 171. The F2–F5 suite, including the property test and the reproducibility test, runs the same case bodies on Postgres and passes. | `suite::conformance_suite!(Postgres)` in `tests/conformance/postgres.rs`, over the unchanged `cases::` functions. `replay_matches_facts_property` and `recall_as_of_canonical_bytes_match_after_later_writes` are in that macro. |
| Line 172. 1,000 live facts. With `enable_seqscan` off for that inspection only, the plan names `facts_lookup`, reads `facts`, and does not read `log`. | `postgres::current_state_recall_uses_facts_lookup_index`. Opens a schema, asserts 1,000 unkeyed facts through `Palace`, then on a raw client runs `BEGIN`, `SET LOCAL enable_seqscan = off`, and `EXPLAIN` of the `pub(crate) RECALL_QUERY` the backend executes. The plan text contains `facts_lookup` and `facts` and does not mention `log`. The transaction rolls back so the setting does not escape. |
| Line 173. Plain `cargo test` runs the Postgres cases. Unset `PALACE_TEST_POSTGRES_URL` exits non-zero and names that variable. Ignoring the cases does not count. | No `#[ignore]` and no `required-features` skip. `Postgres::new` and the unit-test URL helper panic with `PALACE_TEST_POSTGRES_URL` in the message when the variable is missing or empty. The self dev-dependency is what compiles those tests into plain `cargo test`. |
| Line 174. A closed port returns `store_unavailable`. (Q3) | `postgres::open_closed_port_is_store_unavailable`. `Palace::open_postgres("postgres://127.0.0.1:1/palace")` returns `Err(PalaceError::StoreUnavailable)` with `code()` `store_unavailable` in under 3 seconds. The bound is a literal in the test. The URL sets no `connect_timeout`. |
| Line 175. `compose.yaml` is Postgres 16, and the suite passes against it. (Q5) | `layout::compose_file_pins_postgres_16` reads `compose.yaml` and requires `image: postgres:16`. The suite pass is `cargo test` with `PALACE_TEST_POSTGRES_URL` pointed at that database, which is what CI does. |
| Line 176. 20 concurrent writers into one world. Every assert is stored. | `postgres::twenty_writers_store_every_assert`. Twenty threads, twenty `open_postgres` handles, one schema, one world, one unkeyed assert each. All twenty return `Ok`. History length is 20. |
| Line 177. During the run and after it, every committed prefix `1..=max(seq)` has no gaps, and the final sequences are contiguous from 1. | The same test. A raw autocommit reader polls `SELECT seq FROM log WHERE world = $1 ORDER BY seq` while the writers run and asserts each poll is exactly `1..=max`. After the join, the seqs are `1..=20`. |
| Line 178. Fact ids equal the asserting sequence numbers. | The same test. Each `AssertResult` has `fact_id == seq`. |
| Line 179. After the 20 writers return, `facts` equals a full replay of the log. | The same test. Load the pair's log, call `replay_pair`, and compare ids, payloads, `valid_from`, and `valid_to` to `fact_rows`. The checker is `replay_pair`, which is not the incremental assert writer. |
| Line 180. A raw `SELECT ... FOR UPDATE` on world A's `worlds` row. A Palace write to A is observed waiting in `pg_locks` before the raw session releases the lock. | `postgres::world_lock_blocks_only_that_world`. Seed world A with one assert so the row exists. Raw session: `BEGIN` and `SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE`, held open. Thread A calls `assert` on world A. Poll `pg_locks` joined to `pg_class` and `pg_namespace` until a `granted = false` lock on that schema's `worlds` appears, and do this before the raw session commits. |
| Line 181. While that lock is held, a Palace write to world B completes. | The same test. After the waiter is visible, thread B asserts into world B on the same `Palace` and joins successfully before the raw session commits. |
| Line 182. After the raw session releases the lock, the world A write completes, and not before. | The same test. Thread A has not returned at the `pg_locks` observation. Record the time of the raw `COMMIT`. Thread A's `Ok` is later than that time. |
| Line 183. Host-applied batches match a library-migrated `schema_version`. A further open runs no migration. A newer `schema_version` returns `schema_too_new` and leaves rows unchanged. | `postgres::host_applied_migrations_match_library_open`: on an empty schema, run `Palace::postgres_migrations()` in order through a raw client, then `open_postgres`. `schema_version` is 2, the same as a second schema the library migrated itself. Relation names include `log`, `facts`, `worlds`, `meta`, `facts_lookup`, `log_pair`, and `facts_slot_start`. `postgres::reopen_runs_no_migration`: a second `open_postgres` on a library-migrated schema returns `Ok`, the version stays 2, and an asserted row is still there. Batch 1 has no `IF NOT EXISTS`, so re-running it would make that open return `StoreUnavailable`. `postgres::newer_schema_version_is_rejected`: after one assert, `UPDATE meta SET schema_version = 3`, then `open_postgres` returns `SchemaTooNew` with `code()` `schema_too_new`, the version is still 3, and the fact row is unchanged. `postgres::concurrent_opens_on_a_fresh_schema_succeed`: two threads open one fresh schema and both return `Ok`, with one `meta` row at version 2. |
| Line 184. `CONTRIBUTING.md` explains starting `compose.yaml`, setting `PALACE_TEST_POSTGRES_URL`, and running `cargo test`. | `layout::contributing_explains_postgres_tests` reads `CONTRIBUTING.md` and requires `compose.yaml`, `PALACE_TEST_POSTGRES_URL`, and `cargo test`. |
| Line 185. CI starts `compose.yaml`, sets `PALACE_TEST_POSTGRES_URL`, and runs plain `cargo test`, which passes both suites. (CI) | `layout::ci_workflow_runs_cargo_test_on_rust_1_91`, updated in this change: the workflow contains `compose`, `PALACE_TEST_POSTGRES_URL`, and `run: cargo test`, and does not contain `services:`, `--features`, or `--all-features`. The pass is the workflow run itself. |
| Line 186. The Maestro test command is `cargo test`. | `layout::maestro_test_command_is_cargo_test` reads `.maestro/config.yml` and requires `test_command: cargo test`. The file is not modified. |

`twenty_writers_store_every_assert` and `world_lock_blocks_only_that_world` are `#[cfg(test)]` modules inside the library because they call `replay_pair` and read `pg_locks`. They still go through `require_test_url`, so an unset variable fails them by name.

## Sequencing

F7 adds `export` and `import` on this `Backend`. Import replays with `replay_pair` and writes through the same world-row lock, so an imported head is the next seq's predecessor. The Postgres batches stay version 2 unless import needs a column, which the design says it does not (`facts` are rebuilt, not stored in the document).

F8's NIF holds `Palace` and calls `open_postgres` when the Elixir package is compiled with the `postgres` feature. The binding's `mix test` grows its own use of `PALACE_TEST_POSTGRES_URL`. This crate's self dev-dependency is what keeps plain `cargo test` covering Postgres without `--features`, including inside the F8 workflow. F8's workflow edit must still not put `--features` on the cargo step. The layout test's remaining forbidden list (`mix test` and `elixir` are F8's to relax) is the guard.

F10's current-state benchmark uses `open_postgres`, omits `as_of_seq`, and depends on `facts_lookup` being the plan this feature's explain test locked.
