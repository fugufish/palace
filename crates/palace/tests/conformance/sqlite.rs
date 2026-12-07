use super::cases;

struct Sqlite {
    dir: tempfile::TempDir,
}

impl cases::Harness for Sqlite {
    fn new() -> Self {
        Sqlite {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn open(&self) -> palace::Palace {
        palace::Palace::open_sqlite(self.dir.path().join("store.sqlite3")).unwrap()
    }

    fn worlds_rows(&self, palace: &palace::Palace, world: &str) -> i64 {
        palace.probe_worlds_rows(world).unwrap()
    }
}

macro_rules! conformance_suite {
    ($harness:ty) => {
        #[test]
        fn reopen_is_idempotent() {
            cases::reopen_is_idempotent::<$harness>();
        }
        #[test]
        fn assert_seq_and_fact_id_match() {
            cases::assert_seq_and_fact_id_match::<$harness>();
        }
        #[test]
        fn empty_world_recall_is_empty() {
            cases::empty_world_recall_is_empty::<$harness>();
        }
        #[test]
        fn empty_world_recall_all_is_empty() {
            cases::empty_world_recall_all_is_empty::<$harness>();
        }
        #[test]
        fn empty_world_history_is_empty() {
            cases::empty_world_history_is_empty::<$harness>();
        }
        #[test]
        fn assert_rejects_empty_identifiers() {
            cases::assert_rejects_empty_identifiers::<$harness>();
        }
        #[test]
        fn assert_rejects_empty_key() {
            cases::assert_rejects_empty_key::<$harness>();
        }
        #[test]
        fn recall_returns_exact_payload_and_unkeyed_fields() {
            cases::recall_returns_exact_payload_and_unkeyed_fields::<$harness>();
        }
        #[test]
        fn recall_orders_by_valid_from_then_id() {
            cases::recall_orders_by_valid_from_then_id::<$harness>();
        }
        #[test]
        fn recall_without_as_of_seq_uses_head() {
            cases::recall_without_as_of_seq_uses_head::<$harness>();
        }
        #[test]
        fn recall_all_orders_by_subject_then_valid_from_then_id() {
            cases::recall_all_orders_by_subject_then_valid_from_then_id::<$harness>();
        }
        #[test]
        fn history_includes_all_fields_in_seq_order() {
            cases::history_includes_all_fields_in_seq_order::<$harness>();
        }
    };
}

conformance_suite!(Sqlite);
