# Plan: Keyed replacement
**Status:** Approved
**Feature:** F3 Keyed replacement (#7)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@ce6292825f1b2b3c6110cb85861aa01691e808d4

## Global constraints

Normative sources: PRD section "F3. Keyed replacement" at `ce6292825f1b2b3c6110cb85861aa01691e808d4`, `architecture.md` at `8e4095c07a237280ab9943a88c18fb2a3dccc108` (Approved), and `qa-plan.md` at `319ebdd41caba35712655504eef24ff93bae9f36` (Approved, scenarios S1–S13, all automated). Where this plan names a type, a signature, or SQL, those documents are exact; this plan only sequences the work. F2 (`Palace`, the SQLite backend, schema version 1, and `tests/conformance/`) is already on this branch and is the base F3 edits.

F3 changes no user interface (`User-visible: no`, per architecture.md and the PRD). There is no UX document and no sign-off sheet. Every scenario is automated and non-user-facing (qa-plan S1–S13, column "User-facing" = n).

No setup assets, seeding, services, accounts, flags, or stubs are needed. Each conformance case and schema test creates its own temporary on-disk SQLite store. There is no Compose file, no `.maestro/signoff/` material, and no `PALACE_TEST_POSTGRES_URL`. No task reads that variable, and none sets it. The only verification command is plain `cargo test` at the repository root.

Constraints that apply to every task:

- Package identity is unchanged: `palace` `0.1.0`, edition `2024`, `rust-version = "1.91"`, `license = "MIT OR Apache-2.0"`, `description = "Temporal memory graph"`. No task edits `Cargo.toml` or `Cargo.lock`. No task adds a dependency. `slot.rs` uses only `PalaceError` and `Position` from this crate.
- No task writes Postgres code, a `Postgres` harness, `compose.yaml`, anything under `bindings/elixir`, or anything under `.github/`. F3 is SQLite-only; F6 owns Postgres.
- The verification command for every task is plain `cargo test` at the repository root. No task passes `--features`, `--all-features`, or sets `PALACE_TEST_POSTGRES_URL`. Default features (`sqlite` on) are what every test runs under. A task whose scenarios are not all green yet is done when the tests it names pass and the remaining F3 tests still fail at runtime. Only Task 4 makes the whole command exit 0.
- `crates/palace/src/lib.rs` already has `#![deny(missing_docs)]`. F3 adds no public item, no request field, and no error variant. `PalaceError::DuplicateStart` (code `duplicate_start`) already exists; F3 is the first caller that constructs it. `AssertRequest.key`, `Memory::previous`, and `Memory::valid_to` already exist; F3 changes what a keyed assert and a current-state recall do with them.
- F3's boundary, enforced by every task: no `invalidate`, no `revert`, no `export`, no `import`, no `with_previous`, no `earlier`, no `as_of_seq` request field, no `previous` column on `facts` or `log`, no `PRAGMA journal_mode`, no change to `PRAGMA busy_timeout = 5000`, no connection pool. `README.md` and `docs/design.md` stay as they are. The existing unkeyed README doctest keeps passing; F2 had a README task because its S18 was that doctest, and F3 has no such scenario.
- Unkeyed asserts stay F2's path: `key: None` does not call `plan_keyed_assert`, inserts `valid_to` NULL, and does not close any other fact. Keyed asserts run the plan inside the existing `BEGIN IMMEDIATE` transaction. `fact_id` remains the asserting `seq`. A close updates `facts.valid_to` and appends no `invalidate` log row.
- `slot.rs` is crate-private and is not behind `feature = "sqlite"`, so F5's replay and F6's Postgres backend can call `plan_keyed_assert`. `mod slot` in `lib.rs` is unconditional.

Public surface, unchanged:

```rust
impl Palace {
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError>;

    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError>;
    pub fn recall(&self, request: RecallRequest) -> Result<RecallResult, PalaceError>;
    pub fn recall_all(&self, request: RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    pub fn history(&self, request: HistoryRequest) -> Result<HistoryResult, PalaceError>;
}
```

Crate-private additions (architecture.md Interfaces and Decisions):

```rust
pub(crate) struct SlotFact {
    pub fact_id: u64,
    pub valid_from: Position,
    pub valid_to: Option<Position>,
}

pub(crate) struct KeyedAssertPlan {
    pub close: Option<u64>,
    pub valid_to: Option<Position>,
}

pub(crate) fn plan_keyed_assert(
    slot: &[SlotFact],
    at: &Position,
) -> Result<KeyedAssertPlan, PalaceError>;
```

```rust
const CURRENT_SCHEMA_VERSION: i64 = 2;

const MIGRATION_2: &str = r#"
CREATE UNIQUE INDEX facts_slot_start
  ON facts (world, timeline, observer, subject, key, valid_from)
  WHERE key IS NOT NULL;
"#;

const MIGRATIONS: &[(i64, &str)] = &[(1, MIGRATION_1), (2, MIGRATION_2)];
```

`open_or_migrate` stays the F2 runner. A fresh file runs both migrations and stores version 2. A file at version 1 runs `MIGRATION_2` only. A file at 2 runs nothing. A file above 2 returns `SchemaTooNew` and writes nothing.

Automated scenario names (qa-plan.md, all automated, none user-facing):

| Id | Test |
| --- | --- |
| S1 | `conformance::cases::keyed_assert_closes_held_and_abuts_later::<H>` |
| S2 | `conformance::cases::keyed_assert_before_only_fact::<H>` |
| S3 | `conformance::cases::keyed_duplicate_start_leaves_log_unchanged::<H>` |
| S4 | `conformance::cases::keyed_recall_previous_is_nearest_earlier_start::<H>` |
| S5 | `conformance::cases::concurrent_asserts_both_succeed::<H>`; `sqlite::tests::busy_timeout_is_at_least_5000`; `sqlite::tests::assert_succeeds_after_held_immediate_lock` |
| S6 | `conformance::cases::concurrent_asserts_seqs_are_contiguous::<H>` |
| S7 | `conformance::cases::concurrent_asserts_fact_id_equals_seq::<H>` |
| S8 | `cargo test` (F2 and F3 SQLite conformance suite instantiated for `Sqlite`) |
| S9 | `conformance::cases::keyed_replacement_follows_position_order::<H>` |
| S10 | `conformance::cases::concurrent_same_slot_start_returns_duplicate_start::<H>` |
| S11 | `sqlite::schema::slot_index_exists_on_fresh_open`; `sqlite::schema::upgrades_version_1_store_adding_slot_index`; `sqlite::schema::open_sqlite_rejects_version_1_duplicate_keyed_starts` |
| S12 | `sqlite::schema::facts_slot_start_is_unique_for_keyed_starts_only` |
| S13 | `conformance::cases::keyed_assert_closes_held_and_abuts_later::<H>` (unkeyed overlap); existing `conformance::cases::recall_returns_exact_payload_and_unkeyed_fields::<H>` |

`<H>` is the generic `Harness` parameter from `conformance/cases.rs`, instantiated as `Sqlite` in `conformance/sqlite.rs` via `conformance_suite!`. Cases in `cases.rs` see only `palace::*` and `Harness`. Schema tests stay in `schema.rs` because they read `sqlite_master` and `meta`. S5's two SQLite guards are unit tests in `sqlite/mod.rs`: one reads `PRAGMA busy_timeout` on the `SqliteBackend` connection that `open` installs, and one opens a second `rusqlite` connection. `tests/conformance/sqlite.rs` cannot name `rusqlite` (it is not a dev-dependency, and the crate does not re-export it). The shared S5–S7 bodies stay in `cases.rs` so Postgres can run them later. The behavioral guard may miss contention; `busy_timeout_is_at_least_5000` is the deterministic guard.

## Waves

Wave 1 is Task 1 alone. It writes every automated test named above. Conformance cases use the public API. Schema tests use the helpers that already exist. The two S5 SQLite guards are new functions in `sqlite/mod.rs`'s existing `tests` module. The timeout guard calls the `SqliteBackend` constructor that `open` uses; it does not edit `palace.rs` and it changes no store behavior. `README.md` is not a task: architecture.md says F3 does not change it, and the F2 doctest is not an F3 scenario.

Wave 2 is Task 2 and Task 3 together. They do not depend on each other. Task 2 edits only `crates/palace/src/sqlite/schema.rs` (version 2, `facts_slot_start`, and the schema-too-new literal). Task 3 adds `crates/palace/src/slot.rs` and one `mod slot` line in `crates/palace/src/lib.rs`. The planner is pure Rust and does not open SQLite. The migration runner does not call the planner.

Wave 3 is Task 4 alone. It edits the production path in `crates/palace/src/sqlite/mod.rs`, after both wave-2 tasks. Keyed assert and the read-time `previous` subquery share that file, so they are one task: a second task in this wave would touch `sqlite/mod.rs` again. Task 1 has already added `busy_timeout_is_at_least_5000` and `assert_succeeds_after_held_immediate_lock` to that file; Task 4 leaves those tests' assertions as written. `sqlite/mod.rs` and `schema.rs` are never in the same wave.

No task edits `model.rs`, `palace.rs`, `error.rs`, `position.rs`, `Cargo.toml`, `README.md`, or `docs/design.md`.

Tier is `pool` for every task. The change is library code plus tests; nothing needs a named tier.

### Task 1. Write failing tests for keyed replacement
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** crates/palace/tests/conformance/cases.rs, crates/palace/tests/conformance/sqlite.rs, crates/palace/src/sqlite/schema.rs, crates/palace/src/sqlite/mod.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13

Add the nine case functions from architecture.md's Acceptance tests, generic over `H: Harness`, and the nine `conformance_suite!` lines in `tests/conformance/sqlite.rs` inside the existing macro, after the F2 cases. Leave `conformance_suite!(Sqlite)` as the only instantiation. Do not add a `Harness` method. `open` is already the second handle.

`cases.rs` bodies assert only through `Palace` and `Harness::worlds_rows`. Add a private `keyed(...)` helper beside `unkeyed` that sets `key: Some(key)`. Leave every existing F2 function and helper unchanged.

Case inputs, all in world `wheel-of-time`, observer `rand`, subject `moiraine`, unless a case says otherwise:

- S1 `keyed_assert_closes_held_and_abuts_later`: key `trust` at `[1]`, then `[9]`, then `[5]`. The held fact's `valid_to` becomes `[5]`, the new fact's `valid_to` becomes `[9]`, the `[9]` fact is unchanged, and the three ranges do not overlap. Also assert one unkeyed fact and one different key overlapping `[5]`; both keep `valid_to` `None` and still appear in recall (S13's unkeyed half). History length is the three keyed asserts plus those extras, every new op is `Assert`, and the closed fact's history row is unchanged.
- S2 `keyed_assert_before_only_fact`: the only fact starts at `[9]`; assert at `[5]`. The new fact is `[5, 9)`. Recall at `[5]` returns only the new fact. Recall at `[8]` returns the new fact. Recall at `[9]` returns the original fact with `valid_to` still `None`.
- S3 `keyed_duplicate_start_leaves_log_unchanged`: a second assert at `[5]` returns `Err(PalaceError::DuplicateStart)` whose `code()` is `duplicate_start`. `as_of_seq` stays 1, history length stays 1, the worlds probe stays 1, and the payload and `valid_to` `None` are unchanged. A following assert at `[9]` succeeds at seq 2, and a further assert at `[5]` is `DuplicateStart` again with `as_of_seq` still 2.
- S4 `keyed_recall_previous_is_nearest_earlier_start`: chain `[1]`, `[9]`, `[5]` on one key. Recall at `[9]` has `previous` of the `[5]` fact; at `[5]`, `previous` of the `[1]` fact; at `[1]`, `previous` `None`. `recall_all` at `[9]` reports that same `previous`. An unkeyed memory in the same results has `previous` `None`.
- S9 `keyed_replacement_follows_position_order`: one slot, assert at `[-1]`, then `[2, 6]`, then `[2, 5]`. The `[-1]` fact closes at `[2, 5]`. The new fact's `valid_to` is `[2, 6]`. The `[2, 6]` fact is unchanged. Recall at `[2, 5]` returns only the new fact, and its `previous` is the `[-1]` fact. Recall at `[2, 5, 1]` returns that same new fact. Recall at `[2, 6]` returns the late fact with `previous` equal to the `[2, 5]` fact.
- S5, S6, and S7 share one helper. It opens two handles (`Harness::open` twice), moves each `Palace` onto its own thread, and joins both results. Each handle asserts once at `[1]` with keys `trust` and `oath` and distinct payloads. The `TempDir` stays on the test thread. Assert outcome sets, not which thread wins. S5: both succeed and recall returns both payloads. S6: sorted seqs are `[1, 2]` and history seqs are `[1, 2]`. S7: each `AssertResult` has `fact_id == seq`, and recall's memory ids are that set.
- S10 uses a second helper with key `trust` and position `[1]` on both handles. Exactly one call returns `Ok`, the other returns `DuplicateStart`, `as_of_seq` is 1, and one fact is stored.

S5–S7 check outcomes of two successful asserts. They pass if the two calls merely run one after the other, so they do not prove that one writer waited on the other's lock. Those three tests are still expected to pass as soon as they compile, because F2 already has `busy_timeout` 5000 and `BEGIN IMMEDIATE` for two different keys. If one fails, the test is wrong (one shared `Palace`, or an assertion on which thread won). Do not add production lock code in this task.

S5 also adds two tests in the existing `#[cfg(test)] mod tests` of `crates/palace/src/sqlite/mod.rs`. Do not put either in `tests/conformance/sqlite.rs`. Both pass on the current F2 code. They are regression guards, not a new lock. Task 4 keeps them passing, because Task 4 edits this file's write path. Do not change `busy_timeout` to make them pass.

`sqlite::tests::busy_timeout_is_at_least_5000` is the deterministic guard. It pins the setting that makes a writer wait. It stays inside `sqlite/mod.rs` and does not edit `palace.rs`.

`pub(crate) fn open` returns `Result<Palace, PalaceError>`. It sets `PRAGMA busy_timeout = 5000` on a `Connection`, migrates, then returns `Palace::from_backend(Box::new(SqliteBackend(Mutex::new(conn))))`. After that wrap, the mutex is not reachable: `Palace.backend` is private to `palace.rs`. `Palace::open_sqlite` only forwards to `sqlite::open` (`palace.rs` lines 26–29), so the connection setup to test is the `SqliteBackend` that `open` builds.

- Move that body into a private function in `sqlite/mod.rs` that returns `Result<SqliteBackend, PalaceError>`. `open` becomes that call plus `Palace::from_backend`. Same `Connection::open`, same pragma, same migrate-and-commit. No store behavior changes.
- The test calls that function on a temp path, locks the returned backend's `Mutex<Connection>` (`SqliteBackend::lock`), and runs `PRAGMA busy_timeout` on it. Do not call `Palace::open_sqlite` for this read, and do not open a second connection: a new connection has its own timeout.
- Assert the value is ≥ 5000.

`sqlite::tests::assert_succeeds_after_held_immediate_lock` is the behavioral guard. It has no negative timing assertion. A check that the call "has not returned yet" is vacuous when the worker has not been scheduled, and a fixed sleep that requires the call still to be blocked is flaky on a loaded runner. Do not set an atomic `started`/`finished`, and do not assert that the call is still in flight.

- Open a temp file with `Palace::open_sqlite` and keep that handle. Open a second `rusqlite::Connection` on the same path, run `BEGIN IMMEDIATE`, and leave that transaction open. Do not set a journal mode.
- Spawn a thread that performs one unkeyed `palace.assert` and sends the `Result` on a channel. Unkeyed, so the test does not depend on keyed replacement.
- Sleep a short interval (200 ms), then commit the holding transaction.
- Receive that result with a bounded wait of a couple of seconds after the commit (long enough for a slow runner, short of hanging if the holder never committed). Require `Ok`, not `StoreUnavailable` from a busy or locked SQLite error, and recall shows the new fact.

This behavioral test may not always exercise contention: a worker that starts only after the commit runs with the lock already released and still returns `Ok`. That pass is acceptable. `busy_timeout_is_at_least_5000` is what fails if the handle's timeout is lowered. When the behavioral test does overlap the held lock, a timeout of 0 fails it with a busy error, and a timeout of at least 5000 lets the same assert succeed after the commit.

In `schema.rs`, add four tests. Do not change `creates_tables_on_first_open`, `reopen_leaves_schema_version_unchanged`, or `newer_schema_version_is_rejected` in this task (that last test still writes the literal `2`).

- S11 `slot_index_exists_on_fresh_open`: `open_or_migrate` on a fresh connection, then `schema_version` is 2 and `sqlite_master` contains an index named `facts_slot_start`.
- S11 `upgrades_version_1_store_adding_slot_index`: execute `MIGRATION_1` only, insert `schema_version` 1 and one fact row, call `open_or_migrate`, and check version 2, the index name in `sqlite_master`, and that fact row unchanged. Do not reach version 1 by calling `Palace::open_sqlite`.
- S11 `open_sqlite_rejects_version_1_duplicate_keyed_starts`: build the file without `Palace::open_sqlite` and without `open_or_migrate`. Execute `MIGRATION_1` only, insert `schema_version` 1, and insert two `facts` rows with the same `(world, timeline, observer, subject, key, valid_from)`, a non-null `key`, and different `fact_id`s. Snapshot `meta` and those two rows. Call `Palace::open_sqlite`. Expect `Err(PalaceError::StoreUnavailable)`. Afterwards `schema_version` is still 1, both fact rows are unchanged, and `sqlite_master` has no index named `facts_slot_start`. This fails today: stored version 1 equals `CURRENT_SCHEMA_VERSION`, so open applies nothing and returns `Ok`. Task 2 makes it pass. `MIGRATION_2`'s unique index fails inside `open`'s existing `BEGIN IMMEDIATE`, `open_or_migrate` returns before it updates `meta`, and `end_tx` rolls that transaction back. The test is the rollback guarantee; `upgrades_version_1_store_adding_slot_index` only calls `open_or_migrate` on a file that can migrate.
- S12 `facts_slot_start_is_unique_for_keyed_starts_only`: after a migrated open, raw inserts. A second keyed row with the same `(world, timeline, observer, subject, key, valid_from)` fails. Two keyed rows in one slot with different `valid_from` values succeed. Two unkeyed rows (`key` NULL) at the same `valid_from` succeed.

Done when `cargo test` at the repository root compiles and every new test runs. S5 (the conformance case, `busy_timeout_is_at_least_5000`, and `assert_succeeds_after_held_immediate_lock`), S6, S7, and the existing F2 tests pass, including `recall_returns_exact_payload_and_unkeyed_fields` (S13's existing half). S1, S2, S3, S4, S9, S10, S11, and S12 fail on assertions, because replacement, `previous`, and the index are not implemented. Exit status is non-zero (S8). Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 2. Add schema version 2 and the slot-start index
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/sqlite/schema.rs
**Covers:** S11, S12

Set `CURRENT_SCHEMA_VERSION` to 2, add `MIGRATION_2` and the two-entry `MIGRATIONS` list from Global constraints, and leave `MIGRATION_1`'s SQL and `open_or_migrate`'s branches unchanged. A fresh file runs both statements and inserts version 2. A file at 1 runs `MIGRATION_2` only and updates `meta.schema_version` to 2. The `log`, `facts`, and `worlds` rows stay as they were. `CREATE INDEX` stays inside the caller's transaction; this task does not open its own.

In `newer_schema_version_is_rejected`, replace the literal `2` written into `meta.schema_version` and the literal `2` read back afterwards with `CURRENT_SCHEMA_VERSION + 1`, bound as a parameter. The criterion is unchanged: a stored version greater than the library's is `SchemaTooNew`, and the rows stay. Do this in the same edit as the version bump. Shipping version 2 while the test still writes `2` makes that test open successfully.

Keep every Task 1 assertion unchanged. Do not touch `sqlite/mod.rs`, `lib.rs`, `cases.rs`, or `sqlite.rs`.

Done when `slot_index_exists_on_fresh_open`, `upgrades_version_1_store_adding_slot_index`, `open_sqlite_rejects_version_1_duplicate_keyed_starts`, `facts_slot_start_is_unique_for_keyed_starts_only`, `creates_tables_on_first_open`, `reopen_leaves_schema_version_unchanged`, and `newer_schema_version_is_rejected` pass under plain `cargo test` at the repository root. The keyed conformance cases still fail. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 3. Implement the pure keyed-assert planner
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/slot.rs, crates/palace/src/lib.rs
**Covers:** none

Create `crates/palace/src/slot.rs` with `SlotFact`, `KeyedAssertPlan`, and `plan_keyed_assert` exactly as in Global constraints. Declare it from `lib.rs` as `mod slot` (not `pub`, not `#[cfg(feature = "sqlite")]`), with a module doc comment matching `mod model` and `mod palace`.

Comparisons use `Position`'s `Ord`. Return `Err(PalaceError::DuplicateStart)` when any fact has `valid_from == at`, including a fact that already has a `valid_to`. Otherwise select facts held at `at`: `valid_from < at` and (`valid_to` is `None` or `valid_to > at`). Zero held facts produce `close: None`. One held fact produces `close: Some(fact_id)`. More than one held fact returns `Err(PalaceError::StoreUnavailable)`. `valid_to` of the plan is the minimum `valid_from` among facts with `valid_from > at`, or `None` when there is no such fact. The plan does not modify the later fact.

Add `#[cfg(test)]` tests in `slot.rs` for those outcomes: equal start (open and already closed) yields `DuplicateStart`; one held fact plus a later start yields that close and that `valid_to`; no held fact yields `close: None`; no later start yields `valid_to: None`; two held facts yield `StoreUnavailable`. The unkeyed skip is not a `slot.rs` test. Task 4's `key: None` branch is what keeps unkeyed callers out of this function, and S13 locks that.

This task has no qa-plan scenario. S1–S4, S9, and S10 stay red until Task 4 calls the function from `insert_assert`.

Do not touch `sqlite/`, `cases.rs`, or `tests/conformance/sqlite.rs`.

Done when the `slot.rs` unit tests pass under plain `cargo test` at the repository root. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 4. Wire keyed assert and read-time previous into SQLite
**Role:** dev
**Tier:** pool
**Wave:** 3
**Depends on:** 2, 3
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S13

Replace the keyed path inside the existing `with_immediate` transaction. Leave validation, `map`, `busy_timeout`, journal mode, and the unkeyed branch as they are. `map` still turns every `rusqlite::Error` into `StoreUnavailable`, including a `facts_slot_start` violation and a primary-key conflict. Callers see `duplicate_start` only from `plan_keyed_assert`.

`insert_assert`:

- `key: None`: do not load a slot and do not call `plan_keyed_assert`. Insert `valid_to` NULL, as today.
- `key: Some`: still inside the transaction, before any `INSERT` or `UPDATE`, `SELECT fact_id, valid_from, valid_to FROM facts WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3 AND key = ?4`. Decode with `Position::from_bytes`. A corrupt encoding is `StoreUnavailable` and rolls back. Call `plan_keyed_assert`. `DuplicateStart` returns before any write; `end_tx` rolls back, and `worlds.head_seq` is unchanged.
- On `Ok`, read `head_seq`, allocate `new_seq = head + 1`, insert one `log` row (`op = 'assert'`, the same columns as F2), insert one `facts` row with `fact_id = new_seq` and `valid_to` from the plan, and, when `close` is `Some`, `UPDATE facts SET valid_to = ? WHERE world = ? AND fact_id = ?`. The update must change one row; any other row count is `StoreUnavailable` and a rollback. Then upsert `worlds` as F2 does.

`INSERT_FACT` binds `valid_to` (`NULL` for unkeyed and for a keyed assert with no later start) in place of the hardcoded `NULL`. Log insertion is unchanged.

`RECALL_QUERY` and `RECALL_ALL_QUERY` keep their filters and `ORDER BY`. Append this expression as the last selected column of both, so existing ordinals stay:

```sql
CASE WHEN f.key IS NULL THEN NULL ELSE (
  SELECT p.fact_id FROM facts AS p
  WHERE p.world = f.world
    AND p.timeline = f.timeline
    AND p.observer = f.observer
    AND p.subject = f.subject
    AND p.key = f.key
    AND p.valid_from < f.valid_from
  ORDER BY p.valid_from DESC
  LIMIT 1
) END
```

Give the outer `facts` scan the alias `f` that this expression uses. `memory_from_fact` maps the column to `Memory::previous` (`NULL` becomes `None`). The read stays in today's deferred transaction and still writes nothing.

Do not change the assertions in `current_state_recall_uses_facts_lookup_index`. The outer plan must still name `facts_lookup`, the statement must still read `facts`, and it must still not read `log`. Those 1,000 facts are unkeyed.

`busy_timeout_is_at_least_5000` and `assert_succeeds_after_held_immediate_lock` already pass on F2. Task 4 keeps both S5 guards green after the write path changes. Leave their assertions, the unkeyed assert, and `PRAGMA busy_timeout = 5000` unchanged. The `SqliteBackend` that `open` wraps must still report a busy timeout ≥ 5000 when the test locks its mutex. The behavioral test must still return `Ok` after the holder commits; do not add an assertion that the call was still blocked during the sleep. That test may still miss contention.

Keep every Task 1 test and assertion unchanged. Do not touch `schema.rs`, `slot.rs`, `lib.rs`, `palace.rs`, `cases.rs`, or `sqlite.rs`.

Done when plain `cargo test` at the repository root exits 0 with no `--features` flag and without `PALACE_TEST_POSTGRES_URL` set. That is S1–S13, including the F2 suite (S8), the unkeyed regressions (S13), `busy_timeout_is_at_least_5000`, and `assert_succeeds_after_held_immediate_lock`. S5–S7 stay green: distinct keys, two handles, contiguous seqs from 1, `fact_id == seq`, the handle timeout stays at least 5000, and an assert that overlaps a held immediate lock still succeeds once that lock commits inside the timeout.
