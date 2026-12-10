# QA Plan: Recall benchmark
**Status:** Approved
**Feature:** F10 Recall benchmark (#14)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@a1666965d0c2e1605e08ea5aa130e4b6a72eb488

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | The developer command seeds one world, observer, and subject with 10,000 keyed facts (`k0`–`k9999`), `valid_from` `[0]`, and an 8-byte payload in SQLite and Postgres; it recalls current state at `[0]` with `as_of_seq` omitted, returns 10,000 memories from each indexed facts lookup, prints each count and elapsed time, exits 0, and leaves no benchmark schema behind. | F10 AC1 | automated | n | `crates/palace/examples/recall_bench.rs` (example run against Compose Postgres); `cargo check --example recall_bench --features postgres`; verify two output lines contain `facts=10000` and elapsed time, exit 0, and no leftover benchmark schema |
| S2 | With `PALACE_TEST_POSTGRES_URL` unset (and separately empty), the example exits non-zero before database or benchmark work and stderr names `PALACE_TEST_POSTGRES_URL`. | F10 AC2 | automated | n | `crates/palace/examples/recall_bench.rs` (scripted run with variable unset/empty); assert non-zero status and matching stderr |
| S3 | The pull-request workflow does not require or fail on recall duration; CI remains unchanged for this developer-only benchmark and the existing layout guard and project suite pass. | F10 AC3 | automated | n | `.github/workflows/ci.yml`; `crates/palace/src/layout.rs` :: `ci_workflow_runs_cargo_test_on_rust_1_91`; `cargo test` |

### Seed data and fixtures

The example creates its own fixed workload in fresh temporary SQLite storage and a uniquely named Postgres schema. Each backend has one world, observer, and subject; 10,000 keys from `k0` through `k9999`; position `[0]`; and the same fixed 8-byte payload. No external seed fixture is required. A successful Postgres run must drop its benchmark schema; inspect the database for no schema created by that run.

### Accounts

None.

### Flags and config

Set `PALACE_TEST_POSTGRES_URL` to the Compose Postgres URL, for example `postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT}/palace`. The example requires `--features postgres`; use `cargo check --example recall_bench --features postgres` for explicit compile coverage and the architecture's documented release command for the workload. Run S2 with the variable unset and set to an empty value. There is no latency threshold.

### Services

Postgres 16 is provided by `compose.yaml`. Set `PALACE_PG_PORT` to a free host port because port 5432 is occupied on this host, and use that same port in `PALACE_TEST_POSTGRES_URL`. The worker sandbox cannot reach Postgres or crates.io, so Postgres-dependent compilation and runtime scenarios must run on the host or in CI. `maestro ports` was attempted for the configured service port, but failed because the sandbox cannot write `.env.worktree`; it does not assign the Compose Postgres port. Compose publishes `${PALACE_PG_PORT:-5432}:5432`.

### Stubs and reset

No stubs. The benchmark is responsible for dropping its unique schema, including on intermediate errors. If a forced process termination leaves one behind, remove that run's uniquely named benchmark schema or reset the throwaway Compose database with `docker compose down -v`.

### Setup command

```sh
PALACE_PG_PORT=<free-host-port> docker compose up -d --wait
```

## Risk areas

- **Postgres reachability and privileges:** The host or CI environment must reach the Compose service and the configured user must be able to create and drop schemas. Worker sandboxes cannot exercise these checks.
- **Example target compilation:** `cargo test` may not compile an example gated by `required-features`; explicitly check the target with `--features postgres` so missing imports or manifest configuration are caught.
- **Measurement validity:** Seeding/opening must stay outside the timed section, and each backend must use the same fixed workload and current-state request. Timing has no pass/fail threshold and a single warmed sample can vary with host load.
- **Temporary data cleanup:** Successful runs must remove both the SQLite temp directory and unique Postgres schema. Forced termination can bypass cleanup and require manual removal.
- **CI scope:** The benchmark must remain a developer command without a required timing job; review both the workflow and its layout guard alongside the passing project test suite.
