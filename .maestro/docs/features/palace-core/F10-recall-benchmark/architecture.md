# Recall benchmark
**Status:** Draft
**Feature:** F10 Recall benchmark (#14)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@a1666965d0c2e1605e08ea5aa130e4b6a72eb488
**User-visible:** no — developer command only, no UI or public API change

F10 implements Outcome 8 and the three acceptance criteria in the PRD's “F10. Recall benchmark” section. It depends on F6's Postgres backend. There is no separate feature UX document in this tree. The benchmark is a local measurement command, with no latency threshold or required CI timing job.

Verified project facts at `a166696`: `Palace::open_sqlite(path)`, `Palace::open_postgres(&str)`, `assert`, and `recall` are public. `AssertRequest` accepts an optional key, position, and byte payload; `RecallRequest` accepts `at`, `with_previous`, and `as_of_seq`. Both stores define `facts_lookup` on `(world, timeline, observer, subject, valid_from)`, and each has an existing query-plan test for current-state recall. `crates/palace/Cargo.toml` defaults to `sqlite`, gates Postgres behind `postgres`, and already has `tempfile` and `postgres` as dev-dependencies. The Postgres conformance harness creates a schema, appends `options=-csearch_path=<schema>` to its URL, and drops the schema. `crates/palace/src/layout.rs` checks CI workflow contents. Cargo examples may use a package's dev-dependencies; this still needs a compile check for the new example target. Architectural assumptions and tests are called out below.

## Decisions

### Ship a Cargo example using the public API

Add `crates/palace/examples/recall_bench.rs` and declare `[[example]] name = "recall_bench"` with `required-features = ["postgres"]` in the crate manifest. Run from the repository root with `cargo run --release --example recall_bench --features postgres`. The explicit flag is required for a reliable normal `cargo run`: the default features enable SQLite only. The self dev-dependency enables Postgres for the test build, but is not a contract for the normal run command. The example uses existing dev-dependencies, so no dependency or lockfile additions are needed. Document the command and the required `PALACE_TEST_POSTGRES_URL` in a README Benchmark subsection and/or the contributor command list.

Rejected: A Criterion harness, bench target, private store access, or a new CLI crate adds dependencies or a second access path without helping this fixed workload.

### Fail fast on a missing Postgres URL and isolate both stores

Read `PALACE_TEST_POSTGRES_URL` before creating a temp directory, connecting, seeding, or timing. Unset or empty values print a stderr error naming the variable and return non-zero. Use `tempfile::tempdir()` and `Palace::open_sqlite` on a file inside it. For Postgres, create a unique, lower-case schema name from the process id plus a time-based nonce using the existing `postgres` dev-dependency, and use the conformance harness's URL `search_path` pattern when calling `Palace::open_postgres`. Drop the Palace handle before `DROP SCHEMA ... CASCADE`; use a cleanup guard so errors during seeding or recall also attempt cleanup. A failed explicit cleanup is an error, so a successful command does not leave a benchmark schema behind. The generated schema identifier contains only controlled ASCII letters, digits, and underscores. This requires permission to create and drop schemas in the configured database, as the existing test harness does.

Rejected: A unique world in a shared schema avoids schema DDL but leaves 10,000 log and facts rows after each run and can contaminate later measurements. A fixed schema name risks collisions between runs.

### Measure a warmed current-state recall once per backend

Seed each independent store through 10,000 public `assert` calls: one world, observer, and subject; keys `k0` through `k9999`; `at = Position::from_slice(&[0])`; and the same fixed 8-byte payload. Seeding and opening are outside the timed section. For each backend, make one untimed warm-up recall, then time one recall with `Instant` around the `Palace::recall` call only. Use `at = [0]`, `with_previous = false`, and `as_of_seq = None` in both calls. Check `memories.len() == 10_000` for warm-up and measured results; print backend, returned fact count, and measured elapsed duration only after the check. Run SQLite and Postgres sequentially in one process. The warm-up makes the reported read a warm-cache measurement; one timed sample keeps the command simple. Developers can repeat the command on the same machine to see variation. The duration is descriptive, never a pass/fail gate.

Rejected: Timing seeding mixes write cost with read cost. A historical `as_of_seq` or `with_previous = true` can take a different path. A statistical harness with many samples is unnecessary for the PRD's comparison command.

## Reuse

- The existing public `Palace`, `AssertRequest`, `RecallRequest`, and `Position` API defines the workload. No library interface changes are needed.
- `tempfile`, the Postgres client, and the fresh-schema `search_path` convention already exist in this crate's development tooling.
- Both stores' `facts_lookup` indexes and current-state query-plan tests establish the intended read path; the example does not duplicate SQL or assert on query plans.

## Interfaces

The only new interface is the developer command `cargo run --release --example recall_bench --features postgres` from the workspace root. Its input is `PALACE_TEST_POSTGRES_URL`, pointing to a reachable Postgres 16 database whose user can create and drop schemas. Its stdout has one labeled line per backend with `facts=10000` and elapsed time; diagnostics go to stderr and failures exit non-zero. No flags, public Rust API, service endpoint, migration, schema change, or CI workflow change is required. `cargo test` remains the project test command; the example is compilation-checked, but its timing is not run as a required test.

## Data flow

1. Validate the URL, create the SQLite temp file and isolated Postgres schema, and open one Palace handle for each.
2. Seed the same 10,000 keyed facts into each store through `assert`. The invariant is exactly one active fact per key at `[0]`, with the same 8-byte payload and one world/observer/subject in each store. No batch API is assumed.
3. For each store, construct the same `RecallRequest`, perform one untimed recall, then one timed recall. `as_of_seq = None` selects current state; `with_previous = false` avoids earlier-fact expansion. The existing store query reads `facts` through `facts_lookup` rather than replaying the log.
4. Verify each result has exactly 10,000 memories, print the measured count and elapsed time, close handles, and remove both temporary stores.

The benchmark's unique schema and SQLite directory are its only persistent-data boundary. It never writes to the caller's ordinary Postgres tables. There is no migration beyond each new store's normal Palace open. The Postgres URL must support the same `search_path` option convention as the conformance tests; check that with a manual run using the documented Compose URL.

## Failure handling

Missing or empty `PALACE_TEST_POSTGRES_URL` fails before any work. A failed temp-file operation, schema creation, store open, `assert`, `recall`, count check, or schema cleanup yields a non-zero exit and a specific stderr message. Cleanup attempts should run after intermediate failures; if the process is killed, a schema may remain and can be removed manually or by resetting the throwaway Compose database. Do not print a successful backend result until its count check passes. A bad duration is never an error because the PRD sets no latency budget.

## Verification

| PRD criterion | Verification |
| --- | --- |
| Fixed 10,000-key dataset; current-state recall on both stores; 10,000 results and duration per backend; exit 0. | Compile the example with `cargo check --example recall_bench --features postgres`, then manually run the documented release command against the Compose Postgres database. Confirm two lines with `facts=10000` and durations. The example's count checks fail the process if either backend returns another count. Existing SQLite and Postgres query-plan tests verify `facts_lookup` for this recall path. |
| Unset `PALACE_TEST_POSTGRES_URL` exits non-zero and names it. | Run the built example with the variable removed and check stderr and exit status. A small integration test may exercise this command if practical; avoid repeating the full seed in an automated test. |
| No required PR job fails because of recall duration. | Review `.github/workflows/ci.yml` and `crates/palace/src/layout.rs`; leave CI unchanged. `cargo test` checks compilation and existing conformance behavior, without running a timed benchmark or comparing a threshold. |

## Risks

- A single warmed sample is sensitive to host load and Postgres network latency. Report the timing as a local observation and repeat the command for comparisons; do not interpret it as a universal performance claim.
- Schema creation/drop needs privileges. The Compose setup and conformance harness use those privileges; a restricted remote database will fail clearly before producing a misleading result.
- If Cargo skips a `required-features` example in the default test graph, `cargo test` alone may not compile it. Explicit `cargo check --example recall_bench --features postgres` is the verification gate for the target. Verify the existing dev-dependency imports compile there, including `tempfile`.
- A forced process kill prevents the cleanup guard from running. The schema's unique name makes it identifiable for manual removal.

## Sequencing

Implement the example and manifest declaration after F6, add the developer command documentation, then compile-check and manually run both backend measurements. Run the normal `cargo test` suite with the configured Postgres URL. Keep `.github/workflows/ci.yml` unchanged and do not add a latency threshold.
