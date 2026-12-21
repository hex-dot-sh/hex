#!/usr/bin/env bash
# Run a command on Linux in Docker (D47). Later runtime tasks use this too.
#
#   scripts/linux.sh                         # the full check on aarch64
#   scripts/linux.sh cargo test -p hex-runtime-core
#   scripts/linux.sh --platform linux/amd64  # x86-64, emulated on Apple Silicon
#   scripts/linux.sh --quick                 # the check without its slow parts
#   scripts/linux.sh --all [--quick]         # aarch64 and x86-64 at once
#
# The image is scripts/linux.Dockerfile (Rust and cc). Cargo's target
# directories (the workspace's and bench's) and registry live in Docker
# volumes, so a macOS target/ is never reused, nor overwritten.
#
# Cargo builds with as many jobs as Docker has CPUs (half each with --all),
# unless CARGO_BUILD_JOBS says otherwise. --quick skips the second run of
# the end-to-end tests with --release, the examples built with --release,
# and the suite's stats (scripts/linux-check.sh): for checking as work goes;
# the full check ends each phase. --all runs both platforms side by side,
# each into target/linux/<arch>.log, and gives a summary of both.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
platform=linux/arm64
quick=0
all=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --platform)
            platform=${2:?--platform needs a value, such as linux/arm64}
            shift 2
            ;;
        --quick)
            quick=1
            shift
            ;;
        --all)
            all=1
            shift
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

cpus=$(docker info --format '{{.NCPU}}' 2>/dev/null || echo 4)

if [[ $all -eq 1 ]]; then
    logs="$root/target/linux"
    mkdir -p "$logs"
    flags=()
    if [[ $quick -eq 1 ]]; then
        flags=(--quick)
    fi
    export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$(( cpus > 1 ? cpus / 2 : 1 ))}"
    pids=()
    for arch in arm64 amd64; do
        "$0" --platform "linux/$arch" ${flags[@]+"${flags[@]}"} "$@" >"$logs/$arch.log" 2>&1 &
        pids+=($!)
        echo "linux/$arch: running, log in target/linux/$arch.log"
    done
    failed=0
    for i in 0 1; do
        arch=$([[ $i -eq 0 ]] && echo arm64 || echo amd64)
        if wait "${pids[$i]}"; then
            status=passed
        else
            status=FAILED
            failed=1
        fi
        # A platform that failed before any test ran has no results.
        tests=$({ grep -a '^test result' "$logs/$arch.log" || true; } \
            | awk '{p += $4; f += $6} END {printf "%d passed, %d failed", p, f}')
        echo "linux/$arch: $status ($tests)"
        if [[ $status == FAILED ]]; then
            grep -a -E 'FAILED|panicked|^error|^linux\.sh:|^docker:' "$logs/$arch.log" \
                | head -20 || true
        fi
    done
    exit "$failed"
fi

arch=${platform#linux/}
image="hex-linux:${arch}"
target_volume="hex-linux-target-${arch}"
bench_volume="hex-linux-bench-${arch}"

docker build --platform "$platform" -t "$image" -f "$root/scripts/linux.Dockerfile" "$root/scripts"

# Without buildx (as with a DOCKER_CONFIG of its own and no cli-plugins),
# docker build ignores --platform and tags an image of this machine's
# architecture, which docker run then cannot find.
built=$(docker image inspect "$image" --format '{{.Architecture}}')
if [[ $built != "$arch" ]]; then
    echo "linux.sh: $image was built for $built, not $arch: docker build" \
        "ignored --platform, as it does without buildx." >&2
    echo "  With DOCKER_CONFIG set, give it the plugins:" \
        "ln -s \"\$HOME/.docker/cli-plugins\" \"\$DOCKER_CONFIG/cli-plugins\"" >&2
    exit 1
fi

if [[ $# -eq 0 ]]; then
    set -- bash scripts/linux-check.sh
fi

# The image installs 1.99.1 by version. "stable" would make rustup download
# that channel again, because rust-toolchain.toml names the stable channel.
# Debug and test builds keep only line tables: on Linux every test binary
# embeds its debug info, and full DWARF for each of them (with Turso and
# LLVM linked in) grew a target volume to about 30 GB. Backtraces and panic
# messages keep their file and line numbers.
exec docker run --rm \
    --platform "$platform" \
    -v "$root:/src" \
    -v "${target_volume}:/src/target" \
    -v "${bench_volume}:/src/bench/target" \
    -v hex-linux-cargo-registry:/usr/local/cargo/registry \
    -v hex-linux-cargo-git:/usr/local/cargo/git \
    -w /src \
    -e CARGO_TERM_COLOR=always \
    -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$cpus}" \
    -e HEX_LINUX_QUICK="$quick" \
    -e RUSTUP_TOOLCHAIN=1.99.1 \
    -e CARGO_PROFILE_DEV_DEBUG=line-tables-only \
    "$image" \
    "$@"
