use palace::{
    AssertRequest, AssertResult, Fact, FactRow, HistoryRequest, InvalidateRequest, Memory, Op,
    Palace, PalaceError, Position, RecallAllRequest, RecallRequest, RevertRequest,
};

const WORLD: &str = "wheel-of-time";

pub trait Harness {
    fn new() -> Self;
    fn open(&self) -> Palace;
    fn worlds_rows(&self, palace: &Palace, world: &str) -> i64;
    fn fact_rows(&self, palace: &Palace, world: &str) -> Vec<FactRow>;
    fn overwrite_fact_payload(&self, palace: &Palace, world: &str, fact_id: u64, payload: &[u8]);
}

fn transfer_history(palace: &Palace) {
    let first = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], &[0, 255]))
        .unwrap();
    palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[4], b"later"))
        .unwrap();
    let ended = palace
        .invalidate(invalidate(WORLD, first.fact_id, &[2]))
        .unwrap();
    palace.revert(revert(WORLD, ended.seq)).unwrap();
    palace
        .assert(unkeyed(WORLD, "rand", "lan", &[3], b"other"))
        .unwrap();
}

fn transfer_document(entries: Vec<serde_json::Value>) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"version": 1, "entries": entries})).unwrap()
}

fn transfer_entry(seq: u64, op: &str, target_seq: Option<u64>) -> serde_json::Value {
    serde_json::json!({"seq":seq,"op":op,"target_seq":target_seq,"timeline":"main",
        "observer":"rand","subject":"moiraine","key":null,"at":[1],
        "payload":"cA==","recorded_at":1700000000123_u64})
}

pub fn export_contains_every_entry_in_seq_order<H: Harness>() {
    use base64::Engine;
    let harness = H::new();
    let palace = harness.open();
    transfer_history(&palace);
    let value: serde_json::Value = serde_json::from_slice(&palace.export(WORLD).unwrap()).unwrap();
    assert_eq!(value["version"], 1);
    assert!(value.get("world").is_none() && value.get("facts").is_none());
    let entries = value["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 5);
    let mut source = Vec::new();
    for subject in ["moiraine", "lan"] {
        source.extend(
            palace
                .history(history_request(WORLD, "rand", subject))
                .unwrap()
                .entries,
        );
    }
    source.sort_by_key(|entry| entry.seq);
    for (wire, original) in entries.iter().zip(source.iter()) {
        let op = match original.op {
            Op::Assert => "assert",
            Op::Invalidate => "invalidate",
            Op::Revert => "revert",
            _ => panic!("unexpected operation in history"),
        };
        assert_eq!(wire["seq"], original.seq);
        assert_eq!(wire["op"], op);
        assert_eq!(wire["target_seq"], serde_json::json!(original.target_seq));
        assert_eq!(wire["timeline"], original.timeline);
        assert_eq!(wire["observer"], original.observer);
        assert_eq!(wire["subject"], original.subject);
        assert_eq!(wire["key"], serde_json::json!(original.key));
        assert_eq!(wire["at"], serde_json::json!(original.at.as_slice()));
        assert_eq!(
            wire["payload"],
            base64::engine::general_purpose::STANDARD.encode(&original.payload)
        );
        assert_eq!(wire["recorded_at"], original.recorded_at);
        assert_eq!(wire.as_object().unwrap().len(), 10);
    }
}

pub fn export_then_import_preserves_recall_and_history<H: Harness>() {
    let source_harness = H::new();
    let source = source_harness.open();
    transfer_history(&source);
    let document = source.export(WORLD).unwrap();
    let target_harness = H::new();
    let target = target_harness.open();
    assert_eq!(target.import(WORLD, &document).unwrap().head_seq, 5);
    for subject in ["moiraine", "lan"] {
        assert_eq!(
            source
                .history(history_request(WORLD, "rand", subject))
                .unwrap(),
            target
                .history(history_request(WORLD, "rand", subject))
                .unwrap()
        );
        for seq in [None, Some(0), Some(1), Some(3), Some(5)] {
            for at in [&[1][..], &[3][..], &[5][..]] {
                let mut request = recall_request(WORLD, "rand", subject, at);
                request.with_previous = true;
                request.as_of_seq = seq;
                assert_eq!(
                    source.recall(request.clone()).unwrap(),
                    target.recall(request).unwrap()
                );
            }
        }
    }
    for seq in [None, Some(0), Some(3), Some(5)] {
        let mut request = recall_all_request(WORLD, "rand", &[5]);
        request.as_of_seq = seq;
        assert_eq!(
            source.recall_all(request.clone()).unwrap(),
            target.recall_all(request).unwrap()
        );
    }
    assert_eq!(
        source_harness.fact_rows(&source, WORLD),
        target_harness.fact_rows(&target, WORLD)
    );
}

pub fn import_rejects_invalid_documents<H: Harness>() {
    let harness = H::new();
    let target = harness.open();
    let one = transfer_entry(1, "assert", None);
    let mut wrong_timeline = one.clone();
    wrong_timeline["timeline"] = serde_json::json!("other");
    let mut bad_base64 = one.clone();
    bad_base64["payload"] = serde_json::json!("!");
    let mut empty_observer = one.clone();
    empty_observer["observer"] = serde_json::json!("");
    let mut duplicate_key = one.clone();
    duplicate_key["key"] = serde_json::json!("slot");
    let mut duplicate_key2 = transfer_entry(2, "assert", None);
    duplicate_key2["key"] = serde_json::json!("slot");
    let mut out_of_range = transfer_entry(2, "invalidate", Some(1));
    out_of_range["at"] = serde_json::json!([0]);
    let documents = vec![
        b"{".to_vec(),
        serde_json::to_vec(&serde_json::json!({"version":2,"entries":[]})).unwrap(),
        transfer_document(vec![wrong_timeline]),
        transfer_document(vec![one.clone(), transfer_entry(3, "assert", None)]),
        transfer_document(vec![one.clone(), one.clone()]),
        transfer_document(vec![transfer_entry(1, "revert", Some(99))]),
        transfer_document(vec![transfer_entry(1, "revert", None)]),
        transfer_document(vec![duplicate_key, duplicate_key2]),
        transfer_document(vec![one.clone(), out_of_range]),
        transfer_document(vec![bad_base64]),
        transfer_document(vec![empty_observer]),
    ];
    for document in documents {
        assert_eq!(
            target.import(WORLD, &document),
            Err(PalaceError::ImportInvalid)
        );
        let history = target
            .history(history_request(WORLD, "rand", "moiraine"))
            .unwrap();
        assert_eq!(history.as_of_seq, 0);
        assert!(history.entries.is_empty());
        assert_eq!(harness.worlds_rows(&target, WORLD), 0);
    }
}

pub fn import_out_of_order_entries_replays_in_seq_order<H: Harness>() {
    let harness = H::new();
    let target = harness.open();
    let document = transfer_document(vec![
        transfer_entry(2, "assert", None),
        transfer_entry(1, "assert", None),
    ]);
    assert_eq!(target.import(WORLD, &document).unwrap().head_seq, 2);
    let history = target
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(
        history
            .entries
            .iter()
            .map(|entry| entry.seq)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(
        harness
            .fact_rows(&target, WORLD)
            .iter()
            .map(|row| row.fact_id)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
}

pub fn import_into_non_empty_world_is_not_empty<H: Harness>() {
    let harness = H::new();
    let target = harness.open();
    target
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"original"))
        .unwrap();
    let before = target
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    let facts = harness.fact_rows(&target, WORLD);
    assert_eq!(
        target.import(
            WORLD,
            &transfer_document(vec![transfer_entry(1, "assert", None)])
        ),
        Err(PalaceError::ImportNotEmpty)
    );
    assert_eq!(
        target
            .history(history_request(WORLD, "rand", "moiraine"))
            .unwrap(),
        before
    );
    assert_eq!(harness.fact_rows(&target, WORLD), facts);
    assert_eq!(harness.worlds_rows(&target, WORLD), 1);
}

pub fn import_then_assert_continues_seq<H: Harness>() {
    let harness = H::new();
    let target = harness.open();
    let document = transfer_document(vec![
        transfer_entry(1, "assert", None),
        transfer_entry(2, "assert", None),
    ]);
    let imported = target.import(WORLD, &document).unwrap();
    assert_eq!(imported.head_seq, 2);
    let next = target
        .assert(unkeyed(WORLD, "rand", "lan", &[2], b"next"))
        .unwrap();
    assert_eq!(next.seq, imported.head_seq + 1);
}

pub fn export_empty_world_is_valid_empty_document<H: Harness>() {
    let harness = H::new();
    let source = harness.open();
    let document = source.export(WORLD).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&document).unwrap(),
        serde_json::json!({"version":1,"entries":[]})
    );
    assert_eq!(harness.worlds_rows(&source, WORLD), 0);
    let target_harness = H::new();
    let target = target_harness.open();
    assert_eq!(target.import(WORLD, &document).unwrap().head_seq, 0);
    assert_eq!(target_harness.worlds_rows(&target, WORLD), 0);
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

