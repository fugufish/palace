# Export and import
**Status:** Approved
**Feature:** F7 Export and import (#11)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@a166696
**User-visible:** no — library API only; the PRD says F7 changes no user interface. There is no UX document, no sign-off sheet, and no seed data, throwaway accounts, feature flags, or product reset step. Every scenario is an automated library test; QA runs `cargo test` as F6 already requires (Postgres cases need `PALACE_TEST_POSTGRES_URL` pointed at `compose.yaml`, as today).

F7 adds `Palace::export` and `Palace::import`, moving one world's whole log as a version-1 JSON document between the SQLite and Postgres backends already built in F2–F6. The PRD section is "F7. Export and import", decided answer Q6, and Q3/Q4's existing `import_invalid`/`import_not_empty`/empty-world rules. This document is how F7 builds the document format and the two new `Backend` methods on the F6 store; it does not reopen F2–F6 mechanism.

Depends on F6 (`Palace`, the private `Backend` trait, `replay_pair`, `inactive_seqs`, `plan_keyed_assert`, `plan_invalidate`, `FactRow`, `HistoryEntry`, both backends, and `tests/conformance/`). F9 binds this operation pair for Elixir. F10 is unaffected.

Verified on this tree at `a166696`: `Backend` is the private object-safe trait in `crates/palace/src/palace.rs` (lines 8–23) with nine methods (`assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `worlds_rows`, `fact_rows`, `overwrite_fact_payload`) and no `export`/`import`. `PalaceError` (`crates/palace/src/error.rs`) already declares `ImportInvalid` (line 28, code `import_invalid`) and `ImportNotEmpty` (lines 29–30, code `import_not_empty`) with display text and `error.rs`'s own `expected`/test coverage (lines 100–101); F7 adds no `PalaceError` variant. `model.rs` already has `HistoryEntry` (lines 221–244: `seq`, `op`, `target_seq`, `timeline`, `observer`, `subject`, `key`, `at`, `payload`, `recorded_at`) and the `#[doc(hidden)]` `FactRow` (lines 256–279: `fact_id`, `observer`, `subject`, `key`, `timeline`, `payload`, `valid_from`, `valid_to`); both shapes already carry everything export/import need, so F7 adds no sibling struct for the wire format, only a new `ImportResult`. `replay.rs` exposes `pub(crate)` `LogEntry`, `ReplayedFact`, `ReplayError`, `inactive_seqs`, and `replay_pair` (lines 12–146), all backend-neutral and already shared by F3–F6. `Op` (`model.rs` lines 209–219) is `#[non_exhaustive]` with three variants and is not `Serialize`/`Deserialize`. `crates/palace/Cargo.toml` has only `rusqlite`, `postgres`, `r2d2`, `r2d2_postgres` under `[dependencies]` (lines 9–13); no `serde`, `serde_json`, or `base64`. `Cargo.lock` has `base64` 0.23.1 (lines 23–25) and `serde` 1.0.230 (lines 777–779) already resolved (pulled in transitively by `rusqlite`/`postgres`), but no `serde_json` entry at all. `layout.rs`'s `workspace_matches_f1_floor` (lines 20–48) asserts the exact text of the `[dependencies]` and `[dev-dependencies]` table bodies, so adding a dependency line is a test-breaking change made in the same commit, as F6 did for its own three Postgres crates. `tests/conformance/suite.rs` is one `conformance_suite!` macro invoked as `suite::conformance_suite!(Sqlite)` and `suite::conformance_suite!(Postgres)` (`sqlite.rs`, `postgres.rs`); `cases::Harness` (`tests/conformance/cases.rs` lines 8–14) exposes `new`, `open`, `worlds_rows`, `fact_rows`, `overwrite_fact_payload`; `tests/conformance/canonical.rs::encode_recall` is `pub(super)` relative to the `tests/conformance.rs` crate root, so every sibling module (`cases`, `postgres`, `sqlite`) can call it via `super::canonical::encode_recall`. Postgres's write path (`crates/palace/src/postgres/mod.rs`, `PostgresBackend::write` lines 286–322) inserts `worlds (world, head_seq) VALUES ($1, 0) ON CONFLICT (world) DO NOTHING`, locks that row with `SELECT head_seq ... FOR UPDATE`, and closes with `UPDATE worlds SET head_seq = $2`; SQLite's `UPSERT_WORLD` (lines 110–111) is a single `INSERT ... ON CONFLICT(world) DO UPDATE`. Neither helper fits import unchanged, because import's head jump is `0 → N` for `N` possibly greater than 1, not the single-increment `head → head + 1` both helpers assume; F7 therefore writes its own transaction body, calling the same locking SQL by hand, not by reusing `write`/`with_immediate`.

Verified outside the tree, taken as given for this draft and to be re-checked by the implementer against MSRV before landing: `serde_json` 1.0.151 and 1.0.154 are present in the host Cargo cache but not in `Cargo.lock`, so a worker sandbox without crates.io access cannot resolve a new `serde_json` dependency itself ([[palace-worker-sandbox-limits]]). `serde_json`'s integer deserialization reads a JSON integer literal directly into the target integer type (`u64`, `i64`) without going through `f64`, so a `recorded_at` or `seq` value up to `u64::MAX` round-trips exactly; this matters only for interop with a strict JSON consumer outside Rust, which this project does not have in v1.

## Decisions

### A private `transfer` module owns the v1 JSON document; `Palace` exposes `export`/`import`

New file `crates/palace/src/transfer.rs`, `pub(crate)` (not re-exported). It defines two private serde structs, not shared with the public model:

```rust
#[derive(serde::Serialize, serde::Deserialize)]
struct TransferDocument {
    version: u32,
    entries: Vec<TransferEntry>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct TransferEntry {
    seq: u64,
    op: String,            // "assert" | "invalidate" | "revert"
    target_seq: Option<u64>,
    timeline: String,      // must be "main"
    observer: String,
    subject: String,
    key: Option<String>,
    at: Vec<i64>,          // Position::as_slice() / Position::from_vec()
    payload: String,       // standard base64 (base64 crate's `general_purpose::STANDARD`)
    recorded_at: u64,      // Unix epoch milliseconds, plain JSON integer
}
```

Field order in the struct is the field order `serde_json` writes, and matches the order the PRD and this feature's task both list: `seq`, `op`, `target_seq`, `timeline`, `observer`, `subject`, `key`, `at`, `payload`, `recorded_at`. There is no `facts` field and no `world` field. The document does not name the world it came from; `import(world, bytes)` takes the destination world from its own argument, so moving a world to a different name on the other store, or back into the same name, is the caller's choice, not something embedded in the bytes. `#[serde(deny_unknown_fields)]` is not set on either struct: an unrecognized top-level or per-entry key is ignored on decode, not rejected, so a document produced by a later minor version that adds an informational field still imports under today's rules as long as `version` stays `1`.

`op`, `at`, and `payload` are plain `String`/`Vec<i64>`/`String` rather than deriving `Serialize`/`Deserialize` on `Op`, `Position`, or `HistoryEntry` directly. `transfer.rs` converts by hand: `Op::Assert => "assert"` (the same three literals both backends already use in SQL and `parse_op`), `Position::as_slice()`/`Position::from_vec()`, and `base64::engine::general_purpose::STANDARD.encode/decode`.

`Palace` gains two public methods, next to `recall`/`history`:

```rust
impl Palace {
    pub fn export(&self, world: &str) -> Result<Vec<u8>, PalaceError>;
    pub fn import(&self, world: &str, document: &[u8]) -> Result<ImportResult, PalaceError>;
}
```

`export` takes a plain `&str`, like `probe_worlds_rows`, not a request struct: there is exactly one input beyond `self`, so a `ExportRequest { world }` wrapper would be a struct with one field and no behaviour. `import` takes `world` and the opaque document separately, for the same reason, plus the destination-naming point above.

`ImportResult` is a new `model.rs` struct, following the shape of `AssertResult`/`InvalidateResult`/`RevertResult` (a write returns the state its caller needs next, not only `()`):

```rust
/// The outcome of a successful import.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImportResult {
    /// Log head the destination world has after the import. `0` for an empty document.
    pub head_seq: u64,
}
```

The PRD's own line 199 ("a successful import whose highest seq is N, the next assert runs at `N+1`") is answered by a call the host can already make (`assert`, then check its `seq`); `head_seq` on `ImportResult` saves that round trip and matches every other write operation's convention of returning the number the caller is most likely to want next.

Rejected: a public `Document` or `LogEntry` Rust type exposing the parsed JSON. The PRD and the design keep the public API "data in, data out": callers move `Vec<u8>` between `export` and `import`, the same shape as a payload. A typed document would commit this feature to a Rust-shaped public surface before the Elixir binding (F9) has a chance to say what it needs.
Rejected: deriving `Serialize`/`Deserialize` on `Op`, `Position`, `HistoryEntry`, or `FactRow`. Those are public (or `#[doc(hidden)]` but exported) model types; deriving serde on them would make every future field addition a wire-format compatibility question. `TransferEntry` is the only thing serde touches, and it is private.
Rejected: embedding the source `world` name in the document and requiring `import`'s `world` argument to match it. The PRD's own round-trip criterion (line 196) imports into "empty Postgres" and "empty SQLite" without naming a world match requirement, and `export`/`import`'s signatures already let the caller choose. A stored name the caller must also pass, and that import then ignores or double-checks, adds a rule the PRD does not ask for.
Rejected: `#[serde(deny_unknown_fields)]`. The PRD's `import_invalid` conditions are malformed JSON, a bad version, a non-`main` timeline, and a seq gap or duplicate — not "an unrecognized field". Rejecting unknown fields would make a harmless future addition to the format a breaking change for every v1 reader.

### `Backend` gains `read_log` and `import_log`; validation and replay happen once, in `transfer.rs`, before either backend is called

```rust
pub(crate) trait Backend: Send + Sync {
    // existing nine methods, unchanged
    fn read_log(&self, world: &str) -> Result<Vec<HistoryEntry>, PalaceError>;
    fn import_log(
        &self,
        world: &str,
        entries: &[HistoryEntry],
        facts: &[FactRow],
    ) -> Result<(), PalaceError>;
}
```

`read_log` is `history` without the `observer`/`subject` filter: every log row for `world`, across every pair, in `seq` order, with each entry's own `recorded_at` as stored. It is a read (no transaction that creates a `worlds` row), the same shape as `history_in`/the Postgres `history` arm, just unfiltered. `export` is exactly:

```rust
pub fn export(&self, world: &str) -> Result<Vec<u8>, PalaceError> {
    require_non_empty("world", world)?;
    let entries = self.backend.read_log(world)?;
    Ok(transfer::encode(&entries))
}
```

`import` does the opposite split: all parsing, structural validation, and replay happen in `transfer::decode_and_validate`, a pure function over `&[u8]` that returns `Result<(Vec<HistoryEntry>, Vec<FactRow>), PalaceError>` — the exact rows a backend needs to write, computed once, with no SQL and no knowledge of either backend. `import` is then:

```rust
pub fn import(&self, world: &str, document: &[u8]) -> Result<ImportResult, PalaceError> {
    require_non_empty("world", world)?;
    let (entries, facts) = transfer::decode_and_validate(document)?;
    let head_seq = entries.last().map_or(0, |entry| entry.seq);
    self.backend.import_log(world, &entries, &facts)?;
    Ok(ImportResult { head_seq })
}
```

`decode_and_validate`, step by step, each failure returning `ImportInvalid` and touching no backend:

1. Parse `document` as `TransferDocument` with `serde_json::from_slice`. A parse error (malformed JSON, including a missing `version` or `entries` key, a `version` that is not a non-negative integer, or a `seq`/`recorded_at` that does not fit `u64`) is `ImportInvalid`.
2. `version` must equal `1`.
3. Convert every `TransferEntry` to a `HistoryEntry`: `op` must be exactly `"assert"`, `"invalidate"`, or `"revert"`; `timeline` must be exactly `"main"`; `observer` and `subject` must be non-empty; `key`, if present, must be non-empty; `payload` must be valid base64. Any failure here is `ImportInvalid` for that whole document — there is no partial import.
4. Sort the converted entries by `seq` and check they are exactly `1..=N` with no gap and no duplicate, where `N` is the entry count. (`N = 0` is the valid empty document from PRD line 200.) The sort is not just a check: the sorted order becomes the canonical `Vec<HistoryEntry>` this function returns, so a document whose JSON array happens not to list entries in ascending `seq` order still imports correctly (Q6's `import_invalid` conditions name a gap, a duplicate, a bad version, a bad timeline, and malformed JSON — not array order) and `entries.last()` is always the entry with `seq == N`, which `Palace::import` relies on for `ImportResult.head_seq`. `export`'s own `read_log` already returns ascending order (`ORDER BY seq` on both backends), so a document produced by this library's own `export` is already sorted and this step is a no-op reordering for it.
5. Group the converted entries by `(observer, subject)`. For each group, build a `Vec<replay::LogEntry>` (`seq`, `op`, `target_seq`, `key`, `at`, `payload` — `replay::LogEntry` has no `observer`/`subject`, by design, since it is already pair-scoped) and call `replay::inactive_seqs` then `replay::replay_pair`, the same two functions every backend's `revert` and historical `recall` already call. A `revert` whose `target_seq` is missing from its own group, targets a later seq, or has no entry at all in the document maps to `ImportInvalid` here (these are exactly the cases `inactive_seqs`/`replay_pair` already report as `ReplayError::Unavailable`/`StoreUnavailable`-shaped internal errors; `decode_and_validate` maps every one of them to `ImportInvalid`, because here they describe an untrusted document, not store corruption). A keyed `duplicate_start` or an `invalidate` outside its fact's held range — `ReplayError::Conflict` — is also `ImportInvalid`.
6. Convert each group's `Vec<replay::ReplayedFact>` into `FactRow`s (`fact_id = id`, `timeline = "main"`, `observer`/`subject` from the group key, `key`/`payload`/`valid_from`/`valid_to` copied over). Collect every group's rows into one `Vec<FactRow>`; order does not matter, since `import_log` writes them as a set.

`import_log` is then purely mechanical: one transaction that checks the destination is empty, inserts the given `entries` with their original `recorded_at`, inserts the given `facts`, and sets `head_seq`. No backend re-derives `facts` from `log`; the replay that produces `facts` ran once, in step 5/6 above, using the exact functions F3–F6 already use for the same purpose on live data. This is the PRD's "no per-backend replay logic" read literally: `replay_pair` is shared code already, and after this feature it is called from one place for import, not duplicated into `sqlite/mod.rs` and `postgres/mod.rs`.

Rejected: validating structure in `transfer.rs` but leaving replay to each `Backend::import_log` implementation. That would mean two call sites for the same `inactive_seqs`/`replay_pair` pair, with two chances to map their errors differently, for no benefit — neither backend's SQL is involved in replay today, and import does not change that.
Rejected: having `import_log` take the raw decoded document and do its own validation. The PRD's "no write on an invalid document" criterion is cheaper to guarantee from one pure function that returns before any `Backend` method is called, than from two SQL-backed implementations that must each remember to validate identically before opening a transaction.
Rejected: a public `ImportReport` carrying per-entry outcomes or a full re-`recall`. The PRD's criteria are checked by the caller re-reading with `recall`/`history`/the probes, as the conformance suite already does for every other operation; `import` reporting its own replay back would duplicate what `recall` already answers authoritatively.

### `import_log` runs in one transaction per backend; SQLite's existing exclusive lock is enough, Postgres takes the same world-row lock `write` uses, by hand

Both backends check destination emptiness as "does `log` have any row for this `world`", not "does `worlds` have a row" — a `worlds` row with `head_seq = 0` is not evidence of a prior write (F6's own invariant: a committed `worlds` row exists only if the world has a committed log entry, and a rolled-back insert of `head_seq` 0 does not count), and import's own empty-document case must not create a spurious one.

**SQLite.** `import_log` opens `with_immediate` (the same `BEGIN IMMEDIATE` every other SQLite write uses), which already holds the one file-level write lock for the whole body, so there is no separate row lock to take:

```sql
SELECT COUNT(*) FROM log WHERE world = ?1;
-- if > 0: return ImportNotEmpty, roll back, nothing written
-- else, for each entry (seq, op, target_seq, observer, subject, key, at, payload, recorded_at):
INSERT INTO log (world, seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at)
VALUES (?1, ?2, ?3, ?4, 'main', ?5, ?6, ?7, ?8, ?9, ?10);
-- for each fact row, the existing INSERT_FACT statement (timeline literal 'main' already baked in)
-- if entries is non-empty:
INSERT INTO worlds (world, head_seq) VALUES (?1, ?2)
    ON CONFLICT(world) DO UPDATE SET head_seq = excluded.head_seq;  -- the existing UPSERT_WORLD const
```

When `entries` is empty, the body does the `COUNT(*)` check, finds it `0`, and returns `Ok(())` with no further statement — no `worlds` row is touched, matching the empty-document case to the empty-world probe invariant.

**Postgres.** A non-empty import reuses the exact lock shape `PostgresBackend::write` already takes, but cannot reuse `write` itself because `write`'s closing `UPDATE worlds SET head_seq = $2` always sets `head_seq` to `head + 1` (one increment); import needs to set it to `N`, the last entry's `seq`, in one step from a world that starts at `head_seq = 0`:

```sql
INSERT INTO worlds (world, head_seq) VALUES ($1, 0) ON CONFLICT (world) DO NOTHING;
SELECT head_seq FROM worlds WHERE world = $1 FOR UPDATE;
SELECT COUNT(*) FROM log WHERE world = $1;
-- if > 0: roll back (which also removes the just-inserted head_seq 0 row, as F6 already documents
-- for any domain error after the ON CONFLICT insert), return ImportNotEmpty
-- else: the same per-entry log inserts and per-row fact inserts as SQLite, in $-placeholder form
UPDATE worlds SET head_seq = $2 WHERE world = $1;  -- $2 is the last entry's seq, not head + 1
```

An empty document on Postgres skips the lock preamble entirely and only reads:

```sql
SELECT COUNT(*) FROM log WHERE world = $1;  -- inside a read transaction, no FOR UPDATE, no insert
```

returning `ImportNotEmpty` if that count is non-zero, `Ok(())` otherwise, with no row ever written — the same empty-document-leaves-no-row guarantee as SQLite, reached by not taking the write lock at all rather than by taking and then not using it. A race between this read and a concurrent write to the same, currently nonexistent, world is possible in principle (the empty-document path takes no lock), but every outcome of that race still leaves the world in a state some caller's view is consistent with: either the concurrent write lands first and this call correctly reports `ImportNotEmpty`, or this call's read sees zero and returns `Ok` having written nothing, which is indistinguishable from the import having run before the concurrent write. No PRD criterion exercises concurrent import, so this is recorded as an accepted risk below, not solved with a new lock primitive for a case the suite does not test.

Rejected: reusing `PostgresBackend::write` by passing it a `seq` of `N` and ignoring the `head + 1` computation it does internally. `write`'s signature computes `seq` itself from the locked `head_seq` before calling its body; a caller cannot inject a different target `head_seq` without changing `write`'s contract for every other caller (`assert`, `invalidate`, `revert`, the payload-overwrite probe), none of which needs a multi-step jump.
Rejected: taking the world-row lock even for an empty-document import. The lock exists to serialize a seq-assigning write against other seq-assigning writes on the same world; an empty import assigns no seq and writes nothing, so there is nothing for the lock to protect, and the simpler "read, decide, return" path matches the "no write on this path" invariant more directly than "write a row, immediately decide not to use it, roll back".
Rejected: checking `worlds.head_seq == 0` instead of `COUNT(*) FROM log` to decide emptiness. `head_seq` is only ever observed in combination with the log it describes; a store that somehow has a `worlds` row with `head_seq = 0` but a stray `log` row (which should not happen under this library's own writes, but is exactly the kind of thing an import's own emptiness check exists to catch rather than assume away) would pass a `head_seq` check and fail the PRD's actual criterion, "a destination world that already has a log entry".

## Reuse

- F2–F6's `Palace`, the private `Backend` trait, `from_backend`, and `require_non_empty`. `export`/`import` are two more inherent methods and two more `Backend` methods, in the same shapes.
- F2's `HistoryEntry` and `#[doc(hidden)]` `FactRow`. Both already carry every field the wire format and the write side need; F7 adds no sibling struct for either.
- F3–F6's `replay::{LogEntry, ReplayedFact, ReplayError, inactive_seqs, replay_pair}`, called from `transfer::decode_and_validate` the same way `revert` and historical `recall` already call them. No backend re-implements any part of replay for import.
- F2/F3's `plan_keyed_assert`/`plan_invalidate` are not called directly by F7; they are reached through `replay_pair`, as F5/F6 already established as the one path into those planners for anything but a live incremental write.
- F2's error variants. `ImportInvalid` and `ImportNotEmpty` already exist with codes and display text; F7 adds zero `PalaceError` variants.
- F1's `Position::as_slice`/`Position::from_vec`/`Position::from_bytes`-adjacent encoding is not reused for the wire format's `at` field — `at` is a plain JSON integer array, not the sign-flipped-byte encoding `to_bytes`/`from_bytes` use for storage, because the PRD's own line 194 says "positions are integer lists", not "position bytes".
- F6's Postgres world-row lock *shape* (`INSERT ... ON CONFLICT DO NOTHING`, then `SELECT ... FOR UPDATE`) is reused by writing the same two statements again in `import_log`, not by calling `write` (see Decisions above for why `write` itself cannot be reused unchanged).
- `tests/conformance/canonical.rs::encode_recall` and `tests/conformance/cases.rs::Harness` are reused unchanged by the new conformance cases and by the cross-backend test.
- none for a `facts`-table field in the document, a public document type, a third way to encode `Op`/`Position` for JSON, or a shared SQL statement string between the two backends' `import_log` bodies — each is rejected above or follows F6's existing rule that SQL text is not shared across backends, only the Rust planners are.

## Interfaces

```rust
impl Palace {
    pub fn export(&self, world: &str) -> Result<Vec<u8>, PalaceError>;
    pub fn import(&self, world: &str, document: &[u8]) -> Result<ImportResult, PalaceError>;
}
```

`lib.rs` adds `mod transfer;` (crate-private, no `pub` — the JSON shape is not part of the public API) and `pub use model::ImportResult;` next to the other result types. `#![deny(missing_docs)]` stays satisfied by documenting `export`, `import`, `ImportResult`, and `ImportResult::head_seq`.

Crate-private additions:

- `crates/palace/src/transfer.rs`: `TransferDocument`, `TransferEntry` (both private), `encode(&[HistoryEntry]) -> Vec<u8>`, `decode_and_validate(&[u8]) -> Result<(Vec<HistoryEntry>, Vec<FactRow>), PalaceError>`, and `#[cfg(test)]` unit tests covering the exact JSON shape and every `ImportInvalid` path.
- `crates/palace/src/palace.rs`: two new `Backend` methods (`read_log`, `import_log`) and the two new inherent `Palace` methods.
- `crates/palace/src/model.rs`: `ImportResult`.
- `crates/palace/src/sqlite/mod.rs`: `read_log`/`import_log` on `SqliteBackend`, a new `LOAD_WORLD_LOG` query constant and a new `INSERT_LOG_ENTRY`-style parameterized insert (op is now a bound parameter, not a literal, because one call inserts all three kinds of entry), plus an `IMPORT_LOG_EXISTS` count query.
- `crates/palace/src/postgres/mod.rs`: `read_log`/`import_log` on `PostgresBackend`, the Postgres-syntax equivalents of the same three statements.

Boundaries. F7 does not touch `replay.rs`, `slot.rs`, `invalidate.rs`, `chain.rs`, `position.rs`, `error.rs`, either backend's `schema.rs`, or any existing query constant used by `assert`/`invalidate`/`revert`/`recall`/`recall_all`/`history`. It adds no new SQL index and no schema version bump on either backend — `facts` is still fully derived, so importing never needs a column `assert`/`invalidate`/`revert` do not already have. It does not change `.maestro/config.yml` or `.github/workflows/ci.yml` — `cargo test` already runs both suites, and F7 adds cases to the same suite rather than a new test command. It does not add a `README.md`/`CONTRIBUTING.md` change — no F7 criterion asks for one, unlike F6's Compose-setup criterion.

Files added: `crates/palace/src/transfer.rs`.
Files changed: `crates/palace/Cargo.toml` (new `serde`, `serde_json`, `base64` dependencies), `Cargo.lock` (resolve, not by hand), `crates/palace/src/lib.rs`, `crates/palace/src/palace.rs`, `crates/palace/src/model.rs`, `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/postgres/mod.rs`, `crates/palace/src/layout.rs` (the `[dependencies]` table-body literal in `workspace_matches_f1_floor` must gain the three new lines, in the same change, as F6 did for its own three crates — the test's exact-string assertion otherwise fails the moment the manifest changes), `crates/palace/tests/conformance/cases.rs`, `crates/palace/tests/conformance/suite.rs`, `crates/palace/tests/conformance/postgres.rs`.

## Data flow

**Export.** `Palace::export(world)` validates `world` is non-empty, then calls `Backend::read_log(world)`, a read-only query (no transaction that can create a `worlds` row) selecting every `log` row for that world across every observer/subject pair, ordered by `seq`, returning `HistoryEntry`s with their stored `recorded_at`. `transfer::encode` converts each to a `TransferEntry` (`Op` to its three-literal string, `Position` to `Vec<i64>` via `as_slice`, `payload` to standard base64) and serializes `{ "version": 1, "entries": [...] }` with `serde_json::to_vec`. An empty world's `read_log` returns an empty `Vec`, and `encode` of that is `{"version":1,"entries":[]}`, a valid document, with no backend call that could have created a `worlds` row.

**Import.** `Palace::import(world, document)` validates `world` is non-empty, then calls `transfer::decode_and_validate(document)` entirely in memory: parse, check `version == 1`, convert and check every entry's `op`/`timeline`/`observer`/`subject`/`key`/`payload`, check the sorted `seq`s are `1..=N` with no gap or duplicate, group by `(observer, subject)`, and run `inactive_seqs`/`replay_pair` per group — the same two functions `revert` and historical `recall` already run on live data, now run once over the whole document. Any failure anywhere in that function returns `ImportInvalid` with `Backend::import_log` never called, so the destination is untouched by construction, not by a rollback the caller has to trust. On success, `Palace::import` calls `Backend::import_log(world, &entries, &facts)`, which runs the one transaction described in Decisions: check `log` is empty for `world`, insert every entry's `log` row with its original `recorded_at`, insert every `FactRow`, and — only when `entries` is non-empty — set `head_seq` to the last entry's `seq`. `import` returns `ImportResult { head_seq }`.

**Round trip.** Export from store A, import into an empty world on store B, export from B, import into an empty world back on A (or a second world on A) reproduces A's original `recall`/`recall_all`/`history` results and fact ids, because: `read_log` on A returns exactly the rows A's own writers inserted (same `recorded_at`, same `seq`); `decode_and_validate` on B reconstructs the same `facts` via the same `replay_pair` A's own `revert` path already trusts; B's `import_log` writes those `log` and `facts` rows verbatim; B's `head_seq` becomes the same `N`; and a subsequent `export` from B reads back the same `seq`-ordered rows, now with B as the writer of record but byte-identical `log` content.

Invariants:

- A `worlds` row exists for a world only if that world has at least one committed `log` entry — including after `import_log`, which sets `head_seq` only when `entries` is non-empty and never otherwise touches `worlds`.
- `import` either writes nothing (any `ImportInvalid`, or `ImportNotEmpty`) or writes every entry and every fact row and sets `head_seq` once, inside one transaction. There is no partial import.
- `decode_and_validate` never calls a `Backend` method; `import_log` never calls `serde_json` or runs `replay_pair`. The split is total: one side knows the wire format and nothing about SQL, the other knows SQL and nothing about JSON.
- `facts` after a successful import equals `replay_pair` applied to the imported `log`, by construction — it is not merely consistent with it, since the inserted rows are literally `replay_pair`'s output, converted field-for-field.
- `fact_id` of an imported fact equals its asserting entry's `seq`, as the document carries it, unchanged — the PRD's "fact ids ... match the source" criterion is this invariant, not a recomputation.
- `PALACE_TEST_POSTGRES_URL` unset still fails `cargo test` by name, as F6 already arranges; F7 adds Postgres conformance cases to the same macro, not a new test entry point.

## Failure handling

`ImportInvalid`: `decode_and_validate` returns it for malformed JSON, `version != 1`, any entry with `timeline != "main"`, an empty `observer`/`subject`/present-and-empty `key`, invalid base64, a `seq` set that is not exactly `1..=N` with `N` the entry count, and any group whose `inactive_seqs`/`replay_pair` call fails (a `revert` targeting a missing or wrong-pair seq, a keyed `duplicate_start`, an `invalidate` outside its fact's held range, or a structurally inconsistent revert chain). None of these calls `Backend::import_log`; the destination is untouched because nothing was ever sent to it, not because a transaction rolled back.

`ImportNotEmpty`: returned by `Backend::import_log` from inside its own transaction, after checking `SELECT COUNT(*) FROM log WHERE world = ?` is non-zero. On Postgres this is checked under the same `worlds`-row lock a live write takes, and the roll back also removes the `head_seq = 0` row this same transaction may have just inserted via `ON CONFLICT DO NOTHING`, leaving the `worlds` row exactly as it was before the call, per F6's existing rollback rule. On SQLite the single `BEGIN IMMEDIATE` transaction rolls back entirely; nothing was written. In both cases `log`, `facts`, and `worlds` are unchanged.

`EmptyArgument`: `export`/`import` with an empty `world` return it before any backend call, via the existing `require_non_empty`.

`StoreUnavailable`: a SQL failure inside `import_log`'s transaction (a constraint violation on a row that `decode_and_validate` already judged consistent — this should not happen given validation ran first, but is not assumed impossible, exactly as every other write path already maps an unexpected SQL error to `StoreUnavailable` rather than panicking), a `u64`/`i64` conversion failure on a `seq`/`fact_id` too large to store, or a pool/connection failure on Postgres. `decode_and_validate` never returns `StoreUnavailable` — every failure inside it, including ones that look internally like the `ReplayError::Unavailable` the same functions return for store corruption on a live read, is mapped to `ImportInvalid`, because here the untrusted input is a document, not the store.

A crashed connection mid-`import_log` rolls back the in-flight transaction on both backends, the same as every other write; the previous `log`, `facts`, and `worlds` rows stay in place.

## Risks

- Postgres's empty-document `import_log` path takes no row lock (Decisions above), so a document that validates as empty, racing a concurrent write that makes the world non-empty between this call's `SELECT COUNT(*)` and its return, can report success for an import that wrote nothing while a different writer's data is what actually ends up in the world. No PRD criterion exercises concurrent import, and every outcome of the race is internally consistent (see Decisions), but a future concurrent-import criterion would need this path to take the lock unconditionally.
- `serde_json` is not in `Cargo.lock` today and the worker sandbox cannot reach crates.io ([[palace-worker-sandbox-limits]]); the controller must run `cargo fetch` (or an equivalent resolve) after adding the dependency, before any worker build, the same two-step F6 needed for its three Postgres crates. This draft does not re-verify `serde_json`'s MSRV against Rust 1.91; the implementer should confirm the resolved version builds under `cargo +1.91 test` before relying on it, the same check F6's memory records for dependency changes on this project.
- `layout.rs`'s `workspace_matches_f1_floor` pins the exact `[dependencies]` table text; this change and that test's update must land together, or `cargo test` fails on the manifest literal rather than on anything F7-specific — the same shape of risk F6 already recorded and resolved for its own three crates.
- A document with a very large `entries` array decodes entirely into memory before any write (`decode_and_validate` builds the whole `Vec<HistoryEntry>` and `Vec<FactRow>` up front). The PRD sets no document size limit, and this draft adds none; a host moving an unusually large world should expect import's peak memory to be a small multiple of the document's size, not streamed.
- `transfer::decode_and_validate`'s grouping by `(observer, subject)` means a document with many distinct pairs allocates one `Vec<replay::LogEntry>` per pair before calling `replay_pair` on each; this is the same per-pair shape `recall`'s historical path and `revert` already use on live data, just run once over every pair in the document instead of one pair per call, so there is no new algorithmic behavior, only more of it in one call.
- `ImportResult.head_seq` exposes a number already derivable from the document the caller just passed in (`entries.len()` after a successful import, since seqs are `1..=N`); it is included for parity with `AssertResult`/`InvalidateResult`/`RevertResult` and to save a round trip, not because it carries information the caller could not already compute.

### Open questions

None. The document shape (no `world` field, no `facts` field, `at` as a plain integer array, `payload` as standard base64, `recorded_at` as a plain JSON integer), the lack of a public document type, `ImportResult`'s one field, the validate-before-any-backend-call split, the SQLite/Postgres `import_log` transaction shapes, and the Postgres empty-document no-lock path are decided above. A reviewer who wants a document size limit, a public typed document, or a locked empty-document path in v1 can say so before approval. The implementer follows this draft as written.

## Acceptance tests

| PRD | Test |
| --- | --- |
| Line 194. `export` is a v1 JSON document, entries in `seq` order, positions as integer lists, payloads as base64, `recorded_at` and `timeline` present, no `facts` table. | `transfer::tests::encode_produces_the_documented_shape` (unit test in `transfer.rs`, asserting on parsed JSON structure and field names/types) and `cases::export_contains_every_entry_in_seq_order::<H>()` (asserts the decoded entry count, `seq` ordering, and round-trip equality of `op`/`target_seq`/`timeline`/`observer`/`subject`/`key`/`at`/`payload`/`recorded_at` against the source `history` call) for a world with an assert, an invalidate, and a revert. |
| Line 195. `import` into an empty world on the other backend matches fact ids, payloads, validity ranges, and `previous` for the same `recall` arguments and `as_of_seq`; `history` matches on `seq`, `op`, `target_seq`, and `recorded_at`. | `cases::export_then_import_preserves_recall_and_history::<H>()`: build a world with keyed and unkeyed asserts, an invalidate, and a revert on one `Harness` instance; export; import into a fresh `Harness::new()` instance of the same backend; compare `recall`/`recall_all`/`history` field-by-field, including `previous` and the probes' `fact_rows`. |
| Line 196. SQLite → Postgres → SQLite round trip: canonical recall bytes and fact ids match the original SQLite world. | `postgres::cross_backend_round_trip_sqlite_postgres_sqlite` (new test in `tests/conformance/postgres.rs`, gated by `require_test_url` like every other Postgres-only test): open a SQLite store in a tempdir, write a scripted history, export; import into a fresh Postgres schema; export from Postgres; import into a second fresh SQLite tempdir; compare `canonical::encode_recall` output for several `recall` calls (current and historical `as_of_seq`) and the full `fact_rows` set across the original SQLite store and the final SQLite store. |
| Line 197. Malformed document, wrong timeline, seq gap/duplicate, or version > 1 returns `import_invalid`; destination unchanged. | `transfer::tests::decode_rejects_*` (one unit test per case: truncated JSON, `version: 2`, an entry with `timeline: "other"`, a seq gap, a duplicate seq) and `cases::import_rejects_invalid_documents::<H>()` (feeds each bad document to a live `Palace::import` on an empty world, asserts `ImportInvalid`, then asserts the destination's `worlds_rows` probe is still `0` and `history` is still empty). |
| Line 198. Importing into a non-empty destination returns `import_not_empty`; existing entries unchanged. | `cases::import_into_non_empty_world_is_not_empty::<H>()`: assert once into the destination world, capture its `history`, attempt `import` of an unrelated valid document into that same world, assert `ImportNotEmpty`, then assert `history` for that world is byte-for-byte the captured value. |
| Line 199. After a successful import whose highest seq is N, the next `assert` gets seq `N+1`. | `cases::import_then_assert_continues_seq::<H>()`: import a multi-entry document into an empty world, assert once more, check the new `AssertResult.seq` equals the imported `ImportResult.head_seq + 1`. |
| Line 200. Exporting an empty world is a valid empty v1 document; the worlds-row probe for that id returns 0. | `cases::export_empty_world_is_valid_empty_document::<H>()`: export an unwritten world, decode the bytes (via the same unit-level parse `transfer.rs` uses internally, exposed to the integration test only through re-importing it), assert zero entries, and assert `worlds_rows` is still `0` after the export call. |
| Line 201. The conformance suite, including export/import, passes on SQLite and Postgres; the cross-backend round trip opens both stores. | `suite::conformance_suite!` gains the new `cases::` function names above for both `Sqlite` and `Postgres`; `postgres::cross_backend_round_trip_sqlite_postgres_sqlite` is the standalone test that opens both. |

## Sequencing

F9's Elixir `export`/`import` wraps these two methods directly: `export` already returns a self-contained `Vec<u8>` a NIF can hand back as an Elixir binary, and `import` already takes `Vec<u8>` in, so F9 adds no new Rust-side shape — it binds exactly the two functions this document defines. F8's binding (built before F7 lands, per the PRD's dependency table) does not call either method and is unaffected by this feature landing after it.
