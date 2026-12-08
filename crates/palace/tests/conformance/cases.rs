use palace::{
    AssertRequest, AssertResult, Fact, HistoryRequest, InvalidateRequest, Memory, Op, Palace,
    PalaceError, Position, RecallAllRequest, RecallRequest,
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

pub fn keyed_assert_closes_held_and_abuts_later<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let held = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"held"))
        .unwrap();
    let later = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[9], b"later"))
        .unwrap();
    let plain = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[5], b"plain"))
        .unwrap();
    let other = palace
        .assert(keyed(WORLD, "rand", "moiraine", "oath", &[5], b"other"))
        .unwrap();
    let history_before = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    let closed_row = history_before.entries[0].clone();

    let inserted = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"middle"))
        .unwrap();

    let at_held = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    let trust_at_held = memories_with_key(&at_held.memories, "trust");
    assert_eq!(trust_at_held.len(), 1);
    assert_eq!(trust_at_held[0].id, held.fact_id);
    assert_eq!(trust_at_held[0].payload, b"held");
    assert_eq!(trust_at_held[0].valid_from, position(&[1]));
    assert_eq!(trust_at_held[0].valid_to, Some(position(&[5])));

    let inside_held = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[4]))
        .unwrap();
    let trust_inside_held = memories_with_key(&inside_held.memories, "trust");
    assert_eq!(trust_inside_held.len(), 1);
    assert_eq!(trust_inside_held[0].id, held.fact_id);

    let at_new = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    let trust_at_new = memories_with_key(&at_new.memories, "trust");
    assert_eq!(trust_at_new.len(), 1);
    assert_eq!(trust_at_new[0].id, inserted.fact_id);
    assert_eq!(trust_at_new[0].payload, b"middle");
    assert_eq!(trust_at_new[0].valid_from, position(&[5]));
    assert_eq!(trust_at_new[0].valid_to, Some(position(&[9])));

    let inside_new = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[8]))
        .unwrap();
    let trust_inside_new = memories_with_key(&inside_new.memories, "trust");
    assert_eq!(trust_inside_new.len(), 1);
    assert_eq!(trust_inside_new[0].id, inserted.fact_id);

    let at_later = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[9]))
        .unwrap();
    let trust_at_later = memories_with_key(&at_later.memories, "trust");
    assert_eq!(trust_at_later.len(), 1);
    assert_eq!(trust_at_later[0].id, later.fact_id);
    assert_eq!(trust_at_later[0].payload, b"later");
    assert_eq!(trust_at_later[0].valid_from, position(&[9]));
    assert_eq!(trust_at_later[0].valid_to, None);

    let plain_memory = memory_by_id(&at_new.memories, plain.fact_id);
    assert_eq!(plain_memory.key, None);
    assert_eq!(plain_memory.previous, None);
    assert_eq!(plain_memory.timeline, "main");
    assert_eq!(plain_memory.payload, b"plain");
    assert_eq!(plain_memory.valid_from, position(&[5]));
    assert_eq!(plain_memory.valid_to, None);
    let other_memory = memory_by_id(&at_new.memories, other.fact_id);
    assert_eq!(other_memory.key.as_deref(), Some("oath"));
    assert_eq!(other_memory.payload, b"other");
    assert_eq!(other_memory.valid_from, position(&[5]));
    assert_eq!(other_memory.valid_to, None);

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 5);
    assert!(history.entries.iter().all(|entry| entry.op == Op::Assert));
    assert_eq!(history.entries[0], closed_row);
}

