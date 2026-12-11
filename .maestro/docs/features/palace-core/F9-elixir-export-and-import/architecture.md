# Elixir export and import
**Status:** Approved
**Feature:** F9 Elixir export and import (#13)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@789d927
**User-visible:** no — library API only; the PRD says F9 changes no user interface. There is no UX document, no sign-off sheet, and no seed data, throwaway accounts, feature flags, or product reset step. Every scenario is an automated test (`cargo test` for the NIF crate's own build, `mix test` for the binding); the Postgres case is gated on `PALACE_TEST_POSTGRES_URL` exactly as F8's Postgres test already is.

F9 lets an Elixir process call `export` and `import` against the same `Palace` handle F8 already wraps, moving one world's whole log as an opaque binary between the SQLite and Postgres backends F7 built in Rust. The PRD section is "F9. Elixir export and import" (Objectives item 6: "A host can move a world's history to another store and keep reading it"). This document is how F9 binds F7's two methods for Elixir; it adds no Rust domain behaviour and reopens neither F7's wire format nor F8's `ResourceArc`/`DirtyIo`/error-mapping/JSON-boundary decisions.

Depends on F7 (`Palace::export`, `Palace::import`, `ImportResult`, `PalaceError::ImportInvalid`/`ImportNotEmpty`) and F8 (`bindings/elixir`, `Palace.Native`, `PalaceResource`, `palace_error_term`, the `ResourceArc<PalaceResource>` handle, the `DirtyIo` scheduling convention, the Mix/CI/`layout.rs` wiring). Nothing else in the PRD depends on F9.

Verified on this tree at `789d927`: `crates/palace/src/palace.rs` (lines 104–117) has `pub fn export(&self, world: &str) -> Result<Vec<u8>, PalaceError>` and `pub fn import(&self, world: &str, document: &[u8]) -> Result<ImportResult, PalaceError>`, both already landed by F7. `ImportResult` (`crates/palace/src/model.rs` lines 246–251) has exactly one field, `head_seq: u64`, documented "Log head after import, or zero for an empty document." `PalaceError::code()`/`Display` (`crates/palace/src/error.rs`) already map `ImportInvalid` to `"import_invalid"` and `ImportNotEmpty` to `"import_not_empty"`; F9 adds no `PalaceError` variant. `bindings/elixir/native/palace_nif/src/lib.rs` wraps `Palace` in `struct PalaceResource(AssertUnwindSafe<Palace>)`, registers it once via `#[rustler::resource_impl] impl Resource for PalaceResource {}`, and every store-touching NIF (`open_sqlite`, `open_postgres`, `assert_nif`, `invalidate`, `revert`, `recall`, `recall_all`, `history`) is `#[rustler::nif(schedule = "DirtyIo")]`, taking `ResourceArc<PalaceResource>` first and returning `Result<SomeNifMap, ErrorMap>` built by the shared `fn palace_error_term(env: Env<'_>, error: PalaceError) -> ErrorMap`. `ErrorMap` is `#[derive(NifMap)] struct ErrorMap { code: Atom, message: String }`; nothing matches on `PalaceError` variants by name, so a later variant (there are none left after F7) needs no change here. Payload fields already cross the boundary as `Binary`/`Vec<u8>` via a small `fn bytes<'a>(env: Env<'a>, value: Vec<u8>) -> Binary<'a>` helper (`NewBinary::from_iter`), and `Palace.assert`/`Palace.recall` in `bindings/elixir/lib/palace.ex` already JSON-encode/decode payloads in Elixir before/after calling `Palace.Native`, never in Rust. `bindings/elixir/lib/palace/native.ex` is `use Rustler, otp_app: :palace, crate: :palace_nif, path: "native/palace_nif", features: (if Mix.env() == :test, do: ["test_support"], else: [])`, with one `def <name>(...), do: :erlang.nif_error(:nif_not_loaded)` stub per NIF. `bindings/elixir/test/palace_test.exs` and `bindings/elixir/test/postgres_test.exs` already exist with a shared `Palace.TestSupport` helper (`Support.world()`, `Support.assertion/2`); `postgres_test.exs`'s `setup_all` calls `System.fetch_env!("PALACE_TEST_POSTGRES_URL")`. `README.md` (lines 154–184) has an "## Elixir binding" section with one fenced `elixir` code block showing `open_sqlite`/`assert`/`recall`, and a "To build and test the binding locally" shell block; no export/import example exists yet. `crates/palace/src/layout.rs` lines 132–169 assert the Maestro test command string, `mix.exs`/`palace_nif/Cargo.toml`/`native.ex` contents, and the README code block's presence, but none of those assertions name `export`/`import`/`recall`, so F9 adding to the README or to `native.ex` does not conflict with an existing `layout.rs` string match. `.github/workflows/ci.yml` and `.maestro/config.yml` already run `cargo test && (cd bindings/elixir && mix test)` (F8); F9 adds no new CI step and no new test command.

## Decisions

### Two new NIFs, `export`/`import`, following F8's existing NIF shape exactly

```rust
#[rustler::nif(schedule = "DirtyIo")]
fn export(env: Env<'_>, handle: ResourceArc<PalaceResource>, world: String) -> Result<Binary<'_>, ErrorMap> {
    handle.0.export(&world)
        .map(|bytes| /* bytes(env, bytes) */)
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn import(env: Env<'_>, handle: ResourceArc<PalaceResource>, world: String, document: Binary<'_>) -> Result<ImportMap, ErrorMap> {
    handle.0.import(&world, document.as_slice())
        .map(|result| ImportMap { head_seq: result.head_seq })
        .map_err(|error| palace_error_term(env, error))
}
```

`ImportMap` is one more `#[derive(NifMap)] struct ImportMap { head_seq: u64 }`, the same pattern as `SeqMap`/`AssertMap`: `ImportResult` has exactly one field, so the map has exactly one key, matching the user-approved shape `{:ok, %{head_seq: n}}`. `export` returns `Binary<'_>` directly (via the existing `bytes(env, value: Vec<u8>) -> Binary<'_>` helper already defined in `lib.rs`), not a `NifMap` wrapper — `Palace::export`'s own return type is `Vec<u8>`, not a struct, and F8 already returns a bare `Binary` nowhere, but wrapping a single binary in a one-field map (`%{document: binary}`) would be a map for a value that is already a complete term. `import`'s `document` argument is `Binary<'_>`, the same type `assert_nif`'s `payload` argument already uses for a byte string crossing from Elixir, and `.as_slice()` is passed straight to `Palace::import` with no copy beyond what `as_slice`/`&[u8]` already requires. Both NIFs are `DirtyIo`, for the same reason every other store-touching NIF in F8 is: `export`'s `read_log` and `import`'s `import_log` each run inside a backend transaction that can block on SQLite's busy-timeout or a Postgres row lock (F7 architecture, "`Backend` gains `read_log` and `import_log`"), the same blocking shape F8's "One `ResourceArc<PalaceResource>` per open store" decision already requires `DirtyIo` for.

Rejected: a `#[derive(NifMap)]` wrapper around `export`'s binary (for example `%{document: binary}`). F7's `export` already returns the complete, self-contained value (`Vec<u8>`); the user-approved signature is `{:ok, binary}`, and a wrapping map would be a key for a value that needs no further destructuring, unlike `AssertMap`'s `fact_id`/`seq` pair.
Rejected: encoding or decoding the document bytes in Elixir (JSON walk, atom validation, or any transform) the way `Palace.assert`/`Palace.recall` do for payloads. F7's document is already JSON produced and consumed entirely inside Rust (`transfer::encode`/`decode_and_validate`); the Elixir side never inspects its shape, so there is no JSON-term boundary to validate here, unlike a payload. `Palace.export`/`Palace.import` pass the binary straight through, matching the user-approved "opaque binary" framing.
Rejected: a third Rustler type (an Elixir struct, a tagged tuple `{:palace_document, binary}`) for the document. The PRD's one criterion for F9 is "`import` returns `{:ok, _}`" and "`recall` results are equal" after a round trip; nothing asks the document to be distinguishable from any other binary, and a plain binary is what F7's own `Vec<u8>` already is once it crosses the NIF boundary.

### `Palace.export/2` and `Palace.import/3` are thin Elixir wrappers with no JSON step; a non-binary `document` argument is rejected before the NIF is called

```elixir
def export(handle, world), do: Native.export(handle, world)

def import(handle, world, document) when is_binary(document), do: Native.import(handle, world, document)
def import(_handle, _world, _document), do: {:error, %{code: :import_invalid, message: "document must be a binary"}}
```

`export/2` has nothing to validate on the way in (`world` is a plain string, the same as every other operation) and nothing to decode on the way out (the bytes are returned as-is, unlike `recall`'s payload). `import/3`'s guard exists because Rustler's `Binary<'_>` decoder, given a non-binary term, raises a `BadArg` exception inside the NIF rather than returning a typed error — F8's error-mapping decision ("Domain errors do not raise") only covers `PalaceError`-shaped domain failures reaching the NIF, and a non-binary `document` is a caller mistake Elixir can catch before any Rust call, the same way `Palace.assert`'s JSON-term guard rejects a bad payload before the NIF, rather than letting a decode failure raise past the boundary. The rejected call's error code is `:import_invalid`, reusing F7's own code for "this is not a document this library will accept," rather than inventing a second code for the same kind of caller error; it carries a `:message` key (unlike `:json_unsupported`), because here a real `PalaceError`-shaped error already has one and the PRD gives no reason for this one case to look different.

Rejected: matching `Palace.assert`'s `JSONTerm.validate/1` pattern for `document` (walking it as a JSON-decodable term). The document is an opaque binary, not a JSON-encodable Elixir term; there is no term to walk, only a type check that it is a binary at all.
Rejected: letting a non-binary `document` raise through to the NIF and rely on Rustler's panic-to-exception default (F8's "Rejected: raising a Rust panic... for domain errors" already covers `PalaceError`, not a Rustler argument-decode `BadArg`, which is a different failure path). A raised exception for a plain type mistake is a worse experience than a `{:error, _}` return the caller can match, and every other F8 operation that can fail returns a tuple, not a raise, for a condition the binding itself can check cheaply.
Rejected: a `request`-map argument (`%{world:, document:}`) mirroring `assert`'s map shape. `export`/`import` each have exactly two meaningful inputs beyond the handle (`world`, and for `import` the `document`); F7's architecture already rejected a one-field `ExportRequest` wrapper on the Rust side for the same reason, and the Elixir signature follows the user-approved `Palace.export(store, world)`/`Palace.import(store, world, document)` shapes directly, matching `invalidate`'s and `revert`'s existing two-argument-plus-map or plain-argument style rather than inventing a third calling convention.

## Reuse

- F7's `Palace::export`/`Palace::import`/`ImportResult`, called unchanged. F9 adds no Rust-side transfer, validation, or replay logic — every byte of the document is produced and consumed inside `crates/palace`, exactly as F7's own "Sequencing" section already anticipated ("F9's Elixir `export`/`import` wraps these two methods directly... F9 adds no new Rust-side shape").
- F8's `PalaceResource`, `ResourceArc<PalaceResource>`, `DirtyIo` scheduling, `palace_error_term`/`ErrorMap`, the `bytes(env, Vec<u8>) -> Binary<'_>` helper, and the `NifMap`-per-result-shape pattern (`SeqMap`, `AssertMap`, ... now `ImportMap`). F9 adds two NIFs and one struct in the same file, in the same style; it adds no new resource type, no new concurrency model, and no second error-mapping function.
- F8's `native.ex` stub pattern (one `:erlang.nif_error(:nif_not_loaded)` line per NIF) and `palace.ex`'s plain pass-through style already used by `open_sqlite`/`open_postgres`/`revert` (no payload, no JSON step) — `export`/`import` follow that same style, not `assert`'s JSON-aware style, because the document is already opaque bytes.
- F8's `Palace.TestSupport` helper (`Support.world()`, `Support.assertion/2`) in `bindings/elixir/test/palace_test.exs`'s existing setup, reused by the new SQLite round-trip test to build a world with one or more asserts before exporting it.
- F8's `postgres_test.exs` `setup_all`/`System.fetch_env!("PALACE_TEST_POSTGRES_URL")` gating, reused unchanged by the new cross-backend cases.
- F8's README "## Elixir binding" section and its existing `elixir` fenced example — F9 appends one more short example to the same section rather than adding a new top-level heading.
- none for a new resource type, a new scheduler choice, a document-shaped Elixir struct, a JSON walk over the document, or a new Maestro/CI step — each is covered above or rejected in Decisions; F9 needs none of them.

## Interfaces

Rust, in `bindings/elixir/native/palace_nif/src/lib.rs` (appended to the existing file; no new module):

```rust
#[derive(NifMap)]
struct ImportMap {
    head_seq: u64,
}

#[rustler::nif(schedule = "DirtyIo")]
fn export(env: Env<'_>, handle: ResourceArc<PalaceResource>, world: String) -> Result<Binary<'_>, ErrorMap>;

#[rustler::nif(schedule = "DirtyIo")]
fn import(env: Env<'_>, handle: ResourceArc<PalaceResource>, world: String, document: Binary<'_>) -> Result<ImportMap, ErrorMap>;
```

Elixir, in `bindings/elixir/lib/palace/native.ex` (two more stub lines) and `bindings/elixir/lib/palace.ex` (two more public functions):

```elixir
# native.ex
def export(_handle, _world), do: :erlang.nif_error(:nif_not_loaded)
def import(_handle, _world, _document), do: :erlang.nif_error(:nif_not_loaded)

# palace.ex
@spec export(reference(), String.t()) :: {:ok, binary()} | {:error, map()}
@spec import(reference(), String.t(), binary()) :: {:ok, %{head_seq: non_neg_integer()}} | {:error, map()}
def export(handle, world), do: Native.export(handle, world)
def import(handle, world, document) when is_binary(document), do: Native.import(handle, world, document)
def import(_handle, _world, _document), do: {:error, %{code: :import_invalid, message: "document must be a binary"}}
```

Boundaries. F9 adds no Rust domain type, no `PalaceError` variant, no SQL, and no migration — it calls F7's `Palace::export`/`Palace::import` exactly as written. It does not touch `crates/palace/src/transfer.rs`, `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/postgres/mod.rs`, `crates/palace/src/replay.rs`, or any conformance case in `crates/palace/tests/conformance/` — those stay F7's. It does not add a new resource type, a new `#[rustler::nif]` scheduling choice, a new Cargo feature, or a change to `bindings/elixir/native/palace_nif/Cargo.toml`. It does not change `.github/workflows/ci.yml`, `.maestro/config.yml`, or the Maestro test command — F8's `cargo test && (cd bindings/elixir && mix test)` already covers F9's new tests once they exist in the same `mix test` run. It does not add a `CONTRIBUTING.md` change — the existing Postgres setup instructions already cover the cross-backend test's needs.

Files changed: `bindings/elixir/native/palace_nif/src/lib.rs` (two NIFs, one `NifMap` struct), `bindings/elixir/lib/palace/native.ex` (two stub lines), `bindings/elixir/lib/palace.ex` (two public functions), `bindings/elixir/test/palace_test.exs` (SQLite round-trip and error cases), `bindings/elixir/test/postgres_test.exs` (cross-backend cases, gated as today), `crates/palace/src/layout.rs` (extend the existing README assertion to require the export/import example), `README.md` (one more short `elixir` example appended to the existing "## Elixir binding" section).
Files added: none — F9 needs no new file; every change lands in a file F8 already created.

## Data flow

**Export.** `Palace.export(handle, world)` calls `Palace.Native.export(handle, world)` directly, with no JSON step on either side. The call enters `palace_nif`'s `export` NIF on a dirty I/O scheduler thread (the same pool every other store-touching NIF already uses), calls `handle.0.export(&world)`, which runs F7's `read_log` plus `transfer::encode` entirely inside Rust, and returns `Vec<u8>` — the version-1 JSON document bytes, unchanged. The NIF wraps those bytes in a `Binary` via the existing `bytes` helper and returns `{:ok, binary}` to Elixir. No term inside those bytes is inspected or re-encoded by Elixir; the binary that reaches the caller is byte-identical to what `Palace::export` returned in Rust.

**Import.** `Palace.import(handle, world, document)` first checks `document` is a binary; a non-binary returns `{:error, %{code: :import_invalid, ...}}` with no NIF call, the same "reject before crossing the boundary" shape F8's JSON-term validator already uses for `assert`. A binary `document` goes to `Palace.Native.import(handle, world, document)`, enters the `import` NIF on a dirty I/O thread, and `document.as_slice()` is passed straight to `handle.0.import(&world, ...)`, which runs F7's `decode_and_validate` and `import_log` entirely inside Rust. On success, the NIF returns `{:ok, %{head_seq: n}}`; on a `PalaceError` (`import_invalid` for a malformed or structurally invalid document, `import_not_empty` for a non-empty destination, `empty_argument` for an empty `world`, or `store_unavailable`), `palace_error_term` builds the same `{:error, %{code:, message:}}` shape every other F8 operation already returns, with `code` the atom `error.code()` names — `import_invalid`/`import_not_empty` need no new match arm, because F8's error mapping is already generic over `code()`.

**Round trip (the PRD's own acceptance shape).** A caller holding two handles (one SQLite, one Postgres, or two SQLite handles on different files) calls `Palace.export(source_handle, world)`, gets `{:ok, bytes}`, calls `Palace.import(dest_handle, world, bytes)` on an empty world, gets `{:ok, %{head_seq: n}}`, then calls `Palace.recall(dest_handle, %{world:, observer:, subject:, at:})` with the same arguments as a `recall` taken on the source before the export, and the two `{:ok, result}` payloads are equal — this holds because F7's own round-trip invariant ("Export from store A, import into an empty world on store B... reproduces A's original `recall`/`recall_all`/`history` results") already guarantees it at the Rust level, and F9 changes no byte of the document or the recall result on the way through the NIF boundary.

Invariants:

- The bytes `Palace.export/2` returns to Elixir are exactly the `Vec<u8>` `Palace::export` returned in Rust — no re-encoding, no JSON walk, no term decode.
- The bytes `Palace.import/3` passes to Rust are exactly the binary the caller supplied — no transformation, so a document produced by this binding's own `export` (or by a Rust caller's `export`, or by hand-written JSON matching F7's documented shape) imports identically regardless of which language produced the bytes.
- A non-binary `document` never reaches the NIF; `Palace.Native.import/3` is only ever called with a binary.
- `head_seq` in `{:ok, %{head_seq: n}}` is exactly `ImportResult.head_seq` from Rust, unconverted.

## Failure handling

`import_invalid`: `document` fails Elixir's `is_binary` guard (binding-level, no NIF call — the message names the requirement, "document must be a binary"), or `document` is a binary but fails F7's `decode_and_validate` (malformed JSON, wrong version, bad timeline, a seq gap or duplicate, or a replay-level inconsistency — F7's own `ImportInvalid` conditions, unchanged). Both surface as `{:error, %{code: :import_invalid, message: ...}}`; the binding-level guard supplies its own message, the Rust-level failure supplies `PalaceError::Display`'s text via `palace_error_term`.

`import_not_empty`: returned by `Palace.Native.import/3` when the destination world already has a log entry, mapped through `palace_error_term` from F7's `PalaceError::ImportNotEmpty`, unchanged from how every other F8 domain error already reaches Elixir.

`empty_argument`: an empty `world` string to either `export` or `import` returns it via F7's existing `require_non_empty`, mapped the same generic way.

No Rust panic and no Erlang `raise` on any `PalaceError`-shaped path, matching F8's existing "Domain errors do not raise" guarantee — `export`/`import` add no new exception path, only two more NIFs returning the same `Result<_, ErrorMap>` shape every other F8 operation already returns. A non-binary `document` does not reach Rust at all, so it cannot raise there either; it is caught by the Elixir-level guard before any dirty-scheduler thread is spent on it, the same "reject before the NIF" shape F8's `json_unsupported` path already established for a different kind of caller mistake.

## Risks

- F9 adds no new dependency, no new Cargo feature, and no new `Cargo.lock` entry — unlike F6/F8's dependency-resolution risk, there is nothing here for a worker sandbox to need crates.io access for.
- F7's own "Risks" section already records that the document decodes entirely into memory before any write, and that it sets no document size limit. F9 does not add a size limit either, per the user-approved note ("whole document in memory (same as core); no size limit added"): an Elixir caller moving an unusually large world should expect `import`'s peak memory to be a small multiple of the document's size on both sides of the NIF boundary (once as the `Vec<u8>` Rust decodes, and transiently as the `Binary` term Elixir and Rust both hold a reference to), not streamed.
- The non-binary `document` guard is new Elixir-level behaviour this feature introduces (F8 had no precedent for a non-JSON-term argument needing a pre-NIF type check); a reviewer who wants `import/3` to instead let Rustler's own `BadArg` raise for this case, matching how F8 never added an equivalent guard for e.g. a non-string `world`, can say so before approval — this draft treats a non-binary `document` as equivalent in spirit to `json_unsupported`'s "catch it before the NIF" precedent rather than to an untyped-argument crash, because the user-approved description says the guard should return "an error consistently with F8 conventions."

### Open questions

None. The two-NIF shape mirroring F8's existing pattern, `ImportMap`'s single `head_seq` field, the plain-binary (non-map) `export` return, the Elixir-level non-binary-`document` guard and its `import_invalid` code, the no-JSON-step data flow, and the absence of any new dependency, resource type, or CI step are decided above as the user-approved approach. A reviewer who wants `import/3`'s non-binary case to raise instead of return an error tuple, or who wants a document size limit introduced here rather than left to a future feature, can say so before approval; the implementer otherwise follows this draft as written.

## Acceptance tests

| PRD | Test |
| --- | --- |
| "A world with memories on one backend; Elixir `export` runs and Elixir `import` loads that document into an empty world on the other backend; the import returns `{:ok, _}`." | `bindings/elixir/test/palace_test.exs`: SQLite-to-SQLite round trip — build a world with one or more asserts via `Support`, `Palace.export(handle, world)`, `Palace.import(dest_handle, other_world, document)` into a fresh handle/world, assert `{:ok, %{head_seq: _}}`. `bindings/elixir/test/postgres_test.exs`: SQLite-to-Postgres (and, where the implementer can open a second fresh schema, Postgres-to-SQLite) cross-backend case, gated on `PALACE_TEST_POSTGRES_URL` the same way the existing Postgres test is. |
| "That imported world; `recall` with the same arguments as a `recall` taken before the export; the two results are equal." | Same tests: capture `{:ok, before}` from `Palace.recall` on the source world before exporting, `{:ok, after}` from `Palace.recall` on the destination world with identical `world`/`observer`/`subject`/`at` arguments after importing, assert `before == after` (payload already JSON-decoded identically on both sides by `Palace.recall`'s existing decode step). |
| F7's `import_invalid`/`import_not_empty` (reused, not restated by the PRD's F9 lines, but needed so the binding's own new code paths are covered). | `bindings/elixir/test/palace_test.exs`: `Palace.import(handle, world, "not json")` returns `{:error, %{code: :import_invalid}}`; `Palace.import(handle, world, 123)` (non-binary) returns `{:error, %{code: :import_invalid, message: "document must be a binary"}}` with no NIF call; `Palace.import(handle, non_empty_world, valid_document)` returns `{:error, %{code: :import_not_empty}}`. |
| README's binding section documents export/import (implementer-level completeness, not a separate PRD line). | Extend `layout.rs`'s existing README assertion to require the "## Elixir binding" section to mention `Palace.export` and `Palace.import`; append a short `elixir` example to that section covering both calls. The assertion is automated S13 in the approved qa-plan. |

## Sequencing

F9 is the last sub-feature in its dependency chain (F7 and F8, both already landed on this tree at `789d927`); nothing in the PRD depends on F9. F10 (recall benchmark) depends only on F6 and is unaffected by F9 landing before or after it.
