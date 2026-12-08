# Plan: Invalidate and earlier memories
**Status:** Approved
**Feature:** F4 Invalidate and earlier memories (#8)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8

## Global constraints

Normative sources: PRD section "F4. Invalidate and earlier memories" at `483253dc9c1f6bb7548d9f7d9ba50ece154190c8`, `architecture.md` at `6a1bac17934dc70fb1f31022267b705a2c3b55a0` (Approved), and `qa-plan.md` at `3d5d37a441ba729bf902fab521cea66e3042123e` (Approved, scenarios S1–S13, all automated). Where this plan names a type, a signature, or SQL, those documents are exact; this plan only sequences the work. F3 (`Palace`, the SQLite backend, schema version 2, `plan_keyed_assert`, and `tests/conformance/`) is already on this branch and is the base F4 edits.

F4 changes no user interface (`User-visible: no`, per architecture.md and the PRD). There is no UX document and no sign-off sheet. Every scenario is automated and non-user-facing (qa-plan S1–S13, column "User-facing" = n).

No setup assets, seeding, services, accounts, flags, or service stubs are needed. Each conformance case creates its own temporary on-disk SQLite store through `Harness`. Unit tests construct ranges or facts in memory. There is no Compose file, no `.maestro/signoff/` material, and no `PALACE_TEST_POSTGRES_URL`. No task reads that variable, and none sets it. The work is entirely Rust. The only verification command is plain `cargo test` at the repository root.

Constraints that apply to every task:

- Package identity is unchanged: `palace` `0.1.0`, edition `2024`, `rust-version = "1.91"`, `license = "MIT OR Apache-2.0"`, `description = "Temporal memory graph"`. No task edits `Cargo.toml` or `Cargo.lock`. No task adds a dependency.
- No task writes Postgres code, a `Postgres` harness, `compose.yaml`, anything under `bindings/elixir`, or anything under `.github/`. F4 is SQLite-only; F6 owns Postgres.
- The verification command for every task is plain `cargo test` at the repository root. No task passes `--features`, `--all-features`, or sets `PALACE_TEST_POSTGRES_URL`. Default features (`sqlite` on) are what every test runs under. A task whose scenarios are not all green yet is done when the tests it names pass and the remaining F4 tests still fail at runtime. Only Task 5 makes the whole command exit 0.
- `crates/palace/src/lib.rs` already has `#![deny(missing_docs)]`. Every new public type, field, and `Palace::invalidate` has a doc comment. `PalaceError::FactNotFound` (code `fact_not_found`, display "fact was not found") and `PalaceError::InvalidateOutOfRange` (code `invalidate_out_of_range`, display "invalidate position is outside the held range") already exist. F4 is the first operation that returns them. No task edits `error.rs`. `palace_error_codes_match_q3` stays as it is.
- F4's boundary, enforced by every task: no `revert`, no `export`, no `import`, no `as_of_seq` request field, no `with_previous` on `RecallAllRequest`, no `previous` or `earlier` column, no schema-version bump, no new index, no `PRAGMA journal_mode`, no change to `PRAGMA busy_timeout = 5000`, no connection pool. `docs/design.md` stays as it is. `README.md` changes only the doctest's `RecallRequest` literal, which must gain `with_previous: false` so `cargo test` still compiles. The doctest's assertion stays the payload check.
- `invalidate.rs` and `chain.rs` are crate-private and are not behind `feature = "sqlite"`, so F5's replay and F6's Postgres backend can call `plan_invalidate` and `earlier_for`. `mod invalidate` and `mod chain` in `lib.rs` are unconditional. This feature does not edit `slot.rs`. The held predicate stays duplicated on purpose.
- A rejected invalidate leaves `worlds.head_seq`, history length, and `facts.valid_to` as they were, and creates no `worlds` row when the world had none. The invalidate history payload is an empty blob, never SQL `NULL`. `earlier: None` means the caller did not request a chain. `Some(empty)` means a chain was requested and the memory has no strictly earlier fact. `recall_all` always returns `earlier: None`.

Public surface after Task 1 (architecture.md Interfaces). Later tasks fill behavior. They do not add further public items.

```rust
pub struct InvalidateRequest {
    pub world: String,
    pub fact_id: u64,
    pub at: Position,
}

pub struct InvalidateResult {
    pub seq: u64,
}

pub struct Fact {
    pub id: u64,
    pub key: Option<String>,
    pub payload: Vec<u8>,
    pub valid_from: Position,
    pub valid_to: Option<Position>,
}
```

`Fact` has no `previous` and no `earlier`. `RecallRequest` gains `with_previous: bool`. `RecallAllRequest` is unchanged. `Memory` gains `earlier: Option<Vec<Fact>>`. Derives match the neighboring model types: `Clone, Debug, Eq, PartialEq` on `InvalidateRequest`, `Fact`, and `Memory`; `Clone, Copy, Debug, Eq, PartialEq` on `InvalidateResult`.

```rust
impl Palace {
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError>;

    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError>;
    pub fn invalidate(&self, request: InvalidateRequest) -> Result<InvalidateResult, PalaceError>;
    pub fn recall(&self, request: RecallRequest) -> Result<RecallResult, PalaceError>;
    pub fn recall_all(&self, request: RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    pub fn history(&self, request: HistoryRequest) -> Result<HistoryResult, PalaceError>;
}
```

`Backend` gains `fn invalidate(&self, request: &InvalidateRequest) -> Result<InvalidateResult, PalaceError>`. `Palace::invalidate` forwards to that method. `lib.rs` re-exports `Fact`, `InvalidateRequest`, and `InvalidateResult` next to the existing model types.

Crate-private additions (architecture.md Interfaces and Decisions):

```rust
pub(crate) struct HeldRange {
    pub valid_from: Position,
    pub valid_to: Option<Position>,
}

/// `Ok` means the caller sets `facts.valid_to` to `at`.
/// `target` is `None` when this world has no active assert with that fact id.
pub(crate) fn plan_invalidate(
    target: Option<&HeldRange>,
    at: &Position,
) -> Result<(), PalaceError>;
```

```rust
pub(crate) fn earlier_for(facts: &[Fact], held_from: &Position, at: &Position) -> Vec<Fact>;
```

`None` from `plan_invalidate` is `Err(PalaceError::FactNotFound)`. A `Some` range returns `Ok(())` only when `valid_from < at` and the fact is held at `at`: `valid_to` is `None`, or `at < valid_to`. Every other `at` returns `Err(PalaceError::InvalidateOutOfRange)`, including `at == valid_from`, `at < valid_from`, `at == valid_to`, and `at > valid_to`. Comparisons use `Position`'s `Ord`.

`earlier_for` keeps facts whose `valid_from < held_from` and whose `valid_from <= at`, sorts `valid_from` descending then `id` descending, and clones those facts into a new vec. It has no `valid_to` predicate. `valid_from > at` is dropped. A fact with `valid_from == at` stays when `valid_from < held_from`. The batch statement is stricter (`valid_from < at`) and never needs to pass a row that starts at the query position.

Schema version stays 2. `MIGRATION_1`, `MIGRATION_2`, and `CURRENT_SCHEMA_VERSION` stay as F3 left them. No task adds a migration.

Automated scenario names (qa-plan.md, all automated, none user-facing):

| Id | Test |
| --- | --- |
| S1 | `conformance::cases::invalidate_open_fact_ends_range_and_appends_history::<H>` |
| S2 | `conformance::cases::invalidate_shortens_end_and_keeps_both_entries::<H>` |
| S3 | `conformance::cases::invalidate_out_of_range_leaves_log_unchanged::<H>` |
| S4 | `conformance::cases::invalidate_non_assert_leaves_log_unchanged::<H>` |
| S5 | `conformance::cases::recall_with_previous_earlier_is_nearest_first::<H>` |
| S6 | `conformance::cases::recall_with_previous_crosses_gap::<H>` |
| S7 | `conformance::cases::recall_with_previous_unkeyed_earlier_is_empty::<H>` |
| S8 | `conformance::cases::recall_with_previous_hides_later_starts::<H>` |
| S9 | `conformance::cases::recall_without_with_previous_omits_earlier::<H>` |
| S10 | `cargo test` (F2, F3, and F4 SQLite conformance suite instantiated for `Sqlite`) |
| S11 | `invalidate::tests` functions whose names contain `plan_invalidate`; `cargo test -p palace plan_invalidate` |
| S12 | `chain::tests` functions whose names contain `earlier_for`; `cargo test -p palace earlier_for` |
| S13 | `conformance::cases::invalidate_follows_position_order::<H>` |

`<H>` is the generic `Harness` parameter from `conformance/cases.rs`, instantiated as `Sqlite` in `conformance/sqlite.rs` via `conformance_suite!`. Cases in `cases.rs` see only `palace::*` and `Harness`. S11 and S12 live in the library modules because they have no store. The `cargo test -p palace <filter>` filters match the test-function names, so every S11 function name contains `plan_invalidate` and every S12 function name contains `earlier_for`.

## Waves

Wave 1 is Task 1 alone. It writes every automated test named above, and only the public types and stubs those tests need in order to compile. Every new test fails at runtime. A compile error is not a done state for Task 1. `Palace::invalidate` and `SqliteBackend::invalidate` are `todo!()`. `plan_invalidate` and `earlier_for` are `todo!()` with their final signatures. `memory_from_fact` sets `earlier` to `Some(Vec::new())` when `key` is `Some`, and to `None` when `key` is `None`. The keyed placeholder is what makes S9 fail: that scenario expects `None` on a flag-off keyed recall, and F3 already fills `previous`. Setting `None` for keyed memories would make S9 pass before the batch exists. Unkeyed memories stay `None`, so `assert_unkeyed_memory` still passes and S7 (which expects `Some(empty)` once the flag is on) still fails.

Wave 2 is Task 2 and Task 3 together. They do not depend on each other. Task 2 edits only `crates/palace/src/invalidate.rs`. Task 3 edits only `crates/palace/src/chain.rs`. Neither opens SQLite. Task 1 has already declared both modules from `lib.rs` and has already written the unit tests in those files. These two tasks replace the `todo!()` bodies and leave the tests' assertions as written.

Wave 3 is Task 4 alone. It replaces the `todo!()` body of `SqliteBackend::invalidate` in `crates/palace/src/sqlite/mod.rs` and calls `plan_invalidate`. It depends on Task 2.

Wave 4 is Task 5 alone. It wires the `with_previous` batch in the same `crates/palace/src/sqlite/mod.rs` and calls `earlier_for`. It depends on Task 3 and Task 4. Task 4 and Task 5 share a file, so they are not one wave. `sqlite/mod.rs` is one file: the invalidate write and the recall batch are sequenced, not parallel.

No task edits `error.rs`, `position.rs`, `slot.rs`, `Cargo.toml`, `Cargo.lock`, or `docs/design.md`. After Task 1, no task edits `model.rs`, `palace.rs`, `lib.rs`, `schema.rs`, `cases.rs`, `sqlite.rs`, or `README.md`.

Tier is `pool` for every task. The change is library code plus tests; nothing needs a named tier. Role is `dev` for every task.

### Task 1. Write failing tests for invalidate and earlier memories
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** crates/palace/tests/conformance/cases.rs, crates/palace/tests/conformance/sqlite.rs, crates/palace/src/model.rs, crates/palace/src/palace.rs, crates/palace/src/lib.rs, crates/palace/src/invalidate.rs, crates/palace/src/chain.rs, crates/palace/src/sqlite/mod.rs, crates/palace/src/sqlite/schema.rs, README.md
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13

Add the ten case functions from architecture.md's Acceptance tests, generic over `H: Harness`, and the ten `conformance_suite!` lines in `tests/conformance/sqlite.rs` inside the existing macro, after the F3 cases, in the order architecture.md lists them. Leave `conformance_suite!(Sqlite)` as the only instantiation. Do not add a `Harness` method.

`cases.rs` bodies assert only through `Palace` and `Harness::worlds_rows`. Add a private `invalidate(world, fact_id, at)` helper beside `keyed` that builds `InvalidateRequest`. Add a private `recall_with_previous` helper that copies `recall_request` and sets `with_previous: true`. `recall_request` sets `with_previous: false`, so existing callers stay on the F3 read. Leave every existing F2 and F3 function's assertions unchanged, except the two compile fixes below.

Compile fixes, and nothing else, in existing literals. Each new `RecallRequest` sets `with_previous: false`. Each new `Memory` pattern names `earlier`.

- `cases.rs` `recall_request` sets `with_previous: false`. `assert_unkeyed_memory` gains `earlier` and asserts `None`. Its only caller is `recall_returns_exact_payload_and_unkeyed_fields`.
- `sqlite/mod.rs` `recall_at` and the `RecallRequest` in `recall_maps_corrupt_valid_from_to_store_unavailable` set `with_previous: false`.
- `schema.rs` `newer_schema_version_is_rejected` sets `with_previous: false`. Do not change `CURRENT_SCHEMA_VERSION`, `MIGRATION_1`, or `MIGRATION_2`.
- `README.md` doctest sets `with_previous: false`. Leave the payload assertion.

`memory_from_fact` sets `earlier: None` when `row.key` is `None`, and `earlier: Some(Vec::new())` when `row.key` is `Some`. Do not run a second query. Do not read `request.with_previous` in this task. `recall_all` goes through the same `memory_from_fact`, so a keyed `recall_all` memory also carries `Some(empty)` until Task 5.

Public types and the trait method are the final signatures from Global constraints, with doc comments. `Palace::invalidate` is:

```rust
pub fn invalidate(&self, request: InvalidateRequest) -> Result<InvalidateResult, PalaceError> {
    self.backend.invalidate(&request)
}
```

`SqliteBackend::invalidate` is `todo!("invalidate")`. It must not open a transaction and must not write. `plan_invalidate` and `earlier_for` are the final signatures and `todo!()` bodies. `HeldRange` is the final struct. Declare `mod invalidate;` and `mod chain;` next to `mod slot`, with module doc comments. Re-export `Fact`, `InvalidateRequest`, and `InvalidateResult`.

Case inputs, all in world `wheel-of-time`, observer `rand`, subject `moiraine`, unless a case says otherwise. The keyed cases use key `trust`. Positions come from `position(...)`. `recorded_at` uses the same `unix_millis` before/after window as `history_includes_all_fields_in_seq_order`.

- S1 `invalidate_open_fact_ends_range_and_appends_history`: unkeyed assert at `[1]`, payload `trust`. That result's `fact_id` and `seq` are 1. Invalidate fact 1 at `[5]` returns `Ok` with `seq` 2. Recall at `[1]` and at `[4]` returns one memory: id 1, payload `trust`, `valid_to` `Some([5])`. Recall at `[5]` and at `[6]` is empty. History length is 2 and `as_of_seq` is 2. Entry 0 is `Op::Assert`, `target_seq` `None`, `at` `[1]`, payload `trust`. Entry 1 is `Op::Invalidate`, `target_seq` `Some(1)`, `at` `[5]`, payload empty, `key` `None`, observer `rand`, subject `moiraine`, timeline `main`, `recorded_at` inside the window taken around the invalidate call. Worlds probe is 1.
- S2 `invalidate_shortens_end_and_keeps_both_entries`: unkeyed assert at `[1]`, invalidate at `[9]` returns seq 2, invalidate at `[5]` returns seq 3. Recall at `[4]` returns the fact with `valid_to` `Some([5])`. Recall at `[5]` and at `[8]` is empty. History length is 3. Seq 1 is still `Assert` with `target_seq` `None` and `at` `[1]`. Seq 2 is `Invalidate`, `at` `[9]`, `target_seq` `Some(1)`, payload empty. Seq 3 is `Invalidate`, `at` `[5]`, `target_seq` `Some(1)`, payload empty.
- S3 `invalidate_out_of_range_leaves_log_unchanged`: unkeyed assert at `[5]`. Invalidate at `[5]` and at `[4]` each return `Err(PalaceError::InvalidateOutOfRange)` whose `code()` is `invalidate_out_of_range`. `as_of_seq` stays 1, history length stays 1, the worlds probe stays 1, and recall at `[5]` still has `valid_to` `None`. A following invalidate at `[9]` returns seq 2. Invalidate at `[9]`, at `[10]`, and at `[5]` each return `InvalidateOutOfRange`. `as_of_seq` is still 2, history length is still 2, and recall at `[8]` still has `valid_to` `Some([9])`. Recall at `[9]` is empty.
- S4 `invalidate_non_assert_leaves_log_unchanged`: invalidate fact 1 in an empty `wheel-of-time` returns `Err(PalaceError::FactNotFound)` whose `code()` is `fact_not_found`, and the worlds probe is 0. Assert in `wheel-of-time` at `[1]` (fact 1). Invalidate that fact id in world `other` returns `FactNotFound`, the `other` probe is 0, and `wheel-of-time`'s `as_of_seq` stays 1. Invalidate fact 99 in `wheel-of-time` returns `FactNotFound` and the head stays 1. Invalidate fact 1 at `[5]` returns seq 2. Invalidate fact id 2 returns `FactNotFound` and history length stays 2.
- S5 `recall_with_previous_earlier_is_nearest_first`: keyed asserts at `[1]`, `[3]`, and `[5]` with payloads `a`, `b`, and `c`. Recall at `[5]` through `recall_with_previous` returns one memory, the `[5]` assert, with `valid_to` `None`. `previous` is the `[3]` assert's id. `earlier` is `Some` of two `Fact`s: the `[3]` fact then the `[1]` fact, payloads `b` then `a`, `valid_to` `Some([5])` then `Some([3])`, keys `Some("trust")`. `earlier[0].id == previous`. Build those expected values as `Fact`. `Fact` has no chain field, so equality is the nested-list check.
- S6 `recall_with_previous_crosses_gap`: keyed assert `trust` at `[1]`, invalidate that fact at `[3]`, keyed assert `trust` at `[5]`. Recall at `[4]` is empty. Recall at `[5]` through `recall_with_previous` returns the `[5]` fact, `previous` equal to the `[1]` fact's id, and `earlier` `Some` of that `[1]` fact with its payload and `valid_to` `Some([3])`. History contains the invalidate with `key` `Some("trust")`, `target_seq` of the `[1]` fact, and `at` `[3]`, then the `[5]` assert.
- S7 `recall_with_previous_unkeyed_earlier_is_empty`: two unkeyed asserts, at `[1]` payload `a` and at `[2]` payload `b`. Recall at `[2]` through `recall_with_previous` returns both memories. Each has `previous: None` and `earlier: Some(empty vec)`.
- S8 `recall_with_previous_hides_later_starts`: the three-start slot from S5. Recall at `[3]` through `recall_with_previous`. `memories` contains only the `[3]` fact. `earlier` contains only the `[1]` fact. The `[5]` fact's id is in neither list.
- S9 `recall_without_with_previous_omits_earlier`: the three-start slot. Recall at `[5]` through `recall_request`. `previous` is the `[3]` id and `earlier` is `None`. `recall_all` at `[5]` reports that same `previous` and `earlier: None` on that memory.
- S13 `invalidate_follows_position_order`: unkeyed assert at `[-1]`. Invalidate at `[-1]` returns `InvalidateOutOfRange` and the head stays 1. Invalidate at `[2, 5]` returns seq 2. Recall at `[2]` and at `[2, 4]` returns the fact with `valid_to` `Some([2, 5])`. Recall at `[2, 5]` returns none. The invalidate history entry's `at` is `[2, 5]`.

S11, in `invalidate.rs`'s `#[cfg(test)] mod tests`. Each function name contains `plan_invalidate`. Use `Position::from_slice`. Assert `code()` on the two error variants.

- `plan_invalidate_missing_target_is_fact_not_found`: `plan_invalidate(None, &[5])` is `Err(FactNotFound)`.
- `plan_invalidate_at_or_before_start_is_out_of_range`: an open range at `[5]` rejects `at` `[5]` and `at` `[4]` with `InvalidateOutOfRange`.
- `plan_invalidate_at_or_after_end_is_out_of_range`: a range `[5, 9)` rejects `at` `[9]` and `at` `[10]` with `InvalidateOutOfRange`.
- `plan_invalidate_open_and_ended_inside_range_are_ok`: an open `[1]` at `[5]` is `Ok(())`. An ended `[1, 9)` at `[5]` is `Ok(())`. Clone the `HeldRange` before the call and assert it is unchanged after.
- `plan_invalidate_follows_position_order`: an open fact at `[-1]` rejects `at` `[-1]` and accepts `at` `[2, 5]`. An ended fact with `valid_from` `[2, 5]` and `valid_to` `[2, 6]` rejects `at` `[2, 5]` and `at` `[2, 6]`, and accepts `at` `[2, 5, 1]`.

S12, in `chain.rs`'s `#[cfg(test)] mod tests`. Each function name contains `earlier_for`. Build `Fact` values with key `Some("trust")` and distinct payloads so equality checks the whole value.

- `earlier_for_orders_nearest_first`: facts at `[1]`, `[3]`, and `[5]`. `held_from` `[5]`, `at` `[5]`. The result is the `[3]` fact then the `[1]` fact. The `[5]` fact is absent.
- `earlier_for_drops_starts_after_at`: the same three facts, `held_from` `[3]`, `at` `[3]`. The result is only the `[1]` fact. The `[5]` fact is absent even though the caller passed it.
- `earlier_for_keeps_ended_fact_across_gap`: fact `[1]` with `valid_to` `Some([3])`, and fact `[5]`. `held_from` `[5]`, `at` `[5]`. The result is the `[1]` fact, including `valid_to` `Some([3])`.
- `earlier_for_keeps_start_equal_to_at_when_before_held`: a fact whose `valid_from` equals `at`, with `held_from` strictly after `at`, is kept. This pins `valid_from <= at` on the function. The batch SQL in Task 5 uses `valid_from < at` and does not rely on this row surviving the query.
- `earlier_for_id_tie_break_is_descending`: two facts with `valid_from` `[1]` and ids 1 and 2. `held_from` `[5]`, `at` `[5]`. The result order is id 2 then id 1.

Done when `cargo test` at the repository root compiles and every new test runs. Every new conformance test, every `plan_invalidate_*` test, and every `earlier_for_*` test fails at runtime: invalidate calls hit `todo!("invalidate")`, and the unit tests hit `todo!()` in the two planners. S9 fails on `assert_eq` against `None`, because the keyed stub returns `Some(empty)`. S5, S6, and S8 fail because that stub is not the chain. S7 fails because unkeyed `earlier` is still `None`. Existing F2 and F3 tests pass, including `recall_returns_exact_payload_and_unkeyed_fields`, `keyed_recall_previous_is_nearest_earlier_start`, `current_state_recall_uses_facts_lookup_index`, the schema tests, `palace_error_codes_match_q3`, and the README doctest. Exit status is non-zero (S10). Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 2. Implement the pure invalidate planner
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/invalidate.rs
**Covers:** S11

Replace the `todo!()` body of `plan_invalidate`. Leave `HeldRange`, the signature, the module docs, and every Task 1 test assertion unchanged.

`None` returns `Err(PalaceError::FactNotFound)`. Otherwise return `Ok(())` only when `valid_from < at` and (`valid_to` is `None` or `at < valid_to`). Every other position returns `Err(PalaceError::InvalidateOutOfRange)`. Use `Position`'s `Ord`. Do not write through the borrowed `HeldRange`. Do not return the position; the caller's `at` is the new `valid_to`.

This task has no store. S1, S2, S3, S4, and S13 stay red until Task 4 calls the function from `SqliteBackend::invalidate`.

Do not touch `sqlite/`, `chain.rs`, `lib.rs`, `cases.rs`, or `tests/conformance/sqlite.rs`.

Done when `cargo test -p palace plan_invalidate` passes under plain `cargo test` at the repository root. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 3. Implement earlier-chain ordering
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/chain.rs
**Covers:** S12

Replace the `todo!()` body of `earlier_for`. Leave the signature, the module docs, and every Task 1 test assertion unchanged.

Keep facts whose `valid_from < held_from` and whose `valid_from <= at`. Drop `valid_from > at` even when `held_from` is after `at`. Do not read `valid_to`. Clone the kept facts into a new `Vec` and sort by `valid_from` descending, then `id` descending. Do not reorder the input slice. Do not nest, and do not read a `previous` field. `Fact` has neither.

This task has no store. S5, S6, S7, S8, and S9 stay red until Task 5 calls the function from `recall_in`.

Do not touch `sqlite/`, `invalidate.rs`, `lib.rs`, `cases.rs`, or `tests/conformance/sqlite.rs`.

Done when `cargo test -p palace earlier_for` passes under plain `cargo test` at the repository root. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 4. Wire invalidate into SQLite
**Role:** dev
**Tier:** pool
**Wave:** 3
**Depends on:** 2
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S1, S2, S3, S4, S13

Replace `todo!("invalidate")` on `SqliteBackend::invalidate`. Leave `Palace::invalidate` as the forwarder Task 1 added. Leave validation helpers, `map`, `busy_timeout`, journal mode, `insert_assert`, `INSERT_LOG`, `RECALL_QUERY`, `RECALL_ALL_QUERY`, and `memory_from_fact` as they are. `map` still turns every `rusqlite::Error` into `StoreUnavailable`.

Reject an empty `world` with `EmptyArgument` before any transaction, using `require_non_empty`. `fact_id` and `at` have no empty form. Then use `with_immediate`, the same `BEGIN IMMEDIATE` path as `assert`. Inside that transaction, before any `INSERT` or `UPDATE`:

1. Convert `fact_id` with `i64::try_from`. Overflow is `StoreUnavailable`.
2. `SELECT valid_from, valid_to, observer, subject, key FROM facts WHERE world = ?1 AND fact_id = ?2 AND timeline = 'main'`. No row calls `plan_invalidate(None, &request.at)`. A corrupt position blob is `StoreUnavailable`.
3. Call `plan_invalidate` with the decoded `HeldRange`. `FactNotFound` and `InvalidateOutOfRange` return before the log insert. `end_tx` rolls the transaction back. `worlds.head_seq` is unchanged. A world that had no `worlds` row still has none.

On `Ok`, still inside the transaction: read `head_seq`, allocate `new_seq = head + 1` (`checked_add`; overflow is `StoreUnavailable`), insert one log row, update the fact, upsert `worlds`. The update is the existing `CLOSE_FACT` statement with `valid_to = at.to_bytes()`, and it must change one row. Zero rows is `StoreUnavailable` and a rollback. Commit returns `InvalidateResult { seq: new_seq }`. The fact id does not change. No `facts` row is inserted.

The log insert is a new statement. Leave `INSERT_LOG` byte-for-byte:

```sql
INSERT INTO log (
    world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
) VALUES (?1, ?2, 'invalidate', ?3, 'main', ?4, ?5, ?6, ?7, ?8, ?9)
```

`target_seq` is the fact id. `at` is the request position, not the fact's `valid_from`. `observer`, `subject`, and `key` are the values copied from the `facts` row. `timeline` is `main`. `payload` binds an empty `Vec<u8>`, not `None`. `recorded_at` is `recorded_at_millis()`. A second successful invalidate appends another row and updates `facts.valid_to` again. It does not rewrite the first invalidate's `at`, `seq`, or `target_seq`.

`history_in`, `HISTORY_QUERY`, and `parse_op` stay as they are. `parse_op` already accepts `invalidate`.

Do not edit `slot.rs`. A later keyed assert still loads the slot and sees the `valid_to` this update wrote. S6's recall assertions stay red until Task 5; this task's job on that scenario is the log row and the `valid_to` that S1, S2, and S13 already lock.

Keep every Task 1 test and assertion unchanged. Do not touch `schema.rs`, `invalidate.rs`, `chain.rs`, `lib.rs`, `palace.rs`, `model.rs`, `cases.rs`, or `sqlite.rs`.

Done when `invalidate_open_fact_ends_range_and_appends_history`, `invalidate_shortens_end_and_keeps_both_entries`, `invalidate_out_of_range_leaves_log_unchanged`, `invalidate_non_assert_leaves_log_unchanged`, and `invalidate_follows_position_order` pass under plain `cargo test` at the repository root. The `plan_invalidate_*` tests still pass. The `with_previous` conformance cases still fail. `current_state_recall_uses_facts_lookup_index` still passes. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 5. Wire recall with_previous into SQLite
**Role:** dev
**Tier:** pool
**Wave:** 4
**Depends on:** 3, 4
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S5, S6, S7, S8, S9, S10

`SqliteBackend::recall` keeps today's validation, deferred transaction, `RECALL_QUERY`, and previous subquery. Do not edit the `RECALL_QUERY` or `RECALL_ALL_QUERY` strings. The previous expression stays the last selected column. `current_state_recall_uses_facts_lookup_index` explains `RECALL_QUERY` only and must still name `facts_lookup`, still read `facts`, and still not read `log`. Those 1,000 facts are unkeyed, and `recall_at` leaves `with_previous` false, so this task's batch does not run for that test.

Change `memory_from_fact` so every memory starts at `earlier: None`, keyed and unkeyed. That removes Task 1's keyed `Some(Vec::new())` placeholder.

When `with_previous` is false, `earlier` stays `None` and the earlier statement does not run. When `with_previous` is true and `head_seq` is 0, the result is empty and the earlier statement does not run. Otherwise, after the memories are decoded and still inside the same deferred transaction, one statement loads the candidate rows:

```sql
SELECT fact_id, key, payload, valid_from, valid_to
FROM facts
WHERE world = ?1
  AND timeline = 'main'
  AND observer = ?2
  AND subject = ?3
  AND key IS NOT NULL
  AND valid_from < ?4
```

`?4` is the query `at` (`to_bytes()`). The statement's parameter list is fixed. It returns every keyed fact for that pair that starts strictly before `at`, for every key, in whatever row order SQLite chooses. Group the decoded `Fact`s by `key` in Rust. A corrupt position, a negative `fact_id`, or any other SQLite failure on this read is `StoreUnavailable`, and `recall` returns no partial `RecallResult`. `fact_id` is decoded with the existing `u64_from_i64`.

For a memory whose `key` is `None`, set `earlier` to `Some(Vec::new())` and ignore the groups. For a memory whose `key` is `Some`, set `earlier` to `Some(earlier_for(&group, &memory.valid_from, &request.at))`. A missing group is an empty slice, so `earlier_for` returns an empty vec. The read still writes nothing.

`recall_all` never runs the batch statement. `RecallAllRequest` gains no field. Every memory `recall_all` returns keeps `earlier: None` and still has `previous` from the existing subquery.

The previous subquery is unchanged. For a keyed memory, `previous` is still the id of the nearest earlier `valid_from` in the slot, gaps ignored. The batch and `earlier_for` keep a fact that ended before a gap, so when `earlier` is `Some` and non-empty, `earlier[0].id` equals `previous`. Do not add an index. Do not assert an explain plan for the batch.

Keep every Task 1 test and assertion unchanged. Do not touch `schema.rs`, `chain.rs`, `invalidate.rs`, `lib.rs`, `palace.rs`, `model.rs`, `cases.rs`, or `sqlite.rs`. Leave the invalidate write path from Task 4 as it is, including the empty payload blob, `CLOSE_FACT`, and `busy_timeout`.

Done when plain `cargo test` at the repository root exits 0 with no `--features` flag and without `PALACE_TEST_POSTGRES_URL` set. That is S1–S13, including the F2 and F3 suites (S10), the `plan_invalidate_*` tests (S11), the `earlier_for_*` tests (S12), and `current_state_recall_uses_facts_lookup_index`.