pub fn keyed_assert_before_only_fact<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let original = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[9], b"original"))
        .unwrap();
    let inserted = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"inserted"))
        .unwrap();

    let at_five = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(at_five.memories.len(), 1);
    assert_eq!(at_five.memories[0].id, inserted.fact_id);
    assert_eq!(at_five.memories[0].payload, b"inserted");
    assert_eq!(at_five.memories[0].valid_from, position(&[5]));
    assert_eq!(at_five.memories[0].valid_to, Some(position(&[9])));

    let at_eight = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[8]))
        .unwrap();
    assert_eq!(at_eight.memories.len(), 1);
    assert_eq!(at_eight.memories[0].id, inserted.fact_id);
    assert_eq!(at_eight.memories[0].valid_from, position(&[5]));
    assert_eq!(at_eight.memories[0].valid_to, Some(position(&[9])));

    let at_nine = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[9]))
        .unwrap();
    assert_eq!(at_nine.memories.len(), 1);
    assert_eq!(at_nine.memories[0].id, original.fact_id);
    assert_eq!(at_nine.memories[0].payload, b"original");
    assert_eq!(at_nine.memories[0].valid_from, position(&[9]));
    assert_eq!(at_nine.memories[0].valid_to, None);
}

pub fn keyed_duplicate_start_leaves_log_unchanged<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let first = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"kept"))
        .unwrap();
    assert_eq!((first.fact_id, first.seq), (1, 1));

    let duplicate = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"rejected"))
        .unwrap_err();
    assert_eq!(duplicate, PalaceError::DuplicateStart);
    assert_eq!(duplicate.code(), "duplicate_start");

    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(recall.as_of_seq, 1);
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(recall.memories[0].id, first.fact_id);
    assert_eq!(recall.memories[0].payload, b"kept");
    assert_eq!(recall.memories[0].valid_to, None);
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 1);
    assert_eq!(history.entries.len(), 1);
    assert_eq!(history.entries[0].payload, b"kept");
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);

    let later = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[9], b"after"))
        .unwrap();
    assert_eq!((later.fact_id, later.seq), (2, 2));

    let again = palace
        .assert(keyed(
            WORLD,
            "rand",
            "moiraine",
            "trust",
            &[5],
            b"rejected-again",
        ))
        .unwrap_err();
    assert_eq!(again, PalaceError::DuplicateStart);
    assert_eq!(again.code(), "duplicate_start");

    let after = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[9]))
        .unwrap();
    assert_eq!(after.as_of_seq, 2);
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 2);
    assert_eq!(history.entries.len(), 2);
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);
}

pub fn keyed_recall_previous_is_nearest_earlier_start<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let from_1 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"one"))
        .unwrap();
    let from_9 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[9], b"nine"))
        .unwrap();
    let from_5 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"five"))
        .unwrap();
    let plain = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"plain"))
        .unwrap();

    let at_nine = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[9]))
        .unwrap();
    assert_eq!(
        memory_by_id(&at_nine.memories, from_9.fact_id).previous,
        Some(from_5.fact_id)
    );
    let at_five = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(
        memory_by_id(&at_five.memories, from_5.fact_id).previous,
        Some(from_1.fact_id)
    );
    let at_one = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(
        memory_by_id(&at_one.memories, from_1.fact_id).previous,
        None
    );

    let recall_all = palace
        .recall_all(recall_all_request(WORLD, "rand", &[9]))
        .unwrap();
    assert_eq!(
        memory_by_id(&recall_all.memories, from_9.fact_id).previous,
        Some(from_5.fact_id)
    );
    assert_eq!(memory_by_id(&at_nine.memories, plain.fact_id).key, None);
    assert_eq!(
        memory_by_id(&at_nine.memories, plain.fact_id).previous,
        None
    );
    assert_eq!(
        memory_by_id(&recall_all.memories, plain.fact_id).previous,
        None
    );
}

