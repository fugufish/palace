# Plan: Revert and reproducible reads
**Status:** Approved
**Feature:** F5 Revert and reproducible reads (#9)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8

## Global constraints

Normative sources: PRD section "F5. Revert and reproducible reads" at `483253dc9c1f6bb7548d9f7d9ba50ece154190c8`, `architecture.md` at `7bcc76c7c085e7a39a98f20e5a8cf18d26595398` (Approved), and `qa-plan.md` at `b217ba7e522ab6c6e6191ee2b0585f5cba829b5b` (Approved, scenarios S1–S24, all automated). Where this plan names a type, a signature, or SQL, those documents are exact; this plan only sequences the work. F4 (`Palace`, the SQLite backend, schema version 2, `plan_keyed_assert`, `plan_invalidate`, `earlier_for`, and `tests/conformance/`) is already on this branch and is the base F5 edits.

F5 changes no user interface (`User-visible: no`, per architecture.md and the PRD). There is no UX document and no sign-off sheet. Every scenario is automated and non-user-facing (qa-plan S1–S24, column "User-facing" = n).

No seed data, accounts, flags, services, stubs, or reset step are required. There is no setup command beyond plain `cargo test` at the repository root. Each conformance case creates its own temporary on-disk SQLite store through `Harness`. Unit tests construct log entries, facts, and replayed slots in memory. The canonical codec fixture is a fixed hex string in `canonical.rs`. There is no Compose file, no `.maestro/signoff/` material, and no `PALACE_TEST_POSTGRES_URL`. No task reads that variable, and none sets it.

Constraints that apply to every task:

- Package identity is unchanged: `palace` `0.1.0`, edition `2024`, `rust-version = "1.91"`, `license = "MIT OR Apache-2.0"`, `description = "Temporal memory graph"`. The only manifest edit is Task 1's `proptest = "1.12"` dev-dependency in `crates/palace/Cargo.toml`, next to `tempfile`. No feature flag changes. `proptest-derive` is not added. The workspace `Cargo.toml` gains no dependency. `cargo test` updates `Cargo.lock`; no task hand-edits the lockfile. proptest 1.12.0's minimum Rust is 1.88, below this crate's 1.91 floor, so `rust-version` stays `1.91`. The edition-2024 resolver (v3) respects `rust-version` 1.91 when it selects a version, and `Cargo.lock` pins the exact release.
- No task writes Postgres code, a `Postgres` harness, `compose.yaml`, anything under `bindings/elixir`, or anything under `.github/`. F5 is SQLite-only; F6 owns Postgres and calls the same `cases` functions, including the property test and the reproducibility test.
- The verification command for every task is plain `cargo test` at the repository root. No task passes `--features`, `--all-features`, or sets `PALACE_TEST_POSTGRES_URL`. Default features (`sqlite` on) are what every test runs under. A task whose scenarios are not all green yet is done when the tests it names pass and the remaining F5 tests still fail at runtime. Only Task 6 makes the whole command exit 0. That green workspace `cargo test` is the completion check for this feature.
- `crates/palace/src/lib.rs` already has `#![deny(missing_docs)]`. Every new public type, field, `Palace::revert`, and hidden probe item has a doc comment. `PalaceError::RevertTargetMissing` (code `revert_target_missing`, display "revert target is missing"), `PalaceError::RevertTargetInactive` (code `revert_target_inactive`, display "revert target is inactive"), and `PalaceError::SeqOutOfRange` (code `seq_out_of_range`, display "sequence is past the log head") already exist. F5 is the first operation that returns them. Task 5 adds `PalaceError::RevertConflict` (code `revert_conflict`, display "revert conflicts with later entries") and is the first operation that returns it. Task 5 is the only task that edits `error.rs`. It adds the variant, its doc comment, the `code()` arm, the `Display` arm, the `expected` match arm, and the `palace_error_codes_match_q3` loop entry. The other variants stay as they are.
- F5's boundary, enforced by every task: no `export`, no `import`, no Postgres backend, no `as_of_seq` on `HistoryRequest`, no `previous` or `earlier` column, no schema-version bump, no new index, no `PRAGMA journal_mode`, no change to `PRAGMA busy_timeout = 5000`, no connection pool. `docs/design.md` stays as it is. `README.md` changes only the doctest's `RecallRequest` literal, which must gain `as_of_seq: None`. The doctest's assertion stays the payload check. `assert` and `invalidate` keep their incremental writes and do not call `replay_pair`. `INSERT_LOG`, `INSERT_INVALIDATE`, `RECALL_QUERY`, `RECALL_ALL_QUERY`, and `EARLIER_QUERY` stay byte-for-byte. `slot.rs`, `invalidate.rs`, and `position.rs` stay as they are. `schema.rs` changes only the one `RecallRequest` literal named in Task 1. `CURRENT_SCHEMA_VERSION`, `MIGRATION_1`, and `MIGRATION_2` stay as F4 left them.
- `replay.rs` is crate-private and is not behind `feature = "sqlite"`, so F6's Postgres backend can call `inactive_seqs`, `replay_pair`, and `held_at`. `mod replay` in `lib.rs` is unconditional. `previous_id` is added on the existing crate-private `chain.rs`.

Public surface after Task 1 (architecture.md Interfaces). Later tasks fill behavior. They do not add further public items.

```rust
pub struct RevertRequest {
    pub world: String,
    pub seq: u64,
}

pub struct RevertResult {
    pub seq: u64,
}
```

`RecallRequest` and `RecallAllRequest` gain `as_of_seq: Option<u64>`. `None` means the caller omitted it. `Memory`, `Fact`, and `HistoryEntry` gain no fields. Derives match the neighboring model types: `Clone, Debug, Eq, PartialEq` on `RevertRequest`; `Clone, Copy, Debug, Eq, PartialEq` on `RevertResult`.

```rust
impl Palace {
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError>;

    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError>;
    pub fn invalidate(&self, request: InvalidateRequest) -> Result<InvalidateResult, PalaceError>;
    pub fn revert(&self, request: RevertRequest) -> Result<RevertResult, PalaceError>;
    pub fn recall(&self, request: RecallRequest) -> Result<RecallResult, PalaceError>;
    pub fn recall_all(&self, request: RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    pub fn history(&self, request: HistoryRequest) -> Result<HistoryResult, PalaceError>;
}
```

`Backend` gains `fn revert`, `fn fact_rows`, and `fn overwrite_fact_payload` as in architecture.md Interfaces. `Palace::revert` forwards to `revert`. The two probe methods are `#[doc(hidden)]`, forward to the trait, and are not stable API. `lib.rs` re-exports `RevertRequest` and `RevertResult` next to the existing model types, and re-exports `FactRow` as `#[doc(hidden)]`.

`FactRow` lives in `model.rs` with public fields `fact_id`, `observer`, `subject`, `key`, `timeline`, `payload`, `valid_from`, and `valid_to`, derives `Clone, Debug, Eq, PartialEq`, and has a doc comment on the struct and each field.

Crate-private additions (architecture.md Decisions):

```rust
pub(crate) struct LogEntry {
    pub seq: u64,
    pub op: Op,
    pub target_seq: Option<u64>,
    pub key: Option<String>,
    pub at: Position,
    pub payload: Vec<u8>,
}

pub(crate) struct ReplayedFact {
    pub id: u64,
    pub key: Option<String>,
    pub payload: Vec<u8>,
    pub valid_from: Position,
    pub valid_to: Option<Position>,
}

pub(crate) enum ReplayError {
    Conflict,
    Unavailable,
}

pub(crate) fn inactive_seqs(entries: &[LogEntry]) -> Result<HashSet<u64>, PalaceError>;
pub(crate) fn replay_pair(entries: &[LogEntry]) -> Result<Vec<ReplayedFact>, ReplayError>;
pub(crate) fn held_at(valid_from: &Position, valid_to: &Option<Position>, at: &Position) -> bool;
```

`ReplayError` is the end state after Task 5. Task 1 and Task 2 committed `replay_pair` as `Result<Vec<ReplayedFact>, PalaceError>`, with planner errors mapped to `StoreUnavailable`. Task 5 changes that return type and does not reopen Task 1 or Task 2. `inactive_seqs` still returns only `Ok` or `StoreUnavailable`. `replay_pair` maps that error to `ReplayError::Unavailable`. `Conflict` is `plan_keyed_assert`'s `DuplicateStart`, or `plan_invalidate`'s `Err` when the fact is present. `Unavailable` is structural corruption and the two-facts-held branch of `plan_keyed_assert`. `replay_pair` does not return `PalaceError`.

```rust
pub(crate) fn previous_id(facts: &[Fact], held_from: &Position) -> Option<u64>;
```

`replay_pair` has no `n` parameter. The caller drops entries with `seq > N` before the call. `previous_id` keeps facts with `valid_from < held_from` and returns the id of the maximum `valid_from`, breaking a tie with the greater id. It does not read `valid_to`.

A rejected revert leaves `worlds.head_seq`, history length, and `facts` as they were, and creates no `worlds` row when the world had none. `revert` does not return `SeqOutOfRange`. A rejected `as_of_seq` writes nothing and creates no `worlds` row. The revert history payload is an empty blob, never SQL `NULL`.

Automated scenario names (qa-plan.md, all automated, none user-facing):

| Id | Test |
| --- | --- |
| S1 | `conformance::cases::revert_assert_hides_fact_and_keeps_history::<H>` |
| S2 | `conformance::cases::revert_of_revert_restores_assert::<H>` |
| S3 | `conformance::cases::revert_missing_target_leaves_log_unchanged::<H>` |
| S4 | `conformance::cases::revert_inactive_target_leaves_log_unchanged::<H>` |
| S5 | `conformance::cases::invalidate_reverted_fact_is_fact_not_found::<H>` |
| S6 | `conformance::cases::revert_assert_keeps_later_invalidate_in_history::<H>` |
| S7 | `conformance::cases::revert_of_revert_reapplies_invalidate::<H>` |
| S8 | `conformance::cases::recall_as_of_ignores_later_writes_and_reverts::<H>` |
| S9 | `conformance::cases::recall_as_of_zero_is_empty::<H>` |
| S10 | `conformance::cases::recall_as_of_past_head_is_seq_out_of_range::<H>` |
| S11 | `conformance::cases::recall_as_of_canonical_bytes_match_after_later_writes::<H>` |
| S12 | `conformance::cases::current_recall_sees_facts_payload_historical_sees_log::<H>` |
| S13 | `conformance::cases::restored_fact_invalidate_ends_range::<H>` |
| S14 | `conformance::cases::replay_matches_facts_property::<H>` |
| S15 | `cargo test` (F2, F3, F4, and F5 SQLite conformance suite instantiated for `Sqlite`) |
| S16 | `conformance::cases::revert_of_revert_of_invalidate_reapplies_invalidate::<H>` |
| S17 | `conformance::cases::revert_invalidate_restores_open_range::<H>` |
| S18 | `conformance::cases::revert_keyed_later_start_drops_abutment::<H>` |
| S19 | `conformance::cases::revert_keyed_rebuild_recomputes_abutment::<H>` |
| S20 | `canonical::tests`; `cargo test -p palace canonical::tests` |
| S21 | `replay::tests`; `cargo test -p palace replay::tests` |
| S22 | `chain::tests` functions whose names contain `previous_id`; `cargo test -p palace previous_id` |
| S23 | `conformance::cases::revert_of_revert_conflicting_invalidate_is_revert_conflict::<H>` |
| S24 | `conformance::cases::revert_of_revert_duplicate_keyed_start_is_revert_conflict::<H>` |

`<H>` is the generic `Harness` parameter from `conformance/cases.rs`, instantiated as `Sqlite` in `conformance/sqlite.rs` via `conformance_suite!`. Cases in `cases.rs` see `palace::*`, `Harness`, `super::canonical`, and `super::model_check`. They do not name `replay_pair`, `rusqlite`, or SQLite types. S20 lives in the integration-test crate. S21 and S22 live in the library modules because they have no store. The `previous_id` filter matches test-function names, so every S22 function name contains `previous_id`.

## Waves

Wave 1 is Task 1 alone. It is committed (`12ab404`). It wrote automated tests S1–S22, the canonical encoder and its hex fixture, the independent `model_check` checker, the proptest dev-dependency, the harness probe methods, and only the public types and `todo!()` stubs those tests needed in order to compile. S23 and S24 are listed on Task 1's Covers because that task names every automated scenario. Task 5 writes those two cases, because Tasks 1–4 are already committed and this plan does not insert a task ahead of Task 5. The tests Task 1 added failed at runtime except S20 until a later task implemented them. S9, S10, S21, and S22 pass from the committed wave-2 tasks. S20 passes in Task 1 because the oracle is the test helper itself; Task 6 lists it so the green workspace run keeps the fixture. A compile error is not a done state for Task 1.

The public signatures (`RevertRequest`, `RevertResult`, `as_of_seq`, `Backend::revert`, `Palace::revert`, `FactRow`, and the probe methods) land in Task 1 so the suite compiles. Task 4 does not edit `model.rs` or `palace.rs`. It fills the SQLite behavior of the `as_of_seq` bounds and the two probe statements. That is the adjustment to the suggested "model and API plumbing" task: the types are compile stubs in wave 1, and the store behavior that makes S9 and S10 pass is wave 2.

Wave 2 is Task 2, Task 3, and Task 4 together. They are committed (`430eecd`, `cf9e9e5`, `71aaef3`). They do not depend on each other. Task 2 edits only `crates/palace/src/replay.rs`. Task 3 edits only `crates/palace/src/chain.rs`. Task 4 edits only `crates/palace/src/sqlite/mod.rs`. Task 1 has already declared `mod replay`, added `previous_id`'s signature, and written the unit tests in those files.

Wave 3 is Task 5 alone. It is the uncommitted revert in `crates/palace/src/sqlite/mod.rs`: the pair rebuild is in the working tree, and that code maps every `replay_pair` error to `StoreUnavailable`. This task replaces that mapping with `ReplayError::Conflict` to `RevertConflict`, and it adds the variant, `ReplayError`, the S23 and S24 cases, the model checker's `revert_conflict` prediction, and property suffix steps 11–19. It depends on Task 2 and Task 4. Task 4 and Task 5 share `sqlite/mod.rs`, so they are not one wave. Task 5 also edits `replay.rs` (Task 2's file) and `cases.rs`, `sqlite.rs`, and `model_check.rs` (Task 1's files). Those pairs are different waves.

Wave 4 is Task 6 alone. It is not started. It replaces `todo!("historical recall")` in the same `crates/palace/src/sqlite/mod.rs` and calls `replay_pair`, `held_at`, `previous_id`, and `earlier_for`. It maps both `ReplayError::Conflict` and `ReplayError::Unavailable` to `StoreUnavailable`. It depends on Task 3 and Task 5. Task 5 and Task 6 share a file, so they are not one wave. `sqlite/mod.rs` is one file: probe and `as_of_seq` bounds, then the revert write, then the historical read, are sequenced.

No task edits `position.rs`, `slot.rs`, `invalidate.rs`, or `docs/design.md`. Task 5 is the only task that edits `error.rs`. After Task 1, no task edits `model.rs`, `palace.rs`, `lib.rs`, `schema.rs`, `canonical.rs`, `conformance.rs`, `Cargo.toml`, `Cargo.lock`, or `README.md`. Task 5 is the later edit to `cases.rs`, `tests/conformance/sqlite.rs`, `model_check.rs`, and `replay.rs`.

Tier is `pool` for every task. The change is library code plus tests; nothing needs a named tier. Role is `dev` for every task.

### Task 1. Write failing tests for revert and reproducible reads
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** crates/palace/Cargo.toml, Cargo.lock, crates/palace/src/lib.rs, crates/palace/src/model.rs, crates/palace/src/palace.rs, crates/palace/src/replay.rs, crates/palace/src/chain.rs, crates/palace/src/sqlite/mod.rs, crates/palace/src/sqlite/schema.rs, crates/palace/tests/conformance.rs, crates/palace/tests/conformance/cases.rs, crates/palace/tests/conformance/sqlite.rs, crates/palace/tests/conformance/canonical.rs, crates/palace/tests/conformance/model_check.rs, README.md
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14, S15, S16, S17, S18, S19, S20, S21, S22, S23, S24

Task 1 stays the only wave-1 task. The dev commits the work inside it as five checkpoints, in this order. Each commit compiles. The check is plain `cargo test` at the repository root: a checkpoint may add tests that fail at runtime, and it leaves the crate able to compile.

(a) API stubs, the `proptest` dev-dependency, and a compiling build. Manifest edit, generated `Cargo.lock`, public types, `Palace::revert`, probe forwarders, `SqliteBackend` `todo!` bodies, `mod replay`, the `previous_id` signature with a `todo!` body and no new tests yet, and the `as_of_seq: None` literal fixes. Existing F2, F3, and F4 tests pass.

(b) `canonical.rs`, its module line in `tests/conformance.rs`, and the hex fixture tests. S20 passes.

(c) Conformance cases S1–S19 other than the property test: S1–S13 and S16–S19, their `conformance_suite!` lines, the `cases.rs` helpers, and the `Harness` probe methods. S14 is checkpoint (d). S15 is this task's `cargo test` exit status, which stays non-zero. The new cases compile and fail at runtime.

(d) `model_check.rs`, its module line in `tests/conformance.rs`, and `replay_matches_facts_property` (S14), including its `conformance_suite!` line. Compiles. S14 fails at runtime.

(e) Unit-test stubs in `replay.rs` and `chain.rs` for S21 and S22. Compiles. Those tests fail on `todo!`.

Add `proptest = "1.12"` under `[dev-dependencies]` in `crates/palace/Cargo.toml`. Leave every other manifest field unchanged. Let `cargo test` update `Cargo.lock`. Do not hand-edit the lockfile.

Add the eighteen case functions from architecture.md's Acceptance tests, generic over `H: Harness`, and the eighteen `conformance_suite!` lines in `tests/conformance/sqlite.rs` inside the existing macro, after `invalidate_follows_position_order`, in the order architecture.md lists them. Leave `conformance_suite!(Sqlite)` as the only instantiation.

`cases.rs` bodies assert through `Palace`, `Harness`, `super::canonical`, and `super::model_check`. Add a private `revert(world, seq)` helper beside `invalidate` that builds `RevertRequest`. Add a private `recall_as_of` helper that copies `recall_request` and sets `as_of_seq: Some(n)`, and a private `recall_all_as_of` helper that copies `recall_all_request` the same way. `recall_request` and `recall_all_request` set `as_of_seq: None`, so existing callers stay on the F4 read. `recall_with_previous` clones `recall_request`, so it picks up `None`.

Compile fixes, and nothing else, in existing literals. Each new `RecallRequest` and `RecallAllRequest` sets `as_of_seq: None`. `Memory` is unchanged, so existing destructuring stays as it is.

- `cases.rs` `recall_request` and `recall_all_request` set `as_of_seq: None`.
- `sqlite/mod.rs` `recall_at` and the `RecallRequest` in `recall_maps_corrupt_valid_from_to_store_unavailable` set `as_of_seq: None`.
- `schema.rs` `newer_schema_version_is_rejected` sets `as_of_seq: None`. Do not change `CURRENT_SCHEMA_VERSION`, `MIGRATION_1`, or `MIGRATION_2`.
- `README.md` doctest sets `as_of_seq: None`. Leave the payload assertion.

`Harness` gains `fact_rows` and `overwrite_fact_payload` in checkpoint (c). They call `probe_fact_rows` and `probe_overwrite_fact_payload` and unwrap. `Sqlite` in `tests/conformance/sqlite.rs` implements both. `tests/conformance.rs` loads `canonical.rs` in checkpoint (b) and `model_check.rs` in checkpoint (d), each with a `#[path = "conformance/..."]` module line.

Public types, the trait methods, and `Palace::revert` are the final signatures from Global constraints, with doc comments. `Palace::revert` forwards to `self.backend.revert(&request)`. `Palace::probe_fact_rows` and `Palace::probe_overwrite_fact_payload` forward the same way, each `#[doc(hidden)]` with a doc comment, matching `probe_worlds_rows`. `SqliteBackend`'s `revert`, `fact_rows`, and `overwrite_fact_payload` are `todo!("revert")`, `todo!("fact_rows")`, and `todo!("overwrite_fact_payload")`. They must not open a transaction and must not write. `recall_in` and `recall_all_in` ignore `as_of_seq` in this task. Declare `mod replay;` next to `mod slot` and `mod invalidate`, with a module doc comment, and no `#[cfg]`. Re-export `RevertRequest`, `RevertResult`, and `#[doc(hidden)] FactRow`.

`replay.rs` declares `LogEntry`, `ReplayedFact`, `inactive_seqs`, `replay_pair`, and `held_at`. Task 1's committed `replay_pair` returns `Result<Vec<ReplayedFact>, PalaceError>`. Task 5 changes that return to `ReplayError`. The three functions are `todo!("replay")` in this task. `chain.rs` declares `previous_id` at the final signature with `todo!("previous_id")`. Leave `earlier_for` and its tests unchanged.

`canonical.rs` is `pub(super)` to the integration-test crate. Implement `encode_recall` with the big-endian layout in architecture.md "The reproducibility codec is a test helper". It is not in `src/` and not re-exported from the library. The field order is `world`, `observer`, `subject`, `timeline`, `at`, `as_of_seq`, `memories`, and for each memory `id`, `key`, `value` as length-prefixed raw bytes of `payload`, `valid_from`, `valid_to`, `previous`, then `earlier`. `None` and `Some(empty)` for `earlier` differ. The helper does not sort. Put the fixture tests in a plain `mod tests` with `#[test]` functions.

- `encode_recall_matches_hex_fixture`: world `w`, observer `o`, subject `s`, timeline `main`, `at` `[1]`, `as_of_seq` 1, one memory (id 1, key absent, value the single byte `0xFF`, `valid_from` `[1]`, `valid_to` absent, `previous` absent, `earlier` absent) encodes as hex `0000000177000000016f0000000173000000046d61696e00000001000000000000000100000000000000010000000100000000000000010000000001ff000000010000000000000001000000`.
- `encode_recall_empty_earlier_differs_from_absent`: the same value with `earlier: Some(empty)` replaces the final `00` with `0100000000`.

`model_check.rs` is `pub(super)`. It is a slot map and a `Vec` of log entries. It does not call `replay_pair`, `inactive_seqs`, `plan_keyed_assert`, or `plan_invalidate`, and it does not copy those function bodies. It repeats the rules as straight loops, as architecture.md describes under "The property test drives the public API": unkeyed append, keyed duplicate-start reject, close the one fact held at `at`, abut to the minimum later start, invalidate only inside the held range, and revert by marking activity with its own high-to-low walk and then rebuilding that pair with the same loops. The walk skips a revert whose own seq is already inactive and does not mark that revert's target. An invalidate whose assert is absent from the map changes nothing. A keyed rebuild closes and abuts from the facts this rebuild has already produced and does not keep a `valid_to` from before the rebuild.

Case inputs, all in world `wheel-of-time`, observer `rand`, subject `moiraine`, unless a case says otherwise. Keyed cases use key `trust` unless a case names `oath`. Positions come from `position(...)`. `recorded_at` uses the same `unix_millis` before/after window as `history_includes_all_fields_in_seq_order`.

- S1 `revert_assert_hides_fact_and_keeps_history`: unkeyed assert at `[1]`, payload `trust`. Revert seq 1 returns seq 2. Recall at `[1]` is empty. History length is 2. Entry 0 is `Op::Assert`, `target_seq` `None`, `at` `[1]`, payload `trust`. Entry 1 is `Op::Revert`, `target_seq` `Some(1)`, `at` `[1]`, empty payload, key `None`, observer `rand`, subject `moiraine`, timeline `main`, `recorded_at` inside the window taken around the revert call. History `as_of_seq` is 2. Worlds probe is 1.
- S2 `revert_of_revert_restores_assert`: after S1's setup, revert seq 2 returns seq 3. Recall at `[1]` returns fact 1 with payload `trust` and `valid_to` `None`. History length is 3. Entry 2 is `Revert`, `target_seq` `Some(2)`, and the same observer, subject, key, and `at` as entry 1.
- S3 `revert_missing_target_leaves_log_unchanged`: revert seq 1 in an empty `wheel-of-time` returns `Err(PalaceError::RevertTargetMissing)` whose `code()` is `revert_target_missing`, and the worlds probe is 0. Assert in `wheel-of-time` (seq 1). Revert that seq in world `other` returns `RevertTargetMissing`, the `other` probe is 0, and `wheel-of-time`'s head stays 1. Revert seq 0 and seq 99 each return `RevertTargetMissing`. Head stays 1 and history length stays 1.
- S4 `revert_inactive_target_leaves_log_unchanged`: assert, revert it (seq 2), revert the assert seq again. `Err(PalaceError::RevertTargetInactive)` whose `code()` is `revert_target_inactive`. Head, history length, and the empty recall stay as they were after seq 2.
- S5 `invalidate_reverted_fact_is_fact_not_found`: assert, revert, invalidate that fact id. `Err(PalaceError::FactNotFound)` whose `code()` is `fact_not_found`. History length stays 2. Recall stays empty.
- S6 `revert_assert_keeps_later_invalidate_in_history`: seq 1 assert at `[1]`, seq 2 invalidate at `[5]`, seq 3 revert of seq 1. Recall at `[1]` is empty. History length is 3. The invalidate still has `at` `[5]` and `target_seq` `Some(1)`. The revert has `target_seq` `Some(1)`.
- S7 `revert_of_revert_reapplies_invalidate`: continues S6. Revert seq 3 returns seq 4. Recall at `[1]` returns fact 1 with `valid_to` `Some([5])` and the original payload. Recall at `[5]` is empty. History length is 4.
- S17 `revert_invalidate_restores_open_range`: unkeyed assert at `[1]`, invalidate at `[5]`, revert the invalidate. Recall at `[1]` and at `[5]` return the fact with `valid_to` `None`. History contains the invalidate and the revert of its seq. The revert's `at` is `[5]`.
- S16 `revert_of_revert_of_invalidate_reapplies_invalidate`: unkeyed assert at `[1]` (seq 1), invalidate at `[5]` (seq 2), revert seq 2 (seq 3), revert seq 3 (seq 4). After seq 3, recall at `[1]` and at `[5]` return the fact with `valid_to` `None`. After seq 4, recall at `[1]` returns it with `valid_to` `Some([5])` and the original payload. Recall at `[5]` is empty. History length is 4. Entry 3 is `Revert`, `target_seq` `Some(3)`, `at` `[5]`, key `None`, empty payload, observer `rand`, subject `moiraine`.
- S18 `revert_keyed_later_start_drops_abutment`: key `trust` at `[9]`, then at `[5]` with `valid_to` `Some([9])`. Revert the `[9]` fact. Recall at `[5]` and at `[9]` returns the `[5]` fact with `valid_to` `None`. The reverted `[9]` fact is absent. An open range is held at every position at or after `[5]`.
- S19 `revert_keyed_rebuild_recomputes_abutment`: key `trust`: assert `[1]`, assert `[9]`, assert `[5]`, revert the `[5]` assert. Recall at `[1]` and at `[5]` return the `[1]` fact with `valid_to` `Some([9])`. Recall at `[9]` returns the `[9]` fact with `valid_to` `None`. Key `oath`, same pair: assert `[1]`, invalidate at `[5]`, assert `[7]`. Before the revert, recall at `[5]` is empty and recall at `[7]` returns the later fact. Revert the invalidate. Recall at `[1]`, `[5]`, and `[6]` return the `[1]` fact with `valid_to` `Some([7])`. Recall at `[7]` returns the later fact with `valid_to` `None`.
- S8 `recall_as_of_ignores_later_writes_and_reverts`: unkeyed assert A at `[1]` (seq 1), unkeyed assert B at `[1]` (seq 2), revert A (seq 3). Current recall at `[1]` returns B only, `as_of_seq` 3. Recall and `recall_all` with `Some(1)` return A only, result `as_of_seq` 1.
- S9 `recall_as_of_zero_is_empty`: after an assert, recall with `Some(0)` returns no memories and `as_of_seq` 0. The worlds probe stays 1. `recall_all` with `Some(0)` does the same. An empty world with `Some(0)` returns `as_of_seq` 0 and worlds probe 0.
- S10 `recall_as_of_past_head_is_seq_out_of_range`: after one assert, recall and `recall_all` with `Some(2)` return `Err(PalaceError::SeqOutOfRange)` whose `code()` is `seq_out_of_range`. Head and worlds probe stay 1. An empty world with `Some(1)` returns `SeqOutOfRange` and worlds probe 0.
- S11 `recall_as_of_canonical_bytes_match_after_later_writes`: keyed asserts at `[1]`, `[3]`, and `[5]`, payloads `a`, `b`, and `c`. Recall at `[5]` with `with_previous` true and `as_of_seq` omitted. Record the result and `encode_recall` of it. Also record `with_previous` false. Then an unkeyed assert, an invalidate of the `[5]` fact at `[9]`, and a revert of the `[1]` assert. Recall with the recorded seq and `with_previous` true equals the first result, including `previous`, `earlier`, and `as_of_seq`, and the bytes match. The false flag matches as well, with `earlier` absent.
- S12 `current_recall_sees_facts_payload_historical_sees_log`: assert payload `p` (seq 1), second unkeyed assert so the head is 2. `overwrite_fact_payload` sets fact 1 to `q`. Recall omitted and recall `Some(2)` return `q` for fact 1. Recall `Some(1)` returns `p`. History entry 0 still has payload `p`.
- S13 `restored_fact_invalidate_ends_range`: unkeyed assert at `[1]`, revert, revert the revert, invalidate at `[5]` returns a new seq. Recall at `[1]` returns the fact with `valid_to` `Some([5])`. Recall at `[5]` and at `[6]` is empty.
- S14 `replay_matches_facts_property`: run `proptest::test_runner::TestRunner` with `Config::with_cases(64)` inside the generic function. Do not put the `proptest!` macro in `sqlite.rs`. Each trial is a random prefix of 0 to 24 operations on world `wheel-of-time`, then the fixed suffix. Random draws use observers `rand` and `egwene`, subjects `moiraine` and `lan`, keys `None`, `Some("trust")`, and `Some("oath")`, positions of 0 to 3 components with each component in `-2..=5`, and payloads of 0 to 8 bytes that may include `0xFF`. Each random step is an `assert`, an `invalidate` of a fact id in `0..=head+1` at a random position, or a `revert` of a seq in `0..=head+1`. The suffix runs on every trial, observer `rand`, subject `moiraine`, key `suffix` (the random draw does not use `suffix`): (1) assert at `[100]`, payload `suffix`; (2) invalidate that fact at `[102]`, which succeeds; (3) invalidate at `[100]`, `invalidate_out_of_range`, head unchanged; (4) assert the same key at `[100]`, `duplicate_start`, head unchanged; (5) revert seq 0, `revert_target_missing`, head unchanged; (6) revert the suffix assert, the fact disappears, and the invalidate from step 2 has no effect while that assert is inactive; (7) revert the suffix assert again, `revert_target_inactive`, head unchanged; (8) invalidate the suffix fact id, `fact_not_found`, head unchanged; (9) revert the revert from step 6, the fact is visible again and ended at `[102]`; (10) invalidate at `[101]`, which succeeds, recall at `[101]` and `[102]` does not return the fact, and recall at `[100]` returns it with `valid_to` `[101]`. After every call, the predicted `PalaceError` variant matches the store, and on `Err` the head is unchanged. The predicted facts equal `fact_rows` for the world: same fact ids, observers, subjects, keys, timeline `main`, payloads, `valid_from`, and `valid_to`, with no extra row and no missing row. A `StoreUnavailable` from the store fails the trial.

S21, in `replay.rs`'s `#[cfg(test)] mod tests`. Use `Position::from_slice`. Assert `code()` is `store_unavailable` on the corrupt-slice errors, and assert the domain variants are absent.

- `inactive_seqs_hides_target_until_that_revert_is_reverted`: assert seq 1 and revert seq 2 of seq 1. The inactive set is `{1}`. Adding revert seq 3 of seq 2 makes the inactive set `{2}`.
- `inactive_seqs_revert_of_revert_of_invalidate_marks_only_the_outer`: seq 1 assert, seq 2 invalidate of seq 1, seq 3 revert of seq 2, seq 4 revert of seq 3. The inactive set is `{3}`.
- `inactive_seqs_second_active_revert_stays_ok`: two active reverts of seq 1, neither reverting the other. The result is `Ok` and the set contains 1. It is not `StoreUnavailable`.
- `inactive_seqs_corrupt_slice_is_store_unavailable`: a duplicate `seq`, a revert whose `target_seq` is `None`, a revert whose target is absent from the slice, and a revert whose target `seq` is greater than or equal to its own `seq`, each return `StoreUnavailable`. None of them return `RevertTargetMissing` or `RevertTargetInactive`.
- `replay_pair_skips_invalidate_while_assert_is_inactive`: assert at `[1]` payload `trust`, invalidate at `[5]`, revert the assert. The fact list is empty, and the error is not `FactNotFound`. Adding a revert of that revert returns fact 1 with `valid_to` `Some([5])` and payload `trust`.
- `replay_pair_inactive_invalidate_of_missing_assert_has_no_effect`: a slice whose only entry is an invalidate of seq 1 returns `Ok` of an empty fact list.
- `replay_pair_reapply_invalidate_ends_at_invalidate_at`: the four-entry chain from the outer-revert test. Replay returns fact 1 with `valid_to` `Some([5])`. The prefix that stops at seq 3 returns that fact with `valid_to` `None`.
- `replay_pair_prefix_without_later_revert_keeps_fact`: a slice of only the assert, with the revert left out, returns the fact.
- `replay_pair_keyed_drop_later_start_opens_remaining`: key `trust`, assert at `[9]` (seq 1), assert at `[5]` (seq 2), revert seq 1. The only fact is id 2 with `valid_to` `None`, so `held_at` is true at `[5]` and at `[9]`.
- `replay_pair_keyed_retarget_middle_start`: key `trust`, assert `[1]`, `[9]`, `[5]`, revert the `[5]` assert. Fact 1 has `valid_to` `Some([9])`. Fact 2 has `valid_to` `None`. Fact 3 is absent.
- `replay_pair_keyed_reclose_across_reverted_invalidate`: assert at `[1]`, invalidate at `[5]`, assert at `[7]`, revert the invalidate, all key `trust`. Fact 1 has `valid_to` `Some([7])`. The later fact has `valid_to` `None`.
- `replay_pair_illegal_range_or_duplicate_start_is_store_unavailable`: an active invalidate outside the held range, an invalidate with `target_seq: None`, and two keyed asserts at the same start each return `StoreUnavailable`. They do not return `InvalidateOutOfRange`, `FactNotFound`, or `DuplicateStart`.
- `held_at_is_half_open`: `valid_from` is inclusive and `valid_to` is exclusive. An open `valid_to` stays held at a later position. A position before `valid_from` is not held.

`replay_pair` results are compared in `id` order. Unkeyed asserts in these tests do not close one another.

S22, in `chain.rs`'s `#[cfg(test)] mod tests`. Each function name contains `previous_id`. Build `Fact` values with key `Some("trust")` and distinct payloads.

- `previous_id_is_nearest_earlier_start`: facts at `[1]`, `[3]`, and `[5]`. `held_from` `[5]` returns the `[3]` fact's id. The `[5]` fact is not selected.
- `previous_id_ignores_valid_to`: fact `[1]` with `valid_to` `Some([3])`, and fact `[5]`. `held_from` `[5]` returns the `[1]` id.
- `previous_id_tie_break_is_greater_id`: two facts with `valid_from` `[1]` and ids 1 and 2. `held_from` `[5]` returns 2.
- `previous_id_none_when_nothing_starts_earlier`: an empty slice, and a slice whose only fact starts at `held_from`, both return `None`.

Done when `cargo test` at the repository root compiles and every new test runs. `canonical::tests` passes (S20). Every new conformance test fails at runtime: revert calls hit `todo!("revert")`, S12 and S14 hit `todo!("fact_rows")` or `todo!("overwrite_fact_payload")` once they reach a probe, and S9 and S10 fail on `assert_eq` because `as_of_seq` is ignored. Every `replay::tests` function and every `previous_id` function fails on `todo!`. Existing F2, F3, and F4 tests pass, including `current_state_recall_uses_facts_lookup_index`, the schema tests, `palace_error_codes_match_q3`, and the README doctest. Exit status is non-zero (S15). Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 2. Implement pure log replay
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/replay.rs
**Covers:** S21

Replace the `todo!("replay")` bodies of `inactive_seqs`, `replay_pair`, and `held_at`. Leave `LogEntry`, `ReplayedFact`, the signatures, the module docs, and every Task 1 test assertion unchanged.

`inactive_seqs` indexes entries by `seq`. A duplicate `seq` is `StoreUnavailable`. A revert whose `target_seq` is missing, whose target is not in the slice, or whose target `seq` is greater than or equal to its own `seq`, is `StoreUnavailable`. Otherwise it walks reverts from highest `seq` to lowest. A revert whose own `seq` is already inactive is skipped, and its target is not inserted. Every other revert inserts its target. An entry is inactive when any active revert targets it. Two active reverts of the same target leave the target inactive. Finding the target already inactive is `Ok`, not `StoreUnavailable`. The function returns only `Ok` or `StoreUnavailable`.

`replay_pair` sorts the slice by `seq`, calls `inactive_seqs`, and skips every inactive entry. `Assert` with `key: None` appends a fact whose id is the entry `seq`, whose `valid_from` is `at`, and whose `valid_to` is `None`. `Assert` with a key builds a `SlotFact` list from the facts already produced for that key and calls `plan_keyed_assert`. `Ok` closes `plan.close` by setting that fact's `valid_to` to `at`, and inserts the new fact with `plan.valid_to`. `Err` becomes `StoreUnavailable`. `Invalidate` with `target_seq: None` is `StoreUnavailable`. No fact with that id means the entry has no effect and replay continues. A fact that is present is passed to `plan_invalidate` as a `HeldRange`. `Ok` sets `valid_to` to the entry's `at`. `Err` becomes `StoreUnavailable`. Do not call `plan_invalidate(None)`. `Revert` writes no fact. Return every fact sorted by `id`, including facts not held at a query position. `held_at` is `valid_from <= at` and (`valid_to` is absent or `at < valid_to`). This committed task returns `PalaceError`. Task 5 replaces that return with `ReplayError` and updates `replay_pair_illegal_range_or_duplicate_start_is_store_unavailable`. Do not redo that split in this task.

This task has no store. S1–S19 and S8–S14 stay red until later tasks call these functions from SQLite.

Do not touch `sqlite/`, `chain.rs`, `lib.rs`, `cases.rs`, or `tests/conformance/sqlite.rs`.

Done when `cargo test -p palace replay::tests` passes under plain `cargo test` at the repository root. The `previous_id` tests still fail. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 3. Implement historical previous_id
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/chain.rs
**Covers:** S22

Replace the `todo!("previous_id")` body of `previous_id`. Leave the signature, the module docs, `earlier_for`, and every Task 1 test assertion unchanged.

Keep facts whose `valid_from < held_from`. Return the id of the maximum `valid_from`. Break a tie with the greater id. Do not read `valid_to`. An empty kept set returns `None`. Do not reorder the input slice.

This task has no store. S8, S11, and S12 stay red until Task 6 calls the function from the historical read.

Do not touch `sqlite/`, `replay.rs`, `lib.rs`, `cases.rs`, or `tests/conformance/sqlite.rs`.

Done when `cargo test -p palace previous_id` passes under plain `cargo test` at the repository root. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 4. Plumb as_of_seq bounds and hidden probes
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S9, S10

Leave `Palace::revert` as the forwarder Task 1 added. Leave `SqliteBackend::revert` as `todo!("revert")`. Replace `todo!("fact_rows")` and `todo!("overwrite_fact_payload")`.

`fact_rows` runs, on the existing deferred read path:

```sql
SELECT fact_id, observer, subject, key, timeline, payload, valid_from, valid_to
FROM facts
WHERE world = ?1 AND timeline = 'main'
ORDER BY fact_id
```

Decode positions with `Position::from_bytes`. A corrupt position is `StoreUnavailable`. `fact_id` uses the existing `u64_from_i64`.

`overwrite_fact_payload` runs one `UPDATE facts SET payload = ?1 WHERE world = ?2 AND fact_id = ?3 AND timeline = 'main'` and requires a row count of 1. Any other row count is `StoreUnavailable`. It does not write `log`, does not change `head_seq`, and does not change `valid_from` or `valid_to`.

In `recall_in` and `recall_all_in`, keep today's validation: empty `world`, `observer`, or `subject` is `EmptyArgument` before the transaction, including when `as_of_seq` is `Some(0)`. Inside the same deferred transaction, read `head_seq` and compare it as `u64` to the request, before the `head == 0` facts short-circuit:

1. `Some(n)` with `n > head` returns `SeqOutOfRange` and writes nothing. No `worlds` row is created. The comparison is in `u64`, so a value that does not fit in `i64` and is above the head is `SeqOutOfRange`.
2. `Some(0)` returns an empty memory list and result `as_of_seq` 0. The facts query and the log query do not run. A world that already has rows keeps its `worlds` row. A world that has none does not gain one.
3. `None`, or `Some(n)` with `n == head`, keeps the existing `RECALL_QUERY` or `RECALL_ALL_QUERY` path, including the `previous` subselect and, on `recall` when `with_previous` is true, `EARLIER_QUERY` plus `earlier_for`. The result `as_of_seq` is the head. Do not edit the query strings.
4. `Some(n)` with `0 < n < head` is `todo!("historical recall")`. Do not read `facts` or `log` on this arm.

Do not edit `RECALL_QUERY` or `RECALL_ALL_QUERY`. `current_state_recall_uses_facts_lookup_index` still explains `RECALL_QUERY`, still names `facts_lookup`, still reads `facts`, and still does not read `log`.

Keep every Task 1 test and assertion unchanged. Do not touch `schema.rs`, `replay.rs`, `chain.rs`, `lib.rs`, `palace.rs`, `model.rs`, `cases.rs`, or `sqlite.rs`.

Done when `recall_as_of_zero_is_empty` and `recall_as_of_past_head_is_seq_out_of_range` pass under plain `cargo test` at the repository root. S12 still fails on `todo!("historical recall")` after the overwrite probe returns. S14 still fails on `todo!("revert")`. The revert conformance cases still fail. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 5. Rebuild one pair on revert
**Role:** dev
**Tier:** pool
**Wave:** 3
**Depends on:** 2, 4
**Files:** crates/palace/src/sqlite/mod.rs, crates/palace/src/error.rs, crates/palace/src/replay.rs, crates/palace/tests/conformance/cases.rs, crates/palace/tests/conformance/sqlite.rs, crates/palace/tests/conformance/model_check.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S13, S14, S16, S17, S18, S19, S23, S24

Replace `todo!("revert")` on `SqliteBackend::revert`. The working tree already has that body and maps `replay_pair`'s `Err` to `StoreUnavailable`. Keep the validate, insert, delete, fact insert, and worlds upsert that body already performs. Replace only the replay-error mapping, as specified below. Leave `Palace::revert` as the forwarder. Leave the Task 4 probe statements, the `as_of_seq` arms, and `todo!("historical recall")` as they are. Leave validation helpers, `map`, `busy_timeout`, journal mode, `insert_assert`, `insert_invalidate`, `INSERT_LOG`, `INSERT_INVALIDATE`, `RECALL_QUERY`, `RECALL_ALL_QUERY`, and `EARLIER_QUERY` as they are.

Reject an empty `world` with `EmptyArgument` before any transaction, using `require_non_empty`. `seq` has no empty form. Then use `with_immediate`. Inside that transaction, before any `INSERT`, `UPDATE`, or `DELETE`:

1. Convert `seq` with `i64::try_from`. Overflow is `StoreUnavailable`.
2. `SELECT op, target_seq, observer, subject, key, at FROM log WHERE world = ?1 AND seq = ?2 AND timeline = 'main'`. No row is `RevertTargetMissing`. This covers a seq that was never written, seq 0, a gap, a seq past the head, and a seq that exists only in another world.
3. `observer` or `subject` NULL or empty, `at` NULL or not a valid position, or `key` present and empty, is `StoreUnavailable`.
4. Read `head_seq`. A target `seq` greater than the head is `StoreUnavailable`. A missing worlds row while the log row exists hits this case, because `head_seq` returns 0.
5. Load that row's pair into `LogEntry` values with `seq <= head`:

```sql
SELECT seq, op, target_seq, key, at, payload
FROM log
WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3 AND seq <= ?4
ORDER BY seq
```

`inactive_seqs` on that slice decides activity. `Err` is `StoreUnavailable` and a rollback. The target `seq` present in the inactive set is `RevertTargetInactive`. Any active entry may be reverted.

On success, still inside the transaction: `new_seq = head + 1` (`checked_add`, overflow is `StoreUnavailable`). Build the new revert as a `LogEntry` (`op: Revert`, `target_seq: Some(target)`, `key` and `at` copied from the target, `payload` empty) and append it to the pair's slice. `replay_pair` on that slice, including the candidate, is the cache to store. Do not inspect the target `op` before the call. `ReplayError::Conflict` rolls back and returns `PalaceError::RevertConflict`. `ReplayError::Unavailable` rolls back and returns `StoreUnavailable`. Either error appends nothing. `replay_pair` does not return `DuplicateStart`, `InvalidateOutOfRange`, or `FactNotFound`, and `revert` does not return those variants for this failure. Then, only on `Ok`, write, in this order:

1. Insert one `log` row with a new statement. Leave `INSERT_LOG` and `INSERT_INVALIDATE` byte-for-byte:

```sql
INSERT INTO log (
    world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
) VALUES (?1, ?2, 'revert', ?3, 'main', ?4, ?5, ?6, ?7, ?8, ?9)
```

`payload` binds an empty `Vec<u8>`, not `None`. `recorded_at` is `recorded_at_millis()`. `observer`, `subject`, `key`, and `at` are the target row's values, stored with `Position::to_bytes` for `at`. `key` NULL stays NULL. The target row is not updated.

2. `DELETE FROM facts WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3`. The delete covers every key in the pair. Zero rows is success when the pair's asserts are all inactive.
3. Insert one `facts` row per `ReplayedFact` with the existing `INSERT_FACT` statement. `fact_id` is the asserting seq. `valid_to` NULL means still open.
4. Upsert `worlds` with `UPSERT_WORLD` at `new_seq`.

The delete runs before the inserts. Commit returns `RevertResult { seq: new_seq }`. `assert` and `invalidate` stay incremental. A live invalidate of a fact the rebuild deleted still takes F4's `plan_invalidate(None)` path.

In `error.rs`, add `PalaceError::RevertConflict` next to `SeqOutOfRange`, with a doc comment. `code()` returns `revert_conflict`. `Display` is "revert conflicts with later entries". Add the same pair to `expected`, and add the variant to the `palace_error_codes_match_q3` loop. Leave every other variant's code and display as they are. `#[non_exhaustive]` stays.

In `replay.rs`, add `ReplayError` with `Conflict` and `Unavailable`. Change `replay_pair` to return `Result<Vec<ReplayedFact>, ReplayError>`. `plan_keyed_assert`'s `DuplicateStart` is `Conflict`. Its two-facts-held `StoreUnavailable` is `Unavailable`. An invalidate with `target_seq: None`, and `inactive_seqs`'s `StoreUnavailable`, are `Unavailable`. `plan_invalidate`'s `Err` when the fact is present is `Conflict`. Do not call `plan_invalidate(None)`. Update `replay_pair_illegal_range_or_duplicate_start_is_store_unavailable`: an active invalidate outside the held range and two keyed asserts at the same start return `ReplayError::Conflict`; an invalidate with `target_seq: None` returns `ReplayError::Unavailable`. Those results are not `InvalidateOutOfRange`, `FactNotFound`, or `DuplicateStart`. Leave the other `replay::tests` assertions unchanged.

In `cases.rs`, add S23 and S24 next to the other revert cases, and extend S14's suffix. Leave S1–S13 and S16–S20 assertions unchanged.

- S23 `revert_of_revert_conflicting_invalidate_is_revert_conflict`: assert A at `[1]` (seq 1), invalidate at `[5]` (seq 2), revert the invalidate (seq 3), invalidate at `[7]` (seq 4). Revert seq 3 returns `Err(PalaceError::RevertConflict)` whose `code()` is `revert_conflict` and whose display is "revert conflicts with later entries". Head stays 4. History length stays 4. Recall at `[6]` returns A with `valid_to` `[7]`.
- S24 `revert_of_revert_duplicate_keyed_start_is_revert_conflict`: keyed assert A at `[5]` (seq 1), revert A (seq 2), keyed assert B at `[5]` (seq 3) succeeds because A is inactive. Revert seq 2 returns `Err(PalaceError::RevertConflict)` whose `code()` is `revert_conflict` and whose display is "revert conflicts with later entries". Head stays 3. History length stays 3. Recall at `[5]` returns B.

Extend the S14 suffix, after step 10, on observer `rand` and subject `moiraine`. Keys `conflict` and `conflict-start` are not in the random draw. Do not undo the step-2 invalidate at `[102]`; that revert succeeds.

11. Assert key `conflict` at `[1]`.
12. Invalidate that fact at `[5]`. This succeeds. `valid_to` is `[5]`.
13. Revert that invalidate. The fact is open.
14. Invalidate that fact at `[7]`. This succeeds. Recall at `[6]` returns the fact with `valid_to` `[7]`.
15. Revert the revert from step 13. `revert_conflict`. Head unchanged. Recall at `[6]` still returns the fact with `valid_to` `[7]`.
16. Assert key `conflict-start` at `[5]`.
17. Revert that assert. The fact disappears.
18. Assert key `conflict-start` at `[5]` again. This succeeds.
19. Revert the revert from step 17. `revert_conflict`. Head unchanged. Recall at `[5]` returns the fact from step 18.

Rejected calls include `revert_conflict`. On `Err` the head is unchanged. A `StoreUnavailable` from the store still fails the trial.

In `model_check.rs`, predict `revert_conflict` with the checker's own trial rebuild. Do not call `replay_pair`, `inactive_seqs`, `plan_keyed_assert`, or `plan_invalidate`. `Model::revert` already rebuilds the pair before it commits `log`, `slots`, and `head`. Today `rebuild_pair` collapses `DuplicateStart` and an invalidate outside the held range into `StoreUnavailable`. On the revert trial, those two results are `PalaceError::RevertConflict`, and the method leaves `log`, `slots`, and `head` unchanged. The two-facts-held branch stays `StoreUnavailable`.

In `tests/conformance/sqlite.rs`, add these lines inside `conformance_suite!`, after `revert_keyed_rebuild_recomputes_abutment`:

```rust
#[test]
fn revert_of_revert_conflicting_invalidate_is_revert_conflict() {
    cases::revert_of_revert_conflicting_invalidate_is_revert_conflict::<$harness>();
}
#[test]
fn revert_of_revert_duplicate_keyed_start_is_revert_conflict() {
    cases::revert_of_revert_duplicate_keyed_start_is_revert_conflict::<$harness>();
}
```

Do not touch `schema.rs`, `chain.rs`, `lib.rs`, `palace.rs`, `model.rs`, `canonical.rs`, or `conformance.rs`.

Done when `revert_assert_hides_fact_and_keeps_history`, `revert_of_revert_restores_assert`, `revert_missing_target_leaves_log_unchanged`, `revert_inactive_target_leaves_log_unchanged`, `invalidate_reverted_fact_is_fact_not_found`, `revert_assert_keeps_later_invalidate_in_history`, `revert_of_revert_reapplies_invalidate`, `restored_fact_invalidate_ends_range`, `revert_of_revert_of_invalidate_reapplies_invalidate`, `revert_invalidate_restores_open_range`, `revert_keyed_later_start_drops_abutment`, `revert_keyed_rebuild_recomputes_abutment`, `revert_of_revert_conflicting_invalidate_is_revert_conflict`, `revert_of_revert_duplicate_keyed_start_is_revert_conflict`, `replay_matches_facts_property`, `replay::tests`, and `palace_error_codes_match_q3` pass under plain `cargo test` at the repository root. S14's suffix includes steps 11–19, and steps 15 and 19 return `revert_conflict`. S9 and S10 still pass. S8, S11, and S12 still fail on `todo!("historical recall")`. `current_state_recall_uses_facts_lookup_index` still passes. The suite as a whole is still non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 6. Replay recall below the log head
**Role:** dev
**Tier:** pool
**Wave:** 4
**Depends on:** 3, 5
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S8, S11, S12, S15, S20

Replace `todo!("historical recall")` in `recall_in` and `recall_all_in`. Leave the Task 4 arms for `n > head`, `Some(0)`, and `None` or `n == head` as they are. `Some(n)` with `n == head` stays on `facts`, so a facts-only payload edit remains visible to a current-state read and to a read that passes the current head. Leave the revert write path, the probes, `INSERT_LOG`, `INSERT_INVALIDATE`, `RECALL_QUERY`, `RECALL_ALL_QUERY`, and `EARLIER_QUERY` as they are.

For `Some(n)` with `0 < n < head`, still inside the same deferred transaction, load log entries with `seq <= n` and call `replay_pair`. `recall` reuses Task 5's pair select, with `?4` bound to `n` rather than the head. `recall_all` loads every subject for that observer in one statement and groups in Rust:

```sql
SELECT subject, seq, op, target_seq, key, at, payload
FROM log
WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND seq <= ?3
ORDER BY subject, seq
```

A NULL `subject`, a NULL `at`, a NULL `payload`, or an unknown `op` is `StoreUnavailable`. There is no partial result. `parse_op` is the op decoder. Each subject group is one `replay_pair` call. Map both `ReplayError::Conflict` and `ReplayError::Unavailable` to `StoreUnavailable`. This read does not return `RevertConflict`. Memories are the replayed facts for which `held_at` is true. `recall` orders them by `valid_from` then `id`. `recall_all` orders them by `subject`, then `valid_from`, then `id`. Subject order is Rust `str` byte order. The result `as_of_seq` is the requested `n`, not the later head. `timeline` on every memory is `main`. This arm does not read `facts` for the memory list.

`previous` and `earlier` for a historical `recall` come from the replayed facts. Unkeyed memories get `previous: None` and, when `with_previous` is true, `earlier: Some(empty)`. Keyed memories set `previous` from `previous_id` on that key's replayed facts, and when `with_previous` is true set `earlier` from `earlier_for` on those facts. `with_previous` false leaves `earlier: None` and still fills `previous`. `recall_all` never sets `with_previous`. Every historical `recall_all` memory has `earlier: None` and still has `previous` from `previous_id`.

Keep every Task 1 test and assertion unchanged. Do not touch `schema.rs`, `replay.rs`, `chain.rs`, `canonical.rs`, `lib.rs`, `palace.rs`, `model.rs`, `cases.rs`, or `sqlite.rs`.

Done when plain `cargo test` at the repository root exits 0 with no `--features` flag and without `PALACE_TEST_POSTGRES_URL` set. That is S1–S24, including the F2, F3, and F4 suites (S15), the property test (S14), the reproducibility test (S11), `canonical::tests` (S20), `replay::tests` (S21), the `previous_id` tests (S22), S23, S24, and `current_state_recall_uses_facts_lookup_index`. A historical read that hits either `ReplayError` variant returns `StoreUnavailable`, not `revert_conflict`.
