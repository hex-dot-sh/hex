#!/usr/bin/env bash
# T236: one measurement of Rust and of the Hex standard library.
#
#   scripts/coverage.sh
#
# Prints a summary per Rust crate (`cargo llvm-cov --workspace
# --summary-only`) and per stdlib module (`hex test -std -cover`).
# Benchmarks of the library run one round (`-bench . -benchtime 1x`) so
# `Bench.loop` is included. The script fails when either measurement
# fails. Tests replace either command with HEX_COVERAGE_RUST or
# HEX_COVERAGE_HEX.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

rust_out=$(mktemp)
hex_out=$(mktemp)
hex_err=$(mktemp)
pkg=$(mktemp -d)
trap 'rm -rf "$rust_out" "$hex_out" "$hex_err" "$pkg"' EXIT

cat >"$pkg/hex.toml" <<'EOF'
name = "coverage"
version = "0.1.0"
hex = "0.1"
EOF

run_rust() {
    if [[ -n ${HEX_COVERAGE_RUST:-} ]]; then
        bash -c "$HEX_COVERAGE_RUST"
        return
    fi
    cargo llvm-cov --workspace --summary-only
}

run_hex() {
    if [[ -n ${HEX_COVERAGE_HEX:-} ]]; then
        bash -c "$HEX_COVERAGE_HEX"
        return
    fi
    local hex=${HEX:-$root/target/debug/hex}
    if [[ ! -x $hex ]]; then
        echo "coverage.sh: no \`$hex\` to run; build it with \`cargo build -p hex-cli\`, or name it in HEX." >&2
        return 1
    fi
    if [[ -z ${HEX_RUNTIME_LIB:-} ]]; then
        local runtime
        runtime=$(ls -t "$root"/target/debug/deps/libhex_runtime-*.a 2>/dev/null | head -1 || true)
        if [[ -z $runtime ]]; then
            echo "coverage.sh: no libhex_runtime.a next to the build; set HEX_RUNTIME_LIB." >&2
            return 1
        fi
        export HEX_RUNTIME_LIB=$runtime
    fi
    (cd "$pkg" && "$hex" test -std -cover -bench . -benchtime 1x)
}

set +e
run_rust >"$rust_out" 2>&1
rust_status=$?
run_hex >"$hex_out" 2>"$hex_err"
hex_status=$?
set -e

echo "== rust =="
cat "$rust_out"

echo "== stdlib =="
if [[ -n ${HEX_COVERAGE_HEX:-} ]]; then
    cat "$hex_out"
else
    # One line per module, then the total. Function lines stay in the
    # full report the command printed above this filter only when a test
    # replaced the command.
    grep -E '\(file\)|^\s*total:|^ok\s' "$hex_out" || true
fi
if [[ -s $hex_err ]]; then
    cat "$hex_err" >&2
fi

if [[ $rust_status -ne 0 || $hex_status -ne 0 ]]; then
    echo "coverage.sh: rust exited $rust_status, stdlib exited $hex_status" >&2
    exit 1
fi