pub fn keyed_replacement_follows_position_order<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let negative = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[-1], b"neg"))
        .unwrap();
    let late = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[2, 6], b"late"))
        .unwrap();
    let middle = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[2, 5], b"mid"))
        .unwrap();

    let at_negative = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[-1]))
        .unwrap();
    assert_eq!(at_negative.memories.len(), 1);
    assert_eq!(at_negative.memories[0].id, negative.fact_id);
    assert_eq!(at_negative.memories[0].payload, b"neg");
    assert_eq!(at_negative.memories[0].valid_from, position(&[-1]));
    assert_eq!(at_negative.memories[0].valid_to, Some(position(&[2, 5])));

    let at_middle = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[2, 5]))
        .unwrap();
    assert_eq!(at_middle.memories.len(), 1);
    assert_eq!(at_middle.memories[0].id, middle.fact_id);
    assert_eq!(at_middle.memories[0].payload, b"mid");
    assert_eq!(at_middle.memories[0].valid_from, position(&[2, 5]));
    assert_eq!(at_middle.memories[0].valid_to, Some(position(&[2, 6])));
    assert_eq!(at_middle.memories[0].previous, Some(negative.fact_id));

    let at_prefix = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[2, 5, 1]))
        .unwrap();
    assert_eq!(at_prefix.memories.len(), 1);
    assert_eq!(at_prefix.memories[0].id, middle.fact_id);
    assert_eq!(at_prefix.memories[0].payload, b"mid");
    assert_eq!(at_prefix.memories[0].valid_to, Some(position(&[2, 6])));
    assert_eq!(at_prefix.memories[0].previous, Some(negative.fact_id));

    let at_late = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[2, 6]))
        .unwrap();
    assert_eq!(at_late.memories.len(), 1);
    assert_eq!(at_late.memories[0].id, late.fact_id);
    assert_eq!(at_late.memories[0].payload, b"late");
    assert_eq!(at_late.memories[0].valid_from, position(&[2, 6]));
    assert_eq!(at_late.memories[0].valid_to, None);
    assert_eq!(at_late.memories[0].previous, Some(middle.fact_id));
}

pub fn concurrent_asserts_both_succeed<H: Harness>() {
    let (harness, _results) = concurrent_distinct_key_asserts::<H>();
    let palace = harness.open();
    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    let mut payloads: Vec<_> = recall
        .memories
        .iter()
        .map(|memory| memory.payload.clone())
        .collect();
    payloads.sort();
    let mut expected = vec![b"trust-payload".to_vec(), b"oath-payload".to_vec()];
    expected.sort();
    assert_eq!(payloads, expected);
}

pub fn concurrent_asserts_seqs_are_contiguous<H: Harness>() {
    let (harness, results) = concurrent_distinct_key_asserts::<H>();
    let mut seqs = [results[0].seq, results[1].seq];
    seqs.sort_unstable();
    assert_eq!(seqs, [1, 2]);

    let palace = harness.open();
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    let history_seqs: Vec<_> = history.entries.iter().map(|entry| entry.seq).collect();
    assert_eq!(history_seqs, vec![1, 2]);
}

pub fn concurrent_asserts_fact_id_equals_seq<H: Harness>() {
    let (harness, results) = concurrent_distinct_key_asserts::<H>();
    for result in &results {
        assert_eq!(result.fact_id, result.seq);
    }
    let mut ids = [results[0].fact_id, results[1].fact_id];
    ids.sort_unstable();

    let palace = harness.open();
    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    let mut memory_ids: Vec<_> = recall.memories.iter().map(|memory| memory.id).collect();
    memory_ids.sort_unstable();
    assert_eq!(memory_ids, ids);
}

pub fn concurrent_same_slot_start_returns_duplicate_start<H: Harness>() {
    let (harness, results) = concurrent_same_slot_start::<H>();
    let mut successes = Vec::new();
    let mut duplicates = 0;
    for result in results {
        match result {
            Ok(value) => successes.push(value),
            Err(error) => {
                assert_eq!(error, PalaceError::DuplicateStart);
                assert_eq!(error.code(), "duplicate_start");
                duplicates += 1;
            }
        }
    }
    assert_eq!(successes.len(), 1);
    assert_eq!(duplicates, 1);

    let palace = harness.open();
    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(recall.as_of_seq, 1);
    assert_eq!(recall.memories.len(), 1);
    assert!(
        recall.memories[0].payload == b"first" || recall.memories[0].payload == b"second",
        "stored payload {:?}",
        recall.memories[0].payload
    );
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 1);
    assert_eq!(history.entries.len(), 1);
}

