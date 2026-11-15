#!/usr/bin/env bash
# The database benchmark of M5 (T136): TechEmpower-style single and
# multiple queries, Hex with hex/postgres (bench/db/hex) against Go's
# net/http with pgx v5 (bench/db/go), on the same PostgreSQL in Docker.
# Prints a Markdown table.
#
#   bench/db/run.sh                  # 10 s per run, 64 connections
#   DURATION=3s ROUNDS=3 bench/db/run.sh
#
# With RESULTS_DB set, each requests-per-second is also added to that file
# as a `name<TAB>value<TAB>unit` line (bench/suite.sh).
#
# Each server keeps POOL connections (32), PostgreSQL 17 runs in its own
# container, `hex-bench-postgres` on port 55433, with the `World` table of
# 10,000 rows, and is removed at the end. Needs `docker`, `go`, and a built
# `hex`. The load generator, both servers and the database share this
# machine, so the numbers compare the two servers here.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
duration=${DURATION:-10s}
conns=${CONNS:-64}
rounds=${ROUNDS:-1}
pool=${POOL:-32}
port=55433
name=hex-bench-postgres
work=$(mktemp -d)
cleanup() {
    { kill $(jobs -p); wait; } 2>/dev/null || true
    docker rm -f "$name" >/dev/null 2>&1 || true
    rm -rf "$work"
}
trap cleanup EXIT

if ! docker info >/dev/null 2>&1; then
    echo "bench/db/run.sh needs Docker for PostgreSQL; start it, or leave out the database benchmark" >&2
    exit 1
fi

hex=$root/target/release/hex
[[ -x $hex ]] || hex=$root/target/debug/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
[[ -n ${RESULTS_DB:-} ]] && : >"$RESULTS_DB"

docker rm -f "$name" >/dev/null 2>&1 || true
docker run -d --rm --name "$name" -e POSTGRES_PASSWORD=bench -p "$port:5432" \
    postgres:17 -c max_connections=200 >/dev/null
for _ in $(seq 1 60); do
    if docker exec "$name" pg_isready -U postgres -h 127.0.0.1 -q 2>/dev/null; then
        break
    fi
    sleep 1
done
docker exec -i "$name" psql -q -U postgres -h 127.0.0.1 >/dev/null <<'SQL'
CREATE TABLE world (id integer PRIMARY KEY, randomnumber integer NOT NULL);
INSERT INTO world SELECT i, 1 + floor(random() * 10000)::int FROM generate_series(1, 10000) AS i;
ANALYZE world;
SQL
url="postgres://postgres:bench@127.0.0.1:$port/postgres"

(cd "$root/bench/db/go" && go build -o "$work/go-server" .)
(cd "$root/bench/load" && go build -o "$work/load" .)
mkdir -p "$work/hex"
cp -R "$root/bench/db/hex/src" "$root/bench/db/hex/hex.toml" "$work/hex/"
sed -i.bak "s|path = \"../../../packages/postgres\"|path = \"$root/packages/postgres\"|" "$work/hex/hex.toml"
(cd "$work/hex" && "$hex" build --release >/dev/null)

# Starts `$1` on port `$2` with `$3` as DATABASE_URL, and waits until it
# answers with a row.
start() {
    DATABASE_URL=$3 "$1" "$2" >"$work/$2.log" 2>&1 &
    for _ in $(seq 1 100); do
        if curl -sf "http://127.0.0.1:$2/db" | grep -q randomNumber; then
            return
        fi
        sleep 0.1
    done
    echo "the server $1 never answered:" >&2
    cat "$work/$2.log" >&2
    exit 1
}

hex_port=18621
go_port=18622
start "$work/hex/bench-db-hex" "$hex_port" "$url?max=$pool"
start "$work/go-server" "$go_port" "$url?pool_max_conns=$pool"
for server in "127.0.0.1:$hex_port" "127.0.0.1:$go_port"; do
    if [[ $(curl -s "http://$server/queries/20" | grep -o randomNumber | wc -l) -ne 20 ]]; then
        echo "http://$server/queries/20 did not give 20 rows" >&2
        exit 1
    fi
done
go_name="Go $(go env GOVERSION | sed 's/go//') net/http, pgx"
name_of() { if [[ $1 == hex ]]; then echo "Hex, hex/postgres"; else echo "$go_name"; fi; }

echo "| Server | Test | Connections | Requests/s | p50 | p99 |"
echo "| --- | --- | --- | ---: | ---: | ---: |"
for test in single queries20; do
    path=/db
    [[ $test == queries20 ]] && path=/queries/20
    for c in $conns; do
        : >"$work/hex.txt"
        : >"$work/go.txt"
        for _ in $(seq 1 "$rounds"); do
            "$work/load" -addr "127.0.0.1:$hex_port" -path "$path" -c "$c" -d "$duration" -w 2s >>"$work/hex.txt"
            "$work/load" -addr "127.0.0.1:$go_port" -path "$path" -c "$c" -d "$duration" -w 2s >>"$work/go.txt"
        done
        for server in hex go; do
            read -r rps _ _ p50 _ p99 _ < <(sort -n "$work/$server.txt" | sed -n "$(((rounds + 1) / 2))p")
            echo "| $(name_of "$server") | $test | $c | $rps | $p50 | $p99 |"
            if [[ -n ${RESULTS_DB:-} ]]; then
                printf 'db.%s.%s.%s.rps\t%s\treq/s\n' "$test" "$c" "$server" "$rps" >>"$RESULTS_DB"
            fi
        done
    done
done
