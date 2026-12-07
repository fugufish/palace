# Palace

Palace is a temporal memory graph: it stores what one observer knows about a subject and recalls what is held at a position.

## Open, assert, and recall

The example opens a SQLite file, records one unkeyed memory, and reads that payload back.

```rust
use palace::{AssertRequest, Palace, Position, RecallRequest};

let path = std::env::temp_dir().join(format!(
    "palace-readme-{}.sqlite3",
    std::process::id()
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
    })
    .expect("recall");
assert_eq!(recalled.memories[0].payload, payload);
let _ = std::fs::remove_file(&path);
```
