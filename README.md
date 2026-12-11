# Palace

Palace is a temporal memory. It stores what an observer knows about a subject at a position, and records every change in an append-only log. SQLite (the default) and Postgres (behind the off-by-default `postgres` Cargo feature) are supported.

## Example

Open a SQLite store at a temporary path, record one unkeyed memory with `assert`, and check that `recall` returns that payload. This example runs as a doctest under `cargo test`.

```rust
use palace::{AssertRequest, Palace, Position, RecallRequest};

let path = std::env::temp_dir().join(format!(
    "palace-readme-{}-{}.sqlite3",
    std::process::id(),
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos()
));
let _ = std::fs::remove_file(&path);
let store = Palace::open_sqlite(&path).expect("open sqlite store");
let at = Position::from_slice(&[1]);
let payload = b"p".to_vec();
store
    .assert(AssertRequest {
        world: "wheel-of-time".to_string(),
        observer: "rand".to_string(),
        subject: "moiraine".to_string(),
        key: None,
        at: at.clone(),
        payload: payload.clone(),
    })
    .expect("assert");
let recalled = store
    .recall(RecallRequest {
        world: "wheel-of-time".to_string(),
        observer: "rand".to_string(),
        subject: "moiraine".to_string(),
        at,
        with_previous: false,
        as_of_seq: None,
    })
    .expect("recall");
assert_eq!(recalled.memories[0].payload, payload);
drop(store);
let _ = std::fs::remove_file(&path);
```

Record one unkeyed memory, keep the sequence `recall` reports, and undo that assert with `revert`. A later `recall` at the recorded sequence still returns the reverted payload. A recall that omits the sequence sees that the memory is gone.

```rust
use palace::{AssertRequest, Palace, Position, RecallRequest, RevertRequest};

let path = std::env::temp_dir().join(format!(
    "palace-readme-revert-{}-{}.sqlite3",
    std::process::id(),
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos()
));
let _ = std::fs::remove_file(&path);
let store = Palace::open_sqlite(&path).expect("open sqlite store");
let at = Position::from_slice(&[1]);
let payload = b"p".to_vec();
let asserted = store
    .assert(AssertRequest {
        world: "wheel-of-time".to_string(),
        observer: "rand".to_string(),
        subject: "moiraine".to_string(),
        key: None,
        at: at.clone(),
        payload: payload.clone(),
    })
    .expect("assert");
let recorded = store
    .recall(RecallRequest {
        world: "wheel-of-time".to_string(),
        observer: "rand".to_string(),
        subject: "moiraine".to_string(),
        at: at.clone(),
        with_previous: false,
        as_of_seq: None,
    })
    .expect("recall");
let as_of = recorded.as_of_seq;
store
    .revert(RevertRequest {
        world: "wheel-of-time".to_string(),
        seq: asserted.seq,
    })
    .expect("revert");
let again = store
    .recall(RecallRequest {
        world: "wheel-of-time".to_string(),
        observer: "rand".to_string(),
        subject: "moiraine".to_string(),
        at: at.clone(),
        with_previous: false,
        as_of_seq: Some(as_of),
    })
    .expect("recall at recorded sequence");
assert_eq!(again.as_of_seq, as_of);
assert_eq!(again.memories[0].payload, payload);
let current = store
    .recall(RecallRequest {
        world: "wheel-of-time".to_string(),
        observer: "rand".to_string(),
        subject: "moiraine".to_string(),
        at,
        with_previous: false,
        as_of_seq: None,
    })
    .expect("current recall");
assert!(current.memories.is_empty());
drop(store);
let _ = std::fs::remove_file(&path);
```

## Postgres

Enable the `postgres` feature in your `Cargo.toml`:

```toml
palace = { path = "crates/palace", features = ["postgres"] }
```

Open a store with the blocking, pooled API. Opening runs Palace's Postgres migrations; a closed or unreachable server returns `store_unavailable`.

```rust,ignore
use palace::Palace;

let store = Palace::open_postgres("postgres://...").expect("open postgres store");
```

Hosts that run migrations themselves can apply the batches from `Palace::postgres_migrations()` in version order, ideally in a transaction under advisory lock `8097872770524053505`. See [docs/README.md](docs/README.md) for details.

## Benchmark

Start the local Postgres service and run the release example from the repository root:

```sh
docker compose up -d --wait
export PALACE_TEST_POSTGRES_URL="postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace"
cargo run --release --example recall_bench --features postgres
```

If port 5432 is occupied, set `PALACE_PG_PORT` to a free port before starting Compose and use that port in `PALACE_TEST_POSTGRES_URL`. The URL is required; an unset or empty value exits non-zero and names `PALACE_TEST_POSTGRES_URL`.

The example seeds 10,000 keyed facts in each store, then reports one warmed current-state recall for SQLite followed by Postgres. Each line has the format `<backend> facts=10000 elapsed=<duration>`. Durations have no pass/fail target, and the benchmark is not a CI check.

Contributors can find test suite instructions in [CONTRIBUTING.md](CONTRIBUTING.md).

## Elixir binding

`bindings/elixir` wraps Palace in an Elixir module backed by a Rustler NIF that builds from source against this workspace; there is no Hex package or precompiled NIF yet.

Open a SQLite store, `assert` a payload, and `recall` it back:

```elixir
{:ok, handle} = Palace.open_sqlite("palace.sqlite3")

{:ok, %{fact_id: fact_id}} =
  Palace.assert(handle, %{
    world: "wheel-of-time",
    observer: "rand",
    subject: "moiraine",
    at: [1],
    payload: %{"alive" => true}
  })

{:ok, %{memories: [%{payload: payload}]}} =
  Palace.recall(handle, %{world: "wheel-of-time", observer: "rand", subject: "moiraine", at: [1]})
```

Export that world from SQLite and import it into Postgres. The destination world must be empty.

```elixir
world = "wheel-of-time"
{:ok, document} = Palace.export(handle, world)
{:ok, dest_handle} = Palace.open_postgres(System.fetch_env!("PALACE_TEST_POSTGRES_URL"))
{:ok, %{head_seq: _}} = Palace.import(dest_handle, world, document)
```

`export/2` returns `{:ok, document}`, where `document` is an opaque binary. `import/3` returns `{:ok, %{head_seq: n}}`, where `n` is the imported log head (zero for an empty document). The destination world must have no log entries; otherwise import returns `{:error, %{code: :import_not_empty, message: message}}`. An invalid document, or a non-binary document argument, returns `{:error, %{code: :import_invalid, message: message}}`.

To build and test the binding locally, install Elixir 1.18+/OTP 27+ and Rust 1.91, then run:

```sh
cd bindings/elixir
mix deps.get
mix test
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the Postgres setup the Elixir Postgres test needs.

## Licence

MIT OR Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
