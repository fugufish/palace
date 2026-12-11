#!/usr/bin/env bash
#
# F10 recall benchmark QA script (palace-core/F10-recall-benchmark).
#
# Covers:
#   S1 - with PALACE_TEST_POSTGRES_URL set, the example seeds 10,000 keyed
#        facts (k0-k9999) into SQLite and Postgres, recalls current state,
#        prints one labeled line per backend, exits 0, and leaves no
#        palace_recall_bench_* schema behind.
#   S2 - with PALACE_TEST_POSTGRES_URL unset, and separately empty, the
#        example exits non-zero before doing any work and stderr names
#        PALACE_TEST_POSTGRES_URL.
#   S3 - .github/workflows/ci.yml has no recall_bench reference and no
#        f10-recall-bench reference: this benchmark is not a required,
#        duration-gated CI job.
#
# Usage:
#   scripts/qa/f10-recall-bench.sh [--allow-skip-s1]
#
#   --allow-skip-s1   Exit 0 when PALACE_TEST_POSTGRES_URL is unset instead
#                      of treating the skipped S1 as a failure. Without this
#                      flag, an unset URL makes the script fail clearly
#                      ("S1 not run") so a passing run can't be vacuous.
#
# Requirements:
#   - Rust 1.91, run from anywhere inside the repository checkout.
#   - A local Postgres 16 started from the root compose.yaml, e.g.
#       PALACE_PG_PORT=<free-host-port> docker compose up -d --wait
#   - PALACE_TEST_POSTGRES_URL set to that database, with host exactly
#     "localhost" or "127.0.0.1", e.g.
#       postgres://palace:palace@127.0.0.1:${PALACE_PG_PORT}/palace
#   - Either host "psql" on PATH, or a working
#       docker compose exec -T postgres psql -U palace -d palace
#     against the compose service named "postgres", to inspect schemas.
#
# Output line format (S1), one per backend, defined here for Task 2 to match:
#   <backend> facts=10000 elapsed=<duration>
# where <backend> is "sqlite" or "postgres" and <duration> is any
# human-readable elapsed time token (no unit or precision is mandated, and
# no timing threshold is ever checked).
#
# This script is idempotent: it creates no lasting fixtures, and a failed
# or killed run should leave nothing behind beyond what a forced kill of the
# example itself might leave (a leaked palace_recall_bench_* schema, which
# this script detects and fails on).

set -euo pipefail

ALLOW_SKIP_S1=0
for arg in "$@"; do
  case "$arg" in
    --allow-skip-s1)
      ALLOW_SKIP_S1=1
      ;;
    *)
      echo "usage: $0 [--allow-skip-s1]" >&2
      exit 1
      ;;
  esac
done

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" >/dev/null 2>&1 && pwd)"
cd "${SCRIPT_DIR}/../.."

STDOUT_FILE="$(mktemp)"
STDERR_FILE="$(mktemp)"
BEFORE_SCHEMAS_FILE="$(mktemp)"
AFTER_SCHEMAS_FILE="$(mktemp)"

cleanup() {
  rm -f "${STDOUT_FILE}" "${STDERR_FILE}" "${BEFORE_SCHEMAS_FILE}" "${AFTER_SCHEMAS_FILE}"
}
trap cleanup EXIT

EXAMPLE_BIN="target/release/examples/recall_bench"

echo "== S3: CI has no recall_bench job =="
if grep -qE 'recall_bench|f10-recall-bench' .github/workflows/ci.yml; then
  echo "FAIL: .github/workflows/ci.yml references recall_bench or f10-recall-bench" >&2
  exit 1
fi
echo "PASS: ci.yml has no recall_bench reference"

echo "== compile check: cargo check --example recall_bench --features postgres =="
cargo check --example recall_bench --features postgres

echo "== building release example =="
cargo build --release --example recall_bench --features postgres