pub fn invalidate_open_fact_ends_range_and_appends_history<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!((asserted.fact_id, asserted.seq), (1, 1));

    let before = unix_millis();
    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    let after = unix_millis();
    assert_eq!(invalidated.seq, 2);

    for at in [&[1][..], &[4]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert_eq!(recall.as_of_seq, 2);
        assert_eq!(recall.memories.len(), 1);
        assert_eq!(recall.memories[0].id, 1);
        assert_eq!(recall.memories[0].payload, b"trust");
        assert_eq!(recall.memories[0].valid_to, Some(position(&[5])));
    }
    for at in [&[5][..], &[6]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert!(recall.memories.is_empty());
    }

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 2);
    assert_eq!(history.as_of_seq, 2);
    assert_eq!(history.entries[0].seq, 1);
    assert_eq!(history.entries[0].op, Op::Assert);
    assert_eq!(history.entries[0].target_seq, None);
    assert_eq!(history.entries[0].at, position(&[1]));
    assert_eq!(history.entries[0].payload, b"trust");
    assert_eq!(history.entries[1].seq, 2);
    assert_eq!(history.entries[1].op, Op::Invalidate);
    assert_eq!(history.entries[1].target_seq, Some(1));
    assert_eq!(history.entries[1].at, position(&[5]));
    assert_eq!(history.entries[1].payload, b"");
    assert_eq!(history.entries[1].key, None);
    assert_eq!(history.entries[1].observer, "rand");
    assert_eq!(history.entries[1].subject, "moiraine");
    assert_eq!(history.entries[1].timeline, "main");
    assert!(
        (before..=after).contains(&history.entries[1].recorded_at),
        "recorded_at {} outside {before}..={after}",
        history.entries[1].recorded_at
    );
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);
}

pub fn invalidate_shortens_end_and_keeps_both_entries<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!(asserted.fact_id, 1);

    let first = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[9]))
        .unwrap();
    assert_eq!(first.seq, 2);
    let second = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    assert_eq!(second.seq, 3);

    let at_four = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[4]))
        .unwrap();
    assert_eq!(at_four.memories.len(), 1);
    assert_eq!(at_four.memories[0].id, asserted.fact_id);
    assert_eq!(at_four.memories[0].valid_to, Some(position(&[5])));
    for at in [&[5][..], &[8]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert!(recall.memories.is_empty());
    }

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 3);
    assert_eq!(history.entries[0].seq, 1);
    assert_eq!(history.entries[0].op, Op::Assert);
    assert_eq!(history.entries[0].target_seq, None);
    assert_eq!(history.entries[0].at, position(&[1]));
    assert_eq!(history.entries[1].seq, 2);
    assert_eq!(history.entries[1].op, Op::Invalidate);
    assert_eq!(history.entries[1].at, position(&[9]));
    assert_eq!(history.entries[1].target_seq, Some(1));
    assert_eq!(history.entries[1].payload, b"");
    assert_eq!(history.entries[2].seq, 3);
    assert_eq!(history.entries[2].op, Op::Invalidate);
    assert_eq!(history.entries[2].at, position(&[5]));
    assert_eq!(history.entries[2].target_seq, Some(1));
    assert_eq!(history.entries[2].payload, b"");
}