pub fn revert_assert_hides_fact_and_keeps_history<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!(asserted.fact_id, 1);
    assert_eq!(asserted.seq, 1);

    let before = unix_millis();
    let reverted = palace.revert(revert(WORLD, 1)).unwrap();
    let after = unix_millis();
    assert_eq!(reverted.seq, 2);

    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert!(recall.memories.is_empty());

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 2);
    assert_eq!(history.entries.len(), 2);
    let assert_entry = &history.entries[0];
    assert_eq!(assert_entry.op, Op::Assert);
    assert_eq!(assert_entry.target_seq, None);
    assert_eq!(assert_entry.at, position(&[1]));
    assert_eq!(assert_entry.payload, b"trust");
    let revert_entry = &history.entries[1];
    assert_eq!(revert_entry.seq, 2);
    assert_eq!(revert_entry.op, Op::Revert);
    assert_eq!(revert_entry.target_seq, Some(1));
    assert_eq!(revert_entry.at, position(&[1]));
    assert_eq!(revert_entry.payload, b"");
    assert_eq!(revert_entry.key, None);
    assert_eq!(revert_entry.observer, "rand");
    assert_eq!(revert_entry.subject, "moiraine");
    assert_eq!(revert_entry.timeline, "main");
    assert!(
        (before..=after).contains(&revert_entry.recorded_at),
        "recorded_at {} outside {before}..={after}",
        revert_entry.recorded_at
    );
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);
}

pub fn revert_of_revert_restores_assert<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    palace.revert(revert(WORLD, 1)).unwrap();
    let restored = palace.revert(revert(WORLD, 2)).unwrap();
    assert_eq!(restored.seq, 3);

    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(recall.memories[0].id, 1);
    assert_eq!(recall.memories[0].payload, b"trust");
    assert_eq!(recall.memories[0].valid_to, None);

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 3);
    let revert_entry = &history.entries[2];
    assert_eq!(revert_entry.op, Op::Revert);
    assert_eq!(revert_entry.target_seq, Some(2));
    assert_eq!(revert_entry.observer, history.entries[1].observer);
    assert_eq!(revert_entry.subject, history.entries[1].subject);
    assert_eq!(revert_entry.key, history.entries[1].key);
    assert_eq!(revert_entry.at, history.entries[1].at);
}

