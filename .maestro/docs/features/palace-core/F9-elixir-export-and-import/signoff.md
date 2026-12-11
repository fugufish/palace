# Sign-off: F9 Elixir export and import
**Feature:** F9 Elixir export and import (#13)
**Readiness:** Verified
**Readiness note:** Host evidence at HEAD: cargo test suites 96, 119, and 2 passed; Mix Postgres suite 25 passed twice. Local reruns were blocked by read-only target, missing Hex/Rustler, and Docker socket access. No user-facing scenarios.

| Id | Scenario | Mode | User-facing | QA | User | Note |
|---|---|---|---|---|---|---|
| S1 | Export a populated SQLite world and import its binary into an empty SQLite world; import returns `{:ok, _}`. | automated | n | Pass |  |  |
| S2 | Export a populated SQLite world and import it into an empty Postgres world; import returns `{:ok, _}`. | automated | n | Pass |  |  |
| S3 | Export a populated Postgres world and import it into an empty SQLite world; import returns `{:ok, _}`. | automated | n | Pass |  |  |
| S4 | Export a populated Postgres world and import it into a different empty Postgres world; import returns `{:ok, _}`. | automated | n | Pass |  |  |
| S5 | For the same recall arguments before export and after SQLite import, the Elixir recall results are equal. | automated | n | Pass |  |  |
| S6 | For the same recall arguments before export and after Postgres-to-SQLite import, the Elixir recall results are equal. | automated | n | Pass |  |  |
| S7 | Recall results remain equal after import when requests include `as_of_seq` and `with_previous`. | automated | n | Pass |  |  |
| S8 | Successful import returns `%{head_seq: n}` matching the imported log's head, including zero for an empty document. | automated | n | Pass |  |  |
| S9 | Importing garbage bytes returns `{:error, %{code: :import_invalid}}` and leaves destination state unchanged. | automated | n | Pass |  |  |
| S10 | Importing a non-binary document returns `:import_invalid` with the binary requirement message without raising. | automated | n | Pass |  |  |
| S11 | Importing a valid document into a non-empty destination returns `:import_not_empty` and preserves its existing history. | automated | n | Pass |  |  |
| S12 | Exporting an unknown world returns a valid empty document without creating world state; importing an empty document succeeds with `head_seq: 0`. | automated | n | Pass |  |  |
| S13 | The README Elixir binding section demonstrates `Palace.export` and `Palace.import`. | automated | n | Pass |  |  |
