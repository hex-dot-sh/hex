#!/usr/bin/env bash
# Database benchmark: the same SELECT, with no HTTP server in front. HTTP has
# its own bench (bench/run.sh). Two engines, one PostgreSQL in Docker and one
# SQLite file, and the same World table of 10,000 rows.
#
#   bench/db/run.sh
#   DURATION=3s ROUNDS=3 WORKERS=8 bench/db/run.sh
#
# Each language runs WORKERS workers (8). A worker keeps its own connection,
# except Hex, whose `Sql.execute` borrows one from the driver's pool for
# every call. The pool is the same size as the worker count. `Sqlite` will
# not open more than 8, so 8 is the default.
#
# Hex runs twice: `bench/db/hex` writes the SELECT as a string for
# `Sql.execute`, and `bench/db/hex-query` is the same program with `Query`
# (T184). Their SQL is the same text, so they must run alike. The rounds of
# all languages take turns, so a noisy moment reaches both. With RAW set,
# every sample is written there as `lang<TAB>engine<TAB>test<TAB>queries/s`.
#
# The Postgres container listens on port 55433, or on
# HEX_BENCH_POSTGRES_PORT when another container holds that one. It accepts
# connections without a password
# (POSTGRES_HOST_AUTH_METHOD=trust). caqti-driver-pgx does not implement
# SCRAM, and the password check is not part of the timed query loop.
#
# Rust is built when cargo is on PATH (RUST=0 leaves it out). OCaml uses the
# hex-bench switch when dune is not already on PATH (OCAML=0 leaves it out);
# `opam install --deps-only ./bench/db/ocaml`. Node and Bun are included when
# they are installed (JS=0 leaves them out).
#
# With RESULTS_DB set, Hex, Hex Query and Go queries per second are appended as
# `name<TAB>value<TAB>unit` lines for bench/suite.sh. The load, the clients
# and the database share this machine.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
seconds=${DURATION:-5}
seconds=${seconds%s}
rounds=${ROUNDS:-1}
workers=${WORKERS:-8}
port=${HEX_BENCH_POSTGRES_PORT:-55433}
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

hex=${HEX_BIN:-$root/target/release/hex}
[[ -x $hex ]] || hex=$root/target/debug/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}

docker rm -f "$name" >/dev/null 2>&1 || true
docker run -d --rm --name "$name" \
    -e POSTGRES_PASSWORD=bench -e POSTGRES_HOST_AUTH_METHOD=trust \
    -p "$port:5432" postgres:17 -c max_connections=200 >/dev/null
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

sqlite="$work/world.db"
sqlite3 "$sqlite" >/dev/null <<'SQL'
PRAGMA journal_mode=WAL;
CREATE TABLE world (id integer PRIMARY KEY, randomnumber integer NOT NULL);
WITH RECURSIVE s(i) AS (
  SELECT 1 UNION ALL SELECT i + 1 FROM s WHERE i < 10000
)
INSERT INTO world SELECT i, 1 + (abs(random()) % 10000) FROM s;
PRAGMA wal_checkpoint(TRUNCATE);
SQL

# `hex` writes the SELECT as a string for `Sql.execute`; `hexq` is the same
# program with `Query` (T184). Their SQL is the same, so they should run alike.
for variant in hex hex-query; do
    mkdir -p "$work/$variant"
    cp -R "$root/bench/db/$variant/src" "$root/bench/db/$variant/hex.toml" "$work/$variant/"
    (cd "$work/$variant" && "$hex" build --release >/dev/null)
done
langs=(hex hexq)

(cd "$root/bench/db/go" && go build -o "$work/db-go" .)
langs+=(go)

if [[ ${RUST:-1} != 0 ]] && command -v cargo >/dev/null; then
    (cd "$root/bench/db/rust" && cargo build --release --target-dir "$root/bench/db/rust/target" --quiet)
    langs+=(rust)
fi

ocaml_ver=
if [[ ${OCAML:-1} != 0 ]]; then
    if ! command -v dune >/dev/null; then
        if opam switch list --short 2>/dev/null | grep -qx "${OCAML_SWITCH:-hex-bench}"; then
            # shellcheck disable=SC1090
            eval "$(opam env --switch="${OCAML_SWITCH:-hex-bench}")"
        fi
    fi
    if command -v dune >/dev/null && ocamlfind query caqti-eio caqti-driver-pgx caqti-driver-sqlite3 >/dev/null 2>&1; then
        # `--root .` keeps this nested project from being built as part of
        # bench/, whose dune-project is the parent directory (T194).
        (cd "$root/bench/db/ocaml" && dune build --root . --profile release)
        langs+=(ocaml)
        ocaml_ver=$(ocamlopt -vnum)
    else
        echo "bench/db: skipping OCaml; opam install --deps-only ./bench/db/ocaml" >&2
    fi
fi

if [[ ${JS:-1} != 0 ]] && command -v node >/dev/null; then
    (cd "$root/bench/db/js" && npm install --silent --no-audit --no-fund >/dev/null)
    langs+=(node)
fi
if [[ ${JS:-1} != 0 ]] && command -v bun >/dev/null; then
    langs+=(bun)
fi

# The long report of `time`: BSD's flag, or GNU's.
time_flag=-l
[[ $(uname -s) == Darwin ]] || time_flag=-v