pub fn revert_missing_target_leaves_log_unchanged<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let missing = palace.revert(revert(WORLD, 1)).unwrap_err();
    assert_eq!(missing, PalaceError::RevertTargetMissing);
    assert_eq!(missing.code(), "revert_target_missing");
    assert_eq!(harness.worlds_rows(&palace, WORLD), 0);

    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!(asserted.seq, 1);

    let other = palace.revert(revert("other", 1)).unwrap_err();
    assert_eq!(other, PalaceError::RevertTargetMissing);
    assert_eq!(other.code(), "revert_target_missing");
    assert_eq!(harness.worlds_rows(&palace, "other"), 0);
    let head = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(head.as_of_seq, 1);

    for seq in [0, 99] {
        let error = palace.revert(revert(WORLD, seq)).unwrap_err();
        assert_eq!(error, PalaceError::RevertTargetMissing);
        assert_eq!(error.code(), "revert_target_missing");
    }
    let head = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(head.as_of_seq, 1);
    assert_eq!(head.entries.len(), 1);
}

pub fn revert_inactive_target_leaves_log_unchanged<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    palace.revert(revert(WORLD, 1)).unwrap();

    let history_after = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history_after.as_of_seq, 2);
    assert_eq!(history_after.entries.len(), 2);
    let recall_after = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert!(recall_after.memories.is_empty());

    let error = palace.revert(revert(WORLD, 1)).unwrap_err();
    assert_eq!(error, PalaceError::RevertTargetInactive);
    assert_eq!(error.code(), "revert_target_inactive");

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, history_after.as_of_seq);
    assert_eq!(history.entries.len(), history_after.entries.len());
    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(recall.memories, recall_after.memories);
}

pub fn invalidate_reverted_fact_is_fact_not_found<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    palace.revert(revert(WORLD, asserted.seq)).unwrap();

    let error = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap_err();
    assert_eq!(error, PalaceError::FactNotFound);
    assert_eq!(error.code(), "fact_not_found");

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 2);
    assert_eq!(history.as_of_seq, 2);
    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert!(recall.memories.is_empty());
}

pub fn revert_assert_keeps_later_invalidate_in_history<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!(asserted.seq, 1);
    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    assert_eq!(invalidated.seq, 2);
    let reverted = palace.revert(revert(WORLD, 1)).unwrap();
    assert_eq!(reverted.seq, 3);

    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert!(recall.memories.is_empty());

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 3);
    let invalidate_entry = history
        .entries
        .iter()
        .find(|entry| entry.op == Op::Invalidate)
        .expect("invalidate entry");
    assert_eq!(invalidate_entry.at, position(&[5]));
    assert_eq!(invalidate_entry.target_seq, Some(1));
    let revert_entry = history
        .entries
        .iter()
        .find(|entry| entry.op == Op::Revert)
        .expect("revert entry");
    assert_eq!(revert_entry.target_seq, Some(1));
}

pub fn revert_of_revert_reapplies_invalidate<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    palace.revert(revert(WORLD, 1)).unwrap();
    let restored = palace.revert(revert(WORLD, 3)).unwrap();
    assert_eq!(restored.seq, 4);

    let at_start = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(at_start.memories.len(), 1);
    assert_eq!(at_start.memories[0].id, 1);
    assert_eq!(at_start.memories[0].payload, b"trust");
    assert_eq!(at_start.memories[0].valid_to, Some(position(&[5])));
    let at_end = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert!(at_end.memories.is_empty());
    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 4);
}

pub fn revert_invalidate_restores_open_range<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    let reverted = palace.revert(revert(WORLD, invalidated.seq)).unwrap();

    for at in [&[1][..], &[5]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert_eq!(recall.memories.len(), 1);
        assert_eq!(recall.memories[0].id, asserted.fact_id);
        assert_eq!(recall.memories[0].valid_to, None);
    }

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert!(
        history
            .entries
            .iter()
            .any(|entry| entry.op == Op::Invalidate && entry.seq == invalidated.seq)
    );
    let revert_entry = history
        .entries
        .iter()
        .find(|entry| entry.seq == reverted.seq)
        .expect("revert entry");
    assert_eq!(revert_entry.op, Op::Revert);
    assert_eq!(revert_entry.target_seq, Some(invalidated.seq));
    assert_eq!(revert_entry.at, position(&[5]));
}

pub fn revert_of_revert_of_invalidate_reapplies_invalidate<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!(asserted.seq, 1);
    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    assert_eq!(invalidated.seq, 2);
    let restored = palace.revert(revert(WORLD, 2)).unwrap();
    assert_eq!(restored.seq, 3);

    for at in [&[1][..], &[5]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert_eq!(recall.memories.len(), 1);
        assert_eq!(recall.memories[0].id, asserted.fact_id);
        assert_eq!(recall.memories[0].valid_to, None);
    }

    let reapplied = palace.revert(revert(WORLD, 3)).unwrap();
    assert_eq!(reapplied.seq, 4);
    let at_start = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(at_start.memories.len(), 1);
    assert_eq!(at_start.memories[0].id, asserted.fact_id);
    assert_eq!(at_start.memories[0].payload, b"trust");
    assert_eq!(at_start.memories[0].valid_to, Some(position(&[5])));
    let at_end = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert!(at_end.memories.is_empty());

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries.len(), 4);
    let outer = &history.entries[3];
    assert_eq!(outer.op, Op::Revert);
    assert_eq!(outer.target_seq, Some(3));
    assert_eq!(outer.at, position(&[5]));
    assert_eq!(outer.key, None);
    assert_eq!(outer.payload, b"");
    assert_eq!(outer.observer, "rand");
    assert_eq!(outer.subject, "moiraine");
}

