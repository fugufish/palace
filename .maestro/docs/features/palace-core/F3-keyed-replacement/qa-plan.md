# QA Plan: Keyed replacement
**Status:** Approved
**Feature:** F3 Keyed replacement (#7)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@ce6292825f1b2b3c6110cb85861aa01691e808d4

## Scope

Plan covers the eight F3 acceptance criteria, plus architecture acceptance coverage for position ordering, same-slot concurrent starts, schema migration, and unkeyed-path regression. Run the automated scenarios with `cargo test` at the repository root; F3 requires no `PALACE_TEST_POSTGRES_URL`. There is no UI sign-off because F3 is a library-only change.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | Asserting into a keyed slot between a held fact and a later fact ends the held range at `at`, ends the new range at the later start, leaves the later fact unchanged, and produces no overlap. | F3 AC1 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `keyed_assert_closes_held_and_abuts_later::<H>` |
| S2 | Asserting before the only fact creates a `[5, 9)` range, leaves the `[9]` fact held at 9, and recall at 5 returns only the new fact. | F3 AC2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `keyed_assert_before_only_fact::<H>` |
| S3 | A keyed assert at an existing `valid_from` returns `duplicate_start` without changing the log head or existing fact; a later distinct start succeeds. | F3 AC3 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `keyed_duplicate_start_leaves_log_unchanged::<H>` |
| S4 | Current recall sets each keyed memory's `previous` to the nearest fact in that slot with an earlier `valid_from`, or null when none exists; unkeyed memories retain null. | F3 AC4 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `keyed_recall_previous_is_nearest_earlier_start::<H>` |
| S5 | Concurrent asserts through two handles into the same world both succeed and every assert is stored. | F3 AC5 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `concurrent_asserts_both_succeed::<H>` |
| S6 | Concurrent successful asserts produce contiguous sequence numbers beginning at 1. | F3 AC6 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `concurrent_asserts_seqs_are_contiguous::<H>` |
| S7 | Each concurrent assert's fact id equals its sequence number, and recall exposes the same ids. | F3 AC7 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `concurrent_asserts_fact_id_equals_seq::<H>` |
| S8 | The F2 and F3 conformance cases pass against SQLite under the repository test command. | F3 AC8 | automated | n | `cargo test` :: SQLite conformance suite instantiated for `Sqlite` |
| S9 | Replacement and abutment follow lexicographic position ordering, including negative components and prefix positions. | F3 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `keyed_replacement_follows_position_order::<H>` |
| S10 | Concurrent asserts of the same slot at the same start yield one success and one `duplicate_start`, without advancing the log beyond the winner. | F3 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `concurrent_same_slot_start_returns_duplicate_start::<H>` |
| S11 | A fresh SQLite open and a version-1 store reach schema version 2 with the slot-start index; the version-1 fact row survives migration. | F3 | automated | n | `crates/palace/src/sqlite/schema.rs` :: `slot_index_exists_on_fresh_open`; `upgrades_version_1_store_adding_slot_index` |
| S12 | The partial unique index rejects duplicate keyed starts for one slot while allowing two unkeyed rows at the same `valid_from`. | F3 | automated | n | `crates/palace/src/sqlite/schema.rs` :: `facts_slot_start_is_unique_for_keyed_starts_only` |
| S13 | Keyed replacement does not close or hide overlapping unkeyed facts, and unkeyed recall still returns the original payload and fields. | F3 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `keyed_assert_closes_held_and_abuts_later::<H>` (unkeyed overlap regression); `recall_returns_exact_payload_and_unkeyed_fields::<H>` |

### Seed data and fixtures

No external seed data is needed. Conformance cases create isolated temporary SQLite stores using the backend-neutral `Harness`. Schema tests create their own temporary database; the migration case applies only migration 1 and inserts a version-1 fact before opening through the migration path.

### Accounts

None.

### Flags and config

Use default features and plain `cargo test`. Do not set `PALACE_TEST_POSTGRES_URL`; F3 coverage runs on SQLite.

### Services

No external services or ports are required.

### Stubs and reset

No service stubs are required. Each test owns a temporary database and removes it at completion. Keep each harness alive through its entire case, including all concurrent handle operations.

### Setup command

```sh
cargo test
```

## Coverage map (criterion -> scenarios)

| Acceptance criterion | Scenarios |
| --- | --- |
| F3 AC1: Replacement closes the held fact and abuts the strictly later fact without overlap | S1 |
| F3 AC2: Assert before the only fact yields `[5, 9)` while preserving the `[9]` fact | S2 |
| F3 AC3: Equal start returns `duplicate_start` and leaves the log unchanged | S3 |
| F3 AC4: `previous` is the nearest earlier keyed start or null | S4 |
| F3 AC5: Two concurrent handles both succeed and store every assert | S5 |
| F3 AC6: Concurrent sequence numbers are contiguous from 1 | S6 |
| F3 AC7: Concurrent fact ids equal their sequence numbers | S7 |
| F3 AC8: F2 and F3 conformance suites pass on SQLite with `cargo test` | S8 |
| Architecture: position ordering handles negative components and prefixes | S9 |
| Architecture: concurrent same-slot equal starts have one winner and one `duplicate_start` | S10 |
| Architecture: fresh and v1 stores migrate to schema v2, preserving v1 data | S11 |
| Architecture: unique partial index applies only to keyed slot starts | S12 |
| Architecture: keyed changes preserve unkeyed behavior | S1, S13 |

## Risk areas

- **Shared conformance coverage (S1–S10, S13):** cases must use only the public API and `Harness` so the same bodies can run on a future backend. Keep SQLite inspection confined to schema unit tests.
- **Temporal boundaries (S1–S4, S9):** distinguish inclusive starts from exclusive ends and test ordering by position values, not insertion order. Check the original later fact remains unchanged after an earlier replacement.
- **Concurrency (S5–S7, S10):** thread scheduling is nondeterministic. Assert outcome sets, contiguous sorted sequences, and id-to-sequence association rather than which handle wins; use distinct slots for the three success cases and one identical slot/start for the conflict case.
- **Migration (S11):** use a genuine v1 schema and preserve an existing row across migration; a fresh v2 database alone does not exercise upgrade behavior.
- **Partial unique index (S12):** verify the `key IS NOT NULL` predicate, since an unconditional uniqueness rule would regress valid unkeyed overlap.
- **Test command scope (S8):** run from the repository root with the configured plain `cargo test` command and no Postgres URL.
