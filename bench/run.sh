#!/usr/bin/env bash
# The first benchmark of M2 (T78): TechEmpower-style plaintext and JSON,
# Hex (bench/hex) against Go's net/http (bench/go), with the load generator
# in bench/load, on this machine. Prints a Markdown table.
#
#   bench/run.sh                 # 10 s per run, 64 and 256 connections
#   DURATION=3s CONNS=64 bench/run.sh
#
# With RESULTS_HTTP set, each requests-per-second is also added to that
# file as a `name<TAB>value<TAB>unit` line (bench/suite.sh, T80).
#
# Needs `go` and a built `hex` (target/release or target/debug). The load
# generator shares the machine with the server, so the numbers compare the
# two servers here; they are not absolute.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
duration=${DURATION:-10s}
conns=${CONNS:-"64 256"}
work=$(mktemp -d)
trap '{ kill $(jobs -p); wait; } 2>/dev/null; rm -rf "$work"' EXIT

hex=$root/target/release/hex
[[ -x $hex ]] || hex=$root/target/debug/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
[[ -n ${RESULTS_HTTP:-} ]] && : >"$RESULTS_HTTP"

(cd "$root/bench/go" && go build -o "$work/go-server" .)
(cd "$root/bench/load" && go build -o "$work/load" .)
cp -R "$root/bench/hex" "$work/hex"
(cd "$work/hex" && "$hex" build --release >/dev/null 2>&1)

# Starts `$1` on port `$2` and waits until it answers.
start() {
    "$1" "$2" >/dev/null 2>&1 &
    for _ in $(seq 1 100); do
        if curl -s -o /dev/null "http://127.0.0.1:$2/plaintext"; then
            return
        fi
        sleep 0.1
    done
    echo "the server $1 never answered" >&2
    exit 1
}

rounds=${ROUNDS:-1}
hex_port=18601
go_port=18602
start "$work/hex/bench-hex" "$hex_port"
start "$work/go-server" "$go_port"
go_name="Go $(go env GOVERSION | sed 's/go//') net/http"
name_of() { if [[ $1 == hex ]]; then echo "Hex (M3, Cranelift)"; else echo "$go_name"; fi; }

# The two servers run at once, and each measurement takes Hex then Go, so
# both see the same machine; with ROUNDS > 1 each number is the median of
# that many rounds (T81).
echo "| Server | Test | Connections | Requests/s | p50 | p99 |"
echo "| --- | --- | --- | ---: | ---: | ---: |"
for test in plaintext json; do
    for c in $conns; do
        : >"$work/hex.txt"
        : >"$work/go.txt"
        for _ in $(seq 1 "$rounds"); do
            "$work/load" -addr "127.0.0.1:$hex_port" -path "/$test" -c "$c" -d "$duration" -w 2s >>"$work/hex.txt"
            "$work/load" -addr "127.0.0.1:$go_port" -path "/$test" -c "$c" -d "$duration" -w 2s >>"$work/go.txt"
        done
        for server in hex go; do
            # The run with the median requests per second.
            read -r rps _ _ p50 _ p99 _ < <(sort -n "$work/$server.txt" | sed -n "$(((rounds + 1) / 2))p")
            echo "| $(name_of "$server") | $test | $c | $rps | $p50 | $p99 |"
            if [[ -n ${RESULTS_HTTP:-} ]]; then
                printf 'http.%s.%s.%s.rps\t%s\treq/s\n' "$test" "$c" "$server" "$rps" >>"$RESULTS_HTTP"
            fi
        done
    done
done
