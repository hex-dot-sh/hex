#!/usr/bin/env bash
# Hex against Blood (docs/bench/blood.md): builds the same programs in both
# languages, with Rust's from bench/ as a third column, then measures them
# one after another. macOS only: the counts come from `/usr/bin/time -l`.
#
#   BLOOD=<path of blood> HEX_BIN=<path of a release hex> bench/blood/run.sh [cpu|build|http|api]
#
# libhex_runtime.a must be beside HEX_BIN. Everything else, Blood's cache and
# its home folder too, goes in $WORK (a new temporary folder when not set).
# Building `web` and `api` downloads Blood's packages from GitHub.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
here=$root/bench/blood
part=${1:-all}
blood=${BLOOD:?the path of blood}
hex=${HEX_BIN:?the path of a release hex}
work=${WORK:-$(mktemp -d)}
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
mkdir -p "$work"/{bin/hex,bin/blood,bin/rust,hex,home}
echo "work folder: $work"
echo "$("$hex" --version); $(HOME=$work/home BLOOD_TOOLCHAIN=local "$blood" --version)"

(cd "$root/bench" && cargo build --release --quiet -p hex-bench-tools -p hex-bench-trees -p hex-bench-json -p hex-bench-records)
cp "$root"/bench/target/release/{trees-mimalloc,json-mimalloc,records} "$work/bin/rust/"
"$root/bench/target/release/gen-json" 5000 >"$work/data.json"

# A file named json.hex would hide the built-in module `Json`: `b_` avoids that.
build_hex() {
    cp "$root/bench/$2" "$work/hex/b_$1.hex"
    (cd "$work/hex" && "$hex" build --release "b_$1.hex" >/dev/null && mv "b_$1" "$work/bin/hex/$1")
}
build_blood() {
    HOME=$work/home BLOOD_TOOLCHAIN=local BLOOD_CACHE_DIR=$work/cache \
        "$blood" build --release "$1" -o "$work/bin/blood/$2" >/dev/null
}

if [[ $part == all || $part == cpu ]]; then
    build_hex trees trees/hex/trees.hex
    build_hex json json/hex/parse_print.hex
    build_hex typed blood/hex/typed_json.hex
    build_hex iter iter/hex/chain.hex
    build_hex records records/hex/records.hex
    build_hex map micro/map/main.hex
    build_hex strings micro/str/main.hex
    build_hex tasks blood/hex/tasks.hex
    build_hex hello micro/hello/main.hex
    cp -R "$here/programs" "$work/programs"
    for name in trees json typed iter records map strings tasks hello; do
        (cd "$work/programs" && build_blood "hexbench.$name.main" "$name")
    done
    python3 -I "$here/cpu.py" "$work/bin" "$work/data.json" "${ROUNDS:-5}"
fi

if [[ $part == all || $part == build ]]; then
    "$root/bench/target/release/gen-project" "$work/big-hex" "$work/big-go" "${LINES_OF_HEX:-100000}"
    modules=$(find "$work/big-hex/src" -name 'part*.hex' | wc -l)
    python3 -I "$here/gen_project.py" "$work/big-blood" "$((modules))"
    python3 -I "$here/build.py" "$hex" "$work/big-hex" "$blood" "$work/big-blood" "$work/build" "${ROUNDS:-3}"
fi

if [[ $part == all || $part == http ]]; then
    (cd "$root/bench/load" && go build -o "$work/load" .)
    for name in http update; do
        mkdir -p "$work/hex-$name"
        cp -R "$root/bench/$name/hex/src" "$root/bench/$name/hex/hex.toml" "$work/hex-$name/"
        (cd "$work/hex-$name" && "$hex" build --release >/dev/null)
    done
    cp "$work/hex-http/bench-hex" "$work/bin/hex/web-http"
    cp "$work/hex-update/bench-update" "$work/bin/hex/web-update"
    cp -R "$here/web" "$work/web"
    (cd "$work/web" && build_blood hexbenchweb.main web)
    python3 -I "$here/http.py" "$work/bin" "$work/load" 3 "${ROUNDS:-3}"
fi

if [[ $part == all || $part == api ]]; then
    (cd "$root/bench/load" && go build -o "$work/load" .)
    cp -R "$here/hex/api" "$work/hex-api"
    (cd "$work/hex-api" && "$hex" build --release >/dev/null)
    cp -R "$here/api" "$work/api"
    (cd "$work/api" && build_blood hexbenchapi.main api)
    for kind in sql http; do
        python3 -I "$here/api.py" "$work" "$work/load" "$kind" "hex=$work/hex-api/bench-api" \
            "hex-1=$work/hex-api/bench-api" "blood=$work/bin/blood/api"
    done
fi
