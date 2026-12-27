#!/usr/bin/env bash
# The benchmark suite of M3 (T80, D61), from the Performance plan:
#
#   binary trees          Hex against Rust: allocation and reference counting.
#                         Rust with mimalloc is an extra row (T194); the
#                         guard still compares Hex with the system allocator
#   JSON parse and print  Hex against Rust (serde_json): data layout, strings.
#                         Rust with mimalloc is an extra row (T194)
#   Iter chain            a chain of `Iter` against the loop written by
#                         hand, both in Hex (bench/iter, T156)
#   arrays of records     build, read, update, map and filter, sort, and
#                         records with a string (bench/records, T229, D132):
#                         Hex against Rust `Vec<struct>` and Go `[]struct`
#   debug build           a generated 100,000-line project, Hex against Go
#   HTTP plaintext, JSON  Hex against Go net/http (bench/http/run.sh, T78)
#   record update         a handler reads JSON, updates a record, and
#                         answers (bench/update/run.sh, T194): Hex against
#                         Rust (serde, clone) and Go
#   database queries      Postgres and Sqlite against Go, no HTTP
#                         (bench/db/run.sh, T136), and the same two written
#                         with `Query` against `Sql.execute` (T184).
#                         SKIP_DB=1 leaves this out, for a Linux container
#                         that has no Docker
#
# Prints a Markdown table, and writes every number to $RESULTS (one
# `name<TAB>value<TAB>unit` line each) for the regression guard (T81).
# Hex's counts from HEX_STATS do not depend on timing.
#
#   bench/suite.sh                  # the full suite, a few minutes
#   QUICK=1 bench/suite.sh          # smaller inputs, for a check
#   STATS_ONLY=1 bench/suite.sh     # only HEX_STATS of binary trees and
#                                   # JSON: no timing, the same everywhere
#                                   # (bench/check.sh --stats-only, T81)
#
# Needs `go`, `cargo`, `docker` and a release `hex` (cargo build --release -p hex-cli
# -p hex-runtime), or HEX_BIN: the path of another `hex`, with its
# libhex_runtime.a beside it. Timings are medians of several runs on this
# machine.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
results=${RESULTS:-$root/bench/results.tsv}
if [[ -n ${QUICK:-} ]]; then
    depth=16 records=2000 rounds=5 lines=20000 runs=3 numbers=200000
    record_rounds=20
    export DURATION=${DURATION:-3s} CONNS=${CONNS:-64}
else
    depth=18 records=5000 rounds=20 lines=100000 runs=5 numbers=2000000
    record_rounds=100
    # HTTP: three rounds of 5 s each, Hex and Go taking turns (T81).
    export DURATION=${DURATION:-5s} ROUNDS=${ROUNDS:-3}
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

hex=${HEX_BIN:-$root/target/release/hex}
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
(cd "$root/bench" && cargo build --release --quiet -p hex-bench-tools -p hex-bench-trees -p hex-bench-json -p hex-bench-records)
tools=$root/bench/target/release
timeit=$tools/timeit

: >"$results"
record() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >>"$results"; }
# The HEX_STATS line of a run, as `name.key value` lines.
stats() {
    local name=$1
    shift
    HEX_STATS=1 "$@" 2>&1 >/dev/null | sed -n 's/^hex stats: //p' | tr ' ' '\n' |
        while IFS='=' read -r key value; do record "$name.$key" "$value" count; done
}

build_hex() { (cd "$(dirname "$1")" && "$hex" build --release "$(basename "$1")" >/dev/null 2>&1); }

# Arrays of records (T229): one program, one part per run. HEX_STATS of
# each part over the same records everywhere (100,000 records, two rounds),
# so that bytes per record can be read from them.
record_parts="build read update mapfilter sort strings"
record_n=100000
# Rounds of one part: about the same time for each part in Hex.
rounds_of() {
    case $1 in
        read) echo $((record_rounds * 10)) ;;
        update) echo $((record_rounds * 2)) ;;
        sort) echo $((record_rounds / 5)) ;;
        *) echo "$record_rounds" ;;
    esac
}
records_stats() {
    for part in $record_parts; do
        stats "records.$part.hex" "$work/records" "$part" "$record_n" 2
    done
}

