#!/usr/bin/env bash
# JSON parse and print, every language. Not part of the regression guard.
# Hex and Rust must print the same length. Go, JavaScript and OCaml may
# differ where a float is spelled differently, and those lengths are printed
# before the table.
#
#   bench/json/run.sh
#   RECORDS=200 ROUNDS=1 RUNS=1 bench/json/run.sh
#
# Wall, user, system and peak memory of one run are written to
# bench/profile.tsv (rows json.*).
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
# shellcheck disable=SC1091
source "$root/bench/profile.sh"
records=${RECORDS:-5000}
rounds=${ROUNDS:-20}
runs=${RUNS:-5}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

hex=$root/target/release/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$root/target/release/libhex_runtime.a}
(cd "$root/bench" && cargo build --release --quiet -p hex-bench-tools -p hex-bench-json)
tools=$root/bench/target/release
timeit=$tools/timeit
(cd "$root/bench/json/go" && go build -o "$work/json-go" .)
"$tools/gen-json" "$records" >"$work/data.json"
cp "$root/bench/json/hex/parse_print.hex" "$work/"
(cd "$work" && "$hex" build --release parse_print.hex >/dev/null 2>&1)

if ! command -v dune >/dev/null 2>&1 && command -v opam >/dev/null 2>&1; then
    # shellcheck disable=SC1090
    eval "$(opam env --switch="${OCAML_SWITCH:-hex-bench}" 2>/dev/null)" || true
fi
ocaml=
if command -v dune >/dev/null 2>&1 \
    && (cd "$root/bench" && dune build --profile release json/ocaml/json.exe); then
    ocaml=$root/bench/_build/default/json/ocaml/json.exe
fi

hex_len=$("$work/parse_print" "$work/data.json" 1)
rust_len=$("$tools/json" "$work/data.json" 1)
mimalloc_len=$("$tools/json-mimalloc" "$work/data.json" 1)
if [[ $hex_len != "$rust_len" || $rust_len != "$mimalloc_len" ]]; then
    echo "the JSON benchmarks print different lengths" >&2
    exit 1
fi
echo -n "JSON lengths: hex $hex_len, rust $rust_len, rust mimalloc $mimalloc_len, go $("$work/json-go" "$work/data.json" 1)"
if command -v node >/dev/null 2>&1; then
    echo -n ", node $(node "$root/bench/json/node/json.js" "$work/data.json" 1)"
fi
if command -v bun >/dev/null 2>&1; then
    echo -n ", bun $(bun "$root/bench/json/bun/json.js" "$work/data.json" 1)"
fi
if [[ -n $ocaml ]]; then
    echo -n ", ocaml $("$ocaml" "$work/data.json" 1)"
fi
echo

echo "| Program | Hex | Rust | Rust mimalloc | Go | Node | Bun | OCaml |"
echo "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
row="| JSON, $records records x $rounds (ms) | $("$timeit" -n "$runs" "$work/parse_print" "$work/data.json" "$rounds") |"
row="$row $("$timeit" -n "$runs" "$tools/json" "$work/data.json" "$rounds") |"
row="$row $("$timeit" -n "$runs" "$tools/json-mimalloc" "$work/data.json" "$rounds") |"
row="$row $("$timeit" -n "$runs" "$work/json-go" "$work/data.json" "$rounds") |"
if command -v node >/dev/null 2>&1; then
    row="$row $("$timeit" -n "$runs" node "$root/bench/json/node/json.js" "$work/data.json" "$rounds") |"
else
    row="$row |"
fi
if command -v bun >/dev/null 2>&1; then
    row="$row $("$timeit" -n "$runs" bun "$root/bench/json/bun/json.js" "$work/data.json" "$rounds") |"
else
    row="$row |"
fi
if [[ -n $ocaml ]]; then
    row="$row $("$timeit" -n "$runs" "$ocaml" "$work/data.json" "$rounds") |"
else
    row="$row |"
fi
echo "$row"

echo
echo "resources: $profile"
echo "| One run | Wall (s) | User (s) | Sys (s) | Peak memory (MB) |"
echo "| --- | ---: | ---: | ---: | ---: |"
profile_reset json
profile_one json.hex "JSON, Hex" "$work/parse_print" "$work/data.json" "$rounds"
profile_one json.rust "JSON, Rust" "$tools/json" "$work/data.json" "$rounds"
profile_one json.rust-mimalloc "JSON, Rust mimalloc" "$tools/json-mimalloc" "$work/data.json" "$rounds"
profile_one json.go "JSON, Go" "$work/json-go" "$work/data.json" "$rounds"
if command -v node >/dev/null 2>&1; then
    profile_one json.node "JSON, Node" node "$root/bench/json/node/json.js" "$work/data.json" "$rounds"
fi
if command -v bun >/dev/null 2>&1; then
    profile_one json.bun "JSON, Bun" bun "$root/bench/json/bun/json.js" "$work/data.json" "$rounds"
fi
if [[ -n $ocaml ]]; then
    profile_one json.ocaml "JSON, OCaml" "$ocaml" "$work/data.json" "$rounds"
fi
