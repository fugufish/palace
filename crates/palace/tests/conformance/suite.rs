macro_rules! conformance_suite {
    ($harness:ty) => {
        #[test]
        fn export_contains_every_entry_in_seq_order() {
            cases::export_contains_every_entry_in_seq_order::<$harness>();
        }
        #[test]
        fn export_then_import_preserves_recall_and_history() {
            cases::export_then_import_preserves_recall_and_history::<$harness>();
        }
        #[test]
        fn import_rejects_invalid_documents() {
            cases::import_rejects_invalid_documents::<$harness>();
        }
        #[test]
        fn import_out_of_order_entries_replays_in_seq_order() {
            cases::import_out_of_order_entries_replays_in_seq_order::<$harness>();
        }
        #[test]
        fn import_into_non_empty_world_is_not_empty() {
            cases::import_into_non_empty_world_is_not_empty::<$harness>();
        }
        #[test]
        fn import_then_assert_continues_seq() {
            cases::import_then_assert_continues_seq::<$harness>();
        }
        #[test]
        fn export_empty_world_is_valid_empty_document() {
            cases::export_empty_world_is_valid_empty_document::<$harness>();
        }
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
        #[test]
        fn keyed_assert_closes_held_and_abuts_later() {
            cases::keyed_assert_closes_held_and_abuts_later::<$harness>();
        }
        #[test]
        fn keyed_assert_before_only_fact() {
            cases::keyed_assert_before_only_fact::<$harness>();
        }
        #[test]
        fn keyed_duplicate_start_leaves_log_unchanged() {
            cases::keyed_duplicate_start_leaves_log_unchanged::<$harness>();
        }
        #[test]
        fn keyed_recall_previous_is_nearest_earlier_start() {
            cases::keyed_recall_previous_is_nearest_earlier_start::<$harness>();
        }
        #[test]
        fn keyed_replacement_follows_position_order() {
            cases::keyed_replacement_follows_position_order::<$harness>();
        }
        #[test]
        fn concurrent_asserts_both_succeed() {
            cases::concurrent_asserts_both_succeed::<$harness>();
        }
        #[test]
        fn concurrent_asserts_seqs_are_contiguous() {
            cases::concurrent_asserts_seqs_are_contiguous::<$harness>();
        }
        #[test]
        fn concurrent_asserts_fact_id_equals_seq() {
            cases::concurrent_asserts_fact_id_equals_seq::<$harness>();
        }
        #[test]
        fn concurrent_same_slot_start_returns_duplicate_start() {
            cases::concurrent_same_slot_start_returns_duplicate_start::<$harness>();
        }
        #[test]
        fn invalidate_open_fact_ends_range_and_appends_history() {
            cases::invalidate_open_fact_ends_range_and_appends_history::<$harness>();
        }
        #[test]
        fn invalidate_shortens_end_and_keeps_both_entries() {
            cases::invalidate_shortens_end_and_keeps_both_entries::<$harness>();
        }
        #[test]
        fn invalidate_out_of_range_leaves_log_unchanged() {
            cases::invalidate_out_of_range_leaves_log_unchanged::<$harness>();
        }
        #[test]
        fn invalidate_non_assert_leaves_log_unchanged() {
            cases::invalidate_non_assert_leaves_log_unchanged::<$harness>();
        }
        #[test]
        fn recall_with_previous_earlier_is_nearest_first() {
            cases::recall_with_previous_earlier_is_nearest_first::<$harness>();
        }
        #[test]
        fn recall_with_previous_crosses_gap() {
            cases::recall_with_previous_crosses_gap::<$harness>();
        }
        #[test]
        fn recall_with_previous_unkeyed_earlier_is_empty() {
            cases::recall_with_previous_unkeyed_earlier_is_empty::<$harness>();
        }
        #[test]
        fn recall_with_previous_hides_later_starts() {
            cases::recall_with_previous_hides_later_starts::<$harness>();
        }
        #[test]
        fn recall_without_with_previous_omits_earlier() {
            cases::recall_without_with_previous_omits_earlier::<$harness>();
        }
        #[test]
        fn invalidate_follows_position_order() {
            cases::invalidate_follows_position_order::<$harness>();
        }
        #[test]
        fn revert_assert_hides_fact_and_keeps_history() {
            cases::revert_assert_hides_fact_and_keeps_history::<$harness>();
        }
        #[test]
        fn revert_of_revert_restores_assert() {
            cases::revert_of_revert_restores_assert::<$harness>();
        }
        #[test]
        fn revert_missing_target_leaves_log_unchanged() {
            cases::revert_missing_target_leaves_log_unchanged::<$harness>();
        }
        #[test]
        fn revert_inactive_target_leaves_log_unchanged() {
            cases::revert_inactive_target_leaves_log_unchanged::<$harness>();
        }
        #[test]
        fn invalidate_reverted_fact_is_fact_not_found() {
            cases::invalidate_reverted_fact_is_fact_not_found::<$harness>();
        }
        #[test]
        fn revert_assert_keeps_later_invalidate_in_history() {
            cases::revert_assert_keeps_later_invalidate_in_history::<$harness>();
        }
        #[test]
        fn revert_of_revert_reapplies_invalidate() {
            cases::revert_of_revert_reapplies_invalidate::<$harness>();
        }
        #[test]
        fn revert_invalidate_restores_open_range() {
            cases::revert_invalidate_restores_open_range::<$harness>();
        }
        #[test]
        fn revert_of_revert_of_invalidate_reapplies_invalidate() {
            cases::revert_of_revert_of_invalidate_reapplies_invalidate::<$harness>();
        }
        #[test]
        fn revert_keyed_later_start_drops_abutment() {
            cases::revert_keyed_later_start_drops_abutment::<$harness>();
        }
        #[test]
        fn revert_keyed_rebuild_recomputes_abutment() {
            cases::revert_keyed_rebuild_recomputes_abutment::<$harness>();
        }
        #[test]
        fn revert_of_revert_conflicting_invalidate_is_revert_conflict() {
            cases::revert_of_revert_conflicting_invalidate_is_revert_conflict::<$harness>();
        }
        #[test]
        fn revert_of_revert_duplicate_keyed_start_is_revert_conflict() {
            cases::revert_of_revert_duplicate_keyed_start_is_revert_conflict::<$harness>();
        }
        #[test]
        fn recall_as_of_ignores_later_writes_and_reverts() {
            cases::recall_as_of_ignores_later_writes_and_reverts::<$harness>();
        }
        #[test]
        fn recall_as_of_zero_is_empty() {
            cases::recall_as_of_zero_is_empty::<$harness>();
        }
        #[test]
        fn recall_as_of_past_head_is_seq_out_of_range() {
            cases::recall_as_of_past_head_is_seq_out_of_range::<$harness>();
        }
        #[test]
        fn recall_as_of_canonical_bytes_match_after_later_writes() {
            cases::recall_as_of_canonical_bytes_match_after_later_writes::<$harness>();
        }
        #[test]
        fn current_recall_sees_facts_payload_historical_sees_log() {
            cases::current_recall_sees_facts_payload_historical_sees_log::<$harness>();
        }
        #[test]
        fn restored_fact_invalidate_ends_range() {
            cases::restored_fact_invalidate_ends_range::<$harness>();
        }
        #[test]
        fn replay_matches_facts_property() {
            cases::replay_matches_facts_property::<$harness>();
        }
    };
}

pub(crate) use conformance_suite;