pub fn revert_keyed_later_start_drops_abutment<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let later = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[9], b"later"))
        .unwrap();
    let earlier = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"earlier"))
        .unwrap();
    let before = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(
        memory_by_id(&before.memories, earlier.fact_id).valid_to,
        Some(position(&[9]))
    );

    palace.revert(revert(WORLD, later.seq)).unwrap();

    for at in [&[5][..], &[9], &[10], &[9, 1]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert_eq!(recall.memories.len(), 1);
        assert_eq!(recall.memories[0].id, earlier.fact_id);
        assert_eq!(recall.memories[0].valid_from, position(&[5]));
        assert_eq!(recall.memories[0].valid_to, None);
        assert!(
            recall
                .memories
                .iter()
                .all(|memory| memory.id != later.fact_id)
        );
    }
}

pub fn revert_keyed_rebuild_recomputes_abutment<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let trust_start = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"t1"))
        .unwrap();
    let trust_later = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[9], b"t9"))
        .unwrap();
    let trust_middle = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"t5"))
        .unwrap();
    palace.revert(revert(WORLD, trust_middle.seq)).unwrap();

    for at in [&[1][..], &[5]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        let trust = memories_with_key(&recall.memories, "trust");
        assert_eq!(trust.len(), 1);
        assert_eq!(trust[0].id, trust_start.fact_id);
        assert_eq!(trust[0].valid_from, position(&[1]));
        assert_eq!(trust[0].valid_to, Some(position(&[9])));
    }
    let at_nine = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[9]))
        .unwrap();
    let trust = memories_with_key(&at_nine.memories, "trust");
    assert_eq!(trust.len(), 1);
    assert_eq!(trust[0].id, trust_later.fact_id);
    assert_eq!(trust[0].valid_to, None);
    assert!(trust.iter().all(|memory| memory.id != trust_middle.fact_id));

    let oath_start = palace
        .assert(keyed(WORLD, "rand", "moiraine", "oath", &[1], b"o1"))
        .unwrap();
    let oath_invalidate = palace
        .invalidate(invalidate(WORLD, oath_start.fact_id, &[5]))
        .unwrap();
    let oath_later = palace
        .assert(keyed(WORLD, "rand", "moiraine", "oath", &[7], b"o7"))
        .unwrap();

    let before_five = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert!(memories_with_key(&before_five.memories, "oath").is_empty());
    let before_seven = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[7]))
        .unwrap();
    let oath_at_seven = memories_with_key(&before_seven.memories, "oath");
    assert_eq!(oath_at_seven.len(), 1);
    assert_eq!(oath_at_seven[0].id, oath_later.fact_id);

    palace.revert(revert(WORLD, oath_invalidate.seq)).unwrap();

    for at in [&[1][..], &[5], &[6]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        let oath = memories_with_key(&recall.memories, "oath");
        assert_eq!(oath.len(), 1);
        assert_eq!(oath[0].id, oath_start.fact_id);
        assert_eq!(oath[0].valid_from, position(&[1]));
        assert_eq!(oath[0].valid_to, Some(position(&[7])));
    }
    let at_seven = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[7]))
        .unwrap();
    let oath = memories_with_key(&at_seven.memories, "oath");
    assert_eq!(oath.len(), 1);
    assert_eq!(oath[0].id, oath_later.fact_id);
    assert_eq!(oath[0].valid_to, None);
}

pub fn revert_of_revert_conflicting_invalidate_is_revert_conflict<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    assert_eq!(asserted.seq, 1);
    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    assert_eq!(invalidated.seq, 2);
    let restored = palace.revert(revert(WORLD, invalidated.seq)).unwrap();
    assert_eq!(restored.seq, 3);
    let later = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[7]))
        .unwrap();
    assert_eq!(later.seq, 4);

    let error = palace.revert(revert(WORLD, restored.seq)).unwrap_err();
    assert_eq!(error, PalaceError::RevertConflict);
    assert_eq!(error.code(), "revert_conflict");
    assert_eq!(error.to_string(), "revert conflicts with later entries");

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 4);
    assert_eq!(history.entries.len(), 4);
    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[6]))
        .unwrap();
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(recall.memories[0].id, asserted.fact_id);
    assert_eq!(recall.memories[0].valid_to, Some(position(&[7])));
}

pub fn revert_of_revert_duplicate_keyed_start_is_revert_conflict<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let first = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"a"))
        .unwrap();
    assert_eq!(first.seq, 1);
    let hidden = palace.revert(revert(WORLD, first.seq)).unwrap();
    assert_eq!(hidden.seq, 2);
    let second = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"b"))
        .unwrap();
    assert_eq!(second.seq, 3);

    let error = palace.revert(revert(WORLD, hidden.seq)).unwrap_err();
    assert_eq!(error, PalaceError::RevertConflict);
    assert_eq!(error.code(), "revert_conflict");
    assert_eq!(error.to_string(), "revert conflicts with later entries");

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.as_of_seq, 3);
    assert_eq!(history.entries.len(), 3);
    let recall = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert_eq!(recall.memories.len(), 1);
    assert_eq!(recall.memories[0].id, second.fact_id);
    assert_eq!(recall.memories[0].payload, b"b");
    assert_eq!(recall.memories[0].valid_from, position(&[5]));
}

