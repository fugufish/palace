# Plan: Recall benchmark
**Status:** Approved
**Feature:** F10 Recall benchmark (#14)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@a166696

## Global constraints

Normative sources: PRD section “F10. Recall benchmark” at `a166696`, `architecture.md` at `8ab18e3` (Approved), and `qa-plan.md` at `5053b71` (Approved, S1–S3). F10 depends on the existing F6 Postgres backend. There is no `ux.md`: the architecture marks this developer command `User-visible: no`, and all QA scenarios are automated and non-user-facing. This plan sequences those documents; it does not change their requirements.

- Rust stays at 1.91 and edition 2024. Add no dependencies and do not change `Cargo.lock`; workers cannot fetch crates from crates.io, and `scheduled-thread-pool` is pinned to 0.2.7. The example uses existing `tempfile` and `postgres` dev-dependencies. The only manifest change is its `[[example]]` target with `required-features = ["postgres"]`.
- Do not edit `.github/workflows/ci.yml` or `crates/palace/src/layout.rs`. S3 is an assertion that the existing pull-request workflow has no `recall_bench` invocation or duration gate; the existing layout test and `cargo test` remain applicable. No latency threshold may gate the script, example, CI, or documentation.
- Use the public `Palace`, `AssertRequest`, `RecallRequest`, and `Position` API only. Do not change library interfaces, schema, migrations, SQL, indexes, or conformance tests. Follow `architecture.md` for the exact 10,000-key workload, warm-up, timing boundary, output, unique Postgres schema, and cleanup guard. The example creates its own temporary SQLite file and Postgres schema; no shared seed data or accounts are required.
- Plan-level naming decision: every benchmark-created Postgres schema starts with `palace_recall_bench_`. Task 1 uses this prefix to check cleanup, and Task 2 implements it. This prefix is local to F10 and does not change a library interface.
- Postgres 16 comes from root `compose.yaml`. Port 5432 is occupied on this host: set `PALACE_PG_PORT` to a free host port before `docker compose up -d --wait`, then set `PALACE_TEST_POSTGRES_URL` to `postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT}/palace`. The database user must be allowed to create and drop schemas. The example's normal success path must remove its schema; after a forced kill, a throwaway Compose database can be reset with `docker compose down -v`.
- The QA script accepts only `localhost` or `127.0.0.1` as the URL host. For schema inspection it uses host `psql` when available on `PATH`; otherwise it falls back to `docker compose exec -T postgres psql -U palace -d palace` against the Compose service named `postgres`. Both paths inspect the same Compose database used by the example. No Unix-socket URL is supported.
- Worker sandboxes cannot reach Postgres or write git metadata. Workers leave changes uncommitted, report their diffs and any checks they could run, and do not claim S1 or the Postgres-dependent part of `cargo test` passed locally. The controller commits between waves and runs Postgres-dependent checks on the host. No worker edits git metadata. Compile checks may also need the host if the worker cache lacks locked crates; do not update the lockfile to work around that.
- A committed, idempotent QA script is the verification entry point. Running it repeatedly must create no lasting fixtures and must have no timing assertion. Task 1 writes the checks before implementation; the script is expected to fail at the missing example compile check in Wave 1. Once Task 2 lands, the controller runs the script and `cargo test` with Compose available, then reviews the diff. Task 3 documents that exact command and its prerequisites.

## Waves

Wave 1 contains Task 1 alone. It adds every automated F10 check before the example exists, so the initial run is red at `cargo check --example recall_bench --features postgres`. The controller commits this checkpoint before Wave 2.

Wave 2 contains Task 2 and Task 3. Both depend on Task 1 and edit disjoint files. Task 2 supplies the example and manifest entry; Task 3 documents how to run the QA script and benchmark. After both land, the controller runs the QA script against Compose, runs the full `cargo test` suite, and reviews all diffs. The script's measured durations are observations only.

### Task 1. Write failing checks for all F10 scenarios
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** scripts/qa/f10-recall-bench.sh
**Covers:** S1, S2, S3

Add an executable, committed, idempotent shell script with usage comments. From the repository root it first runs `cargo check --example recall_bench --features postgres`; this must fail before Task 2 creates the target. After the target builds, build or run the release example with `--features postgres`. Test `PALACE_TEST_POSTGRES_URL` both unset and set to an empty string, separately: each run must exit non-zero and stderr must name `PALACE_TEST_POSTGRES_URL`. Capture stdout and stderr in temporary files and remove them on exit.

When a URL is supplied, require its host to be exactly `localhost` or `127.0.0.1` before any database run or schema inspection; reject remote hosts, Unix-socket forms, and malformed URLs with a clear error. Run the release example with that URL. For schema queries, use host `psql` with the URL when it is on `PATH`; otherwise use `docker compose exec -T postgres psql -U palace -d palace` against the same Compose database. Fail clearly if neither client path works. Run the example once, assert exit 0 and exactly two labeled stdout result lines (SQLite and Postgres), each with `facts=10000` and an elapsed duration, without comparing the durations to a threshold. Query `pg_namespace` before and after to ensure the run leaves no newly created schema with the plan-level `palace_recall_bench_` prefix; fail on leaked schemas. Check that `.github/workflows/ci.yml` contains no `recall_bench` reference. Do not edit that workflow.

The script's required inputs and expected failure modes belong in its header: Rust 1.91, local Postgres 16 started from `compose.yaml`, a `localhost` or `127.0.0.1` `PALACE_TEST_POSTGRES_URL` pointing to that Compose database, and either host `psql` on `PATH` or working `docker compose exec -T postgres psql -U palace -d palace`. The host sets `PALACE_PG_PORT` to a free value; do not assume 5432. The worker can write and syntax-check the script, but the controller performs the release and Postgres run after Task 2. Done when all three checks are present and the current missing target makes the script red for the intended reason.

### Task 2. Implement the public-API benchmark example
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/examples/recall_bench.rs, crates/palace/Cargo.toml
**Covers:** S1, S2

Declare `[[example]] name = "recall_bench"` with `required-features = ["postgres"]`. Implement the architecture's fixed workload using public API only: validate nonempty `PALACE_TEST_POSTGRES_URL` before opening or seeding; create a `tempfile` SQLite store and a unique lower-case Postgres schema using the existing conformance harness's `search_path` URL convention; assert one world/observer/subject and keys `k0`–`k9999` at `Position::from_slice(&[0])` with the same 8-byte payload into each store. Use one untimed current-state recall as warm-up, then time one `Palace::recall` call per backend with `as_of_seq = None` and `with_previous = false`. Require 10,000 memories in both recalls; print exactly one labeled line per backend with `facts=10000` and elapsed time only after the checks pass. Seeding, opening, and cleanup are outside the timed section.

Create and drop a controlled-identifier benchmark schema, using a stable `palace_recall_bench_` prefix so Task 1 can inspect for leaks. Drop the Palace handle before cleanup; a guard must attempt cleanup on intermediate errors, and an explicit cleanup failure must make the command fail. Report failures on stderr and exit non-zero. Do not touch CI, `layout.rs`, other library code, or `Cargo.lock`.

The worker may run `cargo check --example recall_bench --features postgres` if cached dependencies permit. The controller runs the QA script with the local Compose URL after the implementation is committed, verifies S1 and S2, and runs `cargo test` for the existing suite. Done when those checks pass without a latency gate or leftover schema.

### Task 3. Document benchmark setup and QA usage
**Role:** tech-writer
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** README.md, CONTRIBUTING.md
**Covers:** S1, S2, S3

Add a README “Benchmark” subsection with `cargo run --release --example recall_bench --features postgres`, the required `PALACE_TEST_POSTGRES_URL`, and the fact that the command reports one warm current-state recall duration for each backend with no pass/fail latency target. Add one line to `CONTRIBUTING.md` showing `scripts/qa/f10-recall-bench.sh`; point to the existing Compose setup and say the QA script accepts only `localhost` or `127.0.0.1` as the URL host. Explain that it uses host `psql` when available on `PATH`, otherwise `docker compose exec -T postgres psql -U palace -d palace` against the Compose `postgres` service. Include how `PALACE_PG_PORT` and the URL match when 5432 is occupied. Keep the QA script's header usage aligned with these instructions; Task 1 owns the script file, so send any needed correction to the controller rather than editing it in this parallel wave.

Done when a contributor can start the local service, set the URL, run the script, and interpret the two output lines without guessing the feature flag or a latency threshold. The controller verifies the documented commands on the host.
