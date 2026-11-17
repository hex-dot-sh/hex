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
# answers with a row. `$1` runs in place of the shell (exec), so its PID is
# the server's.
start() {
    DATABASE_URL=$3 "$1" "$2" >"$work/$2.log" 2>&1 &
    eval "pid_$2=$!"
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

# The PIDs of `$1` and all its children (Node's cluster workers).
tree() {
    local pid=$1
    echo "$pid"
    for child in $(pgrep -P "$pid" 2>/dev/null); do tree "$child"; done
}
# Resident memory of the tree, in KB.
rss_of() { tree "$1" | xargs ps -o rss= -p 2>/dev/null | awk '{ s += $1 } END { print s + 0 }'; }
# CPU time of the tree so far, in seconds (`ps` prints [[d-]h:]m:s.cs).
cpu_of() {
    tree "$1" | xargs ps -o time= -p 2>/dev/null | awk '{
        n = split($1, p, ":"); s = 0
        for (i = 1; i <= n; i++) { sub(/^[0-9]+-/, "", p[i]); s = s * 60 + p[i] }
        t += s
    } END { printf "%.2f", t }'
}

# Runs the load against port `$1` (server PID `$2`) on `$3`, and prints the
# load's line followed by the peak RSS (MB) and the CPU seconds it used.
measure() {
    local port=$1 pid=$2 path=$3 c=$4 before peak
    before=$(cpu_of "$pid")
    : >"$work/rss.$port"
    (while true; do rss_of "$pid" >>"$work/rss.$port"; sleep 0.2; done) &
    local sampler=$!
    local line
    line=$("$work/load" -addr "127.0.0.1:$port" -path "$path" -c "$c" -d "$duration" -w 2s)
    kill "$sampler" 2>/dev/null
    wait "$sampler" 2>/dev/null || true
    peak=$(sort -n "$work/rss.$port" | tail -1)
    echo "$line $((peak / 1024)) $(awk -v a="$before" -v b="$(cpu_of "$pid")" 'BEGIN { printf "%.2f", b - a }')"
}

servers=(hex go)
hex_port=18621
go_port=18622
node_port=18623
bun_port=18624
start "$work/hex/bench-db-hex" "$hex_port" "$url?max=$pool"
start "$work/go-server" "$go_port" "$url?pool_max_conns=$pool"
# Node and Bun when they are installed (JS=0 leaves them out), with pg
# installed by npm in bench/db/js. Node forks CLUSTER workers (8) sharing
# the pool; Bun is one process (see bench/db/js/server.js).
cluster=${CLUSTER:-8}
if [[ ${JS:-1} != 0 ]] && command -v node >/dev/null && command -v bun >/dev/null; then
    cp "$root/bench/db/js/server.js" "$root/bench/db/js/package.json" "$work/"
    (cd "$work" && npm install --silent --no-audit --no-fund >/dev/null)
    printf '#!/bin/sh\nexec env CLUSTER=%s POOL=%s node %s/server.js "$1"\n' "$cluster" "$pool" "$work" >"$work/node.sh"
    printf '#!/bin/sh\nexec env POOL=%s bun %s/server.js "$1"\n' "$pool" "$work" >"$work/bun.sh"
    chmod +x "$work/node.sh" "$work/bun.sh"
    start "$work/node.sh" "$node_port" "$url"
    start "$work/bun.sh" "$bun_port" "$url"
    servers+=(node bun)
fi
port_of() { local v="${1}_port"; echo "${!v}"; }
for server in "${servers[@]}"; do
    if [[ $(curl -s "http://127.0.0.1:$(port_of "$server")/queries/20" | grep -o randomNumber | wc -l) -ne 20 ]]; then
        echo "the $server server's /queries/20 did not give 20 rows" >&2
        exit 1
    fi
done
idle_for() { local v="idle_$1"; echo "${!v}"; }
pid_for() { local v="pid_$(port_of "$1")"; echo "${!v}"; }
for server in "${servers[@]}"; do eval "idle_$server=$(($(rss_of "$(pid_for "$server")") / 1024))"; done

go_name="Go $(go env GOVERSION | sed 's/go//') net/http, pgx"
name_of() {
    case $1 in
        hex) echo "Hex, hex/postgres" ;;
        go) echo "$go_name" ;;
        node) echo "Node $(node --version | sed 's/v//'), pg, $cluster workers" ;;
        bun) echo "Bun $(bun --version), Bun.sql, 1 process" ;;
    esac
}
seconds=$(( ${duration%s} + 2 ))

echo "| Server | Test | Connections | Requests/s | p50 | p99 | RSS idle / peak (MB) | CPU (cores) | CPU per request (µs) |"
echo "| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |"
for test in single queries20; do
    path=/db
    [[ $test == queries20 ]] && path=/queries/20
    for c in $conns; do
        for server in "${servers[@]}"; do : >"$work/$server.txt"; done
        for _ in $(seq 1 "$rounds"); do
            for server in "${servers[@]}"; do
                port=$(port_of "$server")
                measure "$port" "$(pid_for "$server")" "$path" "$c" >>"$work/$server.txt"
            done
        done
        for server in "${servers[@]}"; do
            read -r rps _ _ p50 _ p99 _ failed peak cpu < <(sort -n "$work/$server.txt" | sed -n "$(((rounds + 1) / 2))p")
            cores=$(awk -v c="$cpu" -v s="$seconds" 'BEGIN { printf "%.2f", c / s }')
            per=$(awk -v c="$cpu" -v r="$rps" -v s="$seconds" 'BEGIN { if (r > 0) printf "%.0f", c * 1e6 / (r * s); else print "-" }')
            echo "| $(name_of "$server") | $test | $c | $rps | $p50 | $p99 | $(idle_for "$server") / $peak | $cores | $per |"
            if [[ -n ${RESULTS_DB:-} && ($server == hex || $server == go) ]]; then
                printf 'db.%s.%s.%s.rps\t%s\treq/s\n' "$test" "$c" "$server" "$rps" >>"$RESULTS_DB"
            fi
        done
    done
done
