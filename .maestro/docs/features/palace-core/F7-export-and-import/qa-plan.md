# QA Plan: Export and import
**Status:** Approved
**Feature:** F7 Export and import (#11)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@a166696

## Scope

This plan covers all eight F7 acceptance criteria. The approved architecture says `User-visible: no`: F7 adds library APIs and changes no user interface. All scenarios are automated; no Sign-off readiness section applies. The shared conformance cases run on SQLite and Postgres, with a separate test opening both stores for the cross-backend round trip. Postgres cases require `PALACE_TEST_POSTGRES_URL` and the repository's `compose.yaml`; local port 5432 is already taken, so set `PALACE_PG_PORT` to a free port and use the same port in the URL.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | Exporting a world with asserts, an invalidate, and a revert produces version-1 JSON with entries in sequence order, integer-list positions, base64 payloads, `recorded_at` and `timeline`, and no facts table. | F7 AC1 | automated | n | `crates/palace/src/transfer.rs` :: `encode_produces_the_documented_shape`; `tests/conformance/cases.rs` :: `export_contains_every_entry_in_seq_order::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S2 | Importing a valid export into an empty world preserves recall facts, ids, payloads, validity ranges, previous links, and the specified history fields. | F7 AC2 | automated | n | `tests/conformance/cases.rs` :: `export_then_import_preserves_recall_and_history::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S3 | SQLite → Postgres → SQLite import/export round trip preserves canonical recall bytes for current and historical reads and preserves all fact ids. | F7 AC3 | automated | n | `tests/conformance/postgres.rs` :: `cross_backend_round_trip_sqlite_postgres_sqlite`; `cargo test` with `PALACE_TEST_POSTGRES_URL` set |
| S4 | Import rejects an entry on a non-main timeline with `import_invalid`; the destination head, history, and worlds-row probe remain unchanged. | F7 AC4 | automated | n | `crates/palace/src/transfer.rs` :: `decode_rejects_non_main_timeline`; `tests/conformance/cases.rs` :: `import_rejects_invalid_documents::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S5 | Import rejects a sequence gap with `import_invalid`; the destination head, history, and worlds-row probe remain unchanged. | F7 AC4 | automated | n | `crates/palace/src/transfer.rs` :: `decode_rejects_seq_gap`; `tests/conformance/cases.rs` :: `import_rejects_invalid_documents::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S6 | Import rejects duplicate sequence numbers with `import_invalid`; the destination head, history, and worlds-row probe remain unchanged. | F7 AC4 | automated | n | `crates/palace/src/transfer.rs` :: `decode_rejects_duplicate_seq`; `tests/conformance/cases.rs` :: `import_rejects_invalid_documents::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S7 | Import rejects version greater than 1 with `import_invalid`; the destination head, history, and worlds-row probe remain unchanged. | F7 AC4 | automated | n | `crates/palace/src/transfer.rs` :: `decode_rejects_version`; `tests/conformance/cases.rs` :: `import_rejects_invalid_documents::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S8 | Import rejects malformed JSON with `import_invalid`; the destination head, history, and worlds-row probe remain unchanged. | F7 AC4 | automated | n | `crates/palace/src/transfer.rs` :: `decode_rejects_malformed_json`; `tests/conformance/cases.rs` :: `import_rejects_invalid_documents::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S9 | Import rejects an invalid or missing `target_seq` and logs that cannot be replayed (including keyed duplicate starts or an invalidate outside the held range) with `import_invalid`; no destination state changes. | F7 AC4 | automated | n | `crates/palace/src/transfer.rs` :: `decode_rejects_unreplayable_log`; `tests/conformance/cases.rs` :: `import_rejects_invalid_documents::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S10 | Import accepts entries listed out of array order, sorts by `seq`, and recreates the same log and facts as the ordered document. | F7 AC4 | automated | n | `crates/palace/src/transfer.rs` :: `decode_sorts_entries_by_seq`; `tests/conformance/cases.rs` :: dedicated out-of-order import case; SQLite and Postgres conformance suites; `cargo test` |
| S11 | Import into a non-empty destination returns `import_not_empty` and leaves existing entries unchanged. | F7 AC5 | automated | n | `tests/conformance/cases.rs` :: `import_into_non_empty_world_is_not_empty::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S12 | After importing a log whose highest sequence is N, the next assert receives sequence N+1. | F7 AC6 | automated | n | `tests/conformance/cases.rs` :: `import_then_assert_continues_seq::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S13 | Export of an empty world is a valid empty version-1 document and does not create a worlds row; the worlds-row probe remains 0. | F7 AC7 | automated | n | `tests/conformance/cases.rs` :: `export_empty_world_is_valid_empty_document::<H>()`; SQLite and Postgres conformance suites; `cargo test` |
| S14 | Export/import conformance passes independently on SQLite and Postgres, while the cross-backend round-trip test opens both stores. | F7 AC8 | automated | n | `tests/conformance/suite.rs` :: `conformance_suite!` invoked from `tests/conformance/sqlite.rs` and `tests/conformance/postgres.rs`; `tests/conformance/postgres.rs` :: `cross_backend_round_trip_sqlite_postgres_sqlite`; `cargo test` |

### Seed data and fixtures

No external seed data is required. Conformance tests create their worlds and scripted assert/invalidate/revert histories. Invalid-document fixtures cover each rejected trigger separately, with a live empty destination checked after every rejection. The cross-backend test creates temporary SQLite stores and a fresh Postgres schema.

### Accounts

None.

### Flags and config

Run plain `cargo test` with `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT}/palace`. Set `PALACE_PG_PORT` to the selected free host port; local 5432 is occupied. Do not disable or filter Postgres conformance tests.

### Services

Start the Postgres 16 service from `compose.yaml` on a free host port, for example `PALACE_PG_PORT=55432 docker compose up -d --wait`. Point `PALACE_TEST_POSTGRES_URL` to `127.0.0.1` and that same port. `maestro ports` provides no Postgres port; it reports the Maestro serve port only.

### Stubs and reset

No stubs are needed. Tests use isolated temporary SQLite stores and per-test Postgres schemas. If a test is interrupted and leaves database state behind, reset the Compose service with `docker compose down -v` before rerunning.

### Setup command

```sh
PALACE_PG_PORT=${PALACE_PG_PORT:-55432} docker compose up -d --wait
```

## Risk areas

- **Atomic rejection:** Every invalid document must return `import_invalid` before writing any backend state. Each malformed trigger is checked separately, including head/history and the worlds-row probe.
- **Replay validation:** Valid JSON can still describe an impossible log. Missing or wrong-target reverts, keyed duplicate starts, and invalidates outside a fact's held range must fail validation without a partial import.
- **Canonical ordering:** The architecture sorts imported entries by `seq`, even when the JSON array is out of order. A test should establish this accepted behavior and verify resulting history/facts.
- **Cross-backend fidelity:** Sequence ids, payloads, validity ranges, previous links, and historical recall must survive SQLite → Postgres → SQLite without canonical-byte drift.
- **Empty-world persistence:** Exporting an unwritten world must not create a `worlds` row; import of an empty document must likewise avoid manufacturing persisted state.
- **Postgres availability and port selection:** The shared conformance cases require a reachable Postgres instance and `PALACE_TEST_POSTGRES_URL`. Since 5432 is occupied locally, use a free `PALACE_PG_PORT` consistently for Compose and the URL.
