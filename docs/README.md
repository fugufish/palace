# Palace

Palace is a temporal memory graph: it stores what one entity knows about another and answers what that entity knows at a given position. See the [design](design.md) for the intended behavior and terminology.

## Current status

The project is at an early stage. F1 provides the Rust workspace and the `Position` and error types.

F2 provides a SQLite store. `Palace::open_sqlite` creates the design's `log`, `facts`, `worlds`, and `meta` tables and applies forward-only schema migrations. The store implements `assert` for unkeyed memories, `recall`, `recall_all`, and `history`; a conformance suite under `crates/palace/tests/conformance` defines the behaviour later backends will share. The root [README](../README.md) has a runnable example.

Still planned: keyed replacement and `previous` (F3), `invalidate` and earlier memories (F4), `revert`, `as_of_seq` replay and the replay and reproducibility tests (F5), and the Postgres backend (F6). The `sqlite` crate feature is enabled by default and bundles SQLite; the `postgres` feature is still empty.

## Build and test

Install Rust 1.91 or newer, then run from the repository root:

```sh
cargo test
```

The command builds and tests the Rust workspace, including the SQLite conformance suite and the root README example as a doctest. CI currently runs it with Rust 1.91.

## License

Licensed under either [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE), at your option.
