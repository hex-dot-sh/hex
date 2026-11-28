#!/usr/bin/env bash
# WebSockets (after T214): Hex against Go, Node, Bun and Rust, each with its
# usual WebSocket server, without permessage-deflate.
#
#   bench/ws/run.sh
#   DURATION=3s CONNS=64 IDLE=5000 MEMBERS=500 bench/ws/run.sh
#   SERVERS="hex go" bench/ws/run.sh
#
# Every server is started afresh for each of:
# - echo: CONNS connections (64 and 256), each sending a 32-byte text
#   message and waiting for it back, for DURATION after a 2 s warm-up:
#   messages per second and the round trip's p50 and p99;
# - idle: IDLE connections (10000) held open: the server's resident
#   memory before, with them and after they close, and the growth per
#   connection;
# - room: MEMBERS connections (1000) in a room, and one message at a time
#   from one of them to all, 200 times: messages delivered per second and
#   the time until the last member has it (p50, p99).
#
# Hex, Go and Rust use every core; Node and Bun one. The load generator
# (bench/ws/load) runs on the same machine. HEX names the `hex` to build
# with (target/release/hex unless given), HEX_RUNTIME_LIB its runtime.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
duration=${DURATION:-5s}
conns=${CONNS:-"64 256"}
idle=${IDLE:-10000}
members=${MEMBERS:-1000}
servers=${SERVERS:-"hex go rust node bun"}
hex=${HEX:-$root/target/release/hex}
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
work=$(mktemp -d)
server=
trap '{ [[ -n $server ]] && kill "$server"; rm -rf "$work"; } 2>/dev/null || true' EXIT
# Room for IDLE connections on both ends; servers inherit it.
ulimit -n "$(ulimit -Hn | sed 's/unlimited/1048576/')" 2>/dev/null || ulimit -n 65536

(cd "$root/bench/ws/load" && go build -o "$work/load" .)
for name in $servers; do
    case $name in
        hex)
            mkdir -p "$work/hex"
            cp -R "$root/bench/ws/hex/src" "$root/bench/ws/hex/hex.toml" "$work/hex/"
            (cd "$work/hex" && "$hex" build --release >/dev/null)
            ;;
        go) (cd "$root/bench/ws/go" && go build -o "$work/go-ws" .) ;;
        rust) (cd "$root/bench" && cargo build --release --quiet -p hex-bench-ws) ;;
        node) [[ -d $root/bench/ws/node/node_modules ]] || (cd "$root/bench/ws/node" && npm ci --silent) ;;
        bun) command -v bun >/dev/null ;;
    esac
done

command_of() {
    case $1 in
        hex) echo "$work/hex/bench-ws" ;;
        go) echo "$work/go-ws" ;;
        rust) echo "$root/bench/target/release/ws" ;;
        node) echo "node $root/bench/ws/node/server.js" ;;
        bun) echo "bun $root/bench/ws/bun/server.js" ;;
    esac
}

port=18800
start() {
    port=$((port + 1))
    # shellcheck disable=SC2046
    $(command_of "$1") "$port" >/dev/null 2>&1 &
    server=$!
    for _ in $(seq 1 100); do
        nc -z 127.0.0.1 "$port" 2>/dev/null && return 0
        sleep 0.1
    done
    echo "$1: the server never listened" >&2
    exit 1
}
stop() {
    kill "$server" 2>/dev/null || true
    wait "$server" 2>/dev/null || true
    server=
    # The client's ports in TIME_WAIT, which a run of thousands of
    # connections could run out of, drain first.
    while [[ $(netstat -an -p tcp 2>/dev/null | grep -c TIME_WAIT) -gt 1000 ]]; do
        sleep 1
    done
}

echo "| Server | Connections | Messages/s | p50 | p99 | Failed |"
echo "| --- | ---: | ---: | ---: | ---: | ---: |"
for name in $servers; do
    for c in $conns; do
        start "$name"
        read -r rate p50 p99 failed < <("$work/load" -addr "127.0.0.1:$port" -mode echo -c "$c" -d "$duration")
        echo "| $name | $c | $rate | $p50 | $p99 | $failed |"
        stop
    done
done
echo
echo "| Server | Open | RSS before | RSS with them | RSS after | KB per connection | Failed |"
echo "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"
for name in $servers; do
    start "$name"
    read -r open before held after per failed < <("$work/load" -addr "127.0.0.1:$port" -mode idle -n "$idle" -pid "$server")
    echo "| $name | $open | $((before / 1024)) MB | $((held / 1024)) MB | $((after / 1024)) MB | $per | $failed |"
    stop
done
echo
echo "| Server | Members | Delivered/s | Fan-out p50 | Fan-out p99 |"
echo "| --- | ---: | ---: | ---: | ---: |"
for name in $servers; do
    start "$name"
    read -r rate p50 p99 note < <("$work/load" -addr "127.0.0.1:$port" -mode room -n "$members" -k 200)
    echo "| $name | $members | $rate | $p50 | $p99 |${note#0}"
    stop
done