echo "== S2: PALACE_TEST_POSTGRES_URL unset =="
set +e
env -u PALACE_TEST_POSTGRES_URL "${EXAMPLE_BIN}" >"${STDOUT_FILE}" 2>"${STDERR_FILE}"
status=$?
set -e
if [ "${status}" -eq 0 ]; then
  echo "FAIL: example exited 0 with PALACE_TEST_POSTGRES_URL unset" >&2
  exit 1
fi
if ! grep -q "PALACE_TEST_POSTGRES_URL" "${STDERR_FILE}"; then
  echo "FAIL: stderr does not name PALACE_TEST_POSTGRES_URL (unset case)" >&2
  cat "${STDERR_FILE}" >&2
  exit 1
fi
echo "PASS: unset PALACE_TEST_POSTGRES_URL exits non-zero (${status}) and names the variable"

echo "== S2: PALACE_TEST_POSTGRES_URL empty =="
set +e
PALACE_TEST_POSTGRES_URL="" "${EXAMPLE_BIN}" >"${STDOUT_FILE}" 2>"${STDERR_FILE}"
status=$?
set -e
if [ "${status}" -eq 0 ]; then
  echo "FAIL: example exited 0 with PALACE_TEST_POSTGRES_URL empty" >&2
  exit 1
fi
if ! grep -q "PALACE_TEST_POSTGRES_URL" "${STDERR_FILE}"; then
  echo "FAIL: stderr does not name PALACE_TEST_POSTGRES_URL (empty case)" >&2
  cat "${STDERR_FILE}" >&2
  exit 1
fi
echo "PASS: empty PALACE_TEST_POSTGRES_URL exits non-zero (${status}) and names the variable"

echo "== S1: full run against PALACE_TEST_POSTGRES_URL =="
if [ -z "${PALACE_TEST_POSTGRES_URL:-}" ]; then
  echo "SKIP S1: PALACE_TEST_POSTGRES_URL is not set"
  if [ "${ALLOW_SKIP_S1}" -eq 1 ]; then
    echo "S1 skipped with --allow-skip-s1; exiting 0"
    exit 0
  fi
  echo "FAIL: S1 not run (set PALACE_TEST_POSTGRES_URL or pass --allow-skip-s1)" >&2
  exit 1
fi

# Extract the host from postgres://[user[:pass]@]host[:port]/db[?...] and
# require exactly localhost or 127.0.0.1; reject Unix-socket forms (an empty
# host or a host= query parameter), bracketed IPv6 hosts, and anything else
# that doesn't parse as a URL host.
case "${PALACE_TEST_POSTGRES_URL}" in
  *://*) ;;
  *)
    echo "FAIL: PALACE_TEST_POSTGRES_URL is not a valid URL (missing scheme)" >&2
    exit 1
    ;;
esac
pg_url_scheme="${PALACE_TEST_POSTGRES_URL%%://*}"
if [ "${pg_url_scheme}" != "postgres" ] && [ "${pg_url_scheme}" != "postgresql" ]; then
  echo "FAIL: PALACE_TEST_POSTGRES_URL scheme must be postgres or postgresql, got '${pg_url_scheme}'" >&2
  exit 1
fi
case "${PALACE_TEST_POSTGRES_URL}" in
  *'?host='*|*'&host='*)
    echo "FAIL: PALACE_TEST_POSTGRES_URL specifies a Unix-socket host= query parameter" >&2
    exit 1
    ;;
esac
pg_url_rest="${PALACE_TEST_POSTGRES_URL#*://}"
pg_url_authority="${pg_url_rest%%[/?]*}"
pg_url_host_port="${pg_url_authority##*@}"
if [ -z "${pg_url_host_port}" ]; then
  echo "FAIL: PALACE_TEST_POSTGRES_URL has an empty host (Unix-socket form)" >&2
  exit 1
fi
case "${pg_url_host_port}" in
  '['*)
    echo "FAIL: PALACE_TEST_POSTGRES_URL uses a bracketed IPv6 host, which is not supported" >&2
    exit 1
    ;;
esac
url_host="${pg_url_host_port%%:*}"
if [ -z "${url_host}" ]; then
  echo "FAIL: could not parse a host from PALACE_TEST_POSTGRES_URL" >&2
  exit 1
