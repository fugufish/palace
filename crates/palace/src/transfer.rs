use crate::{FactRow, HistoryEntry, PalaceError};

pub(crate) fn encode(_entries: &[HistoryEntry]) -> Vec<u8> {
    unimplemented!()
}

pub(crate) fn decode_and_validate(
    _document: &[u8],
) -> Result<(Vec<HistoryEntry>, Vec<FactRow>), PalaceError> {
    Err(PalaceError::StoreUnavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Op, Position};
    use serde_json::{Value, json};

    fn entry(seq: u64, op: &str, target_seq: Option<u64>) -> Value {
        json!({
            "seq": seq, "op": op, "target_seq": target_seq, "timeline": "main",
            "observer": "rand", "subject": "moiraine", "key": null,
            "at": [1], "payload": "cA==", "recorded_at": 1700000000123_u64
        })
    }

    fn document(entries: Vec<Value>) -> Vec<u8> {
        serde_json::to_vec(&json!({"version": 1, "entries": entries})).unwrap()
    }

    fn rejects(entries: Vec<Value>) {
        assert_eq!(
            decode_and_validate(&document(entries)),
            Err(PalaceError::ImportInvalid)
        );
    }

    #[test]
    fn encode_produces_the_documented_shape() {
        let entries = vec![HistoryEntry {
            seq: 1,
            op: Op::Assert,
            target_seq: None,
            timeline: "main".into(),
            observer: "rand".into(),
            subject: "moiraine".into(),
            key: Some("slot".into()),
            at: Position::from_vec(vec![-1, 2]),
            payload: vec![0, 255],
            recorded_at: 1700000000123,
        }];
        let value: Value = serde_json::from_slice(&encode(&entries)).unwrap();
        assert_eq!(value["version"], 1);
        assert!(value.get("world").is_none() && value.get("facts").is_none());
        let item = &value["entries"][0];
        assert_eq!(value["entries"].as_array().unwrap().len(), 1);
        assert_eq!(
            item,
            &json!({
                "seq": 1, "op": "assert", "target_seq": null, "timeline": "main",
                "observer": "rand", "subject": "moiraine", "key": "slot",
                "at": [-1, 2], "payload": "AP8=", "recorded_at": 1700000000123_u64
            })
        );
    }

    #[test]
    fn decode_rejects_non_main_timeline() {
        let mut bad = entry(1, "assert", None);
        bad["timeline"] = json!("branch");
        rejects(vec![bad]);
    }

    #[test]
    fn decode_rejects_seq_gap() {
        rejects(vec![entry(1, "assert", None), entry(3, "assert", None)]);
    }

    #[test]
    fn decode_rejects_duplicate_seq() {
        rejects(vec![entry(1, "assert", None), entry(1, "assert", None)]);
    }

    #[test]
    fn decode_rejects_version() {
        assert_eq!(
            decode_and_validate(br#"{"version":2,"entries":[]}"#),
            Err(PalaceError::ImportInvalid)
        );
    }

    #[test]
    fn decode_rejects_malformed_json() {
        assert_eq!(
            decode_and_validate(br#"{"version":1,"entries":["#),
            Err(PalaceError::ImportInvalid)
        );
    }

    #[test]
    fn decode_rejects_unreplayable_log() {
        for invalid in [
            vec![entry(1, "revert", Some(99))],
            vec![entry(1, "revert", None)],
            vec![
                entry(1, "assert", None),
                entry(2, "revert", Some(3)),
                entry(3, "assert", None),
            ],
            {
                let mut first = entry(1, "assert", None);
                first["key"] = json!("slot");
                let mut second = entry(2, "assert", None);
                second["key"] = json!("slot");
                vec![first, second]
            },
            vec![entry(1, "assert", None), {
                let mut bad = entry(2, "invalidate", Some(1));
                bad["at"] = json!([0]);
                bad
            }],
        ] {
            rejects(invalid);
        }
    }

    #[test]
    fn decode_sorts_entries_by_seq() {
        let (entries, facts) = decode_and_validate(&document(vec![
            entry(2, "assert", None),
            entry(1, "assert", None),
        ]))
        .unwrap();
        assert_eq!(
            entries.iter().map(|entry| entry.seq).collect::<Vec<_>>(),
            vec![1, 2]
        );
        let mut ids = facts.iter().map(|fact| fact.fact_id).collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, vec![1, 2]);
    }
}
