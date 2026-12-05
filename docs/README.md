# Palace

Palace is a temporal memory graph: it stores what one entity knows about another and answers what that entity knows at a given position. See the [design](design.md) for the intended behavior and terminology.

## Current status

The project is at an early stage. F1 provides a Rust workspace and core types for ordered positions and stable error codes. Memory operations and SQLite/Postgres storage are planned; the `sqlite` and `postgres` crate features are currently empty.

## Build and test

Install Rust 1.91 or newer, then run from the repository root:

```sh
cargo test
```

The command builds and tests the Rust workspace. CI currently runs it with Rust 1.91.

## License

Licensed under either [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE), at your option.
