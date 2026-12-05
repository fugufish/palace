# Plan: SQLite schema, unkeyed assert and current recall
**Status:** Draft
**Feature:** F2 SQLite schema, unkeyed assert and current recall (#6)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8

## Global constraints

Normative sources: PRD section "F2. SQLite schema, unkeyed assert and current recall" at `483253dc9c1f6bb7548d9f7d9ba50ece154190c8`, `architecture.md` at `25e81023a049fe8a11b830dd9bcaccccb9abc401` (Approved), and `qa-plan.md` at `0c8310eca8c01963950f8e3f94e35491c90697cb` (Approved, scenarios S1-S19, all automated). Where this plan names a type, a signature, SQL, or a byte, those documents are exact; this plan only sequences the work. F1 (`crates/palace/src/lib.rs`, `position.rs`, `error.rs`) is already merged and unchanged by F2.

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

Private, crate-internal (`crates/palace/src/palace.rs`): a `Backend: Send + Sync` trait with one method per operation above plus `worlds_rows`, and `pub struct Palace { backend: Box<dyn Backend> }`. `crates/palace/src/sqlite/mod.rs` defines `struct SqliteBackend(std::sync::Mutex<rusqlite::Connection>)` implementing `Backend`, plus `fn map(err: rusqlite::Error) -> PalaceError` and `pub(crate) fn open(path: &std::path::Path) -> Result<Palace, PalaceError>`. `crates/palace/src/sqlite/schema.rs` declares `CURRENT_SCHEMA_VERSION`, the migration list, and the open-time schema check described in architecture.md's Migrations decision.

New files, created only by Task 1 and never renamed by a later task: `crates/palace/src/model.rs`, `crates/palace/src/palace.rs`, `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/sqlite/schema.rs`, `crates/palace/tests/conformance.rs`, `crates/palace/tests/conformance/cases.rs`, `crates/palace/tests/conformance/sqlite.rs`, root `README.md`.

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
| S13 | `conformance::sqlite::current_state_recall_uses_facts_lookup_index` |
| S14 | `conformance::cases::recall_all_orders_by_subject_then_valid_from_then_id::<H>` |
| S15 | `conformance::cases::history_includes_all_fields_in_seq_order::<H>` |
| S16 | structural: `cases.rs` has access only to `palace::*` and `Harness::{new, open, worlds_rows}`; enforced by `conformance.rs`/`cases.rs`/`sqlite.rs`'s module boundary, not a separate test function |
| S17 | `cargo test` compile check (`#![deny(missing_docs)]`) |
| S18 | `crates/palace/src/lib.rs` included README doctest (`README.md`'s fenced ```rust block) |
| S19 | `cargo test` (whole SQLite conformance suite instantiated for `Sqlite`) |

`<H>` is the generic `Harness` parameter from `conformance/cases.rs`, instantiated as `Sqlite` in `conformance/sqlite.rs` via the `conformance_suite!` macro (architecture.md, Acceptance tests).

## Waves

Wave 1 is Task 1 alone. It writes every automated test named above (as failing tests) and the minimal scaffold — manifest changes, module declarations, request/result types, the `Backend` trait, `Palace`, `SqliteBackend`, and the migration constants — needed for the crate and its test crate to compile. Where a type has no behavior to get wrong (the plain `model.rs` structs, the `Backend`/`Palace` forwarding methods, the migration SQL text itself), Task 1 writes it in final form; where a function's correctness is exactly what later tasks implement (`sqlite::schema`'s version-check branches, every `SqliteBackend` trait method body), Task 1 leaves a `todo!()`/`unimplemented!()` body so the test calling it fails at runtime, not at compile time.

Wave 2 is Task 2 alone, depending on Task 1: it implements `crates/palace/src/sqlite/schema.rs`'s migration and version-check logic, making the three schema-only tests (S1, S3, and S2's SQLite-only half) pass. This has to land before Task 3, because `sqlite::open` (Task 3's file) calls the schema check to decide whether a connection is usable at all; without it, every `SqliteBackend` operation would be exercised against tables that may or may not exist.

Wave 3 is Task 3 alone, depending on Task 2: it implements `crates/palace/src/sqlite/mod.rs`'s `SqliteBackend` methods (`assert`, `recall`, `recall_all`, `history`, `worlds_rows`, `map`, `open`) and wires them into `Palace::open_sqlite`, making every conformance-case scenario pass (S2's shared half, S4-S16).

