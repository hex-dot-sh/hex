#!/usr/bin/env bash
# Run the test of `Postgres` against a real PostgreSQL in Docker (T135).
#
#   scripts/postgres.sh                 # PostgreSQL 17, then the test
#   scripts/postgres.sh --image postgres:16
#
# It starts its own container, `hex-postgres-test`, on port 55432 (or
# HEX_POSTGRES_PORT, when another container holds that one), with
# TLS on (the image's self-signed certificate), runs
# `postgres_driver_runs_statements`, the queries of `Query` against
# arrays (`postgres_queries_give_what_arrays_give`, T180), conflicts that
# `Sql.transaction(~retries)` runs again (`postgres_conflicts_run_again`,
# T247), the rows that
# `Query` writes on PostgreSQL and SQLite in one program
# (`postgres_and_sqlite_write_the_same_rows`, T182), joins and queries
# built while the program runs (`postgres_and_sqlite_join_the_same_rows`,
# T181), rows updated and deleted after `sortBy`, `take` and `skip`
# (`postgres_and_sqlite_write_the_same_limited_rows`, T240), rows written
# by another key in tables without a primary key
# (`postgres_and_sqlite_write_the_same_rows_by_other_keys`, T241), the
# migrations of `hex db` and `Query.migrate` (`tests/db.rs`, T183, T228) and the acceptance of M5
# (`m5_acceptance_links`, whose example has a test for PostgreSQL) and of
# M6 (`m6_acceptance`, whose `api` member runs its queries there) with
# HEX_TEST_POSTGRES set to it, and removes that container afterwards. Without HEX_TEST_POSTGRES, `cargo
# test` skips that test.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
image=postgres:17
port=${HEX_POSTGRES_PORT:-55432}
name=hex-postgres-test

while [[ $# -gt 0 ]]; do
    case "$1" in
        --image)
            image=${2:?--image needs a value, such as postgres:16}
            shift 2
            ;;
        *)
            echo "usage: scripts/postgres.sh [--image postgres:17]" >&2
            exit 2
            ;;
    esac
done

docker rm -f "$name" >/dev/null 2>&1 || true
docker run -d --rm --name "$name" \
    -e POSTGRES_PASSWORD=secret \
    -p "$port:5432" \
    "$image" \
    -c ssl=on \
    -c ssl_cert_file=/etc/ssl/certs/ssl-cert-snakeoil.pem \
    -c ssl_key_file=/etc/ssl/private/ssl-cert-snakeoil.key >/dev/null
trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT

# The image starts the server twice: once to set it up, then for real.
for _ in $(seq 1 60); do
    if docker exec "$name" pg_isready -U postgres -h 127.0.0.1 -q 2>/dev/null &&
        docker logs "$name" 2>&1 | grep -q "PostgreSQL init process complete"; then
        break
    fi
    sleep 1
done

cd "$root"
export HEX_TEST_POSTGRES="postgres://postgres:secret@localhost:$port/postgres"
cargo test -p hex-cli --test package postgres_driver -- --nocapture
cargo test -p hex-cli --test package postgres_queries -- --nocapture
# Conflicts a transaction gets, given by `Sql.transaction` and run again
# with `~retries` (T247, D201).
cargo test -p hex-cli --test package postgres_conflicts -- --nocapture
# Answers read by the statement that asked for them, whatever is stopped.
cargo test -p hex-cli --test package postgres_answers -- --nocapture
# What the attack rounds on the driver found: statements kept after a table
# changed, and ended with their task, and writes that wait for each other
# (D480 to D483).
cargo test -p hex-cli --test package postgres_statements -- --nocapture
cargo test -p hex-cli --test package postgres_writes -- --nocapture
cargo test -p hex-cli --test package postgres_updates -- --nocapture
# The same rows written on PostgreSQL and SQLite in one program (T182),
# joined and built while the program runs (T181), written after
# `sortBy`, `take` and `skip` (T240), and by another key than the primary
# one (T241).
cargo test -p hex-cli --test package postgres_and_sqlite -- --nocapture
# The migrations of `hex db` (T183): written, run twice, changed and
# dropped with a cycle of references, and two schemas on one database;
# and those a program runs with `Query.migrate` (T228), one database per
# client, from tasks and processes at once.
cargo test -p hex-cli --test db -- --nocapture
# The M5 example's `testPostgres` runs its statements there too (T146).
cargo test -p hex-cli --test e2e -- --exact m5_acceptance_links
# The M6 example's `testPostgres` migrates and queries a database of its
# own there (T186).
cargo test -p hex-cli --test e2e -- --exact m6_acceptance
