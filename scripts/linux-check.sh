#!/usr/bin/env bash
# T56 acceptance on Linux: cargo fmt, clippy, the test suite (whose e2e
# tests run in debug and --release, T94), then the five M1 examples in
# debug and --release with the leak check (D37, D47), and the HEX_STATS of
# the T80 suite, built with LLVM, against this platform's baseline (T94).
set -euo pipefail

cd "$(dirname "$0")/.."

echo "== toolchain =="
rustc --version
cc --version
uname -m

echo "== cargo fmt =="
cargo fmt --all -- --check

echo "== cargo clippy =="
cargo clippy --workspace --all-targets -- -D warnings

echo "== cargo test =="
cargo test --workspace

echo "== T56 examples =="
hex=$PWD/target/debug/hex

expect() {
    local name=$1
    local stdout=$2
    printf '%s' "$stdout" >"/tmp/hex-expect-$name"
}

expect hello $'Hello, Hex!\n'
expect fib $'fib(20) = 6765\nfibFast(90) = 2880067194370816120\n'
expect shapes $'total area: 25.141592653589793\n'
expect mutation $'total: 10\n[1, 2, 3] [99, 2, 3]\nhome: 1\nsum: 30\n'
expect errors $'age: 42\nerror: BadAge(NotANumber("abc"))\n'

for mode in debug release; do
    args=()
    if [[ $mode == release ]]; then
        args=(--release)
    fi
    for src in examples/m1/*.hex; do
        name=$(basename "$src" .hex)
        dir=$(mktemp -d)
        echo "-- $mode $name"
        (
            cd "$dir"
            "$hex" build "${args[@]}" "$OLDPWD/$src"
            set +e
            HEX_LEAK_CHECK=1 "./$name" >stdout 2>stderr
            status=$?
            set -e
            if [[ $status -ne 0 ]]; then
                echo "exit $status" >&2
                cat stderr >&2
                exit 1
            fi
            if [[ -s stderr ]]; then
                echo "stderr was not empty:" >&2
                cat stderr >&2
                exit 1
            fi
            if ! cmp -s stdout "/tmp/hex-expect-$name"; then
                echo "stdout differed:" >&2
                diff -u "/tmp/hex-expect-$name" stdout >&2 || true
                exit 1
            fi
        )
        rm -rf "$dir"
    done
done

echo "== T56 passed =="

echo "== T80 suite stats (LLVM) =="
cargo build --release -p hex-cli -p hex-runtime
bench/check.sh --stats-only
echo "== T94 passed =="