pub fn invalidate_out_of_range_leaves_log_unchanged<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[5], b"trust"))
        .unwrap();

    for at in [&[5][..], &[4]] {
        let error = palace
            .invalidate(invalidate(WORLD, asserted.fact_id, at))
            .unwrap_err();
        assert_eq!(error, PalaceError::InvalidateOutOfRange);
        assert_eq!(error.code(), "invalidate_out_of_range");
    }

    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(recall.as_of_seq, 1);
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(recall.memories[0].valid_to, None);
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 1);
    assert_eq!(history.entries.len(), 1);
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);

    let ended = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[9]))
        .unwrap();
    assert_eq!(ended.seq, 2);

    for at in [&[9][..], &[10], &[5]] {
        let error = palace
            .invalidate(invalidate(WORLD, asserted.fact_id, at))
            .unwrap_err();
        assert_eq!(error, PalaceError::InvalidateOutOfRange);
        assert_eq!(error.code(), "invalidate_out_of_range");
    }

    let after = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[8]))
        .unwrap();
    assert_eq!(after.as_of_seq, 2);
    assert_eq!(after.memories.len(), 1);
    assert_eq!(after.memories[0].valid_to, Some(position(&[9])));
    let at_nine = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[9]))
        .unwrap();
    assert!(at_nine.memories.is_empty());
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 2);
    assert_eq!(history.entries.len(), 2);
}

pub fn invalidate_non_assert_leaves_log_unchanged<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();

    let missing = palace.invalidate(invalidate(WORLD, 1, &[5])).unwrap_err();
    assert_eq!(missing, PalaceError::FactNotFound);
    assert_eq!(missing.code(), "fact_not_found");
    assert_eq!(harness.worlds_rows(&palace, WORLD), 0);
    let empty = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(empty.as_of_seq, 0);
    assert!(empty.entries.is_empty());

    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!(asserted.fact_id, 1);

    let other = palace
        .invalidate(invalidate("other", asserted.fact_id, &[5]))
        .unwrap_err();
    assert_eq!(other, PalaceError::FactNotFound);
    assert_eq!(other.code(), "fact_not_found");
    assert_eq!(harness.worlds_rows(&palace, "other"), 0);
    let head = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(head.as_of_seq, 1);

    let unknown = palace.invalidate(invalidate(WORLD, 99, &[5])).unwrap_err();
    assert_eq!(unknown, PalaceError::FactNotFound);
    assert_eq!(unknown.code(), "fact_not_found");
    assert_eq!(
        palace
            .history(history_request(WORLD, "rand", "moiraine"))
            .unwrap()
            .as_of_seq,
        1
    );

    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    assert_eq!(invalidated.seq, 2);

    let non_assert = palace.invalidate(invalidate(WORLD, 2, &[5])).unwrap_err();
    assert_eq!(non_assert, PalaceError::FactNotFound);
    assert_eq!(non_assert.code(), "fact_not_found");
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 2);
    assert_eq!(history.as_of_seq, 2);
}

