# Invalidate and earlier memories
**Status:** Approved
**Feature:** F4 Invalidate and earlier memories (#8)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8
**User-visible:** no — library API only, no UI; the PRD says F4 changes no user interface

F4 ends a fact at a position and, when recall asks, returns the earlier facts in that keyed slot. The PRD section is "F4. Invalidate and earlier memories". Q1 fixes when an invalidate appends. Q2, as amended, fixes replay: an invalidate whose target assert is inactive has no effect, and F5 relies on that. Q3 names `fact_not_found` and `invalidate_out_of_range`. Q8 fixes `earlier` as nearest-first fact values with no nested chain. The design's [Operations](../../../../../docs/design.md#operations), [Previous memories](../../../../../docs/design.md#previous-memories), [Keys and replacement](../../../../../docs/design.md#keys-and-replacement), and [What the state is](../../../../../docs/design.md#what-the-state-is) own the rules. This document is how F4 builds them on the F3 store.

Depends on F3 (`Palace`, the SQLite backend, schema version 2, `plan_keyed_assert`, and `tests/conformance/`). F5 adds `revert`, `as_of_seq` replay, and the property test, and it must call the planners this feature defines. F6 runs these case bodies on Postgres. No UX document and no sign-off sheet follow from the user-visible line.

Verified against commit `fdb8e53`: `PalaceError::FactNotFound` and `PalaceError::InvalidateOutOfRange` exist (`crates/palace/src/error.rs`, variants at lines 16 and 18, `code()` at lines 41–42, display at lines 60–61: "fact was not found" and "invalidate position is outside the held range"). No Rust file outside `error.rs` names them. `palace_error_codes_match_q3` (lines 102–124) constructs both variants, and no operation returns them. `Op::Invalidate` is `model.rs` line 145. `HistoryEntry::target_seq` and `HistoryEntry::at` are `model.rs` lines 158 and 168, and `payload` is `Vec<u8>` (line 170). `parse_op` maps `"invalidate"` (`sqlite/mod.rs`, lines 427–433). History reads that payload with `row.get(8)?` into `StoredEntry.payload: Vec<u8>` (lines 423 and 470). `INSERT_LOG` hardcodes `op = 'assert'` and `target_seq` NULL (`sqlite/mod.rs`, lines 56–58). `RecallRequest` is `world`, `observer`, `subject`, `at` (`model.rs`, lines 33–42). `RecallAllRequest` has no flag (`model.rs`, lines 65–72). `Memory::previous` is `Option<u64>` (`model.rs`, line 135) and there is no `earlier` field. `memory_from_fact` builds `Memory` with every field and no `..` (`sqlite/mod.rs`, lines 316–327). The previous subquery on `RECALL_QUERY` and `RECALL_ALL_QUERY` ignores `valid_to` (`sqlite/mod.rs`, lines 21–50). `SqliteBackend::assert` calls `with_immediate` (`sqlite/mod.rs`, line 110). That helper is lines 168–177. `insert_assert` is lines 216–269 and reuses `CLOSE_FACT` (line 64) and `UPSERT_WORLD` (lines 69–70). `CURRENT_SCHEMA_VERSION` is 2 (`schema.rs`, line 4). The version-1 `log` table already has `target_seq` (line 13) and `at` (line 18), and `facts.valid_to` is nullable (line 34). `plan_keyed_assert` treats a fact as held when `valid_from < at` and (`valid_to` is `None` or `valid_to > at`) (`slot.rs`, lines 37–40). Open sets `PRAGMA busy_timeout = 5000` (`sqlite/mod.rs`, line 84). No Rust statement sets `journal_mode`.

## Decisions

### Invalidate is a pure Rust plan applied inside the existing immediate transaction

`crates/palace/src/invalidate.rs` (new, crate-private, no SQLite dependency) holds the rule. `lib.rs` declares `mod invalidate` with no `#[cfg]`.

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

`None` returns `Err(PalaceError::FactNotFound)`. That is the missing id, the other world's fact, the seq that is not an assert, and the currently reverted assert. A `Some` range returns `Ok(())` only when `valid_from < at` and the fact is held at `at`: `valid_to` is `None`, or `at < valid_to`. Every other `at` returns `Err(PalaceError::InvalidateOutOfRange)`, including `at == valid_from`, `at < valid_from`, `at == valid_to`, and `at > valid_to`. Comparisons use `Position`'s `Ord`, which is the encoded byte order, so the plan agrees with the blob comparisons recall already uses. The predicate matches the held test in `plan_keyed_assert`. This feature does not refactor that function onto a shared helper.

The public operation is `invalidate(world, fact_id, at) -> Result<seq, PalaceError>`. On the handle it is a request struct, the same shape as `assert`:

```rust
pub struct InvalidateRequest {
    pub world: String,
    pub fact_id: u64,
    pub at: Position,
}

pub struct InvalidateResult {
    pub seq: u64,
}
```

`Palace::invalidate` forwards to `Backend::invalidate`. `SqliteBackend::invalidate` rejects an empty `world` with `EmptyArgument` before any transaction. Otherwise it uses `with_immediate`, the same `BEGIN IMMEDIATE` path as `assert`. Inside that transaction, before any `INSERT` or `UPDATE`:

1. Convert `fact_id` with `i64::try_from`. Overflow is `StoreUnavailable`.
2. `SELECT valid_from, valid_to, observer, subject, key FROM facts WHERE world = ?1 AND fact_id = ?2 AND timeline = 'main'`. No row is `target = None`. A corrupt position blob is `StoreUnavailable`.
3. Call `plan_invalidate`. Either error returns before the log insert. `end_tx` rolls the transaction back. `worlds.head_seq` is unchanged and no `worlds` row is created.

On `Ok`, still inside the transaction: read `head_seq`, allocate `new_seq = head + 1`, insert one `log` row, `UPDATE` the fact, upsert `worlds`. The update is the existing `CLOSE_FACT` statement (`valid_to = at.to_bytes()`), and it must change one row. Zero rows is `StoreUnavailable` and a rollback. Commit returns `InvalidateResult { seq: new_seq }`. The fact id does not change and no `facts` row is inserted. A crash before commit leaves none of the three writes. A crash after commit leaves all of them.

An active assert is exactly a `facts` row for `(world, fact_id)` on timeline `main`. F4 does not read `log` to decide. A seq that belongs to an invalidate or a revert has no `facts` row, so it is `fact_not_found`. A fact id that exists only in another world misses the `world` predicate. A currently reverted assert has no `facts` row once F5's replay has rebuilt the cache, so the same `None` branch is Q1's reverted case. F5 must keep that cache invariant. This feature does not implement `revert`.

Rejected: computing the range check in SQL (`UPDATE ... WHERE valid_from < ? AND (valid_to IS NULL OR valid_to > ?)` and treating a zero row-count as the error). The approved approach is the range decision in Rust. A SQL-only check would leave F5's replay and F6's Postgres backend to re-derive Q1 from statements, and a zero row-count cannot tell `fact_not_found` from `invalidate_out_of_range`.
Rejected: an `InvalidatePlan` struct that only copies `at`. `plan_keyed_assert` returns a plan because a keyed assert chooses a close id and a new `valid_to`. A successful invalidate has one write, and the position is the caller's `at`.
Rejected: three loose arguments on `Palace::invalidate`. `assert`, `recall`, `recall_all`, and `history` take request structs. A second calling convention is the one F8 would have to special-case. The request's fields are exactly `world`, `fact_id`, and `at`, and the `Ok` value is the new seq.
Rejected: folding invalidate into `plan_keyed_assert`. That function plans a new keyed fact. Invalidate applies to keyed and unkeyed facts and appends an `invalidate` op. The held predicate stays duplicated on purpose so F3's planner source stays put.

### The invalidate log row copies the fact's identity and stores an empty payload

The new statement is separate from `INSERT_LOG`, which stays the assert insert:

```sql
INSERT INTO log (
    world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
) VALUES (?1, ?2, 'invalidate', ?3, 'main', ?4, ?5, ?6, ?7, ?8, ?9)
```

`target_seq` is the fact id, which is the asserting seq. `at` is the invalidate position, not the fact's `valid_from`. `observer`, `subject`, and `key` are copied from the `facts` row so `history` for that pair returns the entry. `timeline` is `main`. `payload` is an empty blob, not NULL. `recorded_at` is `recorded_at_millis()`, the same clock assert uses. The assert's log row is not updated. A second invalidate appends another row and updates `facts.valid_to` again. The first invalidate's `at` stays the position that call wrote.

`history_in` and `HISTORY_QUERY` stay as they are. `parse_op` already accepts `invalidate`. A successful call is visible as a `HistoryEntry` with `op: Invalidate`, `target_seq: Some(fact_id)`, `at` equal to the request, `payload` empty, and the fact's `key`.

Rejected: binding `payload` as NULL. `HistoryEntry.payload` is `Vec<u8>`. The existing decoder does `payload: row.get(8)?` into `StoredEntry.payload: Vec<u8>` (`sqlite/mod.rs`, lines 423 and 470). A NULL blob fails that `get`, and `map` turns the failure into `StoreUnavailable`, so history of a successful invalidate would fail. The column stays nullable in the schema. This writer stores an empty blob.
Rejected: copying the fact's payload onto the invalidate row. The assert entry remains the payload record. The invalidate operation carries no bytes.
Rejected: rewriting `INSERT_LOG` into one statement that takes `op` and `target_seq`. The assert insert stays byte-for-byte so F2's history assertions, which expect `Assert` and `target_seq: None`, keep a stable statement.

### Schema version stays 2

No migration runs. `CURRENT_SCHEMA_VERSION` stays 2. `MIGRATION_1` and `MIGRATION_2` stay as F3 left them. `facts` gains no column: `valid_to` is the cache field invalidate updates, and `previous` and `earlier` are read-time values. `log` already has `target_seq` and `at`, which are the columns an invalidate needs. A fresh file and a version-2 file both open without new statements. A file above 2 still returns `SchemaTooNew` and writes nothing.

Rejected: a version-3 migration that adds `facts.previous`, `facts.earlier`, or `log.payload NOT NULL`. The design says `previous` is worked out at read time and is not stored. `earlier` is that same chain, materialized only on the result. A payload constraint would rewrite a published-shape table for a writer rule. F6 would then have a new column to translate. F3's architecture expected F4 to add operations over these tables without a further bump. This feature holds that line.
Rejected: storing the chain as JSON on `facts`. Replay would have a second cache to rebuild, and a middle insert would rewrite it. Q8 keeps the chain computed at read time.

### `earlier` is assembled in Rust from one batched slot query

`Memory` keeps `previous: Option<u64>` and gains `earlier: Option<Vec<Fact>>`. `RecallRequest` gains `with_previous: bool`. `Fact` is the fact value with no chain:

```rust
pub struct Fact {
    pub id: u64,
    pub key: Option<String>,
    pub payload: Vec<u8>,
    pub valid_from: Position,
    pub valid_to: Option<Position>,
}
```

`Fact` has no `previous` and no `earlier`. Subject and timeline stay on the parent memory: every fact in the chain shares that memory's slot. `key` is copied so each value still names its slot. `None` and `Some(empty)` are different. `None` means the caller left `with_previous` false, which is the criterion that earlier is omitted. `Some(vec![])` means the caller asked and the memory has no strictly earlier fact. F5's canonical encoding includes `earlier` only when the `Option` is `Some`, including when the vec is empty.

`crates/palace/src/chain.rs` (new, crate-private, no SQLite dependency) orders one slot:

```rust
pub(crate) fn earlier_for(facts: &[Fact], held_from: &Position, at: &Position) -> Vec<Fact>;
```

It keeps facts whose `valid_from < held_from` and whose `valid_from <= at`, sorts `valid_from` descending then `id` descending, and clones those facts into a new vec. `valid_from > at` is dropped even when the caller passes a `held_from` after `at`. The batch statement is stricter on the boundary: `valid_from < at` also drops a fact that starts at the query position. Every memory `recall` returns has `valid_from <= at`, so a fact that starts at `at` already fails `valid_from < held_from` and is not earlier. There is no `valid_to` predicate, so a fact that ended before a gap stays in the chain. The keyed unique index makes `valid_from` unique inside a slot. The `id` tie-break makes a corrupt tie deterministic. The function does not nest, and it does not read `previous`.

`SqliteBackend::recall` keeps today's validation, deferred transaction, `RECALL_QUERY`, and previous subquery. `memory_from_fact` sets `earlier: None`. When `with_previous` is false, that value is the result and the earlier statement does not run. When it is true and `head_seq` is 0, the result is empty and the earlier statement does not run. Otherwise, after the memories are decoded and still inside the same deferred transaction, one statement loads the candidate rows:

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

`?4` is the query `at`. The statement has a fixed parameter list. It returns every keyed fact for that pair that starts strictly before `at`, for every key, in whatever row order SQLite chooses. Rust groups by `key`. For a memory whose `key` is `None`, `earlier` becomes `Some(vec![])` and the group is ignored. For a memory whose `key` is `Some`, `earlier` becomes `Some(earlier_for(group, &memory.valid_from, &request.at))`. A corrupt position in those rows is `StoreUnavailable` and the read returns no partial result. The read still writes nothing.

The previous subquery is unchanged. For a keyed memory, `previous` is still the id of the nearest earlier `valid_from` in the slot, gaps ignored. When `earlier` is `Some` and non-empty, `earlier[0].id` equals `previous`. When `earlier` is `Some` and empty, `previous` is `None`. Facts that start after `at` are absent from `memories` because `RECALL_QUERY` requires `valid_from <= at`. They are absent from `earlier` because the batch query requires `valid_from < at` and `earlier_for` drops `valid_from > at`.

`RECALL_QUERY` stays a separate statement from this batch. `current_state_recall_uses_facts_lookup_index` explains `RECALL_QUERY` only. The batch can use `facts_lookup` or `facts_slot_start`. F4 does not add an index and does not assert an explain plan for the batch.

Rejected: a correlated subquery that builds the chain in SQL (`json_group_array` ordered by `valid_from`). F6 would re-derive the order in another dialect, and the approved approach is Rust grouping. `earlier_for` is the function both backends call.
Rejected: one follow-up `SELECT` per memory or per slot. The approved approach is one batched statement per `recall`.
Rejected: a dynamic `key IN (...)` list. A fixed statement is the same on SQLite and Postgres. Rows for keys that are not in the result are dropped while grouping. Pair histories are small. The design already treats that size as the reason a pair replay is cheap.
Rejected: using an empty vec for both "flag off" and "no earlier fact". Q8 and the omit criterion distinguish those results, and F5 encodes `earlier` only when it is present.

### `recall_all` does not take `with_previous`

`RecallAllRequest` stays `world`, `observer`, `at`. `recall_all` never runs the batch statement. Every memory it returns has `earlier: None` and still has `previous` from the existing subquery. A host that wants the chain calls `recall` for that subject with `with_previous: true`.

The design's operation table writes `with_previous?` on `recall` and writes `as_of_seq?` on both `recall` and `recall_all`. It describes `recall_all` as the same held-fact read across every subject. The flag is not in that signature. No F4 acceptance criterion passes `with_previous` to `recall_all`. F8's Elixir criterion lists `recall` with `with_previous` and lists `recall_all` as a separate call. F10 times current-state `recall`. That benchmark leaves the flag false, so it keeps measuring the indexed `facts` lookup. F2's architecture said later features would widen both request types. F2 defined no behaviour for the flag. This feature adds it only on `RecallRequest`. `Memory.earlier` is still present on a `recall_all` result, and it is `None`.

Rejected: adding `with_previous` to `RecallAllRequest` because "the same, across every subject" might include every optional flag. The operation table is the design's signature, and it lists the flag only on `recall`. A bulk chain would also change the cost of every `recall_all`. The field can be added later without a schema change if a host needs it. The `Memory` type already carries `earlier`, so the result shape would not change.

### F5 replay and F6 Postgres call these Rust functions

`plan_invalidate` and `earlier_for` sit outside `feature = "sqlite"`. F5's replay walks active log entries in `seq` order and skips an entry that has an active revert. For a committed `invalidate`, F5 looks at its own replay state, not at a second copy of the range rule:

- The target assert is inactive (never an assert, or currently reverted): the entry has no effect on `facts`. Replay does not return `fact_not_found` and does not stop. The log row stays.
- The target assert is active: call `plan_invalidate` with that fact's replayed range. `Ok` sets `valid_to` to the entry's `at`. A second invalidate in `seq` order shortens that range again when the new `at` is inside it.

Q1's rejected calls append nothing, so a committed invalidate was inside the held range at the time it committed. After a later keyed assert or a later invalidate, replay still applies the entries in order, and `plan_invalidate` sees the range those earlier entries produced. `InvalidateOutOfRange` on a committed entry means the log disagrees with Q1. That is a replay failure for F5's checker, not a silent skip. The inactive-assert case is the only no-effect path, and it is decided before the range check, from replay activity, because `plan_invalidate(None)` is the live call's `fact_not_found`.

F5's live `invalidate` of a reverted fact is this feature's lookup: no `facts` row, `plan_invalidate(None)`, `fact_not_found`, rollback, nothing appended. Restoring the assert by reverting that revert puts the `facts` row back, with `valid_to` taken from the invalidate that replay applies again. A new invalidate can then succeed inside the restored range. F4 does not implement those revert calls. It stores the `target_seq` and the `at` those calls need, and it leaves the range decision in `plan_invalidate`.

F6 implements `Backend::invalidate` and the recall batch for Postgres. It calls `plan_invalidate` and `earlier_for`. It does not re-encode Q1 or Q8 in SQL. The Postgres write takes `seq` under `SELECT ... FOR UPDATE` on the world's `worlds` row, in the same transaction as the log insert, the `valid_to` update, and the head update. That is the design's Postgres lock. The case bodies stay free of SQLite types. F6 adds no column: `log.target_seq`, `log.at`, and `facts.valid_to` are already in the logical schema F2 and F3 translated.

Rejected: replaying by calling the live `invalidate` path. A stored invalidate whose assert is later reverted would return `fact_not_found` and look like a failed replay. The live path rejects and appends nothing. Replay of a row that is already in the log skips the facts update while the assert is inactive, then applies it again when that assert is active.
Rejected: deleting or rewriting the invalidate row when its assert is reverted. The design's log is append-only. Revert records a new entry. History still contains the invalidate.
Rejected: a Postgres `UPDATE ... WHERE` that is the source of Q1, or a Postgres `jsonb_agg` that is the source of Q8. The Rust functions are the portability contract. F6's SQL returns the same candidate rows and then calls `earlier_for`.

## Reuse

- F3's `Palace`, `Backend`, `SqliteBackend`, `with_immediate`, `with_deferred`, `end_tx`, `map`, `require_non_empty`, `head_seq`, `recorded_at_millis`, `CLOSE_FACT`, and `UPSERT_WORLD`. Invalidate is a new trait method on that same write path.
- F3's `plan_keyed_assert` and `facts_slot_start`. A keyed assert after an invalidate still loads the slot and plans from the `valid_to` invalidate wrote. This feature does not edit `slot.rs`.
- F3's previous subquery on `RECALL_QUERY` and `RECALL_ALL_QUERY`, and `memory_from_fact`. `previous` stays that column. `recall_all` stays that query plus `earlier: None`.
- F2's `HISTORY_QUERY`, `parse_op`, and `HistoryEntry::{target_seq, at, payload, recorded_at}`. Invalidate becomes visible through that reader with no query change.
- F2's `Op::Invalidate`, `PalaceError::FactNotFound`, and `PalaceError::InvalidateOutOfRange`, including `code()` and `Display`. `palace_error_codes_match_q3` already constructs the variants. F4 is the first operation that returns them. `error.rs` is unchanged, so that test stays as it is.
- F2's migration runner and F3's schema version 2. F4 appends no migration.
- F2's conformance harness (`Harness`, `conformance_suite!`, on-disk `tempfile` store). F4 adds functions and macro lines. `open` stays the only harness method.
- F1's `Position` encoding and `Ord`. No change to `position.rs`.
- none for a new error variant, a schema bump, a stored chain, a `recall_all` flag, or a revert path — those are rejected above or belong to F5.

## Interfaces

`Backend` gains one method:

```rust
fn invalidate(&self, request: &InvalidateRequest) -> Result<InvalidateResult, PalaceError>;
```

Public surface:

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

`RecallRequest` gains `with_previous: bool`. `RecallAllRequest` is unchanged. `Memory` gains `earlier: Option<Vec<Fact>>`. `lib.rs` re-exports `Fact`, `InvalidateRequest`, and `InvalidateResult` next to the existing model types. `#![deny(missing_docs)]` stays satisfied by documenting every new public field and `Palace::invalidate`.

Crate-private additions:

- `crates/palace/src/invalidate.rs`: `HeldRange`, `plan_invalidate`.
- `crates/palace/src/chain.rs`: `earlier_for`.
- `crates/palace/src/lib.rs`: `mod invalidate` and `mod chain`.
- `crates/palace/src/sqlite/mod.rs`: the invalidate insert, the batch `SELECT`, and the grouping step in `recall_in`.

Boundaries. F4 does not implement `revert`, `export`, `import`, or an `as_of_seq` request field. Recall's returned `as_of_seq` is still the log head. It does not open Postgres, edit `.github/workflows/ci.yml`, or change `Cargo.toml`. It does not add a column, an index, a journal-mode pragma, or a connection pool. `slot.rs`, `error.rs`, `position.rs`, and `schema.rs` migration constants stay as they are. At `fdb8e53` the `RecallRequest` literals that must gain `with_previous: false` are `cases.rs` line 851 (`recall_request`), `sqlite/mod.rs` line 497 (`recall_at`, used by `recall_respects_half_open_valid_to`), `sqlite/mod.rs` line 570 (`recall_maps_corrupt_valid_from_to_store_unavailable`), `schema.rs` line 261 (`newer_schema_version_is_rejected`), and `README.md` line 35. Those tests keep their current assertions. `memory_from_fact` (`sqlite/mod.rs`, lines 316–327) is the production `Memory` literal and sets `earlier: None` before the `with_previous` pass overwrites it.

`assert_unkeyed_memory` (`cases.rs`, lines 748–758) destructures every `Memory` field and has no `..`. The only caller is `recall_returns_exact_payload_and_unkeyed_fields` (line 197), which goes through `recall_request`. The pattern gains `earlier` and asserts `None`.

Files touched: `crates/palace/src/lib.rs`, `crates/palace/src/model.rs`, `crates/palace/src/palace.rs`, `crates/palace/src/invalidate.rs` (new), `crates/palace/src/chain.rs` (new), `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/sqlite/schema.rs` (one literal), `crates/palace/tests/conformance/cases.rs`, `crates/palace/tests/conformance/sqlite.rs`, `README.md` (the doctest literal).

## Data flow

An `invalidate` validates `world`, then takes the connection mutex and opens `BEGIN IMMEDIATE`. It loads the active fact, decodes positions, and calls `plan_invalidate`.

Worked example, the open-fact criterion. Assert an unkeyed fact at `[1]` (fact 1, payload `trust`, `valid_to` NULL, seq 1). Invalidate fact 1 at `[5]`. The plan is `Ok`. The transaction appends log seq 2 (`op = invalidate`, `target_seq = 1`, `at = [5]`, empty payload, key NULL, observer and subject copied) and sets `facts.valid_to` to `[5]`. Recall at `[1]` and at `[4]` returns fact 1 with that `valid_to` and the original payload. Recall at `[5]` and at `[6]` returns no memory. History for the pair is the assert, then the invalidate. `as_of_seq` is 2. The assert row still has `target_seq` NULL, `at` `[1]`, and payload `trust`.

Worked example, a second invalidate. The fact now ends at `[9]` because an earlier invalidate wrote that `valid_to` and appended its own log row. Invalidate at `[5]`, with `[1] < [5] < [9]`. The plan is `Ok` because the fact is held at `[5]`. `valid_to` becomes `[5]`. History contains the assert and both invalidate entries. The first invalidate's `at` is still `[9]`. Recall at `[4]` returns the fact. Recall at `[5]` and at `[8]` does not.

Worked example, the gap. Keyed assert `trust` at `[1]` (fact 1, `valid_to` NULL). Invalidate fact 1 at `[3]` (seq 2, `valid_to` `[3]`, log key `trust`). Keyed assert `trust` at `[5]`: `plan_keyed_assert` sees fact 1 ending at `[3]`, so nothing is held at `[5]`, and fact 3 starts at `[5]` with `valid_to` NULL. Recall at `[4]` is empty. Recall at `[5]` with `with_previous` returns fact 3. `previous` is 1. `earlier` is `Some` of fact 1, payload and validity included, `valid_to` `Some([3])`. The hole `[3, 5)` does not remove fact 1 from the chain.

Worked example, three starts. Keyed asserts at `[1]`, `[3]`, and `[5]` in one slot. Replacement closes fact 1 at `[3]` and fact 2 at `[5]`. Fact 3 is open. Recall at `[5]` with `with_previous` returns fact 3, `previous` 2, and `earlier` `[fact 2, fact 1]`. Fact 2 carries payload and `valid_to` `Some([5])`. Fact 1 carries payload and `valid_to` `Some([3])`. Neither `Fact` contains a further list. Recall at `[3]` with `with_previous` returns fact 2 only. Fact 3 starts at `[5]`, which is after `[3]`, so it is absent from `memories` and from `earlier`. `earlier` is fact 1 only.

Worked example, the flag off. The same three-start slot, recall at `[5]` with `with_previous` false. Fact 3's `previous` is 2 and its `earlier` is `None`. The batch statement does not run. `recall_all` at `[5]` returns that memory with the same `previous` and `earlier: None`.

Unkeyed recall with `with_previous` true sets `previous` to `None` and `earlier` to `Some(vec![])` on every returned memory. Unkeyed facts do not form a slot chain.

Invariants:

- `plan_invalidate` returns `Ok` only when `valid_from < at` and the fact is held at `at` (`valid_to` is `None` or `at < valid_to`). The log head moves only on that `Ok`.
- A successful invalidate appends exactly one `log` row, updates exactly one `facts.valid_to`, and upserts `worlds.head_seq` to that new seq. It inserts no `facts` row. The fact id stays the asserting seq. `InvalidateResult.seq` is greater than that fact id, because the fact id is an earlier log sequence.
- The assert's log row is unchanged. A later invalidate does not rewrite an earlier invalidate's `at`, `seq`, or `target_seq`.
- An active assert in a world is one `facts` row on timeline `main`. No such row is `fact_not_found` for a live invalidate. Rejected calls leave `head_seq`, history length, and `valid_to` as they were.
- `previous` stays the read-time nearest earlier `valid_from` in the slot, gaps ignored, for keyed memories, and `None` for unkeyed memories. It is present whether or not `with_previous` is set.
- `earlier` is `None` when `with_previous` is false, and on every `recall_all` memory. It is `Some(empty)` for an unkeyed memory when the flag is on, and `Some` of the strictly earlier slot facts otherwise, nearest first. No fact in that vec starts after `at`. No fact in that vec has a nested `earlier`.
- When `earlier` is `Some` and non-empty, its first id equals `previous`. When it is `Some` and empty, `previous` is `None`.
- Reads write nothing. Invalidate's only writes are the immediate transaction above. `timeline` on the new log row is `main`.
- Two immediate transactions on one file do not interleave. A second invalidate or assert sees the first commit's `facts.valid_to` and `head_seq`.

## Failure handling

`EmptyArgument`: an empty `world` returns before a transaction. The log head is unchanged. `fact_id` and `at` have no empty form. `Position` is already decoded by the caller.

`FactNotFound`: `plan_invalidate` received `None` because no `facts` row matches `(world, fact_id, timeline 'main')`. No `INSERT` and no `UPDATE` have run. `end_tx` rolls back. A world that had no successful write still has no `worlds` row. The code string is `fact_not_found`. The display string stays "fact was not found".

`InvalidateOutOfRange`: the row exists and the range check failed. The same rollback. `valid_to`, history, and `head_seq` stay as they were. The code string is `invalidate_out_of_range`. The display string stays "invalidate position is outside the held range". `at == valid_from` is this error even when the fact is open. `at == valid_to` is this error. The two cases share one variant, as Q3 defines a single code.

`StoreUnavailable`: unchanged mapping for SQLite failures, plus four local cases. `fact_id` does not fit in `i64`. A stored position on the target row or on an earlier-fact row is corrupt. `head + 1` overflows. The `valid_to` update changed a row count other than 1. Each rolls back, so a rejected invalidate does not move `head_seq`. A `SQLITE_BUSY` that outlives `busy_timeout` is still `StoreUnavailable`. The batch read fails the whole `recall` the same way. There is no partial `RecallResult`.

A committed invalidate is one transaction: log row, `valid_to` update, worlds head. A crash before commit leaves the previous `valid_to` and the previous head. A crash after commit leaves the new head, the new `valid_to`, and the log row together.

`recall` and `recall_all` still write nothing. An unknown world returns an empty result with `as_of_seq` 0 and does not create a `worlds` row.

## Risks

- `RecallRequest` and `Memory` gain fields, and `assert_unkeyed_memory` names every `Memory` field. A missed literal or a missed pattern fails `cargo test` at compile time, including the README doctest and `newer_schema_version_is_rejected`. The file list is the whole set of literals found at `fdb8e53`.
- `Some(vec![])` and `None` must stay distinct. Treating both as "no earlier" makes the omit criterion and the unkeyed criterion look the same, and it makes F5's "earlier when present" encoding drop a present empty chain.
- The held predicate is copied from `plan_keyed_assert` and not shared. A later edit to one function can drift. The unit tests below pin both the open-range and the ended-range cases for `plan_invalidate`. F5's property test is the end-to-end check that replay and the live writer agree.
- F4's `fact_not_found` for a reverted assert is true only when that assert has no `facts` row. The design rebuilds a pair's `facts` rows when a revert is applied. If F5's revert left the row in place, a later live invalidate would see a held range and append. Sequencing states the cache invariant F5 has to keep. F4 cannot test revert. The F5 criteria that revert an assert and then invalidate it are the test.
- The earlier batch is a second statement. Folding it into `RECALL_QUERY` would change the SQL that `current_state_recall_uses_facts_lookup_index` explains. The statements stay separate so the F2 plan assertion still names `facts_lookup`, reads `facts`, and does not read `log`.
- The batch loads every keyed fact for the pair that starts before `at`, including keys the result does not hold. Grouping drops those keys. That extra read is accepted because v1 has no pagination and pair histories are the design's small unit. A subject with a very large number of keys pays that cost only when `with_previous` is true.
- `busy_timeout` stays 5000 milliseconds. Invalidate is one point read plus three writes, the same shape as a keyed assert. A timeout fails with `StoreUnavailable`. This feature adds no concurrent conformance case. The PRD's wait criterion remains the F3 assert case.
- F6 must store position bytes in the same encoding. `plan_invalidate` compares `Position` values, and recall compares blobs. A Postgres `bytea` comparison that does not use that encoding would disagree with the planner. F6's job is to keep the encoding. The position-order conformance case is the SQLite lock on that agreement.
- Empty invalidate payloads are part of the log F7 will export. Base64 of an empty blob is the portable form. A later reader that treats empty and NULL as the same would still see no bytes. This feature writes the empty blob so F2's history decoder works.

## Acceptance tests

`cargo test` at the repository root runs the F2 and F3 suites and these cases on SQLite. No `PALACE_TEST_POSTGRES_URL`. No extra feature flags. Cases in `cases.rs` see only `palace::*` and `Harness`. `plan_invalidate` and `earlier_for` unit tests live in their modules because they have no store.

`tests/conformance/sqlite.rs` adds these lines inside `conformance_suite!`:

```rust
#[test]
fn invalidate_open_fact_ends_range_and_appends_history() {
    cases::invalidate_open_fact_ends_range_and_appends_history::<$harness>();
}
#[test]
fn invalidate_shortens_end_and_keeps_both_entries() {
    cases::invalidate_shortens_end_and_keeps_both_entries::<$harness>();
}
#[test]
fn invalidate_out_of_range_leaves_log_unchanged() {
    cases::invalidate_out_of_range_leaves_log_unchanged::<$harness>();
}
#[test]
fn invalidate_non_assert_leaves_log_unchanged() {
    cases::invalidate_non_assert_leaves_log_unchanged::<$harness>();
}
#[test]
fn recall_with_previous_earlier_is_nearest_first() {
    cases::recall_with_previous_earlier_is_nearest_first::<$harness>();
}
#[test]
fn recall_with_previous_crosses_gap() {
    cases::recall_with_previous_crosses_gap::<$harness>();
}
#[test]
fn recall_with_previous_unkeyed_earlier_is_empty() {
    cases::recall_with_previous_unkeyed_earlier_is_empty::<$harness>();
}
#[test]
fn recall_with_previous_hides_later_starts() {
    cases::recall_with_previous_hides_later_starts::<$harness>();
}
#[test]
fn recall_without_with_previous_omits_earlier() {
    cases::recall_without_with_previous_omits_earlier::<$harness>();
}
#[test]
fn invalidate_follows_position_order() {
    cases::invalidate_follows_position_order::<$harness>();
}
```

`recall_request` keeps building a `RecallRequest` with `with_previous: false`, so existing callers stay on the F3 read. A second helper sets `with_previous: true`. World, observer, and subject in the new cases are `wheel-of-time`, `rand`, and `moiraine`. The keyed cases use key `trust`.

`invalidate_follows_position_order` is the assumption test for byte order across the Rust plan and the stored blob. It asserts an unkeyed fact at `[-1]`, expects `invalidate` at `[-1]` to return `InvalidateOutOfRange` with the head unchanged, then invalidates at `[2, 5]`. Recall at `[2]` and at `[2, 4]` returns the fact. Recall at `[2, 5]` returns none. `[2, 4]` sorts before `[2, 5]`, and `[-1]` sorts before both.

| Criterion | Components | Test |
| --- | --- | --- |
| Open fact, `valid_from` V, no `valid_to`. `invalidate` at `at` greater than V. Held only for `V <= p < at`. The assert remains in history. The invalidate entry is after it. The call returns the new seq. | `plan_invalidate` (`Ok` on an open range). `SqliteBackend::invalidate`: head+1, `op = invalidate`, `target_seq` = fact id, `at`, `CLOSE_FACT`, `UPSERT_WORLD`. Existing `history_in`. | `cases::invalidate_open_fact_ends_range_and_appends_history::<H>`. Unkeyed assert at `[1]`, payload `trust`, fact id 1. Invalidate at `[5]` returns seq 2. Recall at `[1]` and `[4]` returns fact 1 with `valid_to` `Some([5])` and the original payload. Recall at `[5]` and `[6]` is empty. History length 2. Entry 0 is `Assert`, `target_seq` `None`, `at` `[1]`, payload `trust`. Entry 1 is `Invalidate`, `target_seq` `Some(1)`, `at` `[5]`, empty payload, key `None`, observer `rand`, subject `moiraine`, timeline `main`, `recorded_at` inside a before/after window. `as_of_seq` is 2. Worlds probe is 1. |
| Fact already ended at T. `invalidate` with `valid_from < at < T`. `valid_to` becomes `at`. Both invalidate entries remain. | `plan_invalidate` (`Ok` when `at < valid_to`). Second log insert. `CLOSE_FACT` overwrites `valid_to`. The first log row is not updated. | `cases::invalidate_shortens_end_and_keeps_both_entries::<H>`. Unkeyed assert at `[1]`, invalidate at `[9]` (seq 2), invalidate at `[5]` (seq 3). The end T is the first invalidate, so history has two invalidate ops. Recall at `[4]` returns the fact with `valid_to` `Some([5])`. Recall at `[5]` and `[8]` is empty. History length 3. Seq 2 still has `at` `[9]` and `target_seq` `Some(1)`. Seq 3 has `at` `[5]` and `target_seq` `Some(1)`. |
| `at <= valid_from`, or `at >=` an existing `valid_to`. `invalidate_out_of_range`. Log head unchanged. (Q1, Q3) | `plan_invalidate` returns `InvalidateOutOfRange` before any insert. `end_tx` rolls back. | `cases::invalidate_out_of_range_leaves_log_unchanged::<H>`. Assert at `[5]`. Invalidate at `[5]` and at `[4]` return `Err(PalaceError::InvalidateOutOfRange)` with `code()` `invalidate_out_of_range`. Head, history length, worlds probe, and `valid_to` `None` stay. A following invalidate at `[9]` succeeds (seq 2). Invalidate at `[9]`, at `[10]`, and at `[5]` (equal to `valid_from` on the now-ended fact) each return `InvalidateOutOfRange` with `as_of_seq` still 2 and `valid_to` still `[9]`. |
| Fact id that is not an assert in that world. `fact_not_found`. Log head unchanged. (Q3) | `SELECT` on `(world, fact_id, timeline 'main')` misses. `plan_invalidate(None)` returns `FactNotFound`. Rollback. Covers a missing id, another world's fact, and a non-assert seq. A currently reverted assert is the same miss once F5 drops the `facts` row. F5 tests that case. | `cases::invalidate_non_assert_leaves_log_unchanged::<H>`. Invalidate fact 1 in an empty world returns `FactNotFound` with `code()` `fact_not_found` and worlds probe 0. Assert in `wheel-of-time` (fact 1). Invalidate that fact id in world `other` returns `FactNotFound`, the other world's probe is 0, and the first world's head stays 1. Invalidate fact 99 returns `FactNotFound` with head 1. After a successful invalidate (seq 2), invalidate fact id 2 returns `FactNotFound` and history length stays 2. |
| Keyed asserts at `[1]`, `[3]`, and `[5]`. Recall at `[5]` with `with_previous`. `previous` is the `[3]` fact. `earlier` is that fact, then the `[1]` fact, each with payload and validity, and no nested `earlier`. (Q8) | Unchanged previous subquery. Batch `SELECT` of keyed facts with `valid_from < at`. `earlier_for` orders nearest first. `Fact` has no chain field. | `cases::recall_with_previous_earlier_is_nearest_first::<H>`. Payloads `a`, `b`, and `c`. The held memory's id is the `[5]` assert, `previous` is the `[3]` assert's id, and `earlier` is `Some` of two `Fact`s: `[3]` then `[1]`, payloads `b` then `a`, `valid_to` `Some([5])` then `Some([3])`. `earlier[0].id == previous`. |
| Keyed fact from `[1]` invalidated at `[3]`, later keyed assert at `[5]`. Recall at `[5]` with `with_previous`. `previous` is the `[1]` fact even though `[3, 5]` holds nothing. | `plan_invalidate` writes `valid_to`. `plan_keyed_assert` sees the gap and does not close fact 1. Previous subquery ignores `valid_to`. `earlier_for` keeps the ended fact. | `cases::recall_with_previous_crosses_gap::<H>`. Recall at `[4]` is empty. Recall at `[5]` returns the `[5]` fact, `previous` equal to the `[1]` fact, `earlier` `Some` of that fact with payload and `valid_to` `Some([3])`. History contains the invalidate with key `Some("trust")`, `target_seq` of the `[1]` fact, and `at` `[3]`, then the `[5]` assert. |
| Unkeyed facts. Recall with `with_previous`. `previous` is null and `earlier` is empty. (Q8) | Previous subquery's `CASE WHEN key IS NULL`. Grouping assigns `Some(vec![])` and does not read a chain. | `cases::recall_with_previous_unkeyed_earlier_is_empty::<H>`. Two unkeyed asserts. Each memory has `previous: None` and `earlier: Some(empty vec)`. |
| A fact whose `valid_from` is after `at` appears in neither `memories` nor any `earlier` list. (Q8) | `RECALL_QUERY` requires `valid_from <= at`. The batch requires `valid_from < at`. `earlier_for` drops `valid_from > at`. | `cases::recall_with_previous_hides_later_starts::<H>`. The three-start slot, recall at `[3]` with `with_previous`. Memories contain only the `[3]` fact. `earlier` contains only the `[1]` fact. The `[5]` fact's id is in neither. |
| Recall without `with_previous`. Keyed memories include `previous` and omit `earlier`. (Q8) | Previous subquery still runs. `with_previous` false skips the batch and leaves `earlier: None`. `recall_all` uses that same `None`. | `cases::recall_without_with_previous_omits_earlier::<H>`. The three-start slot, recall at `[5]` through `recall_request`. `previous` is the `[3]` id and `earlier` is `None`. `recall_all` at `[5]` reports that same `previous` and `earlier: None`. |
| Position order, including a negative component and a prefix, drives the range check and the stored `valid_to`. (Q1 assumption) | `plan_invalidate` uses `Position`'s `Ord`. `CLOSE_FACT` stores `at.to_bytes()`. Recall compares those blobs. | `cases::invalidate_follows_position_order::<H>` |
| `plan_invalidate` unit contract: `None` is `FactNotFound`. `at` at or before `valid_from`, or at or after `valid_to`, is `InvalidateOutOfRange`. An open fact and a still-held ended fact with `valid_from < at` are `Ok`. The borrowed `HeldRange` is not written. Comparisons follow position order, including `[-1]` and `[2, 5]`. | `invalidate.rs` | `invalidate::tests` |
| `earlier_for` orders nearest first, drops the held fact and any fact with `valid_from > at`, and keeps a fact that ended before a gap. | `chain.rs` | `chain::tests` |
| F2 and F3 conformance, including the `facts_lookup` explain test and schema version 2, still pass. F4 cases pass on SQLite. | Existing suites. No schema bump. New `RecallRequest` literals set the flag false. | `cargo test` |

## Sequencing

F5 adds `revert` and `as_of_seq`. Replay applies active log entries in `seq` order and calls `plan_invalidate` when the invalidate's target assert is active. An inactive target changes no fact and does not fail the replay. Reverting the revert of that assert makes the assert active, and the same invalidate applies again. A rejected `fact_not_found` or `invalidate_out_of_range` has no log row, so replay never sees it as an operation that must be undone. F5's live invalidate of a reverted, unrestored fact is the `None` branch this feature already returns, provided F5's rebuild leaves no `facts` row for that assert. The property checker's "facts row equals replay" comparison is sound only if replay and `SqliteBackend::invalidate` share `plan_invalidate`. F5's canonical encoding writes `earlier` when `Memory.earlier` is `Some`. Each nested fact follows `id`, `key`, then the payload bytes under the PRD's name `value` (length-prefixed raw bytes), then `valid_from`, `valid_to`. The Rust field stays `payload`. There is no nested `earlier` and no `previous` on the nested value. `None` omits the field. `as_of_seq` remains an input F5 adds. F4's recall is the current-state read.

F6 implements `Backend` for Postgres and registers the same `cases` functions. The logical columns are unchanged, so F6's migration list gains no invalidate column and no chain column. Postgres serializes the world with `SELECT ... FOR UPDATE` on `worlds`, then inserts the `invalidate` log row and updates `facts.valid_to` in that transaction. The earlier statement is the same filter (keyed facts for the pair with `valid_from` strictly before `at`), and Postgres calls `earlier_for` rather than aggregating in SQL. The conformance file stays free of `rusqlite`.

F8's binding exposes `invalidate` and `recall` with `with_previous`. `recall_all` stays without the flag. `fact_not_found` and `invalidate_out_of_range` are already in Q3's Elixir code set. F10's current-state recall benchmark calls `recall` with `with_previous` false.
