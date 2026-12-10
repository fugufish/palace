# Palace design

Status: draft, 2026-12-04; F1–F6 core behavior is implemented in the Rust SQLite and Postgres backends. Other planned work remains unimplemented.

## What Palace is

Palace is a temporal memory graph. It stores what one entity knows about another, and answers one question deterministically:

> At position P, what does entity X know about entity Y?

A position is a point in whatever counts as time for the host application. It can be a real date and time ("9 June 2023, 5:45 pm"), or a story position ("book 2, chapter 5"), or a game tick. Memories can be added, replaced, ended and reverted, and every past answer stays reproducible.

Intended users are games (NPC knowledge), fiction and story tools such as Sagaly, and AI applications that need an auditable record of what an agent knew and when.

## Goals

- **Deterministic reads.** The same query against the same log position always returns the same result, in the same order.
- **Pluggable positions.** Nothing in Palace assumes a clock.
- **Embeddable.** Palace is a library that runs inside the host process, so lookups are fast enough for games.
- **Configurable store.** SQLite and Postgres are supported from the first version, behind one storage interface.
- **Corrections without loss.** Updating, ending and reverting memories never destroys history.

## Not in the first version

These were discussed and deliberately deferred:

- A wire service (Redis-like server) and a hosted offering. Both would wrap this library later.
- Tenants and multi-tenancy.
- Branching timelines. The `timeline` column exists from the start; only `main` is used.
- Replication and failover.
- NATS JetStream as a store.
- Extracting memories from text with an LLM. Palace stores what it is given.
- Permanent deletion. The log never destroys history, so there is no way yet to erase a memory for good. A `purge` operation is known future work.

Ruled out: a Postgres extension, a custom storage engine, and adopting XTDB.

## Concepts

| Term | Meaning |
|---|---|
| Store | One SQLite file or one Postgres database. A store can hold many worlds. |
| World | One self-contained set of memories, such as a game save or a story. Every row carries a world id, and nothing is shared between worlds. |
| Entity | Anything that can know or be known. An opaque string chosen by the host. Palace keeps no entity table. |
| Observer | The entity that holds a memory. |
| Subject | The entity the memory is about. |
| Position | A point in the host's notion of time. See below. |
| Fact | One memory: observer, subject, optional key, payload, and the range of positions over which it is held. |
| Key | An optional slot name within an observer and subject pair, such as `trust`. |
| Log | The append-only list of every change. The source of truth. |
| Sequence (`seq`) | The position of an entry in a world's log. Defines transaction order within that world. |
| Timeline | A named line of positions. Reserved for branching. |

## Positions

A position is a list of signed 64-bit integers, compared element by element, with a shorter list sorting before any longer list it is a prefix of.

- Real time: `[1686332700000000]` (microseconds since the epoch).
- Story position: `[2, 5]` for book 2, chapter 5. `[2, 5, 3]` adds a scene and sorts after `[2, 5]` and before `[2, 6]`.

The host maps its own notion of time to this form; Palace never interprets the numbers. Adding a finer component later needs no migration.

Positions are stored as bytes: each integer as 8 bytes, big-endian, with the sign bit flipped. Byte-wise comparison then equals position order, so SQLite `BLOB` and Postgres `bytea` columns index them correctly with an ordinary B-tree.

A fact is held over a half-open range: from `valid_from` inclusive to `valid_to` exclusive. A missing `valid_to` means it is still held.

## Operations

Every operation takes a world id as its first argument, omitted below. All operations are data in, data out. No operation takes a callback from the host. This keeps the API identical whether Palace is embedded or, later, reached over a socket.

| Operation | Effect |
|---|---|
| `assert(observer, subject, key?, at, payload)` | Adds a fact held from `at` onward. Returns the fact id and `seq`. |
| `invalidate(fact_id, at)` | Ends a fact at `at`: the observer stops holding it from that position. |
| `revert(seq)` | Undoes a single earlier log entry, as if it had never been recorded. Reverting a revert restores the entry. |
| `recall(observer, subject, at, as_of_seq?, with_previous?)` | Returns the facts the observer holds about the subject at `at`. With `with_previous`, each keyed fact also carries the earlier facts from its slot. |
| `recall_all(observer, at, as_of_seq?)` | The same, across every subject. |
| `history(observer, subject)` | The log entries for a pair, in order. |
| `export()` / `import()` | Writes or reads a world's whole log in a canonical form. |

