use std::collections::{BTreeMap, HashSet};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use crate::replay::{LogEntry, replay_pair};
use crate::{FactRow, HistoryEntry, Op, PalaceError, Position};

#[derive(Serialize, Deserialize)]
struct TransferDocument {
    version: u32,
    entries: Vec<TransferEntry>,
}

#[derive(Serialize, Deserialize)]
struct TransferEntry {
    seq: u64,
    op: String,
    target_seq: Option<u64>,
    timeline: String,
    observer: String,
    subject: String,
    key: Option<String>,
    at: Vec<i64>,
    payload: String,
    recorded_at: u64,
}

pub(crate) fn encode(entries: &[HistoryEntry]) -> Vec<u8> {
    let mut entries = entries.to_vec();
    entries.sort_by_key(|entry| entry.seq);
    let entries = entries
        .iter()
        .map(|entry| TransferEntry {
            seq: entry.seq,
            op: match entry.op {
                Op::Assert => "assert",
                Op::Invalidate => "invalidate",
                Op::Revert => "revert",
            }
            .into(),
            target_seq: entry.target_seq,
            timeline: entry.timeline.clone(),
            observer: entry.observer.clone(),
            subject: entry.subject.clone(),
            key: entry.key.clone(),
            at: entry.at.as_slice().to_vec(),
            payload: STANDARD.encode(&entry.payload),
            recorded_at: entry.recorded_at,
        })
        .collect();
    serde_json::to_vec(&TransferDocument {
        version: 1,
        entries,
    })
    .expect("transfer document contains only serializable values")
}

