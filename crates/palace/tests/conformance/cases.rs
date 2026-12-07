use palace::{
    AssertRequest, HistoryRequest, Memory, Op, Palace, PalaceError, Position, RecallAllRequest,
    RecallRequest,
};

const WORLD: &str = "wheel-of-time";

pub trait Harness {
    fn new() -> Self;
    fn open(&self) -> Palace;
    fn worlds_rows(&self, palace: &Palace, world: &str) -> i64;
}

pub fn reopen_is_idempotent<H: Harness>() {
    let harness = H::new();
    let first = harness.open();
    first
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"p"))
        .unwrap();
    let recall = first
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    let recall_all = first
        .recall_all(recall_all_request(WORLD, "rand", &[1]))
        .unwrap();
    let history = first
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    let rows = harness.worlds_rows(&first, WORLD);
    drop(first);

    let second = harness.open();
    assert_eq!(
        second
            .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
            .unwrap(),
        recall
    );
    assert_eq!(
        second
            .recall_all(recall_all_request(WORLD, "rand", &[1]))
            .unwrap(),
        recall_all
    );
    assert_eq!(
        second
            .history(history_request(WORLD, "rand", "moiraine"))
            .unwrap(),
        history
    );
    assert_eq!(harness.worlds_rows(&second, WORLD), rows);
}

pub fn assert_seq_and_fact_id_match<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let first = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"p"))
        .unwrap();
    assert_eq!(first.fact_id, 1);
    assert_eq!(first.seq, 1);
    assert_eq!(first.fact_id, first.seq);
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);

    let second = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[2], b"q"))
        .unwrap();
    assert_eq!(second.seq, 2);
    assert_eq!(second.fact_id, second.seq);
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);
}

pub fn empty_world_recall_is_empty<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let at = position(&[1]);
    let result = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(result.world, WORLD);
    assert_eq!(result.observer, "rand");
    assert_eq!(result.subject, "moiraine");
    assert_eq!(result.timeline, "main");
    assert_eq!(result.at, at);
    assert_eq!(result.as_of_seq, 0);
    assert!(result.memories.is_empty());
    assert_eq!(harness.worlds_rows(&palace, WORLD), 0);
}

pub fn empty_world_recall_all_is_empty<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let at = position(&[1]);
    let result = palace
        .recall_all(recall_all_request(WORLD, "rand", &[1]))
        .unwrap();
    assert_eq!(result.world, WORLD);
    assert_eq!(result.observer, "rand");
    assert_eq!(result.timeline, "main");
    assert_eq!(result.at, at);
    assert_eq!(result.as_of_seq, 0);
    assert!(result.memories.is_empty());
    assert_eq!(harness.worlds_rows(&palace, WORLD), 0);
}

pub fn empty_world_history_is_empty<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let result = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(result.world, WORLD);
    assert_eq!(result.observer, "rand");
    assert_eq!(result.subject, "moiraine");
    assert_eq!(result.as_of_seq, 0);
    assert!(result.entries.is_empty());
    assert_eq!(harness.worlds_rows(&palace, WORLD), 0);
}

pub fn assert_rejects_empty_identifiers<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    for request in [
        unkeyed("", "rand", "moiraine", &[1], b"x"),
        unkeyed(WORLD, "", "moiraine", &[1], b"x"),
        unkeyed(WORLD, "rand", "", &[1], b"x"),
    ] {
        let error = palace.assert(request).unwrap_err();
        assert_eq!(error, PalaceError::EmptyArgument);
        assert_eq!(error.code(), "empty_argument");
    }
    assert_eq!(harness.worlds_rows(&palace, WORLD), 0);
    assert_eq!(harness.worlds_rows(&palace, ""), 0);

    let first = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"p"))
        .unwrap();
    assert_eq!((first.fact_id, first.seq), (1, 1));
    for request in [
        unkeyed("", "rand", "moiraine", &[2], b"x"),
        unkeyed(WORLD, "", "moiraine", &[2], b"x"),
        unkeyed(WORLD, "rand", "", &[2], b"x"),
    ] {
        let error = palace.assert(request).unwrap_err();
        assert_eq!(error, PalaceError::EmptyArgument);
        assert_eq!(error.code(), "empty_argument");
    }
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);
    let second = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[2], b"q"))
        .unwrap();
    assert_eq!(second.seq, 2);
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);
}

pub fn assert_rejects_empty_key<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let mut request = unkeyed(WORLD, "rand", "moiraine", &[1], b"p");
    request.key = Some(String::new());
    let error = palace.assert(request).unwrap_err();
    assert_eq!(error, PalaceError::EmptyArgument);
    assert_eq!(error.code(), "empty_argument");
    assert_eq!(harness.worlds_rows(&palace, WORLD), 0);

    let first = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"p"))
        .unwrap();
    assert_eq!((first.fact_id, first.seq), (1, 1));
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);
}

pub fn recall_returns_exact_payload_and_unkeyed_fields<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let early = vec![b'a', 0, 0xff, 0xfe];
    let late = vec![0x80, 0xff];
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], &early))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[2], &late))
        .unwrap();

    let result = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[2]))
        .unwrap();
    assert_eq!(result.as_of_seq, 2);
    assert_eq!(result.memories.len(), 2);
    assert_eq!(result.memories[0].id, 1);
    assert_eq!(result.memories[0].payload, early);
    assert_eq!(result.memories[0].valid_from, position(&[1]));
    assert_eq!(result.memories[1].id, 2);
    assert_eq!(result.memories[1].payload, late);
    assert_eq!(result.memories[1].valid_from, position(&[2]));
    for memory in &result.memories {
        assert_unkeyed_memory(memory);
    }
}