A fact's id is the `seq` of the entry that asserted it. Ids are therefore deterministic, never random, and unique within a world.

### Keys and replacement

- **With a key**, the facts in a slot (observer, subject, key) never overlap. Asserting at `at` ends the fact that was held at `at`, and the new fact runs until the next fact in that slot begins, if there is one. This makes it safe to go back and add something in chapter 2 after chapter 9 has been written.
- **Without a key**, facts accumulate. Nothing is replaced.

### Previous memories

A replaced memory is not forgotten: the observer can know it used to hold it ("remember back when I hated you?"). Every keyed fact in a result therefore carries `previous`, the id of the nearest earlier fact in the same slot, or `null` if there is none. Earlier means an earlier `valid_from`, whether or not there was a gap between the two.

- `previous` is worked out at read time from the slot's facts. It is not stored.
- It only looks backward from `at`. A fact that begins after `at` is never revealed.
- `with_previous` returns the whole chain of earlier facts for each slot, oldest last, so the host does not have to walk it one id at a time.
- Whether a character actually brings up an old belief is the host's decision. Palace only reports that it exists.

### Invalidate versus revert

- `invalidate` is a statement about the world: Rand stopped trusting Moiraine in chapter 30.
- `revert` is a statement about the record: that entry was a mistake.
- A revert that would make replay conflict with later entries returns `revert_conflict` and appends nothing.

## What the state is

The state of a store is defined as the result of applying every log entry in `seq` order, skipping entries that have been reverted. This definition is normative. Everything else, including the `facts` table, is a cache of it.

A read as of sequence N applies only entries up to N, and only honours reverts recorded up to N.

## Storage

Two main tables and two small bookkeeping tables, the same on both backends apart from column types.

```sql
-- Source of truth. Rows are only ever appended.
CREATE TABLE log (
  world       TEXT    NOT NULL,
  seq         INTEGER NOT NULL,      -- transaction order within the world
  op          TEXT    NOT NULL,      -- 'assert' | 'invalidate' | 'revert'
  target_seq  INTEGER,               -- invalidate: the fact; revert: the entry undone
  timeline    TEXT    NOT NULL DEFAULT 'main',
  observer    TEXT,
  subject     TEXT,
  key         TEXT,
  at          BLOB,                  -- position the entry takes effect
  payload     BLOB,                  -- opaque to Palace
  recorded_at INTEGER NOT NULL,      -- wall clock; informational, never used in results
  PRIMARY KEY (world, seq)
);
CREATE INDEX log_pair ON log (world, timeline, observer, subject, seq);

-- Derived from the log. Can be dropped and rebuilt by replay.
CREATE TABLE facts (
  world      TEXT    NOT NULL,
  fact_id    INTEGER NOT NULL,       -- seq of the asserting entry
  timeline   TEXT    NOT NULL,
  observer   TEXT    NOT NULL,
  subject    TEXT    NOT NULL,
  key        TEXT,
  valid_from BLOB    NOT NULL,
  valid_to   BLOB,                   -- NULL = still held
  payload    BLOB    NOT NULL,
  PRIMARY KEY (world, fact_id)
);
CREATE INDEX facts_lookup ON facts (world, timeline, observer, subject, valid_from);

-- One row per world: the head of its log.
CREATE TABLE worlds (
  world    TEXT PRIMARY KEY,
  head_seq INTEGER NOT NULL
);

-- One row: the schema version.
CREATE TABLE meta (
  schema_version INTEGER NOT NULL
);
```

The current-state lookup is one indexed query:

```sql
SELECT * FROM facts
WHERE world = ? AND timeline = ? AND observer = ? AND subject = ?
  AND valid_from <= :at
  AND (valid_to IS NULL OR valid_to > :at)
ORDER BY valid_from, fact_id;
```

A read with an older `as_of_seq` replays that pair's log entries instead. Pair histories are small, so this is cheap.

### Writes and ordering

