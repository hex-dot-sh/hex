#!/usr/bin/env bash
# Parts of the test suite, one or more, for the jobs of CI (.github/workflows/ci.yml,
# REL8). All parts together are `cargo test --workspace`, and the tests that
# need PostgreSQL. A part that fails does not stop the next one:
#
#   scripts/ci-test.sh crates       # every crate but hex-cli
#   scripts/ci-test.sh cli          # hex-cli, without formal.rs and e2e.rs
#   scripts/ci-test.sh formal       # the tests of `Formal` and `hex verify`
#   scripts/ci-test.sh e2e          # the end-to-end tests, debug builds
#   scripts/ci-test.sh e2e-release  # the same tests, every build --release
#   scripts/ci-test.sh postgres     # scripts/postgres.sh; needs Docker
#
# Two runs of this at once in one checkout do not work: cargo writes
# libhex_runtime.a again for each, under the tests of the other.
set -euo pipefail

cd "$(dirname "$0")/.."

run() {
    case "$1" in
        crates)
            # Without hex-cli nothing turns `llvm` on, and the tests of that
            # backend would be left out without a word.
            cargo test --locked --workspace --exclude hex-cli \
                --features hex-codegen/llvm --no-fail-fast
            ;;
        cli)
            # Every file of tests/ but the two with a part of their own, so a
            # new one is never left out.
            tests=()
            for file in crates/hex-cli/tests/*.rs; do
                name=$(basename "$file" .rs)
                [[ $name == e2e || $name == formal ]] || tests+=(--test "$name")
            done
            cargo test --locked -p hex-cli --bins "${tests[@]}" --no-fail-fast
            ;;
        formal)
            cargo test --locked -p hex-cli --test formal
            ;;
        e2e)
            cargo test --locked -p hex-cli --test e2e -- \
                --skip every_test_passes_with_release_builds
            ;;
        e2e-release)
            HEX_E2E_RELEASE=1 cargo test --locked -p hex-cli --test e2e -- \
                --skip every_test_passes_with_release_builds
            ;;
        postgres)
            scripts/postgres.sh
            ;;
        *)
            echo "usage: scripts/ci-test.sh crates|cli|formal|e2e|e2e-release|postgres ..." >&2
            exit 2
            ;;
    esac
}

# `set -e` does not hold in a function whose failure is looked at, so every
# part ends with the one command that can fail.
[[ $# -gt 0 ]] || run ""
failed=()
for part in "$@"; do
    echo "== $part =="
    run "$part" || failed+=("$part")
done
if [[ ${#failed[@]} -gt 0 ]]; then
    echo "failed: ${failed[*]}" >&2
    exit 1
fi
