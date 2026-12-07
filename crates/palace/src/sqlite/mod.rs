/// Schema creation and version checks.
mod schema;

use std::sync::Mutex;

use rusqlite::Connection;

use crate::error::PalaceError;
use crate::model::{
    AssertRequest, AssertResult, HistoryRequest, HistoryResult, RecallAllRequest, RecallAllResult,
    RecallRequest, RecallResult,
};
use crate::palace::{Backend, Palace};

#[allow(dead_code)]
struct SqliteBackend(Mutex<Connection>);

/// Current-state query executed by `recall` for one subject.
pub(crate) const RECALL_QUERY: &str = "SELECT fact_id, key, timeline, payload, valid_from, valid_to \
     FROM facts WHERE world = ? AND timeline = 'main' AND observer = ? AND subject = ? \
     AND valid_from <= ? AND (valid_to IS NULL OR valid_to > ?) ORDER BY valid_from, fact_id";

/// Maps a SQLite failure to [`PalaceError::StoreUnavailable`].
#[allow(dead_code)]
fn map(_err: rusqlite::Error) -> PalaceError {
    todo!()
}

/// Opens the SQLite file at `path` and returns a store handle.
pub(crate) fn open(_path: &std::path::Path) -> Result<Palace, PalaceError> {
    todo!()
}

impl Backend for SqliteBackend {
    fn assert(&self, _request: &AssertRequest) -> Result<AssertResult, PalaceError> {
        todo!()
    }

    fn recall(&self, _request: &RecallRequest) -> Result<RecallResult, PalaceError> {
        todo!()
    }

    fn recall_all(&self, _request: &RecallAllRequest) -> Result<RecallAllResult, PalaceError> {
        todo!()
    }

    fn history(&self, _request: &HistoryRequest) -> Result<HistoryResult, PalaceError> {
        todo!()
    }

    fn worlds_rows(&self, _world: &str) -> Result<i64, PalaceError> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::RECALL_QUERY;
    use crate::{AssertRequest, Palace, Position, RecallRequest, RecallResult};

    fn recall_at(palace: &Palace, at: &[i64]) -> RecallResult {
        palace
            .recall(RecallRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                at: Position::from_slice(at),
            })
            .unwrap()
    }

    #[test]
    fn recall_respects_half_open_valid_to() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        palace
            .assert(AssertRequest {
                world: "wheel-of-time".to_string(),
                observer: "rand".to_string(),
                subject: "moiraine".to_string(),
                key: None,
                at: Position::from_slice(&[1]),
                payload: b"held".to_vec(),
            })
            .unwrap();

        let valid_to = Position::from_slice(&[5]);
        let conn = rusqlite::Connection::open(&path).unwrap();
        let updated = conn
            .execute(
                "UPDATE facts SET valid_to = ?1 WHERE world = ?2 AND fact_id = 1",
                rusqlite::params![valid_to.to_bytes(), "wheel-of-time"],
            )
            .unwrap();
        assert_eq!(updated, 1);
        drop(conn);

        let held = recall_at(&palace, &[4]);
        assert_eq!(held.memories.len(), 1);
        assert_eq!(held.memories[0].id, 1);
        assert_eq!(held.memories[0].payload, b"held");
        assert_eq!(held.memories[0].valid_from, Position::from_slice(&[1]));
        assert_eq!(held.memories[0].valid_to, Some(valid_to));
        assert!(recall_at(&palace, &[5]).memories.is_empty());
        assert!(recall_at(&palace, &[6]).memories.is_empty());
    }

    #[test]
    fn current_state_recall_uses_facts_lookup_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite3");
        let palace = Palace::open_sqlite(&path).unwrap();
        for seq in 1_i64..=1000 {
            palace
                .assert(AssertRequest {
                    world: "wheel-of-time".to_string(),
                    observer: "rand".to_string(),
                    subject: "moiraine".to_string(),
                    key: None,
                    at: Position::from_slice(&[seq]),
                    payload: vec![1, 2, 3],
                })
                .unwrap();
        }

        let recalled = recall_at(&palace, &[1000]);
        assert_eq!(recalled.memories.len(), 1000);
        for (index, memory) in recalled.memories.iter().enumerate() {
            let seq = index as i64 + 1;
            assert_eq!(memory.id, seq as u64);
            assert_eq!(memory.valid_from, Position::from_slice(&[seq]));
        }

        let conn = rusqlite::Connection::open(&path).unwrap();
        let mut stmt = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {RECALL_QUERY}"))
            .unwrap();
        let at = Position::from_slice(&[1000]).to_bytes();
        let mut rows = stmt
            .query(rusqlite::params![
                "wheel-of-time",
                "rand",
                "moiraine",
                at.clone(),
                at,
            ])
            .unwrap();
        let mut plan = String::new();
        while let Some(row) = rows.next().unwrap() {
            let detail: String = row.get(3).unwrap();
            plan.push_str(&detail);
            plan.push('\n');
        }
        assert!(
            plan.contains("facts_lookup"),
            "plan should name facts_lookup: {plan}"
        );
        assert!(plan.contains("facts"), "plan should read facts: {plan}");
        assert!(!plan.contains("log"), "plan should not read log: {plan}");
    }
}