pub fn recall_as_of_ignores_later_writes_and_reverts<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let fact_a = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"A"))
        .unwrap();
    assert_eq!(fact_a.seq, 1);
    let fact_b = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"B"))
        .unwrap();
    assert_eq!(fact_b.seq, 2);
    let reverted = palace.revert(revert(WORLD, fact_a.seq)).unwrap();
    assert_eq!(reverted.seq, 3);

    let current = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(current.as_of_seq, 3);
    assert_eq!(current.memories.len(), 1);
    assert_eq!(current.memories[0].id, fact_b.fact_id);
    assert_eq!(current.memories[0].payload, b"B");

    let historical = palace
        .recall(recall_as_of(WORLD, "rand", "moiraine", &[1], 1))
        .unwrap();
    assert_eq!(historical.as_of_seq, 1);
    assert_eq!(historical.memories.len(), 1);
    assert_eq!(historical.memories[0].id, fact_a.fact_id);
    assert_eq!(historical.memories[0].payload, b"A");

    let all = palace
        .recall_all(recall_all_as_of(WORLD, "rand", &[1], 1))
        .unwrap();
    assert_eq!(all.as_of_seq, 1);
    assert_eq!(all.memories.len(), 1);
    assert_eq!(all.memories[0].id, fact_a.fact_id);
    assert_eq!(all.memories[0].payload, b"A");
}

pub fn recall_as_of_zero_is_empty<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();

    let recall = palace
        .recall(recall_as_of(WORLD, "rand", "moiraine", &[1], 0))
        .unwrap();
    assert_eq!(recall.as_of_seq, 0);
    assert_eq!(recall.memories.len(), 0);
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);

    let all = palace
        .recall_all(recall_all_as_of(WORLD, "rand", &[1], 0))
        .unwrap();
    assert_eq!(all.as_of_seq, 0);
    assert_eq!(all.memories.len(), 0);

    let empty = palace
        .recall(recall_as_of("other", "rand", "moiraine", &[1], 0))
        .unwrap();
    assert_eq!(empty.as_of_seq, 0);
    assert_eq!(empty.memories.len(), 0);
    assert_eq!(harness.worlds_rows(&palace, "other"), 0);
    let empty_all = palace
        .recall_all(recall_all_as_of("other", "rand", &[1], 0))
        .unwrap();
    assert_eq!(empty_all.as_of_seq, 0);
    assert_eq!(empty_all.memories.len(), 0);
}

pub fn recall_as_of_past_head_is_seq_out_of_range<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();

    let recall = palace.recall(recall_as_of(WORLD, "rand", "moiraine", &[1], 2));
    assert_eq!(
        recall
            .as_ref()
            .map(|result| result.as_of_seq)
            .map_err(|error| *error),
        Err(PalaceError::SeqOutOfRange)
    );
    assert_eq!(recall.unwrap_err().code(), "seq_out_of_range");

    let all = palace.recall_all(recall_all_as_of(WORLD, "rand", &[1], 2));
    assert_eq!(
        all.as_ref()
            .map(|result| result.as_of_seq)
            .map_err(|error| *error),
        Err(PalaceError::SeqOutOfRange)
    );
    assert_eq!(all.unwrap_err().code(), "seq_out_of_range");

    let head = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(head.as_of_seq, 1);
    assert_eq!(head.entries.len(), 1);
    assert_eq!(harness.worlds_rows(&palace, WORLD), 1);

    let empty = palace.recall(recall_as_of("other", "rand", "moiraine", &[1], 1));
    assert_eq!(
        empty
            .as_ref()
            .map(|result| result.as_of_seq)
            .map_err(|error| *error),
        Err(PalaceError::SeqOutOfRange)
    );
    assert_eq!(empty.unwrap_err().code(), "seq_out_of_range");
    let empty_all = palace.recall_all(recall_all_as_of("other", "rand", &[1], 1));
    assert_eq!(
        empty_all
            .as_ref()
            .map(|result| result.as_of_seq)
            .map_err(|error| *error),
        Err(PalaceError::SeqOutOfRange)
    );
    assert_eq!(harness.worlds_rows(&palace, "other"), 0);
}

pub fn recall_as_of_canonical_bytes_match_after_later_writes<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let at_one = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[1], b"a"))
        .unwrap();
    palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[3], b"b"))
        .unwrap();
    let at_five = palace
        .assert(keyed(WORLD, "rand", "moiraine", "trust", &[5], b"c"))
        .unwrap();

    let with_previous = palace
        .recall(recall_with_previous(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    let with_bytes = super::canonical::encode_recall(&with_previous);
    let without = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    assert!(
        without
            .memories
            .iter()
            .all(|memory| memory.earlier.is_none())
    );
    let without_bytes = super::canonical::encode_recall(&without);
    let recorded = with_previous.as_of_seq;

    palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[5], b"later"))
        .unwrap();
    palace
        .invalidate(invalidate(WORLD, at_five.fact_id, &[9]))
        .unwrap();
    palace.revert(revert(WORLD, at_one.seq)).unwrap();

    let mut again_with = recall_with_previous(WORLD, "rand", "moiraine", &[5]);
    again_with.as_of_seq = Some(recorded);
    let again_with = palace.recall(again_with).unwrap();
    assert_eq!(again_with, with_previous);
    assert_eq!(again_with.as_of_seq, with_previous.as_of_seq);
    assert_eq!(super::canonical::encode_recall(&again_with), with_bytes);

    let mut again_without = recall_request(WORLD, "rand", "moiraine", &[5]);
    again_without.as_of_seq = Some(recorded);
    let again_without = palace.recall(again_without).unwrap();
    assert_eq!(again_without, without);
    assert!(
        again_without
            .memories
            .iter()
            .all(|memory| memory.earlier.is_none())
    );
    assert_eq!(
        super::canonical::encode_recall(&again_without),
        without_bytes
    );
}

