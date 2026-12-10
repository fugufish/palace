# Contributing

## Tests

Install Rust 1.91 or newer and Docker, then from the repository root:

```sh
docker compose up -d --wait
export PALACE_TEST_POSTGRES_URL="postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace"
cargo test
```

`compose.yaml` starts Postgres 16 with user, password, and database all `palace`. Docker is the only external dependency besides Rust.

If port 5432 is already in use, pick a free port before starting Compose and use the same port in the URL:

```sh
export PALACE_PG_PORT=5433
docker compose up -d --wait
export PALACE_TEST_POSTGRES_URL="postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT:-5432}/palace"
```

The Postgres tests create and drop their own schemas, so there is nothing to seed or reset between runs. Plain `cargo test` is enough: the `postgres` feature is already compiled into the test build, so do not pass `--features`.

If `PALACE_TEST_POSTGRES_URL` is unset or empty, those tests panic naming it, and `cargo test` exits non-zero.

For benchmark QA, run `scripts/qa/f10-recall-bench.sh [--allow-skip-s1]` with the Compose Postgres above. If 5432 is taken, set `PALACE_PG_PORT` to a free port and use `postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT}/palace` as `PALACE_TEST_POSTGRES_URL`. The URL host must be `localhost` or `127.0.0.1`; schema checks use host `psql` on `PATH` or `docker compose exec -T postgres psql -U palace -d palace`. The optional flag allows S1 to be skipped when the URL is unset.

`docker compose down` stops the server. `docker compose down -v` also drops per-test schemas left behind by an interrupted run.
