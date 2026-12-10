# Sign-off: F10 Recall benchmark
**Feature:** F10 Recall benchmark (#14)
**Readiness:** Unverified

| Id | Scenario | Mode | User-facing | QA | User | Note |
|---|---|---|---|---|---|---|
| S1 | The developer command seeds one world, observer, and subject with 10,000 keyed facts (`k0`–`k9999`), `valid_from` `[0]`, and an 8-byte payload in SQLite and Postgres; it recalls current state at `[0]` with `as_of_seq` omitted, returns 10,000 memories from each indexed facts lookup, prints each count and elapsed time, exits 0, and leaves no benchmark schema behind. | automated | n | Pass |  |  |
| S2 | With `PALACE_TEST_POSTGRES_URL` unset (and separately empty), the example exits non-zero before database or benchmark work and stderr names `PALACE_TEST_POSTGRES_URL`. | automated | n | Pass |  |  |
| S3 | The pull-request workflow does not require or fail on recall duration; CI remains unchanged for this developer-only benchmark and the existing layout guard and project suite pass. | automated | n | Pass |  |  |
