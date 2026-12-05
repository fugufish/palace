# Workspace and positions
**Status:** Approved
**Feature:** F1 Workspace and positions (#5)
**PRD:** .maestro/docs/prd/2026-12-04-palace-core.md@077be1e9cae6fce360939c598d7527a38e365cac
**User-visible:** no — library and CI only; the PRD says F1 changes no user interface

F1 is the Rust workspace, the position type, the error enum, and the first GitHub Actions workflow. It does not open a store and it does not add a user interface, so this feature has no UX stage and no sign-off sheet.

The PRD section is "F1. Workspace and positions". Q3 fixes the error set. Q5 fixes the Rust floor (1.91, edition 2024). The design at this same commit (`docs/design.md`, unchanged since `5ec0827`) owns the position comparison and the byte layout. The CI placement risk in the PRD is accepted: this feature starts `.github/workflows/ci.yml`, F6 adds Postgres to that job, and F8 appends the Elixir steps.

## Decisions

### Virtual workspace with one member

The root `Cargo.toml` is a virtual manifest. It sets `resolver = "3"` and lists one member, `crates/palace`. There is no `[package]` table at the root and no `default-members` key.

Verified: at commit `077be1e` the repository has no `Cargo.toml`. The Cargo edition guide says a virtual workspace does not infer the resolver from a member's edition, and that `edition = "2024"` implies resolver 3 only for the top-level package. A probe workspace with `resolver = "3"` and member `crates/palace` compiled on Cargo 1.99.

F8 adds `"bindings/elixir/native/palace_nif"` to `members` when that crate exists. F6 may add a workspace test member the same way. Neither path is created in F1. A missing member fails workspace load, so the manifest must not name them yet.

```toml
[workspace]
resolver = "3"
members = [
    "crates/palace",
]
```

Rejected: a root package that also contains the library. The design's repository layout is a workspace whose core crate lives under `crates/palace`, and a root package would become the default target of a bare `cargo test`.
Rejected: `members = ["crates/*"]` or any glob. F6's Postgres test crate, if it is created under `crates/`, must be an intentional member line. A glob would pick it up without that edit, and would not reach the NIF under `bindings/`.
Rejected: omitting `resolver`. On a virtual manifest Cargo warns and falls back to resolver 1 even when a member uses edition 2024.

### Crate manifest, licence files, and empty marker features

`crates/palace` is package `palace`, version `0.1.0`, edition 2024, `rust-version = "1.91"`, `license = "MIT OR Apache-2.0"`. Those three requirement strings are written on the package, not inherited from `workspace.package`. Version `0.1.0` is only a valid Cargo version for an unpublished crate. This version does not publish to crates.io.

`LICENSE-MIT` and `LICENSE-APACHE` stay at the repository root. They are not moved, regenerated, or named from `license-file`. Cargo's SPDX `license` field is the crate's licence field. Setting both `license` and `license-file` is not used.

Features:

```toml
[features]
default = ["sqlite"]
sqlite = []
postgres = []
```

Both feature arrays are empty. F1 has no `[dependencies]` table and no `[dev-dependencies]` table. F2 attaches the SQLite crate under `sqlite`. F6 attaches the Postgres client under `postgres` and is what makes plain `cargo test` run the Postgres cases. Library consumers keep default features `sqlite` only, which is this default list.

Verified on Cargo 1.99: `rust-version = "1.91"` is exposed as `CARGO_PKG_RUST_VERSION=1.91` (not `1.91.0`); `CARGO_PKG_LICENSE` is `MIT OR Apache-2.0`; an empty `sqlite` feature in `default` sets `cfg(feature = "sqlite")`; `postgres` stays off unless requested. The Cargo book defines `CARGO_PKG_RUST_VERSION` as the manifest value.

Canonical package manifest:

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

Rejected: `workspace.package` inheritance for edition, rust-version, and licence. The acceptance text is about the crate, and a later NIF member should not be forced through those keys.
Rejected: adding `rusqlite`, `postgres`, or any other runtime crate in F1. The PRD row does not add a backend, and the tests must pass with `PALACE_TEST_POSTGRES_URL` unset.
Rejected: a `rust-toolchain.toml` that pins 1.91 for every local build. Q5 says newer compilers are expected to work and that CI is what tests the floor.

### Position is a private Vec newtype with derived order

`Position` is a tuple struct whose single field is a private `Vec<i64>`. Order, equality, and hashing are derived. `Vec<i64>` order is lexicographic: the first differing component decides, and a shorter prefix compares less than a longer list. That is the PRD rule, including `[2, 5]` before both `[2, 5, -1]` and `[2, 5, 0]`.

Verified: the Rust docs define `Ord` for `Vec` as lexicographic. A `rustc` 1.99 probe sorted `[2, 4]`, `[2, 5]`, `[2, 5, -1]`, `[2, 5, 0]`, `[2, 6]`, `[3]` into that order, and `[2, 5] < [2, 5, -1]` was true. The negative extra component does not need a custom comparator.

Any `Vec<i64>` is a valid position, including an empty list. Palace does not interpret the integers as a clock, a date, or a chapter scheme. The PRD sets no maximum length, and F1 adds none.

Rejected: a hand-written `Ord` that special-cases prefixes. Derived `Vec` order already matches the PRD, and a second implementation can drift from the byte encoding.
Rejected: a public field. Callers would depend on the tuple layout and could skip the constructors. The field stays private; `as_slice` is the read API.
Rejected: a fixed-length array. Story positions and game ticks have different widths, and the design adds a finer component without a migration.

### Sign-flipped big-endian component encoding

`to_bytes` concatenates one 8-byte big-endian encoding per component. Before the endian conversion, the sign bit is flipped by XOR with `1 << 63` on the `u64` bit pattern. `from_bytes` is the inverse. An empty position encodes to an empty byte string.

```rust
fn encode_component(n: i64) -> [u8; 8] {
    ((n as u64) ^ (1 << 63)).to_be_bytes()
}

fn decode_component(bytes: [u8; 8]) -> i64 {
    (u64::from_be_bytes(bytes) ^ (1 << 63)) as i64
}
```

Each component is a fixed width, so byte lexicographic order (shorter prefix first, which is `Ord` on `Vec<u8>`) equals position order:

- Inside one component, the sign flip maps `i64` order onto unsigned big-endian order. Without the flip, `-1` (`0xFF…`) would sort after every non-negative value.
- Across components, equal prefixes occupy equal byte prefixes.
- A shorter component list is a byte prefix of the longer list exactly when it is a component prefix. There is no separate terminator.

Normative examples, checked by the encoding test:

| Position | Bytes |
| --- | --- |
| `[]` | empty |
| `[i64::MIN]` | `00 00 00 00 00 00 00 00` |
| `[-1]` | `7F FF FF FF FF FF FF FF` |
| `[0]` | `80 00 00 00 00 00 00 00` |
| `[1]` | `80 00 00 00 00 00 00 01` |
| `[i64::MAX]` | `FF FF FF FF FF FF FF FF` |

`[0]` is the PRD's worked example. The others pin the sign flip at the extremes. Verified by executing the XOR on rustc 1.99: `[0]` produced `80 00 00 00 00 00 00 00`.

`from_bytes` returns `Err(PalaceError::InvalidPosition)` when `bytes.len() % 8 != 0`, and it does not return a partial position. Length 0 is valid. Every other multiple of 8 decodes. `from_bytes(to_bytes(p)) == Ok(p)`, and `to_bytes` of a successful decode returns the original bytes. The encoding is a bijection between positions and byte strings whose length is a multiple of 8.

F1 returns a new `Vec<u8>`. No write-into-buffer API.

Rejected: little-endian. The first bytes would not order numerically, so a B-tree on the raw bytes would not match position order.
Rejected: decimal text or a JSON array in the column. The design stores bytes so SQLite `BLOB` and Postgres `bytea` use an ordinary B-tree. Those columns arrive in F2 and F6; F1 only produces the bytes.
Rejected: a length prefix or a terminator byte. Either would make a shorter prefix sort after some longer values and would break the `[2, 5]` before `[2, 5, -1]` rule.

### PalaceError variants carry no data

`PalaceError` is a `#[non_exhaustive]` enum with one unit variant per Q3 name, declared in F1 even though F1 returns only `InvalidPosition`. `code` returns the snake_case token. `Display` and `std::error::Error` are written by hand. `source` stays the default `None`. The crate does not depend on `thiserror`.

Unit variants are enough because Q3 callers match a code, F1 has no schema version or I/O error to attach, and every message is a fixed sentence. `#[non_exhaustive]` keeps downstream matches open. Publishing is out of scope for this version, so a later feature may add fields before any external crate can depend on construction. F8's Elixir `message` is `Display`. `json_unsupported` is not a Rust variant; the binding owns it.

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

`InvalidPosition`'s sentence stays general. The F1 trigger is a bad length; later malformed encodings use the same variant and the same sentence.

Rejected: `thiserror`. The approved approach forbids it, and F1 has no runtime dependencies.
Rejected: variant fields or a `source` error in F1. Nothing in this feature can fill them, and empty fields would still freeze a shape. `StoreUnavailable` is the likely future exception; see Risks.
Rejected: one struct with a string code instead of an enum. Q3 says one variant per rejected case.

### Byte order is checked with a seeded sample, not proptest

The property "byte order equals position order" is a `#[cfg(test)]` function in the crate. It uses only `std`. It compares `Position`'s derived `Ord` with `Ord` on the two `to_bytes` vectors, for every pair in a fixed corpus plus a deterministic sample. It also checks the round trip.

The corpus is `[]`, `[-1]`, `[0]`, `[1]`, `[2, 4]`, `[2, 5]`, `[2, 5, -1]`, `[2, 5, 0]`, `[2, 5, 3]`, `[2, 6]`, `[3]`, `[i64::MIN]`, `[i64::MAX]`, `[i64::MIN, i64::MAX]`, and `[0, i64::MIN]`. The sample is at least 64 further positions from an xorshift64 (or equivalent) with a constant seed, lengths in `0..=5`, and some components forced to `i64::MIN`, `-1`, `0`, `1`, and `i64::MAX`. No clock or OS random source, so the test does not flake.

The sample is a check. The argument that the property holds for every position is the fixed-width sign-flip above, not the sample size.

Rejected: `proptest` as a dev-dependency. The property is a pure total order on a fixed-width encoding, the acceptance examples are small, and F1's manifest stays free of dependencies. Shrinking does not pay for a second crate before a store exists.

### CI is one job on pull requests and on push to main

`.github/workflows/ci.yml` runs one job, named `test`, on `ubuntu-latest`. Triggers are every `pull_request` and `push` to `main`. Steps, in order: `actions/checkout@v7`, `dtolnay/rust-toolchain@1.91`, then `cargo test` with no arguments. The `@1.91` revision is how that action selects the toolchain. There is no `services:` key, no Postgres, no Elixir, no cache, and no `permissions:` block.

`cargo test` is plain. It must not pass `--all-features` or `--features postgres`, or the default-feature assertion would be the wrong build. The crate has no crates.io dependencies, so the test step does not fetch packages. The runner does need network to install Rust 1.91.

Verified: the `dtolnay/rust-toolchain` branch `1.91` exists, and that action's README says the `@rev` selects the toolchain (`@1.89.0` installs 1.89.0). `actions/checkout` v7 is the major the checkout README and that same example use. Checkout v4 targets Node 20, which GitHub removed from hosted runners on 2026-09-23, so v4 is not a usable pin on this date.

F6 extends this same job, inserting steps before `cargo test`. The PRD's F6 criterion starts `compose.yaml` and sets `PALACE_TEST_POSTGRES_URL`. A GitHub Actions `services:` block is also a slot on this job; F1 does not choose which of those F6 uses. F8 appends Elixir 1.18 / OTP 27 and `mix test` after `cargo test`, in that order. One job is what keeps those later commands in one required check.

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

Rejected: a second job, or a matrix, in F1. F6 and F8 add commands to the same run as `cargo test`. A second job would split the required check and could race.
Rejected: `dtolnay/rust-toolchain@stable` or `@master` without a floor. Q5 says CI tests Rust 1.91, while newer compilers remain allowed locally.
Rejected: installing Rust with a hand-written `rustup` shell step. The toolchain action is the usual one-step pin and is what the workflow test looks for.
Rejected: a path filter. Every pull request runs the tests that exist so far.

## Reuse

none — commit `077be1e` has no Rust crate, no workflow, and no position or error type. Tracked product files are `AGENTS.md`, `docs/design.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `.maestro/config.yml`, and the PRD. The two licence files stay where they are. The design is the specification for comparison and encoding, not a library to link.

## Interfaces

Public crate root (`crates/palace/src/lib.rs` re-exports these; modules are `position` and `error`):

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

#[non_exhaustive]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PalaceError { /* twelve unit variants in the table above */ }

impl PalaceError {
    pub fn code(&self) -> &'static str;
}
impl std::fmt::Display for PalaceError;
impl std::error::Error for PalaceError;
```

`From` forwards to the inherent constructors. `from_slice` allocates. Short rustdoc sits on each public item. `#![deny(missing_docs)]` is an F2 criterion and stays off in F1.

Cargo features, as compiled by plain `cargo test`: `sqlite` on, `postgres` off. Enabling `postgres` in F1 changes no code; the feature exists so the manifest already advertises it.

Workflow contract: the YAML in the CI decision is the file `.github/workflows/ci.yml`. The layout test asserts the properties below rather than a byte-for-byte copy, so a trailing newline still passes.

Boundaries. F1 does not implement `assert`, `invalidate`, `revert`, `recall`, `recall_all`, `history`, `export`, `import`, schema SQL, or a storage trait. It does not add `compose.yaml`, `bindings/elixir`, a NIF, or a C API. It does not read payloads. It does not set `PALACE_TEST_POSTGRES_URL`. Migrations: none. There is no store and no on-disk position column yet. New files are the root manifest, the crate manifest, `src/lib.rs`, `src/position.rs`, `src/error.rs`, and `.github/workflows/ci.yml`.

## Data flow

A host builds a `Position` from a `Vec<i64>` or a slice. That value stays in memory. `to_bytes` walks the components in order, encodes each as 8 bytes, and returns a new buffer. `from_bytes` checks the length, then decodes each chunk back into a `Position`. No file, network, or database is touched.

Later features store those bytes in a SQLite `BLOB` or a Postgres `bytea` and compare them with the database's ordinary byte order. F1's obligation ends at the buffer. The integers are not converted to a clock.

Invariants:

- Derived `Ord` on `Position` is `Vec<i64>` lexicographic order, shorter prefix first.
- For every pair of positions, `a.cmp(&b) == a.to_bytes().cmp(&b.to_bytes())`.
- `to_bytes` length is `8 * as_slice().len()`. `[]` encodes to an empty vector. `[0]` encodes to `80 00 00 00 00 00 00 00`.
- `from_bytes` fails if and only if the length is not a multiple of 8, and the error is `PalaceError::InvalidPosition` with `code()` `invalid_position`.
- Encode and decode are inverses on that set of byte strings.
- F1 library code constructs no `PalaceError` variant except `InvalidPosition`. The other variants exist so later features and the NIF share one code list.

Assumption carried from the PRD, not re-decided here: there is no maximum position length. `from_bytes` allocates one `i64` per 8 input bytes the caller already holds.

## Failure handling

`from_bytes` on a bad length returns `Err(PalaceError::InvalidPosition)` and no position. Valid lengths, including 0, return `Ok`. Overflow is not a failure mode: every 8-byte chunk is some `i64`.

The other eleven variants are not produced. Their `Display` text and `code()` values are still fixed, so F2 through F7 can return them without renaming. `Error::source` is `None` for every variant. A rejected decode does not panic.

CI has no retry and no `continue-on-error`. A non-zero `cargo test` fails the job. If the runner cannot install Rust 1.91, the job fails; it does not fall back to stable. F1 does not consult `PALACE_TEST_POSTGRES_URL`. An unset variable is a passing state. A set variable is also a passing state, because no test reads it. F6 is what changes that.

## Risks

- The workflow test reads `.github/workflows/ci.yml`. It does not run GitHub Actions. A green `cargo test` can still sit next to a trigger that GitHub will not fire. The test covers the clauses the PRD names (pull request, Rust 1.91, `cargo test`). The live job is the external confirmation.
- `dtolnay/rust-toolchain@1.91` and `actions/checkout@v7` are moving branch and major tags. A rewritten tag could change the installer. Acceptable for this first workflow. Pinning full SHAs is later hardening, not an F1 requirement.
- `ubuntu-latest` moves. F1 links no C library, so the practical risk is the image rather than Palace. The compiler floor is the pinned piece.
- Rust 1.91 itself was not executed in this session. The probe used rustc and Cargo 1.99. Edition 2024 shipped in 1.85 and resolver 3 in 1.84, so 1.91 should accept both. That remains an assumption until CI runs the floor. Local newer compilers are allowed by Q5.
- Unit variants cannot carry an I/O source. F6's `store_unavailable` may need the connection failure in `Display` or `Error::source`. Adding a field is source-compatible for callers who only match with a wildcard, and `#[non_exhaustive]` already requires that wildcard outside this crate, but it breaks any code that constructs the variant. No publish happens in this version. F6's architecture can add the field before a publish. This HLD does not add it early.
- F6 still has to make plain `cargo test` run the Postgres suite without putting `postgres` in consumers' default features. The PRD suggests a dev-dependency of the crate on itself, or a workspace test member. F1 leaves that choice open on purpose. The seam is the empty `postgres` feature, the default list `["sqlite"]`, and an explicit `members` array.
- No position length cap. A caller can ask `from_bytes` to allocate in proportion to a buffer they already have. A cap would be a product change; the PRD sets none.
- The layout test forbids `services:`, `compose`, `mix test`, `elixir`, `PALACE_TEST_POSTGRES_URL`, `--features`, and `--all-features` in the F1 workflow file. F6 and F8 must update that test in the same change that extends the workflow. The canonical YAML therefore has no comments that mention those words.

## Acceptance tests

Unit tests live in the crate (`#[cfg(test)]` next to `position` and `error`, plus one layout module). They do not need a `tests/` integration crate. Plain `cargo test` at the repository root is the command. It does not need `PALACE_TEST_POSTGRES_URL`.

| Criterion | Test |
| --- | --- |
| Workspace builds `crates/palace`; licence `MIT OR Apache-2.0`; both licence files remain; `rust-version` is `1.91`; edition is 2024; `cargo test` passes without `PALACE_TEST_POSTGRES_URL` | `workspace_matches_f1_floor`. Asserts `CARGO_PKG_NAME`, `CARGO_PKG_LICENSE`, and `CARGO_PKG_RUST_VERSION`; reads the package manifest for `edition = "2024"` and for the absence of `[dependencies]` and `[dev-dependencies]`; reads the workspace manifest for `resolver = "3"` and for quoted strings exactly `3` and `crates/palace`; checks `LICENSE-MIT` and `LICENSE-APACHE` are non-empty files at the repo root (two parents of `CARGO_MANIFEST_DIR`). The test does not read `PALACE_TEST_POSTGRES_URL`. The "tests pass" clause is the exit status of `cargo test` itself. |
| Default features enable `sqlite` and leave `postgres` available but disabled | `default_features_enable_sqlite_only`. Asserts `cfg!(feature = "sqlite")`, `cfg!(not(feature = "postgres"))`, and that the package manifest contains `default = ["sqlite"]`, `sqlite = []`, and `postgres = []`. Meaningful under plain `cargo test`, which is what CI runs. |
| Order of `[2, 5]`, `[2, 5, 3]`, `[2, 6]`, `[2, 4]`, `[3]` is `[2, 4]`, `[2, 5]`, `[2, 5, 3]`, `[2, 6]`, `[3]`, and `[2, 5]` sorts before both `[2, 5, -1]` and `[2, 5, 0]` | `position_order_matches_prefix_rule` |
| `[]`, `[-1]`, `[0]`, `[1]` encode as 8 sign-flipped big-endian bytes per integer, `[0]` is `80 00 00 00 00 00 00 00`, `[]` is empty and sorts first, and byte order matches position order | `position_bytes_are_sign_flipped_big_endian`. Also asserts the normative rows for `[-1]`, `[1]`, `i64::MIN`, and `i64::MAX`, and that `[2, 5]`'s bytes are a prefix of both `[2, 5, -1]` and `[2, 5, 0]`. |
| Decoding the encoding of `[-1, 2, 5]` yields `[-1, 2, 5]` | `position_roundtrip_decodes_minus_one_two_five` |
| A byte length that is not a multiple of 8 decodes as `invalid_position` | `from_bytes_rejects_length_not_multiple_of_eight`. Lengths 1, 7, and 9 return `PalaceError::InvalidPosition` and `code()` `invalid_position`. Lengths 0, 8, and 16 succeed. |
| On a pull request, `.github/workflows/ci.yml` runs `cargo test` on Rust 1.91 and that job passes | `ci_workflow_runs_cargo_test_on_rust_1_91`. Asserts the workflow file contains `pull_request:`, `push:`, `branches: [main]`, `runs-on: ubuntu-latest`, `uses: actions/checkout@v7`, `uses: dtolnay/rust-toolchain@1.91`, and `run: cargo test`, and that it does not contain the forbidden substrings in Risks. The job's green check is GitHub's run of that file, which this test does not execute. |
| Q3 codes, `Display`, and `std::error::Error` | `palace_error_codes_match_q3`. An exhaustive in-crate match maps every variant to the code and `Display` sentence in the table, and a `&PalaceError` coerces to `&dyn std::error::Error`. `src/error.rs` contains the line `#[non_exhaustive]`. |
| Byte order equals position order beyond the examples | `byte_order_equals_position_order`, as specified in the seeded-sample decision. |

## Sequencing

F2 replaces the empty `sqlite` feature with the real SQLite dependency, adds the store, and turns on `#![deny(missing_docs)]` over the items declared here. F6 fills in `postgres`, extends this workflow before `cargo test`, and chooses how plain `cargo test` reaches that feature. F8 adds the NIF member and appends Elixir steps after `cargo test`. None of those crates, files, or services are created in F1.
