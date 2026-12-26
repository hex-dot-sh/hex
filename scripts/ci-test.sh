#!/usr/bin/env bash
# One part of the test suite, for the jobs of CI (.github/workflows/ci.yml,
# REL8). All parts together are `cargo test --workspace`, and the tests that
# need PostgreSQL:
#
#   scripts/ci-test.sh crates       # every crate but hex-cli
#   scripts/ci-test.sh cli          # hex-cli, without its end-to-end tests
#   scripts/ci-test.sh e2e          # the end-to-end tests, debug builds
#   scripts/ci-test.sh e2e-release  # the same tests, every build --release
#   scripts/ci-test.sh postgres     # scripts/postgres.sh; needs Docker
#
# Two parts must not run at once in one checkout: cargo writes
# libhex_runtime.a again for each, under the tests of the other.
set -euo pipefail

cd "$(dirname "$0")/.."

case "${1:-}" in
    crates)
        cargo test --locked --workspace --exclude hex-cli --no-fail-fast
        ;;
    cli)
        # Every file of tests/ but e2e.rs, so a new one is never left out.
        tests=()
        for file in crates/hex-cli/tests/*.rs; do
            name=$(basename "$file" .rs)
            [[ $name == e2e ]] || tests+=(--test "$name")
        done
        cargo test --locked -p hex-cli --bins "${tests[@]}" --no-fail-fast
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
        echo "usage: scripts/ci-test.sh crates|cli|e2e|e2e-release|postgres" >&2
        exit 2
        ;;
esac