pub fn current_recall_sees_facts_payload_historical_sees_log<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let first = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"p"))
        .unwrap();
    assert_eq!(first.seq, 1);
    let second = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"other"))
        .unwrap();
    assert_eq!(second.seq, 2);
    harness.overwrite_fact_payload(&palace, WORLD, first.fact_id, b"q");

    let omitted = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    let at_head = palace
        .recall(recall_as_of(WORLD, "rand", "moiraine", &[1], 2))
        .unwrap();
    let historical = palace
        .recall(recall_as_of(WORLD, "rand", "moiraine", &[1], 1))
        .unwrap();
    assert_eq!(memory_by_id(&omitted.memories, first.fact_id).payload, b"q");
    assert_eq!(memory_by_id(&at_head.memories, first.fact_id).payload, b"q");
    assert_eq!(
        memory_by_id(&historical.memories, first.fact_id).payload,
        b"p"
    );

    let history = palace
        .history(history_request(WORLD, "rand", "moiraine"))
        .unwrap();
    assert_eq!(history.entries[0].payload, b"p");
}

pub fn restored_fact_invalidate_ends_range<H: Harness>() {
    let harness = H::new();
    let palace = harness.open();
    let asserted = palace
        .assert(unkeyed(WORLD, "rand", "moiraine", &[1], b"trust"))
        .unwrap();
    palace.revert(revert(WORLD, asserted.seq)).unwrap();
    palace.revert(revert(WORLD, 2)).unwrap();
    let invalidated = palace
        .invalidate(invalidate(WORLD, asserted.fact_id, &[5]))
        .unwrap();
    assert_eq!(invalidated.seq, 4);

    let at_start = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[1]))
        .unwrap();
    assert_eq!(at_start.memories.len(), 1);
    assert_eq!(at_start.memories[0].id, asserted.fact_id);
    assert_eq!(at_start.memories[0].valid_to, Some(position(&[5])));
    assert!(
        palace
            .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
            .unwrap()
            .memories
            .is_empty()
    );
    assert!(
        palace
            .recall(recall_request(WORLD, "rand", "moiraine", &[6]))
            .unwrap()
            .memories
            .is_empty()
    );
}