# HEX_STATS only: the counts, which do not depend on timing (T81).
if [[ -n ${STATS_ONLY:-} ]]; then
    cp "$root/bench/trees/hex/trees.hex" "$root/bench/json/hex/parse_print.hex" \
        "$root/bench/records/hex/records.hex" "$work/"
    build_hex "$work/trees.hex"
    build_hex "$work/parse_print.hex"
    build_hex "$work/records.hex"
    "$tools/gen-json" "$records" >"$work/data.json"
    stats trees.hex "$work/trees" "$depth"
    stats json.hex "$work/parse_print" "$work/data.json" "$rounds"
    records_stats
    cat "$results"
    exit 0
fi

# Binary trees.
cp "$root/bench/trees/hex/trees.hex" "$work/trees.hex"
build_hex "$work/trees.hex"
if [[ $("$tools/trees" 4) != $("$tools/trees-mimalloc" 4) ]]; then
    echo "the mimalloc binary trees print something else" >&2
    exit 1
fi
record trees.hex.ms "$("$timeit" -n "$runs" "$work/trees" "$depth")" ms
record trees.rust.ms "$("$timeit" -n "$runs" "$tools/trees" "$depth")" ms
record trees.rust.mimalloc.ms "$("$timeit" -n "$runs" "$tools/trees-mimalloc" "$depth")" ms
stats trees.hex "$work/trees" "$depth"

# JSON parse and print.
"$tools/gen-json" "$records" >"$work/data.json"
cp "$root/bench/json/hex/parse_print.hex" "$work/parse_print.hex"
build_hex "$work/parse_print.hex"
if [[ $("$work/parse_print" "$work/data.json" 1) != $("$tools/json" "$work/data.json" 1) ]]; then
    echo "the JSON benchmarks print different lengths" >&2
    exit 1
fi
if [[ $("$tools/json" "$work/data.json" 1) != $("$tools/json-mimalloc" "$work/data.json" 1) ]]; then
    echo "the mimalloc JSON benchmark prints a different length" >&2
    exit 1
fi
record json.hex.ms "$("$timeit" -n "$runs" "$work/parse_print" "$work/data.json" "$rounds")" ms
record json.rust.ms "$("$timeit" -n "$runs" "$tools/json" "$work/data.json" "$rounds")" ms
record json.rust.mimalloc.ms "$("$timeit" -n "$runs" "$tools/json-mimalloc" "$work/data.json" "$rounds")" ms
stats json.hex "$work/parse_print" "$work/data.json" "$rounds"

# A chain of `Iter` against the loop written by hand (T156): the same
# numbers, so the same sum.
cp "$root/bench/iter/hex/chain.hex" "$work/chain.hex"
build_hex "$work/chain.hex"
if [[ $("$work/chain" iter 1000 3) != $("$work/chain" loop 1000 3) ]]; then
    echo "the Iter chain and the loop print different sums" >&2
    exit 1
fi
record iter.chain.ms "$("$timeit" -n "$runs" "$work/chain" iter "$numbers" 200)" ms
record iter.loop.ms "$("$timeit" -n "$runs" "$work/chain" loop "$numbers" 200)" ms

# Arrays of records (T229, D132), Hex against Rust and Go: the same
# checksum from all three first, on small inputs.
cp "$root/bench/records/hex/records.hex" "$work/records.hex"
build_hex "$work/records.hex"
(cd "$root/bench/records/go" && go build -o "$work/records-go" .)
for part in $record_parts; do
    if [[ $("$work/records" "$part" 1000 3) != $("$tools/records" "$part" 1000 3) ]] ||
        [[ $("$work/records" "$part" 1000 3) != $("$work/records-go" "$part" 1000 3) ]]; then
        echo "the $part part of the record benchmark prints different checksums" >&2
        exit 1
    fi
done
for part in $record_parts; do
    part_rounds=$(rounds_of "$part")
    record "records.$part.hex.ms" "$("$timeit" -n "$runs" "$work/records" "$part" "$record_n" "$part_rounds")" ms
    record "records.$part.rust.ms" "$("$timeit" -n "$runs" "$tools/records" "$part" "$record_n" "$part_rounds")" ms
    record "records.$part.go.ms" "$("$timeit" -n "$runs" "$work/records-go" "$part" "$record_n" "$part_rounds")" ms
