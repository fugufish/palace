# QA Plan: Invalidate and earlier memories
**Status:** Approved
**Feature:** F4 Invalidate and earlier memories (#8)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8

## Scope

Plan covers all ten F4 acceptance criteria and the architecture's pure-Rust planner and chain unit tests. F4 is a library API feature with no UI; **no scenario is user-facing**. Automated scenarios use SQLite conformance cases and unit tests. No external services are required.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | Invalidating an open fact at a later position ends its half-open range, preserves the assert and appends the invalidate history entry, and returns the new seq. | F4 AC1 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `invalidate_open_fact_ends_range_and_appends_history`; `cargo test -p palace --test conformance invalidate_open_fact_ends_range_and_appends_history` |
| S2 | Invalidating an already ended fact strictly inside its held range shortens `valid_to` while preserving both invalidate entries. | F4 AC2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `invalidate_shortens_end_and_keeps_both_entries`; `cargo test -p palace --test conformance invalidate_shortens_end_and_keeps_both_entries` |
| S3 | An invalidate at or outside either held-range boundary returns `invalidate_out_of_range` and leaves the log head and fact unchanged. | F4 AC3 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `invalidate_out_of_range_leaves_log_unchanged`; `cargo test -p palace --test conformance invalidate_out_of_range_leaves_log_unchanged` |
| S4 | A missing id, another world's fact id, or a non-assert seq returns `fact_not_found` without advancing the relevant world's log. | F4 AC4 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `invalidate_non_assert_leaves_log_unchanged`; `cargo test -p palace --test conformance invalidate_non_assert_leaves_log_unchanged` |
| S5 | For keyed starts `[1]`, `[3]`, `[5]`, recall at `[5]` with `with_previous` returns the `[3]` id as `previous` and earlier fact values `[3]`, `[1]` nearest-first without nested chains. | F4 AC5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_with_previous_earlier_is_nearest_first`; `cargo test -p palace --test conformance recall_with_previous_earlier_is_nearest_first` |
| S6 | A keyed fact invalidated at `[3]` remains the previous and earlier fact for a later `[5]` start across the `[3, 5]` gap. | F4 AC6 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_with_previous_crosses_gap`; `cargo test -p palace --test conformance recall_with_previous_crosses_gap` |
| S7 | Unkeyed recalled memories have `previous: None` and, when requested, `earlier: Some(empty)`. | F4 AC7 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_with_previous_unkeyed_earlier_is_empty`; `cargo test -p palace --test conformance recall_with_previous_unkeyed_earlier_is_empty` |
| S8 | A fact starting after the query position appears neither in recalled memories nor in any earlier list. | F4 AC8 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_with_previous_hides_later_starts`; `cargo test -p palace --test conformance recall_with_previous_hides_later_starts` |
| S9 | Recall without `with_previous` retains the nearest `previous` link and omits `earlier`; `recall_all` also returns `earlier: None`. | F4 AC9 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_without_with_previous_omits_earlier`; `cargo test -p palace --test conformance recall_without_with_previous_omits_earlier` |
| S10 | F2, F3, and F4 conformance cases all pass on SQLite under the repository test command. | F4 AC10 | automated | n | `crates/palace/tests/conformance/sqlite.rs` :: `conformance_suite`; `cargo test` |
| S11 | Invalidate range planning distinguishes a missing target from an invalid range, accepts open and still-held ended ranges, and follows position ordering including negative and prefix components. | F4 | automated | n | `crates/palace/src/invalidate.rs` :: `plan_invalidate` unit tests; `cargo test -p palace plan_invalidate` |
| S12 | Earlier-chain construction orders nearest-first, excludes the held fact and starts after `at`, and retains ended facts across gaps. | F4 | automated | n | `crates/palace/src/chain.rs` :: `earlier_for` unit tests; `cargo test -p palace earlier_for` |
| S13 | Position byte ordering agrees between Rust range validation, stored `valid_to`, and recall at boundary positions. | F4 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `invalidate_follows_position_order`; `cargo test -p palace --test conformance invalidate_follows_position_order` |

### Seed data and fixtures

No external seed data is needed. Each conformance case creates an isolated temporary SQLite store through `Harness` and inserts its own facts. Unit tests construct ranges or facts in memory.

### Accounts

None.

### Flags and config

Use default features and plain `cargo test`. Do not set `PALACE_TEST_POSTGRES_URL`; this feature's acceptance suite runs on SQLite without extra flags.

### Services

No external services or ports are required.

### Stubs and reset

No service stubs are required. Each conformance test owns and removes its temporary database. Unit tests use in-memory values.

### Setup command

```sh
cargo test
```

## Coverage map (criterion -> scenarios)

| Acceptance criterion | Scenarios |
| --- | --- |
| F4 AC1: Invalidating an open fact ends its range and appends history | S1 |
| F4 AC2: A second invalidate shortens an existing end and retains both entries | S2 |
| F4 AC3: Out-of-range positions return `invalidate_out_of_range` without changing the log | S3 |
| F4 AC4: A non-assert target returns `fact_not_found` without changing the log | S4 |
| F4 AC5: `earlier` is nearest-first fact values for keyed starts | S5 |
| F4 AC6: `previous` and `earlier` cross a gap left by invalidation | S6 |
| F4 AC7: Unkeyed memories have no previous link and an empty requested chain | S7 |
| F4 AC8: Later facts are hidden from memories and earlier lists | S8 |
| F4 AC9: Omitting the flag omits earlier; `recall_all` returns `earlier: None` | S9 |
| F4 AC10: F2/F3/F4 SQLite conformance passes | S10 |

## Risk areas

- `earlier: None` means the caller did not request a chain; `Some(empty)` means a chain was requested but has no earlier facts. Tests must preserve this distinction, including for unkeyed memories and `recall_all`.
- The invalidate history row must store an empty payload blob, not SQL `NULL`; history decodes payload as `Vec<u8>` and a NULL value can make the successful operation unreadable.
- Position comparison depends on encoded byte order. Negative components and prefix positions must agree across the Rust planner, stored `valid_to`, and SQLite recall.
- A rejected invalidate must leave both `worlds.head_seq` and the worlds row unchanged, in addition to preserving history and the fact range.
- `recall_all` has no `with_previous` request flag and must keep `earlier: None` while retaining its existing `previous` behavior.
- F2/F3 regression coverage guards the unchanged schema version and existing indexed recall behavior while F4 adds reads and writes.
