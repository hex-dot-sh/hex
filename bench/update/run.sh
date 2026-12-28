#!/usr/bin/env bash
# A handler that reads one JSON record, updates it, and sends it back
# (T194). With no arguments, every language. GUARDED=1 is Hex against Rust
# and Go, which bench/suite.sh records. Rust clones the record; Go changes
# the decoded struct in place.
#
#   bench/update/run.sh
#   DURATION=3s CONNS=64 bench/update/run.sh
#   GUARDED=1 bench/update/run.sh
#
# With RESULTS_UPDATE set, Hex, Rust and Go requests-per-second are added
# to that file as `name<TAB>value<TAB>unit` lines. Other languages are
# printed only, so a full run does not add names the baseline does not have.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
duration=${DURATION:-10s}
conns=${CONNS:-"64 256"}
rounds=${ROUNDS:-1}
work=$(mktemp -d)
pids=()
trap '{ kill "${pids[@]}" $(jobs -p) 2>/dev/null; wait; rm -rf "$work"; } 2>/dev/null || true' EXIT

# The body every server must accept, and the body it must send back.
body='{"id":7,"name":"widget","count":1,"note":"kept as it arrived","tags":["red","round"]}'
want='{"id":7,"name":"widget!","count":2,"note":"kept as it arrived","tags":["red","round"]}'

hex=${HEX_BIN:-$root/target/release/hex}
[[ -x $hex ]] || hex=$root/target/debug/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
[[ -n ${RESULTS_UPDATE:-} ]] && : >"$RESULTS_UPDATE"

(cd "$root/bench/update/go" && go build -o "$work/go-server" .)
(cd "$root/bench/load" && go build -o "$work/load" .)
(cd "$root/bench" && cargo build --release --quiet -p hex-bench-update)
mkdir -p "$work/hex"
cp -R "$root/bench/update/hex/src" "$root/bench/update/hex/hex.toml" "$work/hex/"
(cd "$work/hex" && "$hex" build --release >/dev/null 2>&1)

if [[ -z ${GUARDED:-} ]]; then
    if ! command -v dune >/dev/null 2>&1 && command -v opam >/dev/null 2>&1; then
        # shellcheck disable=SC1090
        eval "$(opam env --switch="${OCAML_SWITCH:-hex-bench}" 2>/dev/null)" || true
    fi
    if command -v dune >/dev/null 2>&1; then
        (cd "$root/bench" && dune build --profile release update/ocaml/server.exe) \
            || echo "ocaml: build failed, leaving it out" >&2
    fi
fi

# Answers once. Fails when the server is down or the JSON differs.
once() {
    local port=$1
    curl -sf -H 'content-type: application/json' -d "$body" "http://127.0.0.1:$port/update"
}

ready() {
    local port=$1
    local got
    for _ in $(seq 1 100); do
        got=$(once "$port" || true)
        if [[ $got == "$want" ]]; then
            return 0
        fi
        sleep 0.1
    done
    echo "the server on port $port answered: ${got:-nothing}" >&2
    return 1
}

if [[ -n ${GUARDED:-} ]]; then
    hex_port=18701
    rust_port=18702
    go_port=18703
    "$work/hex/bench-update" "$hex_port" >/dev/null 2>&1 &
    pids+=($!)
    "$root/bench/target/release/update" "$rust_port" >/dev/null 2>&1 &
    pids+=($!)
    "$work/go-server" "$go_port" >/dev/null 2>&1 &
    pids+=($!)
    ready "$hex_port"
    ready "$rust_port"
    ready "$go_port"
    name_of() {
        case $1 in
            hex) echo "Hex" ;;
            rust) echo "Rust (serde, clone)" ;;
            go) echo "Go $(go env GOVERSION | sed 's/go//') net/http" ;;
        esac
    }
    echo "| Server | Connections | Requests/s | p50 | p99 |"
    echo "| --- | ---: | ---: | ---: | ---: |"
    for c in $conns; do
        for server in hex rust go; do : >"$work/$server.txt"; done
        for _ in $(seq 1 "$rounds"); do
            "$work/load" -addr "127.0.0.1:$hex_port" -path /update -method POST -body "$body" -c "$c" -d "$duration" -w 2s >>"$work/hex.txt"
            "$work/load" -addr "127.0.0.1:$rust_port" -path /update -method POST -body "$body" -c "$c" -d "$duration" -w 2s >>"$work/rust.txt"
            "$work/load" -addr "127.0.0.1:$go_port" -path /update -method POST -body "$body" -c "$c" -d "$duration" -w 2s >>"$work/go.txt"
        done
        for server in hex rust go; do
            read -r rps _ _ p50 _ p99 _ < <(sort -n "$work/$server.txt" | sed -n "$(((rounds + 1) / 2))p")
            echo "| $(name_of "$server") | $c | $rps | $p50 | $p99 |"
            if [[ -n ${RESULTS_UPDATE:-} ]]; then
                printf 'update.%s.%s.rps\t%s\treq/s\n' "$c" "$server" "$rps" >>"$RESULTS_UPDATE"
            fi
        done
    done
    exit 0
fi

names=()
ports=()
add() {
    local name=$1 port=$2
    shift 2
    "$@" >/dev/null 2>&1 &
    pids+=($!)
    if ready "$port"; then
        names+=("$name")
        ports+=("$port")
    else
        echo "$name: leaving it out" >&2
        return 1
    fi
}
add hex 18711 "$work/hex/bench-update" 18711
add rust 18712 "$root/bench/target/release/update" 18712
add go 18713 "$work/go-server" 18713
if command -v node >/dev/null 2>&1; then
    add node 18714 node "$root/bench/update/node/server.js" 18714 || true
else
    echo "node: not installed, leaving it out" >&2
fi
if command -v bun >/dev/null 2>&1; then
    add bun 18715 bun "$root/bench/update/bun/server.js" 18715 || true
else
    echo "bun: not installed, leaving it out" >&2
fi
ocaml=$root/bench/_build/default/update/ocaml/server.exe
if [[ -x $ocaml ]]; then
    add ocaml 18716 "$ocaml" 18716 || true
else
    echo "ocaml: not built, leaving it out" >&2
fi

head="| Connections |"
sep="| ---: |"
for name in "${names[@]}"; do
    head="$head $name |"
    sep="$sep ---: |"
done
echo "$head"
echo "$sep"
for c in $conns; do
    for name in "${names[@]}"; do : >"$work/$name.txt"; done
    for _ in $(seq 1 "$rounds"); do
        for i in "${!names[@]}"; do
            "$work/load" -addr "127.0.0.1:${ports[$i]}" -path /update -method POST -body "$body" -c "$c" -d "$duration" -w 2s >>"$work/${names[$i]}.txt"
        done
    done
    row="| $c |"
    for name in "${names[@]}"; do
        read -r rps _ _ _ _ _ _ failed < <(sort -n "$work/$name.txt" | sed -n "$(((rounds + 1) / 2))p")
        [[ ${failed:-0} == 0 ]] || rps="$rps ($failed failed)"
        row="$row $rps |"
        if [[ -n ${RESULTS_UPDATE:-} && ($name == hex || $name == rust || $name == go) ]]; then
            printf 'update.%s.%s.rps\t%s\treq/s\n' "$c" "$name" "$rps" >>"$RESULTS_UPDATE"
        fi
    done
    echo "$row"
done
