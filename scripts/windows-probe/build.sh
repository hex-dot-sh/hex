#!/usr/bin/env bash
# Builds the probe for Windows x86-64 into <dir>, from macOS or Linux, the
# way `hex build --target` links: a Rust staticlib for the mingw ABI, and
# `zig cc`. `.github/workflows/windows.yml` runs it on Windows (D398).
#
#   scripts/windows-probe/build.sh <dir>
#
# Needs `rustup target add x86_64-pc-windows-gnu` and `zig`.
set -euo pipefail

mkdir -p "${1:?usage: build.sh <dir>}"
out=$(cd "$1" && pwd)
cd "$(dirname "$0")"
target=x86_64-pc-windows-gnu
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target}

for profile in debug release; do
    flags=()
    opt=-O0
    if [[ $profile == release ]]; then
        flags=(--release)
        opt=-O2
    fi
    cargo build --locked --target "$target" "${flags[@]+"${flags[@]}"}"
    # What Rust's standard library needs, and the unwinder, which zig
    # builds from its own sources.
    zig cc -target x86_64-windows-gnu "$opt" -fexceptions code.c \
        "$CARGO_TARGET_DIR/$target/$profile/libprobe.a" -o "$out/probe-$profile.exe" \
        -lunwind -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -lapi-ms-win-core-synch-l1-2-0
done
rm -f "$out"/*.pdb
cp expected.txt "$out/"
