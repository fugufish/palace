# Plan: Elixir export and import
**Status:** Approved
**Feature:** F9 Elixir export and import (#13)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@789d927

## Global constraints

Normative sources: PRD section "F9. Elixir export and import" at `789d927`, the amended `architecture.md` (Draft, pending re-approval), and `qa-plan.md` at `dd31428` (Approved, S1–S13). Follow their interfaces, decisions, and acceptance criteria; this plan assigns work and verification, it does not reopen either document. F7 supplies `Palace::export`, `Palace::import`, and `ImportResult` in Rust; F8 supplies the `bindings/elixir` crate, `PalaceResource`, `ResourceArc<PalaceResource>`, the `DirtyIo` scheduling convention, `palace_error_term`/`ErrorMap`, the `bytes(env, Vec<u8>) -> Binary<'_>` helper, `Palace.Native`'s stub pattern, and the existing Mix/CI wiring. F9 adds two NIFs, one `NifMap` struct, two Elixir public functions, two stub lines, and test coverage; it adds no new Rust domain type, no new `PalaceError` variant, no new dependency, no new Cargo feature, no new CI step, and no change to `.github/workflows/ci.yml` or `.maestro/config.yml` — F8's `cargo test && (cd bindings/elixir && mix test)` already runs F9's new tests once they exist.

There is no UX document: the PRD says F9 changes no user interface, and the qa-plan records all thirteen scenarios as automated with no user-facing ones. No seed data, throwaway accounts, feature flags, or service stubs are required. Elixir tests use `Palace.TestSupport`'s existing helpers and disposable SQLite files; Postgres cases reuse `postgres_test.exs`'s existing `System.fetch_env!("PALACE_TEST_POSTGRES_URL")` gate, following the qa-plan's `PALACE_PG_PORT`/`PALACE_TEST_POSTGRES_URL` convention. After an interrupted database run, `docker compose down -v` clears leftover test state.

Worker sandboxes cannot reach crates.io or hex.pm and cannot reach a host Postgres instance; local port 5432 is already in use, so any host-side Postgres check must pick a free `PALACE_PG_PORT` (for example `55432`) and set a matching `PALACE_TEST_POSTGRES_URL`. F9 adds no new Cargo or Mix dependency, so no lockfile-resolution gate between waves is needed — workers build with `cargo --offline` and the dependencies F8 already cached. CI runs Rust 1.91 and Elixir 1.18/OTP 27; implementation must use only APIs available at that floor. A worker without a reachable Postgres reports the Postgres-gated scenarios (S2, S3, S4, S6) as pending controller/CI verification rather than skipping or weakening them.

Task 1 is the sole task in Wave 1. It writes the failing assertions for all S1–S13 before any production behavior is filled in, plus the minimum NIF/Elixir stubs needed for both suites to compile and for failures to reach assertions, not to be vacuously green. Later tasks replace Task 1's stubs with real behavior; tasks within the same wave are file-disjoint. Every task uses the approved architecture and qa-plan for exact result shapes, boundaries, and scenario reachability. Workers commit when git metadata is writable; if the sandbox rejects git metadata writes, report the diff and let the controller commit before dependent work starts.

Parallel sibling boundaries: F7 owns `crates/palace` (`export`/`import`, `ImportResult`, `transfer.rs`, `replay.rs`, SQLite/Postgres backends) — do not edit it. F8 owns the rest of `bindings/elixir` not listed under a task below, the Mix/CI wiring, and the README's existing "## Elixir binding" heading and first example — do not restructure them. F10 owns the benchmark example and the README Benchmark subsection — do not touch it. F9 edits `crates/palace/src/layout.rs` only for the one README assertion this feature needs; it does not touch any other layout assertion, `.github/workflows/ci.yml`, or `.maestro/config.yml`.

## Waves

Wave 1 establishes red tests and the minimum compilable NIF/Elixir scaffolding. Wave 2 has independent, file-disjoint Rust NIF, Elixir wrapper, and documentation tasks that together implement every scenario Task 1's tests cover. After Wave 2, the controller runs `cargo test` and `(cd bindings/elixir && mix test)` — with `PALACE_TEST_POSTGRES_URL` set where a host Postgres is reachable — and opens the PR; the PR's CI run on Rust 1.91/Elixir 1.18/OTP 27/Postgres 16 is the independent full-suite gate. A worker's "done" means its assigned files satisfy the relevant assertions with available offline checks, with unavailable service-dependent checks reported for controller verification.

### Task 1. Write failing tests and minimal NIF/Elixir scaffolding
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** bindings/elixir/native/palace_nif/src/lib.rs, bindings/elixir/lib/palace.ex, bindings/elixir/lib/palace/native.ex, bindings/elixir/test/palace_test.exs, bindings/elixir/test/postgres_test.exs, crates/palace/src/layout.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11, S12, S13

Append stub Rust entry points to the existing `lib.rs`: an `export` NIF returning `Result<Binary<'_>, ErrorMap>` and an `import` NIF returning `Result<ImportMap, ErrorMap>` (one more `#[derive(NifMap)] struct ImportMap { head_seq: u64 }`), both `#[rustler::nif(schedule = "DirtyIo")]`; the existing `rustler::init!("Elixir.Palace.Native")` has no registration list, so the annotated functions are picked up without editing that call. Their bodies return a clearly-stubbed error (for example an `ErrorMap` naming `"not_implemented"`) rather than calling `Palace::export`/`Palace::import` — later tasks replace the body, not the signature. Append the matching two stub lines to `native.ex` exactly as the architecture's Interfaces section gives them (`def export(_handle, _world), do: :erlang.nif_error(:nif_not_loaded)` and `def import(_handle, _world, _document), do: :erlang.nif_error(:nif_not_loaded)`) — these are already their final form and no later task edits this file. Append minimal red stub public functions `export/2` and `import/3` to `palace.ex` (calling `Native.export`/`Native.import` is enough to compile; the non-binary guard and its `:import_invalid` shape can be filled in by Task 3) so the test files below can call `Palace.export`/`Palace.import` and compile against a real, if stubbed, signature.

Write the SQLite-only cases directly in `palace_test.exs`, reusing `Palace.TestSupport`'s existing helpers to build a populated world: S1 (export a populated SQLite world, import into an empty SQLite world, assert `{:ok, _}`), S5 (recall equality before export and after import, same arguments), S7 (recall equality including `as_of_seq` and `with_previous`), S8 (`head_seq` matches the imported log's head for a populated document, and is `0` for an empty document), S9 (importing garbage bytes returns `{:error, %{code: :import_invalid}}` and leaves destination state unchanged), S10 (importing a non-binary document returns `:import_invalid` with the binary-requirement message, without raising), S11 (importing a valid document into a non-empty destination returns `{:error, %{code: :import_not_empty}}` and preserves its existing history), and S12 (exporting an unknown world returns a valid empty document without creating world state, and importing that empty document succeeds with `head_seq: 0`). Write the cross-backend cases in `postgres_test.exs`, reusing its existing `setup_all`/`System.fetch_env!("PALACE_TEST_POSTGRES_URL")` gate unchanged: S2 (SQLite-to-Postgres), S3 (Postgres-to-SQLite), S4 (Postgres-to-Postgres, a different empty destination world/schema on the same backend), and S6 (recall equality after a Postgres-to-SQLite import). Every new test must fail for the right reason (the stubbed NIF/Elixir behavior), not for a compile error or a missing helper.

