# QA Plan: SQLite schema, unkeyed assert and current recall
**Status:** Approved
**Feature:** F2 SQLite schema, unkeyed assert and current recall (#6)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8

## Scope

Plan covers F2, including Q3 error representation and Q4 implicit world creation. No user interface changes are made. Run automated scenarios with `cargo test` at the repository root; F2 requires no `PALACE_TEST_POSTGRES_URL`.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | First open of an empty SQLite file creates `log`, `facts`, `worlds`, and `meta`, and records the current schema version. | F2 | automated | n | `crates/palace/src/sqlite/schema.rs` :: `creates_tables_on_first_open` |
| S2 | Reopening an initialized store leaves its schema version and rows unchanged; observable recall, recall_all, history, and worlds-row count are identical across reopen. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `reopen_is_idempotent::<H>`; `crates/palace/src/sqlite/schema.rs` :: `reopen_leaves_schema_version_unchanged` |
| S3 | Opening a store with a schema version newer than this library returns `schema_too_new` and preserves the version and existing log/facts/worlds rows. | F2 | automated | n | `crates/palace/src/sqlite/schema.rs` :: `newer_schema_version_is_rejected` |
| S4 | A first unkeyed assert creates its world row and returns fact id 1 and seq 1; a second assert in that world returns seq 2. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `assert_seq_and_fact_id_match::<H>` |
| S5 | On a world with no log entries, recall returns no memories and as_of_seq 0 without creating a worlds row. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `empty_world_recall_is_empty::<H>` |
| S6 | On a world with no log entries, recall_all returns no memories and as_of_seq 0 without creating a worlds row. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `empty_world_recall_all_is_empty::<H>` |
| S7 | On a world with no log entries, history returns no entries and as_of_seq 0 without creating a worlds row. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `empty_world_history_is_empty::<H>` |
| S8 | An assert with an empty world, observer, or subject returns `empty_argument` and does not advance/create the world's log head. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `assert_rejects_empty_identifiers::<H>` |
| S9 | An assert with `key: Some(String::new())` returns `empty_argument` and does not create a worlds row. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `assert_rejects_empty_key::<H>` |
| S10 | Two overlapping unkeyed asserts preserve arbitrary payload bytes, including non-UTF-8 bytes; recalled memories have null key and previous, timeline `main`, and no recorded_at field. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_returns_exact_payload_and_unkeyed_fields::<H>` |
| S11 | When multiple held facts have different valid_from positions, recall orders them by valid_from and then id. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_orders_by_valid_from_then_id::<H>` |
| S12 | Current recall uses the half-open validity range at the requested position, omits a fact starting after that position, and reports the current log head as as_of_seq. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_without_as_of_seq_uses_head::<H>` |
| S13 | With 1,000 live facts, SQLite current-state recall's query plan names `facts_lookup`, reads `facts`, and does not read `log`. | F2 | automated | n | `crates/palace/tests/conformance/sqlite.rs` :: `current_state_recall_uses_facts_lookup_index` |
| S14 | recall_all returns all held subjects for an observer in subject, valid_from, then id order. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `recall_all_orders_by_subject_then_valid_from_then_id::<H>` |
| S15 | History preserves sequence order and returns seq, op, target_seq, timeline, observer, subject, key, at, payload, and recorded_at. | F2 | automated | n | `crates/palace/tests/conformance/cases.rs` :: `history_includes_all_fields_in_seq_order::<H>` |
| S16 | Conformance cases use a backend-neutral open entry point and worlds-row probe, and assert only interface-visible behavior or probe results. | F2 | automated | n | `crates/palace/tests/conformance.rs` :: conformance suite build/run; `crates/palace/tests/conformance/cases.rs` :: shared cases use only `palace::*` and `Harness` |
| S17 | Public crate items satisfy `#![deny(missing_docs)]` when built. | F2 | automated | n | `cargo test` compile check |
| S18 | README demonstrates opening SQLite, asserting one memory, and recalling it; the example executes successfully as a doctest or example. | F2 | automated | n | `crates/palace/src/lib.rs` :: included README doctest; `README.md` :: Rust example |
| S19 | All F2 conformance cases pass against SQLite under the project test command. | F2 | automated | n | `cargo test` (SQLite conformance suite instantiated for `Sqlite`) |

### Seed data and fixtures

No external seed data is needed. Each conformance case creates its own temporary on-disk SQLite store through `Harness::new()`; tests needing prior rows create them through the public Palace API. Schema rejection uses a test-owned store and direct setup of its schema version as specified by the unit test.

### Accounts

None.

### Flags and config

Run plain `cargo test` with default features. Do not set `PALACE_TEST_POSTGRES_URL`; F2 adds only SQLite coverage.

### Services

No external services or ports are required.

### Stubs and reset

No service stubs are required. Each test owns a fresh temporary directory; the harness must remain alive until all reopen assertions finish so its SQLite file persists. Temporary directories are removed when their tests finish.

### Setup command

```sh
cargo test
```

## Coverage map (criterion -> scenarios)

| Acceptance criterion | Scenarios |
| --- | --- |
| F2 AC1: First open creates the four schema tables and sets current schema version | S1 |
| F2 AC2: Reopen leaves schema version and rows unchanged | S2 |
| F2 AC3: Newer schema version returns schema_too_new without changing existing rows | S3 |
| F2 AC4: First unkeyed assert creates world row and returns fact id 1 / seq 1 | S4 |
| F2 AC5: Second unkeyed assert returns seq 2 | S4 |
| F2 AC6: Empty-world recall, as_of_seq 0, no worlds row | S5 |
| F2 AC7: Empty-world recall_all, as_of_seq 0, no worlds row | S6 |
| F2 AC8: Empty-world history, as_of_seq 0, no worlds row | S7 |
| F2 AC9: Empty world/observer/subject or present-but-empty key is rejected without advancing the log | S8, S9 |
| F2 AC10: Exact binary payloads and unkeyed memory fields | S10 |
| F2 AC11: recall order by valid_from then id | S11 |
| F2 AC12: Current recall range and head semantics without as_of_seq | S12 |
| F2 AC13: 1,000-fact SQLite lookup uses facts_lookup and not log | S13 |
| F2 AC14: recall_all order by subject, valid_from, id | S14 |
| F2 AC15: History sequence order and all required fields | S15 |
| F2 AC16: Backend-neutral conformance interface and inspection probe | S16 |
| F2 AC17: Public items build with missing-doc lint denied | S17 |
| F2 AC18: README SQLite assert/recall example runs | S18 |
| F2 AC19: F2 conformance cases pass on SQLite | S19 |
| Q3: Schema-too-new and empty-argument domain errors use the specified error codes | S3, S8, S9 |
| Q4: Worlds are created by first successful write; reads of empty worlds do not create rows | S4, S5, S6, S7 |

## Risk areas

- **Temporary directory lifetime and reopen (S2):** a harness that drops its TempDir between `open()` calls can silently test two fresh databases instead of one reopened database. Keep the harness alive for the whole case and reopen the same path.
- **Recorded-at nondeterminism (S10, S15):** `recorded_at` comes from wall-clock milliseconds. Tests should assert its presence/type and field preservation, not a fixed timestamp or equality across independently created operations.
- **Non-UTF-8 payload handling (S10):** payloads are bytes; accidental text conversion can corrupt them. Pin exact byte vectors through assert, storage, and recall.
- **EXPLAIN QUERY PLAN stability (S13):** SQLite may alter plan text across bundled SQLite versions. Assert the required index/table names and absence of `log` access without matching the full diagnostic string.
- **Rust 1.91 floor:** local runs on newer toolchains do not prove the minimum compiler remains supported. CI should run plain `cargo test` using the F1 Rust 1.91 toolchain.
- **No user-facing review path:** F2 is not user-visible, so all planned outcomes are observable through automated tests and no sign-off URL is applicable.

