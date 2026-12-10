# Plan: Postgres backend
**Status:** Approved
**Feature:** F6 Postgres backend (#10)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@2d15c2d4dd989ccb0eef409b7e90240fd1d7ba64

## Global constraints

Normative sources: PRD section "F6. Postgres backend" at `2d15c2d4dd989ccb0eef409b7e90240fd1d7ba64`, `architecture.md` at `82f2f90` (Approved), and `qa-plan.md` at `6a8355a` (Approved, scenarios S1–S16, all automated, none user-facing). Where this plan names a type, a signature, SQL, or constant, those documents are exact; this plan only sequences the work. F5 (`Palace`, the private `Backend` trait, schema version 2, `replay_pair`, `plan_keyed_assert`, `plan_invalidate`, `earlier_for`, `previous_id`, and `tests/conformance/`) is already on this branch and is the base F6 edits.

F6 changes no user interface (`User-visible: no`, per architecture.md and the PRD). There is no UX document and no sign-off sheet. Every scenario is automated and non-user-facing (qa-plan S1–S16, column "User-facing" = n).

Setup assets. `compose.yaml` at the repository root is the single committed, idempotent setup step: `docker compose up -d --wait` starts Postgres 16 with user/password/db `palace`/`palace`/`palace` on host port `${PALACE_PG_PORT:-5432}` (container port stays `5432`) and `max_connections=200`. `PALACE_PG_PORT` lets a contributor whose own machine already has something bound to 5432 pick a free port instead; CI sets no `PALACE_PG_PORT` and gets the default. No seed script, no throwaway account, and no flag beyond the existing `postgres` cargo feature (already enabled for every `cargo test` run through the self dev-dependency Task 1 adds) are needed: every Postgres test creates and drops its own schema, so there is no shared fixture to seed and nothing to reset between runs beyond `docker compose down -v` for a killed run's leftover schemas. Every test that needs the database calls a `#[cfg(test)]` helper that panics naming `PALACE_TEST_POSTGRES_URL` when that variable is unset or empty — the test URL is contributor- and CI-supplied, `postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace` in this repository's documented setup (literally `postgres://palace:palace@127.0.0.1:5432/palace` in CI, which sets no `PALACE_PG_PORT`), and the helper does not otherwise validate the host; restricting it to a loopback address is not sensible here because the PRD and architecture put that discipline on the contributor's own environment (`CONTRIBUTING.md`) and on CI (`compose.yaml` plus a fixed env line), not on the library's test code, and a stricter check would just be a second place to keep in sync with those documents.

Constraints that apply to every task:

- Verification is plain `cargo test` at the repository root. No task passes `--features` or `--all-features`. Default features (`sqlite` only) govern `cargo build` for a consumer; `cargo test` additionally compiles the `postgres` feature through the self dev-dependency Task 1 adds, per architecture.md "Plain `cargo test` enables `postgres` by depending on this crate". A task whose scenarios are not all green yet is done when the tests it names pass under that command and the remaining F6 tests still fail at runtime (or fail by panicking on a missing `PALACE_TEST_POSTGRES_URL`, which is itself the expected S3 behavior). Only the last task in Wave 4 makes the whole command pass against a running Compose database and exit non-zero with it unset, per S3.
- `docker compose up -d --wait` with `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace` exported (i.e. `postgres://palace:palace@127.0.0.1:5432/palace` unless `PALACE_PG_PORT` is set to something else) must be running for any task whose covered scenarios need it. A task that only edits `compose.yaml`, `CONTRIBUTING.md`, or a non-Postgres layout assertion does not need the database up to reach its own "done" state, but `cargo test` still runs the Postgres suite against whatever database is reachable, so a worker who cannot start Compose in its sandbox must say so and report partial completion rather than silently skipping the Postgres cases; the controller runs the full command before merging.
- No task's public surface exceeds architecture.md's Interfaces: `Palace::open_postgres`, `Palace::postgres_migrations`, and the re-exported `PostgresMigration` struct. `Backend` gains no new method beyond the nine F5 already declares; `PostgresBackend` implements those nine. No task adds a `Store` trait, a backend enum, a generic `Palace<B>`, a pool-size or TLS argument on `open_postgres`, a schema version above 2, a new column, or edits to `replay.rs`'s public shape, `slot.rs`, `invalidate.rs`, `chain.rs`, `position.rs`, or `error.rs`.
- Every task reuses `replay_pair`, `inactive_seqs`, `held_at`, `previous_id`, `earlier_for`, `plan_keyed_assert`, and `plan_invalidate` from `replay.rs`, `chain.rs`, `slot.rs`, and `invalidate.rs` as they stand after F5. No task re-encodes those rules in SQL.
- Rust 1.91 floor stays; `rust-version` in `crates/palace/Cargo.toml` does not change. The `postgres` 0.19, `r2d2` 0.8, and `r2d2_postgres` 0.18 dependency versions are exactly architecture.md's "One r2d2 pool of blocking `postgres` connections per handle" decision; no task substitutes a different crate or version range.
- Workers commit their own work when their sandbox allows it. A worker that cannot commit (no git credentials, a sandboxed environment that blocks `git commit`) reports its diff and completion state instead, and the controller commits it before the next wave's tasks start from that commit.

Public surface after Task 1 (architecture.md Interfaces). Later tasks fill behavior; they do not add further public items.

```rust
pub struct PostgresMigration {
    pub version: i64,
    pub statements: &'static str,
}

impl Palace {
    #[cfg(feature = "postgres")]
    pub fn open_postgres(url: &str) -> Result<Palace, PalaceError>;

    #[cfg(feature = "postgres")]
    pub fn postgres_migrations() -> &'static [PostgresMigration];
}
```

`lib.rs` re-exports `PostgresMigration` under the same `cfg`. `Backend` gains no methods; `PostgresBackend` implements `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `worlds_rows`, `fact_rows`, and `overwrite_fact_payload`.

Crate-private additions (architecture.md Decisions and Interfaces):

```rust
// crates/palace/src/clock.rs
pub(crate) fn recorded_at_millis() -> Result<i64, PalaceError>;

// crates/palace/src/postgres/mod.rs
pub(crate) struct PostgresBackend { /* r2d2 pool */ }
pub(crate) const OPEN_CONNECT_TIMEOUT: std::time::Duration;
pub(crate) fn open(url: &str) -> Result<Palace, PalaceError>;

// crates/palace/src/postgres/schema.rs
pub(crate) const CURRENT_SCHEMA_VERSION: i64; // 2
pub(crate) const MIGRATION_ADVISORY_KEY: i64; // 0x7061_6C61_6365_0001
pub(crate) fn migrations() -> &'static [PostgresMigration];
pub(crate) fn open_or_migrate(client: &mut postgres::Client) -> Result<(), PalaceError>;
```

`Palace::open_postgres` forwards to `crate::postgres::open(url)` and `Palace::postgres_migrations` forwards to `crate::postgres::schema::migrations()`. Both forwarders are written once, in Task 1, and never change again: Task 2 fills in `migrations()` and `open`'s body without touching `palace.rs`, which keeps `palace.rs` a Task-1-only file for the rest of this plan.

`require_non_empty` moves from `sqlite/mod.rs` to `palace.rs` as `pub(crate)`; `recorded_at_millis` moves from `sqlite/mod.rs` to the new `clock.rs` as `pub(crate)`. Both backends call the moved functions; neither backend's observable behavior changes by the move.

Automated scenario names (qa-plan.md, all automated, none user-facing):

| Id | Test |
| --- | --- |
| S1 | `suite::conformance_suite!(Postgres)` in `tests/conformance/postgres.rs`, over the unchanged `cases::` functions, including `replay_matches_facts_property` and `recall_as_of_canonical_bytes_match_after_later_writes` |
| S2 | `postgres::current_state_recall_uses_facts_lookup_index` |
| S3 | `suite::conformance_suite!(Postgres)` plus the unit-test URL helper; `cargo test` with `PALACE_TEST_POSTGRES_URL` unset is the separate, expected-nonzero run |
| S4 | `postgres::open_closed_port_is_store_unavailable` |
| S5 | `layout::compose_file_pins_postgres_16`; the Postgres conformance macro passing against that database |
| S6 | `postgres::twenty_writers_store_every_assert` |
| S7 | `postgres::twenty_writers_store_every_assert` |
| S8 | `postgres::twenty_writers_store_every_assert` |
| S9 | `postgres::twenty_writers_store_every_assert` |
| S10 | `postgres::world_lock_blocks_only_that_world` |
| S11 | `postgres::world_lock_blocks_only_that_world` |
| S12 | `postgres::world_lock_blocks_only_that_world` |
| S13 | `postgres::host_applied_migrations_match_library_open`, `postgres::reopen_runs_no_migration`, `postgres::newer_schema_version_is_rejected`, `postgres::concurrent_opens_on_a_fresh_schema_succeed` |
| S14 | `layout::contributing_explains_postgres_tests` |
| S15 | `layout::ci_workflow_runs_cargo_test_on_rust_1_91` (updated) plus the CI workflow run itself |
| S16 | `layout::maestro_test_command_is_cargo_test` |

`current_state_recall_uses_facts_lookup_index`, `open_closed_port_is_store_unavailable`, `twenty_writers_store_every_assert`, and `world_lock_blocks_only_that_world` are `#[cfg(test)]` functions inside `crates/palace/src/postgres/mod.rs`. `host_applied_migrations_match_library_open`, `reopen_runs_no_migration`, `newer_schema_version_is_rejected`, and `concurrent_opens_on_a_fresh_schema_succeed` are `#[cfg(test)]` functions inside `crates/palace/src/postgres/schema.rs`. They live in the library crate, not `tests/conformance/`, because they need `pg_locks`, `EXPLAIN`, raw `seq` reads, or a raw admin client — the same reason F5's `replay::tests` and `chain::tests` live beside their functions. All of them call the `#[cfg(test)]` URL helper, so an unset `PALACE_TEST_POSTGRES_URL` fails them by name, same as the conformance harness.

## Waves

Wave 1 is Task 1 alone. It writes every automated scenario above and the minimum scaffolding for the crate to compile with those tests in place: the `postgres`, `r2d2`, and `r2d2_postgres` optional dependencies and the `[dev-dependencies]` self path dependency and `postgres` dev-dependency architecture.md's "Plain `cargo test` enables `postgres`" decision specifies, the public `open_postgres`/`postgres_migrations`/`PostgresMigration` signatures, each forwarding to a crate-private stub that itself returns `unimplemented!()`, the moved `clock::recorded_at_millis` and `palace::require_non_empty`, new stub files `postgres/mod.rs` and `postgres/schema.rs` holding every production function signature from this plan's "Crate-private additions" section with `unimplemented!()` bodies (so the test bodies below compile and fail at runtime instead of failing to compile), the moved `conformance_suite!` macro, the new `Postgres` harness, and the updated `layout.rs` assertions. It does not write `compose.yaml`, `CONTRIBUTING.md`, or `.github/workflows/ci.yml` — Task 2's group owns those, and until they exist `layout::compose_file_pins_postgres_16` and `layout::contributing_explains_postgres_tests` fail by panicking on a missing file, which is this task's expected "failing test" state for S5 and S14, the same way F5's Task 1 left `todo!()` panics for its own domain tests. S16 passes immediately: `.maestro/config.yml` already reads `test_command: cargo test` and no task edits that file.

Wave 2 is Task 2, Task 3, and Task 4 together. They depend only on Task 1 and do not depend on each other. Task 2 edits `crates/palace/src/postgres/schema.rs` and the `open`-related half of `crates/palace/src/postgres/mod.rs` (the pool, `OPEN_CONNECT_TIMEOUT`, and `open`'s body); Task 3 edits `compose.yaml` and `.github/workflows/ci.yml`; Task 4 edits `CONTRIBUTING.md`. The three tasks touch disjoint files. Task 3 and Task 4 do not need Task 2's code to reach their own "done" state (their scenarios are static-content layout checks and a CI run), but S5's "the suite passes against that database" and S15's "which passes the SQLite and Postgres suites" are not fully green until Wave 4 lands; Task 3 and Task 4 are done when their layout assertions pass and the workflow/Compose files are correct, not when the whole suite is green.

Wave 3 is Task 5 alone. It depends on Task 2 (it needs `open`'s pool and `PostgresBackend` construction in place) and edits the write half of `crates/palace/src/postgres/mod.rs`: the world-row lock preamble, `seq`/`fact_id` allocation, and `assert`/`invalidate`/`revert`. Task 2 and Task 5 both touch `crates/palace/src/postgres/mod.rs`, so they cannot share a wave even though Task 5's logic is independent of Task 2's migration batches; this is the same "one file, sequenced tasks" shape F5's plan used for `sqlite/mod.rs`.

Wave 4 is Task 6 alone. It depends on Task 5 (same file again: `crates/palace/src/postgres/mod.rs`) and fills what remains of the read half — `recall`, `recall_all`, `worlds_rows`, `overwrite_fact_payload`, and the query-plan test — plus whatever remains for the full suite, including CI's actual run, to pass. `fact_rows` and `history` move up into Task 5, because `twenty_writers_store_every_assert` needs both to verify S6–S9 and this plan does not want that test's pass criterion sitting in a later wave than the code it exercises. Task 6 is the task that makes plain `cargo test` exit 0 against the Compose database and exit non-zero naming `PALACE_TEST_POSTGRES_URL` when that variable is unset.

No task edits `replay.rs`, `slot.rs`, `invalidate.rs`, `chain.rs`, `position.rs`, or `error.rs`. After Task 1, no task edits `Cargo.toml`, `Cargo.lock`, `lib.rs`, `palace.rs`, `model.rs`, `tests/conformance.rs`, `tests/conformance/suite.rs`, `tests/conformance/postgres.rs`, `tests/conformance/sqlite.rs`, or `docs/README.md`.

Tier is `pool` for Tasks 1–4 and 6: scaffolding, migrations, static files, and the read path are ordinary library-and-SQL work with no concurrency hazard worth a heavier model. Task 5 is tier `heavy`: it writes the one-row `SELECT ... FOR UPDATE` preamble and the sequence allocation that S6–S12 exercise with twenty concurrent handles and a raw session racing `pg_locks`, which is the part of this feature most likely to need careful transaction-boundary reasoning to avoid a deadlock, a lock escape past its transaction, or a sequence gap; a weaker model's latent bug here would surface as a flaky concurrency test rather than a clean compile failure, which is expensive to debug after the fact. Role is `dev` for every task except Task 4, which is `tech-writer` for the contributor-facing prose in `CONTRIBUTING.md`.

### Task 1. Write failing tests for the Postgres backend
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** crates/palace/Cargo.toml, Cargo.lock, crates/palace/src/lib.rs, crates/palace/src/palace.rs, crates/palace/src/model.rs, crates/palace/src/clock.rs, crates/palace/src/sqlite/mod.rs, crates/palace/src/postgres/mod.rs, crates/palace/src/postgres/schema.rs, crates/palace/src/layout.rs, crates/palace/tests/conformance.rs, crates/palace/tests/conformance/suite.rs, crates/palace/tests/conformance/postgres.rs, crates/palace/tests/conformance/sqlite.rs, docs/README.md
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14, S15, S16

Commit the work as checkpoints that each compile, in this order, same discipline as F5's Task 1.

(a) Manifest, module wiring, and the Postgres stub modules, in this sub-order so every intermediate state still compiles if split further: first add the new files, then wire the crate root and `palace.rs` to them, so nothing ever references a module that does not exist yet in the same commit.

Add `crates/palace/src/postgres/mod.rs` with `pub(crate) struct PostgresBackend` (a field holding `r2d2::Pool<r2d2_postgres::PostgresConnectionManager<postgres::NoTls>>`, so the type checks, no other fields), `pub(crate) const OPEN_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);`, `pub(crate) fn open(url: &str) -> Result<Palace, PalaceError> { unimplemented!("postgres open") }`, `impl Backend for PostgresBackend` with all nine methods bodied `unimplemented!("postgres <method>")`, and `pub(crate) mod schema;` declaring the sibling file below — `pub(crate)`, not plain `mod`, because `palace.rs` calls `crate::postgres::schema::migrations()` from outside `postgres`'s own module tree, and a plain `mod schema;` would make `schema` private to `postgres/mod.rs` and that call would not compile. Add `crates/palace/src/postgres/schema.rs` with `pub(crate) const CURRENT_SCHEMA_VERSION: i64 = 2;`, `pub(crate) const MIGRATION_ADVISORY_KEY: i64 = 0x7061_6C61_6365_0001;`, `pub(crate) fn migrations() -> &'static [PostgresMigration] { unimplemented!("postgres_migrations") }`, and `pub(crate) fn open_or_migrate(client: &mut postgres::Client) -> Result<(), PalaceError> { unimplemented!("open_or_migrate") }`. Task 2 fills in `migrations()` and `open_or_migrate`'s bodies and never needs to touch `palace.rs` or this file's `pub(crate) mod schema;` line.

Only once those two files exist, wire the rest of the crate to them. In `crates/palace/Cargo.toml`: add `postgres = { version = "0.19", optional = true }`, `r2d2 = { version = "0.8", optional = true }`, `r2d2_postgres = { version = "0.18", optional = true }` under `[dependencies]`; change the `postgres` feature from `postgres = []` to `postgres = ["dep:postgres", "dep:r2d2", "dep:r2d2_postgres"]` (leave `default = ["sqlite"]` and `sqlite = ["dep:rusqlite"]` as they are); add under `[dev-dependencies]` `palace = { path = ".", features = ["postgres"] }` (no `version` key) and `postgres = { version = "0.19" }`, next to the existing `tempfile` and `proptest` lines. Let `cargo test` regenerate `Cargo.lock`; do not hand-edit it. In `crates/palace/src/lib.rs` add `mod clock;` (no `pub`, doc comment: "Shared timestamp helper.") and `#[cfg(feature = "postgres")] mod postgres;` (doc comment matching the existing `sqlite` module line), and re-export `PostgresMigration` under the same `cfg` next to the other model re-exports. In `crates/palace/src/palace.rs` add `open_postgres` and `postgres_migrations` with the signatures above, each `#[cfg(feature = "postgres")]`, doc comments, and bodies that forward immediately to the stubs just added — `open_postgres` calls `crate::postgres::open(url)`; `postgres_migrations` calls `crate::postgres::schema::migrations()` — so `palace.rs` never needs a second edit once Task 1 lands; move `require_non_empty`'s existing body here as `pub(crate) fn require_non_empty(...)` (same signature and behavior it has in `sqlite/mod.rs` today) and update `sqlite/mod.rs` to call `crate::palace::require_non_empty` instead of its own copy — delete the copy. In `crates/palace/src/model.rs` add `pub struct PostgresMigration { pub version: i64, pub statements: &'static str }` with doc comments on the struct and both fields, derives `Clone, Copy, Debug, Eq, PartialEq`. Add `crates/palace/src/clock.rs` with `pub(crate) fn recorded_at_millis() -> Result<i64, PalaceError>`, moving the existing body out of `sqlite/mod.rs` byte-for-byte (same signature, same `PalaceError` on a clock that reads before the Unix epoch), and update `sqlite/mod.rs` to call `crate::clock::recorded_at_millis()?` exactly where it called its own copy. Existing F2–F5 tests still pass; `cargo build` with default features is unaffected because the new deps are optional and `default` stays `["sqlite"]`.

(b) Postgres-only unit tests, as `#[cfg(test)] mod tests` blocks beside the stub functions they exercise, each starting with a private `require_test_url() -> String` helper that reads `PALACE_TEST_POSTGRES_URL` and panics with that exact variable name in the message when it is missing or empty (one such helper in `postgres/mod.rs`, a second, textually identical in purpose, in `postgres/schema.rs`, per architecture.md "The helper lives in two places that cannot share a `pub(crate)` function"). In `postgres/mod.rs`: `current_state_recall_uses_facts_lookup_index` (S2 — opens a schema, asserts 1,000 unkeyed facts through `Palace`, then on a raw client runs `BEGIN`, `SET LOCAL enable_seqscan = off`, `EXPLAIN` of the executed recall query, asserts the plan text contains `facts_lookup` and `facts` and not `log`, and rolls back), `open_closed_port_is_store_unavailable` (S4 — `Palace::open_postgres("postgres://127.0.0.1:1/palace")` returns `Err(PalaceError::StoreUnavailable)` with `code()` `store_unavailable` in under 3 seconds, asserted with a literal, not the `OPEN_CONNECT_TIMEOUT` constant), `twenty_writers_store_every_assert` (S6–S9 — twenty threads, twenty `open_postgres` handles, one schema, one world, one unkeyed assert each; all return `Ok`; a raw autocommit reader polls `SELECT seq FROM log WHERE world = $1 ORDER BY seq` during the run and asserts each poll is exactly `1..=max`; after the join, seqs are `1..=20`; each `fact_id == seq`; `replay_pair` on the full log equals `probe_fact_rows`), and `world_lock_blocks_only_that_world` (S10–S12). A blocked `SELECT ... FOR UPDATE` does not show up in `pg_locks` as an ungranted lock on the `worlds` relation — both sessions hold a granted `AccessShareLock`/`RowShareLock` on the relation itself, and Postgres represents the row-lock wait as the blocked backend waiting on the *transaction id* of the session that holds the row, via `XactLockTableWait`. So the test identifies the waiter this way: seed world A (one assert through `Palace`, which Task 5 implements). Open the raw session and run `SELECT pg_backend_pid()`, recording it as `raw_pid`; then `BEGIN; SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE` for world A, held open. Before starting the Palace write to A, snapshot `SELECT pid FROM pg_stat_activity WHERE datname = current_database() AND pid <> $raw_pid` as `baseline_pids` (pre-existing backends to exclude — the `postgres` crate's own admin connections, if any, show up here and are excluded this way). Start the Palace write to A on a thread, then poll, with a timeout, for a row from:

```sql
SELECT waiting.pid
FROM pg_locks waiting
JOIN pg_locks holding
  ON holding.locktype = 'transactionid'
 AND holding.transactionid = waiting.transactionid
 AND holding.granted = true
 AND holding.pid = $1 -- raw_pid
WHERE waiting.locktype = 'transactionid'
  AND waiting.granted = false
  AND waiting.pid <> $1
  AND waiting.pid <> ALL($2) -- baseline_pids
```

A matching row's `pid` is necessarily the new backend the write-to-A thread just checked out (nothing else is running yet), so its presence is "the Palace write to world A observed waiting on that lock, via `pg_locks`," satisfying S10 without needing the pool to expose which physical connection serves which call. The test cross-checks the same pid with `SELECT pg_blocking_pids($3)` (the found `pid`) containing `raw_pid`, which must also hold since `pg_blocking_pids` is itself derived from this same wait edge. While that poll still finds the row (S11), start and complete a Palace write to B on the same handle and assert it returns `Ok` before the raw session commits. The world-A thread itself records its own completion `Instant` the moment `assert` returns, into a `Mutex<Option<Instant>>` (or an `AtomicBool` "done" flag plus a separately recorded `Instant`) the main test thread can read without blocking on `join()`; comparing two `Instant`s taken on different threads, one right before `COMMIT` and one after `join()` returns, cannot show that A finished *before* the commit happened — it can only show A finished before the main thread noticed, which is true even if A had actually completed early. So, immediately before the raw session's `COMMIT` — after the `pg_locks` wait was observed and the world-B write has completed — the test first asserts the world-A thread's "done" flag is still unset (A is still blocked). Only then does it commit the raw session, recording that `COMMIT`'s `Instant`, and then `join()` the world-A thread and assert both that its `Ok` arrived and that the `Instant` it recorded for its own completion is strictly after the `COMMIT`'s `Instant` (S12). In `postgres/schema.rs`: `host_applied_migrations_match_library_open`, `reopen_runs_no_migration`, `newer_schema_version_is_rejected`, and `concurrent_opens_on_a_fresh_schema_succeed` (S13 — bodies per architecture.md's Acceptance tests table row for line 183, with one deliberate deviation: `reopen_runs_no_migration` and `newer_schema_version_is_rejected` need a row that the migration/reopen/rejection must leave untouched, and `PostgresBackend::assert` is still `unimplemented!()` at this point in the plan (Task 5), so both tests seed that row with a raw SQL `INSERT` on the admin client — one `log` row (`op = 'assert'`, `seq = 1`, a literal position and payload) and the matching `facts` row (`fact_id = 1`, same payload, `valid_to` `NULL`), plus `UPDATE worlds SET head_seq = 1` — after the schema is migrated and before the behavior under test runs. This keeps the row-unchanged assertion meaningful (byte-identical payload and `valid_to` before and after) without depending on `assert`'s own correctness, which Task 5 still has to prove separately through the conformance suite and `twenty_writers_store_every_assert`. `host_applied_migrations_match_library_open` and `concurrent_opens_on_a_fresh_schema_succeed` seed nothing and are unaffected by this deviation.). Every one of these functions calls `require_test_url()` first, so they fail by panicking naming `PALACE_TEST_POSTGRES_URL` when it is unset, and otherwise fail at runtime on the `unimplemented!()` stubs from checkpoint (a) once a database is reachable.

(c) Shared harness plumbing for S1, S3, and S5. Move the `conformance_suite!` macro out of `tests/conformance/sqlite.rs` into a new `tests/conformance/suite.rs`, exported with `pub(crate) use` so both harnesses invoke the one list; update `tests/conformance/sqlite.rs` to call `suite::conformance_suite!(Sqlite)` with no behavior change. Add `crates/palace/tests/conformance/postgres.rs` with a `Postgres` harness implementing `Harness` (`new`, `open`, `worlds_rows`, `fact_rows`, `overwrite_fact_payload`) over the public probes: `Harness::new` reads `PALACE_TEST_POSTGRES_URL` through a private helper that panics naming it when unset or empty, creates a schema named `palace_<pid>_<n>` (process id plus an atomic counter) over an admin connection on the base URL, calls `Palace::open_postgres` with that URL plus `options=-csearch_path=<schema>` appended, and its `Drop` runs `DROP SCHEMA IF EXISTS <schema> CASCADE` on the admin connection, including on panic. Add `suite::conformance_suite!(Postgres)` at the end of this file. Declare both new files in `crates/palace/tests/conformance.rs` with `#[path = "conformance/..."]` module lines, alongside the existing ones. These cases fail at runtime (missing-URL panic, or the `unimplemented!()` backend once a database is reachable), which is S1 and S3's expected state until Wave 4; S5's `layout::compose_file_pins_postgres_16` test (added in checkpoint (d)) fails separately until Task 3 adds `compose.yaml`.

(d) `layout.rs` updates. Update `workspace_matches_f1_floor`'s dependency-table assertion to the new `[dependencies]` body (including `postgres`, `r2d2`, `r2d2_postgres`) and the new `[dev-dependencies]` body (including the self dependency and the `postgres` dev-dependency). Update `default_features_enable_sqlite_only`'s `[features]` body to the new `postgres = ["dep:postgres", "dep:r2d2", "dep:r2d2_postgres"]` line, and replace the `cfg!(not(feature = "postgres"))` assertion with `assert!(cfg!(feature = "sqlite") && cfg!(feature = "postgres"))` plus a comment-free note in the test that this is the `cargo test` build, not `cargo build`'s default (per architecture.md's Risks: "the self dev-dependency enables `postgres` for every test target"). Update `ci_workflow_runs_cargo_test_on_rust_1_91` to require `compose` and `PALACE_TEST_POSTGRES_URL` in `.github/workflows/ci.yml` and drop those two from the forbidden list, keeping `services:`, `--features`, `--all-features`, `mix test`, and `elixir` forbidden; also require `image: postgres:16` by reading `compose.yaml`. Add `compose_file_pins_postgres_16` (S5), reading `compose.yaml` and asserting it contains `image: postgres:16`. Add `contributing_explains_postgres_tests` (S14), reading `CONTRIBUTING.md` and asserting it contains `compose.yaml`, `PALACE_TEST_POSTGRES_URL`, and `cargo test`. Add `maestro_test_command_is_cargo_test` (S16), reading `.maestro/config.yml` and asserting it contains `test_command: cargo test`; this one passes immediately since the file already reads that way and no task edits it.

(e) `docs/README.md`: replace the "Still planned: the Postgres backend (F6)" sentence with a short paragraph that `open_postgres` exists, the `postgres` feature is off by default, and `cargo test` needs the Compose database, matching architecture.md's Boundaries paragraph.

Done when `cargo test` at the repository root compiles. The Postgres conformance suite and the four new `postgres`/`schema` unit-test groups compile and fail at runtime — on the `unimplemented!()` stubs once a reachable `PALACE_TEST_POSTGRES_URL` is set, or on the missing-variable panic when it is not (which is S3's actual passing shape for the "unset" half of that scenario; the "cases run" half stays red until Wave 4). `compose_file_pins_postgres_16` and `contributing_explains_postgres_tests` fail because those files do not exist yet. `maestro_test_command_is_cargo_test` and the SQLite conformance suite pass. Existing F1–F5 tests pass unchanged. Do not pass `--features` or `--all-features`.

### Task 2. Postgres migrations and fail-fast open
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/postgres/schema.rs, crates/palace/src/postgres/mod.rs
**Covers:** S4, S13

Implement `postgres/schema.rs` per architecture.md "Migrations are ordered SQL the host can run; open takes one advisory lock": the two `PostgresMigration` batches (batch 1 creates `log`, `facts`, `worlds`, `meta`, the `log_pair` and `facts_lookup` indexes, and `INSERT INTO meta (schema_version) VALUES (1)`; batch 2 creates `facts_slot_start` per the architecture's exact `CREATE UNIQUE INDEX` text and `UPDATE meta SET schema_version = 2`; every `TEXT` column `COLLATE "C"`, every integer column `BIGINT`, positions and payloads `bytea`); `migrations()` returning those two batches in order (`Palace::postgres_migrations()` already forwards to it from Task 1, with the doc comment architecture.md specifies there: advisory-lock constant in decimal, forward-only, ordered, includes the version write); `open_or_migrate` running the three-step transaction (`SELECT pg_advisory_xact_lock(8097872770524053505)`, `SELECT to_regclass('meta')`, then the version comparison and batch application or `SchemaTooNew` rollback) exactly as architecture.md's decision describes, with no `IF NOT EXISTS` and no `CREATE INDEX CONCURRENTLY`.

Implement the open half of `postgres/mod.rs`: `open(url)` parses `url` with `postgres::Config::from_str` (a parse failure is `StoreUnavailable` before any socket opens), applies `OPEN_CONNECT_TIMEOUT` via `connect_timeout` only when the parsed config has none, calls `config.connect(postgres::NoTls)` once (a refused connection, auth failure, TLS requirement under `NoTls`, or a connect timeout is `StoreUnavailable`, with no retry), runs `open_or_migrate` on that client, drops the client, and on success builds `r2d2::Pool` with `PostgresConnectionManager::new(config, NoTls)`, `max_size(8)`, `min_idle(Some(0))`, default `connection_timeout` (30s), returning `Palace::from_backend(Box::new(PostgresBackend { pool }))`. A migration error or `SchemaTooNew` returns `Err` with no pool built. Write the `map` function that turns `postgres::Error` and `r2d2::Error` into `PalaceError` without including the connection string or any source text in the `Display` output, used by this path and reused by Tasks 5 and 6. Leave the nine `Backend` methods on `PostgresBackend` as the `unimplemented!()` stubs Task 1 left; this task does not touch them.

Do not touch `crates/palace/Cargo.toml`, `lib.rs`, `palace.rs`, `model.rs`, `clock.rs`, `tests/conformance/`, `layout.rs`, `compose.yaml`, `CONTRIBUTING.md`, or `.github/workflows/ci.yml`.

Done, against a running `docker compose up -d --wait` database with `PALACE_TEST_POSTGRES_URL` exported: `open_closed_port_is_store_unavailable` passes (S4). `host_applied_migrations_match_library_open`, `reopen_runs_no_migration`, `newer_schema_version_is_rejected`, and `concurrent_opens_on_a_fresh_schema_succeed` pass (S13). The Postgres conformance suite and the write/read-dependent unit tests still fail on `unimplemented!()`. Do not pass `--features` or `--all-features`.

### Task 3. Compose file and CI workflow
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** compose.yaml, .github/workflows/ci.yml
**Covers:** S5, S15

Add `compose.yaml` at the repository root exactly as architecture.md's "CI starts `compose.yaml`" decision specifies: `postgres:16`, env `POSTGRES_USER`/`POSTGRES_PASSWORD`/`POSTGRES_DB` all `palace`, port mapping `"${PALACE_PG_PORT:-5432}:5432"` (host side configurable via `PALACE_PG_PORT`, container side fixed at `5432`), `command: ["postgres", "-c", "max_connections=200"]`, and the `pg_isready` healthcheck with `interval: 2s`, `timeout: 5s`, `retries: 20`. Update `.github/workflows/ci.yml`'s existing F1 job: keep `pull_request`/`push: branches: [main]`, `ubuntu-latest`, `actions/checkout@v7`, `dtolnay/rust-toolchain@1.91`, and `run: cargo test`; add a step running `docker compose up -d --wait` before the test step, and set `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:5432/palace` as an env on the `run: cargo test` step — CI sets no `PALACE_PG_PORT`, so Compose's `5432` default applies and this URL's literal port is correct as written. Do not add a `services:` block, `--features`, `--all-features`, `mix test`, or `elixir`.

Do not touch `crates/palace/src/layout.rs` (Task 1 already wrote the assertions this file must satisfy), `CONTRIBUTING.md`, or anything under `crates/palace/`.

Done when `layout::compose_file_pins_postgres_16` passes (S5's layout half). The CI run itself (S15's "which passes the SQLite and Postgres suites" half) only goes green once Wave 4 lands and a workflow run executes against it; this task is done when the workflow file and Compose file are correct and the layout checks pass, not when a full suite run has happened in CI.

### Task 4. Contributor instructions for the Postgres suite
**Role:** tech-writer
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** CONTRIBUTING.md
**Covers:** S14

Add `CONTRIBUTING.md` at the repository root. It tells a contributor to start Postgres with `docker compose up -d --wait`, export `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:5432/palace`, and run `cargo test` from the repository root with no extra flags; it says that if port 5432 is already taken on their machine, they can set `PALACE_PG_PORT` to a free port before starting Compose (e.g. `PALACE_PG_PORT=5433 docker compose up -d --wait`) and must then point `PALACE_TEST_POSTGRES_URL` at that same port, e.g. `postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace`; it says an unset `PALACE_TEST_POSTGRES_URL` fails the run and names that variable; it says `docker compose down` stops the server and `docker compose down -v` drops leftover per-test schemas after an interrupted run. It mentions Docker as the external dependency for `compose.yaml`.

Do not touch anything under `crates/palace/` or `.github/`.

Done when `layout::contributing_explains_postgres_tests` passes (S14).

### Task 5. World-row lock and incremental writes
**Role:** dev
**Tier:** heavy
**Wave:** 3
**Depends on:** 2
**Files:** crates/palace/src/postgres/mod.rs
**Covers:** S6, S7, S8, S9, S10, S11, S12

Replace the `unimplemented!()` bodies of `PostgresBackend::assert`, `invalidate`, and `revert` per architecture.md "A write locks the world row and takes `seq` from `head_seq`": validate with `require_non_empty` before checking out a connection; inside one transaction, `INSERT INTO worlds (world, head_seq) VALUES ($1, 0) ON CONFLICT (world) DO NOTHING` then `SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE`; `new_seq = head_seq + 1` via `checked_add` (overflow is `StoreUnavailable`); run the keyed or invalidate plan in Rust via `plan_keyed_assert`/`plan_invalidate` exactly as F5's SQLite backend does, insert the log row and the facts row (or, for `revert`, run `replay_pair` over the pair's log including the candidate revert entry, mapping `ReplayError::Conflict` to `RevertConflict` and `ReplayError::Unavailable` to `StoreUnavailable`, delete-and-reinsert that pair's `facts`), then `UPDATE worlds SET head_seq = $2 WHERE world = $1`, and commit. A rollback removes the `head_seq` 0 row this transaction inserted, if any. `fact_id` equals `new_seq`. No statement calls `nextval`; no `SEQUENCE` or `SERIAL` column is touched. Use the `map` function Task 2 added for every `postgres::Error`/`r2d2::Error` translation.

Also replace `PostgresBackend::fact_rows`'s `unimplemented!()` body, moved up from Task 6's scope because `twenty_writers_store_every_assert` needs `probe_fact_rows` (S9's "facts equals that full replay" check) and `assert` is the only thing standing between that test and a pass. `fact_rows` runs the F5-shaped statement in Postgres syntax (`SELECT fact_id, observer, subject, key, timeline, payload, valid_from, valid_to FROM facts WHERE world = $1 AND timeline = 'main' ORDER BY fact_id`), decodes positions with `Position::from_bytes` (a corrupt position is `StoreUnavailable`), and does not read `log`.

`twenty_writers_store_every_assert`'s S6 half also asserts that all twenty writes appear in `history` (qa-plan.md's "every assert is stored" scenario, verified by history length and contents, not just by `fact_rows`), so this task additionally replaces `PostgresBackend::history`'s `unimplemented!()` body: a plain `SELECT` of `log` ordered by `seq`, decoded the same way F5's SQLite backend decodes a `HistoryEntry` (position, payload, `recorded_at`), with no replay involved. `history` needs no transaction beyond a single read.

Leave `recall`, `recall_all`, `worlds_rows`, and `overwrite_fact_payload` as `unimplemented!()`. Leave `open`, `OPEN_CONNECT_TIMEOUT`, and `postgres/schema.rs` as Task 2 left them.

Do not touch `crates/palace/src/postgres/schema.rs` or any file outside `crates/palace/src/postgres/mod.rs`.

Done, against a running Compose database: `twenty_writers_store_every_assert` passes in full, including its history-length check (S6–S9), and `world_lock_blocks_only_that_world` passes (S10–S12). The Postgres conformance suite still fails on `unimplemented!()` read paths (`recall`/`recall_all` are exercised by most conformance cases; a handful of cases that only call `assert`/`invalidate`/`revert`/`history` may now pass incidentally, which is fine and not a target of this task). Do not pass `--features` or `--all-features`.

### Task 6. Reads, probes, and the full suite
**Role:** dev
**Tier:** pool
**Wave:** 4
**Depends on:** 5
**Files:** crates/palace/src/postgres/mod.rs
**Covers:** S1, S2, S3, S5, S15, S16

Replace the remaining `unimplemented!()` bodies: `recall`, `recall_all`, `worlds_rows`, and `overwrite_fact_payload` (`fact_rows` and `history` moved to Task 5). `recall`/`recall_all` open `BEGIN ISOLATION LEVEL REPEATABLE READ` (no `FOR UPDATE`), read `head_seq`, and either run the indexed current-state query (named `RECALL_QUERY`, matching F5's SQLite shape and columns, `ORDER BY valid_from, fact_id` relying on `bytea` `memcmp` order and `COLLATE "C"` text order) or, for `Some(n)` with `0 < n < head`, load `log` entries with `seq <= n` and call `replay_pair`, `held_at`, `previous_id`, and `earlier_for` exactly as F5's SQLite backend does, mapping both `ReplayError` variants to `StoreUnavailable` on a read. `worlds_rows` and `overwrite_fact_payload` mirror the F5 SQLite statements in Postgres syntax (`$1`-style placeholders), per architecture.md's Decisions and Data flow sections. Write the `current_state_recall_uses_facts_lookup_index` test's underlying production behavior: current-state `recall` must use the `facts_lookup` index and must not read `log`, so `EXPLAIN` of `RECALL_QUERY` names it.

Confirm end to end against a running Compose database: the full Postgres conformance suite (S1), the query-plan test (S2), and that `cargo test` with `PALACE_TEST_POSTGRES_URL` unset exits non-zero naming it while the SQLite suite still runs (S3). Trigger (or ask the controller to trigger) a CI run on this branch to confirm S5's and S15's "the suite passes against it" halves; the layout checks for those two scenarios already pass from Tasks 1 and 3.

Do not touch `crates/palace/src/postgres/schema.rs`, `Cargo.toml`, `lib.rs`, `palace.rs`, `model.rs`, `clock.rs`, `tests/conformance/`, `layout.rs`, `compose.yaml`, `CONTRIBUTING.md`, or `.github/workflows/ci.yml`.

Done when plain `cargo test` at the repository root, with `docker compose up -d --wait` running and `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:5432/palace` exported (no `PALACE_PG_PORT` override needed on this run), exits 0, covering S1, S2, S4 (still green from Task 2), S5 through S13 (still green from Tasks 2, 3, and 5), S14 (still green from Task 4), and S16. A separate run with that variable unset exits non-zero and names it (S3). Do not pass `--features` or `--all-features`.
