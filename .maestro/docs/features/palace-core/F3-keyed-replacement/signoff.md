# Sign-off: F3 Keyed replacement
**Feature:** F3 Keyed replacement (#7)
**Readiness:** Unverified

| Id | Scenario | Mode | User-facing | QA | User | Note |
|---|---|---|---|---|---|---|
| S1 | Asserting into a keyed slot between a held fact and a later fact ends the held range at `at`, ends the new range at the later start, leaves the later fact unchanged, and produces no overlap. | automated | n | Pass |  |  |
| S2 | Asserting before the only fact creates a `[5, 9)` range, leaves the `[9]` fact held at 9, and recall at 5 returns only the new fact. | automated | n | Pass |  |  |
| S3 | A keyed assert at an existing `valid_from` returns `duplicate_start` without changing the log head or existing fact; a later distinct start succeeds. | automated | n | Pass |  |  |
| S4 | Current recall sets each keyed memory's `previous` to the nearest fact in that slot with an earlier `valid_from`, or null when none exists; unkeyed memories retain null. | automated | n | Pass |  |  |
| S5 | Concurrent asserts through two handles into the same world both succeed and every assert is stored. | automated | n | Pass |  |  |
| S6 | Concurrent successful asserts produce contiguous sequence numbers beginning at 1. | automated | n | Pass |  |  |
| S7 | Each concurrent assert's fact id equals its sequence number, and recall exposes the same ids. | automated | n | Pass |  |  |
| S8 | The F2 and F3 conformance cases pass against SQLite under the repository test command. | automated | n | Pass |  |  |
| S9 | Replacement and abutment follow lexicographic position ordering, including negative components and prefix positions. | automated | n | Pass |  |  |
| S10 | Concurrent asserts of the same slot at the same start yield one success and one `duplicate_start`, without advancing the log beyond the winner. | automated | n | Pass |  |  |
| S11 | A fresh SQLite open and a version-1 store reach schema version 2 with the slot-start index; the version-1 fact row survives migration. | automated | n | Pass |  |  |
| S12 | The partial unique index rejects duplicate keyed starts for one slot while allowing two unkeyed rows at the same `valid_from`. | automated | n | Pass |  |  |
| S13 | Keyed replacement does not close or hide overlapping unkeyed facts, and unkeyed recall still returns the original payload and fields. | automated | n | Pass |  |  |
