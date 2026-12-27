#!/usr/bin/env bash
# Programs built with `hex build --target x86_64-windows` (D398), and run on
# Windows, where they must do what they do here.
#
#   scripts/windows.sh build <dir>   # on macOS or Linux: the programs, debug
#                                    # and --release, with what each prints
#   scripts/windows.sh run <dir>     # on Windows (Git Bash): runs and compares
#
# `build` needs target/debug/hex with its runtime beside it, and the runtime
# for Windows (`scripts/runtimes.sh`), under HEX_RUNTIME_DIR if elsewhere.
# The programs are those of examples/m1 and crates/hex-cli/tests/windows; a
# directory there is a package with a crate in Rust, `window` one that opens
# a window and draws with Direct3D.
set -euo pipefail

# What every program is given: a space, and a letter outside ASCII.
args=(--port "two words" "hé")

# What is the same in every run: what Rust says of a panic without the
# thread it was on, and a log without the time.
same() {
    sed -E "s/^thread '[^']*' \([0-9]+\)/thread/; s/^time=[^ ]* //" "$1"
}

# Runs the program $1 for a minute at most, its output in $2 and $3, and
# gives its status. The server is ended once it says it is done.
try() {
    local status=0 pid i
    HEX_LEAK_CHECK=1 "$1" "${args[@]}" >"$2" 2>"$3" &
    pid=$!
    for ((i = 0; i < 300; i++)); do
        if ! kill -0 "$pid" 2>/dev/null; then
            wait "$pid" || status=$?
            echo "$status"
            return
        fi
        if [[ $1 == *server* ]] && grep -q '^done' "$2"; then
            break
        fi
        sleep 0.2
    done
    kill -9 "$pid"
    wait "$pid" 2>/dev/null || true
    if ((i < 300)); then echo ended; else echo "stopped after a minute"; fi
}

build() {
    local root hex out work file name mode flags status
    root=$(cd "$(dirname "$0")/.." && pwd)
    hex=$root/target/debug/hex
    mkdir -p "$1"
    out=$(cd "$1" && pwd)
    work=$(mktemp -d)
    trap "rm -rf '$work'" EXIT
    cp "$root"/examples/m1/*.hex "$root"/crates/hex-cli/tests/windows/*.hex \
        "$root"/crates/hex-cli/tests/many_parts.hex "$work"
    for file in "$root"/crates/hex-cli/tests/windows/*/hex.toml; do
        cp -R "${file%/hex.toml}" "$work"
    done
    cp "$0" "$out/windows.sh"
    for file in "$work"/*.hex "$work"/*/hex.toml; do
        if [[ $file == */hex.toml ]]; then
            cd "${file%/hex.toml}"
            name=${PWD##*/} file=
        else
            cd "$work"
            file=${file##*/}
            name=${file%.hex}
        fi
        "$hex" build ${file:+"$file"}
        status=$(try "./$name" "$out/$name.out" "$out/$name.err")
        echo "$status" >"$out/$name.status"
        for mode in debug release; do
            flags=()
            [[ $mode == debug ]] || flags=(--release)
            "$hex" build ${flags[@]+"${flags[@]}"} --target x86_64-windows ${file:+"$file"}
            mv "$name.exe" "$out/$name-$mode.exe"
        done
        echo "built $name (status $status here)"
    done
}

run() {
    cd "$1"
    local failed=() exe base name status
    for exe in *.exe; do
        base=${exe%.exe}
        name=${base%-*}
        status=$(try "./$exe" got.out got.err)
        if diff "$name.out" got.out && diff <(same "$name.err") <(same got.err) &&
            [[ $status == "$(cat "$name.status")" ]]; then
            echo "ok      $base"
        else
            echo "FAILED  $base: status $status, not $(cat "$name.status")"
            failed+=("$base")
        fi
    done
    if [[ ${#failed[@]} -gt 0 ]]; then
        echo "failed: ${failed[*]}" >&2
        exit 1
    fi
}

case "${1:-} ${2:+dir}" in
    "build dir") build "$2" ;;
    "run dir") run "$2" ;;
    *)
        echo "usage: scripts/windows.sh build|run <dir>" >&2
        exit 2
        ;;
esac
