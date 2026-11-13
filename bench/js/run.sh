#!/usr/bin/env bash
# Hex against Bun and Node on the programs of the suite (bench/suite.sh):
# binary trees, JSON parse and print, and HTTP plaintext and JSON. Not part
# of the regression guard (T81); the numbers are recorded in docs/bench.
#
#   bench/js/run.sh                    # everything, about 15 minutes
#   SKIP_HTTP=1 bench/js/run.sh        # binary trees and JSON only
#
# Needs `bun`, `node`, `go`, `cargo` and a release `hex` (cargo build
# --release -p hex-cli -p hex-runtime). As in bench/suite.sh: times are the
# median of 5 runs with bench/rust `timeit`, start included; HTTP runs every
# server at once and takes them in turn, the median of ROUNDS rounds.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
js=$root/bench/js
depth=${DEPTH:-18} records=${RECORDS:-5000} rounds=${JSON_ROUNDS:-20} runs=${RUNS:-5}
work=$(mktemp -d)
pids=()
trap '{ kill "${pids[@]}"; wait; } 2>/dev/null; rm -rf "$work"' EXIT

hex=$root/target/release/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$root/target/release/libhex_runtime.a}
(cd "$root/bench/rust" && cargo build --release --quiet)
tools=$root/bench/rust/target/release
timeit=$tools/timeit
build_hex() { (cd "$(dirname "$1")" && "$hex" build --release "$(basename "$1")" >/dev/null 2>&1); }

echo "bun $(bun --version), node $(node --version), $(go env GOVERSION)"
echo "load: $(uptime | sed 's/.*load averages*: //')"

# Binary trees: the same output from all.
cp "$root/bench/trees/trees.hex" "$work/"
build_hex "$work/trees.hex"
want=$("$work/trees" 10)
for program in "$tools/trees 10" "node $js/trees.js 10" "bun $js/trees.js 10"; do
    if [[ $($program) != "$want" ]]; then
        echo "binary trees: $program prints something else" >&2
        exit 1
    fi
done

# JSON: the lengths printed, 100 bytes shorter for JavaScript (json.js).
"$tools/gen-json" "$records" >"$work/data.json"
cp "$root/bench/json/parse_print.hex" "$work/"
build_hex "$work/parse_print.hex"
echo "JSON lengths: hex $("$work/parse_print" "$work/data.json" 1), rust $("$tools/json" "$work/data.json" 1)," \
    "node $(node "$js/json.js" "$work/data.json" 1), bun $(bun "$js/json.js" "$work/data.json" 1)"

echo
echo "| Program | Hex | Rust | Node | Bun |"
echo "| --- | ---: | ---: | ---: | ---: |"
echo "| Binary trees, depth $depth (ms) | $("$timeit" -n "$runs" "$work/trees" "$depth") |" \
    "$("$timeit" -n "$runs" "$tools/trees" "$depth") |" \
    "$("$timeit" -n "$runs" node "$js/trees.js" "$depth") |" \
    "$("$timeit" -n "$runs" bun "$js/trees.js" "$depth") |"
echo "| Binary trees, leaves allocated (ms) | | |" \
    "$(LEAVES=1 "$timeit" -n "$runs" node "$js/trees.js" "$depth") |" \
    "$(LEAVES=1 "$timeit" -n "$runs" bun "$js/trees.js" "$depth") |"
echo "| JSON, $records records x $rounds (ms) | $("$timeit" -n "$runs" "$work/parse_print" "$work/data.json" "$rounds") |" \
    "$("$timeit" -n "$runs" "$tools/json" "$work/data.json" "$rounds") |" \
    "$("$timeit" -n "$runs" node "$js/json.js" "$work/data.json" "$rounds") |" \
    "$("$timeit" -n "$runs" bun "$js/json.js" "$work/data.json" "$rounds") |"
echo "| Start, empty program (ms) | $("$timeit" -n "$runs" "$work/trees" 1) | |" \
    "$("$timeit" -n "$runs" node -e 0) | $("$timeit" -n "$runs" bun -e 0) |"

