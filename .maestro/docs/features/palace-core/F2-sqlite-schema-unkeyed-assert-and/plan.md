# Plan: SQLite schema, unkeyed assert and current recall
**Status:** Approved
**Feature:** F2 SQLite schema, unkeyed assert and current recall (#6)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8

## Global constraints

Normative sources: PRD section "F2. SQLite schema, unkeyed assert and current recall" at `483253dc9c1f6bb7548d9f7d9ba50ece154190c8`, `architecture.md` at `1b89039ad6e039e07bd208b448a20d639adc8946` (Approved), and `qa-plan.md` at `5ae4758b16e854161b6deb1eeef9a1543e9a1d42` (Approved, scenarios S1-S19, all automated). Where this plan names a type, a signature, SQL, or a byte, those documents are exact; this plan only sequences the work. F1 (`crates/palace/src/lib.rs`, `position.rs`, `error.rs`) is already merged and unchanged by F2.

F2 changes no user interface (`User-visible: no`, per architecture.md and qa-plan.md). There is no UX document and no sign-off sheet; every scenario is automated and non-user-facing (qa-plan S1-S19, column "User-facing" = n).

No setup assets, seeding, services, or accounts are needed. Each conformance case and unit test creates its own temporary on-disk SQLite store (via `tempfile`); there is no Compose file, no `.maestro/signoff/` material, and no `PALACE_TEST_POSTGRES_URL`. No task reads that variable, and none sets it.

Constraints that apply to every task:

- Package identity is unchanged: `palace` `0.1.0`, edition `2024`, `rust-version = "1.91"`, `license = "MIT OR Apache-2.0"`, `description = "Temporal memory graph"`. No task edits these fields. The root workspace manifest (`resolver = "3"`, member `crates/palace` only) is unchanged.
- `crates/palace/Cargo.toml` gains exactly one runtime dependency and one dev-dependency, both added by Task 1 and never changed by a later task:

  ```toml
  [dependencies]
  rusqlite = { version = "0.43", optional = true, features = ["bundled"] }

  [dev-dependencies]
  tempfile = "3"

  [features]
  default = ["sqlite"]
  sqlite = ["dep:rusqlite"]
  postgres = []
  ```

  `sqlite`'s definition grows from `[]` to `["dep:rusqlite"]`; `postgres` stays `[]`. No task adds `thiserror`, `proptest`, `r2d2_sqlite`, `refinery`, `sqlx`, or any crate not listed above. `Cargo.lock` is whatever `cargo test` generates for this dependency set; no task hand-edits it.
- No task writes a line of `postgres`-backend code, a `Postgres` harness, `compose.yaml`, or anything under `bindings/elixir`. F2 is SQLite-only; F6 owns Postgres.
- The verification command for every task is plain `cargo test` at the repository root. No task passes `--features`, `--all-features`, or sets `PALACE_TEST_POSTGRES_URL`. Default features (`sqlite` on) are what every test runs under.
- `crates/palace/src/lib.rs` carries `#![deny(missing_docs)]` from Task 1 onward, for the whole feature, not switched on only at the end. Every public item any task adds — including a `todo!()`/`unimplemented!()` stub — has a doc comment the moment it is declared, so `cargo build`/`cargo test` keeps compiling at every task boundary. `#[doc(hidden)]` items (`probe_worlds_rows`) still need a doc comment; `#[doc(hidden)]` only suppresses `cargo doc` output, not the lint.
- F2's boundary, enforced by every task: no keyed replacement (lookup, abutment, `duplicate_start`), no `previous` computation, no `invalidate`, no `revert`, no `as_of_seq` replay or parameter, no `export`/`import`. `AssertRequest.key` exists and is validated (rejecting `Some(String::new())`) but is otherwise stored verbatim with no slot semantics; `Memory.previous` is always `None`; `RecallRequest`/`RecallAllRequest` take no `key`, `as_of_seq`, or `with_previous` parameter. `Op` declares all three variants (`Assert`, `Invalidate`, `Revert`) but only `Op::Assert` is ever constructed.

Public API, final shape (architecture.md Interfaces; `model`, `palace`, and `sqlite` are new modules, the last `#[cfg(feature = "sqlite")]`):

```rust
#![deny(missing_docs)]

pub use model::{
    AssertRequest, AssertResult, HistoryEntry, HistoryRequest, HistoryResult, Memory, Op,
    RecallAllRequest, RecallAllResult, RecallRequest, RecallResult,
};
pub use palace::Palace;

impl Palace {
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError>;

    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError>;
    pub fn recall(&self, request: RecallRequest) -> Result<RecallResult, PalaceError>;
    pub fn recall_all(&self, request: RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    pub fn history(&self, request: HistoryRequest) -> Result<HistoryResult, PalaceError>;

    #[doc(hidden)]
    pub fn probe_worlds_rows(&self, world: &str) -> Result<i64, PalaceError>;
}
```

Crate-internal (`crates/palace/src/palace.rs`): `pub(crate) trait Backend: Send + Sync`, not a bare private trait — `sqlite` is a sibling module of `palace`, not its child, so a module-private item in `palace.rs` would be invisible there, and `SqliteBackend` has to implement `Backend` from `sqlite/mod.rs`. `pub struct Palace { backend: Box<dyn Backend> }` keeps its field private to `palace.rs` (nothing outside that module reads it); the crate-internal way to build one is a constructor, `pub(crate) fn from_backend(backend: Box<dyn Backend>) -> Palace`, which `sqlite::open` calls instead of a struct literal. `pub(crate)` only widens who may see and implement `Backend`/call `from_backend` inside the crate; neither appears in a public signature, so neither is part of semver. `crates/palace/src/sqlite/mod.rs` defines `struct SqliteBackend(std::sync::Mutex<rusqlite::Connection>)` implementing `Backend`, plus `fn map(err: rusqlite::Error) -> PalaceError`, `pub(crate) fn open(path: &std::path::Path) -> Result<Palace, PalaceError>`, and `pub(crate) const RECALL_QUERY: &str`, the exact SQL `SqliteBackend::recall` runs (declared once so the S13 query-plan test can run the real statement rather than a copy). `crates/palace/src/sqlite/schema.rs` declares `CURRENT_SCHEMA_VERSION`, the migration list, and the open-time schema check described in architecture.md's Migrations decision.

New files, created only by Task 1 and never renamed by a later task: `crates/palace/src/model.rs`, `crates/palace/src/palace.rs`, `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/sqlite/schema.rs`, `crates/palace/tests/conformance.rs`, `crates/palace/tests/conformance/cases.rs`, `crates/palace/tests/conformance/sqlite.rs`, root `README.md`. `crates/palace/src/lib.rs` pulls the root `README.md` in via `include_str!("../../../README.md")` (three levels up from `src/`: to `crates/palace/`, to `crates/`, to the repository root); `cargo package` would not bundle a root-level README into the published crate, but F2 does not publish the crate, so that mismatch is out of scope here and left for whichever feature first runs `cargo publish`.

Automated scenario names (qa-plan.md, all automated, none user-facing):

| Id | Test |
| --- | --- |
| S1 | `sqlite::schema::creates_tables_on_first_open` |
| S2 | `conformance::cases::reopen_is_idempotent::<H>` (shared half); `sqlite::schema::reopen_leaves_schema_version_unchanged` (SQLite-only half) |
| S3 | `sqlite::schema::newer_schema_version_is_rejected` |
| S4 | `conformance::cases::assert_seq_and_fact_id_match::<H>` |
| S5 | `conformance::cases::empty_world_recall_is_empty::<H>` |
| S6 | `conformance::cases::empty_world_recall_all_is_empty::<H>` |
| S7 | `conformance::cases::empty_world_history_is_empty::<H>` |
| S8 | `conformance::cases::assert_rejects_empty_identifiers::<H>`; `conformance::cases::assert_rejects_empty_key::<H>` |
| S9 | `conformance::cases::assert_rejects_empty_key::<H>` |
| S10 | `conformance::cases::recall_returns_exact_payload_and_unkeyed_fields::<H>` |
| S11 | `conformance::cases::recall_orders_by_valid_from_then_id::<H>` |
| S12 | `conformance::cases::recall_without_as_of_seq_uses_head::<H>` |
| S13 | `sqlite::tests::current_state_recall_uses_facts_lookup_index` (unit test inside `crates/palace/src/sqlite/mod.rs`, not `tests/conformance/`: it runs `EXPLAIN QUERY PLAN` against the crate-internal `RECALL_QUERY` constant, which `tests/conformance/sqlite.rs` cannot see) |
| S14 | `conformance::cases::recall_all_orders_by_subject_then_valid_from_then_id::<H>` |
| S15 | `conformance::cases::history_includes_all_fields_in_seq_order::<H>` |
| S16 | structural: `cases.rs` has access only to `palace::*` and `Harness::{new, open, worlds_rows}`; enforced by `conformance.rs`/`cases.rs`/`sqlite.rs`'s module boundary, not a separate test function |
| S17 | `cargo test` compile check (`#![deny(missing_docs)]`) |
| S18 | `crates/palace/src/lib.rs` included README doctest (`README.md`'s fenced ```rust block) |
| S19 | `cargo test` (whole SQLite conformance suite instantiated for `Sqlite`) |

`<H>` is the generic `Harness` parameter from `conformance/cases.rs`, instantiated as `Sqlite` in `conformance/sqlite.rs` via the `conformance_suite!` macro (architecture.md, Acceptance tests).

## Waves

Wave 1 is Task 1 alone. It writes every automated test named above and the minimal scaffold — manifest changes, module declarations, request/result types, the `Backend` trait, `Palace`, `SqliteBackend`, and the migration constants — needed for the crate and its test crate to compile. Where a type has no behavior to get wrong (the plain `model.rs` structs, the `Backend`/`Palace` forwarding methods and `from_backend` constructor, the migration SQL text itself), Task 1 writes it in final form; where a function's correctness is exactly what later tasks implement (`sqlite::schema`'s version-check branches, every `SqliteBackend` trait method body), Task 1 leaves a `todo!()`/`unimplemented!()` body. Two kinds of scenario end wave 1 in different states: S16 (every `cases.rs` function can see only `palace::*` and `Harness`) and S17 (`#![deny(missing_docs)]` builds) are structural and compile-time respectively, and already hold once Task 1's scaffold compiles — no later task is needed for either. Every other scenario's test exists and runs, but fails at runtime (an assertion failure, or a panic from a `todo!()`/`unimplemented!()` body it reaches), not a compile error.

Wave 2 is Task 2 alone, depending on Task 1: it implements `crates/palace/src/sqlite/schema.rs`'s migration and version-check logic, making S1 (`creates_tables_on_first_open`) and S2's SQLite-only half (`reopen_leaves_schema_version_unchanged`) pass. Both of those tests call `schema::open_or_migrate` directly against a `rusqlite::Connection` they open themselves, never through `Palace::open_sqlite`, so they do not need Task 3's work. S3's test (`newer_schema_version_is_rejected`) does need it — per architecture.md it asserts and recalls through a real `Palace` before corrupting `meta.schema_version`, which needs `Palace::open_sqlite` and `SqliteBackend::assert`/`recall` — so S3 stays failing after this task and is covered by Task 3 instead.

Wave 3 is Task 3 alone, depending on Task 2: it implements `crates/palace/src/sqlite/mod.rs`'s `SqliteBackend` methods (`assert`, `recall`, `recall_all`, `history`, `worlds_rows`, `map`) and the `open`/`RECALL_QUERY`-based `open(path)` wiring that is `Palace::open_sqlite`'s implementation, making every remaining conformance-case scenario pass (S2's shared half, S3, S4-S15). This has to land after Task 2, because `open` calls `schema::open_or_migrate` to decide whether a connection is usable at all; without it, every `SqliteBackend` operation would run against tables that may or may not exist.

Wave 4 is Task 4 alone, depending on Task 3: it writes the `README.md` example, making S18 pass, and confirms the crate still satisfies `#![deny(missing_docs)]` end to end (S17 already held since wave 1; this task only re-verifies it is still true after the README is final). S19 (the whole suite passing) follows once S1-S18 all do.

No two tasks share a wave: `sqlite/schema.rs` has to exist and work before `sqlite/mod.rs`'s `open` can rely on it, and `sqlite/mod.rs`'s operations have to exist and work before the README example or the full suite can run. Each task's files are disjoint from every other task's files (Task 1 touches all of them once to add the stub; Tasks 2-4 each touch only their own file(s) afterward), but the functional dependency chain rules out running them in parallel.

Tier is `pool` for every task. The change is library code plus one documentation file; nothing needs a named tier.

### Task 1. Write failing tests and the compile scaffold
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** crates/palace/Cargo.toml, crates/palace/src/lib.rs, crates/palace/src/layout.rs, crates/palace/src/model.rs, crates/palace/src/palace.rs, crates/palace/src/sqlite/mod.rs, crates/palace/src/sqlite/schema.rs, crates/palace/tests/conformance.rs, crates/palace/tests/conformance/cases.rs, crates/palace/tests/conformance/sqlite.rs, README.md
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14, S15, S16, S17, S18, S19

Add the `[dependencies]`/`[dev-dependencies]`/`[features]` block from Global constraints to `crates/palace/Cargo.toml` verbatim; keep every other manifest field unchanged. Let `cargo test` generate/update `Cargo.lock`; do not hand-edit it.

`crates/palace/src/layout.rs`: update F1's layout tests to match F2's manifest (no `[dependencies]`/`[dev-dependencies]` becomes rusqlite `0.43` optional with `bundled`, a `tempfile` dev-dependency, and `sqlite = ["dep:rusqlite"]` in place of `sqlite = []`), keeping every other F1 assertion unchanged.

`crates/palace/src/lib.rs`: add `#![deny(missing_docs)]`, declare `mod model;`, `mod palace;`, and `#[cfg(feature = "sqlite")] mod sqlite;` each with a doc comment, re-export the eleven `model` items and `Op` plus `palace::Palace` as shown in Global constraints, and add `#![doc = include_str!("../../../README.md")]` (three `../`: `src/` to `crates/palace/` to `crates/` to the repository root) so the README's fenced block runs as a doctest.

`crates/palace/src/model.rs`: write the eleven types verbatim from architecture.md's "Request and result types" decision (`AssertRequest`, `AssertResult`, `RecallRequest`, `RecallResult`, `RecallAllRequest`, `RecallAllResult`, `HistoryRequest`, `HistoryResult`, `Memory`, `#[non_exhaustive] enum Op { Assert, Invalidate, Revert }`, `HistoryEntry`), each field and variant documented. These are plain data with no behavior to stub, so this file is final as written here, not a stub.

`crates/palace/src/palace.rs`: declare `pub(crate) trait Backend: Send + Sync` (not a bare private trait: `sqlite/mod.rs` is a sibling module, not a child of `palace`, and has to implement it) with one method per operation plus `worlds_rows`, taking `&`-references to the request types and returning `Result<_, PalaceError>`. Declare `pub struct Palace { backend: Box<dyn Backend> }` with the `backend` field staying private to this module, plus `pub(crate) fn from_backend(backend: Box<dyn Backend>) -> Palace`, the only way another module constructs a `Palace`. Write `impl Palace`'s four public operation methods and `probe_worlds_rows` as real one-line forwards to `self.backend.*` (no behavior to get wrong, so final as written) and `#[cfg(feature = "sqlite")] pub fn open_sqlite` as a real forward to `sqlite::open`; document every public item, including `probe_worlds_rows` (`#[doc(hidden)]` still needs a doc comment under `deny(missing_docs)`). `Backend` and `from_backend` are `pub(crate)`, not `pub`, so they need no doc comment under `missing_docs` but must still compile from `sqlite/mod.rs`.

`crates/palace/src/sqlite/schema.rs`: declare `const CURRENT_SCHEMA_VERSION: i64 = 1;` and `const MIGRATION_1: &str` with the verbatim `CREATE TABLE`/`CREATE INDEX` statements for `log`, `facts`, `worlds`, `meta` from the design's Storage section (SQLite column types), and the `&[(i64, &str)]` migrations list containing that one entry. These constants are final as written (they are data, not logic). Add a function `pub(crate) fn open_or_migrate(conn: &rusqlite::Connection) -> Result<(), PalaceError>` with body `todo!()` — this is the version-check logic Task 2 implements — documented with what it will do.

`crates/palace/src/sqlite/mod.rs`: declare `struct SqliteBackend(std::sync::Mutex<rusqlite::Connection>)`, `pub(crate) const RECALL_QUERY: &str` with the real current-state SQL text from architecture.md's Data flow section (final as written; it is data, not logic), `fn map(err: rusqlite::Error) -> PalaceError` with body `todo!()`, `pub(crate) fn open(path: &std::path::Path) -> Result<Palace, PalaceError>` with body `todo!()`, and an `impl Backend for SqliteBackend` block where every method body is `todo!()`. Add a `#[cfg(test)] mod tests` holding `current_state_recall_uses_facts_lookup_index` (inserts 1,000 live facts through `Palace::open_sqlite`/`assert`, then runs `EXPLAIN QUERY PLAN` against `RECALL_QUERY` over a second raw `rusqlite::Connection` to the same file, asserting the plan names `facts_lookup` and does not read `log`); it lives here, not in `tests/conformance/`, because it is the one case that has to see a `pub(crate)` item (S16's structural rule is that every other case sees only `palace::*`). Document every item (private items need no doc comment under `missing_docs`, but keep the module itself documented).

`crates/palace/tests/conformance.rs` and `crates/palace/tests/conformance/cases.rs`: write the `Harness` trait and one function per PRD bullet, generic over `H: Harness`, exactly as named in the scenario table above and in architecture.md's Acceptance tests section — `reopen_is_idempotent`, `assert_seq_and_fact_id_match`, `empty_world_recall_is_empty`, `empty_world_recall_all_is_empty`, `empty_world_history_is_empty`, `assert_rejects_empty_identifiers`, `assert_rejects_empty_key`, `recall_returns_exact_payload_and_unkeyed_fields`, `recall_orders_by_valid_from_then_id`, `recall_without_as_of_seq_uses_head`, `recall_all_orders_by_subject_then_valid_from_then_id`, `history_includes_all_fields_in_seq_order`. Each case body is real test logic (assertions against `palace::*` and `Harness`), not a stub, so each one fails at runtime on `SqliteBackend`'s `todo!()` panics, not at compile time.

`crates/palace/tests/conformance/sqlite.rs`: write `struct Sqlite { dir: tempfile::TempDir }` implementing `Harness` (`new`/`open`/`worlds_rows`) exactly as architecture.md shows, and the `conformance_suite!` macro instantiating every case above for `Sqlite`. This file carries no `EXPLAIN QUERY PLAN` test — that case moved into `sqlite/mod.rs` (above) because it needs `RECALL_QUERY`, which `tests/conformance/sqlite.rs` cannot see.

`crates/palace/src/sqlite/schema.rs` additionally holds its own unit tests: `creates_tables_on_first_open` and `reopen_leaves_schema_version_unchanged` call `open_or_migrate` directly against a `rusqlite::Connection` the test opens itself (never through `Palace::open_sqlite`, so they do not depend on `sqlite/mod.rs`'s `open`); `newer_schema_version_is_rejected` opens a store through `Palace::open_sqlite`, asserts once, captures `recall`/`history`/`worlds_rows`, writes `meta.schema_version = 2` via a raw connection, then calls `Palace::open_sqlite` again expecting `Err(PalaceError::SchemaTooNew)` and the prior rows unchanged (per architecture.md's Acceptance tests table) — this one does depend on `SqliteBackend`'s methods, not just `open_or_migrate`. All three fail today because `open_or_migrate` and every `SqliteBackend` method are `todo!()`.

`README.md`: write the fenced ```rust block from the PRD bullet (opens a SQLite store in a temp path, one `assert`, one `recall`, asserts the recalled payload) as a real doctest body; it fails today (panics) because `SqliteBackend::assert`/`recall` are `todo!()`.

Done when `cargo test` at the repository root compiles — crate and `tests/conformance.rs` both — and every test named above runs. S16 and S17 already pass (no test function panics or fails for either; S17 is the build itself succeeding). Every other test runs and fails (an assertion failure or an intentional panic from `todo!()`, never a compile error or a missing item). Exit status is non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 2. Implement the SQLite migration and schema-version check
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/sqlite/schema.rs
**Covers:** S1, S2

Replace `open_or_migrate`'s `todo!()` with the logic from architecture.md's "Migrations" decision, called by this task's own tests directly against a `rusqlite::Connection` they open themselves (`sqlite/mod.rs`'s `open`, still `todo!()` until Task 3, is not this task's concern beyond the function signature already declared, and these tests do not go through it or through `Palace::open_sqlite`):

1. Query `sqlite_master` for a table named `meta`. Absent: run every migration in `MIGRATION_1`'s list in order, then `INSERT INTO meta (schema_version) VALUES (?)` with the last-applied version.
2. Present: `SELECT schema_version FROM meta`. Equal to `CURRENT_SCHEMA_VERSION`: no further statements. Less than: apply migrations greater than the stored version in order, then update `meta.schema_version`. Greater than: return `Err(PalaceError::SchemaTooNew)` and issue no statement.

Keep every Task 1 test and its assertions unchanged. Do not touch `crates/palace/src/sqlite/mod.rs`, `palace.rs`, `model.rs`, `lib.rs`, `Cargo.toml`, or `README.md` — `SqliteBackend`'s own methods stay `todo!()`.

Done when `sqlite::schema::creates_tables_on_first_open` and `reopen_leaves_schema_version_unchanged` pass under plain `cargo test` at the repository root. `sqlite::schema::newer_schema_version_is_rejected` is expected to still fail: per architecture.md it asserts and recalls through a real `Palace` before corrupting `meta.schema_version`, which needs `SqliteBackend::assert`/`recall` and `Palace::open_sqlite` working end to end, not just `open_or_migrate` — that is Task 3's `Palace`-level half of S2 (`cases::reopen_is_idempotent::<Sqlite>`), S3, and S4-S15, none of which this task makes pass. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 3. Implement the SQLite backend operations
**Role:** dev
**Tier:** pool
**Wave:** 3
**Depends on:** 2
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14, S15, S16, S17

Replace every `todo!()` in `crates/palace/src/sqlite/mod.rs` with the logic from architecture.md's "Connection per handle" and "Error mapping" decisions and the Data flow section:

- `open(path)`: open the file with `rusqlite::Connection::open` (never `:memory:`), run `PRAGMA busy_timeout = 5000;`, run `schema::open_or_migrate` inside `BEGIN IMMEDIATE`, commit, and return `Palace::from_backend(Box::new(SqliteBackend(Mutex::new(conn))))` (the `pub(crate)` associated function from Task 1's `palace.rs`, not a struct literal — `Palace`'s `backend` field is private to `palace.rs`) or propagate its error (mapped through `map` for anything not already a `PalaceError`).
- `map(err)`: every `rusqlite::Error` becomes `PalaceError::StoreUnavailable`; this function has no other named outcome in F2 (`EmptyArgument` and `SchemaTooNew` are produced before/outside `rusqlite` calls).
- `SqliteBackend::assert`: validate `world`, `observer`, `subject`, and (if present) `key` are non-empty, returning `EmptyArgument` with no transaction opened on failure; otherwise lock the mutex, `BEGIN IMMEDIATE`, read `head_seq` (0 if no `worlds` row), insert one `log` row and one `facts` row, upsert `worlds.head_seq`, commit, return `AssertResult { fact_id: new_seq, seq: new_seq }`.
- `SqliteBackend::recall`/`recall_all`/`history`: validate, then run the whole operation — reading `head_seq` and, if it is non-zero, running the data query — inside one plain deferred transaction (per architecture.md's connection-handling decision: reads need no write lock), so the `as_of_seq`/`head_seq` returned always matches the rows read in that same transaction rather than a value read a moment before or after a concurrent writer's commit. If `head_seq` is 0, return empty results (`memories`/`entries`) with `as_of_seq: 0` and no write. Otherwise: `recall`/`recall_all` run the design's indexed `facts` query (`RECALL_QUERY`, filtered by `subject` for `recall`, without that filter for `recall_all`, both ordered per architecture.md), decode `Position`, and fill `Memory` with `key` from the row, `previous: None`, `timeline: "main"`. `history` runs the `log` query (`SELECT seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at` — ten columns, including `recorded_at` — in `seq` order) and maps `op`'s stored text back to `Op`.
- `SqliteBackend::worlds_rows`: `SELECT COUNT(*) FROM worlds WHERE world = ?`.

Keep every Task 1 and Task 2 test and assertion unchanged. Do not touch `schema.rs`, `palace.rs`, `model.rs`, `lib.rs`, `Cargo.toml`, or `README.md`.

Done when every `conformance::cases::*::<Sqlite>` test, `sqlite::tests::current_state_recall_uses_facts_lookup_index`, `sqlite::schema::newer_schema_version_is_rejected`, and the rest of Task 2's tests all pass under plain `cargo test` at the repository root. S16 and S17 continue to hold (they already did from Task 1 onward; this task's edits to `sqlite/mod.rs` do not touch `tests/conformance/cases.rs`'s module boundary or remove a doc comment). The README doctest (S18) may still fail if it was written against this same code path and this task's implementation is complete — if it still fails here, that failure belongs to Task 4 only if it stems from the README text itself, not from `SqliteBackend`. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 4. Finish the README example and the missing-docs gate
**Role:** dev
**Tier:** pool
**Wave:** 4
**Depends on:** 3
**Files:** README.md, crates/palace/src/lib.rs
**Covers:** S18, S19

Adjust `README.md`'s fenced example only as needed (temp-path handling, exact `assert`/`recall` calls and expected payload) so it runs successfully as the doctest wired up in Task 1's `lib.rs`. Confirm `crates/palace/src/lib.rs` and every module declared by Task 1 still carry `#![deny(missing_docs)]` with no missing doc comment on any public item (including `probe_worlds_rows`); S17 already passed from Task 1 onward, so this is a re-check, not new work — add a doc comment anywhere Task 1-3 left one short rather than disabling the lint. Do not add, remove, or rename a public item, and do not touch `model.rs`, `palace.rs`, or `sqlite/`.

Done when plain `cargo test` at the repository root exits 0 with no `--features` flag and without `PALACE_TEST_POSTGRES_URL` set: every test from Tasks 1-3 passes, the README doctest passes (S18), and the build itself still is the `#![deny(missing_docs)]` check (S17, unchanged since Task 1). This is the last task in the feature; once it is done, F2's qa-plan scenarios S1-S19 all pass under the project's single `cargo test` command (S19).