done
records_stats

# A debug build of a generated project, from scratch each time: Hex
# without its cache (T95), which each run deletes. Go's standard library is
# built once first, as on any machine that uses Go; each timed run changes
# the project, so all of it is compiled again.
"$tools/gen-project" "$work/big-hex" "$work/big-go" "$lines" >"$work/project.txt"
# shellcheck disable=SC2016
record compile.hex.ms "$(cd "$work/big-hex" && "$timeit" -n 3 sh -c 'rm -rf target && "$0" build' "$hex")" ms
(cd "$work/big-go" && go build -o big . >/dev/null)
times=()
for i in 1 2 3; do
    echo "// run $i" >>"$work/big-go/main.go"
    times+=("$(cd "$work/big-go" && "$timeit" -n 1 go build -o big .)")
done
record compile.go.ms "$(printf '%s\n' "${times[@]}" | sort -n | sed -n 2p)" ms

# The same project with `--release` (D383): from scratch, then with one
# module changed, which compiles only the units that changed.
# shellcheck disable=SC2016
record release.hex.ms "$(cd "$work/big-hex" && "$timeit" -n 1 sh -c 'rm -rf target && "$0" build --release' "$hex")" ms
sed -i.bak "s/3 \* x + [0-9]*/3 * x + 9/" "$work/big-hex/src/part0.hex"
record rerelease.hex.ms "$(cd "$work/big-hex" && "$timeit" -n 1 "$hex" build --release)" ms

# The same build after one module changed (`hex dev` on a save): Hex with
# the cache of the build before. Go compiles its one package again.
median() { printf '%s\n' "$@" | sort -n | sed -n 2p; }
times=()
for i in 1 2 3; do
    sed -i.bak "s/3 \* x + [0-9]*/3 * x + $((i + 1))/" "$work/big-hex/src/part0.hex"
    times+=("$(cd "$work/big-hex" && "$timeit" -n 1 "$hex" build)")
done
record rebuild.hex.ms "$(median "${times[@]}")" ms
times=()
for i in 1 2 3; do
    sed -i.bak "s/3\*x + [0-9]*/3*x + $((i + 1))/" "$work/big-go/part0.go"
    times+=("$(cd "$work/big-go" && "$timeit" -n 1 go build -o big .)")
done
record rebuild.go.ms "$(median "${times[@]}")" ms

# HTTP.
GUARDED=1 RESULTS_HTTP=$work/http.tsv "$root/bench/http/run.sh" >/dev/null
cat "$work/http.tsv" >>"$results"

# A handler that reads JSON, updates a record, and answers (T194).
GUARDED=1 RESULTS_UPDATE=$work/update.tsv "$root/bench/update/run.sh" >/dev/null
cat "$work/update.tsv" >>"$results"

# Database queries, no HTTP: Postgres and SQLite, 8 workers (T136).
# SKIP_DB=1 is the Linux container, which has no Docker of its own.
if [[ -z ${SKIP_DB:-} ]]; then
    RESULTS_DB=$work/db.tsv "$root/bench/db/run.sh" >/dev/null
    cat "$work/db.tsv" >>"$results"
fi

