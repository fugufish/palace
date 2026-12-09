# Palace

Palace is a temporal memory. It stores what an observer knows about a subject at a position, and records every change in an append-only log. The store is SQLite now; Postgres is planned.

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

## Licence

MIT OR Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
