# SQLite schema, unkeyed assert and current recall
**Status:** Approved
**Feature:** F2 SQLite schema, unkeyed assert and current recall (#6)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@483253dc9c1f6bb7548d9f7d9ba50ece154190c8
**User-visible:** no — library API only; the PRD says F2 changes no user interface

F2 opens a real SQLite store, creates the design's four tables, and implements `assert` (unkeyed), `recall`, `recall_all`, and `history` against it. It defines the conformance suite that F3 through F6 add cases to. The PRD section is "F2. SQLite schema, unkeyed assert and current recall". Q3 fixes the error set (already declared in F1). Q4 fixes implicit world creation on write only. The design's Storage, Writes and ordering, Migrations, Result shape, and Testing sections own the mechanism; this document is how F2 builds it.

Depends on F1 (`crates/palace` with `Position`, `PalaceError`, the `sqlite`/`postgres` feature flags, and the virtual workspace). F3 adds keyed replacement over the same tables; this feature does not special-case an occupied keyed slot. F4 adds `invalidate` and `earlier`. F5 adds `revert`, `as_of_seq` replay, and the reproducibility and property tests. F6 runs the suite defined here against Postgres.

## Decisions

### One public `Palace` handle over a private backend trait

`Palace` is the crate's only public concrete type for a store. It holds `Box<dyn Backend>`, where `Backend` is a private, object-safe, blocking trait with one method per operation (`assert`, `recall`, `recall_all`, `history` in F2; F3 through F5 add `invalidate` and `revert` methods to the same trait). `Palace::open_sqlite<P: AsRef<Path>>(path: P) -> Result<Palace, PalaceError>` is the only constructor in F2. F6 adds `Palace::open_postgres`. Every method on `Palace` takes a plain request struct and returns a plain result struct or `PalaceError`; none takes a callback.

This is the type the Elixir NIF will hold later (one `ResourceArc<Palace>` per opened store), so it has to be `Send` (and in practice `Sync`, since many BEAM schedulers call into one resource): `Box<dyn Backend + Send + Sync>`. Object safety rules out generic methods on `Backend`, which is why requests and results are concrete structs rather than generic parameters.

Verified: `rusqlite::Connection` is `Send` but not `Sync`, so the SQLite backend wraps its connection in a `std::sync::Mutex` (see the connection-handling decision below) to satisfy `Backend: Send + Sync` on `Palace`.

Rejected: a public `Store` trait that host code implements or matches on. The design's operation table is the stable surface, not the backend. A public trait would let a consumer depend on `dyn Store` directly and would make `Palace`'s internal dispatch part of semver.
Rejected: an enum `Palace::Sqlite(..) | Palace::Postgres(..)`. The NIF holds one type; matching on a backend enum from Elixir-facing Rust would leak backend identity into F8, which the PRD does not ask for.
Rejected: generic `Palace<B: Backend>`. The Elixir binding needs one concrete resource type, and a generic would push the backend choice into the type system of every caller, including the NIF.

### Request and result types are plain data, declared only for what F2 implements

`crates/palace/src/model.rs` declares:

```rust
pub struct AssertRequest { pub world: String, pub observer: String, pub subject: String, pub key: Option<String>, pub at: Position, pub payload: Vec<u8> }
pub struct AssertResult { pub fact_id: u64, pub seq: u64 }

pub struct RecallRequest { pub world: String, pub observer: String, pub subject: String, pub at: Position }
pub struct RecallResult { pub world: String, pub observer: String, pub subject: String, pub timeline: String, pub at: Position, pub as_of_seq: u64, pub memories: Vec<Memory> }

pub struct RecallAllRequest { pub world: String, pub observer: String, pub at: Position }
pub struct RecallAllResult { pub world: String, pub observer: String, pub timeline: String, pub at: Position, pub as_of_seq: u64, pub memories: Vec<Memory> }

pub struct HistoryRequest { pub world: String, pub observer: String, pub subject: String }
pub struct HistoryResult { pub world: String, pub observer: String, pub subject: String, pub as_of_seq: u64, pub entries: Vec<HistoryEntry> }

pub struct Memory { pub id: u64, pub subject: String, pub key: Option<String>, pub timeline: String, pub payload: Vec<u8>, pub valid_from: Position, pub valid_to: Option<Position>, pub previous: Option<u64> }

#[non_exhaustive]
pub enum Op { Assert, Invalidate, Revert }

pub struct HistoryEntry { pub seq: u64, pub op: Op, pub target_seq: Option<u64>, pub timeline: String, pub observer: String, pub subject: String, pub key: Option<String>, pub at: Position, pub payload: Vec<u8>, pub recorded_at: u64 }
```

`Memory` carries `subject` on every row, including `recall`'s single-subject result, so `recall_all`'s "each memory carrying `subject`" requirement (PRD assumption) needs no second memory type. `Memory` also carries `key`, `timeline`, and `previous` from F2 on, because the F2 criterion for an unkeyed pair spells out `key` null, `previous` null, and `timeline` `main` on the returned memory — those fields are part of the F2 result shape even though only F3 and F4 ever make them non-null or non-trivial. `recorded_at` is on `HistoryEntry`, not on `Memory`: the PRD's F2 criterion lists `recorded_at` for `history` and separately says current-state memories carry none.

`AssertRequest` has a `key: Option<String>` field in F2, because the PRD's own F2 criterion ("an assert whose … key is present and empty … returns `empty_argument`") is about the shape of the call, not about slot replacement: a caller has to be able to pass a key for that criterion to exist at all. F2 validates `key` the same way as the other three identifiers — `Some(String::new())` is rejected with `EmptyArgument` before any statement runs — and, when `key` is `Some(non-empty)`, stores it verbatim in `log.key` and `facts.key`. F2 does nothing else with it: there is no lookup for an existing fact in that slot, no abutment, and no `duplicate_start`. Two asserts with the same key in F2 simply produce two `facts` rows with that key and overlapping validity, exactly as two unkeyed asserts would; `recall`'s current-state query (Decisions, connection/migration section; Data flow) does not filter or dedupe by key in F2, so both rows come back. This matches the PRD's own framing precisely ("F2's cases are unkeyed... Keyed slots are specified in F3... F2 does not publish a placeholder error for an occupied keyed slot") — the key column and its emptiness check exist from F2, but the replacement behaviour the word "keyed" usually implies does not, and no F2 conformance case asserts anything about keyed replacement, ordering by key, or `previous` for a keyed fact beyond the empty-key rejection.

`RecallRequest` and `RecallAllRequest` have no `key`, `as_of_seq`, or `with_previous` field in F2. The design's operation table shows `as_of_seq?` and `with_previous?` on the full `recall` signature, but F2's criteria never exercise either — `as_of_seq` replay and `seq_out_of_range` are F5, `with_previous`/`earlier` are F4 — and, unlike `key` on `assert`, no F2 criterion needs the parameter to exist in order to be tested. Adding them now would be a half-finished implementation: a caller passing `as_of_seq` or `with_previous` today would get no defined behaviour, which is different from `assert`'s `key`, where F2 does define a behaviour (store it; reject if empty) for every value the field can hold. F4 and F5 widen `RecallRequest`/`RecallAllRequest` by adding fields; `Palace`'s `0.1.0` version is unpublished, so this is not a breaking-change concern.

`Op` is declared with all three variants now, even though F2 only ever constructs `Op::Assert`, the same way F1 pre-declared all twelve `PalaceError` variants before they were all reachable. The log's `op` column is fixed by the design from the first migration, so the enum and its string mapping are settled once rather than revisited in F3 and F4.

Rejected: one `Memory` type for `recall` and a different, subject-free type for `recall_all`'s per-item rows. Two near-identical structs would drift, and the PRD states the shape as "a memory list, each memory carrying subject", which this single type satisfies directly for both operations.
Rejected: a shared `RecallResult`/`RecallAllResult` type distinguished by an `Option<String>` subject field. `recall`'s subject is always present and operation-level (one subject for the whole result); folding it into an optional field would let an impossible state (`None` from `recall`, `Some` from `recall_all`) exist in the type.
Rejected: leaving `key` off `AssertRequest` in F2 and deferring the whole field to F3. The PRD states its empty-key criterion as an F2 bullet, not an F3 one; a request type that cannot express a key cannot be the subject of that test, which would leave a stated PRD criterion with no test in this feature.
Rejected: including `as_of_seq: Option<u64>` and `with_previous: bool` on the F2 request types now, generic over later meaning. Unlike `key`, no F2 criterion needs either parameter to exist, and neither has a defined F2 behaviour to attach; declaring them now would be exactly the half-finished shape the project avoids. F4 and F5 add them when there is a defined behaviour.
Rejected: giving keyed `assert` any replacement, abutment, or `duplicate_start` behaviour in F2 "for free" since the column already exists. The PRD is explicit that keyed slots are specified in F3 and that F2 publishes no placeholder error for an occupied slot; implementing replacement now would be building ahead of the feature that owns its specification (F3), and would need undoing or special-casing if F3's design differs from a guess made here.

### Connection per handle, `BEGIN IMMEDIATE` per write, busy timeout at open

The SQLite backend holds exactly one `rusqlite::Connection`, opened once in `Palace::open_sqlite` and wrapped in a `std::sync::Mutex<rusqlite::Connection>`. Every call takes the lock for the duration of one SQL transaction; the library holds no other state between calls, matching the design's "the library holds no state between calls" constraint. Opening with `rusqlite::Connection::open` (not `:memory:`) is the only mode, including in tests, because F3's two-handle concurrent-write criterion needs two separate `Palace` values pointing at the same file, and an SQLite `:memory:` connection is private to that one connection unless a shared cache is configured. Deciding the on-disk mode now, in F2, keeps the conformance harness's entry point stable for F3 rather than changing it when concurrency cases land.

This is also why the conformance harness (Interfaces, Acceptance tests) is an instance that owns a store *location* for the lifetime of one test, not a stateless `fn open() -> Palace`: `cases::reopen_is_idempotent::<H>` has to open the same store twice, and F3's two-handle case has to open it twice *concurrently*, so the harness has to be able to hand back the same location on request rather than manufacture and discard a fresh one inside a single call.

On open, before any migration check, the connection runs `PRAGMA busy_timeout = 5000;`. Every write transaction is `BEGIN IMMEDIATE` (acquires SQLite's write lock up front, so a concurrent writer gets `SQLITE_BUSY` and retries internally up to the timeout, rather than failing a read that turns out to need a write partway through). This is what makes F3's "the store waits on a busy write lock rather than returning a transient lock error" criterion true of the connection F2 opens; F2 does not add a second handle to its own test cases; it ensures the one it adds behaves correctly when a sibling handle is tested in F3. Reads (`recall`, `recall_all`, `history`) run in a plain deferred transaction, since nothing they do needs the write lock.

`Backend: Send + Sync` is required because `Palace` is one handle shared across call sites (and, in F8, across BEAM schedulers); `Mutex<Connection>` gives `Sync` by serializing access, which is also what the design's "writes are serial within a world" rule needs for a single SQLite file, where there is only one world-independent lock anyway.

Verified: `cargo info rusqlite` against the live crates.io index on 2026-12-04 resolved to rusqlite 0.43.0; the `bundled` feature statically links SQLite so the host needs no system library, matching the PRD's "SQLite is bundled with the library."

Rejected: a connection pool (e.g. `r2d2_sqlite`). SQLite allows only one writer at a time regardless of pool size, and a pool would add a dependency and a sizing decision the design does not ask for; a single mutex-guarded connection is the simpler mechanism that already satisfies the serial-write rule.
Rejected: opening a fresh connection per call. Re-opening defeats `PRAGMA busy_timeout`'s per-connection scope in a way that would need re-setting it every call, and would reapply the migration check on every operation.
Rejected: `rusqlite`'s `unlock_notify` feature or a custom retry loop instead of `busy_timeout`. `busy_timeout` is the documented SQLite mechanism for exactly this wait, and `rusqlite` surfaces it as a pragma with no extra feature flag.

### Migrations: embedded SQL, `meta.schema_version`, forward-only, idempotent re-open

`crates/palace/src/sqlite/schema.rs` declares `const CURRENT_SCHEMA_VERSION: i64 = 1;` and one embedded migration, `const MIGRATION_1: &str`, containing the `CREATE TABLE` and `CREATE INDEX` statements for `log`, `facts`, `worlds`, and `meta` from the design's Storage section, verbatim apart from SQLite column types (`BLOB`/`INTEGER`/`TEXT`, as the design already specifies for SQLite). Migrations are a `&[(i64, &str)]` list of `(version, statements)` pairs so F6 and any future schema change append a tuple rather than rewrite the open logic; F2 populates only the `1` entry.

`open` runs once under `BEGIN IMMEDIATE`:

1. Query `sqlite_master` for a table named `meta`. Its absence means a fresh file: run every migration in the list in order, ending with the row `INSERT INTO meta (schema_version) VALUES (?)` set to the version of the last migration applied, commit, and return the open `Palace`.
2. Its presence means an existing store: `SELECT schema_version FROM meta`.
   - Equal to `CURRENT_SCHEMA_VERSION`: commit with no further statements (the re-open case; "`schema_version` is unchanged and the rows are unchanged").
   - Less than `CURRENT_SCHEMA_VERSION`: run the migrations whose version is greater than the stored one, in order, update `meta.schema_version`, commit. No case reaches this branch in F2, since `1` is the only migration; F3–F5 are schema-compatible (they only add rows, not columns), so the next version bump is expected no earlier than a future feature that needs one.
   - Greater than `CURRENT_SCHEMA_VERSION`: roll back (no statement has modified anything) and return `Err(PalaceError::SchemaTooNew)`.

`facts` is explicitly a cache in this scheme: no migration ever back-fills it from old `log` rows, because the only migration in F2 creates both tables together. A future migration that changes `facts`' shape would drop and replay it from `log`, per the design ("`facts` never needs a data migration: it is rebuilt from the log"), but F2 has no such migration to write.

Rejected: an external migration runner (`refinery`, `sqlx::migrate!`). The design says the library owns its schema and runs its own forward-only migrations with no host-visible migration files; pulling in a runner crate for one embedded statement is more machinery than F2 needs, and F6 already has to expose the same SQL to a host's own Postgres migration step without a crate dependency, so keeping the SQLite side a plain `&str` list keeps both backends' migration story the same shape.
Rejected: storing the schema version as a `PRAGMA user_version` instead of a `meta` table row. The design's schema explicitly defines a `meta` table with a `schema_version` column; `user_version` would be a second, undocumented place to look and would not carry over to Postgres, which has no equivalent pragma.

### Error mapping: anything from SQLite that is not a defined domain outcome is `store_unavailable`

`crates/palace/src/sqlite/mod.rs` has one function, `fn map(err: rusqlite::Error) -> PalaceError`, used at every call site that runs a statement. F2 only ever produces `PalaceError::EmptyArgument` (argument validation, before any SQL runs) and `PalaceError::SchemaTooNew` (the migration check above) as named domain outcomes; every other `rusqlite::Error` — failure to open or create the file, a corrupt database, an I/O error mid-transaction, a busy error that persists past `busy_timeout` — maps to `PalaceError::StoreUnavailable`. This is the mapping named in the task brief and is also what F6's "`PALACE_TEST_POSTGRES_URL` set to a closed port returns `store_unavailable`" criterion mirrors for Postgres, so the two backends give a host the same meaning for "the store itself is the problem, not my request."

Rejected: matching specific `rusqlite::ErrorCode` variants (e.g. `DatabaseBusy`, `CannotOpen`) onto different `PalaceError` variants. None of those distinctions appear in Q3's error list; inventing new variants for them would add API surface the PRD does not call for, and `store_unavailable` already covers "I could not do this because of the store."
Rejected: panicking on an unexpected `rusqlite::Error`. A storage failure is not a programmer error; the PRD's constraint that the API is blocking, data-in-data-out, with no host callback, implies a host that gets a `Result` back for every failure mode, store failures included.

### Validation runs before any statement, including a present-but-empty key

`assert`, `recall`, `recall_all`, and `history` each start by checking that `world`, `observer`, and `subject` are non-empty strings, returning `Err(PalaceError::EmptyArgument)` immediately (no transaction opened) if any is empty. `assert` additionally checks `request.key`: if it is `Some(s)` and `s.is_empty()`, the same `EmptyArgument` error is returned the same way; `None` (no key) and `Some(non-empty)` both pass. This matches "the call runs Then it returns `empty_argument` and the log head is unchanged" for all four identifiers named in the PRD bullet — there is no log head to change because no transaction starts. The validation function itself (`fn require_non_empty(name: &str, value: &str) -> Result<(), PalaceError>`, called once per required field, plus one call through `Option::map_or(Ok(()), ...)` for the optional key) is written once and reused as-is when F4 or F5 add further identifier-shaped fields.

Rejected: validating inside the SQL transaction (e.g. a `CHECK` constraint). A `CHECK` failure would still have opened a transaction and would surface as a generic `rusqlite::Error` that `map` would turn into `StoreUnavailable`, not `EmptyArgument`; the PRD wants a specific code for this case, so it is checked in Rust before touching SQLite.

## Reuse

- F1's `Position` (`to_bytes`/`from_bytes`) is the encoding for `at`, `valid_from`, and `valid_to` in every SQL statement F2 writes. No change to F1's position module.
- F1's `PalaceError`: F2 is the first feature to construct `SchemaTooNew`, `EmptyArgument`, and `StoreUnavailable`; the variants, codes, and `Display` text already exist and are unchanged.
- F1's workspace and crate manifest (`crates/palace/Cargo.toml`, root `Cargo.toml`) gain a `[dependencies]` table and a dev-dependency; the `sqlite`/`postgres` feature names and the default list are unchanged, only `sqlite`'s definition grows from `[]` to `["dep:rusqlite"]`.
- F1's CI workflow (`.github/workflows/ci.yml`) is unchanged; plain `cargo test` already builds `crates/palace` with default features, which is `sqlite` on, so the new tests run without a workflow edit.
- none for storage code, request/result types, or the conformance suite — F1 added no store, no SQL, and no `tests/` directory; this feature creates all of that for the first time.

## Interfaces

Public crate root (`crates/palace/src/lib.rs`; new modules are `model`, `palace`, and `sqlite`, the last `#[cfg(feature = "sqlite")]`):

```rust
#![deny(missing_docs)]

pub use model::{
    AssertRequest, AssertResult, HistoryEntry, HistoryRequest, HistoryResult, Memory, Op,
    RecallAllRequest, RecallAllResult, RecallRequest, RecallResult,
};
pub use palace::Palace;

impl Palace {
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError>;

    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError>;
    pub fn recall(&self, request: RecallRequest) -> Result<RecallResult, PalaceError>;
    pub fn recall_all(&self, request: RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    pub fn history(&self, request: HistoryRequest) -> Result<HistoryResult, PalaceError>;

    #[doc(hidden)]
    pub fn probe_worlds_rows(&self, world: &str) -> Result<i64, PalaceError>;
}
```

`probe_worlds_rows` is the one inspection hook the conformance suite needs ("each backend supplies one inspection probe to the suite that returns the number of `worlds` rows for a world id"). It is `#[doc(hidden)]` and documented at the item as "not part of the stable API; used by the conformance suite" so `cargo doc` does not advertise it, while remaining a real `pub fn` so `crates/palace/tests/conformance/` — compiled as a separate crate — can call it on any `Palace`, SQLite or (from F6) Postgres, without the suite depending on either backend's private types. `#![deny(missing_docs)]` still requires a doc comment on it, same as any other public item.

Crate-internal, not re-exported (`crates/palace/src/palace.rs`). `Backend` is `pub(crate)`, not private to `palace.rs`: `crates/palace/src/sqlite/mod.rs` is a sibling module, not a child of `palace`, and Rust privacy makes a bare (module-private) item in `palace.rs` invisible there, so both the trait and the means of building a `Palace` from a `Box<dyn Backend>` have to be visible at crate scope while staying unreachable from outside the crate:

```rust
pub(crate) trait Backend: Send + Sync {
    fn assert(&self, request: &AssertRequest) -> Result<AssertResult, PalaceError>;
    fn recall(&self, request: &RecallRequest) -> Result<RecallResult, PalaceError>;
    fn recall_all(&self, request: &RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    fn history(&self, request: &HistoryRequest) -> Result<HistoryResult, PalaceError>;
    fn worlds_rows(&self, world: &str) -> Result<i64, PalaceError>;
}

pub struct Palace {
    backend: Box<dyn Backend>,
}

impl Palace {
    pub(crate) fn from_backend(backend: Box<dyn Backend>) -> Self {
        Palace { backend }
    }
}
```

`Palace`'s `backend` field stays private to `palace.rs` (no other module needs to read it, only to supply one), so `sqlite::open` builds a `Palace` through `Palace::from_backend(..)`, never through a struct literal. `Backend`'s object-safety and `Send + Sync` bound are unaffected by the visibility change; `pub(crate)` only widens who may *see* the trait and implement it, not who may import it outside the crate — `Backend` still cannot appear in any public signature, so it is not part of semver (see the rejected alternatives above).

`crates/palace/src/sqlite/mod.rs` (`#[cfg(feature = "sqlite")]`, not re-exported) defines `struct SqliteBackend(std::sync::Mutex<rusqlite::Connection>)` implementing `Backend`, and the free function `pub(crate) fn open(path: &std::path::Path) -> Result<Palace, PalaceError>` that opens the connection, runs the migration check, and returns `Palace::from_backend(Box::new(SqliteBackend(..)))`.

Cargo manifest additions (`crates/palace/Cargo.toml`):

```toml
[dependencies]
rusqlite = { version = "0.43", optional = true, features = ["bundled"] }

[dev-dependencies]
tempfile = "3"

[features]
default = ["sqlite"]
sqlite = ["dep:rusqlite"]
postgres = []
```

`tempfile` is a dev-dependency only, used by the conformance harness's SQLite instance to give each test a fresh on-disk directory it owns for the test's lifetime (see the harness design in Acceptance tests); it does not appear in the published dependency tree of a consumer.

Boundaries. F2 does not implement `invalidate`, `revert`, `export`, or `import`; keyed replacement logic (slot lookup, abutment, `duplicate_start`); `with_previous`/`earlier`; or any `as_of_seq` value other than "current head" (recall/recall_all do not accept the parameter at all in F2, see Decisions). It does not open a Postgres connection, add `compose.yaml`, or touch `bindings/elixir`. It does not add a benchmark. New files: `crates/palace/src/model.rs`, `crates/palace/src/palace.rs`, `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/sqlite/schema.rs`, `crates/palace/tests/conformance.rs`, `crates/palace/tests/conformance/cases.rs`, `crates/palace/tests/conformance/sqlite.rs`, root `README.md`.

## Data flow

A host calls `Palace::open_sqlite(path)`. `sqlite::open` opens (or creates) the file, sets `busy_timeout`, runs the migration check described in Decisions, and returns a `Palace` wrapping a `SqliteBackend`.

`assert(request)`: `Palace::assert` forwards to `backend.assert(&request)`. `SqliteBackend::assert` validates `world`, `observer`, `subject`, and (if present) `key`, locks its `Mutex<Connection>`, opens `BEGIN IMMEDIATE`, reads `head_seq` for `request.world` from `worlds` (treating a missing row as head `0`), computes `new_seq = head + 1`, inserts one `log` row (`op = 'assert'`, `target_seq = NULL`, `key = request.key`, `at = request.at.to_bytes()`, `recorded_at` = milliseconds since the Unix epoch read from `SystemTime::now()` at this point in the call) and one `facts` row (`fact_id = new_seq`, `key = request.key`, `valid_from = request.at.to_bytes()`, `valid_to = NULL`), upserts `worlds` to `head_seq = new_seq` (`INSERT ... ON CONFLICT(world) DO UPDATE`), commits, and returns `AssertResult { fact_id: new_seq, seq: new_seq }`. `request.key` passes through verbatim; F2 runs no lookup against other facts in that slot (see Decisions), so a keyed assert is the same insert as an unkeyed one with a non-null `key` column.

`recall(request)`: validates, reads `head_seq` for the world (0 if no row — no row is written on a read, per Q4), and if 0 returns `RecallResult` with empty `memories` and `as_of_seq: 0`. Otherwise it runs the design's indexed query (`SELECT * FROM facts WHERE world = ? AND timeline = 'main' AND observer = ? AND subject = ? AND valid_from <= ? AND (valid_to IS NULL OR valid_to > ?) ORDER BY valid_from, fact_id`) against `request.at.to_bytes()` — unfiltered by key, so a keyed fact already in range is returned alongside unkeyed ones — decodes `valid_from`/`valid_to` back to `Position` with `Position::from_bytes`, and returns one `Memory` per row with `key` taken from the row (`None` for an unkeyed fact), `previous: None`, `timeline: "main".to_string()`, and `as_of_seq` set to the `head_seq` just read. `recall_all` is the same query without the `subject` predicate, ordered by `subject, valid_from, fact_id`, filling each `Memory`'s `subject` from its own row.

`history(request)`: validates, reads `head_seq` (0 if no row, same empty-result rule), and if non-zero runs `SELECT seq, op, target_seq, timeline, observer, subject, key, at, payload, recorded_at FROM log WHERE world = ? AND timeline = 'main' AND observer = ? AND subject = ? ORDER BY seq`, mapping `op`'s stored text back to `Op` and `at` back to `Position`.

`probe_worlds_rows(world)`: `SELECT COUNT(*) FROM worlds WHERE world = ?`, used only by `crates/palace/tests/conformance/`.

Invariants:

- A `worlds` row for a given world id exists if and only if that world has at least one `log` entry; it is created in the same transaction as the first write and never by a read.
- `assert`'s returned `fact_id` always equals its returned `seq`, and equals the new `head_seq`, because a fact's id is defined as the `seq` of the entry that asserted it (design, "Operations").
- For an unkeyed memory (`request.key` was `None` on its asserting call), `Memory::key` is always `None`. `previous` is always `None` for every memory in F2, keyed or unkeyed — F2 computes no `previous` chain at all (F3 and F4 are what make it non-trivial, and only for keyed facts).
- `recall`/`recall_all`/`history` never write to `log`, `facts`, or `worlds`; only `assert` does.
- `recall` and `recall_all` only ever read `facts`, never `log`, for the current-state query (the basis for the F2 `EXPLAIN QUERY PLAN` criterion in Acceptance tests).
- `recorded_at` is the wall-clock Unix epoch millisecond count read once per `assert` call; it is stored and returned by `history`, and never used in any `recall`/`recall_all` result or in any ordering or filtering decision (design: "wall clock; informational, never used in results").

## Failure handling

`EmptyArgument`: returned before any SQL runs, by the shared `require_non_empty` check in `assert`, `recall`, `recall_all`, and `history`. No transaction opens, so there is nothing to roll back; "the log head is unchanged" holds trivially.

`SchemaTooNew`: returned by `open` when `meta.schema_version` exceeds `CURRENT_SCHEMA_VERSION`. The check runs inside `BEGIN IMMEDIATE` but issues no `INSERT`/`UPDATE` before deciding this, so the transaction is rolled back (or simply never writes) and "the existing rows are unchanged" holds. `open` returns `Err` and no `Palace` value; there is no partially-opened handle a caller could still use.

`StoreUnavailable`: returned whenever `rusqlite` reports an error that is not one of the two cases above — the file cannot be created or opened (bad path, permissions), the database is corrupt, an I/O error occurs mid-statement, or `SQLITE_BUSY` persists past the 5-second `busy_timeout`. `map` is the single place this translation happens, so every call site (open, assert, recall, recall_all, history, the probe) goes through it rather than re-deriving the mapping.

A rejected `assert` (either error) never calls `head_seq` read-then-increment logic to completion and never issues any `INSERT`; a half-run `assert` is not possible because the three statements (log insert, facts insert, worlds upsert) are inside one transaction that either commits in full or is never started past the point of failure. There is no partial-write state to clean up.

`#![deny(missing_docs)]` turns build failures, not runtime failures, into feedback: a new public item without a doc comment fails `cargo build`/`cargo test` before any test runs. This is a compile-time gate, not a `PalaceError`.

## Risks

- `busy_timeout = 5000` is an F2 choice made to satisfy an F3 criterion ("the store waits ... rather than returning a transient lock error") without re-opening the connection-handling question in F3. If F3's own testing finds 5 seconds too short for its concurrent-writer cases, F3's architecture can raise the constant; this is a single `PRAGMA` value, not a structural change.
- The `probe_worlds_rows` method is public (`#[doc(hidden)]`) rather than cfg-gated to tests, because `crates/palace/tests/conformance/` is compiled as a separate crate and can only see `pub` items on `Palace`. This puts one extra method in the crate's real, if hidden, API. The alternative — moving the conformance suite inside the crate as a `#[cfg(test)]` module so it can see private backend internals — was rejected because the task and the PRD both place the suite under `crates/palace/tests/conformance/` so F6 can add a sibling file there without touching `src/`; a hidden `pub fn` is the smaller cost.
- `rusqlite` 0.43.0 was resolved live from crates.io on 2026-12-04 and not pinned to an exact patch (`version = "0.43"` accepts later 0.43.x releases). If a later 0.43.x changes `bundled`'s linked SQLite version in a way that affects a test, that surfaces in CI, which already runs plain `cargo test` on every pull request.
- The migration list is `&[(i64, &str)]` with one entry. Its "apply migrations greater than the stored version, in order" branch is unexercised until a second migration exists (F3–F5 are schema-compatible and add none), so that branch's correctness rests on the single-migration case plus the design's text, not on a test that runs two migrations in sequence. F6, if it needs a schema change for Postgres parity, is the first feature that could exercise it on SQLite too.
- `Memory::subject` on `recall`'s result duplicates information already in `RecallResult::subject` (every memory in that result has the same subject). This is accepted because it lets one `Memory` type serve both `recall` and `recall_all` (see Decisions); a reader of `recall`'s JSON encoding (F5's canonical bytes) sees the subject twice, which the design's own result-shape example does not show. F5's canonical encoding, when it is specified, needs to either keep this duplication explicit or special-case `recall`'s encoding; this document does not resolve that, since F5 owns the canonical byte layout.

## Acceptance tests

New test code lives under `crates/palace/tests/conformance/` (shared cases, generic over a harness) plus unit tests next to `model`, `palace`, and `sqlite` for anything not visible through the public interface (e.g. the migration SQL strings). Plain `cargo test` at the repository root is the command; no `PALACE_TEST_POSTGRES_URL` is read in F2.

The harness is an instance that owns one store location for the lifetime of a test, not a stateless function: `Harness::new()` allocates the location (and, for SQLite, creates nothing yet), `Harness::open(&self)` opens a `Palace` against that same location every time it is called, and `Harness::worlds_rows` runs the probe. This is what lets a case reopen the same store (`reopen_is_idempotent`) and, in F3, hold two open `Palace` handles on the same store at once:

```rust
// tests/conformance/cases.rs
pub trait Harness {
    fn new() -> Self;
    fn open(&self) -> palace::Palace;
    fn worlds_rows(&self, palace: &palace::Palace, world: &str) -> i64;
}

pub fn reopen_is_idempotent<H: Harness>() {
    let harness = H::new();
    let first = harness.open();
    // assert once, capture recall/recall_all/history/worlds_rows, then drop `first` ...
    let second = harness.open(); // same location as `first`
    // assert recall/recall_all/history/worlds_rows on `second` equal the captured values
}
// one function per PRD bullet, generic over H, each starting with `let harness = H::new();`
```

```rust
// tests/conformance/sqlite.rs
struct Sqlite {
    dir: tempfile::TempDir,
}

impl cases::Harness for Sqlite {
    fn new() -> Self {
        Sqlite { dir: tempfile::tempdir().unwrap() }
    }

    fn open(&self) -> palace::Palace {
        palace::Palace::open_sqlite(self.dir.path().join("store.sqlite3")).unwrap()
    }

    fn worlds_rows(&self, palace: &palace::Palace, world: &str) -> i64 {
        palace.probe_worlds_rows(world).unwrap()
    }
}

macro_rules! conformance_suite {
    ($harness:ty) => {
        #[test] fn reopen_is_idempotent() { cases::reopen_is_idempotent::<$harness>(); }
        // one line per shared case
    };
}
conformance_suite!(Sqlite);
```

The `EXPLAIN QUERY PLAN` case is not in `tests/conformance/sqlite.rs`: that file is compiled as a separate crate and can see only `palace`'s public items, but the query text it has to run `EXPLAIN QUERY PLAN` against is the exact string `SqliteBackend::recall` executes, which is private. `crates/palace/src/sqlite/mod.rs` declares that string once, as a `pub(crate)` constant `RECALL_QUERY`, and `SqliteBackend::recall` and the test both use it, so the test can never drift from production SQL by being a hand-copied second string:

```rust
// crates/palace/src/sqlite/mod.rs
pub(crate) const RECALL_QUERY: &str =
    "SELECT fact_id, key, timeline, payload, valid_from, valid_to \
     FROM facts WHERE world = ? AND timeline = 'main' AND observer = ? AND subject = ? \
     AND valid_from <= ? AND (valid_to IS NULL OR valid_to > ?) ORDER BY valid_from, fact_id";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_state_recall_uses_facts_lookup_index() {
        // open a Palace at a tempfile path, assert 1,000 live facts through the public API,
        // then open a second raw rusqlite::Connection to the same file and run
        // `EXPLAIN QUERY PLAN` + RECALL_QUERY with bound parameters, asserting the plan
        // names `facts_lookup`, reads `facts`, and does not read `log`.
    }
}
```

This test lives in `src/sqlite/mod.rs` (a `#[cfg(test)]` unit test, crate-internal, not in `tests/conformance/`) precisely because it is the one case that has to reach a `pub(crate)` item; every other case stays in `tests/conformance/cases.rs`, reachable only through `palace::*`, per S16.

`Sqlite`'s `TempDir` is held in the struct for the harness instance's whole lifetime (one per test, since each test calls `H::new()` itself), so the backing directory is deleted only when the test function returns and the harness is dropped — after every `open()` call in that test has had a chance to reopen the same path. F6 adds `tests/conformance/postgres.rs` with a `Postgres` harness whose `new()` creates a fresh schema or database (its moral equivalent of a temp directory) and whose `open()` connects to that same schema every time, plugged into the same `conformance_suite!(Postgres)` invocation over the same `cases` module, plus its own index-plan test using `enable_seqscan off` instead of `EXPLAIN QUERY PLAN` — that case is SQLite-specific mechanism (SQLite's `EXPLAIN QUERY PLAN` syntax and output shape are not portable to Postgres) and is written once per backend rather than as a shared body, exactly as the task calls for.

| Criterion | Test |
| --- | --- |
| First open creates `log`, `facts`, `worlds`, `meta` and sets `schema_version` | `sqlite::schema::creates_tables_on_first_open` (unit test in `src/sqlite/schema.rs`, reads `sqlite_master` and `meta` directly, since this is before-the-fact schema shape, not an operation result) |
| Re-open leaves `schema_version` and rows unchanged | `cases::reopen_is_idempotent::<H>` (shared, backend-neutral half): one `H::new()` harness, `open()` once, `assert` once, call `recall`, `recall_all`, and `history` on that pair to capture their results, and read `worlds_rows(world)`; drop that `Palace`, `open()` the same harness again, and assert `recall`, `recall_all`, `history`, and `worlds_rows` all equal the captured values — this is "rows unchanged" expressed only through the public interface and the probe. `sqlite::schema::reopen_leaves_schema_version_unchanged` (SQLite-only unit test, since `schema_version` is not part of the public interface): opens the same path twice, reading `meta.schema_version` through a raw `rusqlite::Connection` after each open, and asserts both reads return the same value, `CURRENT_SCHEMA_VERSION`. |
| `schema_version` greater than the library's returns `schema_too_new`, rows unchanged | `sqlite::schema::newer_schema_version_is_rejected` (unit test; opens a store, asserts once, captures `recall`/`history`/`worlds_rows`, closes the connection, writes `meta.schema_version = 2` directly via a raw `rusqlite::Connection`, then calls `Palace::open_sqlite` on that same path and asserts `Err(PalaceError::SchemaTooNew)`, and finally opens a fresh raw connection to assert `schema_version` is still `2` and that `log`/`facts`/`worlds` still hold exactly the rows captured before the failed open — a failed `open` must not have touched them) |
| Unkeyed assert returns fact id 1, seq 1, equal; second assert returns seq 2 | `cases::assert_seq_and_fact_id_match::<H>` |
| Empty world: `recall`/`recall_all`/`history` return empty, `as_of_seq` 0, probe 0 | `cases::empty_world_recall_is_empty::<H>`, `cases::empty_world_recall_all_is_empty::<H>`, `cases::empty_world_history_is_empty::<H>` |
| Empty `world`/`observer`/`subject`, or key present and empty, on assert returns `empty_argument`, log head unchanged | `cases::assert_rejects_empty_identifiers::<H>` (world/observer/subject) and `cases::assert_rejects_empty_key::<H>` (asserts with `key: Some(String::new())`, asserts `Err(PalaceError::EmptyArgument)`, and that `worlds_rows(world)` is still 0 — no world row was created by the rejected call) |
| Two unkeyed asserts, overlapping positions, non-UTF-8 payload: both returned with exact bytes, `key` null, `previous` null, `timeline` `main`, no `recorded_at` on the memory | `cases::recall_returns_exact_payload_and_unkeyed_fields::<H>` |
| Ordering by `valid_from` then `id` | `cases::recall_orders_by_valid_from_then_id::<H>` |
| `recall` at `at` without `as_of_seq`: correct held set, `as_of_seq` equals head, later fact absent | `cases::recall_without_as_of_seq_uses_head::<H>` |
| 1,000 live facts; `EXPLAIN QUERY PLAN` names `facts_lookup`, reads `facts`, not `log` | `sqlite::current_state_recall_uses_facts_lookup_index` (unit test in `src/sqlite/mod.rs`, against the `pub(crate) RECALL_QUERY` constant production code runs; see above) |
| `recall_all` ordered by `subject`, then `valid_from`, then `id` | `cases::recall_all_orders_by_subject_then_valid_from_then_id::<H>` |
| `history` in `seq` order with all ten fields | `cases::history_includes_all_fields_in_seq_order::<H>` |
| Conformance cases assert only on interface-visible behaviour and the probe | enforced by the harness design itself: `cases.rs` only has access to `palace::*` public items and `Harness::{new, open, worlds_rows}`, so a case cannot reach into SQLite types or file paths even if a future edit tried |
| `#![deny(missing_docs)]` builds | `cargo test` itself; a missing doc comment is a compile error, not a test |
| `README.md` doctest: open SQLite, one `assert`, one `recall` | `crates/palace/src/lib.rs` has `#![doc = include_str!("../../../README.md")]` (three levels: `src/` to `crates/palace/`, to `crates/`, to the repository root, where `README.md` lives); the fenced ```rust block in `README.md` is a real doctest run by `cargo test`'s doc-test pass |
| F2 conformance cases pass on SQLite | `cargo test` (the whole suite above, instantiated for `Sqlite`) |

## Sequencing

F3 gives `AssertRequest`'s existing `key` field its slot-replacement meaning (lookup, abutment, `duplicate_start`) and adds the matching lookup to `RecallRequest`/`RecallAllRequest`'s keyed path; an `invalidate`/`revert`-shaped gap in the `Backend` trait stays open for F4/F5; and two concurrent `Palace::open_sqlite` handles on one file are exercised for the first time — against the connection handling, `busy_timeout`, and the harness's per-instance owned location that this feature sets up. F4 adds `with_previous`/`earlier` to `RecallRequest`/`RecallAllResult`'s `Memory`. F5 adds `as_of_seq: Option<u64>` to the same requests, the replay engine, and the canonical encoding that resolves the `Memory::subject` duplication risk above. F6 adds a `PostgresBackend` implementing the same `Backend` trait and a `postgres.rs` conformance harness reusing every function in `tests/conformance/cases.rs` unchanged.