Wave 4 is Task 4 alone, depending on Task 3: it writes the `README.md` example and confirms the crate still satisfies `#![deny(missing_docs)]` end to end, making S17-S19 pass.

No two tasks share a wave: `sqlite/schema.rs` has to exist and work before `sqlite/mod.rs`'s `open` can rely on it, and `sqlite/mod.rs`'s operations have to exist and work before the README example or the full suite can run. Each task's files are disjoint from every other task's files (Task 1 touches all of them once to add the stub; Tasks 2-4 each touch only their own file(s) afterward), but the functional dependency chain rules out running them in parallel.

Tier is `pool` for every task. The change is library code plus one documentation file; nothing needs a named tier.

### Task 1. Write failing tests and the compile scaffold
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** crates/palace/Cargo.toml, crates/palace/src/lib.rs, crates/palace/src/model.rs, crates/palace/src/palace.rs, crates/palace/src/sqlite/mod.rs, crates/palace/src/sqlite/schema.rs, crates/palace/tests/conformance.rs, crates/palace/tests/conformance/cases.rs, crates/palace/tests/conformance/sqlite.rs, README.md
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14, S15, S16, S17, S18, S19

Add the `[dependencies]`/`[dev-dependencies]`/`[features]` block from Global constraints to `crates/palace/Cargo.toml` verbatim; keep every other manifest field unchanged. Let `cargo test` generate/update `Cargo.lock`; do not hand-edit it.

`crates/palace/src/lib.rs`: add `#![deny(missing_docs)]`, declare `mod model;`, `mod palace;`, and `#[cfg(feature = "sqlite")] mod sqlite;` each with a doc comment, re-export the eleven `model` items and `Op` plus `palace::Palace` as shown in Global constraints, and add `#![doc = include_str!("../../README.md")]` so the README's fenced block runs as a doctest.

`crates/palace/src/model.rs`: write the eleven types verbatim from architecture.md's "Request and result types" decision (`AssertRequest`, `AssertResult`, `RecallRequest`, `RecallResult`, `RecallAllRequest`, `RecallAllResult`, `HistoryRequest`, `HistoryResult`, `Memory`, `#[non_exhaustive] enum Op { Assert, Invalidate, Revert }`, `HistoryEntry`), each field and variant documented. These are plain data with no behavior to stub, so this file is final as written here, not a stub.

`crates/palace/src/palace.rs`: declare the private `Backend: Send + Sync` trait (one method per operation plus `worlds_rows`, taking `&`-references to the request types and returning `Result<_, PalaceError>`) and `pub struct Palace { backend: Box<dyn Backend> }`. Write `impl Palace`'s four public operation methods and `probe_worlds_rows` as real one-line forwards to `self.backend.*` (no behavior to get wrong, so final as written) and `#[cfg(feature = "sqlite")] pub fn open_sqlite` as a real forward to `sqlite::open` ; document every public item, including `probe_worlds_rows` (`#[doc(hidden)]` still needs a doc comment under `deny(missing_docs)`).

`crates/palace/src/sqlite/schema.rs`: declare `const CURRENT_SCHEMA_VERSION: i64 = 1;` and `const MIGRATION_1: &str` with the verbatim `CREATE TABLE`/`CREATE INDEX` statements for `log`, `facts`, `worlds`, `meta` from the design's Storage section (SQLite column types), and the `&[(i64, &str)]` migrations list containing that one entry. These constants are final as written (they are data, not logic). Add a function `pub(crate) fn open_or_migrate(conn: &rusqlite::Connection) -> Result<(), PalaceError>` with body `todo!()` — this is the version-check logic Task 2 implements — documented with what it will do.

