# Plan: Elixir binding
**Status:** Approved
**Feature:** F8 Elixir binding (#12)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@c5f861015332332d9f7024d50e6b28a61bee2c57

## Global constraints

Normative sources: PRD section “F8. Elixir binding” at `c5f8610`, `architecture.md` at `5de593d` (Approved), and `qa-plan.md` at `fe00cf5` (Approved, S1–S17). Follow their interfaces and acceptance criteria; this plan assigns work and verification. F6 supplies the existing `Palace` API, SQLite/Postgres backends, `PalaceError::code()`, and request/result structs. F8 adds a binding, not new core domain behavior, SQL, or migrations. There is no UX document: all scenarios are automated and none is user-facing. No seed data, throwaway accounts, feature flags for product use, or service stubs are required. Tests use disposable SQLite files and isolated Postgres test schemas/records. The `test_support` Cargo feature is test-only and must not be enabled in a normal Mix build. After an interrupted database run, `docker compose down -v` clears leftover test state.

Task 1 is the sole task in Wave 1. It writes the failing assertions for **all S1–S17** before any production behavior is filled in. It includes only the minimum Mix/Cargo/Rustler and Elixir stubs needed for both suites to compile and for failures to reach assertions. Do not make tests vacuous to obtain a green suite. Later tasks may edit Task 1 scaffold files in subsequent waves, but tasks within the same wave are file-disjoint. Every task uses the approved HLD and QA plan for precise result shapes, boundaries, and scenario reachability. Workers commit when git metadata is writable; if the sandbox rejects git metadata writes, report the diff and let the controller commit before dependent work starts.

**Controller/host dependency step between Waves 1 and 2 (not a worker task):** once Task 1 has committed the root and NIF Cargo manifests and `bindings/elixir/mix.exs`, run `cargo generate-lockfile`, then `cargo fetch`, and `cd bindings/elixir && mix deps.get` on a host with registry access. Commit the resulting `Cargo.lock` and `bindings/elixir/mix.lock` (when Mix generates one), make the resolved dependencies available to worker builds, and verify `scheduled-thread-pool` stays pinned at `0.2.7` in `Cargo.lock`. Before dispatching Wave 2, start Compose with a free `PALACE_PG_PORT`, set the matching `PALACE_TEST_POSTGRES_URL`, then run `cargo check --workspace --offline` (or `cargo test --no-run`) and `(cd bindings/elixir && mix compile && mix test)` on the host. Confirm the new tests reach assertions and fail on missing implementation, not on Rust build, NIF load, Elixir compile, or database setup errors. The separate missing-URL check for S14 is expected to fail by naming that variable. If scaffolding is broken, resume Task 1 to fix it and repeat this gate before dispatching Wave 2. Repeat dependency resolution only if a later manifest change genuinely requires it. Worker sandboxes cannot reach crates.io or hex.pm, cannot reach host Postgres, and may be unable to write git metadata; workers must use `cargo --offline` and cached Mix dependencies, report unavailable integration checks explicitly, and never quietly skip a failing Postgres case. This host step is a dependency gate, not a new product feature or a worker task. Rust toolchain is 1.91. Local Elixir/OTP is 1.20/29, while the supported floor and CI pair are Elixir 1.18/OTP 27; implementation must use APIs available at the floor. `JSON.encode!/1` alone is not payload validation: arbitrary atoms and atom map keys must be rejected before the NIF.

For host verification, start the committed `compose.yaml` with a free host port, for example `PALACE_PG_PORT=55432 docker compose up -d --wait`, because 5432 is occupied locally, and set `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:55432/palace`. CI can use Compose's default 5432. Run plain `cargo test` from the repository root, then `(cd bindings/elixir && mix test)` with that URL set. Separately run the missing-URL Elixir Postgres case and require a nonzero exit naming `PALACE_TEST_POSTGRES_URL` (S14). The PR's CI run on Rust 1.91, Elixir 1.18/OTP 27, and Postgres 16 is the independent full-suite run; local 1.20/29 does not establish floor compatibility. The Maestro command must preserve test order and propagate either suite's failure.

Parallel sibling boundaries: F7 owns `crates/palace` export/import and the existing README status line; F10 owns the example under `crates/palace` and the README Benchmark subsection. Do not edit those areas. F8 edits `crates/palace/src/layout.rs` only for its new layout assertions, `README.md` only for the binding section, and `docs/README.md` only for the F8 status line. Rebase shared workspace/CI/layout files on any sibling changes rather than overwriting them. Do not add F9 `export`/`import`, precompiled binaries, Hex publishing, a GenServer, or a core JSON dependency.

## Waves

Wave 1 establishes red tests and minimum compilable scaffolding. The controller/host resolves and caches dependencies after that wave. Wave 2 has independent, file-disjoint Rust NIF, Elixir library, CI/config, and documentation tasks. After Wave 2, the controller runs the full local command where services are reachable and opens the PR; the PR CI run is the independent gate. A worker's “done” means its assigned files satisfy the relevant assertions with available offline checks, with unavailable service-dependent checks reported for controller verification.

### Task 1. Write failing tests and minimal source-build scaffolding
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** Cargo.toml, bindings/elixir/mix.exs, bindings/elixir/native/palace_nif/Cargo.toml, bindings/elixir/native/palace_nif/src/lib.rs, bindings/elixir/lib/palace.ex, bindings/elixir/lib/palace/native.ex, bindings/elixir/lib/palace/json_term.ex, bindings/elixir/test/test_helper.exs, bindings/elixir/test/palace_test.exs, bindings/elixir/test/json_term_test.exs, bindings/elixir/test/concurrency_test.exs, bindings/elixir/test/postgres_test.exs, crates/palace/src/layout.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S14, S15, S16, S17

Add `bindings/elixir/native/palace_nif` as a root workspace member and a `cdylib` Rustler crate. Its manifest depends by path on `palace` with `sqlite` and `postgres`, pins Rustler to the approved `0.38` line, and declares `test_support` for the raw SQLite lock helper, with any test-only `rusqlite` dependency needed by that helper. Add `bindings/elixir/mix.exs` with `{:rustler, "~> 0.38", runtime: false}`, `elixir: "~> 1.18"`, source crate configuration, and `test_support` only when `Mix.env() == :test`; no `rustler_precompiled`, checksum file, binary download, or built artifact. Provide compilable NIF entry points and Rustler resource registration, but leave production behavior clearly stubbed so functional tests remain red. `Palace.Native` has stubs matching the HLD's opens, operations, and test-only lock helper. Supply minimal `Palace` and `Palace.JSONTerm` modules with the intended exported function names and red stubs so ExUnit loads; do not implement the JSON walker or working operations here. Do not hand-edit `Cargo.lock` or `mix.lock`; the controller/host step resolves them after these manifests exist.

In `crates/palace/src/layout.rs`, add assertions for the NIF workspace member and source build with no precompiled dependency (S1); README binding example (S2); Mix/CI floor declarations (S3); Maestro `cargo test` then `mix test` command and failure propagation shape (S16); and CI's ordered Rust/Postgres then Elixir source build (S17). In `ci_workflow_runs_cargo_test_on_rust_1_91`, explicitly remove the existing literal bans on `"mix test"` and `"elixir"` from the forbidden list and require them instead, along with `erlef/setup-beam`, Elixir 1.18, and OTP 27; retain the bans on `services:`, `--features`, and `--all-features`. Rename or replace `maestro_test_command_is_cargo_test` to assert the new ordered command for S16. The new assertions deliberately fail until the later CI and docs tasks change those files. Avoid asserting that a literal string alone proves command failure propagation: the controller verifies that behavior by executing the command with a deliberately failing Elixir test in a reversible local check, then removes that temporary failure.

Write `palace_test.exs` for S4–S11: JSON-compatible term round trips with a raw SQLite payload check for valid JSON bytes; unsupported atom, atom-key map, and tuple with unchanged history; DateTime microsecond conversion; `[2, 5]` position round trip; the three named domain error maps; and all eight valid operations including `as_of_seq` and `with_previous`. Write `json_term_test.exs` for S5–S7 recursive rejection. Write `concurrency_test.exs` for S12–S13: 50 distinct asserts with contiguous sequence/fact IDs, and a real 500ms raw SQLite lock held by the test-only NIF while a store call blocks; assert `Task.yield(assert_task, 0) == nil` while unrelated normal-scheduler work completes before lock release, then assert the blocked call completes after release. Write `postgres_test.exs` for S14–S15, using `System.fetch_env!("PALACE_TEST_POSTGRES_URL")` in setup so an unset variable fails by name, and an assert/recall case against the configured Compose database. Use temp SQLite paths and isolated test worlds/schemas so reruns are safe. Keep tests meaningful with bounded waits, explicit completion checks, and no arbitrary throughput target.

Done when the manifests and both test trees can build with cached dependencies after the controller/host resolution step; the new layout and behavioral tests fail for the missing implementation, README, CI, and config. Existing core Rust tests remain valid. If registries or Postgres prevent a local run, report exactly which checks could not run; do not weaken tests or treat compilation failure from missing dependencies as the intended red state.

### Task 2. Implement the Rust NIF and dirty I/O boundary
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** bindings/elixir/native/palace_nif/src/lib.rs
**Covers:** S1, S4, S9, S10, S11, S12, S13, S15

Replace Task 1's Rust stubs with the HLD's `ResourceArc<PalaceResource>` wrapping one `Palace` handle per open store. Implement `open_sqlite`, `open_postgres`, `assert`, `invalidate`, `revert`, `recall`, `recall_all`, and `history` against the existing Rust request/result structs; every store-touching NIF uses `schedule = "DirtyIo"`. Pass positions as `Vec<i64>` and payloads as bytes; keep JSON encoding outside Rust. Map every `PalaceError` through one helper using `error.code()` for the atom and `Display` for the message; domain errors return tuples and never panic or raise. Preserve the `as_of_seq`, `with_previous`, fact ID, and sequence fields required by the Elixir API and tests. Implement the `test_support`-gated `test_hold_sqlite_lock(path, 500)` using a separate raw SQLite connection, `BEGIN EXCLUSIVE`, timed hold, and rollback; it must be absent from normal builds. Do not edit core crate, tests, manifest, or Elixir library files.

Done when `cargo --offline test` builds the workspace member and `mix test` can call the NIF against the cached source build. The integration tests may still fail on Task 3's Elixir stubs; coordinate result shapes using the approved HLD, not by changing tests. S13 must observe a real blocked Palace call while normal scheduler work finishes, then see the call complete after the lock releases.

### Task 3. Implement the Elixir API and JSON boundary
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** bindings/elixir/lib/palace.ex, bindings/elixir/lib/palace/json_term.ex
**Covers:** S4, S5, S6, S7, S8, S9, S10, S11, S12, S13, S15

Replace the Elixir stubs with the HLD's public `Palace` wrappers. Validate payloads recursively before any NIF call: accept only booleans, nil, binaries, integers, finite JSON-encodable floats, lists of accepted values, and maps with binary keys and accepted values; reject other atoms, atom-key maps, tuples, and other non-JSON terms as exactly `{:error, %{code: :json_unsupported}}`, leaving history untouched. Encode accepted terms with the Elixir 1.18/OTP 27 `JSON.encode!/1` API; decode returned payload bytes from `recall`, `recall_all`, and `history` as the approved HLD describes. Expose opens and all operations with `{:ok, _}`/`{:error, %{code:, message:}}` results from the NIF. Keep list positions unchanged, and implement `position_from_datetime/1` as `[DateTime.to_unix(dt, :microsecond)]`. Use only APIs available at the 1.18/27 floor. Leave `Palace.Native`, Rust code, test files, manifests, and core files untouched.

Done when S4–S12's Elixir assertions pass with Task 2's NIF and a reachable SQLite file; S15 passes when the Compose URL is available. Unsupported terms must be rejected before the NIF is entered, not only after `JSON.encode!/1` raises. A worker without host Postgres reports S15 as pending controller/CI verification.

### Task 4. Wire the ordered Maestro and CI suites
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** .maestro/config.yml, .github/workflows/ci.yml
**Covers:** S3, S14, S15, S16, S17

Set Maestro `test_command` to `cargo test && (cd bindings/elixir && mix test)` so the Elixir exit code propagates. Preserve the existing CI job, Rust 1.91, Compose startup, and `PALACE_TEST_POSTGRES_URL` on `cargo test`; after that step add `erlef/setup-beam@v1` pinned to Elixir `1.18` and OTP `27`, followed by `cd bindings/elixir && mix deps.get && mix test` with the same database URL. Build the NIF from source via Mix, without a binary download, feature override, or second CI job. Keep the Rust test step before BEAM setup unless the approved fallback in this task's done criteria is needed. Do not edit `layout.rs`; Task 1 already wrote its final assertions.

Done when Task 1's CI and Maestro layout assertions pass under `cargo --offline test`, and the command's order and `&&` ensure any failing Elixir run fails overall. `layout.rs`, `ci.yml`, and `config.yml` must land together in the same PR. If Rustler's build probes for `erl`, the sanctioned fallback is to move `erlef/setup-beam` before `cargo test` while keeping the Rust test step before the Elixir test step; update the ordered layout assertion to match. The PR CI run, after all Wave 2 tasks land, is the independent S17 full-suite proof.

### Task 5. Document the binding and local setup
**Role:** tech-writer
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** README.md, docs/README.md, CONTRIBUTING.md
**Covers:** S2, S14, S15

Add one README binding section with runnable Elixir examples of `Palace.open_sqlite`, `Palace.assert`, and `Palace.recall`, and concise source-build instructions. In `docs/README.md`, add only the F8 status line; preserve F7's status wording and F10's Benchmark subsection if present. Extend `CONTRIBUTING.md` with the Elixir suite sequence, `mix deps.get`, source NIF build, and Postgres setup: `PALACE_PG_PORT` selects the Compose host port and `PALACE_TEST_POSTGRES_URL` uses that same port. Explain that missing `PALACE_TEST_POSTGRES_URL` intentionally fails the Postgres Elixir test, that temp SQLite files and per-test Postgres schemas/records need no seed or accounts, and that `docker compose down -v` clears interrupted test state. Do not edit tests, code, CI, or manifests.

Done when the README layout assertion S2 passes and contributors can repeat the host setup with a free port. The README must not claim Hex publication or precompiled NIFs.
