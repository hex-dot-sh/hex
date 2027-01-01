#!/usr/bin/env bash
# `hex build --target` for every target (T141, D127): builds the runtimes
# beside target/debug/hex (scripts/runtimes.sh --debug), then runs
# `cross_builds_for_every_target` and `m5_cross_builds_run` (T146) with
# HEX_TEST_CROSS set. On macOS the
# Linux binaries also run in Docker (HEX_TEST_CROSS_DOCKER), in the
# hex-linux images of scripts/linux.sh; build those first.
#
#   scripts/cross.sh             # every target this machine can build
#   scripts/cross.sh --no-docker
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
docker=1
if [[ ${1:-} == --no-docker ]]; then
    docker=0
fi
targets=(x86_64-linux aarch64-linux)
if [[ $(uname -s) == Darwin || -n ${SDKROOT:-} ]]; then
    targets+=(x86_64-macos aarch64-macos)
fi
targets+=(wasm32-browser)
if [[ $(uname -s) == Darwin ]]; then
    targets+=(aarch64-ios-simulator aarch64-ios aarch64-ios-catalyst)
fi
"$root/scripts/runtimes.sh" --debug "$root/target/debug" "${targets[@]}"
export HEX_TEST_CROSS=1
if [[ $(uname -s) == Darwin && $docker == 1 ]]; then
    export HEX_TEST_CROSS_DOCKER=1
fi
cd "$root"
# `cross_builds_for_every_target`, and the M5 example with its native
# driver (`m5_cross_builds_run`, T146).
cargo test -p hex-cli --test e2e cross_builds
if [[ $(uname -s) == Darwin ]]; then
    cargo test -p hex-cli --test e2e ios_builds
fi