pub(crate) fn decode_and_validate(
    document: &[u8],
) -> Result<(Vec<HistoryEntry>, Vec<FactRow>), PalaceError> {
    let parsed: TransferDocument =
        serde_json::from_slice(document).map_err(|_| PalaceError::ImportInvalid)?;
    if parsed.version != 1 {
        return Err(PalaceError::ImportInvalid);
    }

    let mut entries = Vec::with_capacity(parsed.entries.len());
    for entry in parsed.entries {
        let op = match entry.op.as_str() {
            "assert" => Op::Assert,
            "invalidate" => Op::Invalidate,
            "revert" => Op::Revert,
            _ => return Err(PalaceError::ImportInvalid),
        };
        if entry.timeline != "main"
            || entry.observer.is_empty()
            || entry.subject.is_empty()
            || entry.key.as_ref().is_some_and(String::is_empty)
        {
            return Err(PalaceError::ImportInvalid);
        }
        entries.push(HistoryEntry {
            seq: entry.seq,
            op,
            target_seq: entry.target_seq,
            timeline: entry.timeline,
            observer: entry.observer,
            subject: entry.subject,
            key: entry.key,
            at: Position::from_vec(entry.at),
            payload: STANDARD
                .decode(entry.payload)
                .map_err(|_| PalaceError::ImportInvalid)?,
            recorded_at: entry.recorded_at,
        });
    }

    entries.sort_by_key(|entry| entry.seq);
    for (index, entry) in entries.iter().enumerate() {
        if entry.seq != (index as u64) + 1 {
            return Err(PalaceError::ImportInvalid);
        }
    }

    let mut inactive = HashSet::new();
    for entry in &entries {
        if !matches!(entry.op, Op::Invalidate | Op::Revert) {
            continue;
        }
        let target_seq = entry.target_seq.ok_or(PalaceError::ImportInvalid)?;
        if target_seq == 0 || target_seq >= entry.seq {
            return Err(PalaceError::ImportInvalid);
        }
        let target_index =
            usize::try_from(target_seq - 1).map_err(|_| PalaceError::ImportInvalid)?;
        let target = entries
            .get(target_index)
            .ok_or(PalaceError::ImportInvalid)?;
        if (entry.op == Op::Invalidate && target.op != Op::Assert)
            || entry.observer != target.observer
            || entry.subject != target.subject
            || entry.key != target.key
            || (entry.op == Op::Revert && entry.at != target.at)
            || inactive.contains(&target_seq)
        {
            return Err(PalaceError::ImportInvalid);
        }
        if entry.op == Op::Revert {
            let mut seq = target_seq;
            loop {
                if !inactive.insert(seq) {
                    inactive.remove(&seq);
                }
                let index = usize::try_from(seq - 1).map_err(|_| PalaceError::ImportInvalid)?;
                let affected = entries.get(index).ok_or(PalaceError::ImportInvalid)?;
                if affected.op != Op::Revert {
                    break;
                }
                seq = affected.target_seq.ok_or(PalaceError::ImportInvalid)?;
            }
        }
    }

    let mut pairs: BTreeMap<(&str, &str), Vec<LogEntry>> = BTreeMap::new();
    for entry in &entries {
        pairs
            .entry((&entry.observer, &entry.subject))
            .or_default()
            .push(LogEntry {
                seq: entry.seq,
                op: entry.op,
                target_seq: entry.target_seq,
                key: entry.key.clone(),
                at: entry.at.clone(),
                payload: entry.payload.clone(),
            });
    }

    let mut facts = Vec::new();
    for ((observer, subject), log) in pairs {
        for fact in replay_pair(&log).map_err(|_| PalaceError::ImportInvalid)? {
            facts.push(FactRow {
                fact_id: fact.id,
                observer: observer.into(),
                subject: subject.into(),
                key: fact.key,
                timeline: "main".into(),
                payload: fact.payload,
                valid_from: fact.valid_from,
                valid_to: fact.valid_to,
            });
        }
    }
    Ok((entries, facts))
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
    fn decode_rejects_invalidate_of_missing_assert() {
        rejects(vec![
            entry(1, "assert", None),
            entry(2, "invalidate", Some(99)),
        ]);
    }

    #[test]
    fn decode_rejects_invalidate_of_other_pair() {
        let mut invalidation = entry(2, "invalidate", Some(1));
        invalidation["subject"] = json!("lan");
        rejects(vec![entry(1, "assert", None), invalidation]);
    }

    #[test]
    fn decode_rejects_invalidate_with_wrong_key() {
        let mut invalidation = entry(2, "invalidate", Some(1));
        invalidation["key"] = json!("slot");
        rejects(vec![entry(1, "assert", None), invalidation]);
    }

    #[test]
    fn decode_rejects_invalidate_of_non_assert() {
        let mut first_invalidation = entry(2, "invalidate", Some(1));
        first_invalidation["at"] = json!([2]);
        rejects(vec![
            entry(1, "assert", None),
            first_invalidation,
            entry(3, "invalidate", Some(2)),
        ]);
    }

    #[test]
    fn decode_rejects_target_at_or_after_own_seq() {
        rejects(vec![
            entry(1, "assert", None),
            entry(2, "invalidate", Some(2)),
        ]);
        rejects(vec![
            entry(1, "assert", None),
            entry(2, "revert", Some(3)),
            entry(3, "assert", None),
        ]);
    }

    #[test]
    fn decode_rejects_revert_with_wrong_target_fields() {
        let original = entry(1, "assert", None);
        for (field, value) in [
            ("observer", json!("perrin")),
            ("subject", json!("lan")),
            ("key", json!("slot")),
            ("at", json!([2])),
        ] {
            let mut revert = entry(2, "revert", Some(1));
            revert[field] = value;
            rejects(vec![original.clone(), revert]);
        }
    }

    #[test]
    fn decode_rejects_invalidate_after_target_was_reverted() {
        let mut invalidation = entry(3, "invalidate", Some(1));
        invalidation["at"] = json!([2]);
        rejects(vec![
            entry(1, "assert", None),
            entry(2, "revert", Some(1)),
            invalidation,
        ]);
    }

    #[test]
    fn decode_rejects_revert_of_inactive_target() {
        rejects(vec![
            entry(1, "assert", None),
            entry(2, "revert", Some(1)),
            entry(3, "revert", Some(1)),
        ]);
    }

    #[test]
    fn decode_accepts_invalidate_of_later_reverted_assert() {
        let mut invalidation = entry(2, "invalidate", Some(1));
        invalidation["at"] = json!([2]);
        let (entries, facts) = decode_and_validate(&document(vec![
            entry(1, "assert", None),
            invalidation,
            entry(3, "revert", Some(1)),
        ]))
        .unwrap();
        assert_eq!(entries.len(), 3);
        assert!(facts.is_empty());
    }

    #[test]
    fn decode_accepts_revert_of_revert() {
        let (entries, facts) = decode_and_validate(&document(vec![
            entry(1, "assert", None),
            entry(2, "revert", Some(1)),
            entry(3, "revert", Some(2)),
        ]))
        .unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].fact_id, 1);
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