In `crates/palace/src/layout.rs`, extend `readme_demonstrates_elixir_binding` to require the "## Elixir binding" section to mention `Palace.export` and `Palace.import`, matching the architecture and approved qa-plan S13 — this is a failing test until Task 4 adds the example. Do not change any other assertion in `layout.rs`, and do not touch `.github/workflows/ci.yml` or `.maestro/config.yml` — F9 needs no new CI step.

Done when `cargo --offline test` and `(cd bindings/elixir && mix test)` build and run both suites with cached dependencies, the new tests fail for the stubbed implementation (not for a compile or load error), and existing F7/F8 tests remain green. If a host Postgres is unreachable, report S2/S3/S4/S6 as compiling and reaching the `PALACE_TEST_POSTGRES_URL` gate, not as skipped silently.

### Task 2. Implement the export/import NIFs
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** bindings/elixir/native/palace_nif/src/lib.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S8, S9, S11, S12

Replace Task 1's stubbed NIF bodies with the architecture's shape exactly: `export` calls `handle.0.export(&world)` and maps a successful `Vec<u8>` through the existing `bytes(env, value)` helper into a `Binary<'_>`, with no wrapping map; `import` calls `handle.0.import(&world, document.as_slice())` and maps a successful `ImportResult` into `ImportMap { head_seq: result.head_seq }`. Map every `PalaceError` through the existing `palace_error_term` helper unchanged — no new match arm, since F8's error mapping is already generic over `error.code()`, and F9 adds no `PalaceError` variant. Both NIFs stay `#[rustler::nif(schedule = "DirtyIo")]`, matching every other store-touching NIF in the file. Do not edit `native.ex`, `palace.ex`, any test file, `layout.rs`, or any Cargo manifest.