pub fn replay_matches_facts_property<H: Harness>() {
    use proptest::test_runner::{Config, TestRunner};

    let mut runner = TestRunner::new(Config::with_cases(64));
    runner
        .run(&trial_prefix(), |prefix| {
            run_property_trial::<H>(&prefix);
            Ok(())
        })
        .unwrap_or_else(|error| panic!("replay property failed: {error}"));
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

fn revert(world: &str, seq: u64) -> RevertRequest {
    RevertRequest {
        world: world.to_string(),
        seq,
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
        as_of_seq: None,
    }
}

fn recall_with_previous(world: &str, observer: &str, subject: &str, at: &[i64]) -> RecallRequest {
    let mut request = recall_request(world, observer, subject, at);
    request.with_previous = true;
    request
}

fn recall_as_of(world: &str, observer: &str, subject: &str, at: &[i64], seq: u64) -> RecallRequest {
    let mut request = recall_request(world, observer, subject, at);
    request.as_of_seq = Some(seq);
    request
}

fn recall_all_as_of(world: &str, observer: &str, at: &[i64], seq: u64) -> RecallAllRequest {
    let mut request = recall_all_request(world, observer, at);
    request.as_of_seq = Some(seq);
    request
}

fn recall_all_request(world: &str, observer: &str, at: &[i64]) -> RecallAllRequest {
    RecallAllRequest {
        world: world.to_string(),
        observer: observer.to_string(),
        at: position(at),
        as_of_seq: None,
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

#[derive(Clone, Debug)]
enum TrialOp {
    Assert {
        observer: String,
        subject: String,
        key: Option<String>,
        at: Vec<i64>,
        payload: Vec<u8>,
    },
    Invalidate {
        pick: u64,
        at: Vec<i64>,
    },
    Revert {
        pick: u64,
    },
}

fn trial_prefix() -> impl proptest::strategy::Strategy<Value = Vec<TrialOp>> {
    use proptest::prelude::*;

    let observer = prop::sample::select(vec!["rand".to_string(), "egwene".to_string()]);
    let subject = prop::sample::select(vec!["moiraine".to_string(), "lan".to_string()]);
    let key = prop_oneof![
        Just(None),
        Just(Some("trust".to_string())),
        Just(Some("oath".to_string())),
    ];
    let at = prop::collection::vec(-2_i64..=5, 0..=3);
    let payload = prop::collection::vec(any::<u8>(), 0..=8);
    let pick = any::<u64>();
    let op = prop_oneof![
        (observer, subject, key, at.clone(), payload).prop_map(
            |(observer, subject, key, at, payload)| TrialOp::Assert {
                observer,
                subject,
                key,
                at,
                payload,
            }
        ),
        (pick, at).prop_map(|(pick, at)| TrialOp::Invalidate { pick, at }),
        pick.prop_map(|pick| TrialOp::Revert { pick }),
    ];
    prop::collection::vec(op, 0..=24)
}

fn seq_in_head(pick: u64, head: u64) -> u64 {
    pick % head.saturating_add(2)
}

fn store_head(palace: &Palace) -> u64 {
    palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[0]))
        .expect("read log head")
        .as_of_seq
}

fn settle<H, T, F>(
    harness: &H,
    palace: &Palace,
    model: &super::model_check::Model,
    head_before: u64,
    predicted: &Result<T, PalaceError>,
    actual: &Result<T, PalaceError>,
    seq_of: F,
) where
    H: Harness,
    F: Fn(&T) -> u64,
{
    if matches!(actual, Err(PalaceError::StoreUnavailable)) {
        panic!("store returned StoreUnavailable");
    }
    match (predicted, actual) {
        (Ok(expected), Ok(got)) => assert_eq!(seq_of(expected), seq_of(got)),
        (Err(expected), Err(got)) => assert_eq!(expected, got),
        (Ok(_), Err(error)) => panic!("model accepted, store returned {error:?}"),
        (Err(error), Ok(_)) => panic!("model returned {error:?}, store accepted"),
    }
    let head = store_head(palace);
    assert_eq!(head, model.head());
    if actual.is_err() {
        assert_eq!(head, head_before);
    }
    assert_eq!(harness.fact_rows(palace, WORLD), model.facts(WORLD));
}

fn run_property_trial<H: Harness>(prefix: &[TrialOp]) {
    let harness = H::new();
    let palace = harness.open();
    let mut model = super::model_check::Model::new();
    for op in prefix {
        apply_trial_op(&harness, &palace, &mut model, op);
    }
    apply_suffix(&harness, &palace, &mut model);
}

fn apply_trial_op<H: Harness>(
    harness: &H,
    palace: &Palace,
    model: &mut super::model_check::Model,
    op: &TrialOp,
) {
    match op {
        TrialOp::Assert {
            observer,
            subject,
            key,
            at,
            payload,
        } => {
            let request = AssertRequest {
                world: WORLD.to_string(),
                observer: observer.clone(),
                subject: subject.clone(),
                key: key.clone(),
                at: position(at),
                payload: payload.clone(),
            };
            let head_before = model.head();
            let predicted = model.assert(&request);
            let actual = palace.assert(request);
            settle(
                harness,
                palace,
                model,
                head_before,
                &predicted,
                &actual,
                |result| result.seq,
            );
        }
        TrialOp::Invalidate { pick, at } => {
            let fact_id = seq_in_head(*pick, model.head());
            let request = invalidate(WORLD, fact_id, at);
            let head_before = model.head();
            let predicted = model.invalidate(&request);
            let actual = palace.invalidate(request);
            settle(
                harness,
                palace,
                model,
                head_before,
                &predicted,
                &actual,
                |result| result.seq,
            );
        }
        TrialOp::Revert { pick } => {
            let seq = seq_in_head(*pick, model.head());
            let request = revert(WORLD, seq);
            let head_before = model.head();
            let predicted = model.revert(&request);
            let actual = palace.revert(request);
            settle(
                harness,
                palace,
                model,
                head_before,
                &predicted,
                &actual,
                |result| result.seq,
            );
        }
    }
}

fn apply_suffix<H: Harness>(harness: &H, palace: &Palace, model: &mut super::model_check::Model) {
    let request = keyed(WORLD, "rand", "moiraine", "suffix", &[100], b"suffix");
    let head_before = model.head();
    let predicted = model.assert(&request);
    let actual = palace.assert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let asserted = actual.expect("suffix assert");
    assert_eq!(asserted.fact_id, asserted.seq);

    let request = invalidate(WORLD, asserted.fact_id, &[102]);
    let head_before = model.head();
    let predicted = model.invalidate(&request);
    let actual = palace.invalidate(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    actual.expect("suffix invalidate");

    expect_rejected(
        harness,
        palace,
        model,
        PalaceError::InvalidateOutOfRange,
        |model| model.invalidate(&invalidate(WORLD, asserted.fact_id, &[100])),
        |palace| palace.invalidate(invalidate(WORLD, asserted.fact_id, &[100])),
    );
    expect_rejected(
        harness,
        palace,
        model,
        PalaceError::DuplicateStart,
        |model| {
            model.assert(&keyed(
                WORLD,
                "rand",
                "moiraine",
                "suffix",
                &[100],
                b"again",
            ))
        },
        |palace| palace.assert(keyed(WORLD, "rand", "moiraine", "suffix", &[100], b"again")),
    );
    expect_rejected(
        harness,
        palace,
        model,
        PalaceError::RevertTargetMissing,
        |model| model.revert(&revert(WORLD, 0)),
        |palace| palace.revert(revert(WORLD, 0)),
    );

    let request = revert(WORLD, asserted.seq);
    let head_before = model.head();
    let predicted = model.revert(&request);
    let actual = palace.revert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let hidden = actual.expect("revert suffix assert");
    assert!(
        model
            .facts(WORLD)
            .iter()
            .all(|row| row.fact_id != asserted.fact_id)
    );

    expect_rejected(
        harness,
        palace,
        model,
        PalaceError::RevertTargetInactive,
        |model| model.revert(&revert(WORLD, asserted.seq)),
        |palace| palace.revert(revert(WORLD, asserted.seq)),
    );
    expect_rejected(
        harness,
        palace,
        model,
        PalaceError::FactNotFound,
        |model| model.invalidate(&invalidate(WORLD, asserted.fact_id, &[101])),
        |palace| palace.invalidate(invalidate(WORLD, asserted.fact_id, &[101])),
    );

    let request = revert(WORLD, hidden.seq);
    let head_before = model.head();
    let predicted = model.revert(&request);
    let actual = palace.revert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    actual.expect("restore suffix assert");
    let restored = model
        .facts(WORLD)
        .into_iter()
        .find(|row| row.fact_id == asserted.fact_id)
        .expect("restored suffix fact");
    assert_eq!(restored.valid_to, Some(position(&[102])));
    assert_eq!(restored.payload, b"suffix");

    let request = invalidate(WORLD, asserted.fact_id, &[101]);
    let head_before = model.head();
    let predicted = model.invalidate(&request);
    let actual = palace.invalidate(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    actual.expect("invalidate restored suffix");
    let ended = model
        .facts(WORLD)
        .into_iter()
        .find(|row| row.fact_id == asserted.fact_id)
        .expect("ended suffix fact");
    assert_eq!(ended.valid_to, Some(position(&[101])));

    for at in [&[101][..], &[102]] {
        let recall = palace
            .recall(recall_request(WORLD, "rand", "moiraine", at))
            .unwrap();
        assert!(
            recall
                .memories
                .iter()
                .all(|memory| memory.id != asserted.fact_id)
        );
    }
    let at_start = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[100]))
        .unwrap();
    let memory = memory_by_id(&at_start.memories, asserted.fact_id);
    assert_eq!(memory.valid_to, Some(position(&[101])));
    assert_eq!(memory.payload, b"suffix");

    let request = keyed(WORLD, "rand", "moiraine", "conflict", &[1], b"conflict");
    let head_before = model.head();
    let predicted = model.assert(&request);
    let actual = palace.assert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let conflict = actual.expect("conflict assert");

    let request = invalidate(WORLD, conflict.fact_id, &[5]);
    let head_before = model.head();
    let predicted = model.invalidate(&request);
    let actual = palace.invalidate(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let conflict_invalidate = actual.expect("conflict invalidate at 5");
    let ended = model
        .facts(WORLD)
        .into_iter()
        .find(|row| row.fact_id == conflict.fact_id)
        .expect("conflict fact ended at 5");
    assert_eq!(ended.valid_to, Some(position(&[5])));

    let request = revert(WORLD, conflict_invalidate.seq);
    let head_before = model.head();
    let predicted = model.revert(&request);
    let actual = palace.revert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let conflict_restore = actual.expect("revert conflict invalidate");
    let opened = model
        .facts(WORLD)
        .into_iter()
        .find(|row| row.fact_id == conflict.fact_id)
        .expect("conflict fact reopened");
    assert_eq!(opened.valid_to, None);

    let request = invalidate(WORLD, conflict.fact_id, &[7]);
    let head_before = model.head();
    let predicted = model.invalidate(&request);
    let actual = palace.invalidate(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    actual.expect("conflict invalidate at 7");
    let at_six = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[6]))
        .unwrap();
    let memory = memory_by_id(&at_six.memories, conflict.fact_id);
    assert_eq!(memory.valid_to, Some(position(&[7])));

    expect_rejected(
        harness,
        palace,
        model,
        PalaceError::RevertConflict,
        |model| model.revert(&revert(WORLD, conflict_restore.seq)),
        |palace| palace.revert(revert(WORLD, conflict_restore.seq)),
    );
    let at_six = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[6]))
        .unwrap();
    let memory = memory_by_id(&at_six.memories, conflict.fact_id);
    assert_eq!(memory.valid_to, Some(position(&[7])));

    let request = keyed(WORLD, "rand", "moiraine", "conflict-start", &[5], b"first");
    let head_before = model.head();
    let predicted = model.assert(&request);
    let actual = palace.assert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let first_start = actual.expect("conflict-start assert");

    let request = revert(WORLD, first_start.seq);
    let head_before = model.head();
    let predicted = model.revert(&request);
    let actual = palace.revert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let hidden_start = actual.expect("revert conflict-start assert");
    assert!(
        model
            .facts(WORLD)
            .iter()
            .all(|row| row.fact_id != first_start.fact_id)
    );

    let request = keyed(WORLD, "rand", "moiraine", "conflict-start", &[5], b"second");
    let head_before = model.head();
    let predicted = model.assert(&request);
    let actual = palace.assert(request);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |result| result.seq,
    );
    let second_start = actual.expect("second conflict-start assert");

    expect_rejected(
        harness,
        palace,
        model,
        PalaceError::RevertConflict,
        |model| model.revert(&revert(WORLD, hidden_start.seq)),
        |palace| palace.revert(revert(WORLD, hidden_start.seq)),
    );
    let at_five = palace
        .recall(recall_request(WORLD, "rand", "moiraine", &[5]))
        .unwrap();
    let memory = memory_by_id(&at_five.memories, second_start.fact_id);
    assert_eq!(memory.payload, b"second");
    assert_eq!(memory.valid_from, position(&[5]));
}

fn expect_rejected<H, T, P, S>(
    harness: &H,
    palace: &Palace,
    model: &mut super::model_check::Model,
    expected: PalaceError,
    predict: P,
    store: S,
) where
    H: Harness,
    T: std::fmt::Debug,
    P: FnOnce(&mut super::model_check::Model) -> Result<T, PalaceError>,
    S: FnOnce(&Palace) -> Result<T, PalaceError>,
{
    let head_before = model.head();
    let predicted = predict(model);
    let actual = store(palace);
    settle(
        harness,
        palace,
        model,
        head_before,
        &predicted,
        &actual,
        |_| unreachable!("rejected call"),
    );
    assert_eq!(actual.expect_err("rejected call"), expected);
}
