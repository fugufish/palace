# Plan: Workspace and positions
**Status:** Approved
**Feature:** F1 Workspace and positions (#5)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@077be1e

## Global constraints

Normative sources: PRD section "F1. Workspace and positions" at `077be1e`, `architecture.md` at `3206494` (Approved), and `qa-plan.md` at `5d5865a` (Approved). The design at `docs/design.md` (unchanged since `5ec0827`) owns position comparison and the byte layout; the architecture records how F1 implements that. Where this plan names a string, a manifest field, or the workflow file, those architecture tables and the workflow block below are exact.

F1 is a Rust library crate plus one GitHub Actions workflow. It changes no user interface (`User-visible: no`). There is no UX document and no sign-off sheet. No scenario is user-facing.

No setup assets, seeding, or accounts are needed. There is no service, no database, and no user-facing flow. Do not create a seed script, a fixture database, a Compose file, `.maestro/signoff/` credentials, or `PALACE_TEST_POSTGRES_URL`. An unset variable and a set variable are both passing states, because no F1 test reads that variable.

Constraints that apply to every task:

- The root `Cargo.toml` is a virtual workspace. It has no `[package]` table and no `default-members` key. `resolver = "3"`. The only member is `crates/palace`. Do not name `bindings/elixir/native/palace_nif` or any other member.
- `crates/palace` is package `palace`, version `0.1.0`, edition 2024, `rust-version = "1.91"`, `license = "MIT OR Apache-2.0"`, `description = "Temporal memory graph"`. Those strings are written on the package, not inherited from `workspace.package`. `CARGO_PKG_RUST_VERSION` is `1.91` (not `1.91.0`). `CARGO_PKG_LICENSE` is `MIT OR Apache-2.0`. `CARGO_PKG_NAME` is `palace`.
- The crate has no runtime dependencies and no dev-dependencies. There is no `[dependencies]` table and no `[dev-dependencies]` table. Do not add `rusqlite`, `postgres`, `thiserror`, `proptest`, or any other crate.
- Features, with empty arrays: `default = ["sqlite"]`, `sqlite = []`, `postgres = []`. Plain `cargo test` enables `sqlite` and leaves `postgres` off.
- `LICENSE-MIT` and `LICENSE-APACHE` stay at the repository root, non-empty, and are not moved or regenerated. There is no `license-file` key.
- There is no `rust-toolchain.toml`. Local compilers newer than 1.91 are allowed. CI is what runs the 1.91 floor.
- The verification command is plain `cargo test` at the repository root. It passes without `PALACE_TEST_POSTGRES_URL`. Do not pass `--features`, `--all-features`, or `--features postgres`.
- `#![deny(missing_docs)]` stays off in F1. After wave 2, no public item is undocumented, so F2 can enable `#![deny(missing_docs)]` without editing F1's documentation. Tests live in the crate under `#[cfg(test)]`. There is no `tests/` integration crate. Tests use only `std` and this crate.
- F1 does not implement `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `export`, `import`, schema SQL, or a storage trait. Library code constructs no `PalaceError` variant except `InvalidPosition`.
- S8 (the live GitHub Actions run) is manual. No task automates it. It is verified at PR time: workflow `ci`, job `test`, green on the F1 pull request.

Workspace manifest (final in Task 1):

```toml
[workspace]
resolver = "3"
members = [
    "crates/palace",
]
```

Package manifest (final in Task 2; Task 1 writes only the three lines that let the crate load, shown in that task):

```toml
[package]
name = "palace"
version = "0.1.0"
edition = "2024"
rust-version = "1.91"
license = "MIT OR Apache-2.0"
description = "Temporal memory graph"

[features]
default = ["sqlite"]
sqlite = []
postgres = []
```

Public API (`crates/palace/src/lib.rs` re-exports `Position` and `PalaceError`; modules are `position` and `error`):

```rust
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Position(/* private Vec<i64> */);

impl Position {
    pub fn from_vec(components: Vec<i64>) -> Self;
    pub fn from_slice(components: &[i64]) -> Self;
    pub fn as_slice(&self) -> &[i64];
    pub fn to_bytes(&self) -> Vec<u8>;
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PalaceError>;
}

impl From<Vec<i64>> for Position;
impl From<&[i64]> for Position;
```

`From` forwards to the inherent constructors. `from_slice` allocates. Any `Vec<i64>` is a valid position, including empty. There is no maximum length. Derived `Ord` is `Vec<i64>` lexicographic order: the first differing component decides, and a shorter prefix compares less.

`to_bytes` concatenates one 8-byte big-endian encoding per component. Before the endian conversion, the sign bit is flipped by XOR with `1 << 63` on the `u64` bit pattern. `from_bytes` is the inverse. An empty position encodes to an empty byte string. F1 returns a new `Vec<u8>`.

```rust
fn encode_component(n: i64) -> [u8; 8] {
    ((n as u64) ^ (1 << 63)).to_be_bytes()
}

fn decode_component(bytes: [u8; 8]) -> i64 {
    (u64::from_be_bytes(bytes) ^ (1 << 63)) as i64
}
```

Normative bytes:

| Position | Bytes |
| --- | --- |
| `[]` | empty |
| `[i64::MIN]` | `00 00 00 00 00 00 00 00` |
| `[-1]` | `7F FF FF FF FF FF FF FF` |
| `[0]` | `80 00 00 00 00 00 00 00` |
| `[1]` | `80 00 00 00 00 00 00 01` |
| `[i64::MAX]` | `FF FF FF FF FF FF FF FF` |

`from_bytes` returns `Err(PalaceError::InvalidPosition)` when `bytes.len() % 8 != 0`, and it does not return a partial position. Length 0 is valid. Every other multiple of 8 decodes. `from_bytes(to_bytes(p)) == Ok(p)`. `to_bytes` length is `8 * as_slice().len()`. For every pair of positions, `a.cmp(&b) == a.to_bytes().cmp(&b.to_bytes())`. `[0]` encodes as the eight bytes above. `[2, 5]` sorts before both `[2, 5, -1]` and `[2, 5, 0]`, and its bytes are a prefix of both.

`PalaceError` is `#[non_exhaustive]`, `Clone`, `Copy`, `Debug`, `Eq`, `PartialEq`, with one unit variant per row. `code` returns the snake_case token. `Display` and `std::error::Error` are written by hand. `Error::source` stays the default `None`. `src/error.rs` contains the line `#[non_exhaustive]`.

| Variant | `code()` | `Display` |
| --- | --- | --- |
| `SchemaTooNew` | `schema_too_new` | `schema is newer than this library` |
| `EmptyArgument` | `empty_argument` | `argument is empty` |
| `InvalidPosition` | `invalid_position` | `position encoding is invalid` |
| `DuplicateStart` | `duplicate_start` | `keyed fact already starts at this position` |
| `FactNotFound` | `fact_not_found` | `fact was not found` |
| `InvalidateOutOfRange` | `invalidate_out_of_range` | `invalidate position is outside the held range` |
| `RevertTargetMissing` | `revert_target_missing` | `revert target is missing` |
| `RevertTargetInactive` | `revert_target_inactive` | `revert target is inactive` |
| `SeqOutOfRange` | `seq_out_of_range` | `sequence is past the log head` |
| `ImportInvalid` | `import_invalid` | `import document is invalid` |
| `ImportNotEmpty` | `import_not_empty` | `import destination is not empty` |
| `StoreUnavailable` | `store_unavailable` | `store is unavailable` |

Declare the variants in that order. `InvalidPosition`'s sentence stays the general sentence in the table.

Workflow file `.github/workflows/ci.yml`, written verbatim by Task 3 (a trailing newline is fine; the layout test checks the clauses, not a byte-for-byte copy). No comments. The file must not contain `services:`, `compose`, `mix test`, `elixir`, `PALACE_TEST_POSTGRES_URL`, `--features`, or `--all-features`.

```yaml
name: ci

on:
  pull_request:
  push:
    branches: [main]

jobs:
  test:
    name: test
    runs-on: ubuntu-latest
    steps:
      - name: checkout
        uses: actions/checkout@v7
      - name: rust
        uses: dtolnay/rust-toolchain@1.91
      - name: cargo test
        run: cargo test
```

One job, named `test`, on `ubuntu-latest`. Triggers are every `pull_request` and `push` to `main`. Steps in that order. `cargo test` has no arguments. No `permissions:` block, no cache, no Postgres, no Elixir.

Seeded order check (S10), std only. Corpus, in addition to at least 64 further positions: `[]`, `[-1]`, `[0]`, `[1]`, `[2, 4]`, `[2, 5]`, `[2, 5, -1]`, `[2, 5, 0]`, `[2, 5, 3]`, `[2, 6]`, `[3]`, `[i64::MIN]`, `[i64::MAX]`, `[i64::MIN, i64::MAX]`, `[0, i64::MIN]`. Sampler pinned here (the architecture allows an xorshift64 or equivalent; this is that equivalent): state starts at `0xF1A7_C0DE_5EED`; each step is `x ^= x << 13; x ^= x >> 7; x ^= x << 17`. For each of the 64 positions, length is the next value mod 6 (`0..=5`). Component `i` across the sample (a single running index) is the next `u64` cast to `i64`, except when `i % 5 == 0`, where it is the next of `[i64::MIN, -1, 0, 1, i64::MAX]` in that cycle. Forced-override slots (`i % 5 == 0`) do not consume an xorshift step. No clock and no OS random source. For every position in the corpus and the sample, `from_bytes(to_bytes(p)) == Ok(p)`. For every pair, byte `Ord` equals `Position` `Ord`.

Repo paths in layout tests: `CARGO_MANIFEST_DIR` is `crates/palace`. The repo root is two parents up. The layout tests read files. They do not spawn `cargo test` and they do not read `PALACE_TEST_POSTGRES_URL`. The "tests pass" clause of AC1 is the exit status of `cargo test` itself.

Automated scenario names (QA plan):

| Id | Test |
| --- | --- |
| S1 | `layout::workspace_matches_f1_floor` |
| S2 | `layout::default_features_enable_sqlite_only` |
| S3 | `position::position_order_matches_prefix_rule` |
| S4 | `position::position_bytes_are_sign_flipped_big_endian` |
| S5 | `position::position_roundtrip_decodes_minus_one_two_five` |
| S6 | `position::from_bytes_rejects_length_not_multiple_of_eight` |
| S7 | `layout::ci_workflow_runs_cargo_test_on_rust_1_91` |
| S9 | `error::palace_error_codes_match_q3` |
| S10 | `position::byte_order_equals_position_order` |

S8 has no test function.

## Waves

Wave 1 is Task 1 alone. It writes the nine failing tests and the scaffold that lets them compile. Wave 2 is Task 2 and Task 3. They both depend only on Task 1, they do not depend on each other, and their file lists are disjoint, so they may run in parallel. Task 2 makes S1, S2, S3, S4, S5, S6, S9, and S10 pass. Task 3 makes S7 pass by adding the workflow file. After both land, plain `cargo test` at the repo root exits 0 without `PALACE_TEST_POSTGRES_URL`. S8 stays a PR check and is not a wave.

Tier is `pool` for every task. The change is a dependency-free library and one workflow file; it does not need a named tier.

### Task 1. Write failing tests and the compile scaffold
**Role:** dev
**Tier:** pool
**Wave:** 1
**Depends on:** none
**Files:** Cargo.toml, Cargo.lock, crates/palace/Cargo.toml, crates/palace/src/lib.rs, crates/palace/src/layout.rs, crates/palace/src/position.rs, crates/palace/src/error.rs
**Covers:** S1, S2, S3, S4, S5, S6, S7, S9, S10

Write the nine automated tests named above, against the API and the exact strings in Global constraints. Leave `.github/workflows/ci.yml` absent. Leave `rust-toolchain.toml` absent. Do not add a dependency. If `cargo test` generates `Cargo.lock`, keep that generated file and keep it free of third-party packages. Do not hand-write a lockfile with packages.

Scaffold, enough to compile and not enough to pass:

- Root `Cargo.toml` is the final workspace manifest from Global constraints.
- `crates/palace/Cargo.toml` is only:

```toml
[package]
name = "palace"
version = "0.1.0"
edition = "2024"
```

  No `license`, no `rust-version`, no `description`, no `[features]`, no dependency tables.
- `lib.rs` starts with a crate-level `//!` rustdoc comment, declares `pub mod error;` and `pub mod position;` with a doc comment on each public module, re-exports `PalaceError` and `Position`, and declares `#[cfg(test)] mod layout;`.
- `layout.rs` holds S1, S2, and S7.
- `position.rs` and `error.rs` hold the stubs below and their tests (S3, S4, S5, S6, S10 in `position.rs`; S9 in `error.rs`).

Stub behaviour, so each test compiles and fails on an assertion:

- `Position` stores a private `Vec<i64>`. `from_vec`, `from_slice`, `From`, and `as_slice` preserve the components. Do not derive `Ord` or `PartialOrd`. Implement them in reverse lexicographic order so S3 fails. `to_bytes` returns an empty `Vec<u8>`. `from_bytes` returns `Ok` of an empty position for every input, including lengths that are not multiples of 8.
- `PalaceError` has all twelve unit variants, in the table order, with the line `#[non_exhaustive]`, and implements `std::error::Error`. `code` returns `""`. `Display` writes an empty string.

Assertions each test must make:

- S1 `workspace_matches_f1_floor`: `CARGO_PKG_NAME` is `palace`, `CARGO_PKG_LICENSE` is `MIT OR Apache-2.0`, `CARGO_PKG_RUST_VERSION` is `1.91`. The package manifest text contains `edition = "2024"` and does not contain `[dependencies]` or `[dev-dependencies]`. The workspace manifest text contains `resolver = "3"` and the quoted strings `3` and `crates/palace`. `LICENSE-MIT` and `LICENSE-APACHE` are non-empty files at the repo root. The test does not read `PALACE_TEST_POSTGRES_URL`.
- S2 `default_features_enable_sqlite_only`: `cfg!(feature = "sqlite")` is true, `cfg!(not(feature = "postgres"))` is true, and the package manifest contains `default = ["sqlite"]`, `sqlite = []`, and `postgres = []`.
- S3 `position_order_matches_prefix_rule`: sorting `[2, 5]`, `[2, 5, 3]`, `[2, 6]`, `[2, 4]`, `[3]` yields `[2, 4]`, `[2, 5]`, `[2, 5, 3]`, `[2, 6]`, `[3]`, and `[2, 5]` is less than both `[2, 5, -1]` and `[2, 5, 0]`.
- S4 `position_bytes_are_sign_flipped_big_endian`: the normative byte rows for `[]`, `[-1]`, `[0]`, `[1]`, `[i64::MIN]`, and `[i64::MAX]`. `[]` sorts first. `[2, 5]`'s bytes are a prefix of both `[2, 5, -1]` and `[2, 5, 0]`.
- S5 `position_roundtrip_decodes_minus_one_two_five`: `from_bytes` of `to_bytes` of `[-1, 2, 5]` is `Ok([-1, 2, 5])`.
- S6 `from_bytes_rejects_length_not_multiple_of_eight`: lengths 1, 7, and 9 return `Err(PalaceError::InvalidPosition)` whose `code()` is `invalid_position`. Lengths 0, 8, and 16 return `Ok`.
- S7 `ci_workflow_runs_cargo_test_on_rust_1_91`: the workflow file contains `pull_request:`, `push:`, `branches: [main]`, `runs-on: ubuntu-latest`, `uses: actions/checkout@v7`, `uses: dtolnay/rust-toolchain@1.91`, and `run: cargo test`, and it does not contain any forbidden substring listed in Global constraints. A missing file fails this assertion; a panic while reading it (for example, `read_to_string(...).unwrap()` or `expect`) is an acceptable failure mode.
- S9 `palace_error_codes_match_q3`: an exhaustive in-crate match maps every variant to the `code()` token and the `Display` sentence in the table. `&PalaceError` coerces to `&dyn std::error::Error`. The source of `error.rs` contains the line `#[non_exhaustive]`.
- S10 `byte_order_equals_position_order`: the corpus, the seeded sample, the round trip, and the pairwise byte-order rule from Global constraints.

Done when `cargo test` at the repo root compiles, runs these nine tests, and each of them fails. The failure is an assertion about missing behaviour, not a compile error or a missing module. Exit status is non-zero. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 2. Implement Position, PalaceError, and the package manifest
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** crates/palace/Cargo.toml, crates/palace/src/position.rs, crates/palace/src/error.rs
**Covers:** S1, S2, S3, S4, S5, S6, S9, S10

Replace the Task 1 stubs so the covered tests pass. Keep the Task 1 tests and their assertions. Do not edit `Cargo.toml`, `Cargo.lock`, `lib.rs`, `layout.rs`, or `.github/workflows/ci.yml`. A still-failing S7 belongs to Task 3.

Write the package manifest as the canonical block in Global constraints. Edition stays `2024`. Version stays `0.1.0`. Add `rust-version`, `license`, `description`, and the empty `[features]` table. Still no `[dependencies]` and no `[dev-dependencies]`.

`Position`: private `Vec<i64>`, derives `Clone`, `Debug`, `Eq`, `PartialEq`, `Ord`, `PartialOrd`, and `Hash`. Delete the reverse comparator. Constructors and `From` keep storing the components. `as_slice` returns them. `to_bytes` and `from_bytes` use `encode_component` and `decode_component` from Global constraints. `from_bytes` returns `Err(PalaceError::InvalidPosition)` only when the length is not a multiple of 8, and otherwise the full position. One-line rustdoc on `Position`, each inherent method, and each `From` impl (`From<Vec<i64>>` and `From<&[i64]>`).

`PalaceError`: keep the twelve unit variants, the line `#[non_exhaustive]`, and the derives from Global constraints. `code` and `Display` return the table's exact tokens and sentences. Implement `std::error::Error` with the default `source` of `None`. One-line rustdoc on the enum, every public variant, and `code`. Do not add `thiserror`. Do not give the variants fields. Library code still constructs only `InvalidPosition`.

`#![deny(missing_docs)]` stays off. Do not add `rust-toolchain.toml`.

Done when S1, S2, S3, S4, S5, S6, S9, and S10 pass under plain `cargo test` at the repo root. S7 may still fail because the workflow file is absent. Do not set `PALACE_TEST_POSTGRES_URL` and do not pass feature flags.

### Task 3. Add the Rust 1.91 pull-request workflow
**Role:** dev
**Tier:** pool
**Wave:** 2
**Depends on:** 1
**Files:** .github/workflows/ci.yml
**Covers:** S7

Create `.github/workflows/ci.yml` as the YAML block in Global constraints, verbatim, with no comments and no extra keys. That is the whole task. Do not edit Rust sources, manifests, the lockfile, or the licence files. Do not add `rust-toolchain.toml`, a `services:` block, Postgres, Elixir, a cache, or a `permissions:` block.

The layout test already asserts the trigger clauses, `actions/checkout@v7`, `dtolnay/rust-toolchain@1.91`, plain `run: cargo test`, and the absence of the forbidden substrings. Do not weaken that test. This task does not run GitHub Actions. S8 remains the PR-time check that the live job `test` goes green on Rust 1.91.

Done when `cargo test ci_workflow_runs_cargo_test_on_rust_1_91` passes. Other failing tests belong to Task 2 while that task is still in flight. Once Task 2 and Task 3 are both done, plain `cargo test` at the repo root exits 0 without `PALACE_TEST_POSTGRES_URL`.
