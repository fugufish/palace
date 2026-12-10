# Elixir binding
**Status:** Draft
**Feature:** F8 Elixir binding (#12)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@c5f861015332332d9f7024d50e6b28a61bee2c57
**User-visible:** no — library API only; the PRD says F8 changes no user interface. It adds an Elixir package, not a product surface.

F8 lets an Elixir process call `open`, `assert`, `invalidate`, `revert`, `recall`, `recall_all`, and `history` against the same store F6 built, from many BEAM processes, without blocking the scheduler and without a transient lock error. The PRD section is "F8. Elixir binding". `export` and `import` are F9. This document is how F8 builds the binding on the F6 `Palace` handle; it adds no Rust domain behaviour.

No UX document and no sign-off sheet follow from the user-visible line: every F8 scenario is an automated test (`cargo test` for the NIF crate's own build, `mix test` for the binding). There is no seed data, no throwaway account, and no flag — a test opens its own SQLite file in a temp directory or its own Postgres schema the same way the Rust conformance suite does, and no product-facing reset step exists because there is no product surface.

Depends on F6 (`Palace`, `open_sqlite`, `open_postgres`, `PalaceError`, `Position`, the request/result structs in `model.rs`). F9 depends on this feature and on F7. F10 and F7 do not depend on F8 and are not touched by it.

Verified on this tree at `a166696`: `Palace` (`crates/palace/src/palace.rs`) is `Send + Sync` (not asserted by a trait bound in source, but every field — `Box<dyn Backend>` with `Backend: Send + Sync` — is), is not `Clone`, and exposes `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history` taking owned request structs from `model.rs` and returning `Result<_, PalaceError>`. `PalaceError` (`crates/palace/src/error.rs`) is `#[non_exhaustive]`, implements `std::error::Error` and `Display`, and `code()` returns the exact snake_case strings used in this document (`duplicate_start`, `invalidate_out_of_range`, `revert_target_missing`, `revert_target_inactive`, `revert_conflict`, `seq_out_of_range`, `fact_not_found`, `empty_argument`, `invalid_position`, `schema_too_new`, `import_invalid`, `import_not_empty`, `store_unavailable`). `Position` (`crates/palace/src/position.rs`) wraps `Vec<i64>`, with `from_vec`, `as_slice`, `to_bytes`, `from_bytes`; payloads are `Vec<u8>` everywhere in `model.rs`, with no JSON awareness in the core. `AssertRequest.key: Option<String>`, `RecallRequest.with_previous: bool` and `as_of_seq: Option<u64>`. `.github/workflows/ci.yml` has one job, one `cargo test` step, with `docker compose up -d --wait` before it and `PALACE_TEST_POSTGRES_URL` set on the `cargo test` step; it does not install Elixir. `crates/palace/src/layout.rs` (`ci_workflow_runs_cargo_test_on_rust_1_91`, lines 64–89) requires `compose` and `PALACE_TEST_POSTGRES_URL` and forbids `services:`, `mix test`, `elixir`, `--features`, `--all-features` in `ci.yml`, and `maestro_test_command_is_cargo_test` (lines 108–114) requires the literal `test_command: cargo test` in `.maestro/config.yml`. `.maestro/config.yml` line 7 is `workflow: {test_command: cargo test}`. `compose.yaml` maps `${PALACE_PG_PORT:-5432}:5432`; no Rust or Elixir code reads `PALACE_PG_PORT`. The root `Cargo.toml` workspace has one member, `crates/palace`. No `bindings/` directory exists yet.

Verified outside the tree, for this draft (fetched 2026-12-10): `rustler` 0.38.0 and 0.39.0 on crates.io both declare `rust_version = "1.91"`, matching the project's pinned toolchain exactly; 0.38.0 is also the newest release published to Hex as the companion Mix package `rustler`. `rustler` 0.38.0's own Cargo dependencies are `inventory`, `libc`, `libloading`, `rustler_codegen`, with one *build*-dependency, `regex-lite` — there is no build-time dependency that shells out to `erl` or needs Erlang headers installed to compile the crate; Rustler resolves NIF ABI symbols through `libloading` at load time, inside the BEAM, not at Rust compile time. This is why `cargo test` can build the new workspace member before any Elixir toolchain step runs in CI, matching the PRD's required step order (PRD line 221). Elixir 1.18 ships a built-in `JSON` module backed by the `:json` module new in OTP 27, with `encode/1`, `encode!/1`, `decode/1`, and `decode!/1`; the implementer must confirm `JSON.encode/1`'s exact non-raising failure shape for an atom the protocol does not cover (see Risks) before relying on it in the rejection path.

## Decisions

### A new workspace member, `bindings/elixir/native/palace_nif`, built from source

`bindings/elixir` is a Mix project (app name `:palace`, matching the design's packaging table). `bindings/elixir/native/palace_nif` is its own `Cargo.toml` (name `palace_nif`, `crate-type = ["cdylib"]`) and is added to the root `Cargo.toml`'s `members` list alongside `crates/palace`. It depends on `palace` by path (`{ path = "../../../../crates/palace", features = ["sqlite", "postgres"] }`) and on `rustler = "0.38"`. Both features are always on in this crate: the binding is one artifact that can open either backend, not two build variants gated on which Elixir caller needs which store; `crates/palace`'s own `default = ["sqlite"]` is unaffected because `palace_nif` is a separate crate with its own dependency declaration. `mix.exs` declares `{:rustler, "~> 0.38", runtime: false}` and no `rustler_precompiled` dependency. `bindings/elixir/lib/palace/native.ex` is `use Rustler, otp_app: :palace, crate: :palace_nif`, with no `:base_url`, `:crate_build_mode` override to a precompiled source, or `:mode` pinned to `:release` — Mix's own `:dev`/`:test`/`:prod` distinction is enough, and `mix test` always triggers a source build of `palace_nif` through Rustler's Mix compiler.

`cargo test` at the repository root now also builds `palace_nif` as a workspace member (it has no unit tests of its own; the Elixir-facing behaviour is exercised only by `mix test`). Because Rustler 0.38 does not need an Erlang install to compile, this build step does not require the later Elixir CI step to have run yet.

Rejected: `rustler_precompiled`. The PRD says v1 ships no precompiled NIF binary and that publishing is a later PRD (F8 criterion, PRD line 207; PRD "Out of scope").
Rejected: pinning `rustler` below 0.37 for a wider MSRV cushion. Every 0.37.2+, 0.38.x, and 0.39.0 release declares `rust_version = "1.91"`, the project's exact floor; an older release would not buy headroom and would carry less of Rustler's own bug-fix history.
Rejected: a feature flag on `palace_nif` mirroring `palace`'s `sqlite`/`postgres` split. The Elixir caller decides per call which `open_*` function to call; there is no Mix-time reason to compile only one backend into the shared library, and a split would double the binaries CI has to build.

### One `ResourceArc<PalaceResource>` per open store; every store-touching NIF is `schedule = "DirtyIo"`

`palace_nif` wraps `Palace` in a `struct PalaceResource(Palace)` registered once as a Rustler resource type. `open_sqlite(path: String)` and `open_postgres(url: String)` each call the matching `Palace::open_*`, wrap a successful handle in `ResourceArc::new(PalaceResource(palace))`, and return it to Elixir as an opaque term holding that `ResourceArc`. Every later call (`assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`) takes that resource as its first argument and is annotated `#[rustler::nif(schedule = "DirtyIo")]`. `open_sqlite` and `open_postgres` are `DirtyIo` too: `open_postgres` runs a blocking `Config::connect` and a migration transaction (F6 architecture, "Migrations" and "A write locks the world row"), and `open_sqlite` runs SQLite's own migration. None of the six operations or the two opens are safe to run on a normal BEAM scheduler, because each one can block on a SQLite busy-timeout (5s) or a Postgres row lock for an unbounded time (F6, "Positions stay `bytea`"; design "Writes and ordering"). `ResourceArc` is `Clone`, `Send`, and `Sync`, so many processes holding the same term and calling concurrently is exactly many threads calling `&Palace` concurrently, which the F3/F6 "two writers"/"20 writers" tests already establish is safe without an extra lock on the Elixir side.

Rejected: a `GenServer` that owns one `Palace` and serializes calls through its mailbox. That would turn Palace's own internal locking (the SQLite busy-timeout, the Postgres row lock) into a second, coarser serialization point, and it would make the 50-process criterion (PRD line 216) measure the GenServer's mailbox instead of Palace's concurrency.
Rejected: `schedule = "Normal"` with the NIF spawning a Rust thread and sending the result back via a message. Rustler's `DirtyIo` scheduler already exists for exactly this; a hand-rolled thread-and-message bridge would duplicate it for no behavioural gain and would need its own cancellation story.
Rejected: `schedule = "DirtyCpu"`. The work is a blocking I/O wait (SQLite file lock or a Postgres socket round trip and row lock), not CPU-bound; the PRD's own assumption list says "store-touching NIFs use the dirty I/O scheduler" (PRD, Assumptions).
Rejected: holding a `Mutex<Palace>` around the resource. `Palace` itself does not need one (F6 rejected a client-side mutex for the same reason), and adding one here would again serialize world B behind world A's lock, defeating the point of F6's per-world Postgres lock and SQLite's own serialization.

### Payload JSON is encoded and validated on the Elixir side; the NIF only ever sees bytes

`Palace.assert/2` and friends, in `bindings/elixir/lib/palace.ex`, take an Elixir term as `payload`, call `JSON.encode(payload)` (Elixir's built-in `JSON` module, Elixir 1.18+), and on success call the NIF with the resulting binary. On failure — an atom other than `true`, `false`, or `nil`, a tuple, a PID, a reference, or anything else the `JSON.Encoder` protocol does not cover — `Palace.assert/2` returns `{:error, %{code: :json_unsupported}}` without calling the NIF at all. This is why the PRD criterion "the log head is unchanged" (PRD line 211) holds trivially: the rejected call never reaches Rust, so there is nothing for the core to roll back. On the way out, `Palace.recall/2` and the other readers call `JSON.decode!(bytes)` on each returned payload before handing the term back to the caller. The core crate never sees a JSON concern; `AssertRequest.payload` and `Memory.payload` stay `Vec<u8>` all the way through the NIF boundary, matching the PRD's "the core stores payloads as raw bytes" constraint and F6/F7's existing treatment of payloads as opaque bytes.

`{:error, %{code: :json_unsupported}}` carries no `:message` key, unlike every other error map in this binding. This exact shape is the literal PRD text (PRD line 211); it is deliberately inconsistent with the `%{code:, message:}` shape in the next decision, because this error is manufactured in Elixir before a Rust call exists to supply a message.

Rejected: encoding in Rust with `serde_json` behind the NIF boundary. The PRD is explicit that "the binding encodes JSON" (PRD, Constraints) as opposed to the core, and keeping the JSON concern in Elixir means a non-JSON term is rejected before a dirty scheduler thread is spent on it, and before any bytes cross the NIF boundary.
Rejected: accepting raw Elixir terms through Rustler's own term encoder (no JSON at all), relying on `rustler::Encoder`/`Decoder` for arbitrary terms and storing an Erlang external term format blob as the payload. That would make a payload unreadable from Rust, from a future non-Elixir binding, or from a dump of the SQLite file with a text editor, which is exactly what the PRD's JSON requirement is for (design "Packaging": "so another language can read the same store later").
Rejected: validating JSON-compatibility by walking the term in Rust after decoding a tentative encoding. `JSON.encode/1` already is that walk; duplicating it in Rust would be two implementations of one check.

### Error mapping is generic over `PalaceError::code()`, not a fixed match arm list

Every NIF that can return a `PalaceError` does so as `{:error, %{code: Atom, message: Binary}}`, built by one Rust helper, `fn palace_error_term(env: Env, error: PalaceError) -> Term` in `palace_nif/src/lib.rs`, which creates the atom from `error.code()` (already the snake_case string: `"duplicate_start"`, `"invalidate_out_of_range"`, `"revert_target_missing"`, and so on) via `rustler::types::atom::Atom::from_str`, and the message from `error.to_string()` (its `Display` impl). No match statement lists the variants. Because `PalaceError` is `#[non_exhaustive]` (F2's decision, unchanged by F6), a later Rust-side addition to the enum — for example a new `export`/`import` error in F9 — needs no change on the Elixir side of this mapping to show up as a new atom; the binding does not re-close `#[non_exhaustive]` by hand.

Rejected: a hand-written Elixir `case` or Rust `match` mapping each `PalaceError` variant to a literal atom. That duplicates `code()`, and under `#[non_exhaustive]` a reviewer could add a Rust variant without being forced to touch this file, silently falling through to a generic "unknown error" case instead of the variant's real atom.
Rejected: raising a Rust panic (and letting Rustler turn it into an Erlang exception) for domain errors. The PRD says "Domain errors do not raise" (PRD line 214); only the catch-all of a genuine Rust bug — a type conversion panic, not a `PalaceError` — should surface as an Elixir exception, and that is Rustler's existing default panic-to-exception behaviour, unchanged here.

### Positions are plain Elixir integer lists; a `DateTime` helper is the only encoding added

A position crosses the NIF boundary as `Vec<i64>`, via Rustler's built-in `Encoder`/`Decoder` for `Vec<T>` over a list term of integers — no wrapper struct, no JSON. `Palace.position_from_datetime/1` is pure Elixir: `fn position_from_datetime(%DateTime{} = dt), do: [DateTime.to_unix(dt, :microsecond)]`, matching the PRD's example (`2023-06-09T17:45:00Z` → `[1686332700000000]`, PRD line 212) without crossing into Rust at all; it is a convenience the binding ships next to `assert`/`recall`, not a NIF.

Rejected: encoding positions as JSON arrays like payloads. The PRD criterion (PRD line 213) passes `[2, 5]` in and expects the identical list back; a native Elixir list round-trips through Rustler's list encoder without an intermediate JSON array, and positions are already typed (`Vec<i64>`) on the Rust side, unlike payloads.
Rejected: a `Palace.Position` struct wrapping the list. The design and PRD both describe a position as "an ordered list of signed 64-bit integers" with no field names; a bare list is what F1–F7 Rust callers already pass as `Position::from_vec`, and a struct would be one more type for every caller to unwrap.

### The Maestro test command and CI gain Elixir without changing `cargo test`'s own meaning

`.maestro/config.yml`'s `workflow.test_command` becomes a two-step shell command: `cargo test && (cd bindings/elixir && mix test)`. `cargo test` keeps testing exactly what it tests today (plus the new `palace_nif` workspace member); `mix test` is additive and runs second, so a failing Elixir test fails the overall Maestro test command (PRD line 220) without changing what `cargo test` alone means to a Rust-only contributor. `.github/workflows/ci.yml` gets one more step after the existing `cargo test` step: `erlef/setup-beam@v1` with `elixir-version: "1.18"` and `otp-version: "27"`, followed by `cd bindings/elixir && mix deps.get && mix test`, with `PALACE_TEST_POSTGRES_URL` carried into that step's environment the same way it is set on the `cargo test` step today. This keeps the PRD's required order — `cargo test` with the Postgres URl set, then the Elixir tests (PRD line 221) — and keeps `ci.yml` free of `--features`/`--all-features` (layout's existing forbidden list, still enforced).

`crates/palace/src/layout.rs` changes in the same commit as the workflow and config edits, the same pattern F6 used when it allowed `compose`/`PALACE_TEST_POSTGRES_URL` into `ci.yml` (F6 architecture, "CI starts `compose.yaml`"): `ci_workflow_runs_cargo_test_on_rust_1_91` stops forbidding `mix test` and `elixir`, starts requiring them (and requiring `erlef/setup-beam`, `elixir-version`, `otp-version`), and keeps forbidding `services:`, `--features`, `--all-features`. `maestro_test_command_is_cargo_test` is renamed (or its body replaced) to assert the new two-step literal instead of the old exact-match string; it keeps asserting that `cargo test` appears first and `mix test` appears after it in the string, so a future edit cannot silently reorder them.

Rejected: a separate Maestro-only Elixir test command, leaving `.maestro/config.yml`'s single `test_command` as `cargo test`. The PRD requires one command whose failure covers both suites (PRD line 220); a second, uninvoked command would not fail the process Maestro checks.
Rejected: a GitHub Actions matrix job for Elixir, parallel to the Rust job. The PRD's CI criterion (PRD line 221) is one job that runs `cargo test` and then the Elixir tests, "in that order, from source" — a parallel job would not guarantee that order and would need the Postgres compose service twice.
Rejected: installing Elixir before `cargo test` in CI. Nothing in `palace_nif`'s build needs it (Decisions, "A new workspace member"), and installing it first would hide a regression where `palace_nif` quietly started depending on an Erlang install to compile — the PRD's ordering is also evidence of this, since it has `cargo test` running before Elixir exists on the runner.

### Cargo.lock for the new dependencies is a controller/host action, not a worker action

Adding `rustler`, `rustler_codegen`, `inventory`, `libloading`, `regex-lite`, and their transitive dependencies to the workspace changes `Cargo.lock`. Per the recorded project constraint, a Maestro worker sandbox cannot reach crates.io; whoever lands this feature must run `cargo fetch` (or `cargo build`/`cargo test`) once from the controller or another host with registry access before a worker can build `palace_nif` with `--offline`, the same arrangement F6 needed for its new Postgres dependencies. This draft does not change how that arrangement works; it only adds more crates to the same list.

Rejected: vendoring `rustler`'s source tree into the repository to avoid the registry dependency. That would fork a crate this project does not intend to modify, and it would need re-vendoring on every Rustler upgrade.

## Reuse

- F2–F6's `Palace`, `PalaceError` (including `#[non_exhaustive]` and `code()`), `Position`, and every request/result struct in `model.rs`. The NIF calls these directly; it adds no Rust domain type.
- F6's `open_postgres` and its existing failure mapping (`store_unavailable` for a closed port, a bad URL, or a migration failure) — the NIF's `open_postgres` wraps it unchanged.
- F1's CI job skeleton (`checkout`, `dtolnay/rust-toolchain@1.91`, `ubuntu-latest`) and F6's `docker compose up -d --wait` step — this feature appends one more step, it does not replace the existing ones.
- F6's `layout.rs` pattern of relaxing a forbidden-string assertion and adding a required-string assertion in the same commit that changes `ci.yml`.
- none for a shared Rust↔Elixir error-mapping crate, a GenServer wrapper, or a second JSON implementation inside Rust — those are rejected above.

## Interfaces

Rust, in `bindings/elixir/native/palace_nif/src/lib.rs` (crate-private except where `#[rustler::nif]` exports a symbol Elixir calls by name):

```rust
struct PalaceResource(palace::Palace);

#[rustler::nif(schedule = "DirtyIo")]
fn open_sqlite(path: String) -> Result<ResourceArc<PalaceResource>, Term>;

#[rustler::nif(schedule = "DirtyIo")]
fn open_postgres(url: String) -> Result<ResourceArc<PalaceResource>, Term>;

#[rustler::nif(schedule = "DirtyIo")]
fn assert(
    handle: ResourceArc<PalaceResource>,
    world: String, observer: String, subject: String,
    key: Option<String>, at: Vec<i64>, payload: Binary,
) -> Term; // {:ok, %{fact_id: non_neg_integer, seq: non_neg_integer}} | {:error, %{code:, message:}}

// invalidate, revert, recall, recall_all, history follow the same shape:
// typed arguments in, a Term out that is {:ok, _} or palace_error_term(env, error).
```

Elixir, in `bindings/elixir/lib/palace.ex` and `bindings/elixir/lib/palace/native.ex`:

```elixir
defmodule Palace.Native do
  use Rustler, otp_app: :palace, crate: :palace_nif
  def open_sqlite(_path), do: :erlang.nif_error(:nif_not_loaded)
  def open_postgres(_url), do: :erlang.nif_error(:nif_not_loaded)
  def assert(_handle, _world, _observer, _subject, _key, _at, _payload), do: :erlang.nif_error(:nif_not_loaded)
  # invalidate/3, revert/2, recall/5, recall_all/4, history/3 follow the same stub pattern.
end

defmodule Palace do
  @spec open_sqlite(Path.t()) :: {:ok, reference()} | {:error, map()}
  @spec open_postgres(String.t()) :: {:ok, reference()} | {:error, map()}
  @spec assert(reference(), map()) :: {:ok, map()} | {:error, map()}
  # assert/2 JSON-encodes :payload before calling Palace.Native.assert/7;
  # recall/2 and recall_all/2 JSON-decode each returned memory's payload.
  @spec position_from_datetime(DateTime.t()) :: [integer()]
end
```

Boundaries. F8 adds no Rust domain type, no `PalaceError` variant, no SQL, and no migration. It does not implement `export` or `import` (F9). It does not touch `crates/palace/src/sqlite/`, `crates/palace/src/postgres/`, `crates/palace/src/replay.rs`, or any conformance case in `crates/palace/tests/conformance/` (F7's and F10's territory stays theirs: F7 touches only `crates/palace` and the README status line; F10 adds its own example and a README "Benchmark" subsection). It does not change `crates/palace/Cargo.toml` or its `[features]`/`[dependencies]` tables — `palace_nif` is a separate manifest. It does not add a `rustler_precompiled` dependency or a `checksum-*.exs` file.

Files added: `Cargo.toml`'s `members` gains `"bindings/elixir/native/palace_nif"`; `bindings/elixir/mix.exs`, `bindings/elixir/lib/palace.ex`, `bindings/elixir/lib/palace/native.ex`, `bindings/elixir/test/palace_test.exs` (and a Postgres-specific test file), `bindings/elixir/native/palace_nif/Cargo.toml`, `bindings/elixir/native/palace_nif/src/lib.rs`.

Files changed: root `Cargo.toml` (`members`), `Cargo.lock` (by the manifest resolve), `.github/workflows/ci.yml`, `.maestro/config.yml`, `crates/palace/src/layout.rs`, `README.md` (a binding section), `docs/README.md` (F8's status line), `CONTRIBUTING.md` (how to run `mix test` locally, including `PALACE_PG_PORT`/`PALACE_TEST_POSTGRES_URL` for the Postgres Elixir cases).

## Data flow

A caller starts `Palace.open_sqlite(path)` or `Palace.open_postgres(url)` from any Elixir process. The call enters `Palace.Native`, crosses into Rust on a dirty I/O scheduler thread, runs `palace::Palace::open_sqlite`/`open_postgres` exactly as a Rust caller would (F2's SQLite migration, or F6's single `Config::connect` plus migration transaction and pool build), and on success wraps the handle in a `ResourceArc` that comes back to Elixir as an opaque reference. Nothing is cached on the Elixir side; the resource term is the only state a caller holds, matching F6's "no state between calls" reading for the Rust handle it wraps.

`Palace.assert(handle, %{world:, observer:, subject:, key:, at:, payload:})` JSON-encodes `payload` in Elixir, then calls `Palace.Native.assert/7` with the resource, the plain strings, `at` as a list of integers, and the encoded bytes as a `Binary`. That call runs on a dirty I/O scheduler thread, builds an `AssertRequest`, calls `Palace::assert`, and returns `{:ok, %{fact_id:, seq:}}` or a `PalaceError`-derived error term. `recall`/`recall_all`/`history` are the mirror: Rust returns raw payload bytes inside the result, and `Palace.recall/2` JSON-decodes each memory's payload before handing the Elixir-level result back to the caller. `invalidate` and `revert` carry no payload and need no JSON step.

Worked example, many processes, one handle. Fifty Elixir processes each hold the same `ResourceArc` term (from one `open_sqlite` call) and each call `Palace.assert/2` with a distinct `subject`. Each call is independently scheduled onto a dirty I/O thread; Rust's own SQLite busy-timeout (F2/F3) or Postgres row lock (F6) serializes the actual writes exactly as it does for fifty native Rust threads calling the same `&Palace`. The BEAM's normal schedulers are never touched by any of the fifty calls, so an unrelated process doing CPU work on a normal scheduler is unaffected the whole time.

Worked example, one call blocked, one process free. A raw session (SQLite: a second connection holding the file lock past the busy-timeout window set up by the test; Postgres: `SELECT ... FOR UPDATE` on the world's row, as F6's `world_lock_blocks_only_that_world` test already does from Rust) is held open while an Elixir process calls `Palace.assert/2` on that world. That call occupies one dirty I/O scheduler thread for as long as the raw session holds its lock. A second, unrelated Elixir process performing bounded work (for example summing a list) on a normal scheduler completes well within that window, because dirty I/O threads are a separate pool from normal schedulers.

Invariants:

- A `ResourceArc<PalaceResource>` is the only state Elixir holds between calls; the pool or SQLite connection it wraps is F6/F2's, not new state the binding adds.
- Every call that can block on the store runs on a dirty I/O scheduler thread, never on a normal one.
- A payload is JSON bytes inside the core's `Vec<u8>` and a decoded Elixir term everywhere above `Palace.Native`; the NIF boundary never sees a term that is not already bytes.
- A `PalaceError`'s atom is always `error.code()`; no second list of atom names exists to drift from it.
- `json_unsupported` never reaches Rust: the log head is unchanged because no call was made.

## Failure handling

`json_unsupported`: `Palace.assert/2` (and any other writer taking a payload) calls `JSON.encode/1` before touching the NIF. On failure it returns `{:error, %{code: :json_unsupported}}` and makes no NIF call. The PRD does not require a `:message` key here (PRD line 211), and this draft does not add one, to keep the shape exactly what the PRD states.

Every `PalaceError` the core can return (`duplicate_start`, `invalidate_out_of_range`, `revert_target_missing`, `revert_target_inactive`, `revert_conflict`, `seq_out_of_range`, `fact_not_found`, `empty_argument`, `invalid_position`, `schema_too_new`, `import_invalid`, `import_not_empty`, `store_unavailable`, and any later `#[non_exhaustive]` addition): the NIF returns `{:error, %{code: atom_from_code(), message: display_string()}}`. No Rust panic and no Erlang `raise` on this path (PRD line 214). The underlying Rust-level rollback behaviour (the log head unchanged on a rejected write) is F2–F6's, unchanged by this binding.

`PALACE_TEST_POSTGRES_URL` unset: `mix test`'s Postgres test module reads the variable in its `setup`/`setup_all` callback and raises (via `System.fetch_env!/1` or an equivalent explicit check) with a message naming `PALACE_TEST_POSTGRES_URL`, failing those test cases and therefore the `mix test` process, the same shape as the Rust-side `require_test_url` helper F6 added. The SQLite Elixir tests do not read this variable and are unaffected.

A genuine Rust panic inside a NIF (a bug, not a `PalaceError`) is Rustler's existing default: the panic is caught at the NIF boundary and surfaces to the calling Elixir process as a raised exception, not a crash of the whole BEAM VM. This draft adds no custom panic handling; it relies on Rustler's default because the PRD's "domain errors do not raise" guarantee is only about `PalaceError`, not about defects.

## Risks

- Elixir's `JSON.encode/1` non-raising failure contract (does it return `{:error, reason}`, or only `encode!/1` raises and `encode/1` always returns `{:ok, iodata}` for anything the protocol does not reject outright) is asserted here from documentation knowledge, not from running it in this sandbox. The implementer must confirm the exact function and match pattern against Elixir 1.18's `JSON` module before relying on it for the `json_unsupported` path; if `encode/1` does not exist or behaves differently, the equivalent is `try: {:ok, JSON.encode!(term)} rescue _ -> {:error, :json_unsupported}`, which is behaviourally the same decision, just a different Elixir idiom.
- Building `palace_nif` without an Erlang/Elixir toolchain installed (so `cargo test` can run before the CI workflow's Elixir step) rests on Rustler 0.38's dependency graph having no build-time Erlang lookup, confirmed from the published crate's dependency list on crates.io, not from compiling it in this sandbox (worker sandboxes cannot reach crates.io; see `[[palace-worker-sandbox-limits]]`). If Rustler's build script does probe for `erl` in some environments this draft did not observe, the fallback is to move the `erlef/setup-beam` step before `cargo test` in `ci.yml`, which only changes step order, not any decision in this document.
- `palace_nif` always compiles both `sqlite` and `postgres` support into one artifact. Every Elixir test run, including a contributor who only cares about SQLite, now needs `cargo` to resolve and build `postgres`, `r2d2`, and `r2d2_postgres` for that one crate even though compose/Postgres only has to be *running* for the Postgres-specific Elixir tests, not for every `mix test` invocation.
- The new dependency tree (`rustler`, `rustler_codegen`, `inventory`, `libloading`, `regex-lite`, and their transitive graph) needs a `Cargo.lock` update that a Maestro worker cannot perform offline; the controller or another host with crates.io access must run `cargo fetch`/`cargo build` once, mirroring the F6 risk already recorded for `postgres`/`r2d2`/`r2d2_postgres`.
- The dirty-scheduler criterion (PRD line 217) and the 50-process criterion (PRD line 216) are timing-sensitive integration tests. A slow CI runner could make a "bounded time" assertion flaky; the implementer should pick a generous bound (seconds, not milliseconds) the way F6's closed-port test used a 3-second literal bound rather than the library's internal timeout constant.
- `rustler_codegen`'s proc-macro expansion of `#[rustler::nif]` and `rustler::init!` has not been exercised against this exact `palace` request/result shape (structs with `Option<String>`, `Vec<u8>` via `Binary`, and `Vec<i64>`); a field type Rustler's derive cannot encode/decode directly (none are expected, but this is unverified in this sandbox) would need a small manual `Encoder`/`Decoder` impl, which does not change any decision above, only its implementation detail.

### Open questions

None. The workspace member and crate choice, the `ResourceArc`/`DirtyIo` concurrency model, the Elixir-side JSON boundary, the generic `code()`-based error mapping, the plain-list position encoding, the Maestro/CI step ordering, and the Cargo.lock resolution arrangement are decided above as the user-approved approach, refined with the crates.io/Hex research recorded in this document. A reviewer who wants a different Rustler version, a precompiled-NIF publishing step, or a payload encoding other than JSON can say so before approval; the implementer otherwise follows this draft as written. The `JSON.encode/1` exact signature (see Risks) is a verification task for the implementer, not an open decision.

## Acceptance tests

| PRD | Test |
| --- | --- |
| Line 207. `bindings/elixir` is a Mix project; `bindings/elixir/native/palace_nif` is a Rustler crate and a workspace member; the NIF compiles from source; no precompiled NIF binary. | `cargo test` at the repository root builds `palace_nif` as a workspace member (no `--features` flag needed, matching the existing `layout.rs` restriction). `mix.exs` contains no `rustler_precompiled` dependency; `layout.rs` gains an assertion reading `bindings/elixir/mix.exs` for that absence and for the `{:rustler, ...}` dependency line. |
| Line 208. The binding's README section shows opening a store and calling `assert` and `recall`. | `layout.rs` reads `README.md` and requires an Elixir code block (` ```elixir `) containing `Palace.open_sqlite`, `Palace.assert`, and `Palace.recall`. |
| Line 209. `mix.exs` and CI claim Elixir 1.18 and OTP 27. | `layout.rs` reads `bindings/elixir/mix.exs` for `elixir: "~> 1.18"` and reads `ci.yml` for `elixir-version: "1.18"` and `otp-version: "27"`. |
| Line 210. A map, list, string, boolean, nil, integer, and float round-trip through `assert`/`recall` on SQLite, stored as JSON bytes. | `bindings/elixir/test/palace_test.exs`: for each of those term shapes, `Palace.assert/2` then `Palace.recall/2` returns the same term; a raw read of the stored payload (via a test-only probe or by asserting the SQLite file's bytes are valid JSON) confirms JSON, not external term format. |
| Line 211. An atom other than `true`/`false`/`nil` as payload returns `{:error, %{code: :json_unsupported}}`; the log head is unchanged. | `bindings/elixir/test/palace_test.exs`: `Palace.assert(handle, %{..., payload: :not_json})` returns exactly that error shape; a following `Palace.history/3` call shows no new entry. |
| Line 212. The UTC instant `2023-06-09T17:45:00Z` converts to position `[1686332700000000]`. | `bindings/elixir/test/palace_test.exs`: `Palace.position_from_datetime(~U[2023-06-09 17:45:00Z]) == [1686332700000000]`. |
| Line 213. `[2, 5]` passed as a position round-trips through `assert`/`recall`. | Same test file: assert at `at: [2, 5]`, recall at the same position, assert the returned memory's position (surfaced by the test helper) is `[2, 5]`. |
| Line 214. `duplicate_start`, `invalidate_out_of_range`, and `revert_target_missing` each return `{:error, %{code:, message:}}` with `code` the Rust variant name; no raise. | `bindings/elixir/test/palace_test.exs`: provoke each (a second keyed assert at an existing start; an out-of-range `invalidate`; a `revert` on a nonexistent seq) and pattern-match the returned map's `:code` against `:duplicate_start`, `:invalidate_out_of_range`, `:revert_target_missing`, and assert no exception was raised (no `rescue` triggered). |
| Line 215. One SQLite world; `open`, `assert`, `invalidate`, `revert`, `recall` with `as_of_seq`/`with_previous`, `recall_all`, `history` with valid arguments each return `{:ok, _}`. | `bindings/elixir/test/palace_test.exs`: one sequential happy-path test calling every one of those seven operations and matching `{:ok, _}` on each. |
| Line 216. 50 processes asserting distinct facts into one world; `history` contains every fact; seqs contiguous from 1; fact ids match seqs. | `bindings/elixir/test/concurrency_test.exs`: `Task.async_stream` (or `spawn`+`Task.await`) across 50 processes, one `assert` each with a distinct `subject`; after `Task.await_many`, `Palace.history/3` has 50 entries with seqs `1..50` and each `fact_id == seq`. |
| Line 217. A store call blocked by a raw lock; an unrelated process on a normal scheduler finishes bounded work while the store call is still in flight. | `bindings/elixir/test/concurrency_test.exs`: hold a raw SQLite connection's exclusive lock (or a raw Postgres `SELECT ... FOR UPDATE`, gated on `PALACE_TEST_POSTGRES_URL`) open; spawn a process calling `Palace.assert/2` on that world (still in flight); spawn a second process summing a list on a normal scheduler and assert it returns within a short bound while the first `Task` is still pending; then release the raw lock and assert the first `Task` completes. |
| Line 218. `PALACE_TEST_POSTGRES_URL` unset fails `mix test`'s Postgres cases, naming the variable. | `bindings/elixir/test/postgres_test.exs`'s `setup_all` reads the variable and raises with that exact name in the message when it is missing or empty, the same pattern as F6's Rust-side helper. |
| Line 219. `PALACE_TEST_POSTGRES_URL` set to the Compose database; an Elixir `recall` against Postgres passes. | `bindings/elixir/test/postgres_test.exs`: `Palace.open_postgres(System.fetch_env!("PALACE_TEST_POSTGRES_URL"))`, one `assert`, one `recall`, equal payload. |
| Line 220. The Maestro test command runs `cargo test` then `mix test` in `bindings/elixir`; a failing Elixir test fails the command. | `layout.rs`'s updated config test: `.maestro/config.yml` contains `test_command:` with `cargo test` appearing before `mix test`, and both substrings present. Manually confirmed by the implementer running the command locally with one Elixir test forced to fail. |
| Line 221. A pull request runs plain `cargo test` with `PALACE_TEST_POSTGRES_URL` set and then the Elixir tests, in that order, from source. (CI) | `layout.rs`'s updated `ci_workflow_runs_cargo_test_on_rust_1_91`: `ci.yml` contains `run: cargo test` before `erlef/setup-beam`, which appears before `mix test`; `elixir-version`/`otp-version` are present; `services:`, `--features`, `--all-features` stay forbidden. |

## Sequencing

F9 (Elixir export and import) depends on this feature and on F7, and adds Elixir-level `export`/`import` calls to the same `Palace.Native` module and the same `ResourceArc` resource this feature defines; it does not need a new resource type or a new concurrency model, only two more `DirtyIo` NIFs and two more Elixir wrappers with no JSON payload step (export/import documents are JSON by F7's own decision, not re-encoded here).

This feature does not touch F7's area (`crates/palace`'s export/import code, once F7 lands, and the README status line F7 owns) or F10's area (the benchmark example and the README "Benchmark" subsection), beyond the shared files already listed under Interfaces (`ci.yml`, `.maestro/config.yml`, `layout.rs`, root `Cargo.toml`'s `members` list) that any sub-feature touching CI or the workspace must share. If F7 and F8 land in parallel branches, the `layout.rs` edits are likely to conflict on the same test function; whichever lands second should rebase onto the other's `layout.rs` change rather than both rewriting `ci_workflow_runs_cargo_test_on_rust_1_91` independently.
