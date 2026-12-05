# Sign-off: F1 Workspace and positions
**Feature:** F1 Workspace and positions (#5)
**Readiness:** Unverified

| Id | Scenario | Mode | User-facing | QA | User | Note |
|---|---|---|---|---|---|---|
| S1 | AC1: Workspace builds `crates/palace`; crate licence is `MIT OR Apache-2.0`; `LICENSE-MIT` and `LICENSE-APACHE` remain at repo root; `rust-version` is `1.91`; edition is 2024; `cargo test` passes without `PALACE_TEST_POSTGRES_URL`. | automated | n | Pass |  |  |
| S2 | AC2: Default features enable `sqlite` and leave `postgres` available but disabled (`default = ["sqlite"]`, `sqlite = []`, `postgres = []`; `cfg(feature="sqlite")` true, `cfg(feature="postgres")` false under plain `cargo test`). | automated | n | Pass |  |  |
| S3 | AC3: Positions `[2,5],[2,5,3],[2,6],[2,4],[3]` order as `[2,4],[2,5],[2,5,3],[2,6],[3]`; a shorter prefix sorts first so `[2,5]` sorts before `[2,5,-1]` and before `[2,5,0]`. | automated | n | Pass |  |  |
| S4 | AC4: Encoding of `[]`, `[-1]`, `[0]`, `[1]` uses 8 sign-flipped big-endian bytes per integer; `[0]` encodes as `80 00 00 00 00 00 00 00`; `[]` encodes as zero bytes and sorts first; byte order matches position order (including normative extremes/prefix cases from architecture). | automated | n | Pass |  |  |
| S5 | AC5: Decoding the encoding of `[-1, 2, 5]` yields the position `[-1, 2, 5]` (round trip). | automated | n | Pass |  |  |
| S6 | AC6: A byte string whose length is not a multiple of 8 returns `Err(PalaceError::InvalidPosition)` with code `invalid_position`; lengths 0, 8, 16 succeed. | automated | n | Pass |  |  |
| S7 | AC7: `.github/workflows/ci.yml` exists and is configured to run on `pull_request` and on `push` to `main`, uses `actions/checkout@v7` and `dtolnay/rust-toolchain@1.91`, runs `cargo test` (plain), and contains no forbidden F6/F8 substrings (`services:`, `compose`, `mix test`, `elixir`, `PALACE_TEST_POSTGRES_URL`, `--features`, `--all-features`). | automated | n | Pass |  |  |
| S8 | AC7: The live GitHub Actions run of `.github/workflows/ci.yml` on the PR executes on Rust 1.91 and the `test` job passes (confirms the workflow actually runs, not just its text). | manual | n | Unverified |  | Verified by the PR's ci / test check; live PR check was not available during this run. |
| S9 | Q3/architecture: `PalaceError` is `#[non_exhaustive]` and has exactly the 12 Q3 unit variants; each `code()` and `Display` matches the Q3 table; `PalaceError` implements `std::error::Error`. | automated | n | Pass |  |  |
| S10 | Architecture extra: for a fixed corpus (including `[]`, negatives, extremes, prefix cases) and a deterministic seeded sample (>=64 positions, lengths 0..=5, forced extremes), byte order equals derived `Position` order for every pair and `from_bytes(to_bytes(p)) == Ok(p)`. | automated | n | Pass |  |  |