pub fn recall_with_previous_earlier_is_nearest_first<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let from_1 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"a"))
        .unwrap();
    let from_3 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[3], b"b"))
        .unwrap();
    let from_5 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"c"))
        .unwrap();

    let recall = palace
        .recall(recall_with_previous(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(recall.memories.len(), 1);
    let memory = &recall.memories[0];
    assert_eq!(memory.id, from_5.fact_id);
    assert_eq!(memory.payload, b"c");
    assert_eq!(memory.valid_from, position(&[5]));
    assert_eq!(memory.valid_to, None);
    assert_eq!(memory.previous, Some(from_3.fact_id));
    let fact_3 = Fact {
        id: from_3.fact_id,
        key: Some("trust".to_string()),
        payload: b"b".to_vec(),
        valid_from: position(&[3]),
        valid_to: Some(position(&[5])),
    };
    let fact_1 = Fact {
        id: from_1.fact_id,
        key: Some("trust".to_string()),
        payload: b"a".to_vec(),
        valid_from: position(&[1]),
        valid_to: Some(position(&[3])),
    };
    assert_eq!(memory.earlier, Some(vec![fact_3, fact_1]));
    let earlier = memory.earlier.as_ref().unwrap();
    assert_eq!(earlier[0].id, memory.previous.unwrap());
}

pub fn recall_with_previous_crosses_gap<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let first = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"trust"))
        .unwrap();
    palace
        .invalidate(invalidate(WORLD, first.fact_id, &[3]))
        .unwrap();
    let later = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"trust"))
        .unwrap();

    let at_four = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[4]))
        .unwrap();
    assert!(at_four.memories.is_empty());

    let recall = palace
        .recall(recall_with_previous(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(recall.memories.len(), 1);
    let memory = &recall.memories[0];
    assert_eq!(memory.id, later.fact_id);
    assert_eq!(memory.valid_from, position(&[5]));
    assert_eq!(memory.payload, b"trust");
    assert_eq!(memory.previous, Some(first.fact_id));
    assert_eq!(
        memory.earlier,
        Some(vec![Fact {
            id: first.fact_id,
            key: Some("trust".to_string()),
            payload: b"trust".to_vec(),
            valid_from: position(&[1]),
            valid_to: Some(position(&[3])),
        }])
    );

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    let invalidate_index = history
        .entries
        .iter()
        .position(|entry| entry.op == Op::Invalidate)
        .expect("invalidate entry");
    let invalidate_entry = &history.entries[invalidate_index];
    assert_eq!(invalidate_entry.key, Some("trust".to_string()));
    assert_eq!(invalidate_entry.target_seq, Some(first.fact_id));
    assert_eq!(invalidate_entry.at, position(&[3]));
    assert_eq!(invalidate_entry.payload, b"");
    let later_index = history
        .entries
        .iter()
        .position(|entry| entry.seq == later.seq)
        .expect("later assert");
    assert!(invalidate_index < later_index);
    assert_eq!(history.entries[later_index].op, Op::Assert);
    assert_eq!(history.entries[later_index].at, position(&[5]));
}

pub fn recall_with_previous_unkeyed_earlier_is_empty<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"a"))
        .unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[2], b"b"))
        .unwrap();

    let recall = palace
        .recall(recall_with_previous(WORLD, "rand", "moiraine", &[2]))
        .unwrap();
    assert_eq!(recall.memories.len(), 2);
    assert_eq!(recall.memories[0].payload, b"a");
    assert_eq!(recall.memories[1].payload, b"b");
    for memory in &recall.memories {
        assert_eq!(memory.previous, None);
        assert_eq!(memory.earlier, Some(Vec::new()));
    }
}

pub fn recall_with_previous_hides_later_starts<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let from_1 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"a"))
        .unwrap();
    let from_3 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[3], b"b"))
        .unwrap();
    let from_5 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"c"))
        .unwrap();

    let recall = palace
        .recall(recall_with_previous(WORLD, "rand", "moiraine", &[3]))
        .unwrap();
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(recall.memories[0].id, from_3.fact_id);
    let fact_1 = Fact {
        id: from_1.fact_id,
        key: Some("trust".to_string()),
        payload: b"a".to_vec(),
        valid_from: position(&[1]),
        valid_to: Some(position(&[3])),
    };
    assert_eq!(recall.memories[0].earlier, Some(vec![fact_1]));
    let seen: Vec<u64> = recall
        .memories
        .iter()
        .map(|memory| memory.id)
        .chain(
            recall.memories[0]
                .earlier
                .as_ref()
                .unwrap()
                .iter()
                .map(|fact| fact.id),
        )
        .collect();
    assert!(!seen.contains(&from_5.fact_id));
}

pub fn recall_without_with_previous_omits_earlier<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"a"))
        .unwrap();
    let from_3 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[3], b"b"))
        .unwrap();
    let from_5 = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"c"))
        .unwrap();

    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(recall.memories[0].id, from_5.fact_id);
    assert_eq!(recall.memories[0].previous, Some(from_3.fact_id));
    assert_eq!(recall.memories[0].earlier, None);

    let recall_all = palace
        .recall_all(recall_all_request(WORLD, "rand", &[5]))
        .unwrap();
    let memory = memory_by_id(&recall_all.memories, from_5.fact_id);
    assert_eq!(memory.previous, Some(from_3.fact_id));
    assert_eq!(memory.earlier, None);
}

