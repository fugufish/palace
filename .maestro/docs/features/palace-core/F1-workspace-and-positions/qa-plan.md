# QA Plan: Workspace and positions
**Status:** Approved
**Feature:** F1 Workspace and positions (#5)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@077be1e

## Scope

Plan covers F1 (Workspace and positions) only. No user interface is changed (PRD: "This sub-feature changes no user interface"; architecture: "User-visible: no"). No scenario is user-facing, so no Sign-off readiness section is included.

Command for all automated scenarios (unless noted): `cargo test` at repository root. No `PALACE_TEST_POSTGRES_URL` is set or required (F1 does not add the Postgres backend).

## Scenarios

| Id | Scenario | Source | Mode | User-facing | Test |
| --- | --- | --- | --- | --- | --- |
| S1 | AC1: Workspace builds `crates/palace`; crate licence is `MIT OR Apache-2.0`; `LICENSE-MIT` and `LICENSE-APACHE` remain at repo root; `rust-version` is `1.91`; edition is 2024; `cargo test` passes without `PALACE_TEST_POSTGRES_URL`. | F1 | automated | n | `crates/palace/src/lib.rs` (or layout test module) :: `workspace_matches_f1_floor` |
| S2 | AC2: Default features enable `sqlite` and leave `postgres` available but disabled (`default = ["sqlite"]`, `sqlite = []`, `postgres = []`; `cfg(feature="sqlite")` true, `cfg(feature="postgres")` false under plain `cargo test`). | F1 | automated | n | `crates/palace/src/lib.rs` (or layout test module) :: `default_features_enable_sqlite_only` |
| S3 | AC3: Positions `[2,5],[2,5,3],[2,6],[2,4],[3]` order as `[2,4],[2,5],[2,5,3],[2,6],[3]`; a shorter prefix sorts first so `[2,5]` sorts before `[2,5,-1]` and before `[2,5,0]`. | F1 | automated | n | `crates/palace/src/position.rs` :: `position_order_matches_prefix_rule` |
| S4 | AC4: Encoding of `[]`, `[-1]`, `[0]`, `[1]` uses 8 sign-flipped big-endian bytes per integer; `[0]` encodes as `80 00 00 00 00 00 00 00`; `[]` encodes as zero bytes and sorts first; byte order matches position order (including normative extremes/prefix cases from architecture). | F1 | automated | n | `crates/palace/src/position.rs` :: `position_bytes_are_sign_flipped_big_endian` |
| S5 | AC5: Decoding the encoding of `[-1, 2, 5]` yields the position `[-1, 2, 5]` (round trip). | F1 | automated | n | `crates/palace/src/position.rs` :: `position_roundtrip_decodes_minus_one_two_five` |
| S6 | AC6: A byte string whose length is not a multiple of 8 returns `Err(PalaceError::InvalidPosition)` with code `invalid_position`; lengths 0, 8, 16 succeed. | F1 | automated | n | `crates/palace/src/position.rs` :: `from_bytes_rejects_length_not_multiple_of_eight` |
| S7 | AC7: `.github/workflows/ci.yml` exists and is configured to run on `pull_request` and on `push` to `main`, uses `actions/checkout@v7` and `dtolnay/rust-toolchain@1.91`, runs `cargo test` (plain), and contains no forbidden F6/F8 substrings (`services:`, `compose`, `mix test`, `elixir`, `PALACE_TEST_POSTGRES_URL`, `--features`, `--all-features`). | F1 | automated | n | `crates/palace/src/` (layout test module) :: `ci_workflow_runs_cargo_test_on_rust_1_91` |
| S8 | AC7: The live GitHub Actions run of `.github/workflows/ci.yml` on the PR executes on Rust 1.91 and the `test` job passes (confirms the workflow actually runs, not just its text). | F1 | manual | n | PR checks on the F1 pull request: verify workflow `ci` / job `test` ran on the PR and completed green (inspects GitHub Actions UI/API, not a local command). |
| S9 | Q3/architecture: `PalaceError` is `#[non_exhaustive]` and has exactly the 12 Q3 unit variants; each `code()` and `Display` matches the Q3 table; `PalaceError` implements `std::error::Error`. | F1 | automated | n | `crates/palace/src/error.rs` :: `palace_error_codes_match_q3` |
| S10 | Architecture extra: for a fixed corpus (including `[]`, negatives, extremes, prefix cases) and a deterministic seeded sample (>=64 positions, lengths 0..=5, forced extremes), byte order equals derived `Position` order for every pair and `from_bytes(to_bytes(p)) == Ok(p)`. | F1 | automated | n | `crates/palace/src/position.rs` :: `byte_order_equals_position_order` |

## Coverage map (criterion -> scenarios)

| Acceptance criterion | Scenarios |
| --- | --- |
| AC1: Workspace builds `crates/palace`; licence `MIT OR Apache-2.0`; both licence files remain; `rust-version` is `1.91`; edition 2024; tests pass without `PALACE_TEST_POSTGRES_URL` | S1 |
| AC2: Default features enable `sqlite` and leave `postgres` available but disabled | S2 |
| AC3: Position ordering per PRD (prefix rule, `[2,5]` before `[2,5,-1]` and `[2,5,0]`) | S3 |
| AC4: Sign-flipped big-endian 8-byte encoding; `[0]` = `80 00 00 00 00 00 00 00`; `[]` empty/sorts first; byte order matches position order | S4, S10 |
| AC5: Decoding encoding of `[-1,2,5]` yields `[-1,2,5]` | S5, S10 |
| AC6: Byte length not multiple of 8 -> `invalid_position` | S6 |
| AC7: PR runs `.github/workflows/ci.yml` on Rust 1.91 and job passes | S7, S8 |
| Extra (architecture): Q3 error codes/Display/Error/non_exhaustive | S9 |
| Extra (architecture): seeded byte-order property / round trip | S10 |

## Risk areas

- **CI text vs live run (S7/S8):** the layout test only inspects `ci.yml` text; it cannot prove GitHub triggers/executes the job. A misnamed trigger or runner issue would only show on the real PR run (S8). Mitigation: require S8 green on the PR before merge.
- **Rust floor not exercised locally:** author session may use a newer toolchain than 1.91. `workspace_matches_f1_floor` asserts manifest metadata, not the compiler binary. Mitigation: S8/CI runs `dtolnay/rust-toolchain@1.91`.
- **Default-feature assertion depends on plain `cargo test`:** running with `--all-features` or `--features postgres` would invert S2's meaning. Mitigation: CI and plan both mandate plain `cargo test` with no feature flags.
- **Position encoding edge cases:** sign-bit flip must hold at `i64::MIN`/`i64::MAX` and for negative components so byte order matches position order. Mitigation: S4 pins normative extremes; S10 samples deterministic seeded cases including extremes.
- **No length cap (accepted):** `from_bytes` allocates proportional to input the caller already holds; PRD sets no max length. Not a correctness bug for F1, but a known assumption.
- **Workflow tag drift:** `actions/checkout@v7` and `dtolnay/rust-toolchain@1.91` are moving refs (accepted in architecture). A retag could break CI later; not an F1 correctness defect but a supply-chain/maintenance risk.
- **Error shape frozen for future variants:** `PalaceError` variants carry no data (`#[non_exhaustive]` unit variants). F6 may need to attach source detail for `store_unavailable`; adding fields later is source-compatible for wildcard matches but breaking for constructors (noted in architecture). QA should confirm S9 locks the Q3 contract only.

## Notes

- No sign-off readiness section: no scenario is user-facing (`User-visible: no`).
- S8 is manual/observational (PR checks) because local `cargo test` cannot execute GitHub Actions.
- All other scenarios are automated and map to named tests from the approved architecture.