pub fn recall_orders_by_valid_from_then_id<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[2, 6], b"later"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[2, 5], b"middle-first"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[2, 4], b"earliest"))
        .unwrap();
    palace
        .assert(unkeyed(
            WORLD,
            "rand",
            "moiraine",
            &[2, 5],
            b"middle-second",
        ))
        .unwrap();

    let result = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[2, 6]))
        .unwrap();
    let got: Vec<_> = result
        .memories
        .iter()
        .map(|memory| (memory.valid_from.clone(), memory.id, memory.payload.clone()))
        .collect();
    let expected = [
        (position(&[2, 4]), 3, b"earliest".to_vec()),
        (position(&[2, 5]), 2, b"middle-first".to_vec()),
        (position(&[2, 5]), 4, b"middle-second".to_vec()),
        (position(&[2, 6]), 1, b"later".to_vec()),
    ];
    assert_eq!(got, expected);
}

pub fn recall_without_as_of_seq_uses_head<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"early"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[3], b"at-point"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[5], b"later"))
        .unwrap();

    let result = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[3]))
        .unwrap();
    let at = position(&[3]);
    assert_eq!(result.at, at);
    assert_eq!(result.as_of_seq, 3);
    assert_eq!(result.memories.len(), 2);
    assert_eq!(result.memories[0].payload, b"early");
    assert_eq!(result.memories[0].valid_from, position(&[1]));
    assert_eq!(result.memories[1].payload, b"at-point");
    assert_eq!(result.memories[1].valid_from, at);
    for memory in &result.memories {
        assert!(memory.valid_from <= position(&[3]));
        assert!(memory.payload != b"later");
        match &memory.valid_to {
            None => {}
            Some(valid_to) => assert!(position(&[3]) < *valid_to),
        }
    }
}

pub fn recall_all_orders_by_subject_then_valid_from_then_id<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[3], b"m3"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "lan", &[2], b"l2"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "lan", &[1], b"l1"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "lan", &[1], b"l1b"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "alanna", &[4], b"a4"))
        .unwrap();

    let result = palace
        .recall_all(recall_all_request(WORLD, "rand", &[4]))
        .unwrap();
    assert_eq!(result.as_of_seq, 5);
    let got: Vec<_> = result
        .memories
        .iter()
        .map(|memory| {
            (
                memory.subject.as_str(),
                memory.valid_from.clone(),
                memory.id,
                memory.payload.as_slice(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("alanna", position(&[4]), 5, b"a4".as_slice()),
            ("lan", position(&[1]), 3, b"l1".as_slice()),
            ("lan", position(&[1]), 4, b"l1b".as_slice()),
            ("lan", position(&[2]), 2, b"l2".as_slice()),
            ("moiraine", position(&[3]), 1, b"m3".as_slice()),
        ]
    );
}

pub fn history_includes_all_fields_in_seq_order<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let writes = [
        (position(&[1]), b"one".to_vec()),
        (position(&[2]), vec![0xff, 0x00, b'x']),
        (position(&[1, 2]), b"three".to_vec()),
    ];
    let before = unix_millis();
    for (at, payload) in &writes {
        palace
            .assert(AssertRequest {
                world: WORLD.to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: at.clone(),
                payload: payload.clone(),
            })
            .unwrap();
    }
    let after = unix_millis();

    let result = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(result.world, WORLD);
    assert_eq!(result.observer, "rand");
    assert_eq!(result.subject, "moiraine");
    assert_eq!(result.as_of_seq, writes.len() as u64);
    assert_eq!(result.entries.len(), writes.len());
    for (index, entry) in result.entries.iter().enumerate() {
        let (at, payload) = &writes[index];
        assert_eq!(entry.seq, index as u64 + 1);
        assert_eq!(entry.op, Op::Assert);
        assert_eq!(entry.target_seq, None);
        assert_eq!(entry.timeline, "main");
        assert_eq!(entry.observer, "rand");
        assert_eq!(entry.subject, "moiraine");
        assert_eq!(entry.key, None);
        assert_eq!(&entry.at, at);
        assert_eq!(&entry.payload, payload);
        assert!(
            (before..=after).contains(&entry.recorded_at),
            "recorded_at {} outside {before}..={after}",
            entry.recorded_at
        );
    }
}

fn assert_unkeyed_memory(memory: &Memory) {
    let Memory {
        id: _,
        subject: _,
        key,
        timeline,
        payload: _,
        valid_from: _,
        valid_to,
        previous,
    } = memory;
    assert_eq!(*key, None);
    assert_eq!(*previous, None);
    assert_eq!(timeline, "main");
    assert_eq!(*valid_to, None);
    assert_eq!(memory.subject, "moiraine");
}

fn position(components: &[i64]) -> Position {
    Position::from_slice(components)
}

fn unkeyed(
    world: &str,
    observer: &str,
    subject: &str,
    at: &[i64],
    payload: &[u8],
) -> AssertRequest {
    AssertRequest {
        world: world.to_string(),
        observer: observer.to_string(),
        subject: subject.to_string(),
        key: None,
        at: position(at),
        payload: payload.to_vec(),
    }
}

fn recall_request(world: &str, observer: &str, subject: &str, at: &[i64]) -> RecallRequest {
    RecallRequest {
        world: world.to_string(),
        observer: observer.to_string(),
        subject: subject.to_string(),
        at: position(at),
    }
}

fn recall_all_request(world: &str, observer: &str, at: &[i64]) -> RecallAllRequest {
    RecallAllRequest {
        world: world.to_string(),
        observer: observer.to_string(),
        at: position(at),
    }
}

fn history_request(world: &str, observer: &str, subject: &str) -> HistoryRequest {
    HistoryRequest {
        world: world.to_string(),
        observer: observer.to_string(),
        subject: subject.to_string(),
    }
}

fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_millis() as u64
}