value() { awk -F'\t' -v n="$1" '$1 == n { print $2 }' "$results"; }
ratio() { awk -v a="$1" -v b="$2" 'BEGIN { if (b > 0) printf "%.2f", a / b; else print "-" }'; }
echo "| Benchmark | Hex | Against | Hex / against |"
echo "| --- | ---: | ---: | ---: |"
echo "| Binary trees, depth $depth (ms) | $(value trees.hex.ms) | $(value trees.rust.ms) (Rust) | $(ratio "$(value trees.hex.ms)" "$(value trees.rust.ms)") |"
echo "| Binary trees, depth $depth, Rust mimalloc (ms) | $(value trees.hex.ms) | $(value trees.rust.mimalloc.ms) (Rust) | $(ratio "$(value trees.hex.ms)" "$(value trees.rust.mimalloc.ms)") |"
echo "| JSON parse and print, $records records x $rounds (ms) | $(value json.hex.ms) | $(value json.rust.ms) (Rust) | $(ratio "$(value json.hex.ms)" "$(value json.rust.ms)") |"
echo "| JSON parse and print, Rust mimalloc (ms) | $(value json.hex.ms) | $(value json.rust.mimalloc.ms) (Rust) | $(ratio "$(value json.hex.ms)" "$(value json.rust.mimalloc.ms)") |"
echo "| Iter chain against a loop, $numbers numbers x 200 (ms) | $(value iter.chain.ms) | $(value iter.loop.ms) (Hex loop) | $(ratio "$(value iter.chain.ms)" "$(value iter.loop.ms)") |"
for part in $record_parts; do
    part_rounds=$(rounds_of "$part")
    h=$(value "records.$part.hex.ms")
    echo "| Records $part, $record_n x $part_rounds (ms) | $h | $(value "records.$part.rust.ms") (Rust) | $(ratio "$h" "$(value "records.$part.rust.ms")") |"
    echo "| Records $part, $record_n x $part_rounds (ms) | $h | $(value "records.$part.go.ms") (Go) | $(ratio "$h" "$(value "records.$part.go.ms")") |"
done
echo "| Debug build, $(cat "$work/project.txt") (ms) | $(value compile.hex.ms) | $(value compile.go.ms) (Go) | $(ratio "$(value compile.hex.ms)" "$(value compile.go.ms)") |"
echo "| Release build, $(cat "$work/project.txt") (ms) | $(value release.hex.ms) | $(value compile.go.ms) (Go) | $(ratio "$(value release.hex.ms)" "$(value compile.go.ms)") |"
echo "| Release rebuild after one module changed (ms) | $(value rerelease.hex.ms) | $(value rebuild.go.ms) (Go) | $(ratio "$(value rerelease.hex.ms)" "$(value rebuild.go.ms)") |"
echo "| Rebuild after one module changed (ms) | $(value rebuild.hex.ms) | $(value rebuild.go.ms) (Go) | $(ratio "$(value rebuild.hex.ms)" "$(value rebuild.go.ms)") |"
for test in plaintext json; do
    for c in ${CONNS:-64 256}; do
        h=$(value "http.$test.$c.hex.rps")
        g=$(value "http.$test.$c.go.rps")
        echo "| HTTP $test, $c connections (req/s) | $h | $g (Go) | $(ratio "$h" "$g") |"
    done
done
for c in ${CONNS:-64 256}; do
    h=$(value "update.$c.hex.rps")
    r=$(value "update.$c.rust.rps")
    g=$(value "update.$c.go.rps")
    echo "| Record update, $c connections (req/s) | $h | $r (Rust) | $(ratio "$h" "$r") |"
    echo "| Record update, $c connections (req/s) | $h | $g (Go) | $(ratio "$h" "$g") |"
done
if [[ -z ${SKIP_DB:-} ]]; then
    for engine in postgres sqlite; do
        for test in single queries20; do
            h=$(value "db.$engine.$test.8.hex.rps")
            g=$(value "db.$engine.$test.8.go.rps")
            echo "| Database $engine, $test, 8 workers (queries/s) | $h | $g (Go) | $(ratio "$h" "$g") |"
            q=$(value "db.$engine.$test.8.hexq.rps")
            echo "| Database $engine, $test, 8 workers, Query (queries/s) | $q | $h (Hex Sql.execute) | $(ratio "$q" "$h") |"
        done
    done
fi
echo
echo "HEX_STATS:"
grep -E '^(trees|json)\.hex\.' "$results" | grep -v '\.ms' | awk -F'\t' '{ printf "  %s = %s\n", $1, $2 }'
echo
echo "Arrays of records, $record_n records x 2 rounds, per record and round:"
for part in $record_parts; do
    a=$(value "records.$part.hex.allocated")
    b=$(value "records.$part.hex.bytes")
    awk -v p="$part" -v a="$a" -v b="$b" -v n="$((record_n * 2))" \
        'BEGIN { printf "  %s: %.2f allocations, %.1f bytes\n", p, a / n, b / n }'
done