Done when the NIF crate builds with `cargo --offline test -p palace_nif` and the SQLite-side assertions in `palace_test.exs` (S1, S5, S7, S8, S9, S11, S12) pass end to end through Task 1's stubbed `Palace.export`/`Palace.import` (Task 3 may still be tightening the non-binary guard, which does not affect these cases since they all pass a binary). Run those relevant Mix test cases by line number while S10 is still red; the full Rust suite remains red at S13 until Task 4 updates the README and is gated after Wave 2. Report S2, S3, S4, and S6 as implemented but pending a reachable `PALACE_TEST_POSTGRES_URL` for local confirmation if one is unavailable in this sandbox.

### Task 3. Implement the Elixir wrapper's non-binary guard
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** bindings/elixir/lib/palace.ex
**Covers:** S10

Replace Task 1's stub `import/3` with the architecture's two-clause shape: `import(handle, world, document) when is_binary(document), do: Native.import(handle, world, document)` and a fallback clause returning `{:error, %{code: :import_invalid, message: "document must be a binary"}}` with no NIF call for a non-binary `document`. Leave `export/2` as the plain pass-through to `Native.export/2` already written in Task 1. Add the `@spec` lines the architecture's Interfaces section gives for both functions. Do not edit `native.ex`, any NIF file, any test file, `layout.rs`, or any manifest.

Done when the relevant S10 Mix test case passes (`Palace.import(handle, world, 123)` returns `{:error, %{code: :import_invalid, message: "document must be a binary"}}` without reaching the NIF). Run that case by line number; the full Rust and Mix suites are gated after Wave 2, once the NIF and README tasks are complete.

### Task 4. Document export/import in the README
**Role:** tech-writer
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** README.md
**Covers:** S13

Append one more short `elixir` fenced example to the existing "## Elixir binding" section (after the current `open_sqlite`/`assert`/`recall` example and before the "To build and test the binding locally" shell block), showing `Palace.export(handle, world)` and `Palace.import(dest_handle, world, document)` moving a world's memories, matching the architecture's "one more short example appended to the same section" decision. Do not add a new top-level heading, do not restructure the existing example, and do not edit `CONTRIBUTING.md`, `docs/README.md`, any test file, `layout.rs`, or any code file — F9 needs none of them.

Done when Task 1's extended `readme_demonstrates_elixir_binding` assertion (S13) passes under `cargo --offline test`.

## Final verification

After Wave 2, run `cargo test` and `(cd bindings/elixir && mix test)`; with a free `PALACE_PG_PORT` (for example `55432`) and matching `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:55432/palace`, confirm S2, S3, S4, and S6 locally, otherwise defer that confirmation to the PR's CI run. Open the PR once `cargo test` and `mix test` both pass with every S1–S13 assertion exercised.
