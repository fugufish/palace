# Keyed replacement
**Status:** Approved
**Feature:** F3 Keyed replacement (#7)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@ce6292825f1b2b3c6110cb85861aa01691e808d4
**User-visible:** no — library API only, no UI; the PRD says F3 changes no user interface

F3 makes a keyed `assert` replace the fact a slot holds at `at`, including an assert that lands before a fact already stored, and it fills `previous` on current-state recall. Two handles can assert into one world concurrently and both succeed. The PRD section is "F3. Keyed replacement". Q3 names `duplicate_start`. Q7 fixes abutment as success and an equal `valid_from` as `duplicate_start`. The design's [Keys and replacement](../../../../../docs/design.md#keys-and-replacement) and [Previous memories](../../../../../docs/design.md#previous-memories) own the rule; this document is how F3 builds it on the F2 store.

Depends on F2 (`Palace`, the SQLite backend, schema version 1, and `tests/conformance/`). F4 adds `invalidate` and `earlier`. F5 adds `revert`, `as_of_seq` replay, and the property test, and it must apply the same replacement plan this feature defines. F6 runs these case bodies on Postgres. No UX document and no sign-off sheet follow from the user-visible line.

Verified against commit `ce62928`: `insert_assert` (`crates/palace/src/sqlite/mod.rs`, lines 186–222) stores `key` and always inserts `valid_to` NULL. `memory_from_fact` sets `previous: None` (line 247). `PalaceError::DuplicateStart` exists (`crates/palace/src/error.rs`, variant line 14, code `duplicate_start`, display "keyed fact already starts at this position") and the SQLite backend never constructs it. `RecallRequest` has no `as_of_seq` field (`crates/palace/src/model.rs`, lines 33–42). `Position`'s `Ord` matches encoded byte order (`position.rs` test `byte_order_equals_position_order`). The design stores positions as sign-flipped big-endian bytes so blob comparison equals position order (`docs/design.md`, lines 62–64). A slot is `(observer, subject, key)` (`docs/design.md`, lines 82–89). Open sets `PRAGMA busy_timeout = 5000` and every write uses `BEGIN IMMEDIATE` (`sqlite/mod.rs`, lines 52–53 and 138–146). No statement sets `journal_mode`. `schema_version` is 1, and `open_or_migrate` already applies migrations whose version is greater than the stored one (`schema.rs`, lines 4, 53, 92–101).

## Decisions

### Keyed replacement is a pure Rust plan applied inside the existing immediate transaction

`crates/palace/src/slot.rs` (new, crate-private, no SQLite dependency) holds the rule:

```rust
pub(crate) struct SlotFact {
    pub fact_id: u64,
    pub valid_from: Position,
    pub valid_to: Option<Position>,
}

pub(crate) struct KeyedAssertPlan {
    /// Fact whose `valid_to` becomes `at`. `None` when no fact is held at `at`.
    pub close: Option<u64>,
    /// `valid_to` of the fact being inserted. `None` when the slot has no strictly later start.
    pub valid_to: Option<Position>,
}

pub(crate) fn plan_keyed_assert(
    slot: &[SlotFact],
    at: &Position,
) -> Result<KeyedAssertPlan, PalaceError>;
```

Comparisons use `Position`'s `Ord`. That order is the encoded byte order, so the plan agrees with the blob comparisons SQLite already uses for `valid_from` and `valid_to`.

The function returns `Err(PalaceError::DuplicateStart)` when any fact in the slice has `valid_from == at`, including a fact that already has a `valid_to`. Otherwise it selects the facts held at `at`: `valid_from < at` and (`valid_to` is `None` or `valid_to > at`). Zero held facts produce `close: None` (the assert sits in a gap or before every start). One held fact produces `close: Some(fact_id)`. More than one held fact returns `Err(PalaceError::StoreUnavailable)`: a well-formed slot has a single fact at one position, and a corrupt cache is not a defined replacement. `valid_to` of the new fact is the minimum `valid_from` among slot facts with `valid_from > at`, or `None` when there is no such fact. The plan does not modify that later fact.

`SqliteBackend::assert` keeps today's validation and `with_immediate` transaction. Inside `insert_assert`, a request whose `key` is `None` skips the planner and inserts `valid_to` NULL, which is F2's unkeyed behaviour: overlapping and equal positions both remain. A request whose `key` is `Some` runs, still inside that transaction and before any `INSERT` or `UPDATE`:

1. `SELECT fact_id, valid_from, valid_to FROM facts WHERE world = ?1 AND timeline = 'main' AND observer = ?2 AND subject = ?3 AND key = ?4`.
2. Decode each position with `Position::from_bytes`. A corrupt encoding is `StoreUnavailable`, and the transaction rolls back.
3. Call `plan_keyed_assert`. `DuplicateStart` returns before any write. `end_tx` rolls the transaction back. `worlds.head_seq` is unchanged.
4. On `Ok`, read `head_seq`, allocate `new_seq = head + 1`, insert one `log` row (`op = 'assert'`, the same columns as F2), insert one `facts` row with `fact_id = new_seq` and `valid_to` taken from the plan, and, when `close` is `Some`, `UPDATE facts SET valid_to = ? WHERE world = ? AND fact_id = ?`. The update must change one row; zero rows is `StoreUnavailable` and a rollback. Then upsert `worlds` as F2 does.

The close is a cache update on `facts`. It does not append an `invalidate` log row. `history` gains exactly one `assert` entry. The later fact's `valid_from`, `valid_to`, and `fact_id` stay as they were. Half-open ranges then abut: the closed fact ends at `at`, the new fact starts at `at` and ends at the next start, and recall at `at` returns the new fact.

`INSERT_FACT` gains a bound `valid_to` (`NULL` for unkeyed and for a keyed assert with no later start) in place of the hardcoded `NULL` at `sqlite/mod.rs` lines 37–39. Log insertion is unchanged. `fact_id` remains the asserting `seq`.

Rejected: computing the close and the new `valid_to` in SQL (`UPDATE ... WHERE valid_from < ?` plus `INSERT ... SELECT MIN(valid_from)`). The approved approach is range logic in Rust. A SQL-only abutment would also leave F5's replay and F6's Postgres backend to re-derive the same rule from statements.
Rejected: appending an `invalidate` log entry for the close. Invalidate is F4's operation. Q7's assert is one successful write with one new fact id, and the design's log is the append of that operation. `valid_to` stays a `facts` cache derived by `plan_keyed_assert`.
Rejected: superseding an equal `valid_from` by shrinking the old fact to an empty `[at, at)`. Q7 rejects that case with `duplicate_start` and writes nothing, so every stored range stays non-empty and two concurrent asserts at one start do not pick a winner by commit order.
Rejected: leaving the comparisons inline in `insert_assert` with no shared function. F5 must replay this rule and F6 must run it on Postgres. `slot.rs` is not behind `feature = "sqlite"`, so both can call it. The call site is still `insert_assert` inside the immediate transaction.

### `previous` is a correlated slot subquery at read time

`Memory::previous` stays `Option<u64>`. No `previous` column is added to `facts` or `log`. `RecallRequest` and `RecallAllRequest` gain no field. F3's recall is the current-state read F2 already implements (there is still no `as_of_seq` input). For each memory that read returns, `previous` is the `fact_id` of the slot fact with the greatest `valid_from` strictly less than that memory's `valid_from`, or `None` when the memory is unkeyed or no such fact exists. The search ignores `valid_to` and ignores gaps. A fact whose `valid_from` is after the query `at` is not a candidate: the subquery bounds on the returned row's own `valid_from`, and every returned row has `valid_from <= at`.

`RECALL_QUERY` and `RECALL_ALL_QUERY` keep their current filters and `ORDER BY`. Both gain the same selected expression, aliased here as `f`:

```sql
CASE WHEN f.key IS NULL THEN NULL ELSE (
  SELECT p.fact_id FROM facts AS p
  WHERE p.world = f.world
    AND p.timeline = f.timeline
    AND p.observer = f.observer
    AND p.subject = f.subject
    AND p.key = f.key
    AND p.valid_from < f.valid_from
  ORDER BY p.valid_from DESC
  LIMIT 1
) END
```

`memory_from_fact` maps that column to `Memory::previous` (`NULL` becomes `None`). The outer scan still addresses `facts` through `facts_lookup`. The subquery addresses one slot. `facts_slot_start` (next decision) is the index for that lookup. The read stays in today's deferred transaction, together with the `head_seq` read, and still writes nothing.

F3 cannot build a gap: assert always closes the fact held at `at` and abuts the next start. The subquery's omission of `valid_to` is what makes F4's gap case ("previous is the fact at `[1]` even though `[3, 5)` holds nothing") the same query. F3's conformance case checks the nearest-start rule on abutting facts, including a chain of three starts where the latest previous skips the oldest.

Rejected: a stored `previous` column maintained during assert. The design says previous is worked out at read time and is not stored. A column would have to be rewritten when a middle fact is inserted, and F5's replay would have a second piece of cache to rebuild.
Rejected: one follow-up `SELECT` per memory from Rust. The approved approach is a slot subquery in the recall statements the backend already runs.
Rejected: adding `as_of_seq` or `with_previous` to the request types in F3. F2 left both to F4 and F5 because no F3 criterion passes them. "Without `as_of_seq`" describes the request F2 already has.

### Schema version 2 adds the unique partial index `facts_slot_start`

F2's migration list is the versioning mechanism. An index is a schema object, so an existing version-1 file must receive it through a new migration. Rewriting `MIGRATION_1` would leave every store already stamped `schema_version = 1` without the index, because that migration does not run again.

`crates/palace/src/sqlite/schema.rs` becomes:

```rust
const CURRENT_SCHEMA_VERSION: i64 = 2;

const MIGRATION_2: &str = r#"
CREATE UNIQUE INDEX facts_slot_start
  ON facts (world, timeline, observer, subject, key, valid_from)
  WHERE key IS NOT NULL;
"#;

const MIGRATIONS: &[(i64, &str)] = &[(1, MIGRATION_1), (2, MIGRATION_2)];
```

`open_or_migrate` is unchanged. A fresh file runs both statements and inserts `schema_version` 2. A file at version 1 runs `MIGRATION_2` only and updates `meta.schema_version` to 2. The row contents of `log`, `facts`, and `worlds` stay as they were. A file already at 2 runs no migration statements. A file above 2 still returns `SchemaTooNew` and writes nothing. `CREATE INDEX` runs inside the same `BEGIN IMMEDIATE` as the rest of open, so a failure rolls back and leaves `schema_version` at 1.

The index is a backstop for Q7's equal-start rule and the lookup index for the slot load and the previous subquery. It does not encode range overlap: two different `valid_from` values in one slot are allowed, and `plan_keyed_assert` is what keeps those ranges from overlapping. Unkeyed rows have `key` NULL, fail the `WHERE` clause, and stay out of the index, so F2's overlapping unkeyed facts remain legal. Column order follows `facts_lookup`: `world`, `timeline`, `observer`, `subject`, then the slot key and `valid_from`. `timeline` is in the index so a later branching-timeline feature can write a second timeline without another schema bump to widen this index. v1 still writes only `main`. The same keyed start on two timelines is two different index keys. The slot load and the subquery still filter `timeline = 'main'`, matching every other facts query.

`map` stays "any `rusqlite::Error` is `StoreUnavailable`". A unique-index violation therefore rolls back as `StoreUnavailable`. The host-facing `duplicate_start` comes only from `plan_keyed_assert`, which runs before the insert. A primary-key conflict on `(world, seq)` is the same SQLite constraint class and must stay `StoreUnavailable`.

F2's unit test `newer_schema_version_is_rejected` writes the literal `schema_version = 2` and expects `SchemaTooNew` (`schema.rs`, lines 209–224). After this bump, 2 is the current version. The test must write `CURRENT_SCHEMA_VERSION + 1` and expect that stored value to remain after the rejected open. The criterion is unchanged: a version greater than the library's is rejected and the rows stay. `reopen_leaves_schema_version_unchanged` and `creates_tables_on_first_open` compare against `CURRENT_SCHEMA_VERSION` and the four table names; they keep passing on version 2.

Rejected: creating the index on every open with `CREATE UNIQUE INDEX IF NOT EXISTS` and leaving `schema_version` at 1. F2's equal-version open runs no further statements. A side path would be a second schema mechanism beside `MIGRATIONS`.
Rejected: leaving `timeline` out of `facts_slot_start`. Branching timelines are out of scope for v1, but the column already exists on `facts` and is the second column of `facts_lookup`. Omitting it would make two timelines share one keyed start and would force a second schema bump when branching arrives.
Rejected: a non-unique index that only speeds lookup. Q7 forbids two keyed starts at one position. The unique index is what stops a missed pre-check from committing that pair. The Rust plan remains the path that returns `duplicate_start`.
Rejected: rebuilding `facts` during migration 2. F2 keyed rows were stored without replacement. The library is unpublished, and this feature does not rewrite existing payloads or ranges. New asserts use the plan. A version-1 file whose keyed slot already has duplicate `valid_from` values fails `CREATE UNIQUE INDEX`; open returns `StoreUnavailable` and the rolled-back transaction leaves version 1 and the rows in place. A version-1 file whose keyed facts overlap on different starts (both `valid_to` NULL) migrates with those rows unchanged. A later assert in that slot returns `StoreUnavailable` and writes nothing only when more than one of those facts is held at the new `at`. An assert that finds a single held fact follows the plan. Conformance builds fresh files, which never hit either case.

### Concurrency stays on the rollback journal, `busy_timeout = 5000`, and `BEGIN IMMEDIATE`

F3's wait criterion is two writers, both stored, with contiguous sequences. SQLite already provides that with the connection F2 opens. `BEGIN IMMEDIATE` takes the reserved lock at the start of the transaction. The other connection's `BEGIN IMMEDIATE` gets `SQLITE_BUSY`. `PRAGMA busy_timeout = 5000` retries until the first transaction commits or the timeout expires. Each `Palace` holds its own `Mutex<Connection>`. The mutex serializes calls on one handle. Cross-handle exclusion is SQLite's file lock, which is what the criterion means by a busy write lock.

WAL is not enabled. WAL still allows only one writer; it lets readers proceed during a write. F3's criterion does not require a reader during a write. The design names `BEGIN IMMEDIATE` for SQLite and does not name a journal mode. WAL would add `-wal` and `-shm` sidecars beside the single store file the harness opens. The default rollback journal stays.

The timeout stays 5000 milliseconds. One keyed assert is a slot read plus a handful of writes. Two such transactions finish inside that window. A busy error that outlives the timeout still maps to `StoreUnavailable`, as F2 specified.

The success case uses two `Harness::open` values, moved onto two threads, each asserting once into the same world with a different key. Distinct keys keep Q7 from rejecting the loser. One shared `Palace` would serialize on the mutex and would never enter the busy handler, so the case would not show the lock the criterion names. Which thread receives seq 1 is not asserted. The sorted sequence numbers are `1, 2`, each `fact_id` equals its `seq`, and recall returns both payloads.

A second concurrent case asserts the same slot at the same position from two handles. Exactly one call returns `Ok`, the other returns `DuplicateStart`, `as_of_seq` is 1, and one fact is stored. That is Q7 under the write lock: the second transaction's slot read sees the first commit, and the plan rejects before it writes. The outcome does not depend on which thread wins.

Rejected: `PRAGMA journal_mode = WAL`. It does not admit a second writer, and it changes the on-disk shape F2's single-file harness relies on.
Rejected: raising `busy_timeout` in this feature. F2 left that constant adjustable if the concurrent case exceeded it. The case above is two short asserts. The risk section records what a timeout looks like.
Rejected: a process-wide write mutex in the library. The design's wait is the store lock. A library mutex would hide a broken `busy_timeout` and would not match a second process, which F8's many BEAM processes also need.

### The public surface is unchanged; F3 adds conformance cases on the F2 harness

Callers already pass `AssertRequest.key` and already receive `Memory::previous`, `Memory::valid_to`, and `PalaceError::DuplicateStart`. F3 changes what a keyed assert and a current-state recall do with those fields. It adds no method, no request field, and no error variant. `#![deny(missing_docs)]` stays satisfied without a new public item. `probe_worlds_rows` stays the suite's only inspection hook.

New cases live in `crates/palace/tests/conformance/cases.rs` and are generic over `Harness`. `tests/conformance/sqlite.rs` adds one `conformance_suite!` line per case. The harness trait is unchanged: `open` already returns another `Palace` on the same file, which is what two handles need. `Palace` is `Send` (`Box<dyn Backend + Send + Sync>`). The SQLite harness's `TempDir` stays on the test thread.

Rejected: a SQLite-only concurrent test that opens `rusqlite::Connection` itself. The PRD requires the case bodies to be the ones Postgres runs later, asserting only through `Palace` and the worlds probe.
Rejected: putting the two handles behind a new `Harness` method. `open` is already the shared entry point F2 added for this case.

## Reuse

- F2's `Palace`, `Backend`, `SqliteBackend`, `with_immediate`, `with_deferred`, `end_tx`, `map`, `require_non_empty`, `head_seq`, and the worlds upsert. Keyed assert is a branch inside `insert_assert`, not a new operation.
- F2's `AssertRequest.key`, `Memory::{key, valid_to, previous}`, and `PalaceError::DuplicateStart`. The types and the display text stay. F3 is the first caller that constructs `DuplicateStart` and the first caller that sets `previous` to `Some`.
- F2's migration runner (`MIGRATIONS`, `open_or_migrate`, `BEGIN IMMEDIATE` around open). F3 appends version 2. It does not fork the runner.
- F2's conformance harness (`Harness`, `conformance_suite!`, on-disk `tempfile` store). F3 adds functions and macro lines.
- F2's `facts_lookup` index and `RECALL_QUERY` / `RECALL_ALL_QUERY` shape. The outer predicates and ordering stay so `current_state_recall_uses_facts_lookup_index` still names `facts_lookup`, reads `facts`, and does not read `log`.
- F1's `Position` encoding and `Ord`. No change to `position.rs`.
- none for a new public type, a WAL pragma, a stored `previous` column, or an invalidate/revert path — those belong to later features or are rejected above.

## Interfaces

Public crate root is unchanged. These signatures are the F3 contract:

```rust
impl Palace {
    #[cfg(feature = "sqlite")]
    pub fn open_sqlite<P: AsRef<std::path::Path>>(path: P) -> Result<Palace, PalaceError>;

    pub fn assert(&self, request: AssertRequest) -> Result<AssertResult, PalaceError>;
    pub fn recall(&self, request: RecallRequest) -> Result<RecallResult, PalaceError>;
    pub fn recall_all(&self, request: RecallAllRequest) -> Result<RecallAllResult, PalaceError>;
    pub fn history(&self, request: HistoryRequest) -> Result<HistoryResult, PalaceError>;
}
```

`AssertRequest.key: Option<String>` stores a non-empty key and drives replacement. `None` stays the unkeyed F2 insert. `RecallRequest` remains `world`, `observer`, `subject`, `at`.

Crate-private additions:

- `crates/palace/src/slot.rs`: `SlotFact`, `KeyedAssertPlan`, `plan_keyed_assert`, declared in `lib.rs` as `mod slot` (not `pub`).
- `crates/palace/src/sqlite/schema.rs`: `CURRENT_SCHEMA_VERSION = 2`, `MIGRATION_2`, the `facts_slot_start` index.
- `crates/palace/src/sqlite/mod.rs`: slot `SELECT`, `INSERT_FACT` with a bound `valid_to`, the close `UPDATE`, and the previous expression on both recall queries.

Index:

```sql
CREATE UNIQUE INDEX facts_slot_start
  ON facts (world, timeline, observer, subject, key, valid_from)
  WHERE key IS NOT NULL;
```

Boundaries. F3 does not implement `invalidate`, `revert`, `export`, `import`, `with_previous`, `earlier`, or any `as_of_seq` request field. It does not open Postgres, edit `.github/workflows/ci.yml`, or change `README.md` (the existing unkeyed doctest keeps passing). It does not add a `previous` column, a journal-mode pragma, or a connection pool. Files touched: `crates/palace/src/lib.rs` (one `mod slot`), `crates/palace/src/slot.rs` (new), `crates/palace/src/sqlite/mod.rs`, `crates/palace/src/sqlite/schema.rs`, `crates/palace/tests/conformance/cases.rs`, `crates/palace/tests/conformance/sqlite.rs`.

## Data flow

A keyed `assert` validates identifiers, then takes the connection mutex and opens `BEGIN IMMEDIATE`. It loads the slot `(world, timeline 'main', observer, subject, key)`, decodes positions, and calls `plan_keyed_assert`.

Worked example, one slot, the order the first acceptance case uses. Assert at `[1]` (fact 1, `valid_to` NULL). Assert at `[9]`: fact 1 is held, so its `valid_to` becomes `[9]`; fact 2 starts at `[9]` and has `valid_to` NULL. Assert at `[5]`: fact 1 is held (`valid_from` `[1] < [5]` and `valid_to` `[9] > [5]`); fact 2 starts strictly after `[5]`. The plan closes fact 1 at `[5]`, inserts fact 3 with `valid_to` `[9]`, and leaves fact 2's row as it was. Recall at `[5]` returns fact 3 only. Recall at `[1]` returns fact 1 with `valid_to` `[5]`. Recall at `[9]` returns fact 2. The three ranges `[1, 5)`, `[5, 9)`, `[9, ∞)` do not overlap.

The second acceptance shape has a single fact at `[9]`. Assert at `[5]` finds no fact held at `[5]` and one later start. It inserts a fact with `valid_to` `[9]` and does not update the `[9]` row. Recall at `[5]` returns only the new fact. Recall at `[9]` returns the original fact.

`DuplicateStart` returns from the plan before the log insert, the fact insert, the close, and the worlds upsert. Recall's `as_of_seq`, history's length, and the worlds probe stay at their pre-call values. The existing fact's payload and validity are unchanged. This applies when the existing `valid_from` is still open and when a later assert has already closed it.

An unkeyed assert in the same pair does not load a slot and does not set anyone's `valid_to`. F2's `recall_returns_exact_payload_and_unkeyed_fields` and the same-position pair inside `recall_all_orders_by_subject_then_valid_from_then_id` remain the regression for that.

Current-state `recall` and `recall_all` are F2's reads plus the previous column. For the chain above, recall at `[9]` yields fact 2 with `previous` 3; recall at `[5]` yields fact 3 with `previous` 1; recall at `[1]` yields fact 1 with `previous` `None`. `recall_all` at the same position returns that same `previous` on the keyed memory. An unkeyed memory returned beside it has `previous` `None`.

Invariants:

- A keyed slot's stored ranges do not overlap after every successful assert in that slot. Each range is non-empty (`valid_from < valid_to` when `valid_to` is present).
- An equal `valid_from` in a slot never commits. The log head moves only when `assert` returns `Ok`.
- A successful assert appends exactly one `log` row and one `facts` row. A close updates `valid_to` on an existing `facts` row and appends nothing else.
- The later fact in the slot is not updated. Its `fact_id` stays the seq of the assert that created it.
- `AssertResult.fact_id == AssertResult.seq` for keyed and unkeyed asserts, including asserts that close a held fact.
- `previous` is `None` for every unkeyed memory and for a keyed memory with no earlier `valid_from` in its slot. Otherwise it is the nearest earlier `valid_from` in that slot, gaps ignored, and it is never the id of a fact that starts after the query `at`.
- Reads write nothing. Replacement's only writes are the immediate transaction above.
- `timeline` on every new row is `main`. Slot identity for the plan is `(world, 'main', observer, subject, key)`.
- Two immediate transactions on one file do not interleave their slot read with the other transaction's writes. The second sees the first's committed `facts` and `head_seq`.

## Failure handling

`EmptyArgument`: unchanged. Empty world, observer, subject, or present-but-empty key returns before a transaction. The log head is unchanged.

`DuplicateStart`: `plan_keyed_assert` found `valid_from == at` in the slot. No `INSERT` and no `UPDATE` have run. `end_tx` rolls back the immediate transaction. `as_of_seq`, history length, the worlds probe, and the existing fact are unchanged. The code string is `duplicate_start`.

`StoreUnavailable`: unchanged mapping for SQLite failures, plus three local cases. Corrupt stored position bytes on the slot read. More than one fact held at `at`. The close `UPDATE` changed a row count other than 1. Each of these rolls back, so a rejected assert does not move `head_seq`. A `SQLITE_BUSY` that outlives `busy_timeout` is still `StoreUnavailable`. A `facts_slot_start` violation is `StoreUnavailable` as well; callers see `duplicate_start` only from the planner. Migration 2 failing its unique index (a version-1 file that already has two keyed rows with the same start) rolls back inside open and returns `StoreUnavailable`, leaving `schema_version` at 1.

`SchemaTooNew`: unchanged, now meaning a stored version greater than 2. The rejected open writes nothing.

A committed keyed assert is one transaction: log row, fact row, optional close, worlds head. A crash before commit leaves none of them. A crash after commit leaves all of them. There is no committed assert whose close was lost.

## Risks

- Version-1 files with two keyed facts at the same `valid_from` cannot open under version 2. Version-1 files with overlapping keyed ranges on different starts do open, and the rows stay as F2 wrote them. A later keyed assert returns `StoreUnavailable` only when more than one of those rows is held at the new `at` (every overlapping start is strictly before `at` and still open). An assert that finds a single held fact follows the plan and closes that one fact. Both outcomes are accepted because the crate is unpublished and F2's keyed writes were specified as "store the key, do not replace". Conformance uses fresh files. There is no repair migration.
- `newer_schema_version_is_rejected` hardcodes version 2. Shipping the bump without retargeting that literal makes `cargo test` fail for a reason that is not a product regression. The acceptance table includes the retarget.
- The previous subquery adds a correlated scan to the statement `current_state_recall_uses_facts_lookup_index` explains. The outer plan must still name `facts_lookup`. The subquery should name `facts_slot_start` once keyed rows exist. The test's 1,000 facts are unkeyed, so they are absent from the partial index; the assertion is on the whole plan text containing `facts_lookup`, containing `facts`, and not containing `log`. If a SQLite planner change drops `facts_lookup` from that text, the fix is the outer query shape, not a weakening of the F2 criterion.
- `busy_timeout` of 5 seconds is the whole allowance for the other writer, including a stalled CI host. A timeout fails the concurrent case with `StoreUnavailable`. That failure is visible. This feature does not lengthen the pragma.
- F2's architecture said the next schema bump was not expected in F3–F5 because those features added rows. F3 bumps anyway, because the index is schema. F4 and F5 are still expected to add operations over these tables without a further bump: `previous` is not stored, and invalidate writes the existing `valid_to` column. F5's replay must call `plan_keyed_assert` rather than a second copy of the rule, or the property test's "facts equals replay" check will drift.
- The gap sentence in the design (previous survives a hole in the slot) is not constructible with assert alone. F3 tests nearest-`valid_from` on abutting facts and implements the subquery without a `valid_to` predicate. F4's invalidate case is the first end-to-end gap.

## Acceptance tests

`cargo test` at the repository root runs the F2 suite and these cases on SQLite. No `PALACE_TEST_POSTGRES_URL`. Cases in `cases.rs` see only `palace::*` and `Harness`. Schema tests stay unit tests in `schema.rs` because they read `sqlite_master` and `meta`.

`tests/conformance/sqlite.rs` adds these lines inside `conformance_suite!`:

```rust
#[test]
fn keyed_assert_closes_held_and_abuts_later() {
    cases::keyed_assert_closes_held_and_abuts_later::<$harness>();
}
#[test]
fn keyed_assert_before_only_fact() {
    cases::keyed_assert_before_only_fact::<$harness>();
}
#[test]
fn keyed_duplicate_start_leaves_log_unchanged() {
    cases::keyed_duplicate_start_leaves_log_unchanged::<$harness>();
}
#[test]
fn keyed_recall_previous_is_nearest_earlier_start() {
    cases::keyed_recall_previous_is_nearest_earlier_start::<$harness>();
}
#[test]
fn keyed_replacement_follows_position_order() {
    cases::keyed_replacement_follows_position_order::<$harness>();
}
#[test]
fn concurrent_asserts_both_succeed() {
    cases::concurrent_asserts_both_succeed::<$harness>();
}
#[test]
fn concurrent_asserts_seqs_are_contiguous() {
    cases::concurrent_asserts_seqs_are_contiguous::<$harness>();
}
#[test]
fn concurrent_asserts_fact_id_equals_seq() {
    cases::concurrent_asserts_fact_id_equals_seq::<$harness>();
}
#[test]
fn concurrent_same_slot_start_returns_duplicate_start() {
    cases::concurrent_same_slot_start_returns_duplicate_start::<$harness>();
}
```

The three success-concurrency functions share one helper that opens two handles, spawns two threads, and joins both `AssertResult`s. Each handle asserts once into world `wheel-of-time`, observer `rand`, subject `moiraine`, at `[1]`, with keys `trust` and `oath` and distinct payloads. The same-start helper uses key `trust` and position `[1]` on both handles.

`keyed_replacement_follows_position_order` is the assumption test for byte order across the Rust plan and the SQL subquery. In one slot it asserts at `[-1]`, then `[2, 6]`, then `[2, 5]`. The fact at `[-1]` closes at `[2, 5]`. The new fact's `valid_to` is `[2, 6]`. The fact at `[2, 6]` is unchanged. Recall at `[2, 5]` returns only the new fact, and its `previous` is the `[-1]` fact. Recall at `[2, 5, 1]` returns that same new fact (the prefix sorts after `[2, 5]` and before `[2, 6]`). Recall at `[2, 6]` returns the late fact with `previous` equal to the `[2, 5]` fact.

`plan_keyed_assert` also has a unit test in `slot.rs`: equal start yields `DuplicateStart`; one held fact plus a later start yields that close and that `valid_to`; no held fact yields `close: None`; two held facts yield `StoreUnavailable`; an unkeyed caller never reaches the function. The store cases above are the ones that lock the SQL binding.

| Criterion | Test |
| --- | --- |
| Keyed fact held at `at`, plus a strictly later start: held `valid_to` becomes `at`, new fact ends at the later `valid_from`, later fact unchanged, ranges do not overlap | `cases::keyed_assert_closes_held_and_abuts_later::<H>`. Assert key `trust` at `[1]`, then `[9]`, then `[5]`. Also asserts one unkeyed fact and one different key overlapping `[5]` still have `valid_to` `None` and still appear in recall. History length is 3 keyed asserts plus those extras, every new op is `Assert`, and the closed fact's history row is unchanged. |
| Only fact starts at `[9]`; assert at `[5]`: new fact is `[5, 9)`, the `[9]` fact is still held at `[9]`, recall at `[5]` returns only the new fact | `cases::keyed_assert_before_only_fact::<H>`. Also recalls at `[8]` (new fact) and at `[9]` (original fact, `valid_to` still `None`). |
| Equal `valid_from` returns `duplicate_start` and the log head is unchanged | `cases::keyed_duplicate_start_leaves_log_unchanged::<H>`. Second assert at `[5]` returns `Err(PalaceError::DuplicateStart)` with `code()` `duplicate_start`. `as_of_seq` stays 1, history length stays 1, worlds probe stays 1, payload and `valid_to` `None` unchanged. A following assert at `[9]` succeeds (seq 2) and a further assert at `[5]` is `DuplicateStart` again with `as_of_seq` still 2, covering a start that is no longer open. |
| Keyed recall without `as_of_seq`: `previous` is the nearest earlier `valid_from` in the slot, or null | `cases::keyed_recall_previous_is_nearest_earlier_start::<H>`. Chain `[1]`, `[9]`, `[5]`. Recall at `[9]` has `previous` of the `[5]` fact; at `[5]`, `previous` of the `[1]` fact; at `[1]`, `previous` `None`. `recall_all` at `[9]` reports that same `previous`. An unkeyed memory in the same results has `previous` `None`. |
| Position order, including a negative component and a prefix, drives the close, the abutment, and `previous` | `cases::keyed_replacement_follows_position_order::<H>` |
| Two handles, one store, concurrent asserts into one world: both succeed and every assert is stored (the store waits on the write lock) | `cases::concurrent_asserts_both_succeed::<H>` |
| Those asserts: sequence numbers contiguous from 1 | `cases::concurrent_asserts_seqs_are_contiguous::<H>`. Sorted seqs are `[1, 2]`. History seqs are `[1, 2]`. |
| Those asserts: fact ids equal the asserting sequence numbers | `cases::concurrent_asserts_fact_id_equals_seq::<H>`. Each `AssertResult` has `fact_id == seq`, and recall's memory ids are that set. |
| Two handles asserting the same slot at the same position: one success, one `duplicate_start`, head unchanged beyond the winner | `cases::concurrent_same_slot_start_returns_duplicate_start::<H>` (Q7's concurrent-start assumption) |
| F2 schema-too-new criterion still means "greater than the library" | `sqlite::schema::newer_schema_version_is_rejected`, writing `CURRENT_SCHEMA_VERSION + 1` |
| Fresh open and a version-1 file both end at schema version 2 with `facts_slot_start`; version-1 rows survive | `sqlite::schema::slot_index_exists_on_fresh_open` and `sqlite::schema::upgrades_version_1_store_adding_slot_index`. The upgrade test applies `MIGRATION_1` only, inserts `schema_version` 1 and one fact, calls `open_or_migrate`, and checks version 2, the index name in `sqlite_master`, and the fact row. |
| The partial unique index rejects a second keyed start and allows two unkeyed rows at one `valid_from` | `sqlite::schema::facts_slot_start_is_unique_for_keyed_starts_only` (raw inserts after open) |
| F2 current-state plan still names `facts_lookup` and does not read `log` | existing `sqlite::current_state_recall_uses_facts_lookup_index` |
| F2 and F3 conformance cases pass on SQLite | `cargo test` |

## Sequencing

F4 adds `invalidate` and `with_previous` / `earlier`. `previous` on an ordinary recall stays this subquery. `earlier` walks the same slot by `valid_from`, nearest first. Invalidate creates the gaps this subquery already ignores. F4 should not add a `previous` column.

F5's replay rebuilds `facts` by applying active log entries in `seq` order. For each active keyed assert it calls `plan_keyed_assert` on the slot as of the earlier entries. A rejected `duplicate_start` has no log row, so replay never sees it. `as_of_seq` is still F5's request field, not F3's. The property test's "every facts row equals that replay" check is only sound if replay and `insert_assert` share this function.

F6 implements `Backend` for Postgres and registers the same `cases` functions, including the threaded ones. Postgres serializes a world with `SELECT ... FOR UPDATE`, not with SQLite's file lock. The case bodies stay free of SQLite types. F6's migration list needs a unique partial index on `(world, timeline, observer, subject, key, valid_from) WHERE key IS NOT NULL`, in Postgres syntax. That translation is F6's work. The column list and the `WHERE` clause are the contract this feature fixes.