# Wall time, CPU time and peak memory of one run.
cpu() {
    local name=$1
    shift
    /usr/bin/time -l "$@" 2>&1 >/dev/null | awk -v n="$name" '
        / real / { r = $1; u = $3; s = $5 }
        /maximum resident/ { m = $1 / 1048576 }
        END { printf "| %s | %.2f | %.2f | %.2f | %.0f |\n", n, r, u, s, m }'
}
if [[ $(uname -s) == Darwin ]]; then
    echo
    echo "| One run | Wall (s) | User (s) | Sys (s) | Peak memory (MB) |"
    echo "| --- | ---: | ---: | ---: | ---: |"
    cpu "Binary trees, Hex" "$work/trees" "$depth"
    cpu "Binary trees, Rust" "$tools/trees" "$depth"
    cpu "Binary trees, Node" node "$js/trees.js" "$depth"
    cpu "Binary trees, Bun" bun "$js/trees.js" "$depth"
    LEAVES=1 cpu "Binary trees, Node, leaves" node "$js/trees.js" "$depth"
    LEAVES=1 cpu "Binary trees, Bun, leaves" bun "$js/trees.js" "$depth"
    cpu "JSON, Hex" "$work/parse_print" "$work/data.json" "$rounds"
    cpu "JSON, Rust" "$tools/json" "$work/data.json" "$rounds"
    cpu "JSON, Node" node "$js/json.js" "$work/data.json" "$rounds"
    cpu "JSON, Bun" bun "$js/json.js" "$work/data.json" "$rounds"
fi

[[ -n ${SKIP_HTTP:-} ]] && exit 0

# HTTP, as bench/run.sh.
(cd "$root/bench/go" && go build -o "$work/go-server" .)
(cd "$root/bench/load" && go build -o "$work/load" .)
cp -R "$root/bench/hex" "$work/hex"
(cd "$work/hex" && "$hex" build --release >/dev/null 2>&1)
workers=${WORKERS:-$(sysctl -n hw.ncpu 2>/dev/null || nproc)}
start() {
    local port=$1
    shift
    "$@" >/dev/null 2>&1 &
    pids+=($!)
    for _ in $(seq 1 100); do
        curl -s -o /dev/null "http://127.0.0.1:$port/plaintext" && return
        sleep 0.1
    done
    echo "the server $* never answered" >&2
    exit 1
}
names=(hex go node node-cluster bun)
ports=(18801 18802 18803 18804 18805)
start 18801 "$work/hex/bench-hex" 18801
start 18802 "$work/go-server" 18802
start 18803 node "$js/server.js" 18803
start 18804 env CLUSTER="$workers" node "$js/server.js" 18804
start 18805 bun "$js/server.js" 18805
sleep 1

http_rounds=${ROUNDS:-3}
echo
echo "HTTP: $http_rounds rounds of ${DURATION:-5s}, Node cluster with $workers workers; load: $(uptime | sed 's/.*load averages*: //')"
echo
echo "| Test | Connections | Hex | Go | Node | Node cluster | Bun |"
echo "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"
for test in plaintext json; do
    for c in ${CONNS:-64 256}; do
        for name in "${names[@]}"; do : >"$work/$name.txt"; done
        for _ in $(seq 1 "$http_rounds"); do
            for i in "${!names[@]}"; do
                "$work/load" -addr "127.0.0.1:${ports[$i]}" -path "/$test" -c "$c" \
                    -d "${DURATION:-5s}" -w 2s >>"$work/${names[$i]}.txt"
            done
        done
        row="| $test | $c |"
        for name in "${names[@]}"; do
            read -r rps _ _ _ _ _ _ failed < <(sort -n "$work/$name.txt" | sed -n "$(((http_rounds + 1) / 2))p")
            [[ $failed == 0 ]] || rps="$rps ($failed failed)"
            row="$row $rps |"
        done
        echo "$row"
    done
done
echo
echo "load at the end: $(uptime | sed 's/.*load averages*: //')"
