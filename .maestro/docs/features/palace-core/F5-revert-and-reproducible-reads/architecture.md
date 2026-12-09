# Revert and reproducible reads
**Status:** Approved
**Feature:** F5 Revert and reproducible reads (#9)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8
**User-visible:** no — library API only, no UI; the PRD says F5 changes no user interface

F5 undoes one log entry and reproduces an earlier `recall` after later asserts, invalidates, and reverts. The PRD section is "F5. Revert and reproducible reads". Q1 fixes a live invalidate of a reverted assert as `fact_not_found`. Q2, as amended, fixes which seq a revert may target and how replay treats an invalidate whose assert is inactive. Q3 names `revert_target_missing`, `revert_target_inactive`, and `seq_out_of_range`. This draft also follows the user decision of 2026-12-09, ahead of the in-flight PRD amendment (Q2 Amended 2026-12-09 and Q3): revert returns `revert_conflict` and appends nothing when replaying the pair with the new revert would be invalid. The PRD path in the header is still the document this feature was approved against. Q4 keeps an empty read from creating a world. Q7's keyed abutment is part of replay, because a rebuild has to land on the same ranges as the incremental writer. Q8's `previous` and `earlier` are computed again for a historical read, from the replayed facts. The design's [Operations](../../../../../docs/design.md#operations), [What the state is](../../../../../docs/design.md#what-the-state-is), [Writes and ordering](../../../../../docs/design.md#writes-and-ordering), [Result shape](../../../../../docs/design.md#result-shape), and [Testing](../../../../../docs/design.md#testing) own the rules. This document is how F5 builds them on the F4 store.

Depends on F4 (`Palace`, the SQLite backend, schema version 2, `plan_keyed_assert`, `plan_invalidate`, `earlier_for`, and `tests/conformance/`). F6 runs these case bodies on Postgres and calls the same replay module. F7 exports the revert rows this feature appends. No UX document and no sign-off sheet follow from the user-visible line. Every scenario is an automated library test. QA does not need seed data, throwaway accounts, feature flags, or a reset step.

Verified against commit `8308335` (the code lines below are unchanged from the F4 tree this commit sits on): `PalaceError::RevertTargetMissing`, `PalaceError::RevertTargetInactive`, and `PalaceError::SeqOutOfRange` exist (`crates/palace/src/error.rs`, variants at lines 20, 22, and 24, `code()` at lines 43–45, display at lines 62–64: "revert target is missing", "revert target is inactive", and "sequence is past the log head"). `palace_error_codes_match_q3` (lines 102–124) constructs them. No operation returns them. `Op::Revert` is `model.rs` lines 183–184. `HistoryEntry::target_seq` is line 195. `parse_op` maps `"revert"` (`sqlite/mod.rs`, lines 575–582). `INSERT_LOG` hardcodes `op = 'assert'` and `target_seq` NULL (lines 69–71). `INSERT_INVALIDATE` is the only other log insert (lines 73–75). Nothing inserts a revert. There is no replay function. `insert_assert` (lines 242–295) and `insert_invalidate` (lines 305–365) update `facts` incrementally inside `with_immediate` (lines 194–203). `insert_invalidate` loads its target from `facts` (lines 310–329), not from `log`. `recall_in` and `recall_all_in` read current rows through `RECALL_QUERY` and `RECALL_ALL_QUERY` (lines 24–54 and 479–560). `previous` is the SQL subselect in those queries. `earlier` comes from `EARLIER_QUERY` plus `chain::earlier_for` (lines 56–63 and 432–477). `RecallRequest` is `world`, `observer`, `subject`, `at`, `with_previous` (`model.rs`, lines 51–62). `RecallAllRequest` is `world`, `observer`, `at` (lines 85–92). Neither request has an `as_of_seq` input. The result field `as_of_seq` is the log head (`sqlite/mod.rs`, lines 518, 557, and 633). `Backend` has no `revert` method (`palace.rs`, lines 7–14). `CURRENT_SCHEMA_VERSION` is 2 (`schema.rs`, line 4). The version-1 `log` table already has `target_seq` (line 13) and `at` (line 18), and the `facts` comment already says the table can be dropped and rebuilt (line 25). `facts_slot_start` is the version-2 unique index on keyed starts (lines 52–57). Dev-dependencies are `tempfile` only (`crates/palace/Cargo.toml`, lines 12–13). Conformance cases are generic over `Harness` (`tests/conformance/cases.rs`, lines 8–12) and are wired by `conformance_suite!` (`tests/conformance/sqlite.rs`). Open sets `PRAGMA busy_timeout = 5000` (`sqlite/mod.rs`, line 104). No Rust statement sets `journal_mode`. F5 adds `PalaceError::RevertConflict`, which is not in that snapshot. `code()` returns `revert_conflict` and the display string is "revert conflicts with later entries". `palace_error_codes_match_q3` is updated to construct the new variant. The line numbers above describe the tree at `8308335`, which does not contain it.

## Decisions

### One pair's state is a pure Rust replay of its log

`crates/palace/src/replay.rs` (new, crate-private, no SQLite dependency) is the normative state for one observer-subject pair. `lib.rs` declares `mod replay` with no `#[cfg]`, next to `mod slot` and `mod invalidate`. F6's Postgres backend calls these functions. It does not re-encode the rules in SQL.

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

/// Seqs undone by an active revert. Every revert in `entries` is honored.
/// `Err` is only `StoreUnavailable`.
pub(crate) fn inactive_seqs(entries: &[LogEntry]) -> Result<HashSet<u64>, PalaceError>;

/// `Conflict`: an active keyed assert got `DuplicateStart` from `plan_keyed_assert`,
/// or an active invalidate whose fact is present got `Err` from `plan_invalidate`.
/// `Unavailable`: structural corruption, or the two-facts-held branch of `plan_keyed_assert`.
pub(crate) enum ReplayError {
    Conflict,
    Unavailable,
}

/// Active entries applied in `seq` order. `entries` are one pair, already limited to `seq <= N`.
pub(crate) fn replay_pair(entries: &[LogEntry]) -> Result<Vec<ReplayedFact>, ReplayError>;

/// `valid_from <= at` and (`valid_to` is absent or `at < valid_to`).
pub(crate) fn held_at(valid_from: &Position, valid_to: &Option<Position>, at: &Position) -> bool;
```

`replay_pair` has no `n` parameter. The caller drops entries with `seq > N` before the call. A revert that was recorded after N is therefore not in the slice, and it is not honored. That is the design's rule that a read as of N applies entries up to N and only honours reverts recorded up to N (`docs/design.md`, lines 103–105). `recorded_at` is not on `LogEntry`. The wall clock is not part of the state.

`inactive_seqs` indexes entries by `seq`. A duplicate `seq` in the slice is `StoreUnavailable`. A revert whose `target_seq` is missing, whose target is not in the slice, or whose target `seq` is greater than or equal to its own `seq`, is `StoreUnavailable`. Otherwise it walks reverts from highest `seq` to lowest. A revert whose own `seq` is already inactive is skipped, and its target is not inserted. Every other revert inserts its target into the inactive set. An entry is inactive when any active revert targets it. Two active reverts of the same target leave the target inactive. Finding the target already inactive is not `StoreUnavailable`. The live writer never appends the second one. Replay still has a defined cache if a hand-edited log contains one. The function returns only `Ok` or `StoreUnavailable`. It does not return `RevertTargetMissing` or `RevertTargetInactive`. Those two codes belong to the live `revert` call, which decides them before it appends. `replay_pair` maps that `StoreUnavailable` to `ReplayError::Unavailable`. `replay_pair` itself does not return `PalaceError`.

That skip is the whole of "revert a revert." Worked set for a revert of a revert of an invalidate, one pair, unkeyed:

1. Seq 1, assert at `[1]`.
2. Seq 2, invalidate of seq 1 at `[5]`.
3. Seq 3, revert of seq 2. Its row copies seq 2's observer, subject, key, and `at`, so this row's `at` is `[5]`.
4. Seq 4, revert of seq 3. Its row copies seq 3's columns, so its `at` is also `[5]` and its pair is the assert's pair.

Walk seq 4, then seq 3. Seq 4 is active, so insert 3. Seq 3 is already inactive, so skip it and do not insert 2. The inactive set is `{3}`. Replay then applies seq 1, applies seq 2, and skips seq 3. Seq 2 finds fact 1 present, `plan_invalidate` at `[5]` returns `Ok`, and fact 1's `valid_to` becomes `[5]`. That `at` is the invalidate entry's `at`. Seq 4's copied `at` is not a second end, and seq 4 writes no fact. Recall at `[1]` returns fact 1 with `valid_to` `Some([5])`. Recall at `[5]` returns none. The prefix that stops at seq 3 has inactive set `{2}`: seq 2 is skipped, fact 1 stays open, and recall at `[1]` and at `[5]` both return it. A walk that also marks seq 2 because seq 3 targeted it, or that returns `StoreUnavailable` because 3 was already inactive, rebuilds the open fact after the caller restored the invalidate.

`replay_pair` sorts the slice by `seq`, calls `inactive_seqs`, and skips every inactive entry. For each active entry:

- `Assert` with `key: None` appends a fact whose id is the entry `seq`, whose `valid_from` is `at`, and whose `valid_to` is `None`. Unkeyed asserts do not close another fact.
- `Assert` with a key builds a `SlotFact` list from the facts already produced for that key and calls `plan_keyed_assert`. `Ok` closes `plan.close` by setting that fact's `valid_to` to `at`, and inserts the new fact with `plan.valid_to`. `Err(DuplicateStart)` is `ReplayError::Conflict`. `Err(StoreUnavailable)`, the branch where two facts are already held at `at`, is `ReplayError::Unavailable`. Replay does not return `DuplicateStart`.
- `Invalidate` reads `target_seq`. `None` is `ReplayError::Unavailable`. No fact with that id in the replayed set means the target assert is inactive (never asserted in this prefix, or currently reverted). The entry has no effect and replay continues. The log row stays in the slice. Replay does not call `plan_invalidate(None)`. A fact that is present is passed to `plan_invalidate` as a `HeldRange`. `Ok` sets `valid_to` to the entry's `at`. `Err` is `ReplayError::Conflict`. Replay does not return `FactNotFound` or `InvalidateOutOfRange`. F4 stored only invalidates that were inside the held range at commit time. A committed row that fails `plan_invalidate` disagrees with Q1. The caller, not `replay_pair`, decides whether that disagreement is `StoreUnavailable` or `RevertConflict`.
- `Revert` writes no fact. Its only effect is the inactive set.

The inactive-assert check happens before `plan_invalidate`. Calling `plan_invalidate(None)` would be the live `fact_not_found` path and would fail a rebuild that should succeed. Q2's amendment is this branch: the invalidate applies again when the assert is active. That is the seq-4 picture above, and it is also what happens after the revert of that assert is itself reverted. `replay_pair` returns every fact in the pair, including facts not held at a query position, sorted by `id`. `held_at` is the recall filter. It is the same predicate as the SQL `valid_from <= at AND (valid_to IS NULL OR valid_to > at)` and the held test in `plan_keyed_assert` and `plan_invalidate`.

A keyed rebuild does not read the `valid_to` values sitting in `facts`. The transaction deletes those rows. The slot passed to `plan_keyed_assert` is the facts this replay has already emitted for that same key, including facts it has already closed, and no other key. On `Ok`, `plan.close` sets that fact's `valid_to` to this assert's `at`, and the new fact's `valid_to` is `plan.valid_to`: the minimum `valid_from` strictly after `at` among those emitted facts, or `None` when the slot has no strictly later start (`slot.rs`, `plan_keyed_assert`, lines 27–58). Entries are applied in `seq` order, so a later start exists in the slot only when its assert has a lower seq. Three rebuilds follow from that, and an in-place edit of the cached row gets each of them wrong:

- Drop a later start. Assert `trust` at `[9]` (seq 1), then at `[5]` (seq 2). The live cache has fact 2 `valid_to` `[9]` and fact 1 open. Revert seq 1. Replay applies only seq 2 to an empty slot: `close` is `None` and `valid_to` is `None`. Fact 2 is open. Recall at `[5]` and at `[9]` returns it. The reverted `[9]` fact is absent. An open range is held at every position at or after `[5]`.
- Retarget a middle start. Assert `trust` at `[1]` (seq 1), at `[9]` (seq 2), then at `[5]` (seq 3). The live cache is fact 1 `[1, 5)`, fact 3 `[5, 9)`, fact 2 `[9, ∞)`. Revert seq 3. Replay applies seq 1 open, then seq 2, which closes fact 1 at `[9]` and inserts fact 2 open. Fact 1's `valid_to` is `[9]`, not the cached `[5]`. Recall at `[1]` and at `[5]` return fact 1 with `valid_to` `Some([9])`. Recall at `[9]` returns fact 2 with `valid_to` `None`.
- Reclose across a reverted invalidate. Assert `trust` at `[1]`, invalidate that fact at `[5]`, then assert `trust` at `[7]`. The live invalidate ends fact 1 at `[5]`, so the assert at `[7]` does not see it held and does not close it. The cache is fact 1 `[1, 5)` and the later fact `[7, ∞)`. Revert the invalidate. Replay applies the assert at `[1]` open, skips the invalidate, then applies `[7]`, which finds fact 1 held and sets fact 1's `valid_to` to `[7]`. Recall at `[1]`, `[5]`, and `[6]` return fact 1 with `valid_to` `Some([7])`. Recall at `[7]` returns the later fact open. Leaving both facts open is the two-held branch of `plan_keyed_assert`, which returns `StoreUnavailable`. `replay_pair` maps that branch to `ReplayError::Unavailable`, and both the revert path and a historical read surface `StoreUnavailable`. A legal log does not end there.

`assert` and `invalidate` keep their incremental writes. They do not call `replay_pair`. A revert is the operation that rebuilds a pair, because one undo changes ranges that later keyed asserts and invalidates derived.

Rejected: replaying inside SQL (`WITH RECURSIVE` over `log`, or re-deriving Q1, Q2, and Q7 in `UPDATE` statements). F6 would re-implement the rules in another dialect. The approved approach is one Rust module both backends call.
Rejected: undoing one fact in place without walking the pair. Reverting an assert that a later keyed fact abutted changes that later fact's `valid_to`. A single-row delete leaves the abutment behind.
Rejected: calling the live `invalidate` or `assert` paths to rebuild. F4 already rejected that. A stored invalidate whose assert is reverted would surface as `fact_not_found` and look like a failed replay. The live path rejects and appends nothing. Replay of a row that is already in the log skips the facts update while the assert is inactive.
Rejected: giving `replay_pair` a public wrapper. Hosts reproduce a read by passing `as_of_seq` to `recall`. A second public entry point is API surface F8 would have to bind, and no F5 criterion calls it.

### Revert validates the target, appends one row, and rebuilds that pair

The public operation is `revert(world, seq) -> Result<seq, PalaceError>`. On the handle it is a request struct, the same shape as `invalidate`:

```rust
pub struct RevertRequest {
    pub world: String,
    pub seq: u64,
}

pub struct RevertResult {
    pub seq: u64,
}
```

`Palace::revert` forwards to `Backend::revert`. `SqliteBackend::revert` rejects an empty `world` with `EmptyArgument` before any transaction. `seq` has no empty form. Otherwise it uses `with_immediate`. Inside that transaction, before any `INSERT`, `UPDATE`, or `DELETE`:

1. Convert `seq` with `i64::try_from`. Overflow is `StoreUnavailable`.
2. `SELECT op, target_seq, observer, subject, key, at FROM log WHERE world = ?1 AND seq = ?2 AND timeline = 'main'`. No row is `RevertTargetMissing`. This is a seq that was never written, seq 0, a gap, and a seq that exists only in another world. It is not `SeqOutOfRange`. Q2 assigns the missing target to `revert_target_missing`, including a seq past the head, because that seq has no entry.
3. `observer` or `subject` NULL or empty, `at` NULL or not a valid position, or `key` present and empty, is `StoreUnavailable`. The live writers do not produce those rows. A revert cannot name a pair without them, and history's decoder would fail on them later.
4. Read `head_seq`. A target `seq` greater than the head is `StoreUnavailable`: the log and `worlds` disagree. A missing worlds row while the log row exists hits this case, because `head_seq` returns 0.
5. Load that row's pair (`observer`, `subject`, timeline `main`, `seq <= head`) into `LogEntry` values. `inactive_seqs` on that slice decides activity. `Err` is `StoreUnavailable` and a rollback. The target `seq` present in the inactive set is `RevertTargetInactive`. The target is an assert, an invalidate, or a revert. Any active entry may be reverted. An entry that already has an active revert may not.

On success of the checks above, still inside the transaction: `new_seq = head + 1` (`checked_add`, overflow is `StoreUnavailable`). Build the new revert as a `LogEntry` in memory (`op: Revert`, `target_seq: Some(target)`, `key` and `at` copied from the target, `payload` empty) and append it to the pair's slice. `replay_pair` on that slice, including the candidate, is the cache that must be stored. `ReplayError::Conflict` rolls back and returns `PalaceError::RevertConflict`. `ReplayError::Unavailable` rolls back and returns `StoreUnavailable`. Either error leaves the log without the candidate row. The caller does not inspect the target `op` before the call. The next decision is that split. Only `Ok` continues to the writes, in this order:

1. Insert one `log` row (the statement below).
2. `DELETE FROM facts WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3`. The delete covers every key in the pair. Zero rows is success when the pair's asserts are all inactive.
3. Insert one `facts` row per `ReplayedFact` with the existing `INSERT_FACT` statement. `fact_id` is the asserting seq. `valid_to` NULL means still open.
4. Upsert `worlds` with `UPSERT_WORLD` at `new_seq`.

The delete runs before the inserts. `facts_slot_start` would reject a legal rebuild that inserted a keyed start the old cache still held. Commit returns `RevertResult { seq: new_seq }`. A crash before commit leaves the previous facts and the previous head. A crash after commit leaves the new revert row, the rebuilt facts, and the new head together. The new seq is greater than the target seq, because the target was already in the log.

The revert insert is a new statement. `INSERT_LOG` and `INSERT_INVALIDATE` stay as they are:

```sql
INSERT INTO log (
    world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at
) VALUES (?1, ?2, 'revert', ?3, 'main', ?4, ?5, ?6, ?7, ?8, ?9)
```

`payload` is an empty blob, not NULL. `HistoryEntry.payload` is `Vec<u8>`, and history reads it with `row.get(8)?` into `StoredEntry.payload: Vec<u8>` (`sqlite/mod.rs`, lines 571 and 618). A NULL blob fails that `get` and becomes `StoreUnavailable`. `recorded_at` is `recorded_at_millis()`. `timeline` is `main`. The target's log row is not updated.

A live `invalidate` of a fact that has been reverted and not restored finds no `facts` row. That is F4's `plan_invalidate(None)` path: `fact_not_found`, rollback, nothing appended. This feature keeps that cache invariant by deleting the pair and inserting only the facts `replay_pair` returned. Restoring the assert by reverting that revert puts the row back. A later incremental invalidate can then succeed inside the restored range. `assert` after a revert plans against the rebuilt slot, so a keyed assert sees the abutment the rebuild produced.

Rejected: `seq_out_of_range` when the target seq is past the head. Q2 and Q3 give that condition `revert_target_missing`. `seq_out_of_range` is the recall input that is past the head.
Rejected: folding the revert insert into `INSERT_LOG` by binding `op` and `target_seq`. The assert insert stays byte-for-byte so F2's history assertions, which expect `Assert` and `target_seq: None`, keep a stable statement.
Rejected: three loose arguments on `Palace::revert`. `assert`, `invalidate`, `recall`, `recall_all`, and `history` take request structs. The request's fields are exactly `world` and `seq`, and the `Ok` value is the new seq.
Rejected: rebuilding every pair in the world. The design rebuilds the affected pair (`docs/design.md`, line 175). Other pairs' caches are still equal to their own logs.

### A planner rejection on the trial replay is `revert_conflict`

Inside the revert transaction, after the target checks and before any insert, the candidate revert is appended to the pair's slice in memory and `replay_pair` runs on that slice. The transaction has not written yet.

- `Ok` is the fact list the delete-and-insert stores.
- `ReplayError::Conflict` rolls back and `SqliteBackend::revert` returns `PalaceError::RevertConflict`. Nothing is appended. `head_seq`, history length, and `facts` stay as they were.
- `ReplayError::Unavailable` rolls back and the call returns `StoreUnavailable`. Nothing is appended.

`replay_pair` does not return `PalaceError`. A read and a revert see the same planner rejection and map it differently. Historical `recall` and `recall_all` map both `ReplayError::Conflict` and `ReplayError::Unavailable` to `StoreUnavailable`. They do not return `revert_conflict`. `inactive_seqs` still returns `Result<_, PalaceError>` and only `StoreUnavailable`. `replay_pair` maps that error to `ReplayError::Unavailable`.

`ReplayError::Conflict` is exactly two planner results. `plan_keyed_assert` returned `DuplicateStart` for an active keyed assert. `plan_invalidate` returned `Err` for an active invalidate whose fact is present in the replay, because that fact is not held at the invalidate's `at`. `ReplayError::Unavailable` is every other rejection from `replay_pair`: a duplicate `seq`, a revert whose target is missing from the slice or is not ordered before the revert, an invalidate with `target_seq: None`, and `plan_keyed_assert`'s two-facts-held `StoreUnavailable`. The two-held branch stays `StoreUnavailable` on both the revert path and the read path.

The caller does not look at the candidate's target `op` before calling `replay_pair`. The trial result is the classification. On a log the live `assert`, `invalidate`, and `revert` writers produced, `Conflict` happens only when the candidate restores an entry. That is a revert of a revert, and a later active entry then fails the planner:

- The restored entry is an assert, and a later active invalidate's `at` is outside the range the restored prefix holds. `plan_invalidate` rejects. Reverting an assert, rather than reverting a revert, leaves a later invalidate with no fact in the set. That branch has no effect and is success, not `Conflict`.
- The restored entry is a keyed assert, and another active keyed assert of the same key has the same `valid_from`. `plan_keyed_assert` returns `DuplicateStart`.

A hand-edited log that already fails one of those two planner checks yields `Conflict` on a trial replay of that pair, including a revert that does not restore an entry. The revert still appends nothing. A read of that same log returns `StoreUnavailable`, not `revert_conflict`.

`error.rs` gains `PalaceError::RevertConflict`. `code()` returns `"revert_conflict"`. `Display` is `"revert conflicts with later entries"`. `palace_error_codes_match_q3` constructs the variant and checks both strings, the same way it checks the variants that already exist. F5 is the first operation that returns `RevertTargetMissing`, `RevertTargetInactive`, `SeqOutOfRange`, and `RevertConflict`. The other variants stay as F2 left them. The snapshot at `8308335` does not contain `RevertConflict`.

The model checker predicts `revert_conflict` by its own trial rebuild. It does not call `replay_pair`, `inactive_seqs`, `plan_keyed_assert`, or `plan_invalidate`. For a revert, it tentatively applies the candidate and rebuilds that pair with the same loops it already uses. When that rebuild finds an active invalidate whose fact is not held at its `at`, or two active keyed asserts that share a start, the checker predicts `PalaceError::RevertConflict` and leaves its log and its facts unchanged. The property test treats `revert_conflict` as a rejected call: the predicted variant matches the store, and on that error the head is unchanged. A `StoreUnavailable` from the store still fails the trial.

The fixed suffix adds both shapes on every trial, on keys the random draw does not use. After steps 1–10, on observer `rand` and subject `moiraine`:

11. Assert key `conflict` at `[1]`.
12. Invalidate that fact at `[5]`. This succeeds. The fact's `valid_to` is `[5]`.
13. Revert that invalidate. The fact is open.
14. Invalidate that fact at `[7]`. This succeeds. Recall at `[6]` returns the fact with `valid_to` `[7]`.
15. Revert the revert from step 13. `revert_conflict`. Head unchanged. Recall at `[6]` still returns the fact with `valid_to` `[7]`.
16. Assert key `conflict-start` at `[5]`.
17. Revert that assert. The fact disappears.
18. Assert key `conflict-start` at `[5]` again. This succeeds, because the first assert is inactive.
19. Revert the revert from step 17. `revert_conflict`. Head unchanged. Recall at `[5]` returns the fact from step 18.

Undoing the step-2 invalidate at `[102]` is not one of these steps. That revert succeeds and does not produce `revert_conflict`.

Rejected: returning `PalaceError::RevertConflict` from `replay_pair`. A historical read of a committed log would then have to remap a write code, and a corrupt log would surface `revert_conflict` on `recall`. The typed `ReplayError` lets the revert path and the read path disagree.
Rejected: returning `InvalidateOutOfRange` or `DuplicateStart` from `revert`. `revert` has no position argument. Those codes mean the live `invalidate` or `assert` refused to append. A revert that would restore an illegal later entry is a different failure.
Rejected: mapping the trial's `ReplayError::Conflict` to `StoreUnavailable`. That is the wrong code. The property test then fails when a trial restores a conflicting entry.
Rejected: branching on the target's `op` before replay, and running the trial only when the target is a revert. The trial result is the test. A guard would accept a hand-edited pair that is already illegal, and it would duplicate the planner.

### A revert's pair is the pair stored on its target row

The pair a revert rebuilds is the `observer` and `subject` on the target row. `key` and `at` are copied from that same row. The new row does not walk `target_seq` to an earlier assert to discover a different pair.

That copy is what makes a revert of a revert stay on the original pair. An assert row stores the pair, key, and position the caller sent. F4's invalidate copies `observer`, `subject`, and `key` from the `facts` row and stores its own `at`. A revert copies all four from its target. When the target is itself a revert, those columns are already the original pair, key, and position. Copying them again leaves the chain on one pair. `history` for that pair returns every link, because `HISTORY_QUERY` filters on `observer` and `subject`. The rebuild uses that same pair, so the rows history shows and the rows replay reads are one set.

Invariant: every revert row's `(observer, subject)` equals its target's `(observer, subject)`. By induction it equals the pair of the assert or invalidate at the root of the chain. Validation does not re-check the root. The copied columns are the pair. Activity for the target is computed from that pair's log only. A revert of a seq in the pair is stored on the pair, so the pair's revert edges are the world's revert edges for those seqs.

Worked assignment. Assert seq 1, observer `rand`, subject `moiraine`, key `trust`, at `[1]`. Revert seq 2 copies those four fields and sets `target_seq` to 1. The rebuild is the pair `(rand, moiraine)`. Revert seq 3 copies seq 2's fields and sets `target_seq` to 2. The rebuild is again `(rand, moiraine)`, not a pair looked up by walking seq 3 to seq 2 to seq 1. The walk would name the same pair while the copies stay intact. The columns are the source the writer and the reader share.

`key` NULL is an unkeyed target and stays NULL. `at` is decoded to confirm it is a position, then stored with `Position::to_bytes`, which round-trips for a valid position. The revert has no caller-supplied position. `revert(seq)` is the whole operation.

Rejected: walking `target_seq` until the row's `op` is `Assert` or `Invalidate` and taking that row's pair. A later editor that changed the copy rule would make the walk and `history` disagree. History already groups by the columns on each row. The rebuild groups the same way.
Rejected: leaving `observer`, `subject`, `key`, and `at` NULL on a revert because the operation does not take them. History reads `observer` and `subject` as strings (`sqlite/mod.rs`, lines 614–615) and decodes `at` with `stored_position` (`entry_from`, line 593). NULL fails the read of a successful revert. The assert's row remains the payload record. The revert carries an empty payload, the same choice F4 made for invalidate.
Rejected: storing the revert on a sentinel pair and rebuilding every pair the target chain might have touched. The design's unit of rebuild is one pair, and the copy keeps a chain inside one pair.

### `as_of_seq` reads facts at the head and replays below it

`RecallRequest` and `RecallAllRequest` each gain `as_of_seq: Option<u64>`. `None` means the caller omitted it. The result field `as_of_seq` already exists on `RecallResult`, `RecallAllResult`, and `HistoryResult`. `HistoryRequest` does not gain an input. `history` still returns the pair's whole log, including entries a historical recall ignores, and its result `as_of_seq` is still the head.

Both recall methods take the same deferred transaction they take today. Empty `world`, `observer`, or `subject` is still `EmptyArgument` before the transaction, including when `as_of_seq` is `Some(0)`. Inside the transaction, read `head_seq` and compare it as `u64` to the request:

1. `Some(n)` with `n > head` returns `SeqOutOfRange` and writes nothing. No `worlds` row is created. An empty world (`head` 0) with `Some(1)` is this error. The comparison is in `u64`, so a value that does not fit in `i64` and is above the head is `SeqOutOfRange` rather than `StoreUnavailable`.
2. `Some(0)` returns an empty memory list and result `as_of_seq` 0. Sequences start at 1, so a prefix up to 0 has no entries. The facts query and the log query do not run. A world that already has rows keeps its `worlds` row. A world that has none does not gain one.
3. `None`, or `Some(n)` with `n == head`, reads `facts` through the existing `RECALL_QUERY` or `RECALL_ALL_QUERY`, including the `previous` subselect. `with_previous` on `recall` still runs `EARLIER_QUERY` and `earlier_for`. The result `as_of_seq` is the head. This is the indexed path. `RECALL_QUERY` and `RECALL_ALL_QUERY` stay byte-for-byte, so `current_state_recall_uses_facts_lookup_index` still explains `facts_lookup`, still reads `facts`, and still does not read `log`.
4. `Some(n)` with `0 < n < head` loads log entries with `seq <= n` and calls `replay_pair`. `recall` loads one pair:

```sql
SELECT seq, op, target_seq, key, at, payload
FROM log
WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3 AND seq <= ?4
ORDER BY seq
```

`recall_all` loads every subject for that observer in one statement and groups in Rust:

```sql
SELECT subject, seq, op, target_seq, key, at, payload
FROM log
WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND seq <= ?3
ORDER BY subject, seq
```

A NULL `subject`, a NULL `at`, a NULL `payload`, or an unknown `op` is `StoreUnavailable`. There is no partial result. `parse_op` is the op decoder. Each subject group is one `replay_pair` call. Memories are the replayed facts for which `held_at` is true. `recall` orders them by `valid_from` then `id`. `recall_all` orders them by `subject`, then `valid_from`, then `id`. `subject` order is Rust `str` order, which is byte order. SQLite's default BINARY collation orders TEXT by bytes, so the current-state SQL sort and this Rust sort agree on SQLite. The result `as_of_seq` is the requested `n`, not the later head. `timeline` on every memory is `main`.

`previous` and `earlier` for a historical `recall` come from the replayed facts, not from the SQL subselect. Unkeyed memories get `previous: None` and, when `with_previous` is true, `earlier: Some(empty)`. Keyed memories call a new helper on `chain.rs`:

```rust
pub(crate) fn previous_id(facts: &[Fact], held_from: &Position) -> Option<u64>;
```

It keeps facts with `valid_from < held_from`, and returns the id of the maximum `valid_from`, breaking a tie with the greater id. It does not read `valid_to`. The keyed unique index makes `valid_from` unique in a valid slot, so the tie-break is for a corrupt slot. `earlier` uses the existing `earlier_for` on the replayed facts of that key. The caller passes facts only for a memory that already passed `held_at`, so that memory's `valid_from <= at`. Under that constraint, passing the whole replayed slot matches the current batch, which loads `valid_from < at` and then calls `earlier_for`. `with_previous` false leaves `earlier: None` and still fills `previous`. `recall_all` never sets `with_previous`. Every historical `recall_all` memory has `earlier: None` and still has `previous` from `previous_id`.

`n == head` staying on `facts` is what makes a facts-only payload edit visible to a current-state read and to a read that passes the current head, while an older `n` still returns the payload from the log. The PRD's tamper criterion is that split. A recorded `as_of_seq` from an earlier current-state read is below the new head once more entries exist, so the second read takes the replay branch. The two structured results are equal when the cache at the old head matched the log.

Rejected: replaying on every read, including `None` and `n == head`. That would make current-state `recall` read `log`, and the F2 explain test would fail. F10 times the indexed facts lookup and omits `as_of_seq`. The design says an older `as_of_seq` is the read that replays (`docs/design.md`, line 166).
Rejected: treating `n == head` as a replay so a facts-only edit is hidden whenever the caller passes a number. The approved approach keeps the indexed path whenever the number is the head. The tamper test uses an older seq for the log payload.
Rejected: adding `as_of_seq` to `HistoryRequest`. The operation table is `history(observer, subject)` with no sequence argument. A historical recall already says which entries it applied. History remains the full append-only record.
Rejected: one SQL query per subject inside historical `recall_all`. One statement, grouped in Rust, is the same shape on Postgres. Pair histories are the design's small unit. An observer with many subjects pays the replay only when `n` is strictly below the head.

### Schema version stays 2

No migration runs. `CURRENT_SCHEMA_VERSION` stays 2. `MIGRATION_1` and `MIGRATION_2` stay as F4 left them. `log` already has `op`, `target_seq`, `observer`, `subject`, `key`, `at`, and `payload`. `facts` gains no column. `previous` and `earlier` stay read-time values. A fresh file and a version-2 file both open without new statements. A file above 2 still returns `SchemaTooNew` and writes nothing. Revert does not add an index. The pair read uses `log_pair` on `(world, timeline, observer, subject, seq)`. The historical `recall_all` read uses the `(world, timeline, observer)` prefix of that index.

Rejected: a version-3 migration that adds `log.reverted_by`, a `facts` tombstone, or `payload NOT NULL`. Activity is computed from revert edges at read time. A tombstone would be a second cache to rebuild. A payload constraint would rewrite a published-shape table for a writer rule. F6 would then have a new column to translate.
Rejected: storing the replayed fact list on `worlds` or beside `facts`. The design's cache is `facts`. The rebuild replaces that pair's rows.

### The reproducibility codec is a test helper with a fixed byte layout

The PRD asks the suite's canonical encoding of two `recall` results to be byte-identical. That encoder lives in `crates/palace/tests/conformance/canonical.rs`. It is `pub(super)` to the integration-test crate. It is not a function in `src/`, it is not re-exported, and it is not in the README. F7's export is a version `1` JSON log. This layout is the recall-result oracle for one test. Hosts that want a stable byte string compare the structured `RecallResult`, which already derives `PartialEq`.

The encoding is big-endian. Integers are unsigned except position components, which are `i64` two's complement. The field order is the PRD's order. `value` is the PRD's name for `Memory::payload` and `Fact::payload`. The Rust field stays `payload`.

```text
recall  = string world, string observer, string subject, string timeline,
          position at, u64 as_of_seq, u32 memory_count, memory × count
memory  = u64 id, option_string key, bytes value, position valid_from,
          option_position valid_to, option_u64 previous, earlier
earlier = 0x00                                  when Memory.earlier is None
        | 0x01, u32 count, fact × count         when Some, including count 0
fact    = u64 id, option_string key, bytes value, position valid_from,
          option_position valid_to
string  = u32 byte_length, utf-8 bytes
bytes   = u32 byte_length, raw bytes
position = u32 component_count, i64 × count
option_string   = 0x00 | 0x01, string
option_position = 0x00 | 0x01, position
option_u64      = 0x00 | 0x01, u64
```

A fact has no `previous` and no `earlier`. `None` and `Some(empty)` for `earlier` differ: one byte `0x00`, versus `0x01` and a zero count. The helper encodes memories and facts in the order the `RecallResult` already has. It does not sort. `RecallAllResult` is not encoded. The reproducibility criterion calls `recall`. `recall_all` is checked with `PartialEq` in its own case.

The fixture the unit test asserts, for world `w`, observer `o`, subject `s`, timeline `main`, `at` `[1]`, `as_of_seq` 1, and one memory (id 1, key absent, value the single byte `0xFF`, `valid_from` `[1]`, `valid_to` absent, `previous` absent, `earlier` absent), is this hex:

```text
0000000177000000016f0000000173000000046d61696e00000001000000000000000100000000000000010000000100000000000000010000000001ff000000010000000000000001000000
```

The same value with `earlier: Some(empty)` replaces the final `00` with `0100000000`. A change to the layout fails this fixture even when two live recalls still match each other.

Rejected: a public `encode_recall` on `Palace`. The PRD calls it the suite's encoding. F8's criteria do not list a canonical-bytes call. F7 already owns the portable document, and that document is the log, not a recall result.
Rejected: JSON for the oracle. Payload bytes include non-UTF-8 values (the F2 criterion), and JSON object order is not a byte contract. The PRD asks for length-prefixed raw bytes under the name `value`.
Rejected: using `Position::to_bytes` (sign bit flipped) as the canonical position. That encoding is the storage order. The oracle records the integer components, so a storage-byte change fails the position tests without silently changing this fixture.

### The property test drives the public API and checks a naive model

`crates/palace/Cargo.toml` gains `proptest = "1.12"` under `[dev-dependencies]`, next to `tempfile`. proptest 1.12.0's minimum Rust is 1.88, which is below this crate's 1.91 floor. No feature flag changes. `proptest-derive` is not added. The workspace `Cargo.toml` does not gain a dependency. Integration tests already use the package dev-dependencies.

The case is `cases::replay_matches_facts_property::<H>`, wired once in `conformance_suite!`. It runs `proptest::test_runner::TestRunner` with `Config::with_cases(64)` inside the generic function. F6 calls that same function. The `proptest!` macro stays out of `sqlite.rs`, because a macro-generated test there is not a case body F6 can name.

Each trial is a random prefix of 0 to 24 operations on world `wheel-of-time`, then a fixed suffix. Random draws use observers `rand` and `egwene`, subjects `moiraine` and `lan`, keys `None`, `Some("trust")`, and `Some("oath")`, positions of 0 to 3 components with each component in `-2..=5`, and payloads of 0 to 8 bytes that may include `0xFF`. Each random step is an `assert`, an `invalidate` of a fact id in `0..=head+1` at a random position, or a `revert` of a seq in `0..=head+1`. That range is what produces the rejects: a duplicate keyed start (Q7), an invalidate outside the held range or of an unknown id (Q1), a revert of a missing or already inactive seq (Q2), and, when a drawn revert restores an entry the later log made illegal, `revert_conflict`. The suffix, not the random draw, is what hits `revert_conflict` on every trial.

The suffix runs on every trial, so those situations are not left to chance. It uses observer `rand`, subject `moiraine`, and key `suffix`, which the random draw does not use:

1. Assert at `[100]`, payload `suffix`. The start does not collide with a random keyed start.
2. Invalidate that fact at `[102]`. This succeeds.
3. Invalidate at `[100]`. `invalidate_out_of_range`. Head unchanged.
4. Assert the same key at `[100]`. `duplicate_start`. Head unchanged.
5. Revert seq 0. `revert_target_missing`. Head unchanged.
6. Revert the suffix assert. The fact disappears. The invalidate from step 2 has no effect while that assert is inactive.
7. Revert the suffix assert again. `revert_target_inactive`. Head unchanged.
8. Invalidate the suffix fact id. `fact_not_found`. Head unchanged.
9. Revert the revert from step 6. The fact is visible again and ended at `[102]`, because the invalidate applies again.
10. Invalidate at `[101]`. This succeeds. Recall at `[101]` and `[102]` does not return the fact. Recall at `[100]` returns it with `valid_to` `[101]`.
11. Through 19. The two `revert_conflict` shapes from the trial-replay decision, on keys `conflict` and `conflict-start`. Step 15 reverts the revert of the `[5]` invalidate after a later invalidate at `[7]`. Step 19 reverts the revert of the first `conflict-start` assert after a second assert at the same start. Both return `revert_conflict` and leave the head unchanged.

The checker is `crates/palace/tests/conformance/model_check.rs`, `pub(super)` to the test crate. It is a slot map and a `Vec` of log entries. It does not call `replay_pair`, `inactive_seqs`, `plan_keyed_assert`, or `plan_invalidate`. Those functions are `pub(crate)` in the library, so the integration-test crate cannot name them. The checker repeats the rules as straight loops: unkeyed append, keyed duplicate-start reject, close the one fact held at `at`, abut to the minimum later start, invalidate only inside the held range, and revert by marking activity with its own high-to-low walk and then rebuilding that pair with the same loops. The walk skips a revert whose own seq is already inactive and does not mark that revert's target, so reverting a revert of an invalidate applies the invalidate and ends the fact at the invalidate's `at`. An invalidate whose assert is absent from the map changes nothing. The keyed rebuild closes and abuts from the facts this rebuild has already produced. It does not keep a `valid_to` from before the rebuild, so a reverted middle start retargets the previous fact onto the next remaining start, and a reverted invalidate that had ended a fact before a later assert in the same slot closes the restored fact at that later start. A revert's rebuild is a trial. When that trial finds an active invalidate whose fact is not held at its `at`, or two active keyed asserts that share a start, the checker predicts `PalaceError::RevertConflict` and discards the tentative log and facts. Otherwise it keeps the rebuild. After every call, the predicted `Result` variant matches the store, including `revert_conflict` among the rejected calls, and on `Err` the head is unchanged. The predicted facts equal `probe_fact_rows` for the world: same fact ids, observers, subjects, keys, timeline `main`, payloads, `valid_from`, and `valid_to`, with no extra row and no missing row. A `StoreUnavailable` from the store fails the trial. The generator's legal logs do not produce two keyed facts held at the same position. Steps 11–19 force both `revert_conflict` shapes on every trial.

Seeing `facts` from a shared case needs two probes on the backend. Integration tests cannot open `rusqlite` (it is not a dev-dependency and it is not re-exported), and F6 has to run this body and the tamper body without SQLite types. `Palace` gains the same kind of hidden probe F2 added for the worlds-row count:

```rust
#[doc(hidden)]
pub struct FactRow { /* fact_id, observer, subject, key, timeline, payload, valid_from, valid_to */ }

#[doc(hidden)]
pub fn probe_fact_rows(&self, world: &str) -> Result<Vec<FactRow>, PalaceError>;

#[doc(hidden)]
pub fn probe_overwrite_fact_payload(&self, world: &str, fact_id: u64, payload: &[u8]) -> Result<(), PalaceError>;
```

`Harness` gains `fact_rows` and `overwrite_fact_payload`, which call those probes and unwrap. `probe_fact_rows` is `SELECT fact_id, observer, subject, key, timeline, payload, valid_from, valid_to FROM facts WHERE world = ?1 AND timeline = 'main' ORDER BY fact_id`, decoded through `Position::from_bytes`. A corrupt position is `StoreUnavailable`. `probe_overwrite_fact_payload` is one `UPDATE facts SET payload = ?1 WHERE world = ?2 AND fact_id = ?3 AND timeline = 'main'` and requires a row count of 1. It does not write `log`, does not change `head_seq`, and does not change `valid_from` or `valid_to`. Both are `#[doc(hidden)]` and carry doc comments so `#![deny(missing_docs)]` stays satisfied. They are not in the README and they are not stable API.

Rejected: using `replay_pair` as the property checker. A shared bug in the module and the writer would pass. The PRD says the checker is not the store's facts writer. This draft also keeps it off the replay module.
Rejected: a SQLite-only property test under `sqlite/mod.rs`. F6's criterion runs the same case body, including the property test, on Postgres.
Rejected: adding `rusqlite` as a dev-dependency so `tests/conformance/sqlite.rs` can read `facts` itself. The case body would then depend on a harness method that only SQLite can implement. The probe keeps the dialect inside the backend, which is where `probe_worlds_rows` already sits.

## Reuse

- F4's `Palace`, `Backend`, `SqliteBackend`, `with_immediate`, `with_deferred`, `end_tx`, `map`, `require_non_empty`, `head_seq`, `recorded_at_millis`, `parse_op`, `INSERT_FACT`, `CLOSE_FACT`, and `UPSERT_WORLD`. Revert is a new trait method on that same write path. Historical recall is a branch inside the existing deferred read.
- F4's `plan_invalidate` and F3's `plan_keyed_assert`. Replay calls them. This feature does not edit the rule inside either function. `held_at` matches the predicate they already use.
- F4's `earlier_for`. Historical `recall` calls it on replayed facts. `previous_id` is the new neighbour for the id the SQL subselect returns on the current-state path.
- F4's `RECALL_QUERY`, `RECALL_ALL_QUERY`, and `EARLIER_QUERY`, unchanged. The head path keeps the indexed lookup and the earlier batch.
- F2's `HISTORY_QUERY` and `HistoryEntry`. A revert becomes visible through that reader with no query change, once the row carries the pair columns the query filters on.
- F2's `Op::Revert`, `PalaceError::RevertTargetMissing`, `PalaceError::RevertTargetInactive`, and `PalaceError::SeqOutOfRange`, including `code()` and `Display`. F5 is the first operation that returns those three variants. `error.rs` gains `PalaceError::RevertConflict`: `code()` returns `revert_conflict`, `Display` is "revert conflicts with later entries", and `palace_error_codes_match_q3` constructs the variant. The other variants stay as they are.
- F2's migration runner and F3's schema version 2. F5 appends no migration. The version-1 `log` columns are the ones a revert needs.
- F2's conformance harness (`Harness`, `conformance_suite!`, on-disk `tempfile` store) and F2's `probe_worlds_rows`. F5 adds two hidden probes and two harness methods. `open` stays the way a case gets a `Palace`.
- F1's `Position` encoding and `Ord`. No change to `position.rs`.
- none for a schema bump, a public codec, a history `as_of_seq`, or a second replay implementation inside the library — those are rejected above. `RevertConflict` is the one new `PalaceError` variant. `replay_pair` does not return `PalaceError`.

## Interfaces

`Backend` gains:

```rust
fn revert(&self, request: &RevertRequest) -> Result<RevertResult, PalaceError>;
fn fact_rows(&self, world: &str) -> Result<Vec<FactRow>, PalaceError>;
fn overwrite_fact_payload(&self, world: &str, fact_id: u64, payload: &[u8]) -> Result<(), PalaceError>;
```

The last two are the hidden probes. They are on the trait so each backend can implement them in its own SQL. They are not part of the stable surface below.

Public surface:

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

`RecallRequest` and `RecallAllRequest` gain `as_of_seq: Option<u64>`. `Memory`, `Fact`, and `HistoryEntry` gain no fields. `lib.rs` re-exports `RevertRequest` and `RevertResult` next to the existing model types, and re-exports `FactRow` as `#[doc(hidden)]`. `#![deny(missing_docs)]` stays satisfied by documenting every new public field, `Palace::revert`, and the hidden probe items.

Errors this feature returns. The first three variants already exist at `8308335` and gain their first caller here. `RevertConflict` is new.

| Variant | `code()` | `Display` |
| --- | --- | --- |
| `RevertTargetMissing` | `revert_target_missing` | revert target is missing |
| `RevertTargetInactive` | `revert_target_inactive` | revert target is inactive |
| `SeqOutOfRange` | `seq_out_of_range` | sequence is past the log head |
| `RevertConflict` | `revert_conflict` | revert conflicts with later entries |

`palace_error_codes_match_q3` constructs `RevertConflict` and checks `code()` and `Display`. `revert` also still returns `EmptyArgument` and `StoreUnavailable`. It does not return `InvalidateOutOfRange`, `DuplicateStart`, `FactNotFound`, or `SeqOutOfRange`. A historical read does not return `RevertConflict`.

Crate-private additions:

- `crates/palace/src/replay.rs`: `LogEntry`, `ReplayedFact`, `ReplayError`, `inactive_seqs`, `replay_pair`, `held_at`.
- `crates/palace/src/chain.rs`: `previous_id`.
- `crates/palace/src/lib.rs`: `mod replay`.
- `crates/palace/src/sqlite/mod.rs`: the revert insert, the pair delete, the historical log selects, and the two probes.

Boundaries. F5 does not implement `export`, `import`, or a Postgres backend. It does not edit `.github/workflows/ci.yml`. It does not add a column, an index, a journal-mode pragma, or a connection pool. `slot.rs`, `invalidate.rs`, `position.rs`, and `schema.rs` migration constants stay as they are, except one `RecallRequest` literal in `schema.rs`. `error.rs` gains only `RevertConflict`, its `code()` arm, its `Display` arm, and the `palace_error_codes_match_q3` construction. `assert` and `invalidate` keep their incremental statements. `RECALL_QUERY` and `RECALL_ALL_QUERY` stay byte-for-byte.

At `8308335` the request literals that must gain `as_of_seq: None` are `cases.rs` `recall_request` (line 1326) and `recall_all_request` (line 1342), `sqlite/mod.rs` line 645 (`recall_at`) and line 719 (`recall_maps_corrupt_valid_from_to_store_unavailable`), `schema.rs` line 261 (`newer_schema_version_is_rejected`), and `README.md` line 35. `recall_with_previous` (line 1336) clones `recall_request`, so it picks up `None` from that helper. Those tests keep their current assertions. `Memory` is unchanged, so `assert_unkeyed_memory` (`cases.rs`, lines 1214–1232) stays as it is.

Files touched: `crates/palace/Cargo.toml`, `crates/palace/src/lib.rs`, `crates/palace/src/model.rs`, `crates/palace/src/palace.rs`, `crates/palace/src/error.rs`, `crates/palace/src/replay.rs` (new), `crates/palace/src/chain.rs`, `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/sqlite/schema.rs` (one literal), `crates/palace/tests/conformance.rs`, `crates/palace/tests/conformance/cases.rs`, `crates/palace/tests/conformance/sqlite.rs`, `crates/palace/tests/conformance/canonical.rs` (new), `crates/palace/tests/conformance/model_check.rs` (new), `README.md` (the doctest literal).

## Data flow

A `revert` validates `world`, then takes the connection mutex and opens `BEGIN IMMEDIATE`. It loads the target row, loads that row's pair, and computes the inactive set. A domain error returns before the log insert. The trial replay runs after those checks and still before the insert. `ReplayError::Conflict` returns `RevertConflict` and rolls back. `end_tx` rolls the transaction back.

Worked example, the assert criterion. Assert an unkeyed fact at `[1]`, payload `trust` (fact 1, seq 1). Revert seq 1. The target is active. The transaction appends log seq 2 (`op = revert`, `target_seq = 1`, empty payload, key NULL, `at` `[1]`, observer `rand`, subject `moiraine`) and deletes the pair's facts. Replay skips seq 1, so the insert list is empty. Recall at `[1]` returns no memory. History length is 2. Entry 0 is the assert. Entry 1 is `Revert`, `target_seq` `Some(1)`, `at` `[1]`, empty payload. `as_of_seq` on that history is 2. The assert row is unchanged.

Worked example, restore. Revert seq 2. Seq 3 copies observer, subject, key, and `at` from seq 2, and sets `target_seq` to 2. Replay marks seq 2 inactive, so seq 1 is active again. The facts insert writes fact 1 with the original payload and `valid_to` NULL. Recall at `[1]` returns fact 1. History length is 3. The pair rebuilt for seq 3 is `(rand, moiraine)`, taken from seq 2's columns.

Worked example, Q2's amendment. Assert at `[1]` (seq 1). Invalidate fact 1 at `[5]` (seq 2, `valid_to` `[5]`). Revert seq 1 (seq 3). Replay skips the assert. The invalidate is active and its target is absent, so it has no effect. Recall at `[1]` is empty. History contains the assert, the invalidate (`at` `[5]`, `target_seq` 1), and the revert (`target_seq` 1). Revert seq 3 (seq 4). Replay applies the assert, then applies the invalidate, because the assert is active again. Recall at `[1]` returns the fact with `valid_to` `Some([5])`. Recall at `[5]` returns none.

Worked example, a reverted invalidate, then a revert of that revert. Continue from the assert and the invalidate at `[5]`, without reverting the assert. Revert seq 2 (new seq 3). Replay applies the assert and skips the invalidate. The fact is open again: recall at `[1]` and at `[5]` both return it, with `valid_to` `None`. History keeps the invalidate row. Seq 3's `at` is `[5]`, copied from the invalidate, and its pair is the assert's pair. Revert seq 3 (new seq 4). The inactive set is `{3}` only, so the invalidate applies. Recall at `[1]` returns the fact with `valid_to` `Some([5])`. Recall at `[5]` returns none. History entry 3 is `Revert`, `target_seq` `Some(3)`, `at` `[5]`, empty payload, key `None`.

Worked example, keyed abutment. Keyed assert `trust` at `[9]` (fact 1, open). Keyed assert `trust` at `[5]` (fact 2, `valid_to` `Some([9])`, fact 1 still open because it starts after `[5]`). Revert fact 1. Replay applies only fact 2. `plan_keyed_assert` on an empty slot at `[5]` yields `valid_to: None`. Recall at `[5]` and at `[9]` returns fact 2 with `valid_to` `None`. The reverted `[9]` fact is absent. An open range is held at every position at or after `[5]`. The old cache's `valid_to` of `[9]` is not left in place, because the pair's rows were deleted before the insert.

Worked example, retarget and reclose. Key `trust`: assert at `[1]`, assert at `[9]`, assert at `[5]`, revert the `[5]` assert. Replay closes the `[1]` fact at `[9]` and leaves the `[9]` fact open. Recall at `[5]` returns the `[1]` fact with `valid_to` `Some([9])`. Key `oath` on the same pair: assert at `[1]`, invalidate at `[5]`, assert at `[7]`, revert the invalidate. Replay closes the restored `[1]` fact at `[7]`. Recall at `[5]` and at `[6]` return that fact. Recall at `[7]` returns the later fact with `valid_to` `None`. Both keys are one pair delete and one replay. The slot for each `plan_keyed_assert` call contains only the facts already emitted for that key.

Worked example, `revert_conflict` on a restored invalidate. Assert A at `[1]` (seq 1). Invalidate at `[5]` (seq 2). Revert the invalidate (seq 3). Invalidate at `[7]` (seq 4). A is `[1, 7)` and recall at `[6]` returns A. Revert seq 3. The in-memory slice applies seq 1, applies the invalidate at `[5]`, skips seq 3, and then `plan_invalidate` at `[7]` rejects because `[7]` is outside `[1, 5)`. `replay_pair` returns `ReplayError::Conflict`. The call returns `RevertConflict` with `code()` `revert_conflict` and display "revert conflicts with later entries". No row is inserted. Head stays 4. Recall at `[6]` still returns A with `valid_to` `[7]`.

Worked example, `revert_conflict` on a restored keyed start. Keyed assert A at `[5]` (seq 1). Revert A (seq 2). Keyed assert B at `[5]` (seq 3) succeeds because A is inactive. Revert seq 2. The trial replay restores A and keeps B. Both are active keyed asserts with `valid_from` `[5]`. `plan_keyed_assert` returns `DuplicateStart`, which is `ReplayError::Conflict`. The call returns `RevertConflict`. Head stays 3. Recall at `[5]` returns B.

Worked example, historical read. Assert fact A at `[1]` (seq 1) and fact B at `[1]` (seq 2), both unkeyed. Revert fact A (seq 3). Current recall at `[1]` returns B only, `as_of_seq` 3. Recall with `as_of_seq` `Some(1)` replays the slice `[A]`. A is active in that slice, because the revert's seq is 3. The result contains A, not B, and its `as_of_seq` is 1. `recall_all` with `Some(1)` follows the same slice rule for every subject of that observer. Recall with `Some(0)` returns an empty list and `as_of_seq` 0. Recall with `Some(4)` returns `SeqOutOfRange` and the worlds probe is unchanged.

Worked example, the head path. Two asserts, head 2. Overwrite fact 1's payload in `facts` only. Recall with `as_of_seq` omitted, and recall with `Some(2)`, both return the overwritten payload. Recall with `Some(1)` returns the payload from the log. The `Some(2)` call does not read `log`.

Invariants:

- `replay_pair` applies entries in `seq` order and skips an entry that `inactive_seqs` marks. It honors every revert in the slice and no revert that the caller left out.
- An active invalidate whose assert is absent from the replayed set changes no fact and does not fail the replay. An active invalidate whose assert is present updates `valid_to` only when `plan_invalidate` returns `Ok`. `Err` from that call is `ReplayError::Conflict`. The `at` on a successful update is the invalidate entry's `at`.
- A revert of a revert leaves that revert inactive and leaves the revert's target out of the inactive set, so the target is applied. When the target is an invalidate, the fact ends at that invalidate's `at`. When the target is an assert, later active entries in the same replay see the assert.
- A keyed assert's range in the replay is the `KeyedAssertPlan` for the facts this replay has already produced for that key. A `valid_to` deleted from `facts` at the start of the rebuild is not an input. Unkeyed asserts accumulate. Reverting a middle start retargets the previous fact onto the next remaining later start. Reverting an invalidate that had ended a fact before a later keyed assert closes the restored fact at that later start.
- A successful revert appends exactly one `log` row, replaces exactly that pair's `facts` rows with the replay of the pair including the new row, and sets `worlds.head_seq` to the new seq. It does not write another pair. `RevertResult.seq` is greater than the target seq.
- A revert whose trial replay returns `ReplayError::Conflict` appends nothing and returns `RevertConflict`. A revert whose trial replay returns `ReplayError::Unavailable` appends nothing and returns `StoreUnavailable`. A historical read maps both replay errors to `StoreUnavailable` and does not return `revert_conflict`. `replay_pair` does not return `DuplicateStart`, `FactNotFound`, `InvalidateOutOfRange`, or `RevertConflict`.
- The target row's `observer`, `subject`, `key`, and `at` are the revert row's `observer`, `subject`, `key`, and `at`. A revert of a revert copies the pair already stored on that revert. The target row is not modified.
- A rejected revert or a rejected `as_of_seq` leaves `head_seq`, history length, and `facts` as they were, and does not create a `worlds` row for a world that had none.
- A live invalidate of a fact with no `facts` row returns `fact_not_found` and appends nothing. After a revert of an assert, that assert has no `facts` row until a later revert restores it.
- `None` and `Some(head)` read `facts` and do not read `log`. `Some(n)` with `n < head` and `n > 0` reads `log` and does not read `facts` for the memory list. `Some(0)` reads neither.
- The result `as_of_seq` is the head when the caller omitted it or passed the head, and it is the requested `n` when the caller passed an older `n` or zero.
- Historical `previous` is the nearest earlier `valid_from` in the replayed slot. Historical `earlier` is `earlier_for` of that slot when `with_previous` is true, and `None` otherwise. `recall_all` still returns `earlier: None`.
- Reads write nothing. The overwrite probe writes one `facts.payload` and nothing else. Revert's only writes are the immediate transaction above. `timeline` on the new log row and on inserted facts is `main`.
- Two immediate transactions on one file do not interleave. A second writer sees the first revert's rebuilt facts and `head_seq`.

## Failure handling

`EmptyArgument`: an empty `world` on `revert`, and an empty `world`, `observer`, or `subject` on `recall` and `recall_all`, return before a transaction. The log head is unchanged. `as_of_seq` and `seq` have no empty form.

`RevertTargetMissing`: the `(world, seq, timeline 'main')` lookup found no row. No insert has run. `end_tx` rolls back. A world that had no successful write still has no `worlds` row. The code string is `revert_target_missing`. The display string stays "revert target is missing". Seq 0, a seq past the head, a gap, and another world's seq are this error.

`RevertTargetInactive`: the row exists and `inactive_seqs` on the pair includes that seq. The same rollback. History length and `head_seq` stay as they were. The code string is `revert_target_inactive`. The display string stays "revert target is inactive". A second revert of an assert that already has an active revert is this error. A revert of a revert that is itself still active is success, not this error, unless the trial replay then returns `ReplayError::Conflict`.

`RevertConflict`: the target checks passed, the candidate was appended to the in-memory slice, and `replay_pair` returned `ReplayError::Conflict`. `end_tx` rolls back. No log row is inserted, `head_seq` does not move, and `facts` stay as they were. The code string is `revert_conflict`. The display string is "revert conflicts with later entries". On a log the live writers produced, this is a revert that restores an entry such that an active invalidate's fact is no longer held at its `at`, or two active keyed asserts share a start. A historical read of a log that fails the same planner checks returns `StoreUnavailable`, not this variant. `revert` does not return `InvalidateOutOfRange` or `DuplicateStart`.

`SeqOutOfRange`: `recall` or `recall_all` was given `Some(n)` with `n > head`. The call used the deferred read transaction, wrote nothing, and did not create a `worlds` row. The code string is `seq_out_of_range`. The display string stays "sequence is past the log head". `revert` does not return this variant.

`FactNotFound`: a live invalidate whose fact id has no `facts` row, including an assert that revert has removed and not restored. F4's path, unchanged. The code string is `fact_not_found`.

`StoreUnavailable`: unchanged mapping for SQLite failures, plus these local cases. `seq` or a stored id does not fit in `i64`. `head + 1` overflows. The target row has an empty observer or subject, an empty key, or an `at` that does not decode. The target seq is greater than `head_seq`. `inactive_seqs` rejects the pair log, or `replay_pair` returns `ReplayError::Unavailable`. `ReplayError::Conflict` on the revert path is `RevertConflict`, not this variant. A historical log row has a NULL subject, NULL `at`, NULL payload, or an unknown op. The facts delete-and-insert hits a constraint. The payload overwrite changes a row count other than 1. A corrupt position blob on a probe read. Each revert failure rolls back, so `head_seq` does not move. A `SQLITE_BUSY` that outlives `busy_timeout` is still `StoreUnavailable`. A historical recall fails the whole call. There is no partial `RecallResult`.

Replay does not return `invalidate_out_of_range`, `duplicate_start`, or `fact_not_found`. Those domain codes mean the live call refused to append. A historical read maps both `ReplayError::Conflict` and `ReplayError::Unavailable` to `StoreUnavailable`. The revert path maps only `Unavailable` to `StoreUnavailable`. A row that is already in the log and fails the planner is past the live writer's decision. On a read it is `StoreUnavailable`. On a revert's trial replay it is `RevertConflict` when the failure is `ReplayError::Conflict`.

A committed revert is one transaction: log row, pair delete, fact inserts, worlds head. A crash before commit leaves the previous facts and the previous head. A crash after commit leaves the new head, the new log row, and the rebuilt facts together.

`recall` and `recall_all` still write nothing, including `SeqOutOfRange` and `Some(0)`. An unknown world with `as_of_seq` omitted returns an empty result with `as_of_seq` 0 and does not create a `worlds` row.

## Risks

- `RecallRequest` and `RecallAllRequest` gain a field. A missed literal fails `cargo test` at compile time, including the README doctest and `newer_schema_version_is_rejected`. The file list is the whole set of literals found at `8308335`. `Memory` is unchanged, so the F4 destructuring tests stay source-compatible.
- `Some(head)` reads `facts`. A test that passes the current head and expects the log payload will see a facts-only edit. The tamper case has to add a later entry so the log read is a strictly older seq. The reproducibility case records a current-state result and passes that seq back only after the head has moved, so the second call is the replay branch.
- `previous` on the head path is still the SQL subselect. `previous_id` is the historical path. The keyed unique index makes a valid slot's `valid_from` unique, so the id tie-break is unused there. The reproducibility case, with `with_previous` true, compares a facts-path result to a later replay of that same seq. That is the lock between the two. A later edit to one path can drift until that case runs.
- A read of a committed log that fails the planner stays `StoreUnavailable`. A planner rejection on the trial replay of a new revert is `RevertConflict`, not `StoreUnavailable`. Mapping that trial rejection to `StoreUnavailable` returns the wrong code and fails the property test when a trial restores a conflicting entry. Returning `InvalidateOutOfRange` or `DuplicateStart` from `revert` would also be the wrong code. `revert` has no position argument, and those codes mean the live call refused to append. The two-facts-held branch stays `StoreUnavailable` on both paths.
- Activity is computed from the target row's pair. That is sound only while every revert copies `observer` and `subject` from its target. F7's import has to preserve those columns on revert rows. A hand-edited revert stored on a different pair would leave `inactive_seqs` blind to it. v1 has no such writer.
- The naive checker can share a bug with `replay.rs` if the author copies the module into the test. The test crate cannot name the module. The review still has to see a slot map in `model_check.rs`, not a transcription of `replay_pair`.
- Sixty-four trials, each a prefix of up to 24 operations plus the nineteen-step suffix, is the `cargo test` cost of the property. Each step is one transaction. F6 pays the same body against Postgres. `Config::with_cases(64)` is the knob if that body dominates the suite. Steps 1–10 make every trial hit Q1, Q2, and Q7. Steps 11–19 make every trial hit both `revert_conflict` shapes. Lowering the case count does not drop those paths.
- proptest is pinned to `1.12` because that release's minimum Rust is 1.88. A newer 1.x may raise its minimum above 1.91. The pin stays until the crate's floor moves.
- Historical `recall_all` loads the observer's log entries up to N and replays every subject. The design treats pair histories as small and accepts this for v1. There is no pagination. The cost is paid only when `n` is strictly below the head. F10 omits `as_of_seq` and stays on `facts_lookup`.
- `busy_timeout` stays 5000 milliseconds. A revert holds the immediate lock for one pair replay. A timeout fails with `StoreUnavailable`. This feature adds no concurrent revert case. The PRD's wait criterion remains the F3 assert case. SQLite's immediate lock is still the whole file, as F3 left it.
- Postgres subject order is a standing F6 risk. The historical path sorts subjects with Rust byte order. The current-state path sorts in SQL. SQLite's default collation matches that byte order. A Postgres collation that does not is an F6 choice (`C` collation, or sorting in Rust) and is not a new F5 column. The F5 cases use ASCII subjects, which match under both.
- The canonical layout is easy to confuse with F7's JSON export. They are different byte strings. Export stays F7's job. The fixture hex is what stops the test encoder from becoming a constant that is merely stable.
- Empty revert payloads are part of the log F7 will export. Base64 of an empty blob is the portable form. This feature writes the empty blob so F2's history decoder works.
- `facts_slot_start` rejects a second keyed row with the same start. The rebuild deletes the pair before it inserts. Inserting first would fail a rebuild that keeps a start the old cache still held.
- F6 must store position bytes in the same encoding. `plan_keyed_assert`, `plan_invalidate`, and `held_at` compare `Position` values. A Postgres `bytea` comparison that does not use that encoding would disagree with the planner on the current-state path. The historical path compares `Position` in Rust after decoding, so it follows the Rust order once the bytes decode. F6's job is to keep the encoding. The existing position-order conformance cases stay the SQLite lock.

### Open questions

None. Pair resolution, the facts path at `n == head`, the test-only codec, the proptest bounds, and the 2026-12-09 `revert_conflict` decision are decided above. A reviewer who wants a different byte layout or a different case count can say so before approval. The implementer follows this draft as written.

## Acceptance tests

`cargo test` at the repository root runs the F2, F3, and F4 suites and these cases on SQLite. No `PALACE_TEST_POSTGRES_URL`. No extra feature flags. `proptest` is a dev-dependency, so plain `cargo test` runs the property without a feature flag. Cases in `cases.rs` see only `palace::*` and `Harness`. `replay_pair`, `inactive_seqs`, `held_at`, and `previous_id` unit tests live in their modules because they have no store. The codec fixture lives in `canonical.rs` and has no store.

`tests/conformance/sqlite.rs` adds these lines inside `conformance_suite!`, after `invalidate_follows_position_order`:

```rust
#[test]
fn revert_assert_hides_fact_and_keeps_history() {
    cases::revert_assert_hides_fact_and_keeps_history::<$harness>();
}
#[test]
fn revert_of_revert_restores_assert() {
    cases::revert_of_revert_restores_assert::<$harness>();
}
#[test]
fn revert_missing_target_leaves_log_unchanged() {
    cases::revert_missing_target_leaves_log_unchanged::<$harness>();
}
#[test]
fn revert_inactive_target_leaves_log_unchanged() {
    cases::revert_inactive_target_leaves_log_unchanged::<$harness>();
}
#[test]
fn invalidate_reverted_fact_is_fact_not_found() {
    cases::invalidate_reverted_fact_is_fact_not_found::<$harness>();
}
#[test]
fn revert_assert_keeps_later_invalidate_in_history() {
    cases::revert_assert_keeps_later_invalidate_in_history::<$harness>();
}
#[test]
fn revert_of_revert_reapplies_invalidate() {
    cases::revert_of_revert_reapplies_invalidate::<$harness>();
}
#[test]
fn revert_invalidate_restores_open_range() {
    cases::revert_invalidate_restores_open_range::<$harness>();
}
#[test]
fn revert_of_revert_of_invalidate_reapplies_invalidate() {
    cases::revert_of_revert_of_invalidate_reapplies_invalidate::<$harness>();
}
#[test]
fn revert_keyed_later_start_drops_abutment() {
    cases::revert_keyed_later_start_drops_abutment::<$harness>();
}
#[test]
fn revert_keyed_rebuild_recomputes_abutment() {
    cases::revert_keyed_rebuild_recomputes_abutment::<$harness>();
}
#[test]
fn revert_of_revert_conflicting_invalidate_is_revert_conflict() {
    cases::revert_of_revert_conflicting_invalidate_is_revert_conflict::<$harness>();
}
#[test]
fn revert_of_revert_duplicate_keyed_start_is_revert_conflict() {
    cases::revert_of_revert_duplicate_keyed_start_is_revert_conflict::<$harness>();
}
#[test]
fn recall_as_of_ignores_later_writes_and_reverts() {
    cases::recall_as_of_ignores_later_writes_and_reverts::<$harness>();
}
#[test]
fn recall_as_of_zero_is_empty() {
    cases::recall_as_of_zero_is_empty::<$harness>();
}
#[test]
fn recall_as_of_past_head_is_seq_out_of_range() {
    cases::recall_as_of_past_head_is_seq_out_of_range::<$harness>();
}
#[test]
fn recall_as_of_canonical_bytes_match_after_later_writes() {
    cases::recall_as_of_canonical_bytes_match_after_later_writes::<$harness>();
}
#[test]
fn current_recall_sees_facts_payload_historical_sees_log() {
    cases::current_recall_sees_facts_payload_historical_sees_log::<$harness>();
}
#[test]
fn restored_fact_invalidate_ends_range() {
    cases::restored_fact_invalidate_ends_range::<$harness>();
}
#[test]
fn replay_matches_facts_property() {
    cases::replay_matches_facts_property::<$harness>();
}
```

`recall_request` and `recall_all_request` set `as_of_seq: None`, so existing callers stay on the F4 read. A helper sets `Some(n)`. World, observer, and subject in the new cases are `wheel-of-time`, `rand`, and `moiraine` unless a case names another world. The keyed cases use key `trust` unless a case names `oath`.

Each PRD F5 acceptance bullet is one test. The paragraph above those bullets (apply active entries in `seq` order; an invalidate of an inactive assert has no effect; reverting that revert makes the invalidate apply again) is locked by `revert_of_revert_reapplies_invalidate`, `replay_matches_facts_property`, and `replay::tests`. The 2026-12-09 `revert_conflict` decision adds `revert_of_revert_conflicting_invalidate_is_revert_conflict` and `revert_of_revert_duplicate_keyed_start_is_revert_conflict`.

| PRD | Test |
| --- | --- |
| Line 147. Revert an earlier assert in the same world. Recall at the fact's position no longer returns it. History still contains the assert and the revert. The call returns the revert's seq. | `cases::revert_assert_hides_fact_and_keeps_history` |
| Line 148. Revert an active revert. The original assert is visible to recall again. | `cases::revert_of_revert_restores_assert` |
| Line 149. A seq with no entry in that world, including a seq that exists only in another world. `revert_target_missing`. Log head unchanged. | `cases::revert_missing_target_leaves_log_unchanged` |
| Line 150. An assert that already has an active revert. `revert_target_inactive`. Log head unchanged. | `cases::revert_inactive_target_leaves_log_unchanged` |
| Line 151. Invalidate a fact that was reverted and not restored. `fact_not_found`. Log head unchanged. | `cases::invalidate_reverted_fact_is_fact_not_found` |
| Line 152. Assert at `[1]`, invalidate at `[5]`, revert the assert. The call succeeds. Recall at `[1]` is empty. History contains the assert, the invalidate, and the revert. | `cases::revert_assert_keeps_later_invalidate_in_history` |
| Line 153. Revert that revert. Recall at `[1]` returns the fact. Recall at `[5]` does not. The fact is held again and ended at the invalidate's `at`. | `cases::revert_of_revert_reapplies_invalidate` |
| Line 154. Writes and a revert after sequence N. Recall and `recall_all` with `as_of_seq` N apply entries up to N and reverts recorded up to N. A fact reverted after N is still visible. | `cases::recall_as_of_ignores_later_writes_and_reverts` |
| Line 155. `as_of_seq` 0. Memories empty. | `cases::recall_as_of_zero_is_empty` |
| Line 156. `as_of_seq` greater than the head. `seq_out_of_range`. Writes nothing. | `cases::recall_as_of_past_head_is_seq_out_of_range` |
| Line 157. A recorded `as_of_seq`, after later asserts, invalidates, and reverts, returns a structured result equal to the original, and the suite's canonical bytes match. | `cases::recall_as_of_canonical_bytes_match_after_later_writes` |
| Line 158. A facts-only payload edit is visible to current-state recall and hidden from an older `as_of_seq`. | `cases::current_recall_sees_facts_payload_historical_sees_log` |
| Line 159. An assert reverted and then restored. Invalidate inside the restored range succeeds. Recall at and after that position no longer returns the fact. | `cases::restored_fact_invalidate_ends_range` |
| Line 160. Generated `assert`, `invalidate`, and `revert`, including the Q1, Q2, and Q7 rejects, `revert_conflict`, an invalidate whose assert is later reverted, and a revert-then-restore followed by a new invalidate. The checker is not the facts writer. Every `facts` row matches. Rejected calls leave the head unchanged. | `cases::replay_matches_facts_property` |
| Q2 Amended 2026-12-09 and Q3. A revert of a revert appends nothing and returns `revert_conflict` when the restored entry makes a later active invalidate illegal, or restores a keyed start another active keyed assert already holds. Head unchanged. | `cases::revert_of_revert_conflicting_invalidate_is_revert_conflict` and `cases::revert_of_revert_duplicate_keyed_start_is_revert_conflict` |
| Line 161. F2, F3, F4, and F5 conformance, including the property test and the reproducibility test, pass on SQLite. | `cargo test` |

`revert_invalidate_restores_open_range`, `revert_of_revert_of_invalidate_reapplies_invalidate`, `revert_keyed_later_start_drops_abutment`, `revert_keyed_rebuild_recomputes_abutment`, `revert_of_revert_conflicting_invalidate_is_revert_conflict`, and `revert_of_revert_duplicate_keyed_start_is_revert_conflict` lock the rebuild walks the PRD's replay sentence and the 2026-12-09 decision depend on. The assertion detail for every name is the table below.

| Criterion | Components | Test |
| --- | --- | --- |
| Revert an earlier assert in the same world. Recall at the fact's position no longer returns it. History still contains the assert and the revert. The call returns the revert's seq. | `inactive_seqs` (target active). Log insert, pair delete, `replay_pair`, fact inserts, `UPSERT_WORLD`. Existing `history_in`. | `cases::revert_assert_hides_fact_and_keeps_history::<H>`. Unkeyed assert at `[1]`, payload `trust`, fact 1. Revert seq 1 returns seq 2. Recall at `[1]` is empty. History length 2. Entry 0 is `Assert`, `target_seq` `None`, `at` `[1]`, payload `trust`. Entry 1 is `Revert`, `target_seq` `Some(1)`, `at` `[1]`, empty payload, key `None`, observer `rand`, subject `moiraine`, timeline `main`, `recorded_at` inside a before/after window. History `as_of_seq` is 2. Worlds probe is 1. |
| Revert an active revert. The original assert is visible again. | The new row copies the pair from the revert row. `inactive_seqs` marks that revert inactive, so the assert is applied. | `cases::revert_of_revert_restores_assert::<H>`. After the case above, revert seq 2 returns seq 3. Recall at `[1]` returns fact 1 with payload `trust` and `valid_to` `None`. History length 3. Entry 2 is `Revert`, `target_seq` `Some(2)`, and the same observer, subject, key, and `at` as entry 1. |
| A seq with no entry in that world, including a seq that exists only in another world. `revert_target_missing`. Log head unchanged. (Q2, Q3) | Lookup misses. Rollback before insert. | `cases::revert_missing_target_leaves_log_unchanged::<H>`. Revert seq 1 in an empty world returns `RevertTargetMissing` with `code()` `revert_target_missing` and worlds probe 0. Assert in `wheel-of-time` (seq 1). Revert that seq in world `other` returns `RevertTargetMissing`, the other world's probe is 0, and the first world's head stays 1. Revert seq 0 and seq 99 return `RevertTargetMissing` with head 1 and history length 1. |
| An assert that already has an active revert. `revert_target_inactive`. Log head unchanged. (Q2, Q3) | `inactive_seqs` includes the assert. Rollback before insert. | `cases::revert_inactive_target_leaves_log_unchanged::<H>`. Assert, revert it (seq 2), revert the assert seq again. `Err(PalaceError::RevertTargetInactive)` with `code()` `revert_target_inactive`. Head, history length, and the empty recall stay as they were after seq 2. |
| Invalidate a fact that was reverted and not restored. `fact_not_found`. Log head unchanged. (Q1) | The rebuild left no `facts` row. F4's `plan_invalidate(None)`. | `cases::invalidate_reverted_fact_is_fact_not_found::<H>`. Assert, revert, invalidate that fact id. `FactNotFound` with `code()` `fact_not_found`. History length stays 2. Recall stays empty. |
| Assert at `[1]`, invalidate at `[5]`, revert the assert. The call succeeds. Recall at `[1]` is empty. History contains the assert, the invalidate, and the revert. (Q2) | Replay skips the assert. The active invalidate finds no fact and has no effect. | `cases::revert_assert_keeps_later_invalidate_in_history::<H>`. Seq 1 assert, seq 2 invalidate at `[5]`, seq 3 revert of seq 1. Recall at `[1]` is empty. History length 3. The invalidate still has `at` `[5]` and `target_seq` `Some(1)`. The revert has `target_seq` `Some(1)`. |
| Revert that revert. Recall at `[1]` returns the fact. Recall at `[5]` does not. The fact is held again and ended at the invalidate's `at`. (Q2) | The revert of the revert restores the assert. `plan_invalidate` then sets `valid_to` to `[5]`. | `cases::revert_of_revert_reapplies_invalidate::<H>`. Continues the previous setup. Revert seq 3 returns seq 4. Recall at `[1]` returns fact 1 with `valid_to` `Some([5])` and the original payload. Recall at `[5]` is empty. History length 4. |
| Revert an active invalidate. The fact's earlier range is restored. (Q2 assumption: any active entry may be reverted, not only an assert.) | Replay skips the invalidate. The assert stays active with the `valid_to` earlier entries produced. | `cases::revert_invalidate_restores_open_range::<H>`. Unkeyed assert at `[1]`, invalidate at `[5]`, revert the invalidate. Recall at `[1]` and at `[5]` return the fact with `valid_to` `None`. History contains the invalidate and the revert of its seq. The revert's `at` is `[5]`, copied from the invalidate. |
| Revert that revert of the invalidate. The invalidate applies again. The fact ends at the invalidate's `at`. | `inactive_seqs` marks only the outer revert. `plan_invalidate` sets `valid_to` from the invalidate entry. | `cases::revert_of_revert_of_invalidate_reapplies_invalidate::<H>`. Unkeyed assert at `[1]` (seq 1), invalidate at `[5]` (seq 2), revert seq 2 (seq 3), revert seq 3 (seq 4). After seq 3, recall at `[1]` and at `[5]` return the fact with `valid_to` `None`. After seq 4, recall at `[1]` returns it with `valid_to` `Some([5])` and the original payload. Recall at `[5]` is empty. History length 4. Entry 3 is `Revert`, `target_seq` `Some(3)`, `at` `[5]`, key `None`, empty payload, observer `rand`, subject `moiraine`. |
| A later keyed start that a new fact abutted is reverted. The remaining fact's `valid_to` is open. (Q7 through replay.) | Delete the pair, `plan_keyed_assert` on the remaining fact, insert that plan. | `cases::revert_keyed_later_start_drops_abutment::<H>`. Key `trust` at `[9]`, then at `[5]` with `valid_to` `Some([9])`. Revert the `[9]` fact. Recall at `[5]` and at `[9]` returns the `[5]` fact with `valid_to` `None`. The reverted `[9]` fact is absent. An open range is held at every position at or after `[5]`. |
| A rebuild recomputes keyed `valid_to` from the remaining active entries. A reverted middle start retargets the previous fact. A reverted invalidate before a later assert closes the restored fact at that later start. | One pair delete. `plan_keyed_assert` sees only facts this replay already emitted for that key. | `cases::revert_keyed_rebuild_recomputes_abutment::<H>`. Key `trust`: assert `[1]`, assert `[9]`, assert `[5]`, revert the `[5]` assert. Recall at `[1]` and at `[5]` return the `[1]` fact with `valid_to` `Some([9])`. Recall at `[9]` returns the `[9]` fact with `valid_to` `None`. Key `oath`, same pair: assert `[1]`, invalidate at `[5]`, assert `[7]`. Before the revert, recall at `[5]` is empty and recall at `[7]` returns the later fact. Revert the invalidate. Recall at `[1]`, `[5]`, and `[6]` return the `[1]` fact with `valid_to` `Some([7])`. Recall at `[7]` returns the later fact with `valid_to` `None`. |
| Revert of a revert restores an invalidate whose later active invalidate is then outside the restored range. `revert_conflict`. Head unchanged. Recall still sees the fact ended by the later invalidate. (Q2 Amended 2026-12-09, Q3) | Trial `replay_pair` including the candidate. `plan_invalidate` rejects. `ReplayError::Conflict` maps to `PalaceError::RevertConflict`. Rollback before insert. | `cases::revert_of_revert_conflicting_invalidate_is_revert_conflict::<H>`. Assert A at `[1]` (seq 1). Invalidate at `[5]` (seq 2). Revert the invalidate (seq 3). Invalidate at `[7]` (seq 4). Revert seq 3 returns `Err(PalaceError::RevertConflict)` with `code()` `revert_conflict` and display "revert conflicts with later entries". Head stays 4. History length stays 4. Recall at `[6]` returns A with `valid_to` `[7]`. |
| Revert of a revert restores a keyed assert whose start another active keyed assert already holds. `revert_conflict`. Head unchanged. Recall still returns the later assert. (Q2 Amended 2026-12-09, Q3) | Trial `replay_pair` including the candidate. `plan_keyed_assert` returns `DuplicateStart`. `ReplayError::Conflict` maps to `PalaceError::RevertConflict`. Rollback before insert. | `cases::revert_of_revert_duplicate_keyed_start_is_revert_conflict::<H>`. Keyed assert A at `[5]` (seq 1). Revert A (seq 2). Keyed assert B at `[5]` (seq 3) succeeds. Revert seq 2 returns `Err(PalaceError::RevertConflict)` with `code()` `revert_conflict`. Head stays 3. History length stays 3. Recall at `[5]` returns B. |
| Writes and a revert after sequence N. Recall and `recall_all` with `as_of_seq` N apply entries up to N and reverts recorded up to N. A fact reverted after N is still visible. | Caller passes `seq <= N`. `replay_pair` does not see the later revert. `recall_all` groups the observer's rows and replays each subject. | `cases::recall_as_of_ignores_later_writes_and_reverts::<H>`. Unkeyed assert A at `[1]` (seq 1), unkeyed assert B at `[1]` (seq 2), revert A (seq 3). Current recall at `[1]` returns B only, `as_of_seq` 3. Recall and `recall_all` with `Some(1)` return A only, result `as_of_seq` 1. |
| `as_of_seq` 0. Memories empty. | The `Some(0)` arm returns before the facts query and the log query. | `cases::recall_as_of_zero_is_empty::<H>`. After an assert, recall with `Some(0)` returns no memories and `as_of_seq` 0. The worlds probe stays 1. `recall_all` with `Some(0)` does the same. An empty world with `Some(0)` returns `as_of_seq` 0 and worlds probe 0. |
| `as_of_seq` greater than the head. `seq_out_of_range`. Writes nothing. (Q3) | Compare `n` with `head` as `u64` before any facts or log read. | `cases::recall_as_of_past_head_is_seq_out_of_range::<H>`. After one assert, recall and `recall_all` with `Some(2)` return `SeqOutOfRange` with `code()` `seq_out_of_range`. Head and worlds probe stay 1. An empty world with `Some(1)` returns `SeqOutOfRange` and worlds probe 0. |
| A recorded `as_of_seq`, after later asserts, invalidates, and reverts, returns a structured result equal to the original, and the suite's canonical bytes match. Field order is the PRD's order. `earlier` is present only when the `Option` is `Some`. | First call omits `as_of_seq` and reads `facts`. Later writes move the head. The second call replays. `canonical::encode_recall` writes the bytes. | `cases::recall_as_of_canonical_bytes_match_after_later_writes::<H>`. Keyed asserts at `[1]`, `[3]`, and `[5]`, payloads `a`, `b`, and `c`. Recall at `[5]` with `with_previous` true and `as_of_seq` omitted. Record the result and its bytes. Also record `with_previous` false. Then an unkeyed assert, an invalidate of the `[5]` fact at `[9]`, and a revert of the `[1]` assert. Recall with the recorded seq and `with_previous` true equals the first result, including `previous`, `earlier`, and `as_of_seq`, and the bytes match. The false flag matches as well, with `earlier` absent. |
| A facts-only payload edit is visible to current-state recall and hidden from an older `as_of_seq`. | `None` and `Some(head)` use `RECALL_QUERY`. `Some(n)` with `n < head` uses the log payload on the assert entry. The overwrite probe does not touch `log`. | `cases::current_recall_sees_facts_payload_historical_sees_log::<H>`. Assert payload `p` (seq 1), second unkeyed assert so the head is 2. `overwrite_fact_payload` sets fact 1 to `q`. Recall omitted and recall `Some(2)` return `q` for fact 1. Recall `Some(1)` returns `p`. History entry 0 still has payload `p`. |
| An assert reverted and then restored. Invalidate inside the restored range succeeds. Recall at and after that position no longer returns the fact. (Q1, Q2) | Restore puts the `facts` row back. The incremental invalidate takes F4's `Ok` path. | `cases::restored_fact_invalidate_ends_range::<H>`. Unkeyed assert at `[1]`, revert, revert the revert, invalidate at `[5]` returns a new seq. Recall at `[1]` returns the fact with `valid_to` `Some([5])`. Recall at `[5]` and at `[6]` is empty. |
| Generated `assert`, `invalidate`, and `revert`, including calls Q1, Q2, and Q7 reject, `revert_conflict`, an invalidate whose assert is later reverted, and a revert-then-restore followed by a new invalidate. An independent checker matches every `facts` row. Rejected calls, including `revert_conflict`, leave the head unchanged. (Q1, Q2, Q7, Q2 Amended 2026-12-09, Q3) | `TestRunner` with 64 cases. Suffix steps 1–19. The checker's own trial rebuild predicts `RevertConflict`. `probe_fact_rows`. | `cases::replay_matches_facts_property::<H>` |
| Codec fixture. `earlier` absent and `earlier` empty encode differently. A fact carries `value` and no nested chain. | `canonical.rs` | `canonical::tests`. The hex fixture above, plus the `Some(empty)` ending `0100000000`. |
| `inactive_seqs` and `replay_pair`. A revert hides its target until that revert is reverted. An invalidate of an inactive assert has no effect until the assert is restored. Reverting a revert of an invalidate leaves only that outer revert inactive and ends the fact at the invalidate's `at`. Keyed abutment follows `plan_keyed_assert` on facts this replay already emitted: dropping a later start, retargeting a middle start, and reclosing across a reverted invalidate. A slice that omits a later revert still shows the fact. A revert whose target is missing from the slice is `ReplayError::Unavailable`. An illegal invalidate range (`plan_invalidate` returns `Err`) and a duplicate keyed start (`DuplicateStart`) are `ReplayError::Conflict`, not domain errors and not `StoreUnavailable`. The two-facts-held branch is `ReplayError::Unavailable`. A target that is already inactive is not an error. | `replay.rs` | `replay::tests` |
| `previous_id` is the nearest earlier start, ignores `valid_to`, and breaks a tie by the greater id. | `chain.rs` | `chain::tests` |
| F2, F3, and F4 conformance, including the `facts_lookup` explain test and schema version 2, still pass. F5 cases pass on SQLite. | Existing suites. No schema bump. New request literals set `as_of_seq: None`. | `cargo test` |

## Sequencing

F6 implements `Backend` for Postgres, including `revert`, `fact_rows`, and `overwrite_fact_payload`, and registers the same `cases` functions. The property test and the reproducibility test are those functions, not SQLite-only tests. Postgres serializes the world with `SELECT ... FOR UPDATE` on the world's `worlds` row, then does the same validate, log insert, pair delete, `replay_pair`, fact insert, and head update in that transaction. Postgres maps `ReplayError` the same way: `Conflict` on `revert` is `RevertConflict`, `Unavailable` on `revert` is `StoreUnavailable`, and both replay errors on a historical read are `StoreUnavailable`. Historical recall loads the same columns and calls `replay_pair`, `held_at`, `previous_id`, and `earlier_for`. Current-state recall stays the indexed facts query. F6 adds no column and no schema version. Subject order on the current-state query has to agree with Rust byte order for the shared cases. The conformance file stays free of `rusqlite`.

F7 exports a revert as a log entry: `op` `revert`, `target_seq`, empty payload as base64, `at` as an integer list, and the copied `observer`, `subject`, `key`, `timeline`, and `recorded_at`. The document still omits `facts`. Import rebuilds facts by replay and has to keep the pair columns on each revert row, because activity is computed from the pair stored on the row. The canonical recall codec is not the export format.

F8's binding exposes `revert` and `recall` / `recall_all` with `as_of_seq`. `revert_target_missing`, `revert_target_inactive`, and `seq_out_of_range` are already in Q3's Elixir code set. The amended Q3 adds `revert_conflict` to that set, with display "revert conflicts with later entries". The hidden probes stay off the binding.

F10's current-state recall benchmark omits `as_of_seq` (`None`), so it keeps the indexed `facts` lookup and does not replay.