`crates/palace/src/sqlite/mod.rs`: declare `struct SqliteBackend(std::sync::Mutex<rusqlite::Connection>)`, `fn map(err: rusqlite::Error) -> PalaceError` with body `todo!()`, `pub(crate) fn open(path: &std::path::Path) -> Result<Palace, PalaceError>` with body `todo!()`, and an `impl Backend for SqliteBackend` block where every method body is `todo!()`. Document every item (private items need no doc comment under `missing_docs`, but keep the module itself documented).

`crates/palace/tests/conformance.rs` and `crates/palace/tests/conformance/cases.rs`: write the `Harness` trait and one function per PRD bullet, generic over `H: Harness`, exactly as named in the scenario table above and in architecture.md's Acceptance tests section — `reopen_is_idempotent`, `assert_seq_and_fact_id_match`, `empty_world_recall_is_empty`, `empty_world_recall_all_is_empty`, `empty_world_history_is_empty`, `assert_rejects_empty_identifiers`, `assert_rejects_empty_key`, `recall_returns_exact_payload_and_unkeyed_fields`, `recall_orders_by_valid_from_then_id`, `recall_without_as_of_seq_uses_head`, `recall_all_orders_by_subject_then_valid_from_then_id`, `history_includes_all_fields_in_seq_order`. Each case body is real test logic (assertions against `palace::*` and `Harness`), not a stub, so each one fails at runtime on `SqliteBackend`'s `todo!()` panics, not at compile time.

`crates/palace/tests/conformance/sqlite.rs`: write `struct Sqlite { dir: tempfile::TempDir }` implementing `Harness` (`new`/`open`/`worlds_rows`) exactly as architecture.md shows, the `conformance_suite!` macro instantiating every case above for `Sqlite`, and the SQLite-only test `current_state_recall_uses_facts_lookup_index` (inserts 1,000 live facts through `assert`, runs `EXPLAIN QUERY PLAN` against the `recall` query via a raw connection reachable only through test-local setup, asserts it names `facts_lookup` and does not read `log`).

