# Plan: Export and import
**Status:** Approved
**Feature:** F7 Export and import (#11)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@a166696

## Global constraints

Normative inputs are the F7 PRD at `a166696`, the Approved `architecture.md` at `ef01753`, and the Approved `qa-plan.md` at `b76d7ea` (S1–S14). The F6 plan supplies this task format, not F7 behavior. There is no UX document. F7 is a library API with no user interface or manual sign-off: all scenarios are automated. The existing F6 `Palace`, private `Backend`, replay module, SQLite and Postgres backends, and conformance harness are the base. Follow the approved architecture for the exact v1 wire format, API, validation, and transaction boundaries; this plan sequences those decisions.

**Controller dependency setup before Task 1:** worker sandboxes have no crates.io access. The controller has already run `cargo add` on the host for `serde` with `derive`, `serde_json`, and `base64` in `crates/palace/`, and committed `crates/palace/Cargo.toml` and `Cargo.lock` at `c999651`. The resolved versions are `serde` 1.0.230, `serde_json` 1.0.154 from the host cache, and `base64` 0.23.1, compatible with Rust 1.91. Workers consume that commit and must not change dependency versions or run dependency resolution in their sandbox. Task 1 still updates `layout.rs`'s exact-text manifest assertion to match these dependencies.

Use plain `cargo test` from the repository root as the full gate. The controller runs Postgres scenarios on the host and in CI: start the existing `compose.yaml` with a free `PALACE_PG_PORT`, set `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:<same-port>/palace`, and run `cargo test` without filters or feature flags. Workers cannot reach Postgres, so they report compilation and any SQLite or unit-test results; inability to run Postgres inside a worker is not a test skip or a changed acceptance criterion. Test stores use temporary SQLite paths and isolated Postgres schemas. No setup assets beyond `compose.yaml`, seeds, accounts, flags, stubs for external services, or manual reset procedure are added. If a worker cannot commit, it reports its diff and the controller commits it before dependent work begins.

The public additions are `Palace::export(&str) -> Result<Vec<u8>, PalaceError>`, `Palace::import(&str, &[u8]) -> Result<ImportResult, PalaceError>`, and `ImportResult { head_seq: u64 }`. The private `Backend` adds `read_log` and `import_log`; `transfer.rs` owns JSON conversion, validation, and shared replay. Do not change existing error variants, replay or planning modules, schemas, migrations, CI configuration, or `compose.yaml`. An invalid document must reach no backend write; a non-empty destination must remain unchanged; a successful import writes the whole log and derived facts in one transaction. Empty export and empty import must not manufacture a `worlds` row. Preserve stored `seq`, `fact_id`, and `recorded_at`. `docs/README.md` gets a current-status note for F7; it is documentation, not a new setup asset.

Task 1 writes **all** S1–S14 tests first and leaves them failing at runtime on compile-only stubs. In later waves, tasks share a wave only if their file sets are disjoint. Every task's `Covers` field names the scenarios it directly advances; Task 1's field names all scenarios because it writes the complete automated suite. A task may finish while unrelated tests still fail on stubs. The controller commits each wave before dispatching the next, runs the complete host suite after Task 6, and sends the result to QA. Recommend `Tier: pool` for every worker.

## Waves

Wave 1 contains Task 1 alone. It depends on the controller's dependency commit and establishes compiling tests plus stubs.

Wave 2 contains Tasks 2–5. They depend on Task 1 and touch disjoint files: `transfer.rs`, `sqlite/mod.rs`, `postgres/mod.rs`, and `docs/README.md`, respectively. They do not depend on one another. Their shared contract is Task 1's frozen `Backend::read_log`/`import_log` signatures and the existing `HistoryEntry`/`FactRow` types. Task 2 implements validation and replay against that contract; the backend tasks independently implement its storage side.

Wave 3 contains Task 6 alone. It depends on Tasks 2–4 and replaces the `Palace` stubs with the real orchestration in `palace.rs`; Task 5's documentation can be integrated independently. The controller then runs the host and CI gates.

### Task 1. Write every failing transfer test and compile stubs
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** controller dependency commit
**Files:** crates/palace/src/transfer.rs, crates/palace/src/lib.rs, crates/palace/src/model.rs, crates/palace/src/palace.rs, crates/palace/src/sqlite/mod.rs, crates/palace/src/postgres/mod.rs, crates/palace/src/layout.rs, crates/palace/tests/conformance/cases.rs, crates/palace/tests/conformance/suite.rs, crates/palace/tests/conformance/postgres.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14

Write the exact `transfer.rs` unit tests named by the QA plan: `encode_produces_the_documented_shape`, `decode_rejects_non_main_timeline`, `decode_rejects_seq_gap`, `decode_rejects_duplicate_seq`, `decode_rejects_version`, `decode_rejects_malformed_json`, `decode_rejects_unreplayable_log`, and `decode_sorts_entries_by_seq`. Include bad revert targets, keyed duplicate starts, and invalidates outside the held range in the unreplayable case. Write the exact `cases.rs` backend-neutral tests `export_contains_every_entry_in_seq_order::<H>()`, `export_then_import_preserves_recall_and_history::<H>()`, `import_rejects_invalid_documents::<H>()`, `import_into_non_empty_world_is_not_empty::<H>()`, `import_then_assert_continues_seq::<H>()`, and `export_empty_world_is_valid_empty_document::<H>()`. Add the QA plan's dedicated out-of-order import case (its identifier is not specified there). The invalid-document case checks unchanged destination head, history, and worlds-row probe for every trigger. Wire every case through `conformance_suite!` in `tests/conformance/suite.rs`, invoked by the SQLite and Postgres suites. Add `tests/conformance/postgres.rs::cross_backend_round_trip_sqlite_postgres_sqlite`, using the existing URL helper, two fresh SQLite stores, one fresh Postgres schema, `canonical::encode_recall` for current and historical reads, and fact-id comparison. The tests must assert behavior rather than merely call the new API.

Add the minimum approved signatures needed to compile those tests: private `transfer::encode(&[HistoryEntry]) -> Vec<u8>` with an `unimplemented!()` body; private `transfer::decode_and_validate(&[u8]) -> Result<(Vec<HistoryEntry>, Vec<FactRow>), PalaceError>` returning an existing error such as `PalaceError::StoreUnavailable`; documented public `ImportResult` and its re-export; `mod transfer`; documented `Palace::export/import` stubs; and `Backend::read_log(&self, world: &str) -> Result<Vec<HistoryEntry>, PalaceError>` and `Backend::import_log(&self, world: &str, entries: &[HistoryEntry], facts: &[FactRow]) -> Result<(), PalaceError>` with stub implementations on both backends returning an existing error such as `PalaceError::StoreUnavailable`. Keep these signatures unchanged in later tasks. No production behavior is implemented here. Keep `#![deny(missing_docs)]` satisfied. Update `layout.rs`'s exact-text manifest assertion for the controller's new dependency lines; do not change dependency versions or the manifests. The test suite must compile, and F7 tests should fail for behavior on the stubs while pre-existing tests continue to pass. Report the exact test command and the expected failing cases.

### Task 2. Implement the v1 document and shared validation
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/transfer.rs
**Covers:** S1, S4, S5, S6, S7, S8, S9, S10

Replace the stubs with `encode` and `decode_and_validate` per the approved architecture. Serialize `{version:1, entries:[...]}` in `seq` order with standard base64 payloads and integer-list positions; include every required history field and no world or facts field. Decode unknown informational fields permissively, but reject malformed or unsupported content with `ImportInvalid`. Sort by `seq`, require exactly `1..=N`, group by observer/subject, and call the existing `replay_pair` once per pair to validate the whole document and derive `FactRow`s. `replay_pair` already calls `inactive_seqs` internally (`replay.rs:89`); do not call it a second time in `transfer.rs`. Map every replay failure to `ImportInvalid`; do not call a backend or write SQL here. Unit tests from Task 1 pass after this task. Keep all wire structs private and preserve original `recorded_at` values.

### Task 3. Implement SQLite whole-log reads and atomic import
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/sqlite/mod.rs
**Covers:** S1, S2, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14

Replace SQLite `read_log`/`import_log` stubs. `read_log` reads every pair's log rows for one world in `seq` order, including stored `recorded_at`, without creating a world row. `import_log` uses one `BEGIN IMMEDIATE` transaction, checks `log` for any row in the destination world, returns `ImportNotEmpty` if found, then inserts all supplied entries and derived facts and sets `worlds.head_seq` to the last entry's sequence. A valid empty document performs no insert or head update. Preserve the approved architecture's type conversions and error mapping; SQL errors roll back the whole transaction. Do not replay in this backend. SQLite conformance cases can pass once Task 6 wires `Palace`.

### Task 4. Implement Postgres whole-log reads and atomic import
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/src/postgres/mod.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14

Replace Postgres `read_log`/`import_log` stubs. `read_log` selects the world's entire log in `seq` order, preserving `recorded_at`, with no write. For a non-empty import, start one transaction, create or find the world row, take the same `SELECT ... FOR UPDATE` world-row lock as normal writes, check the destination `log` is empty, insert supplied entries and facts, set `head_seq` to N, and commit. Roll back on `ImportNotEmpty` or any SQL failure. For an empty document, use the approved read-only count path with no world-row creation. Do not replay in this backend or change F6's existing write helper. The controller verifies these cases against host Compose with `PALACE_PG_PORT` and `PALACE_TEST_POSTGRES_URL`, then CI.

### Task 5. Update the F7 status documentation
**Role:** tech-writer
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** docs/README.md
**Covers:** S1, S2, S3, S13

Add a concise F7 paragraph under Current status explaining `Palace::export` and `Palace::import`, the version-1 JSON log, valid empty exports, import into an empty destination, and SQLite/Postgres portability. Link to the API and existing Compose test instructions where useful. Keep the document accurate to the approved public API; do not claim F9's Elixir binding or new setup assets. This is a status update and does not replace executable assertions.

### Task 6. Wire Palace export and import and close the suite
**Role:** dev
**Tier:** pool
**Wave:** 3
**Depends on:** 2, 3, 4
**Files:** crates/palace/src/palace.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14

Replace `Palace::export/import` stubs. Validate the world with the existing `require_non_empty` before any backend call. Export reads the whole log and passes it to `transfer::encode`. Import calls `transfer::decode_and_validate` before `Backend::import_log`, then returns `ImportResult { head_seq }` from the sorted entries. Keep the private backend trait signatures from Task 1. No new public types, error variants, or SQL. The controller runs plain `cargo test` against host Compose after integration, verifies the SQLite and Postgres conformance suites plus the cross-backend test, and lets CI repeat the same gate. The final passing suite covers S1–S14, including atomic rejection, empty-world persistence, preserved history and facts, and sequence continuation.
