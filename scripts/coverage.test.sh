#!/usr/bin/env bash
# T236: scripts/coverage.sh fails when either measurement fails.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
script=$root/scripts/coverage.sh

fail() {
    echo "coverage.test.sh: $1" >&2
    exit 1
}

run() {
    env -u HEX_RUNTIME_LIB HEX_COVERAGE_RUST="$1" HEX_COVERAGE_HEX="$2" "$script"
}

if run false true >/tmp/hex-coverage-both.out 2>/tmp/hex-coverage-both.err; then
    fail "a failing rust measurement was accepted"
fi
if ! grep -q 'rust exited 1, stdlib exited 0' /tmp/hex-coverage-both.err; then
    fail "a failing rust measurement did not name both statuses"
fi

if run true false >/dev/null 2>/tmp/hex-coverage-hex.err; then
    fail "a failing stdlib measurement was accepted"
fi
if ! grep -q 'rust exited 0, stdlib exited 1' /tmp/hex-coverage-hex.err; then
    fail "a failing stdlib measurement did not name both statuses"
fi

if ! run 'echo rust-summary' 'echo stdlib-summary' >/tmp/hex-coverage-ok.out; then
    fail "two succeeding measurements were rejected"
fi
grep -q 'rust-summary' /tmp/hex-coverage-ok.out || fail "the rust summary was dropped"
grep -q 'stdlib-summary' /tmp/hex-coverage-ok.out || fail "the stdlib summary was dropped"

echo "ok coverage.sh"
