# Sign-off: F4 Invalidate and earlier memories
**Feature:** F4 Invalidate and earlier memories (#8)
**Readiness:** Verified

No user-facing scenarios are defined in the QA plan; readiness verification is not applicable.

| Id | Scenario | Mode | User-facing | QA | User | Note |
|---|---|---|---|---|---|---|
| S1 | Invalidating an open fact at a later position ends its half-open range, preserves the assert and appends the invalidate history entry, and returns the new seq. | automated | n | Pass |  |  |
| S2 | Invalidating an already ended fact strictly inside its held range shortens `valid_to` while preserving both invalidate entries. | automated | n | Pass |  |  |
| S3 | An invalidate at or outside either held-range boundary returns `invalidate_out_of_range` and leaves the log head and fact unchanged. | automated | n | Pass |  |  |
| S4 | A missing id, another world's fact id, or a non-assert seq returns `fact_not_found` without advancing the relevant world's log. | automated | n | Pass |  |  |
| S5 | For keyed starts `[1]`, `[3]`, `[5]`, recall at `[5]` with `with_previous` returns the `[3]` id as `previous` and earlier fact values `[3]`, `[1]` nearest-first without nested chains. | automated | n | Pass |  |  |
| S6 | A keyed fact invalidated at `[3]` remains the previous and earlier fact for a later `[5]` start across the `[3, 5]` gap. | automated | n | Pass |  |  |
| S7 | Unkeyed recalled memories have `previous: None` and, when requested, `earlier: Some(empty)`. | automated | n | Pass |  |  |
| S8 | A fact starting after the query position appears neither in recalled memories nor in any earlier list. | automated | n | Pass |  |  |
| S9 | Recall without `with_previous` retains the nearest `previous` link and omits `earlier`; `recall_all` also returns `earlier: None`. | automated | n | Pass |  |  |
| S10 | F2, F3, and F4 conformance cases all pass on SQLite under the repository test command. | automated | n | Pass |  |  |
| S11 | Invalidate range planning distinguishes a missing target from an invalid range, accepts open and still-held ended ranges, and follows position ordering including negative and prefix components. | automated | n | Pass |  |  |
| S12 | Earlier-chain construction orders nearest-first, excludes the held fact and starts after `at`, and retains ended facts across gaps. | automated | n | Pass |  |  |
| S13 | Position byte ordering agrees between Rust range validation, stored `valid_to`, and recall at boundary positions. | automated | n | Pass |  |  |
