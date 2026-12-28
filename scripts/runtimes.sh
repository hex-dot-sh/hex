#!/usr/bin/env bash
# Builds the runtime for each target `hex build --target` knows (D127,
# T141), into <dir>/runtimes/<target>/libhex_runtime.a, where `hex` looks
# for them: <dir> is the directory of `hex`, target/release by default.
#
#   scripts/runtimes.sh                  # release, beside target/release/hex
#   scripts/runtimes.sh --debug          # beside target/debug/hex
#   scripts/runtimes.sh <dir> [targets]  # some targets, into <dir>
#
# Each needs `rustup target add` of its Rust triple. A Linux target is
# built with `zig cc` as the C compiler (scripts/zig-cc), and musl. A macOS
# target from Linux needs SDKROOT; without it, it is skipped. The runtime
# for the browser is a release build beside a debug `hex` too: only
# `--release` builds programs for it (D390). Level 2 rather than the
# smallest code: 1 to 2% more to download, and up to a tenth less time.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
profile=release
if [[ ${1:-} == --debug ]]; then
    profile=debug
    shift
fi
out=${1:-$root/target/$profile}
shift || true
targets=("$@")
if [[ ${#targets[@]} -eq 0 ]]; then
    targets=(x86_64-linux aarch64-linux x86_64-macos aarch64-macos wasm32-browser)
fi
flags=()
if [[ $profile == release ]]; then
    flags=(--release)
fi

for target in "${targets[@]}"; do
    case $target in
        x86_64-linux) rust=x86_64-unknown-linux-musl zig=x86_64-linux-musl ;;
        aarch64-linux) rust=aarch64-unknown-linux-musl zig=aarch64-linux-musl ;;
        x86_64-macos) rust=x86_64-apple-darwin zig=x86_64-macos ;;
        aarch64-macos) rust=aarch64-apple-darwin zig=aarch64-macos ;;
        wasm32-browser) rust=wasm32-unknown-unknown zig= ;;
        *)
            echo "unknown target $target" >&2
            exit 2
            ;;
    esac
    key=${rust//-/_}
    envs=()
    built=$profile
    target_flags=("${flags[@]+"${flags[@]}"}")
    if [[ $target == wasm32-browser ]]; then
        # Everyone who has a program can read where its panics are: not
        # the home folder of who built the runtime.
        envs=(CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_PANIC=abort
            "CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix=$HOME=~")
        built=release
        target_flags=(--release)
    elif [[ $target == *-linux ]]; then
        envs=("CC_$key=$root/scripts/zig-cc" "AR_$key=$root/scripts/zig-ar" "HEX_ZIG_TARGET=$zig")
    elif [[ $(uname -s) != Darwin ]]; then
        if [[ -z ${SDKROOT:-} ]]; then
            echo "skipping $target: building it on Linux needs SDKROOT" >&2
            continue
        fi
        envs=("CC_$key=$root/scripts/zig-cc" "AR_$key=$root/scripts/zig-ar" "HEX_ZIG_TARGET=$zig")
    fi
    echo "runtime for $target ($rust)" >&2
    (cd "$root" && env "${envs[@]+"${envs[@]}"}" cargo build --quiet "${target_flags[@]+"${target_flags[@]}"}" \
        -p hex-runtime --target "$rust")
    mkdir -p "$out/runtimes/$target"
    cp "$root/target/$rust/$built/libhex_runtime.a" "$out/runtimes/$target/"
done
