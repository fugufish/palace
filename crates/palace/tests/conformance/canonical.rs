//! Canonical bytes for one recall result.
//!
//! The layout is big-endian and follows the PRD field order. This module is a
//! test helper. It is not part of the library.

use palace::{Fact, Memory, Position, RecallResult};

/// Encodes `result` in the suite's fixed field order.
///
/// Memories and nested facts stay in the order `result` already has.
pub(super) fn encode_recall(result: &RecallResult) -> Vec<u8> {
    let mut out = Vec::new();
    put_string(&mut out, &result.world);
    put_string(&mut out, &result.observer);
    put_string(&mut out, &result.subject);
    put_string(&mut out, &result.timeline);
    put_position(&mut out, &result.at);
    put_u64(&mut out, result.as_of_seq);
    put_u32(
        &mut out,
        u32::try_from(result.memories.len()).expect("memory count"),
    );
    for memory in &result.memories {
        put_memory(&mut out, memory);
    }
    out
}

fn put_memory(out: &mut Vec<u8>, memory: &Memory) {
    put_u64(out, memory.id);
    put_option_string(out, memory.key.as_deref());
    put_bytes(out, &memory.payload);
    put_position(out, &memory.valid_from);
    put_option_position(out, memory.valid_to.as_ref());
    put_option_u64(out, memory.previous);
    match &memory.earlier {
        None => out.push(0x00),
        Some(facts) => {
            out.push(0x01);
            put_u32(out, u32::try_from(facts.len()).expect("earlier count"));
            for fact in facts {
                put_fact(out, fact);
            }
        }
    }
}

fn put_fact(out: &mut Vec<u8>, fact: &Fact) {
    put_u64(out, fact.id);
    put_option_string(out, fact.key.as_deref());
    put_bytes(out, &fact.payload);
    put_position(out, &fact.valid_from);
    put_option_position(out, fact.valid_to.as_ref());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_i64(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_string(out: &mut Vec<u8>, value: &str) {
    put_u32(out, u32::try_from(value.len()).expect("string length"));
    out.extend_from_slice(value.as_bytes());
}

fn put_bytes(out: &mut Vec<u8>, value: &[u8]) {
    put_u32(out, u32::try_from(value.len()).expect("byte length"));
    out.extend_from_slice(value);
}

fn put_position(out: &mut Vec<u8>, position: &Position) {
    let components = position.as_slice();
    put_u32(
        out,
        u32::try_from(components.len()).expect("component count"),
    );
    for component in components {
        put_i64(out, *component);
    }
}

fn put_option_string(out: &mut Vec<u8>, value: Option<&str>) {
    match value {
        None => out.push(0x00),
        Some(text) => {
            out.push(0x01);
            put_string(out, text);
        }
    }
}

fn put_option_position(out: &mut Vec<u8>, value: Option<&Position>) {
    match value {
        None => out.push(0x00),
        Some(position) => {
            out.push(0x01);
            put_position(out, position);
        }
    }
}

fn put_option_u64(out: &mut Vec<u8>, value: Option<u64>) {
    match value {
        None => out.push(0x00),
        Some(value) => {
            out.push(0x01);
            put_u64(out, value);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

mod tests {
    use super::{encode_recall, hex};
    use palace::{Fact, Memory, Position, RecallResult};

    fn fixture(earlier: Option<Vec<Fact>>) -> RecallResult {
        RecallResult {
            world: "w".to_string(),
            observer: "o".to_string(),
            subject: "s".to_string(),
            timeline: "main".to_string(),
            at: Position::from_slice(&[1]),
            as_of_seq: 1,
            memories: vec![Memory {
                id: 1,
                subject: "s".to_string(),
                key: None,
                timeline: "main".to_string(),
                payload: vec![0xff],
                valid_from: Position::from_slice(&[1]),
                valid_to: None,
                previous: None,
                earlier,
            }],
        }
    }

    #[test]
    fn encode_recall_matches_hex_fixture() {
        let encoded = hex(&encode_recall(&fixture(None)));
        assert_eq!(
            encoded,
            "0000000177000000016f0000000173000000046d61696e00000001000000000000000100000000000000010000000100000000000000010000000001ff000000010000000000000001000000"
        );
    }

    #[test]
    fn encode_recall_empty_earlier_differs_from_absent() {
        let absent = hex(&encode_recall(&fixture(None)));
        let empty = hex(&encode_recall(&fixture(Some(Vec::new()))));
        assert!(absent.ends_with("00"));
        assert_eq!(empty, format!("{}0100000000", &absent[..absent.len() - 2]));
    }
}
