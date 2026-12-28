#!/usr/bin/env bash
# Builds the runtime for Windows, for a release (REL14, D407): with it, every
# `hex` of the release can `hex build --target x86_64-windows`.
#
#   scripts/release-windows.sh
#
# It is the same for each `hex`, so it is built once, from the commit, in a
# clean copy as scripts/release.sh does, and left in
# target/dist/runtimes/x86_64-windows/ with the COMMIT it is of.
# `scripts/release.sh` takes it from there. It needs `zig`, and
# `rustup target add x86_64-pc-windows-gnu --toolchain 1.99.1`.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$root"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.99.1}
fail() { echo "release-windows.sh: $*" >&2; exit 1; }

changes=$(git status --porcelain -- crates lib Cargo.toml Cargo.lock scripts)
[[ -z $changes ]] || fail "commit these first:"$'\n'"$changes"
command -v zig >/dev/null || fail "install zig: https://ziglang.org/download/"

target=x86_64-windows
out=$root/target/dist/runtimes/$target
source=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$source"' EXIT
git archive HEAD Cargo.toml Cargo.lock .cargo rust-toolchain.toml crates lib scripts docs/spec | tar -xf - -C "$source"
build=$root/target/dist/build-windows
flags="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$source=/hex"
flags+=" --remap-path-prefix=$(rustc --print sysroot)=/rust --remap-path-prefix=$build=/build"
rm -rf "$out"
CARGO_TARGET_DIR=$build HEX_RUNTIME_RUSTFLAGS=$flags "$source/scripts/runtimes.sh" "$root/target/dist" "$target"
if LC_ALL=C grep -qF -e "$HOME" "$out/libhex_runtime.a"; then
    fail "the runtime holds paths of $HOME"
fi
git rev-parse HEAD >"$out/COMMIT"
ls -l "$out/libhex_runtime.a" | awk '{ printf "%s: %.1f MB\n", $NF, $5 / 1000000 }'
