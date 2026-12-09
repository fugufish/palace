# QA Plan: Revert and reproducible reads
**Status:** Approved
**Feature:** F5 Revert and reproducible reads (#9)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8

## Scope

Plan covers all fifteen F5 acceptance criteria plus the architecture's replay-module, `previous_id`, keyed-abutment, and canonical-codec tests. F5 is a library API feature with no UI; the architecture records `User-visible: no`, so **no scenario is user-facing and no Sign-off readiness section applies**. Automated scenarios are SQLite conformance cases and crate unit tests run by `cargo test`. No external services, seed data, accounts, flags, or reset step are required.

Per the PRD's Q2 amendment and Q3 (2026-12-09), revert now returns `revert_conflict`, and appends nothing, when restoring an entry via a revert of a revert would conflict with later writes — an active invalidate whose fact is no longer held at its `at`, or two active keyed asserts with the same start. S23 and S24 cover the two conflict shapes; S14's property test and model checker, and the `palace_error_codes_match_q3` error-code test, gain `revert_conflict` alongside the existing Q3 codes.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | Reverting an earlier assert removes the fact from recall at its position, keeps the assert and the new revert entry in history, and returns the revert entry's seq. | F5 AC1 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_assert_hides_fact_and_keeps_history`; `cargo test -p palace --test conformance revert_assert_hides_fact_and_keeps_history` |
| S2 | Reverting an active revert makes the original assert visible to recall again. | F5 AC2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_of_revert_restores_assert`; `cargo test -p palace --test conformance revert_of_revert_restores_assert` |
| S3 | A seq with no entry in that world, including a seq that exists only in another world, returns `revert_target_missing` and leaves the log head and worlds row unchanged. | F5 AC3 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_missing_target_leaves_log_unchanged`; `cargo test -p palace --test conformance revert_missing_target_leaves_log_unchanged` |
| S4 | Reverting an assert that already has an active revert returns `revert_target_inactive` and leaves the head, history, and recall unchanged. | F5 AC4 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_inactive_target_leaves_log_unchanged`; `cargo test -p palace --test conformance revert_inactive_target_leaves_log_unchanged` |
| S5 | Invalidating a fact that was reverted and not restored returns `fact_not_found` and leaves the head and history unchanged. | F5 AC5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `invalidate_reverted_fact_is_fact_not_found`; `cargo test -p palace --test conformance invalidate_reverted_fact_is_fact_not_found` |
| S6 | With an assert at `[1]` and an invalidate at `[5]`, reverting the assert succeeds, recall at `[1]` returns no fact, and history contains the assert, the invalidate, and the revert. | F5 AC6 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_assert_keeps_later_invalidate_in_history`; `cargo test -p palace --test conformance revert_assert_keeps_later_invalidate_in_history` |
| S7 | Reverting that revert restores the fact ended at the invalidate's `at`: recall at `[1]` returns it with `valid_to` `[5]`, recall at `[5]` does not. | F5 AC7 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_of_revert_reapplies_invalidate`; `cargo test -p palace --test conformance revert_of_revert_reapplies_invalidate` |
| S8 | After writes and a revert past sequence N, recall and `recall_all` with `as_of_seq` N apply only entries and reverts up to N, so a fact reverted after N is still visible. | F5 AC8 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_as_of_ignores_later_writes_and_reverts`; `cargo test -p palace --test conformance recall_as_of_ignores_later_writes_and_reverts` |
| S9 | `as_of_seq` 0 returns no memories and result `as_of_seq` 0 for a populated or empty world, and creates no worlds row. | F5 AC9 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_as_of_zero_is_empty`; `cargo test -p palace --test conformance recall_as_of_zero_is_empty` |
| S10 | `as_of_seq` greater than the log head returns `seq_out_of_range` from `recall` and `recall_all`, writes nothing, and creates no worlds row. | F5 AC10 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_as_of_past_head_is_seq_out_of_range`; `cargo test -p palace --test conformance recall_as_of_past_head_is_seq_out_of_range` |
| S11 | A recorded `as_of_seq` replays the same structured result after later asserts, invalidates, and reverts, and the suite's canonical encoding of the two results is byte-identical under the PRD's fixed field order. | F5 AC11 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_as_of_canonical_bytes_match_after_later_writes`; `cargo test -p palace --test conformance recall_as_of_canonical_bytes_match_after_later_writes` |
| S12 | A facts-only payload edit is returned by current-state recall and by recall at the current head, while recall with an older `as_of_seq` returns the payload from the log. | F5 AC12 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `current_recall_sees_facts_payload_historical_sees_log`; `cargo test -p palace --test conformance current_recall_sees_facts_payload_historical_sees_log` |
| S13 | An assert reverted and then restored can be invalidated inside its held range; recall at and after that position no longer returns it. | F5 AC13 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `restored_fact_invalidate_ends_range`; `cargo test -p palace --test conformance restored_fact_invalidate_ends_range` |
| S14 | A generated sequence of `assert`, `invalidate`, and `revert`, including Q1/Q2/Q7 rejects, an invalidate whose assert is later reverted, a revert-then-restore followed by a new invalidate, and a revert of a revert that conflicts with a later write (rejected as `revert_conflict`), matches an independent replay checker row-for-row and leaves the head unchanged on every rejection. | F5 AC14 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `replay_matches_facts_property`; `cargo test -p palace --test conformance replay_matches_facts_property` |
| S15 | The F2, F3, F4, and F5 SQLite conformance suites, including the property test and the reproducibility test, all pass under the repository test command. | F5 AC15 | automated | n | `crates/palace/tests/conformance/sqlite.rs` :: `conformance_suite`; `cargo test` |
| S16 | Reverting a revert of an invalidate leaves only the outer revert inactive, so the invalidate applies again and the fact ends at the invalidate's `at`. | F5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_of_revert_of_invalidate_reapplies_invalidate`; `cargo test -p palace --test conformance revert_of_revert_of_invalidate_reapplies_invalidate` |
| S17 | Reverting an active invalidate restores the fact's earlier open range, so recall at both `[1]` and `[5]` returns the fact with `valid_to` `None`. | F5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_invalidate_restores_open_range`; `cargo test -p palace --test conformance revert_invalidate_restores_open_range` |
| S18 | Reverting a later keyed start recomputes the remaining fact's `valid_to` as open instead of leaving the old abutment behind. | F5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_keyed_later_start_drops_abutment`; `cargo test -p palace --test conformance revert_keyed_later_start_drops_abutment` |
| S19 | A keyed rebuild recomputes abutment from the facts the replay emitted: reverting a middle start retargets the previous fact onto the next remaining start, and reverting an invalidate before a later assert recloses the restored fact at that later start. | F5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_keyed_rebuild_recomputes_abutment`; `cargo test -p palace --test conformance revert_keyed_rebuild_recomputes_abutment` |
| S20 | The canonical encoder emits the fixed big-endian layout and matches the hex fixture, so `earlier: None` and `earlier: Some(empty)` differ and a fact carries no nested chain. | F5 | automated | n | `crates/palace/tests/conformance/canonical.rs` :: `canonical::tests`; `cargo test -p palace canonical::tests` |
| S21 | `inactive_seqs` and `replay_pair` honor reverts newest-first, skip an inactive revert without marking its target, apply an invalidate only to an active assert, redrive keyed abutment, and reject corrupt slices as `StoreUnavailable` rather than domain errors. | F5 | automated | n | `crates/palace/src/replay.rs` :: `replay::tests`; `cargo test -p palace replay::tests` |
| S22 | `previous_id` returns the nearest earlier start, ignores `valid_to`, and breaks a tie by the greater id for the historical recall path. | F5 | automated | n | `crates/palace/src/chain.rs` :: `previous_id` unit tests; `cargo test -p palace previous_id` |
| S23 | Assert A at `[1]`, invalidate at `[5]`, revert the invalidate, invalidate at `[7]`, then revert the revert: the restore would conflict with the active invalidate at `[7]` since A is no longer held at `[5]`, so the call returns `revert_conflict`, the head is unchanged, and recall at `[6]` still returns A with `valid_to` `[7]`. | F5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_of_revert_conflicting_invalidate_is_revert_conflict`; `cargo test -p palace --test conformance revert_of_revert_conflicting_invalidate_is_revert_conflict` |
| S24 | Keyed assert A at `[5]`, revert A, keyed assert B at `[5]` on the same key, then revert the revert of A: restoring A would duplicate B's active keyed start at `[5]`, so the call returns `revert_conflict`, the head is unchanged, and recall at `[5]` still returns B. | F5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `revert_of_revert_duplicate_keyed_start_is_revert_conflict`; `cargo test -p palace --test conformance revert_of_revert_duplicate_keyed_start_is_revert_conflict` |

### Seed data and fixtures

No external seed data is needed. Each conformance case opens an isolated temporary SQLite store through `Harness` and writes its own asserts, invalidates, and reverts; unit tests construct log entries, facts, and replayed slots in memory. The canonical codec fixture is a fixed hex string in `canonical.rs`.

### Accounts

None.

### Flags and config

Use default features and plain `cargo test`. Do not set `PALACE_TEST_POSTGRES_URL`; the F5 acceptance suite runs on SQLite without extra flags. `proptest` is a dev-dependency, so the property test runs without a feature flag.

### Services

No external services or ports are required.

### Stubs and reset

No service stubs are required. Each conformance test owns and removes its temporary database. Unit tests use in-memory values, and the facts-overwrite probe touches only that test's temporary store.

### Setup command

```sh
cargo test
```

## Coverage map (criterion -> scenarios)

| Acceptance criterion | Scenarios |
| --- | --- |
| F5 AC1: Revert an earlier assert; recall hides it, history keeps it, returns the new seq | S1 |
| F5 AC2: Revert an active revert restores the original assert | S2 |
| F5 AC3: A missing or other-world seq returns `revert_target_missing` without advancing the log | S3 |
| F5 AC4: An already-reverted assert returns `revert_target_inactive` without advancing the log | S4 |
| F5 AC5: Invalidating a reverted, unrestored fact returns `fact_not_found` | S5 |
| F5 AC6: Reverting an assert with a later invalidate succeeds; recall is empty; history keeps all three entries | S6 |
| F5 AC7: Reverting that revert reapplies the invalidate; the fact is held and ended at the invalidate's `at` | S7 |
| F5 AC8: `as_of_seq` N applies only entries and reverts up to N for `recall` and `recall_all` | S8 |
| F5 AC9: `as_of_seq` 0 returns empty memories | S9 |
| F5 AC10: `as_of_seq` past the head returns `seq_out_of_range` and writes nothing | S10 |
| F5 AC11: Reproducibility — structured result equal and canonical bytes identical after later writes | S11 |
| F5 AC12: Facts-only tamper is visible to current-state recall and hidden from an older `as_of_seq` | S12 |
| F5 AC13: Invalidate after revert-then-restore ends the range | S13 |
| F5 AC14: Property test matches an independent checker and rejected calls leave the head unchanged | S14 |
| F5 AC15: F2/F3/F4/F5 SQLite conformance, including property and reproducibility tests, pass | S15 |

## Risk areas

- **Revert of a revert of an invalidate.** Replay must walk reverts newest-first and skip a revert whose own seq is already inactive without marking its target. If the inner revert is also marked inactive, the invalidate never reapplies and the fact is rebuilt open after the caller restored it. S16 and S21 lock this; S17 locks the single revert of an invalidate.
- **Keyed abutment recomputation on a rebuild.** A revert deletes and replays the whole pair, so `valid_to` must come from `plan_keyed_assert` over the facts this replay has already emitted, not from the deleted cache. Dropping a later start must leave the earlier fact open, and a reverted middle start must retarget onto the next remaining start. S18, S19, and S21 cover this.
- **Drift between the head (facts) path and the historical (replay) path.** `None` and `Some(head)` read `facts` (including the SQL `previous` subselect), while a strictly older `as_of_seq` replays the log and uses `previous_id`/`earlier_for`. The two paths can disagree after a partial edit or a codec change. S11 compares a facts-path result with a later replay of that same seq; S12 pins the facts-versus-log payload split; S20 pins the encoder layout; S22 pins historical `previous`.
- **Activity is computed from the target row's pair.** A revert copies `observer`, `subject`, `key`, and `at` from its target, so a revert of a revert stays on one pair. A row stored on a different pair would make `inactive_seqs` blind to it; S2 and S16 exercise the copied-pair chain.
- **Committed log errors must map to `StoreUnavailable`, not domain errors.** A rebuild that hits a stored `plan_invalidate`/`plan_keyed_assert` rejection is a corrupt log, not a caller mistake. Returning `invalidate_out_of_range`, `duplicate_start`, or `fact_not_found` from `revert` would misreport. S21 asserts the `StoreUnavailable` mapping.
- **Rejected calls must not move the head or create a worlds row.** S3, S4, S5, and S10 all check head and worlds-probe stability, including for a world that never had a successful write.
- **The property checker must not share an implementation with the writer.** A checker that calls `replay_pair` or a copy of it can pass with the same bug. S14 must use the independent slot-map checker in `model_check.rs`, and the sixty-four-trial budget must keep every Q1/Q2/Q7 path via the fixed suffix.
- **The canonical layout is not F7's export.** The recall codec is a test-only big-endian oracle; F7's JSON log is a different byte string. S20's hex fixture stops the encoder from merely being self-consistent.
- **F2/F3/F4 regression coverage guards unchanged behavior.** F5 adds a request field, no schema migration, and keeps `RECALL_QUERY`/`RECALL_ALL_QUERY` byte-for-byte. S15 confirms the existing suites, the `facts_lookup` explain test, and schema version 2 still pass.
- **A replay conflict during revert must be told apart from a corrupt log.** A revert of a revert that would restore an entry into an active invalidate-at or a duplicate keyed start is a legitimate conflict and must return `revert_conflict`, not `StoreUnavailable`; only a rejection from the committed log itself (plan_invalidate/plan_keyed_assert on a stored entry) is corrupt-log `StoreUnavailable`. S21 pins the `StoreUnavailable` mapping for a corrupt log; S23 and S24 pin `revert_conflict` for a conflicting restore, and S14's property test must keep the two distinguishable across generated sequences.
