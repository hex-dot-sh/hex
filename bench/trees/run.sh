#!/usr/bin/env bash
# Binary trees, every language, against the Hex program. Not part of the
# regression guard; bench/suite.sh still times only Hex and Rust.
#
#   bench/trees/run.sh
#   DEPTH=10 RUNS=1 bench/trees/run.sh
#
# Wall, user, system and peak memory of one run are written to
# bench/profile.tsv (rows trees.*). A language whose tool is missing is
# left out. Programs that run must print the same text as Hex at depth 10.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
# shellcheck disable=SC1091
source "$root/bench/profile.sh"
depth=${DEPTH:-18}
runs=${RUNS:-5}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

hex=$root/target/release/hex
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$root/target/release/libhex_runtime.a}
(cd "$root/bench" && cargo build --release --quiet -p hex-bench-tools -p hex-bench-trees)
tools=$root/bench/target/release
timeit=$tools/timeit
(cd "$root/bench/trees/go" && go build -o "$work/trees-go" .)
cp "$root/bench/trees/hex/trees.hex" "$work/"
(cd "$work" && "$hex" build --release trees.hex >/dev/null 2>&1)

if ! command -v dune >/dev/null 2>&1 && command -v opam >/dev/null 2>&1; then
    # shellcheck disable=SC1090
    eval "$(opam env --switch="${OCAML_SWITCH:-hex-bench}" 2>/dev/null)" || true
fi
ocaml=
if command -v dune >/dev/null 2>&1 \
    && (cd "$root/bench" && dune build --profile release trees/ocaml/trees.exe tools/ocaml/empty.exe); then
    ocaml=$root/bench/_build/default/trees/ocaml/trees.exe
    empty=$root/bench/_build/default/tools/ocaml/empty.exe
fi

want=$("$work/trees" 10)
check_out() {
    local name=$1
    shift
    local got
    got=$("$@")
    if [[ $got != "$want" ]]; then
        echo "binary trees: $name prints something else" >&2
        exit 1
    fi
}
check_out rust "$tools/trees" 10
check_out rust-mimalloc "$tools/trees-mimalloc" 10
check_out go "$work/trees-go" 10
if command -v node >/dev/null 2>&1; then
    check_out node node "$root/bench/trees/node/trees.js" 10
fi
if command -v bun >/dev/null 2>&1; then
    check_out bun bun "$root/bench/trees/bun/trees.js" 10
fi
if [[ -n $ocaml ]]; then
    check_out ocaml "$ocaml" 10
fi

cell() {
    if [[ -n $1 ]]; then printf '%s' "$1"; else printf ''; fi
}
echo "| Program | Hex | Rust | Rust mimalloc | Go | Node | Bun | OCaml |"
echo "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
row="| Binary trees, depth $depth (ms) | $("$timeit" -n "$runs" "$work/trees" "$depth") |"
row="$row $("$timeit" -n "$runs" "$tools/trees" "$depth") |"
row="$row $("$timeit" -n "$runs" "$tools/trees-mimalloc" "$depth") |"
row="$row $("$timeit" -n "$runs" "$work/trees-go" "$depth") |"
if command -v node >/dev/null 2>&1; then
    row="$row $("$timeit" -n "$runs" node "$root/bench/trees/node/trees.js" "$depth") |"
else
    row="$row |"
fi
if command -v bun >/dev/null 2>&1; then
    row="$row $("$timeit" -n "$runs" bun "$root/bench/trees/bun/trees.js" "$depth") |"
else
    row="$row |"
fi
if [[ -n $ocaml ]]; then
    row="$row $("$timeit" -n "$runs" "$ocaml" "$depth") |"
else
    row="$row |"
fi
echo "$row"

leaves="| Binary trees, leaves allocated (ms) | | | | |"
if command -v node >/dev/null 2>&1; then
    leaves="$leaves $(LEAVES=1 "$timeit" -n "$runs" node "$root/bench/trees/node/trees.js" "$depth") |"
else
    leaves="$leaves |"
fi
if command -v bun >/dev/null 2>&1; then
    leaves="$leaves $(LEAVES=1 "$timeit" -n "$runs" bun "$root/bench/trees/bun/trees.js" "$depth") |"
else
    leaves="$leaves |"
fi
if [[ -n $ocaml ]]; then
    leaves="$leaves $(LEAVES=1 "$timeit" -n "$runs" "$ocaml" "$depth") |"
else
    leaves="$leaves |"
fi
echo "$leaves"

start="| Start, empty program (ms) | $("$timeit" -n "$runs" "$work/trees" 1) | | | |"
if command -v node >/dev/null 2>&1; then
    start="$start $("$timeit" -n "$runs" node -e 0) |"
else
    start="$start |"
fi
if command -v bun >/dev/null 2>&1; then
    start="$start $("$timeit" -n "$runs" bun -e 0) |"
else
    start="$start |"
fi
if [[ -n ${empty:-} ]]; then
    start="$start $("$timeit" -n "$runs" "$empty") |"
else
    start="$start |"
fi
echo "$start"

echo
echo "resources: $profile"
echo "| One run | Wall (s) | User (s) | Sys (s) | Peak memory (MB) |"
echo "| --- | ---: | ---: | ---: | ---: |"
profile_reset trees
profile_one trees.hex "Binary trees, Hex" "$work/trees" "$depth"
profile_one trees.rust "Binary trees, Rust" "$tools/trees" "$depth"
profile_one trees.rust-mimalloc "Binary trees, Rust mimalloc" "$tools/trees-mimalloc" "$depth"
profile_one trees.go "Binary trees, Go" "$work/trees-go" "$depth"
if command -v node >/dev/null 2>&1; then
    profile_one trees.node "Binary trees, Node" node "$root/bench/trees/node/trees.js" "$depth"
fi
if command -v bun >/dev/null 2>&1; then
    profile_one trees.bun "Binary trees, Bun" bun "$root/bench/trees/bun/trees.js" "$depth"
fi
if [[ -n $ocaml ]]; then
    profile_one trees.ocaml "Binary trees, OCaml" "$ocaml" "$depth"
fi
