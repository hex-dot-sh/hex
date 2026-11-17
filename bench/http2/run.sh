#!/usr/bin/env bash
# HTTP/2 over TLS 1.3, plaintext and JSON, every language. Not part of the
# regression guard. One local certificate is shared. The client offers only
# h2 and fails a connection that negotiates anything else.
#
#   bench/http2/run.sh
#   DURATION=3s CONNS=8 bench/http2/run.sh
#
# Needs openssl. A language whose server never answers h2 is left out.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
duration=${DURATION:-10s}
conns=${CONNS:-"64 256"}
rounds=${ROUNDS:-1}
work=$(mktemp -d)
pids=()
trap '{ kill "${pids[@]}" $(jobs -p) 2>/dev/null; wait; rm -rf "$work"; } 2>/dev/null || true' EXIT

openssl req -x509 -newkey rsa:2048 -keyout "$work/key.pem" -out "$work/cert.pem" \
    -days 1 -nodes -subj "/CN=localhost" >/dev/null 2>&1

hex=$root/target/release/hex
[[ -x $hex ]] || hex=$root/target/debug/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
(cd "$root/bench" && cargo build --release --quiet -p hex-bench-http2)
(cd "$root/bench/http2/go" && go build -o "$work/go-server" .)
(cd "$root/bench/http2/load" && go build -o "$work/load" .)
mkdir -p "$work/hex"
cp -R "$root/bench/http2/hex/src" "$root/bench/http2/hex/hex.toml" "$work/hex/"
(cd "$work/hex" && "$hex" build --release >/dev/null 2>&1)

if ! command -v dune >/dev/null 2>&1 && command -v opam >/dev/null 2>&1; then
    # shellcheck disable=SC1090
    eval "$(opam env --switch="${OCAML_SWITCH:-hex-bench}" 2>/dev/null)" || true
fi
ocaml=
if command -v dune >/dev/null 2>&1 \
    && (cd "$root/bench" && dune build --profile release http2/ocaml/server.exe); then
    ocaml=$root/bench/_build/default/http2/ocaml/server.exe
fi

answers() {
    "$work/load" -addr "127.0.0.1:$1" -path /plaintext -c 1 -d 200ms -w 0s >/dev/null 2>&1
}

start() {
    local port=$1
    shift
    "$@" >/dev/null 2>&1 &
    pids+=($!)
    for _ in $(seq 1 50); do
        if answers "$port"; then
            return 0
        fi
        sleep 0.1
    done
    return 1
}

names=()
ports=()
add() {
    local name=$1 port=$2
    shift 2
    if start "$port" "$@"; then
        names+=("$name")
        ports+=("$port")
    else
        echo "$name: no HTTP/2 answer, leaving it out" >&2
        return 1
    fi
}

cert=$work/cert.pem
key=$work/key.pem
add hex 18443 "$work/hex/bench-http2" 18443 "$cert" "$key"
add go 18444 "$work/go-server" 18444 "$cert" "$key"
add rust 18445 "$root/bench/target/release/http2" 18445 "$cert" "$key" || true
if command -v node >/dev/null 2>&1; then
    add node 18446 node "$root/bench/http2/node/server.js" 18446 "$cert" "$key" || true
fi
if command -v bun >/dev/null 2>&1; then
    add bun 18447 bun "$root/bench/http2/bun/server.js" 18447 "$cert" "$key" || true
fi
if [[ -n $ocaml ]]; then
    add ocaml 18448 "$ocaml" 18448 "$cert" "$key" || true
fi

if [[ ${#names[@]} -eq 0 ]]; then
    echo "no HTTP/2 server answered" >&2
    exit 1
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
                "$work/load" -addr "127.0.0.1:${ports[$i]}" -path "/$test" -c "$c" -d "$duration" -w 2s >>"$work/${names[$i]}.txt" || true
            done
        done
        row="| $test | $c |"
        for name in "${names[@]}"; do
            if [[ ! -s $work/$name.txt ]]; then
                row="$row |"
                continue
            fi
            read -r rps _ _ _ _ _ _ failed < <(sort -n "$work/$name.txt" | sed -n "$(((rounds + 1) / 2))p")
            [[ ${failed:-0} == 0 ]] || rps="$rps ($failed failed)"
            row="$row $rps |"
        done
        echo "$row"
    done
done
