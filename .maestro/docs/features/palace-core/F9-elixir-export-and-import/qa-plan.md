# QA Plan: Elixir export and import
**Status:** Approved
**Feature:** F9 Elixir export and import (#13)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@789d927

## Scope

F9 exposes the existing Rust export/import operations through the Elixir binding. The PRD specifies moving a world's memories between backends and preserving recall results. The approved architecture additionally specifies opaque binary pass-through, `head_seq`, invalid-input handling, empty and unknown-world export behavior, historical recall parity, and a README example. F9 changes no user interface; all scenarios are automated and none are user-facing.

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | Export a populated SQLite world and import its binary into an empty SQLite world; import returns `{:ok, _}`. | F9 AC1 | automated | n | `bindings/elixir/test/palace_test.exs` :: SQLite export/import round-trip; `mix test` |
| S2 | Export a populated SQLite world and import it into an empty Postgres world; import returns `{:ok, _}`. | F9 AC1 | automated | n | `bindings/elixir/test/postgres_test.exs` :: SQLite-to-Postgres round-trip (gated by `PALACE_TEST_POSTGRES_URL`); `mix test` |
| S3 | Export a populated Postgres world and import it into an empty SQLite world; import returns `{:ok, _}`. | F9 AC1 | automated | n | `bindings/elixir/test/postgres_test.exs` :: Postgres-to-SQLite round-trip (gated by `PALACE_TEST_POSTGRES_URL`); `mix test` |
| S4 | Export a populated Postgres world and import it into a different empty Postgres world; import returns `{:ok, _}`. | F9 AC1 | automated | n | `bindings/elixir/test/postgres_test.exs` :: Postgres-to-Postgres round-trip (gated by `PALACE_TEST_POSTGRES_URL`); `mix test` |
| S5 | For the same recall arguments before export and after SQLite import, the Elixir recall results are equal. | F9 AC2 | automated | n | `bindings/elixir/test/palace_test.exs` :: recall equality after SQLite import; `mix test` |
| S6 | For the same recall arguments before export and after Postgres-to-SQLite import, the Elixir recall results are equal. | F9 AC2 | automated | n | `bindings/elixir/test/postgres_test.exs` :: recall equality after Postgres-to-SQLite import (gated by `PALACE_TEST_POSTGRES_URL`); `mix test` |
| S7 | Recall results remain equal after import when requests include `as_of_seq` and `with_previous`. | F9 AC2 | automated | n | `bindings/elixir/test/palace_test.exs` :: historical recall equality after import; `mix test` |
| S8 | Successful import returns `%{head_seq: n}` matching the imported log's head, including zero for an empty document. | F9 | automated | n | `bindings/elixir/test/palace_test.exs` :: import head sequence result for populated and empty document; `mix test` |
| S9 | Importing garbage bytes returns `{:error, %{code: :import_invalid}}` and leaves destination state unchanged. | F9 | automated | n | `bindings/elixir/test/palace_test.exs` :: malformed binary import rejection; `mix test` |
| S10 | Importing a non-binary document returns `:import_invalid` with the binary requirement message without raising. | F9 | automated | n | `bindings/elixir/test/palace_test.exs` :: non-binary import rejection; `mix test` |
| S11 | Importing a valid document into a non-empty destination returns `:import_not_empty` and preserves its existing history. | F9 | automated | n | `bindings/elixir/test/palace_test.exs` :: non-empty destination rejection; `mix test` |
| S12 | Exporting an unknown world returns a valid empty document without creating world state; importing an empty document succeeds with `head_seq: 0`. | F9 | automated | n | `bindings/elixir/test/palace_test.exs` :: unknown-world export and empty-document import; `mix test` |
| S13 | The README Elixir binding section demonstrates `Palace.export` and `Palace.import`. | F9 | automated | n | `crates/palace/src/layout.rs` :: README binding assertion updated for export/import example; `cargo test` |

### Seed data and fixtures

No external seed data is needed. Elixir tests create isolated temporary SQLite stores and records using `Palace.TestSupport`. Postgres cases create fresh test worlds/schema state through the existing Postgres test setup. Garbage bytes and empty documents are inline fixtures; populated transfer fixtures use asserts sufficient to exercise recall equality and head sequence.

### Accounts

None.

### Flags and config

Run `cargo test`, then `mix test` from `bindings/elixir`. To run Postgres scenarios, set `PALACE_TEST_POSTGRES_URL=postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-55432}/palace`. Postgres tests follow the existing `PALACE_TEST_POSTGRES_URL` gate.

### Services

Postgres 16 is supplied by the repository Compose configuration. Choose an available `PALACE_PG_PORT` (the example/default is 55432) and use the same port in `PALACE_TEST_POSTGRES_URL`. `maestro ports` reports the Maestro serve port; it does not assign the Postgres port.

### Stubs and reset

No external stubs are needed. Tests use temporary SQLite files and isolated Postgres test worlds. If a run is interrupted and leaves database state behind, reset the test service with `docker compose down -v` before rerunning.

### Setup command

```sh
PALACE_PG_PORT=${PALACE_PG_PORT:-55432} docker compose up -d --wait
```

## Risk areas

- **Backend direction coverage:** SQLite-to-SQLite alone cannot demonstrate cross-backend use. The Postgres-gated suite should exercise SQLite-to-Postgres and Postgres-to-SQLite; Postgres-to-Postgres also verifies a separate destination on the same backend.
- **Opaque binary handling:** Elixir must pass the export bytes through unchanged and avoid JSON decoding or re-encoding. Round-trip fixtures should use the bytes returned directly by `Palace.export`.
- **Recall fidelity:** Equality should compare complete returned results, including historical `as_of_seq` and `with_previous` fields, using identical recall arguments at source and destination.
- **Import error boundary:** Garbage binary input and non-binary terms follow different failure paths. Both must return the documented `import_invalid` error without raising, and invalid imports must leave destination state untouched.
- **Head sequence mapping:** `head_seq` must reflect the native `ImportResult`, including zero when importing an empty document.
- **Postgres availability:** Cross-backend coverage is gated on `PALACE_TEST_POSTGRES_URL`; without a reachable database these scenarios cannot execute locally. Configure the test service and selected host port consistently.
- **Large documents:** The approved architecture leaves document size unbounded and import non-streaming. These scenarios cover normal transfer correctness, not memory limits for unusually large worlds.
