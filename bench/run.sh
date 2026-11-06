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
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$work"' EXIT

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

echo "| Server | Test | Connections | Requests/s | p50 | p99 |"
echo "| --- | --- | --- | ---: | ---: | ---: |"
port=18600
for server in hex go; do
    case $server in
        hex) binary=$work/hex/bench-hex; name="Hex (M2, Cranelift)" ;;
        go) binary=$work/go-server; name="Go $(go env GOVERSION | sed 's/go//') net/http" ;;
    esac
    port=$((port + 1))
    start "$binary" "$port"
    for test in plaintext json; do
        for c in $conns; do
            result=$("$work/load" -addr "127.0.0.1:$port" -path "/$test" -c "$c" -d "$duration" -w 2s)
            read -r rps _ _ p50 _ p99 _ <<<"$result"
            echo "| $name | $test | $c | $rps | $p50 | $p99 |"
            if [[ -n ${RESULTS_HTTP:-} ]]; then
                printf 'http.%s.%s.%s.rps\t%s\treq/s\n' "$test" "$c" "$server" "$rps" >>"$RESULTS_HTTP"
            fi
        done
    done
    kill %1 2>/dev/null || true
    wait 2>/dev/null || true
done
