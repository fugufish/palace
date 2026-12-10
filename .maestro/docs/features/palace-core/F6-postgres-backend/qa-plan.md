# QA Plan: Postgres backend
**Status:** Approved
**Feature:** F6 Postgres backend (#10)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@2d15c2d4dd989ccb0eef409b7e90240fd1d7ba64

## Scope

Plan covers all 16 F6 acceptance criteria. The approved architecture says `User-visible: no`: this is a library API and contributor-tooling change, so no scenario is user-facing and no Sign-off readiness section applies. Automated tests use the same F2–F5 conformance case bodies against SQLite and Postgres plus Postgres-specific unit and layout tests. Start Postgres from the repository root with `docker compose up -d --wait`; `compose.yaml` publishes a configurable host port (`"${PALACE_PG_PORT:-5432}:5432"`), so set `PALACE_PG_PORT` to a free port when 5432 is taken. Then set `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace` and run `cargo test`. The project assigns no Postgres port with `maestro ports` (that command assigns only the Maestro serve port, 27020). Each Postgres test creates and drops its own schema; `docker compose down -v` removes leftovers after an interrupted run.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | The shared F2–F5 conformance case bodies, including property and reproducibility cases, pass unchanged against Postgres, and the SQLite conformance suite remains green. | F6 AC1 | automated | n | `crates/palace/tests/conformance/postgres.rs` :: `suite::conformance_suite!(Postgres)` and `crates/palace/tests/conformance/sqlite.rs` :: `conformance_suite`; `cargo test` |
| S2 | With 1,000 live facts and sequential scans disabled locally for EXPLAIN, current-state recall's plan names `facts_lookup`, reads `facts`, and does not read `log`. | F6 AC2 | automated | n | `crates/palace/src/postgres/mod.rs` :: `current_state_recall_uses_facts_lookup_index`; `cargo test` |
| S3 | Plain `cargo test` includes Postgres cases without ignored or feature-gated skips; when `PALACE_TEST_POSTGRES_URL` is unset, the process exits non-zero and names that variable. | F6 AC3 | automated | n | `crates/palace/tests/conformance/postgres.rs` :: `suite::conformance_suite!(Postgres)` and unit-test URL helper; `cargo test` with `PALACE_TEST_POSTGRES_URL` unset (expected failure) |
| S4 | Opening a closed local port returns `store_unavailable` in under three seconds. | F6 AC4 | automated | n | `crates/palace/src/postgres/mod.rs` :: `open_closed_port_is_store_unavailable`; `cargo test` |
| S5 | Compose pins the image `postgres:16` and publishes a configurable host port (`"${PALACE_PG_PORT:-5432}:5432"`), and the conformance suite passes against its database. | F6 AC5 | automated | n | `crates/palace/src/layout.rs` :: `compose_file_pins_postgres_16`; Postgres conformance macro in `crates/palace/tests/conformance/postgres.rs`; `PALACE_TEST_POSTGRES_URL=... cargo test` |
| S6 | Twenty concurrent writers on one world all return successfully and all twenty asserts appear in history. | F6 AC6 | automated | n | `crates/palace/src/postgres/mod.rs` :: `twenty_writers_store_every_assert`; `cargo test` |
| S7 | While the twenty writers run and after they finish, committed sequence prefixes have no gaps and final sequences are contiguous from 1 through 20. | F6 AC7 | automated | n | `crates/palace/src/postgres/mod.rs` :: `twenty_writers_store_every_assert`; `cargo test` |
| S8 | Each writer's returned fact id equals its assigned sequence number. | F6 AC8 | automated | n | `crates/palace/src/postgres/mod.rs` :: `twenty_writers_store_every_assert`; `cargo test` |
| S9 | After concurrent writes, stored facts match a full replay of the log, including ids, payloads, and validity bounds. | F6 AC9 | automated | n | `crates/palace/src/postgres/mod.rs` :: `twenty_writers_store_every_assert`; `cargo test` |
| S10 | With a raw session holding world A's `worlds` row lock, a Palace write to world A becomes visible as waiting in `pg_locks` before the lock is released. | F6 AC10 | automated | n | `crates/palace/src/postgres/mod.rs` :: `world_lock_blocks_only_that_world`; `cargo test` |
| S11 | While the world A lock remains held, a Palace write to world B completes on the same handle. | F6 AC11 | automated | n | `crates/palace/src/postgres/mod.rs` :: `world_lock_blocks_only_that_world`; `cargo test` |
| S12 | The world A write remains pending until the raw lock is released, then completes. | F6 AC12 | automated | n | `crates/palace/src/postgres/mod.rs` :: `world_lock_blocks_only_that_world`; `cargo test` |
| S13 | Applying the exposed ordered migration batches through a host migration step produces the same schema version as library migration; reopening runs no migration; a newer schema returns `schema_too_new` and leaves rows unchanged. | F6 AC13 | automated | n | `crates/palace/src/postgres/schema.rs` :: `host_applied_migrations_match_library_open`, `reopen_runs_no_migration`, and `newer_schema_version_is_rejected`; `cargo test` |
| S14 | `CONTRIBUTING.md` explains starting `compose.yaml`, setting `PALACE_TEST_POSTGRES_URL`, and running `cargo test`. | F6 AC14 | automated | n | `crates/palace/src/layout.rs` :: `contributing_explains_postgres_tests`; `cargo test` |
| S15 | CI starts Compose, sets `PALACE_TEST_POSTGRES_URL`, and runs plain `cargo test` successfully for SQLite and Postgres; the layout guard permits Compose and the URL in `ci.yml`, while default features remain SQLite-only. | F6 AC15 | automated | n | `crates/palace/src/layout.rs` :: `ci_workflow_runs_cargo_test_on_rust_1_91` and layout assertions for Cargo default features; CI workflow run; `cargo test` |
| S16 | `.maestro/config.yml` sets the Maestro test command to exactly `cargo test`. | F6 AC16 | automated | n | `crates/palace/src/layout.rs` :: `maestro_test_command_is_cargo_test`; `cargo test` |

### Seed data and fixtures

No external seed data is required. Each Postgres test creates a unique schema and its own facts, log rows, worlds, or lock setup; cleanup drops the schema. The query-plan test creates 1,000 facts as its fixture. The concurrent-writer and lock tests create their own writer inputs and world rows.

### Accounts

None.

### Flags and config

Run plain `cargo test` with `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace`. Do not pass `--features` or `--all-features`; the package's default features must remain SQLite-only, while its self dev-dependency enables Postgres test coverage. Also verify the unset-URL failure separately by unsetting `PALACE_TEST_POSTGRES_URL`; expect a non-zero exit that names the variable, not ignored cases.

### Services

Start Postgres 16 from `compose.yaml` with `docker compose up -d --wait`. It pins the image `postgres:16` and publishes a configurable host port (`"${PALACE_PG_PORT:-5432}:5432"`), so run `PALACE_PG_PORT=<free port> docker compose up -d --wait` when 5432 is taken. It configures user `palace`, password `palace`, and database `palace`. Set `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace`. `maestro ports` assigns no Postgres port; it assigns only the Maestro serve port 27020.

### Stubs and reset

No stubs are needed. Tests isolate database objects in per-test schemas and drop them on completion. To clean leftovers after an interrupted test run, use `docker compose down -v`.

### Setup command

```sh
docker compose up -d --wait
```

Optionally set a free host port when 5432 is taken: `PALACE_PG_PORT=<free port> docker compose up -d --wait`.

## Coverage map (criterion -> scenarios)

| Acceptance criterion | Scenarios |
| --- | --- |
| F6 AC1: Shared F2–F5 conformance bodies pass on Postgres, including property and reproducibility cases | S1 |
| F6 AC2: Current-state plan uses `facts_lookup`/`facts`, not `log` | S2 |
| F6 AC3: Plain `cargo test` runs Postgres cases; unset URL fails naming `PALACE_TEST_POSTGRES_URL`; no ignores | S3 |
| F6 AC4: Closed port returns `store_unavailable` | S4 |
| F6 AC5: Compose is Postgres 16 and the suite passes against it | S5 |
| F6 AC6: Twenty concurrent writers store every assert | S6 |
| F6 AC7: Committed seq prefixes have no gaps and final seqs are contiguous | S7 |
| F6 AC8: Fact ids equal asserting sequence numbers | S8 |
| F6 AC9: Facts cache equals full log replay after twenty writes | S9 |
| F6 AC10: `pg_locks` observes world A's writer blocked before release | S10 |
| F6 AC11: World B write completes while world A remains locked | S11 |
| F6 AC12: World A write completes only after lock release | S12 |
| F6 AC13: Host-applied migrations match library schema; reopen is a no-op; newer schema is rejected without row changes | S13 |
| F6 AC14: Contributor instructions cover Compose, URL, and `cargo test` | S14 |
| F6 AC15: CI runs Compose and plain cargo test; layout permits CI config while default features stay SQLite-only | S15 |
| F6 AC16: Maestro `test_command` is `cargo test` | S16 |

## Risk areas

- **Postgres test discoverability and environment failure:** The self dev-dependency must enable the Postgres code for ordinary `cargo test`; `#[ignore]`, required-feature filtering, or silently skipping an unset URL would make local and CI results misleading. S3 checks the deliberate failure path.
- **Cross-backend semantic drift:** Every shared F2–F5 body must execute against the Postgres backend, especially property and canonical reproducibility cases. S1 runs identical case functions and retains the SQLite regression suite.
- **Query-plan dependence:** The plan assertion depends on 1,000 facts and a test-local `enable_seqscan = off`; leaking that setting through a pooled session could affect unrelated tests. S2 inspects the exact recall query and keeps the setting transaction-local.
- **Concurrent sequence allocation and cache consistency:** A world-row lock must serialize sequence assignment without gaps in committed prefixes, preserve `fact_id == seq`, and keep the incremental facts cache equivalent to replay. S6–S9 exercise those invariants under twenty concurrent writers.
- **Lock scope:** A global Rust mutex or pool bottleneck could make world B wait behind world A. S10–S12 verify database row-lock behavior through `pg_locks` and completion ordering.
- **Migration safety:** Host-applied batches, library opens, and newer schema rejection must agree without rerunning DDL or mutating rows. S13 checks version and data invariance.
- **CI/layout guard interaction:** The prior layout assertion forbade Compose and `PALACE_TEST_POSTGRES_URL` in CI. Its update must allow the intended workflow and still assert SQLite-only defaults; a passing file-shape check does not substitute for the actual CI run. S15 includes both checks and the workflow result.
- **Compose host port:** Postgres publishes host port `${PALACE_PG_PORT:-5432}`. Pick a free `PALACE_PG_PORT` when 5432 is taken, and keep `PALACE_TEST_POSTGRES_URL` on the same port.
