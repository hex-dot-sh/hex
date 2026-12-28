#!/usr/bin/env bash
# HTTP/1.1 plaintext and JSON. With no arguments, every language. GUARDED=1
# is only Hex against Go, which bench/suite.sh records.
#
#   bench/http/run.sh                  # 10 s per run, 64 and 256 connections
#   DURATION=3s CONNS=64 bench/http/run.sh
#   GUARDED=1 bench/http/run.sh        # Hex and Go, for the regression guard
#
# With RESULTS_HTTP set, Hex and Go requests-per-second are added to that
# file as `name<TAB>value<TAB>unit` lines. Other languages are printed only,
# so a full run does not add names the baseline does not have.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
duration=${DURATION:-10s}
conns=${CONNS:-"64 256"}
rounds=${ROUNDS:-1}
work=$(mktemp -d)
pids=()
trap '{ kill "${pids[@]}" $(jobs -p) 2>/dev/null; wait; rm -rf "$work"; } 2>/dev/null || true' EXIT

hex=${HEX_BIN:-$root/target/release/hex}
[[ -x $hex ]] || hex=$root/target/debug/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
[[ -n ${RESULTS_HTTP:-} ]] && : >"$RESULTS_HTTP"

(cd "$root/bench/http/go" && go build -o "$work/go-server" .)
(cd "$root/bench/load" && go build -o "$work/load" .)
mkdir -p "$work/hex"
cp -R "$root/bench/http/hex/src" "$root/bench/http/hex/hex.toml" "$work/hex/"
(cd "$work/hex" && "$hex" build --release >/dev/null 2>&1)

if [[ -z ${GUARDED:-} ]]; then
    (cd "$root/bench" && cargo build --release --quiet -p hex-bench-http)
    if ! command -v dune >/dev/null 2>&1 && command -v opam >/dev/null 2>&1; then
        # shellcheck disable=SC1090
        eval "$(opam env --switch="${OCAML_SWITCH:-hex-bench}" 2>/dev/null)" || true
    fi
    if command -v dune >/dev/null 2>&1; then
        (cd "$root/bench" && dune build --profile release http/ocaml/server.exe) \
            || echo "ocaml: build failed, leaving it out" >&2
    fi
fi

start() {
    local port=$1
    shift
    "$@" >/dev/null 2>&1 &
    pids+=($!)
    for _ in $(seq 1 100); do
        if curl -sf -o /dev/null "http://127.0.0.1:$port/plaintext"; then
            return 0
        fi
        sleep 0.1
    done
    return 1
}

# The guarded run keeps the old client: curl, then the load generator.
# The probe above would count a request before the measurement. GUARDED
# uses curl, as bench/run.sh did.
guard_start() {
    local bin=$1 port=$2
    "$bin" "$port" >/dev/null 2>&1 &
    pids+=($!)
    for _ in $(seq 1 100); do
        if curl -s -o /dev/null "http://127.0.0.1:$port/plaintext"; then
            return
        fi
        sleep 0.1
    done
    echo "the server $bin never answered" >&2
    exit 1
}

if [[ -n ${GUARDED:-} ]]; then
    hex_port=18601
    go_port=18602
    guard_start "$work/hex/bench-hex" "$hex_port"
    guard_start "$work/go-server" "$go_port"
    go_name="Go $(go env GOVERSION | sed 's/go//') net/http"
    name_of() { if [[ $1 == hex ]]; then echo "Hex (M3, LLVM)"; else echo "$go_name"; fi; }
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
                read -r rps _ _ p50 _ p99 _ < <(sort -n "$work/$server.txt" | sed -n "$(((rounds + 1) / 2))p")
                echo "| $(name_of "$server") | $test | $c | $rps | $p50 | $p99 |"
                if [[ -n ${RESULTS_HTTP:-} ]]; then
                    printf 'http.%s.%s.%s.rps\t%s\treq/s\n' "$test" "$c" "$server" "$rps" >>"$RESULTS_HTTP"
                fi
            done
        done
    done
    exit 0
fi

workers=${WORKERS:-$(sysctl -n hw.ncpu 2>/dev/null || nproc)}
names=()
ports=()
add() {
    local name=$1 port=$2
    shift 2
    if start "$port" "$@"; then
        names+=("$name")
        ports+=("$port")
    else
        echo "$name: the server never answered, leaving it out" >&2
        return 1
    fi
}
add hex 18611 "$work/hex/bench-hex" 18611
add go 18612 "$work/go-server" 18612
add rust 18613 "$root/bench/target/release/http" 18613 || true
if command -v node >/dev/null 2>&1; then
    add node 18614 node "$root/bench/http/node/server.js" 18614 || true
    add node-cluster 18615 env CLUSTER="$workers" node "$root/bench/http/node/server.js" 18615 || true
else
    echo "node: not installed, leaving it out" >&2
fi
if command -v bun >/dev/null 2>&1; then
    add bun 18616 bun "$root/bench/http/bun/server.js" 18616 || true
else
    echo "bun: not installed, leaving it out" >&2
fi
ocaml=$root/bench/_build/default/http/ocaml/server.exe
if [[ -x $ocaml ]]; then
    add ocaml 18617 "$ocaml" 18617 || true
    add ocaml-domains 18618 env DOMAINS="$workers" "$ocaml" 18618 || true
else
    echo "ocaml: not built, leaving it out" >&2
fi

head="| Test | Connections |"
sep="| --- | ---: |"
for name in "${names[@]}"; do
    head="$head $name |"
    sep="$sep ---: |"
done
echo "$head"
echo "$sep"
for test in plaintext json; do
    for c in $conns; do
        for name in "${names[@]}"; do : >"$work/$name.txt"; done
        for _ in $(seq 1 "$rounds"); do
            for i in "${!names[@]}"; do
                "$work/load" -addr "127.0.0.1:${ports[$i]}" -path "/$test" -c "$c" -d "$duration" -w 2s >>"$work/${names[$i]}.txt"
            done
        done
        row="| $test | $c |"
        for name in "${names[@]}"; do
            read -r rps _ _ _ _ _ _ failed < <(sort -n "$work/$name.txt" | sed -n "$(((rounds + 1) / 2))p")
            [[ ${failed:-0} == 0 ]] || rps="$rps ($failed failed)"
            row="$row $rps |"
            if [[ -n ${RESULTS_HTTP:-} && ($name == hex || $name == go) ]]; then
                printf 'http.%s.%s.%s.rps\t%s\treq/s\n' "$test" "$c" "$name" "$rps" >>"$RESULTS_HTTP"
            fi
        done
        echo "$row"
    done
done
