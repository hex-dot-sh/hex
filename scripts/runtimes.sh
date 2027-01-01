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
# built with `zig cc` as the C compiler (scripts/zig-cc), and musl; Windows
# with `zig cc` too, and the mingw ABI. A macOS
# target from Linux needs SDKROOT; without it, it is skipped. The targets of
# iOS are built when they are named, on a Mac with Xcode (D462), and so are
# those of Android, with the NDK that ANDROID_NDK_HOME names (D491). The
# runtime for the browser is a release build beside a debug `hex` too: only
# `--release` builds programs for it (D390). Level 2 rather than the
# smallest code: 1 to 2% more to download, and up to a tenth less time.
# That for Windows is one too: `hex build` keeps its copy of Rust's library
# apart from that of a crate (`with_own_std`), which takes one object. Of
# several, calls between them led nowhere, and the linker said nothing.
# HEX_RUNTIME_RUSTFLAGS adds flags for rustc, for Windows alone.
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
    targets=(x86_64-linux aarch64-linux x86_64-macos aarch64-macos x86_64-windows wasm32-browser)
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
        x86_64-windows) rust=x86_64-pc-windows-gnu zig=x86_64-windows-gnu ;;
        aarch64-ios) rust=aarch64-apple-ios zig= ;;
        aarch64-ios-simulator) rust=aarch64-apple-ios-sim zig= ;;
        aarch64-android) rust=aarch64-linux-android zig= ;;
        x86_64-android) rust=x86_64-linux-android zig= ;;
        aarch64-ios-catalyst) rust=aarch64-apple-ios-macabi zig= ;;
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
    elif [[ $target == *-linux || $target == *-windows ]]; then
        envs=("CC_$key=$root/scripts/zig-cc" "AR_$key=$root/scripts/zig-ar" "HEX_ZIG_TARGET=$zig")
        if [[ $target == *-windows ]]; then
            built=release
            target_flags=(--release)
        fi
    elif [[ $target == *-ios* ]]; then
        # As `OLDEST_IOS` in hex-codegen.
        envs=("IPHONEOS_DEPLOYMENT_TARGET=15.0")
    elif [[ $target == *-android ]]; then
        tools=$(echo "${ANDROID_NDK_HOME:?names no NDK}"/toolchains/llvm/prebuilt/*/bin)
        # As `OLDEST_ANDROID` in hex-codegen.
        envs=("CC_$key=$tools/${rust}29-clang" "AR_$key=$tools/llvm-ar")
    elif [[ $(uname -s) != Darwin ]]; then
        if [[ -z ${SDKROOT:-} ]]; then
            echo "skipping $target: building it on Linux needs SDKROOT" >&2
            continue
        fi
        envs=("CC_$key=$root/scripts/zig-cc" "AR_$key=$root/scripts/zig-ar" "HEX_ZIG_TARGET=$zig")
    fi
    if [[ $target == *-windows ]]; then
        envs+=("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS=-Cdlltool=$root/scripts/zig-dlltool ${HEX_RUNTIME_RUSTFLAGS:-}")
    fi
    rustc=()
    if [[ $target == *-windows ]]; then
        # rustc puts all functions of an object for mingw in one section, so
        # a program carries the whole runtime: 11 MB for hello world, and
        # 0.7 MB with a section for each. The flag is not stable yet; with
        # LTO it is needed for the last crate alone, and holds for the
        # standard library too.
        envs+=("CARGO_PROFILE_RELEASE_LTO=fat" "RUSTC_BOOTSTRAP=hex_runtime")
        rustc=(-- -Zfunction-sections=yes)
    fi
    echo "runtime for $target ($rust)" >&2
    (cd "$root" && env "${envs[@]+"${envs[@]}"}" cargo rustc --quiet "${target_flags[@]+"${target_flags[@]}"}" \
        -p hex-runtime --target "$rust" "${rustc[@]+"${rustc[@]}"}")
    mkdir -p "$out/runtimes/$target"
    cp "${CARGO_TARGET_DIR:-$root/target}/$rust/$built/libhex_runtime.a" "$out/runtimes/$target/"
done
