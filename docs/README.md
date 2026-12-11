# Palace

Palace is a temporal memory graph: it stores what one entity knows about another and answers what that entity knows at a given position. See the [design](design.md) for the intended behavior and terminology.

## Current status

The project is at an early stage. F1 provides the Rust workspace and the `Position` and error types.

F2 provides a SQLite store. `Palace::open_sqlite` creates the design's `log`, `facts`, `worlds`, and `meta` tables and applies forward-only schema migrations. The store implements `assert` for unkeyed memories, `recall`, `recall_all`, and `history`; a conformance suite under `crates/palace/tests/conformance` defines the behaviour later backends will share. The root [README](../README.md) has a runnable example.

F3 adds keyed replacement. A keyed `assert` closes the range held at its start and ends the new range at the next later start, including when inserting before an existing fact. An equal keyed start returns `duplicate_start` without advancing the log. Current-state `recall` and `recall_all` set `previous` to the nearest earlier start in the same slot. Two handles can write to one world concurrently; successful asserts receive contiguous sequence numbers and fact ids matching those sequences. SQLite schema version 2 adds a partial unique index for keyed slot starts.

F4 adds `Palace::invalidate`, which ends a fact's held range at a position and appends an invalidate entry to history. The position must be strictly inside the fact's held range; a missing fact returns `fact_not_found`, and a position outside the range returns `invalidate_out_of_range`. Set `RecallRequest.with_previous` to `true` to populate each recalled memory's `earlier` list with earlier facts in that keyed slot, nearest first; without it, `earlier` is `None`. `Fact` values in the list have no nested chain. `recall_all` has no `with_previous` flag. See the API types in [`model.rs`](../crates/palace/src/model.rs), the operation in [`palace.rs`](../crates/palace/src/palace.rs), and the SQLite implementation in [`sqlite/mod.rs`](../crates/palace/src/sqlite/mod.rs).

F5 adds `Palace::revert`, which appends a revert entry and rebuilds the affected observer-subject pair from its log. It can undo an assert, invalidate, or revert; a target that is missing or already reverted returns `revert_target_missing` or `revert_target_inactive`. If replaying the new revert would conflict with later entries, it returns `revert_conflict` and appends nothing. `RecallRequest.as_of_seq` and `RecallAllRequest.as_of_seq` select a log prefix; `None` reads the current head, while a sequence beyond the head returns `seq_out_of_range`. Results report the sequence used, so callers can repeat a read against the same prefix. See [`model.rs`](../crates/palace/src/model.rs), [`palace.rs`](../crates/palace/src/palace.rs), the [SQLite backend](../crates/palace/src/sqlite/mod.rs), and the [replay module](../crates/palace/src/replay.rs).

F6 adds `Palace::open_postgres`, a Postgres store behind the `postgres` crate feature, which stays off by default; `default` remains `["sqlite"]`. `Palace::postgres_migrations()` exposes ordered migration batches for host-run migrations. Apply them in version order in a transaction while holding advisory lock `8097872770524053505`, the lock `open_postgres` takes. `cargo test` runs the Postgres suite too, against the database `compose.yaml` starts (see [`CONTRIBUTING.md`](../CONTRIBUTING.md)).

F7 adds [`Palace::export`](../crates/palace/src/palace.rs) and [`Palace::import`](../crates/palace/src/palace.rs), with [`ImportResult`](../crates/palace/src/model.rs) reporting the imported log head. Export returns a version-1 JSON document containing the world's complete log; exporting an empty world returns a valid empty document without creating a world. Import accepts a document only for an empty destination: a non-empty destination returns `import_not_empty`, while an invalid document returns `import_invalid` and leaves the destination unchanged. Import preserves the entries' original sequence numbers and `recorded_at` values; after importing entries through sequence N, the next write receives sequence N+1. The format supports moving a world between SQLite and Postgres. Postgres tests use the existing Compose setup described in [`CONTRIBUTING.md`](../CONTRIBUTING.md).

F8 adds an Elixir binding in `bindings/elixir`, a Rustler NIF built from source against this workspace. The root [README](../README.md) has a runnable Elixir example; see [`CONTRIBUTING.md`](../CONTRIBUTING.md) for the Elixir test suite and its Postgres setup.

F10 adds a local recall benchmark example at [`recall_bench.rs`](../crates/palace/examples/recall_bench.rs), gated on the `postgres` feature. With `PALACE_TEST_POSTGRES_URL` set to a Postgres database where the user can create and drop schemas, run `cargo run --release --example recall_bench --features postgres` from the repository root. It seeds 10,000 keyed facts in temporary SQLite and isolated Postgres stores, warms each store, then reports one current-state recall duration per backend. The duration is descriptive; the benchmark has no threshold and is not run in CI. See the root [README benchmark instructions](../README.md#benchmark).

## Build and test

Install Rust 1.91 or newer, then run from the repository root:

```sh
cargo test
```

The command builds and tests the Rust workspace, including the SQLite conformance suite and the root README example as a doctest. CI currently runs it with Rust 1.91.

## License

Licensed under either [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE), at your option.
