# QA Plan: Elixir binding
**Status:** Approved
**Feature:** F8 Elixir binding (#12)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@c5f861015332332d9f7024d50e6b28a61bee2c57

## Scope

F8 is a library API and contributor-tooling change with no product UI, so all scenarios are automated and none are user-facing. Cover each F8 criterion and each approved architecture acceptance-test row. The local verification command is `cargo test` followed by `mix test` in `bindings/elixir`; set `PALACE_TEST_POSTGRES_URL` for the Postgres cases. The PR CI run is the independent full-suite run because worker sandboxes cannot reach crates.io or host Postgres.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | `bindings/elixir` is a Mix project, the Rustler NIF crate is a workspace member and compiles from source, and no precompiled NIF dependency or checksum file is used. | F8 AC1 | automated | n | `crates/palace/src/layout.rs` layout assertions; `cargo test` builds the workspace and `mix test` builds NIF from source |
| S2 | The README binding section demonstrates opening a store and calling `assert` and `recall` from Elixir. | F8 AC2 | automated | n | `crates/palace/src/layout.rs` README assertion; `cargo test` |
| S3 | `mix.exs` and CI declare Elixir 1.18 and OTP 27. | F8 AC3 | automated | n | `crates/palace/src/layout.rs` mix/CI assertions; `cargo test` |
| S4 | Maps with binary keys, lists, strings, booleans, nil, integers, and floats round-trip through SQLite `assert`/`recall`, with payloads stored as JSON bytes. | F8 AC4 | automated | n | `bindings/elixir/test/palace_test.exs` JSON term round-trip cases; `mix test` |
| S5 | An unsupported atom payload returns `{:error, %{code: :json_unsupported}}` and leaves the log head unchanged. | F8 AC5 | automated | n | `bindings/elixir/test/json_term_test.exs` and `bindings/elixir/test/palace_test.exs` unsupported-atom validation and no-write case; `mix test` |
| S6 | A map with an atom key is rejected as `json_unsupported` without changing the log head. | F8 AC5 | automated | n | `bindings/elixir/test/json_term_test.exs` and `bindings/elixir/test/palace_test.exs` atom-key validation and no-write case; `mix test` |
| S7 | A tuple payload is rejected as `json_unsupported` without raising or changing the log head. | F8 AC5 | automated | n | `bindings/elixir/test/json_term_test.exs` and `bindings/elixir/test/palace_test.exs` tuple validation and no-write case; `mix test` |
| S8 | The UTC instant `2023-06-09T17:45:00Z` converts to `[1686332700000000]`. | F8 AC6 | automated | n | `bindings/elixir/test/palace_test.exs` DateTime conversion case; `mix test` |
| S9 | Position `[2, 5]` passed to `assert` is returned unchanged by `recall`. | F8 AC7 | automated | n | `bindings/elixir/test/palace_test.exs` position round-trip case; `mix test` |
| S10 | `duplicate_start`, `invalidate_out_of_range`, and `revert_target_missing` return error maps with the matching Rust variant atom and message, without raising. | F8 AC8 | automated | n | `bindings/elixir/test/palace_test.exs` domain error mapping cases; `mix test` |
| S11 | On one SQLite world, `open`, `assert`, `invalidate`, `revert`, `recall` with `as_of_seq` and `with_previous`, `recall_all`, and `history` return `{:ok, _}` for valid arguments. | F8 AC9 | automated | n | `bindings/elixir/test/palace_test.exs` operation happy-path case; `mix test` |
| S12 | Fifty processes assert distinct facts into one world; history contains all facts, sequences are contiguous from 1, and each fact id equals its sequence. | F8 AC10 | automated | n | `bindings/elixir/test/concurrency_test.exs` 50-process assertion case; `mix test` |
| S13 | While a raw SQLite lock is held for 500ms and a store call remains in flight, unrelated bounded work completes on a normal scheduler; the store call completes after release. | F8 AC11 | automated | n | `bindings/elixir/test/concurrency_test.exs` using `Palace.Native.test_hold_sqlite_lock(path, 500)`; `mix test` |
| S14 | With `PALACE_TEST_POSTGRES_URL` unset, the Postgres Elixir test run fails and names the variable. | F8 AC12 | automated | n | `bindings/elixir/test/postgres_test.exs` missing-URL setup failure; `mix test` with the variable unset (expected non-zero result) |
| S15 | With `PALACE_TEST_POSTGRES_URL` set to the Compose database, an Elixir `assert` followed by `recall` succeeds against Postgres. | F8 AC13 | automated | n | `bindings/elixir/test/postgres_test.exs` Postgres recall case; `PALACE_TEST_POSTGRES_URL=... mix test` |
| S16 | `.maestro/config.yml` runs `cargo test` followed by `mix test` in `bindings/elixir`, and a failing Elixir test propagates as command failure. | F8 AC14 | automated | n | `crates/palace/src/layout.rs` Maestro command assertion; `cargo test`; CI command execution verifies failure propagation |
| S17 | CI runs plain `cargo test` with `PALACE_TEST_POSTGRES_URL` set, then Elixir tests against source in the Elixir 1.18/OTP 27 environment. | F8 AC15 | automated | n | `crates/palace/src/layout.rs` CI workflow assertion; `cargo test`; independent PR CI run |

### Seed data and fixtures

No external seed data is required. Each Elixir test creates its own temporary SQLite database or test records. Postgres tests use their own test data in the Compose database. The scheduler test uses its test-only `test_support` NIF function to hold a raw SQLite lock for 500ms.

### Accounts

None.

### Flags and config

Run the Rust suite with plain `cargo test`. Run `mix test` from `bindings/elixir`. Set `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-55432}/palace` for the Postgres case; also run the unset-variable case separately and expect failure naming `PALACE_TEST_POSTGRES_URL`. Do not use Cargo feature overrides: CI should compile and test from the workspace defaults.

### Services

Postgres 16 is supplied by the repository Compose configuration. Local port 5432 is occupied, so use an available `PALACE_PG_PORT` (the example/default for this plan is 55432) for both Compose and `PALACE_TEST_POSTGRES_URL`. The project assigns no Postgres port through `maestro ports`; that command only provides the Maestro serve port, 27020.

### Stubs and reset

No external service stubs are needed. Tests create disposable SQLite files and their own Postgres records. Stop and remove the local Postgres service and its test volume with `docker compose down -v` after verification.

### Setup command

```sh
PALACE_PG_PORT=${PALACE_PG_PORT:-55432} docker compose up -d --wait
```

## Coverage map (criterion -> scenarios)

| Acceptance criterion | Scenarios |
| --- | --- |
| F8 AC1: Mix project, Rustler workspace crate, source build, no precompiled NIF | S1 |
| F8 AC2: README shows open, assert, and recall | S2 |
| F8 AC3: Elixir 1.18 and OTP 27 declarations | S3 |
| F8 AC4: JSON-compatible values round-trip as JSON bytes | S4 |
| F8 AC5: Unsupported atom payload rejected without write; atom map keys and tuples also rejected | S5, S6, S7 |
| F8 AC6: UTC DateTime conversion | S8 |
| F8 AC7: List position round-trip | S9 |
| F8 AC8: Domain errors map to atoms and do not raise | S10 |
| F8 AC9: Valid operations succeed on one SQLite world | S11 |
| F8 AC10: Fifty concurrent asserts preserve complete contiguous history and IDs | S12 |
| F8 AC11: Dirty scheduler remains available during held SQLite lock | S13 |
| F8 AC12: Unset Postgres URL fails and names the variable | S14 |
| F8 AC13: Set Postgres URL supports recall | S15 |
| F8 AC14: Maestro command orders Rust then Elixir tests and propagates failures | S16 |
| F8 AC15: CI runs Rust/Postgres then Elixir from source | S17 |

## Risk areas

- **Rustler build in CI:** The NIF must compile from source as a workspace member, and the Elixir build must load it without a precompiled binary. A passing layout assertion alone does not prove the native build works; CI's complete run provides the independent build check.
- **Cargo.lock and crates.io access:** Resolving Rustler dependencies may require crates.io access unavailable to worker sandboxes. The host or PR CI must resolve/build the committed lockfile; the PR CI run is the independent full-suite run because worker sandboxes cannot reach crates.io or host Postgres.
- **Dirty-scheduler timing:** S13 depends on a 500ms SQLite lock and checking that ordinary scheduler work finishes while the storage call is still blocked. Slow or heavily loaded CI runners may make overly tight bounds flaky; the test should use a bounded interval that still proves overlap.
- **Runtime version drift:** The feature targets Elixir 1.18 and OTP 27, while the local environment has Elixir 1.20 and OTP 29. Local `mix test` is useful but does not replace the PR CI run on the declared pair.
- **Postgres port conflict:** Local port 5432 is already taken. Set `PALACE_PG_PORT` to a free host port and use the same value in `PALACE_TEST_POSTGRES_URL`; the example uses 55432.
- **Concurrent load:** The 50-process test can expose serialization or sequence races, but scheduling pressure can affect timing. Assertions should focus on completion, history contents, contiguous sequences, and matching IDs rather than arbitrary throughput.