Several processes may embed Palace against the same Postgres store, so the library holds no state between calls and cannot assume it is the only writer.

- Every write is one transaction that appends to `log` and updates `facts` together.
- `seq` is taken from the world's `head_seq` under a lock, so sequence order always equals commit order. SQLite uses `BEGIN IMMEDIATE`; Postgres uses `SELECT ... FOR UPDATE` on the world's row in `worlds`. Ordinary Postgres sequences are not used, because they can commit out of order and would break reproducible reads.
- Writes are therefore serial within a world. On Postgres, different worlds do not block each other.
- A revert rebuilds the affected pair's `facts` rows by replaying that pair's log.

### Migrations

- The library owns its schema. On open it checks `schema_version`, applies its own forward-only migrations, and refuses a store newer than itself.
- For Postgres, the migrations are also exposed so a host application can run them from its own migration step.
- `facts` never needs a data migration: it is rebuilt from the log.
- Payloads are the host's concern. Palace does not read them.
- `export` and `import` move a world between backends and act as the escape hatch.

## Result shape

`recall("rand", "moiraine", at: [2, 5])`:

```json
{
  "world": "wheel-of-time",
  "observer": "rand",
  "subject": "moiraine",
  "timeline": "main",
  "at": [2, 5],
  "as_of_seq": 1842,
  "memories": [
    {
      "id": 977,
      "key": "trust",
      "value": {"level": "wary", "reason": "she hides her plans"},
      "valid_from": [1, 12],
      "valid_to": null,
      "previous": 412
    }
  ]
}
```

- `as_of_seq` is the log head when the answer was produced. Passing it back with the same query returns the identical result later.
- `memories` are ordered by `valid_from`, then `id`.
- `value` is returned exactly as stored.
- `previous` is the id of the earlier fact in the same slot, or `null`. Unkeyed facts always have `null`.

## Packaging

The core is written in Rust, because a game cannot embed the Elixir runtime.

| Piece | Purpose |
|---|---|
| Core crate | Positions, operations, replay rules, the storage interface. Its Rust API is the main interface. |
| SQLite backend | Bundled SQLite. |
| Postgres backend | Blocking client. |
| Elixir package | A binding to the core, published to Hex. |

Rust programs, including Rust game engines, use the core crate directly. A C-compatible layer is not planned for the first version. It would be a thin generated wrapper over the Rust API, added when a host that cannot call Rust directly (for example a C# or C++ engine) needs it.

The API is blocking, with no async runtime required of the host.

### Repository layout

The core and the Elixir binding live in this one repository and are versioned together.

```
palace/
  Cargo.toml              # Rust workspace
  crates/
    palace/               # core crate; `sqlite` and `postgres` are feature flags
  bindings/
    elixir/               # Mix project, published to Hex as `palace`
      native/palace_nif/  # Rustler crate, a member of the workspace
  docs/
```

- The Elixir binding is the only binding in the first version.
- The binding builds the native code from source inside the repository. Precompiled binaries for Hex users are a publishing step, added before the first release.
- The core stores payloads as raw bytes. The binding encodes values as JSON, so another language can read the same store later.
- The binding ships position helpers, such as `DateTime` to a position. Custom schemes are plain integer lists.
- Calls that touch the store run on the BEAM's dirty schedulers so they never block normal Elixir processes.
- The conformance suite lives with the core. The Elixir tests cover the binding itself: argument and result mapping, errors, and concurrency from many processes.

One known cost: an Elixir application using the Postgres store does not share transactions with Ecto. Palace opens its own connections.

## Testing

- One conformance suite defines the behaviour and runs against both backends.
- A property test checks that `facts` always equals a full replay of the log.
- Reproducibility test: a recorded `as_of_seq` returns the same bytes after further writes and reverts.

## Decisions

- **Core language:** Rust.
- **Replacement:** keyed slots, with a `previous` indicator on each keyed fact.
- **Worlds:** a world id column on every row, with a separate log sequence per world.
- **Interfaces:** the Rust API and the Elixir binding. A C-compatible layer and a wire service wait until something needs them.
- **Repository:** one monorepo holding the core crate and the Elixir binding.
- **Licence:** dual MIT or Apache-2.0.