`crates/palace/src/sqlite/schema.rs` additionally holds its own unit tests: `creates_tables_on_first_open`, `reopen_leaves_schema_version_unchanged`, `newer_schema_version_is_rejected`, each written as real assertions against a raw `rusqlite::Connection` and `open_or_migrate` (per architecture.md's Acceptance tests table), each failing today because `open_or_migrate` is `todo!()`.

`README.md`: write the fenced ```rust block from the PRD bullet (opens a SQLite store in a temp path, one `assert`, one `recall`, asserts the recalled payload) as a real doctest body; it fails today (panics) because `SqliteBackend::assert`/`recall` are `todo!()`.

Done when `cargo test` at the repository root compiles — crate and `tests/conformance.rs` both — and every test named above runs and fails (an assertion failure or an intentional panic from `todo!()`, never a compile error or a missing item). Exit status is non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 2. Implement the SQLite migration and schema-version check
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/sqlite/schema.rs
**Covers:** S1, S2, S3

Replace `open_or_migrate`'s `todo!()` with the logic from architecture.md's "Migrations" decision, run under the caller's already-open `BEGIN IMMEDIATE` transaction (`sqlite/mod.rs`'s `open`, still `todo!()` until Task 3, is not this task's concern beyond the function signature already declared):

1. Query `sqlite_master` for a table named `meta`. Absent: run every migration in `MIGRATION_1`'s list in order, then `INSERT INTO meta (schema_version) VALUES (?)` with the last-applied version.
2. Present: `SELECT schema_version FROM meta`. Equal to `CURRENT_SCHEMA_VERSION`: no further statements. Less than: apply migrations greater than the stored version in order, then update `meta.schema_version`. Greater than: return `Err(PalaceError::SchemaTooNew)` and issue no statement.

Keep every Task 1 test and its assertions unchanged. Do not touch `crates/palace/src/sqlite/mod.rs`, `palace.rs`, `model.rs`, `lib.rs`, `Cargo.toml`, or `README.md` — `SqliteBackend`'s own methods stay `todo!()` and the README doctest and every `conformance::cases` test are expected to still fail after this task, since they need `SqliteBackend::assert`/`recall`/etc, not just the schema check.

Done when `sqlite::schema::creates_tables_on_first_open`, `reopen_leaves_schema_version_unchanged`, and `newer_schema_version_is_rejected` pass under plain `cargo test` at the repository root. `conformance::cases::reopen_is_idempotent::<Sqlite>` may still fail (its shared half needs `SqliteBackend`, Task 3). Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 3. Implement the SQLite backend operations
**Role:** dev
**Tier:** pool
**Wave:** 3
**Depends on:** 2
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S2, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14, S15, S16

Replace every `todo!()` in `crates/palace/src/sqlite/mod.rs` with the logic from architecture.md's "Connection per handle" and "Error mapping" decisions and the Data flow section:

- `open(path)`: open the file with `rusqlite::Connection::open` (never `:memory:`), run `PRAGMA busy_timeout = 5000;`, run `schema::open_or_migrate` inside `BEGIN IMMEDIATE`, commit, and return `Palace { backend: Box::new(SqliteBackend(Mutex::new(conn))) }` or propagate its error (mapped through `map` for anything not already a `PalaceError`).
- `map(err)`: every `rusqlite::Error` becomes `PalaceError::StoreUnavailable`; this function has no other named outcome in F2 (`EmptyArgument` and `SchemaTooNew` are produced before/outside `rusqlite` calls).
- `SqliteBackend::assert`: validate `world`, `observer`, `subject`, and (if present) `key` are non-empty, returning `EmptyArgument` with no transaction opened on failure; otherwise lock the mutex, `BEGIN IMMEDIATE`, read `head_seq` (0 if no `worlds` row), insert one `log` row and one `facts` row, upsert `worlds.head_seq`, commit, return `AssertResult { fact_id: new_seq, seq: new_seq }`.
- `SqliteBackend::recall`/`recall_all`: validate, read `head_seq` (0 if absent, returning empty `memories` with no row written), else run the design's indexed `facts` query (`recall` filtered by `subject`, `recall_all` without that filter, both ordered per architecture.md), decode `Position`, and fill `Memory` with `key` from the row, `previous: None`, `timeline: "main"`.
- `SqliteBackend::history`: validate, read `head_seq` (0 if absent, same empty rule), else `SELECT` the nine `log` columns in `seq` order and map `op`'s text back to `Op`.
- `SqliteBackend::worlds_rows`: `SELECT COUNT(*) FROM worlds WHERE world = ?`.

Keep every Task 1 and Task 2 test and assertion unchanged. Do not touch `schema.rs`, `palace.rs`, `model.rs`, `lib.rs`, `Cargo.toml`, or `README.md`.

Done when every `conformance::cases::*::<Sqlite>` test, `conformance::sqlite::current_state_recall_uses_facts_lookup_index`, and the rest of Task 2's tests all pass under plain `cargo test` at the repository root. The README doctest (S18) may still fail if it was written against this same code path and this task's implementation is complete — if it still fails here, that failure belongs to Task 4 only if it stems from the README text itself, not from `SqliteBackend`. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 4. Finish the README example and the missing-docs gate
**Role:** dev
**Tier:** pool
**Wave:** 4
**Depends on:** 3
**Files:** README.md, crates/palace/src/lib.rs
**Covers:** S17, S18, S19

Adjust `README.md`'s fenced example only as needed (temp-path handling, exact `assert`/`recall` calls and expected payload) so it runs successfully as the doctest wired up in Task 1's `lib.rs`. Confirm `crates/palace/src/lib.rs` and every module declared by Task 1 still carry `#![deny(missing_docs)]` with no missing doc comment on any public item (including `probe_worlds_rows`); add a doc comment anywhere Task 1-3 left one short rather than disabling the lint. Do not add, remove, or rename a public item, and do not touch `model.rs`, `palace.rs`, or `sqlite/`.

Done when plain `cargo test` at the repository root exits 0 with no `--features` flag and without `PALACE_TEST_POSTGRES_URL` set: every test from Tasks 1-3 passes, the README doctest passes, and the build itself is the `#![deny(missing_docs)]` check (S17). This is the last task in the feature; once it is done, F2's qa-plan scenarios S1-S19 all pass under the project's single `cargo test` command (S19).
