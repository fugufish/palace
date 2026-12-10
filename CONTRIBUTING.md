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

`docker compose down` stops the server. `docker compose down -v` also drops per-test schemas left behind by an interrupted run.

## Elixir binding

Install Elixir 1.18+/OTP 27+ and Rust 1.91, then from `bindings/elixir`:

```sh
cd bindings/elixir
mix deps.get
mix test
```

`mix test` builds the `palace_nif` Rustler NIF from source; there is no precompiled NIF or Hex package to fetch. Tests use temporary SQLite files and isolated worlds, so they need no seed data or accounts.

The Postgres Elixir test needs the same Compose database as the Rust suite. `PALACE_PG_PORT` selects the Compose host port; `PALACE_TEST_POSTGRES_URL` must use that same port:

```sh
export PALACE_PG_PORT=55432
docker compose up -d --wait
export PALACE_TEST_POSTGRES_URL="postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT}/palace"
cd bindings/elixir && mix test
```

If `PALACE_TEST_POSTGRES_URL` is unset, the Postgres Elixir test fails on purpose, naming the missing variable. Each Postgres test run uses its own schema and records, so there is nothing to seed or reset between runs; `docker compose down -v` clears state left behind by an interrupted run.

The full suite, Rust and Elixir, is:

```sh
cargo test && (cd bindings/elixir && mix test)
```