pub fn invalidate_follows_position_order<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[-1], b"trust"))
        .unwrap();

    let rejected = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[-1]))
        .unwrap_err();
    assert_eq!(rejected, PalaceError::InvalidateOutOfRange);
    assert_eq!(rejected.code(), "invalidate_out_of_range");
    let head = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(head.as_of_seq, 1);
    assert_eq!(head.entries.len(), 1);

    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[2, 5]))
        .unwrap();
    assert_eq!(invalidated.seq, 2);

    for at in [&[2][..], &[2, 4]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert_eq!(recall.memories.len(), 1);
        assert_eq!(recall.memories[0].id, asserted.fact_id);
        assert_eq!(recall.memories[0].valid_to, Some(position(&[2, 5])));
    }
    let at_end = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[2, 5]))
        .unwrap();
    assert!(at_end.memories.is_empty());

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    let entry = history
        .entries
        .iter()
        .find(|entry| entry.op == Op::Invalidate)
        .expect("invalidate entry");
    assert_eq!(entry.at, position(&[2, 5]));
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
        earlier,
    } = memory;
    assert_eq!(*key, None);
    assert_eq!(*previous, None);
    assert_eq!(*earlier, None);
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

fn keyed(
    world: &str,
    observer: &str,
    subject: &str,
    key: &str,
    at: &[i64],
    payload: &[u8],
) -> AssertRequest {
    AssertRequest {
        world: world.to_string(),
        observer: observer.to_string(),
        subject: subject.to_string(),
        key: Some(key.to_string()),
        at: position(at),
        payload: payload.to_vec(),
    }
}

fn invalidate(world: &str, fact_id: u64, at: &[i64]) -> InvalidateRequest {
    InvalidateRequest {
        world: world.to_string(),
        fact_id,
        at: position(at),
    }
}

fn memories_with_key<'a>(memories: &'a [Memory], key: &str) -> Vec<&'a Memory> {
    memories
        .iter()
        .filter(|memory| memory.key.as_deref() == Some(key))
        .collect()
}

fn memory_by_id(memories: &[Memory], id: u64) -> &Memory {
    memories
        .iter()
        .find(|memory| memory.id == id)
        .unwrap_or_else(|| panic!("missing memory {id}"))
}

fn join_two<H: Harness>(
    first: AssertRequest,
    second: AssertRequest,
) -> (H, [Result<AssertResult, PalaceError>; 2]) {
    let harness = H::new();
    let left = harness.open();
    let right = harness.open();
    let left_thread = std::thread::spawn(move || left.assert(first));
    let right_thread = std::thread::spawn(move || right.assert(second));
    let left_result = left_thread.join().expect("left assert thread");
    let right_result = right_thread.join().expect("right assert thread");
    (harness, [left_result, right_result])
}

fn concurrent_distinct_key_asserts<H: Harness>() -> (H, [AssertResult; 2]) {
    let (harness, [trust, oath]) = join_two::<H>(
        keyed(WORLD, "rand", "moiraine", "trust", &[1], b"trust-payload"),
        keyed(WORLD, "rand", "moiraine", "oath", &[1], b"oath-payload"),
    );
    let trust = trust.expect("trust assert");
    let oath = oath.expect("oath assert");
    (harness, [trust, oath])
}

fn concurrent_same_slot_start<H: Harness>() -> (H, [Result<AssertResult, PalaceError>; 2]) {
    join_two::<H>(
        keyed(WORLD, "rand", "moiraine", "trust", &[1], b"first"),
        keyed(WORLD, "rand", "moiraine", "trust", &[1], b"second"),
    )
}

fn recall_request(world: &str, observer: &str, subject: &str, at: &[i64]) -> RecallRequest {
    RecallRequest {
        world: world.to_string(),
        observer: observer.to_string(),
        subject: subject.to_string(),
        at: position(at),
        with_previous: false,
    }
}

fn recall_with_previous(world: &str, observer: &str, subject: &str, at: &[i64]) -> RecallRequest {
    let mut request = recall_request(world, observer, subject, at);
    request.with_previous = true;
    request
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