# Runs `$lang` once. Prints: queries, user seconds, system seconds, rss bytes.
sample() {
    local lang=$1 engine=$2 test=$3
    local out=$work/out err=$work/err
    # A private copy, so one language's WAL cannot corrupt the next run.
    # bun:sqlite's workers sometimes crash while opening the file; try again.
    local dbcopy=$work/run.db
    local runner=(/usr/bin/time "$time_flag")
    case $lang in
        hex) runner+=("$work/hex/bench-db-hex") ;;
        hexq) runner+=("$work/hex-query/bench-db-hex-query") ;;
        go) runner+=("$work/db-go") ;;
        rust) runner+=("$root/bench/db/rust/target/release/db-rust") ;;
        ocaml) runner+=("$root/bench/db/ocaml/_build/default/main.exe") ;;
        node) runner+=(env NODE_NO_WARNINGS=1 node "$root/bench/db/js/server.js") ;;
        bun) runner+=(bun "$root/bench/db/js/server.js") ;;
    esac
    local attempt
    for attempt in 1 2 3 4 5; do
        if [[ $engine == sqlite ]]; then
            rm -f "$dbcopy" "$dbcopy-wal" "$dbcopy-shm"
            cp "$sqlite" "$dbcopy"
        fi
        # A child shell so a crash in bun:sqlite is recorded in $err
        # instead of being announced into the table.
        if DATABASE_URL="$url" SQLITE_PATH="$dbcopy" \
            bash -c 'exec "$@"' _ "${runner[@]}" "$engine" "$test" "$seconds" "$workers" \
            >"$out" 2>"$err"; then
            break
        fi
        if [[ $attempt == 5 ]]; then
            echo "bench/db: $lang $engine $test failed:" >&2
            cat "$err" >&2
            exit 1
        fi
    done
    local queries user sys rss
    queries=$(awk '/^[0-9]+$/ { n = $1 } END { print n + 0 }' "$out")
    if [[ $(uname -s) == Darwin ]]; then
        read -r user sys rss < <(awk '
            $2 == "real" { u = $3; s = $5 }
            /maximum resident set size/ { m = $1 }
            END { printf "%.4f %.4f %d\n", u + 0, s + 0, m + 0 }
        ' "$err")
    else
        read -r user sys rss < <(awk '
            /User time/ { u = $NF }
            /System time/ { s = $NF }
            /Maximum resident/ { m = $NF * 1024 }
            END { printf "%.4f %.4f %d\n", u + 0, s + 0, m + 0 }
        ' "$err")
    fi
    echo "$queries $user $sys $rss"
}

go_name="Go $(go env GOVERSION | sed 's/go//')"
rustc_ver=$(rustc --version 2>/dev/null | awk '{print $2}')
label() {
    case $1 in
        hex) echo "Hex" ;;
        hexq) echo "Hex Query" ;;
        go) echo "$go_name" ;;
        rust) echo "Rust $rustc_ver" ;;
        ocaml) echo "OCaml $ocaml_ver" ;;
        node) echo "Node $(node --version | sed 's/v//')" ;;
        bun) echo "Bun $(bun --version)" ;;
    esac
}
driver() {
    case $1,$2 in
        hex,postgres) echo "Postgres" ;;
        hex,sqlite) echo "Sqlite" ;;
        hexq,postgres) echo "Postgres" ;;
        hexq,sqlite) echo "Sqlite" ;;
        go,postgres) echo "pgx" ;;
        go,sqlite) echo "go-sqlite3" ;;
        rust,postgres) echo "tokio-postgres" ;;
        rust,sqlite) echo "rusqlite" ;;
        ocaml,postgres) echo "caqti-pgx, threads" ;;
        ocaml,sqlite) echo "caqti-sqlite3, threads" ;;
        node,postgres) echo "pg" ;;
        node,sqlite) echo "node:sqlite" ;;
        bun,postgres) echo "Bun.sql" ;;
        bun,sqlite) echo "bun:sqlite" ;;
    esac
}

[[ -n ${RESULTS_DB:-} ]] && : >"$RESULTS_DB"
[[ -n ${RAW:-} ]] && : >"$RAW"
echo "| Language | Engine | Test | Workers | Queries/s | CPU cores | CPU/query (µs) | RSS (MB) |"
echo "| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |"
for engine in postgres sqlite; do
    for test in single queries20; do
        # The rounds are the outer loop, so that a quiet moment or a busy one
        # reaches every language alike; each language keeps its own samples.
        for lang in "${langs[@]}"; do : >"$work/samples.$lang"; done
        for _ in $(seq 1 "$rounds"); do
            for lang in "${langs[@]}"; do
                read -r queries user sys rss < <(sample "$lang" "$engine" "$test")
                awk -v q="$queries" -v u="$user" -v s="$sys" -v r="$rss" -v t="$seconds" 'BEGIN {
                    qps = (t > 0 ? q / t : 0)
                    cpu = (t > 0 ? (u + s) / t : 0)
                    per = (q > 0 ? (u + s) * 1e6 / q : 0)
                    printf "%.0f %.2f %.0f %.0f\n", qps, cpu, per, r / 1048576
                }' >>"$work/samples.$lang"
            done
        done
        for lang in "${langs[@]}"; do
            read -r qps cpu per rss < <(sort -n "$work/samples.$lang" | sed -n "$(((rounds + 1) / 2))p")
            echo "| $(label "$lang"), $(driver "$lang" "$engine") | $engine | $test | $workers | $qps | $cpu | $per | $rss |"
            if [[ -n ${RESULTS_DB:-} && ($lang == hex || $lang == hexq || $lang == go) ]]; then
                printf 'db.%s.%s.%s.%s.rps\t%s\tqueries/s\n' \
                    "$engine" "$test" "$workers" "$lang" "$qps" >>"$RESULTS_DB"
            fi
            # With RAW set, every sample is kept for the A/B report.
            if [[ -n ${RAW:-} ]]; then
                awk -v l="$lang" -v e="$engine" -v t="$test" '{ print l "\t" e "\t" t "\t" $1 }' "$work/samples.$lang" >>"$RAW"
            fi
        done
    done
done
