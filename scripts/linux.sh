#!/usr/bin/env bash
# Run a command on Linux in Docker (D47). Later runtime tasks use this too.
#
#   scripts/linux.sh                         # T56 check on aarch64
#   scripts/linux.sh cargo test -p hex-runtime
#   scripts/linux.sh --platform linux/amd64  # x86-64, emulated on Apple Silicon
#
# The image is scripts/linux.Dockerfile (Rust and cc). Cargo's target
# directories (the workspace's and bench/rust's) and registry live in Docker
# volumes, so a macOS target/ is never reused, nor overwritten.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
platform=linux/arm64

while [[ $# -gt 0 ]]; do
    case "$1" in
        --platform)
            platform=${2:?--platform needs a value, such as linux/arm64}
            shift 2
            ;;
        --)
            shift
            break
            ;;
        *)
            break
            ;;
    esac
done

arch=${platform#linux/}
image="hex-linux:${arch}"
target_volume="hex-linux-target-${arch}"
bench_volume="hex-linux-bench-${arch}"

docker build --platform "$platform" -t "$image" -f "$root/scripts/linux.Dockerfile" "$root/scripts"

if [[ $# -eq 0 ]]; then
    set -- bash scripts/linux-check.sh
fi

# The image installs 1.99.1 by version. "stable" would make rustup download
# that channel again, because rust-toolchain.toml names the stable channel.
exec docker run --rm \
    --platform "$platform" \
    -v "$root:/src" \
    -v "${target_volume}:/src/target" \
    -v "${bench_volume}:/src/bench/rust/target" \
    -v hex-linux-cargo-registry:/usr/local/cargo/registry \
    -v hex-linux-cargo-git:/usr/local/cargo/git \
    -w /src \
    -e CARGO_TERM_COLOR=always \
    -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}" \
    -e RUSTUP_TOOLCHAIN=1.99.1 \
    "$image" \
    "$@"
