# Palace core PRD discovery notes

Source design: [`docs/design.md`](../../../docs/design.md), read at commit `5ec0827b1b527a13fa213bb125cc80a81a5453ec`. This is a decision input for the PRD; the design is settled where its Decisions section says so. No interview evidence beyond the answers recorded below was supplied.

## Problem

Host applications need to ask what an entity knew about another entity at a host-defined position, while keeping past answers reproducible after later changes. Palace's design frames this as deterministic temporal memory over an append-only source log, with a derived current facts state. This is the product problem as stated in the design, not evidence of measured user demand. ([What Palace is](../../../docs/design.md#what-palace-is); [Goals](../../../docs/design.md#goals); [What the state is](../../../docs/design.md#what-the-state-is))

## Users

- **Game developers**, including games with NPC knowledge, need positions that can represent game ticks and an embeddable library. These are intended users and needs stated by the design; no game developer interviews or usage data were supplied. ([What Palace is](../../../docs/design.md#what-palace-is); [Positions](../../../docs/design.md#positions); [Goals](../../../docs/design.md#goals))
- **Fiction and story-tool developers**, including Sagaly, need story positions and memories that can be corrected while preserving prior answers. ([What Palace is](../../../docs/design.md#what-palace-is); [Positions](../../../docs/design.md#positions); [Goals](../../../docs/design.md#goals))
- **AI application developers** need an auditable record of what an agent knew and when. This audience and need are asserted in the design; their requirements have not been independently validated. ([What Palace is](../../../docs/design.md#what-palace-is))
- **Elixir application developers** need access through the Elixir binding; the design also notes that Palace connections do not share transactions with Ecto. The compatibility cost is design-stated, not evidence of an objection from interviewed users. ([Packaging](../../../docs/design.md#packaging))

## Outcomes

- Given the same log and query position, reads return the same result and order; a recorded `as_of_seq` makes an answer reproducible after subsequent writes and reverts. ([Goals](../../../docs/design.md#goals); [Result shape](../../../docs/design.md#result-shape); [Testing](../../../docs/design.md#testing))
- Hosts supply positions as lists of signed 64-bit integers; Palace does not interpret them as clocks. ([Positions](../../../docs/design.md#positions))
- Corrections, endings and reverts preserve the source history. Keyed facts expose a `previous` link; unkeyed facts accumulate. ([Goals](../../../docs/design.md#goals); [Keys and replacement](../../../docs/design.md#keys-and-replacement); [Previous memories](../../../docs/design.md#previous-memories))
- Hosts can use SQLite or Postgres through one storage interface, with a Rust API and Elixir binding. ([Goals](../../../docs/design.md#goals); [Packaging](../../../docs/design.md#packaging); [Decisions](../../../docs/design.md#decisions))

## Constraints

- The first version is a Rust core library with blocking API, SQLite and Postgres stores behind one interface, and an Elixir binding in the same repository. ([Goals](../../../docs/design.md#goals); [Packaging](../../../docs/design.md#packaging); [Decisions](../../../docs/design.md#decisions))
- Positions are ordered integer lists, encoded as bytes for indexed comparisons; Palace assigns no clock meaning. ([Positions](../../../docs/design.md#positions))
- The append-only per-world log is authoritative; facts are derived and replayable. Sequences are per world and writes serialize within a world. ([What the state is](../../../docs/design.md#what-the-state-is); [Storage](../../../docs/design.md#storage); [Writes and ordering](../../../docs/design.md#writes-and-ordering))
- Keyed facts in a slot do not overlap; reads can return earlier facts through `previous`. ([Keys and replacement](../../../docs/design.md#keys-and-replacement); [Previous memories](../../../docs/design.md#previous-memories))
- The conformance suite runs against both stores; the design also calls for a property test of replay equivalence and an `as_of_seq` reproducibility test. ([Testing](../../../docs/design.md#testing))

## Non-goals

- No wire service or hosted offering; no tenants or multi-tenancy.
- No branching timelines in the first version; `timeline` exists but only `main` is used.
- No replication or failover; no NATS JetStream store.
- No LLM extraction; Palace stores what it is given.
- No permanent deletion or `purge` operation.
- No C interface in the first version.
- Ruled out entirely: a Postgres extension, a custom storage engine, and adopting XTDB.

These are recorded in the design's [Not in the first version](../../../docs/design.md#not-in-the-first-version) section, except the C interface, which is described under [Packaging](../../../docs/design.md#packaging).

## Decisions from the interview

1. **Postgres test setup.** Question: How should Postgres tests obtain and start a database, and what happens when it is unavailable? Decision: tests read a connection URL from an environment variable (name to be fixed in the PRD, e.g. `PALACE_TEST_POSTGRES_URL`); the repository ships a Docker Compose file to start Postgres. If the variable is unset, Postgres tests fail rather than skip, so a green run means both backends passed.
2. **Performance evidence.** Question: What performance requirement belongs in v1? Decision: the PRD requires a repeatable benchmark for current-state `recall` on both backends, and current-state recall must use the indexed facts lookup. There is no pass/fail latency threshold in v1.
3. **Definition of done.** Question: What must be true for v1 to be done? Decision: the crate and Elixir binding build and pass tests from source in this repository; GitHub Actions runs the full suite on every PR: Rust on SQLite and Postgres, then Elixir. Publishing to crates.io and Hex, and precompiled NIF binaries, belong to a later PRD.
4. **Operation scope.** Question: Which operations are in v1? Decision: all operations in the design's operation table: `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `export` and `import`. Export/import requires a cross-backend round-trip test and comes after the Postgres backend in the backlog.

## Expected backlog order

1. Rust workspace scaffold and position type, including byte encoding and ordering tests.
2. Core operations and replay rules on SQLite, with the conformance suite.
3. Postgres backend passing the same suite.
4. Elixir binding.
5. GitHub Actions CI running the full suite on every PR, including Rust on both stores followed by Elixir. This placement after the binding is an inference from the done line, not an independently stated interview sequence.

Items 1–4 follow the stated order. Export/import is an additional work item after (3), as explicitly decided in the interview; its placement relative to item (4) was not specified. Item 5 and its placement are this notes author's reading of the done line. CI has no stated position in the backlog.

The current Maestro test command is `cargo test`; it must also run the Elixir tests once the binding exists.

## Resolved questions

All eight were decided by the user on 2026-12-04; see 'Decided answers' in the PRD.

- What should `invalidate` do if `at` precedes the fact's `valid_from`, or if the fact has already ended? ([Operations](../../../docs/design.md#operations); [Keys and replacement](../../../docs/design.md#keys-and-replacement))
- Can `revert(seq)` target only an earlier entry in the same world, and what should happen for a nonexistent sequence or an entry that has already been reverted? ([Operations](../../../docs/design.md#operations); [What the state is](../../../docs/design.md#what-the-state-is))
- What error cases are part of the Rust and Elixir APIs, and how are errors represented? The design mentions Elixir error tests but does not define an error contract. ([Operations](../../../docs/design.md#operations); [Packaging](../../../docs/design.md#packaging))
- Are worlds created implicitly on first write, or must callers create them explicitly? The schema has a `worlds` table, but the operation list does not specify world lifecycle. ([Concepts](../../../docs/design.md#concepts); [Storage](../../../docs/design.md#storage); [Operations](../../../docs/design.md#operations))
- What minimum Rust, Postgres, Elixir and OTP versions are supported? ([Packaging](../../../docs/design.md#packaging))
- What is the canonical export representation, and what validation or failure behavior does `import` have? ([Operations](../../../docs/design.md#operations); [Migrations](../../../docs/design.md#migrations))
- How should `assert` behave when a keyed slot has a future fact after `at`, particularly when the new interval would meet that fact's start? The design gives the replacement outcome but does not fully specify boundary/tie behavior for multiple entries at the same position. ([Keys and replacement](../../../docs/design.md#keys-and-replacement); [Result shape](../../../docs/design.md#result-shape))
- What ordering should a returned `with_previous` chain use? “Oldest last” is stated, but the direction/order of the full chain is not otherwise defined. ([Previous memories](../../../docs/design.md#previous-memories))

