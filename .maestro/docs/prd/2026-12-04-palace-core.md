# Palace core
**Status:** Draft
**Design:** docs/design.md@5ec0827b1b527a13fa213bb125cc80a81a5453ec

Requirements for the first version of Palace in this repository. The design owns mechanism: table shapes, the facts-lookup query, lock statements, and replay. This PRD states the behaviour a test can check and points at the design for how a store implements it. Decisions in the design's Decisions section are closed. Answers under "Proposed answers for approval" are proposals for the approval review.

## Problem

Host applications need a deterministic answer to one question: at position P, what does entity X know about entity Y? Later corrections have to leave that answer reproducible. Palace treats this as an append-only log per world, with a derived facts table as a cache. The same log and the same query position return the same result, in the same order. The design states this problem; no separate demand study was supplied. See [What Palace is](../../../docs/design.md#what-palace-is), [Goals](../../../docs/design.md#goals), and [What the state is](../../../docs/design.md#what-the-state-is).

A position is an ordered list of signed 64-bit integers. It can stand for a clock time, a story position, or a game tick. Palace does not interpret the numbers. Memories can be added, replaced, ended, and reverted. The log is kept. See [Positions](../../../docs/design.md#positions) and [Previous memories](../../../docs/design.md#previous-memories).

The first version is a Rust library in this monorepo, with SQLite and Postgres behind one storage interface and an Elixir binding. Every operation in the design's operation table is in scope: `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `export`, and `import`.

### Constraints

- The public API is blocking. The host does not have to start an async runtime. No operation takes a host callback. See [Operations](../../../docs/design.md#operations) and [Packaging](../../../docs/design.md#packaging).
- The core and the Elixir binding live in this repository and are versioned together. The core stores payloads as raw bytes. The binding encodes JSON.
- SQLite is bundled with the library. Postgres is a blocking client behind a feature flag. The library holds no state between calls.
- The log is the source of truth. `facts` is a cache that replay can rebuild. Sequence numbers are per world. A write to a world takes one transaction. See [Writes and ordering](../../../docs/design.md#writes-and-ordering).
- The library owns its schema, applies forward-only migrations, and refuses a store newer than itself. Postgres migrations are also exposed for a host to run. See [Migrations](../../../docs/design.md#migrations).
- Every row written in this version uses timeline `main`. The column exists from the first migration.
- Licence is MIT OR Apache-2.0, as already recorded in the design.
- Postgres tests read `PALACE_TEST_POSTGRES_URL`. The repository ships a Compose file that starts Postgres. When the variable is unset, those tests fail the run. A green run of the project test command is a run in which SQLite and Postgres both passed.
- Version floors are proposed in Q5. This draft pins Rust 1.91, Postgres 16, Elixir 1.18, and OTP 27.
- An Elixir application that uses the Postgres store does not enlist Palace in an Ecto transaction. Palace opens its own connections. See [Packaging](../../../docs/design.md#packaging).

## Who it serves

These are the intended users named in the design. The interview on 2026-12-04 fixed test policy, the benchmark, the done line, and operation scope. No usage metrics or customer interviews beyond that session were supplied.

- **Game developers** need NPC knowledge at a game tick, inside the game process. Their job is to record what one entity currently holds about another and to read it back on a hot path.
- **Fiction and story-tool developers**, including tools such as Sagaly, need character knowledge at a story position. Their job is to correct an earlier chapter after a later one is written and still reproduce the answer the later chapter saw.
- **AI application developers** need an auditable record of what an agent knew at a position. Their job is to store facts the application already extracted and to show the same record later. Palace does not read the payload and does not extract memories from text.
- **Elixir application developers** need those same jobs from Elixir, including many BEAM processes calling one store. Their job is to pass JSON values and positions in, and to get JSON values and positions out, without blocking a normal BEAM scheduler on store I/O.

The smallest outcome worth delivering is the Rust core on SQLite: record a memory, read what is held at a position, and reproduce that read from a recorded sequence after later corrections (F1 through F4). The interview puts both stores, export and import, the Elixir binding, a recall benchmark, and continuous integration of the full suite into this same version, so F5 through F8 are part of v1.

## Outcomes

Outcomes are conditions of the finished version. Sub-features are the build slices that get there. None of these is a measured adoption target.

1. **Deterministic reads.** For one log, two `recall` calls with the same arguments and the same `as_of_seq` return equal memories in the same order. Source: design Goals and Testing.
2. **Reproducible past.** A recorded `as_of_seq`, passed back after later asserts, invalidates, and reverts, returns the same canonical bytes as the original read. Source: design Testing, and the interview's operation scope.
3. **The cache matches the log.** A property test's independent replay of the log equals the `facts` rows. Source: design "What the state is" and Testing.
4. **Corrections keep history.** After `invalidate` and `revert`, `history` still contains the original entries, and a keyed read can see earlier facts in that slot. Source: design Goals and Previous memories.
5. **Both stores pass one suite.** The same conformance cases pass on SQLite and on Postgres. With the Postgres feature enabled, an unset `PALACE_TEST_POSTGRES_URL` fails the process. Concurrent writers to one Postgres world get sequence order equal to commit order. Source: the interview's Postgres decision and the design's writes section.
6. **A world can move between stores.** Export from SQLite, import into Postgres, export again, and import into SQLite yields the same recall results and fact ids. Source: the interview's operation scope and the design's export and import operation.
7. **Done means source plus CI.** The crate and the Elixir binding build and pass tests from source in this repository. After F7, GitHub Actions runs, on every pull request, the Rust suite on SQLite and Postgres and then the Elixir tests. Publishing to crates.io or Hex, and precompiled NIF binaries, are not required. Source: the interview's done line.
8. **Current-state recall is measurable and unbounded by a latency gate.** A repeatable command times current-state `recall` on both backends, using the indexed facts lookup, and prints a duration. There is no pass/fail latency number. Source: the interview's performance decision and the design's current-state lookup.

External dependencies, with floors proposed in Q5: Rust 1.91, bundled SQLite, Postgres 16, Elixir 1.18, OTP 27, Docker (for the Compose file), and GitHub Actions. Sub-feature order and dependencies are in the table below.

## Sub-features

The backlog follows the brief's order. The SQLite work is split into F2, F3, and F4 so each branch adds cases to one conformance suite and leaves that suite passing on SQLite. F2 carries `assert` and current-state reads, including keyed replacement, because that replacement is the result of `assert` in the design and a later branch would otherwise change `assert`. F3 adds endings and the earlier-fact chain. F4 adds record correction, historical reads, the replay property, and the reproducibility test.

Export and import (F6) follow the Postgres backend (F5). The Elixir binding (F7) follows export, so one binding branch covers every in-scope operation. The recall benchmark (F8) is listed last and depends only on F5, so it can be built as soon as Postgres passes the suite. GitHub Actions is not a trailing sub-feature: F1 starts the workflow, F5 adds Postgres, and F7 adds Elixir. That placement is a choice of this draft; the reason is under Risks and open questions. Criteria that exist because of that choice are tagged `(CI placement, see Risks and open questions)`.

Issue stays empty until a feature issue exists.

| Id | Sub-feature | Epic | Serves | Depends on | Issue |
| --- | --- | --- | --- | --- | --- |
| F1 | Workspace and positions | Workspace | Host developers | — | |
| F2 | SQLite assert and current recall | SQLite memory | Host developers | F1 | |
| F3 | Invalidate and earlier memories | SQLite memory | Host developers | F2 | |
| F4 | Revert and reproducible reads | SQLite memory | Host developers | F3 | |
| F5 | Postgres backend | Postgres | Host developers | F4 | |
| F6 | Export and import | Portability | Host developers | F5 | |
| F7 | Elixir binding | Elixir | Elixir host developers | F6 | |
| F8 | Recall benchmark | Benchmark | Host developers | F5 | |

**Epic: Workspace**

### F1. Workspace and positions

As a host developer, I can depend on the Palace workspace and get the same order from a position value that the stores will get from its bytes, and every pull request runs the Rust tests that exist so far.

This sub-feature changes no user interface.

- Given the repository When `cargo test` runs on Rust 1.91 Then the workspace at `Cargo.toml` builds `crates/palace`, the crate's licence field is `MIT OR Apache-2.0`, both licence files remain, `rust-version` is `1.91`, the crate uses Rust edition 2024, and the tests pass without `PALACE_TEST_POSTGRES_URL`. (proposed, see Q5)
- Given the default features When the crate is built Then the `sqlite` feature is enabled and the `postgres` feature is available and disabled. (assumption: sqlite on by default)
- Given positions `[2, 5]`, `[2, 5, 3]`, `[2, 6]`, `[2, 4]`, and `[3]` When the library orders them Then the order is `[2, 4]`, `[2, 5]`, `[2, 5, 3]`, `[2, 6]`, `[3]`, and a shorter prefix sorts first, so `[2, 5]` sorts before both `[2, 5, -1]` and `[2, 5, 0]`.
- Given the positions `[]`, `[-1]`, `[0]`, and `[1]` When they are encoded to bytes and ordered by those bytes Then each integer uses 8 big-endian bytes with the sign bit flipped, `[0]` encodes as the eight bytes `80 00 00 00 00 00 00 00`, `[]` encodes as zero bytes and sorts first, and byte order matches position order.
- Given the encoding of `[-1, 2, 5]` When it is decoded Then the position is `[-1, 2, 5]`.
- Given a byte string whose length is not a multiple of 8 When it is decoded Then decoding returns an error.
- Given a pull request at the F1 workflow, before F5 extends it When GitHub Actions runs `.github/workflows/ci.yml` Then it runs `cargo test` on Rust 1.91 and the job passes. (CI placement, see Risks and open questions) (proposed, see Q5)

**Epic: SQLite memory**

### F2. SQLite assert and current recall

As a host developer, I can open a SQLite file, record what one entity knows about another, and read the facts that entity holds at a position now. Mechanism for the tables, the half-open validity range, and the indexed lookup stays in the design's Storage and Result shape sections.

Depends on F1. The conformance suite created here lives with the core crate and is what later store backends run. This sub-feature changes no user interface.

- Given an empty SQLite file When the library opens it Then it creates the `log`, `facts`, `worlds`, and `meta` tables from the design, sets `schema_version` to the library's current version, and a second open leaves that version and the rows unchanged.
- Given a store whose `schema_version` is greater than the library's version When open runs Then it returns `schema_too_new` and the existing rows are unchanged. (proposed, see Q3)
- Given a new world id and one `assert` of observer `rand`, subject `moiraine`, key `trust`, position `[1]`, and payload bytes `p` When the call returns Then it creates the world row, returns fact id `1` and seq `1`, those two numbers are equal, and a second assert in that world returns seq `2`. (proposed, see Q4)
- Given a world id that has no log entries When `recall`, `recall_all`, or `history` runs Then the result is empty, `as_of_seq` is `0`, and the `worlds` table has no row for that id. (proposed, see Q4)
- Given an assert whose world id, observer, or subject is empty, or whose key is present and empty When the call runs Then it returns `empty_argument` and the log head is unchanged. (assumption: empty identifiers are rejected) (proposed, see Q3)
- Given two unkeyed asserts for one pair with overlapping positions and payloads that include a non-UTF-8 byte When `recall` runs at a position both cover Then both memories are returned with those exact payload bytes, `key` null, `previous` null, `timeline` `main`, and no `recorded_at`, ordered by `valid_from` then `id`.
- Given a keyed fact held at `at` whose `valid_from` is earlier than `at`, and another fact in that slot whose `valid_from` is strictly after `at` When `assert` runs at `at` Then the held fact's `valid_to` becomes `at`, the new fact starts at `at` and ends at that later `valid_from`, the later fact is unchanged, and the two ranges do not overlap. See [Keys and replacement](../../../docs/design.md#keys-and-replacement).
- Given a keyed slot whose only fact starts at `[9]` When `assert` runs at `[5]` Then the new fact covers `[5]` inclusive until `[9]` exclusive, the fact at `[9]` is still held at `[9]`, and `recall` at `[5]` returns only the new fact.
- Given a keyed fact that already has `valid_from` equal to `at` When `assert` runs for that slot at `at` Then the call returns `duplicate_start` and the log head is unchanged. (proposed, see Q7) (proposed, see Q3)
- Given keyed and unkeyed facts for one pair When `recall` runs at `at` without `as_of_seq` Then the memories are those held at `at` (`valid_from <= at` and `valid_to` absent or `at < valid_to`), ordered by `valid_from` then `id`, `as_of_seq` equals the log head, each keyed memory's `previous` is the id of the nearest fact in that slot with an earlier `valid_from` or null, and a fact whose `valid_from` is after `at` is absent.
- Given 1,000 live facts for one pair When current-state `recall` runs and the test records the statement and the query plan Then the statement reads `facts`, does not read `log`, and the plan names the `facts_lookup` index from the design. On Postgres that inspection sets `enable_seqscan` off; on SQLite it reads `EXPLAIN QUERY PLAN`.
- Given asserts for two subjects When `recall_all` runs for that observer at `at` Then every held memory is returned with its `subject`, ordered by `subject`, then `valid_from`, then `id`. (assumption: recall_all shape)
- Given several asserts for one pair When `history` runs Then the entries are in `seq` order and include `seq`, `op`, `target_seq`, `timeline`, `observer`, `subject`, `key`, `at`, `payload`, and `recorded_at`. (assumption: history carries the log's wall-clock field)
- Given two connections to one SQLite file When they `assert` into the same world concurrently and both return Then every assert is stored, the sequence numbers are contiguous from 1, and fact ids equal the asserting sequence numbers.
- Given the F2 conformance cases When `cargo test` runs Then those cases pass.

### F3. Invalidate and earlier memories

As a host developer, I can end a memory at a position and read the earlier memories a keyed slot used to hold, including memories that ended before a gap. Depends on F2. This sub-feature changes no user interface.

- Given a fact with `valid_from` V and no `valid_to` When `invalidate` is called with `at` greater than V Then the fact is held only for positions `p` where `V <= p < at`, the assert remains in `history`, the invalidate entry is in `history` after it, and the call returns the seq of the new log entry. (assumption: invalidate returns its new seq)
- Given a fact already ended at T When `invalidate` is called with `at` such that `valid_from < at < T` Then `valid_to` becomes `at` and both invalidate entries remain in the log.
- Given `at` less than or equal to the fact's `valid_from`, or `at` greater than or equal to an existing `valid_to` When `invalidate` runs Then it returns `invalidate_out_of_range` and the log head is unchanged. (proposed, see Q1) (proposed, see Q3)
- Given a fact id that is not an assert in that world When `invalidate` runs Then it returns `fact_not_found` and the log head is unchanged. (proposed, see Q3)
- Given keyed facts produced by asserts at `[1]`, `[3]`, and `[5]` in one slot When `recall` at `[5]` runs with `with_previous` Then the held memory's `previous` is the id of the fact that starts at `[3]`, and `earlier` is that fact followed by the fact that starts at `[1]`, each with its payload and validity and without a nested `earlier` list. (proposed, see Q8)
- Given a keyed fact from `[1]` invalidated at `[3]` and a later keyed assert at `[5]` When `recall` at `[5]` runs with `with_previous` Then `previous` is the id of the fact that starts at `[1]` even though `[3, 5]` holds nothing.
- Given unkeyed facts When `recall` runs with `with_previous` Then each memory has `previous` null and `earlier` empty. (proposed, see Q8)
- Given a fact whose `valid_from` is after `at` When `recall` runs with `with_previous` Then that fact appears neither in `memories` nor in any `earlier` list. (proposed, see Q8)
- Given `recall` without `with_previous` When it returns Then keyed memories still include `previous` and omit `earlier`. (proposed, see Q8)
- Given the F2 and F3 conformance cases When `cargo test` runs Then those cases pass.

### F4. Revert and reproducible reads

As a host developer, I can undo one mistaken log entry and reproduce an earlier answer after later writes and reverts. The normative state is the design's replay rule: apply active log entries in `seq` order. Depends on F3. This sub-feature changes no user interface.

- Given an earlier assert seq in the same world When `revert` runs on it Then `recall` at the fact's position no longer returns that fact, `history` still contains the assert and the new revert entry, and the call returns the revert entry's seq. (assumption: revert returns its new seq)
- Given a revert entry that is still active When `revert` runs on that revert's seq Then the original assert is visible to `recall` again.
- Given a seq that has no entry in that world, including a seq that exists only in another world When `revert` runs Then it returns `revert_target_missing` and the log head is unchanged. (proposed, see Q2) (proposed, see Q3)
- Given an assert that already has an active revert When `revert` runs on that assert's seq again Then it returns `revert_target_inactive` and the log head is unchanged. (proposed, see Q2) (proposed, see Q3)
- Given a fact that has been reverted and not restored When `invalidate` runs for its fact id Then the call returns `fact_not_found` and the log head is unchanged. (proposed, see Q1)
- Given writes and a revert after sequence N When `recall` runs with `as_of_seq` N Then the read applies only entries up to N and only reverts recorded up to N, so a fact reverted after N is still visible, and `recall_all` with that same `as_of_seq` follows the same rule.
- Given `as_of_seq` `0` When `recall` runs Then the memories are empty, because a read as of N applies log entries up to N and sequences start at 1.
- Given `as_of_seq` greater than the log head When `recall` or `recall_all` runs Then the call returns `seq_out_of_range` and writes nothing. (proposed, see Q3)
- Given a recorded `as_of_seq` When further asserts, invalidates, and reverts are committed and `recall` is called with that `as_of_seq` Then the structured result equals the original and the suite's canonical encoding of the two results is byte-identical. The encoding uses fixed field order `world`, `observer`, `subject`, `timeline`, `at`, `as_of_seq`, `memories`, and for each memory `id`, `key`, `value` as length-prefixed raw bytes, `valid_from`, `valid_to`, `previous`, then `earlier` when present.
- Given a current-state `recall` When the test changes that memory's payload in `facts` only Then a current-state `recall` returns the changed payload and a `recall` with an older `as_of_seq` returns the payload from the log.
- Given a generated sequence of `assert`, `invalidate`, and `revert`, including calls Q1, Q2, and Q7 reject When the property test replays the log with a checker that is not the store's facts writer Then every `facts` row equals that replay, every replayed fact is present, and each rejected call left the log head unchanged. (proposed, see Q1) (proposed, see Q2) (proposed, see Q7)
- Given the F2, F3, and F4 conformance cases, including the property test and the reproducibility test When `cargo test` runs Then those cases pass.

**Epic: Postgres**

### F5. Postgres backend

As a host developer, I can run the same memory operations on Postgres, including several writers in one world, and I can run Palace's migrations from my own migration step. Lock and sequence mechanism stays in the design's Writes and ordering section. Depends on F4. This sub-feature changes no user interface.

- Given the conformance suite from F2, F3, and F4 When it runs against Postgres Then it executes those same cases, including the property test and the reproducibility test, and they pass.
- Given the `postgres` feature and no `PALACE_TEST_POSTGRES_URL` When the Rust test command runs Then the Postgres cases run, the process exits non-zero, and the output names `PALACE_TEST_POSTGRES_URL`. Marking those cases ignored does not meet this criterion.
- Given `PALACE_TEST_POSTGRES_URL` set to a closed port When open runs Then the call returns `store_unavailable`. (proposed, see Q3)
- Given the Compose file at `compose.yaml` When a developer starts it and sets `PALACE_TEST_POSTGRES_URL` to its database Then the image is Postgres 16 and the conformance suite passes on that database. (proposed, see Q5)
- Given several connections asserting into one world at the same time When a reader inspects committed rows during the run and after it Then every committed prefix `1..=max(seq)` has no gaps, the final sequences are contiguous, fact ids match asserting sequences, and `facts` equals a full replay.
- Given a raw session holding `SELECT ... FOR UPDATE` on world A's row in `worlds` When a Palace write to world A is in flight and a Palace write to world B starts Then the world B write completes while that lock is held, and the world A write completes only after the lock is released.
- Given the ordered migrations the Postgres backend exposes When a host applies those statements to an empty database and then the library opens it Then `schema_version` matches a database the library migrated itself, a further open runs no migration statements, and a database with a newer `schema_version` returns `schema_too_new` with its rows unchanged.
- Given a pull request after this sub-feature When GitHub Actions runs Then the workflow starts `compose.yaml`, sets `PALACE_TEST_POSTGRES_URL`, and runs `cargo test --features postgres`, which passes the SQLite and Postgres suites. (CI placement, see Risks and open questions)
- Given this sub-feature has landed and F7 has not yet changed the command When the Maestro test command in `.maestro/config.yml` runs Then that command is `cargo test --features postgres`.

**Epic: Portability**

### F6. Export and import

As a host developer, I can move one world's whole log from SQLite to Postgres and back, and `recall` still returns the same facts and fact ids. Depends on F5. This sub-feature changes no user interface.

- Given a world that contains asserts, an invalidate, and a revert When `export` runs Then the document is JSON version `1`, entries are in `seq` order, positions are integer lists, payloads are base64, `recorded_at` and `timeline` are present, and the document does not contain the `facts` table. (proposed, see Q6)
- Given that document When `import` runs into an empty world on the other backend Then fact ids, payloads, validity ranges, and `previous` links match the source for the same `recall` arguments and `as_of_seq`, and `history` matches on `seq`, `op`, `target_seq`, and `recorded_at`. (proposed, see Q6)
- Given a world exported from SQLite, imported into empty Postgres, exported from that Postgres world, and imported into empty SQLite When `recall` runs for the same positions and `as_of_seq` values Then the canonical recall bytes match the original SQLite world and the fact ids match. (proposed, see Q6)
- Given a document with a timeline other than `main`, a gap or duplicate in `seq`, a version greater than `1`, or malformed JSON When `import` runs Then it returns `import_invalid` and the destination log head is unchanged. (proposed, see Q6) (proposed, see Q3)
- Given a destination world that already has a log entry When `import` runs Then it returns `import_not_empty` and the existing entries are unchanged. (proposed, see Q6) (proposed, see Q3)
- Given a successful import whose highest seq is N When `assert` runs in that world Then the new seq is `N+1`.
- Given `export` of a world with no log entries When it returns Then the document is a valid empty version `1` log and the `worlds` table has no new row. (proposed, see Q4) (proposed, see Q6)
- Given the conformance suite including these export and import cases When it runs on SQLite and on Postgres Then both runs pass. The cross-backend round trip runs in a test that opens both stores.

**Epic: Elixir**

### F7. Elixir binding

As an Elixir developer, I can call every in-scope Palace operation from Elixir, pass JSON in, and get JSON out, from many BEAM processes. Depends on F6, so the binding covers the Rust API that F6 completes. This sub-feature changes no user interface.

- Given the workspace When the binding is built Then `bindings/elixir` is a Mix project, `bindings/elixir/native/palace_nif` is a Rustler crate and a workspace member, the NIF compiles from that source, and the Mix project declares no precompiled NIF binary.
- Given `mix.exs` and CI When the binding's tests run Then they claim Elixir 1.18 and OTP 27, and CI uses that pair. (proposed, see Q5)
- Given an Elixir map, list, string, boolean, nil, and an integer and float the JSON encoder accepts When `assert` stores them and `recall` reads them back on SQLite Then the terms match and the bytes stored in the core are JSON.
- Given an atom other than `true`, `false`, or `nil` as a payload When `assert` runs Then the binding returns `{:error, %{code: :json_unsupported}}` and the log head is unchanged. (assumption: non-JSON terms are rejected)
- Given the UTC instant `2023-06-09T17:45:00Z` When the binding's DateTime helper converts it Then the position is `[1686332700000000]`.
- Given the list `[2, 5]` When it is passed as a position to `assert` and `recall` Then `recall` returns that same list.
- Given a `duplicate_start`, an `invalidate_out_of_range`, and a `revert_target_missing` condition When each is called from Elixir Then the result is `{:error, %{code: code, message: message}}` and `code` is the Rust variant name as an atom. Domain errors do not raise. (proposed, see Q3)
- Given one SQLite world When an Elixir test calls open, `assert`, `invalidate`, `revert`, `recall` with `as_of_seq` and `with_previous`, `recall_all`, `history`, `export`, and `import` with valid arguments Then each returns `{:ok, _}` and `recall` after import matches `recall` from before export.
- Given at least 50 Elixir processes asserting distinct facts into one world When they finish Then `history` contains every fact, the sequence numbers are contiguous from 1, and fact ids match those sequences.
- Given the NIF functions that open the store or call `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `export`, or `import` When the binding tests read their registration flags Then each function is registered on a dirty I/O scheduler. (assumption: dirty I/O)
- Given `PALACE_TEST_POSTGRES_URL` is unset When `mix test` runs Then the Elixir Postgres cases fail the process and name that variable.
- Given `PALACE_TEST_POSTGRES_URL` is set to the Compose database When `mix test` runs Then an Elixir `recall` against Postgres passes.
- Given the binding has landed When the Maestro test command in `.maestro/config.yml` runs Then it runs `cargo test --features postgres` and then `mix test` in `bindings/elixir`, and a failing Elixir test fails that command.
- Given a pull request after this sub-feature When GitHub Actions runs Then the job runs the Rust suite on SQLite and Postgres and then the Elixir tests, in that order, from source. (CI placement, see Risks and open questions)

**Epic: Benchmark**

### F8. Recall benchmark

As a host developer, I can time current-state `recall` on SQLite and Postgres with a fixed dataset and compare two runs on the same machine. There is no latency budget. Depends on F5. This sub-feature changes no user interface.

- Given a fixed dataset of one world, one observer, one subject, and 10,000 keyed facts with keys `k0` through `k9999`, `valid_from` `[0]`, and an 8-byte payload When the benchmark command runs current-state `recall` at `[0]` on SQLite and on Postgres Then each call omits `as_of_seq`, uses the indexed `facts` lookup from F2, returns 10,000 memories, and the command prints the fact count and the elapsed time for each backend and exits 0.
- Given `PALACE_TEST_POSTGRES_URL` is unset When the benchmark command runs Then the process exits non-zero and names that variable.
- Given the pull-request workflow When a pull request runs Then no required job fails because of a recall duration. The benchmark is a developer command, not a required check.

## Out of scope

Deferred, with the reason:

- **Wire service and hosted offering.** The design defers both. They would wrap this library later. v1 is the embeddable library.
- **Tenants, accounts, and access control.** Worlds are separate logs in one store and are in scope. Isolation between customers is a later product.
- **Branching timelines.** The `timeline` column is created and every write uses `main`. Named branches and queries against them wait.
- **Replication and failover.** A store has one writer-library relationship in v1. Copying a world is `export` and `import`, which is in scope. Continuous replication is not.
- **NATS JetStream as a store.** SQLite and Postgres are the stores.
- **LLM extraction.** Callers pass payloads in. Palace does not read them.
- **Permanent deletion and `purge`.** Invalidate and revert keep the log. Erasing a memory for good is known future work.
- **A C interface.** Rust and Elixir are the interfaces. A C-compatible wrapper waits until a host that cannot call Rust needs it.
- **Publishing to crates.io and Hex, and precompiled NIF binaries.** The interview places them in a later PRD. The design's packaging section describes that later release step. This version is done when source builds and CI passes.
- **Enlisting a Palace Postgres connection in an Ecto transaction.** The design records this as a cost of the binding. v1 does not add a shared transaction.

Ruled out, not deferred: a Postgres extension, a custom storage engine, and adopting XTDB.

## Risks and open questions

**Evidence.** The problem and the four audiences come from the design. The interview fixed scope and done-ness. There is no measured demand, so this PRD does not set an adoption or latency target.

**CI placement.** This draft starts `.github/workflows/ci.yml` in F1, adds Postgres in F5, and adds the Elixir tests in F7. The discovery notes put a single CI sub-feature last, and they mark that placement as an inference from the done line, not as an interview sequence. The brief asks this draft to choose. The workflow starts with the scaffold so every pull request is checked as soon as the crate builds, and each later branch adds the command it introduces. The done line, Rust on both stores and then Elixir on every pull request, becomes true when F7 merges. F8 stays off the required check because v1 has no latency threshold. Approval can collect CI into one final sub-feature; the criteria tagged `(CI placement, see Risks and open questions)` are the ones that move.

**Other draft choices.** F7 depends on F6 so the binding is one branch over a finished Rust API. The brief's order is the same. F8 depends on F5 only. F2 includes keyed replacement so that `assert`'s observable result is complete in the branch that introduces `assert`. If that branch is still too large at slicing review, the seam is: unkeyed assert and current-state recall first, keyed replacement second. F2 should not ship a temporary error for occupied slots.

**Assumptions, not among the eight questions.** The `sqlite` feature is on by default and `postgres` is off by default. `recall_all` returns one memory list, each memory carrying `subject`, ordered by `subject`, then `valid_from`, then `id`. `history` and export include `recorded_at`; `recall` omits it. Empty world ids, observers, subjects, and empty keys are rejected. `invalidate` and `revert` return the seq of the entry they append. The binding rejects terms that are not JSON values. Store-touching NIFs use the dirty I/O scheduler. This draft sets no maximum position length and no SQL statement timeout. The environment variable name is fixed here as `PALACE_TEST_POSTGRES_URL`.

**Operational risks.** Contributors and CI need the Compose database for a green Postgres run. That failure is intentional: a green project run means both backends passed. Benchmark numbers vary by machine; the command is for comparison on one machine. Query planners can ignore an index on a tiny table, so the index assertion uses 1,000 rows and disables sequential scans for that inspection only. Elixir 1.18 on OTP 27 must still match the Rustler version the binding pins; if it does not, Q5's floor moves up and the tagged criteria change with it.

**Design and interview.** The design's packaging table says the Elixir package is published to Hex and that precompiled NIFs are a step before the first release. The interview moves both into a later PRD. This document follows the interview and keeps the in-repo source build. Nothing else in the design's Decisions section is reopened here.

### Proposed answers for approval

### Q1. What should `invalidate` do if `at` precedes `valid_from`, or if the fact has already ended?

**Proposed answer:** `invalidate` appends a log entry and sets `valid_to` to `at` only when `valid_from < at` and the fact is still held at `at`; any other `at` returns `invalidate_out_of_range`, a currently reverted assert returns `fact_not_found`, and neither error appends a log entry. **Reason:** Invalidate says the observer stopped holding the fact. An `at` outside the held range would erase the fact or reopen it, which is `revert` or a new `assert`. A rejected call writes nothing, so replay sees only entries that changed state, and the earlier log stays in place.

### Q2. Can `revert` target only an earlier entry in the same world, and what happens for a missing or already reverted seq?

**Proposed answer:** `revert` accepts only an existing earlier seq in the same world whose entry is still active. A missing seq, another world's seq, or a seq that already has an active revert returns an error and appends nothing. Reverting an active revert entry is allowed and restores its target. **Reason:** The design already says that reverting a revert restores the entry. A second revert of the inactive entry would be a different undo. Replay then stays "skip entries with an active revert," and a rejected call does not add a log row.

### Q3. What errors exist, and how are they represented in Rust and Elixir?

**Proposed answer:** Rust operations return `Result<T, PalaceError>` with one variant per rejected case named in this PRD (`schema_too_new`, `empty_argument`, `duplicate_start`, `fact_not_found`, `invalidate_out_of_range`, `revert_target_missing`, `revert_target_inactive`, `seq_out_of_range`, `import_invalid`, `import_not_empty`, `store_unavailable`). Elixir returns `{:ok, value}` or `{:error, %{code: atom, message: binary}}` with those names, plus `json_unsupported` when a term cannot be encoded as JSON, and does not raise for those cases. **Reason:** Data in, data out: callers match a code, including across the NIF, and a rejected call appends nothing so the log remains a replayable record of successful operations.

### Q4. Are worlds created implicitly or explicitly?

**Proposed answer:** The first successful write in a world creates its `worlds` row in that same transaction, and sequences start at 1. `recall`, `recall_all`, `history`, and `export` of a world with no log entries return an empty replay with `as_of_seq` 0 and do not create a row. **Reason:** The operation table has no create call, and the state of a world is the replay of its log. An empty log is an empty state. Creating a row on read would persist a world the caller did not write.

### Q5. What minimum Rust, Postgres, Elixir, and OTP versions are supported?

**Proposed answer:** Rust 1.91 (edition 2024), Postgres 16, Elixir 1.18, and OTP 27. CI and `compose.yaml` pin those floors; newer patch releases of the same majors are accepted. **Reason:** The design needs no newer language feature. Pinning the floors in CI makes the claim fail a test when the build stops supporting them. Postgres 16 is the oldest major still supported through November 2028, and the design's SQL runs there.

### Q6. What is the canonical export, and what does `import` reject?

**Proposed answer:** Export is a version `1` JSON document of one world's log in `seq` order, with positions as integer lists and payloads as base64; `facts` are omitted and rebuilt by replay, and original sequence numbers are kept. Import into a world that already has entries, a version above `1`, a timeline other than `main`, a seq gap or duplicate, or malformed JSON returns an error and leaves the destination unchanged. **Reason:** The log is the source of truth, so the portable form is the log, and stable seq values keep fact ids stable. Refusing a non-empty destination and writing nothing on a bad document keeps replay deterministic and destroys nothing.

### Q7. How does keyed `assert` behave when a future fact starts at or after `at`, including two facts at the same position?

**Proposed answer:** A keyed assert stores a fact that ends where the next strictly later fact in the slot begins, and that abutment is success. A keyed assert whose `at` equals an existing `valid_from` in that slot returns `duplicate_start` and writes nothing. Unkeyed asserts may share a position and are ordered by `valid_from` then fact id. **Reason:** Half-open ranges already make abutment non-overlapping, which is the design's "insert in an earlier chapter" case. Two keyed starts at the same position would both contain `at`, and `previous` is defined only for an earlier `valid_from`, so the tie has no order in the design. The host can add a finer position component or revert the earlier entry.

### Q8. What order does `with_previous` use for the chain?

**Proposed answer:** `previous` remains the id of the nearest earlier fact in the slot. With `with_previous`, each keyed memory also includes `earlier`: every fact in that slot with a strictly earlier `valid_from`, nearest first and oldest last, as fact values without a nested chain. Unkeyed memories have `previous` null and `earlier` empty. Facts that begin after `at` are absent. **Reason:** "Oldest last" is the `previous` links walked backward, which lets the host read the chain in one result. The links are still computed at read time, and a fact that starts after `at` stays hidden, as the design requires.