fi
case "${pg_url_host_port}" in
  *:*)
    pg_url_port="${pg_url_host_port#*:}"
    case "${pg_url_port}" in
      ''|*[!0-9]*)
        echo "FAIL: PALACE_TEST_POSTGRES_URL has a non-numeric port '${pg_url_port}'" >&2
        exit 1
        ;;
    esac
    ;;
esac
if [ "${url_host}" != "localhost" ] && [ "${url_host}" != "127.0.0.1" ]; then
  echo "FAIL: PALACE_TEST_POSTGRES_URL host must be exactly localhost or 127.0.0.1, got '${url_host}'" >&2
  exit 1
fi
echo "PASS: PALACE_TEST_POSTGRES_URL host is '${url_host}'"

run_psql() {
  # Runs a single SQL statement against the configured Postgres database,
  # preferring host psql and falling back to the Compose service.
  local sql="$1"
  if command -v psql >/dev/null 2>&1; then
    psql "${PALACE_TEST_POSTGRES_URL}" -X -At -c "${sql}"
  elif command -v docker >/dev/null 2>&1; then
    docker compose exec -T postgres psql -U palace -d palace -X -At -c "${sql}"
  else
    echo "FAIL: neither host psql nor docker compose exec is available to inspect schemas" >&2
    exit 1
  fi
}

SCHEMA_QUERY="select nspname from pg_namespace where nspname like 'palace_recall_bench_%' order by nspname"

if ! run_psql "${SCHEMA_QUERY}" >"${BEFORE_SCHEMAS_FILE}" 2>"${STDERR_FILE}"; then
  echo "FAIL: could not query pg_namespace before the run" >&2
  cat "${STDERR_FILE}" >&2
  exit 1
fi

set +e
"${EXAMPLE_BIN}" >"${STDOUT_FILE}" 2>"${STDERR_FILE}"
status=$?
set -e
if [ "${status}" -ne 0 ]; then
  echo "FAIL: example exited ${status} with PALACE_TEST_POSTGRES_URL set" >&2
  cat "${STDERR_FILE}" >&2
  exit 1
fi

stdout_line_count="$(wc -l < "${STDOUT_FILE}" | tr -d ' ')"
if [ "${stdout_line_count}" -ne 2 ]; then
  echo "FAIL: expected exactly 2 stdout lines, got ${stdout_line_count}" >&2
  cat "${STDOUT_FILE}" >&2
  exit 1
fi
stdout_line1="$(sed -n '1p' "${STDOUT_FILE}")"
stdout_line2="$(sed -n '2p' "${STDOUT_FILE}")"
if ! printf '%s' "${stdout_line1}" | grep -qE '^sqlite facts=10000 elapsed=[^ ]+$'; then
  echo "FAIL: line 1 does not match 'sqlite facts=10000 elapsed=<duration>': '${stdout_line1}'" >&2
  exit 1
fi
if ! printf '%s' "${stdout_line2}" | grep -qE '^postgres facts=10000 elapsed=[^ ]+$'; then
  echo "FAIL: line 2 does not match 'postgres facts=10000 elapsed=<duration>': '${stdout_line2}'" >&2
  exit 1
fi
echo "PASS: exactly two labeled facts=10000 result lines (sqlite, then postgres)"
cat "${STDOUT_FILE}"

if ! run_psql "${SCHEMA_QUERY}" >"${AFTER_SCHEMAS_FILE}" 2>"${STDERR_FILE}"; then
  echo "FAIL: could not query pg_namespace after the run" >&2
  cat "${STDERR_FILE}" >&2
  exit 1
fi

new_schemas="$(comm -13 <(sort "${BEFORE_SCHEMAS_FILE}") <(sort "${AFTER_SCHEMAS_FILE}"))"
if [ -n "${new_schemas}" ]; then
  echo "FAIL: leaked palace_recall_bench_* schema(s) after the run:" >&2
  echo "${new_schemas}" >&2
  exit 1
fi
echo "PASS: no leaked palace_recall_bench_* schemas"

echo "== all checks passed =="
