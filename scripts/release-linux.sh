#!/usr/bin/env bash
# Builds `hex` and its runtime for Linux, for a release (REL3, D384).
#
#   scripts/release-linux.sh aarch64-linux            # or x86_64-linux
#   scripts/release-linux.sh x86_64-linux <commit>    # not the one checked out
#
# Docker builds the commit, in Debian 11
# (scripts/release-linux.Dockerfile), and leaves `hex` and
# `libhex_runtime.a` in target/dist/linux/<target>/, checked by
# scripts/release-check.sh, and beside them LICENSES: those of the libraries
# of Debian that are inside this `hex` and not in one for macOS, which
# belong at the end of THIRD-PARTY-LICENSES; LLVM-LICENSE and ZSTD-LICENSE
# are those of the LLVM and zstd in it. `scripts/release.sh --from <that folder>
# --target <target>` makes the archive of them.
#
# A target that is not this machine's architecture is emulated, which takes
# an hour or more. What it compiled stays in the Docker volume
# hex-release-<target> (some 2 GB); `docker volume rm` it when done.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$root"
fail() { echo "release-linux.sh: $*" >&2; exit 1; }

target=${1:-}
case $target in
    aarch64-linux) platform=linux/arm64 flags='' ;;
    # `hex prof` walks frame pointers; see .cargo/config.toml, which
    # RUSTFLAGS replaces.
    x86_64-linux) platform=linux/amd64 flags='-C force-frame-pointers=yes' ;;
    *) fail "give a target: aarch64-linux or x86_64-linux" ;;
esac
if [[ -n ${2:-} ]]; then
    full=$(git rev-parse --verify --quiet "$2^{commit}") || fail "no commit $2"
else
    full=$(git rev-parse HEAD)
    changes=$(git status --porcelain -- crates lib Cargo.toml Cargo.lock scripts)
    [[ -z $changes ]] || fail "commit these first:"$'\n'"$changes"
fi
commit=$(git rev-parse --short=7 "$full")
date=$(TZ=UTC0 git log -1 --date=format-local:%Y-%m-%d --format=%cd "$full")

out=$root/target/dist/linux/$target
source=$(mktemp -d)
trap 'rm -rf "$source"' EXIT
git archive "$full" Cargo.toml Cargo.lock .cargo rust-toolchain.toml crates lib scripts docs/spec | tar -xf - -C "$source"
mkdir -p "$out"

image=hex-release:$target
docker build --platform "$platform" -t "$image" - <scripts/release-linux.Dockerfile
docker run --rm --platform "$platform" \
    -v "$source:/hex:ro" -v "$out:/out" -v "hex-release-$target:/build" \
    -e HEX_COMMIT="$commit" -e HEX_COMMIT_DATE="$date" \
    -e CARGO_TARGET_DIR=/build -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}" \
    -e CARGO_PROFILE_RELEASE_STRIP=symbols \
    -e RUSTFLAGS="-L native=/opt/static $flags" \
    -w /hex "$image" sh -euc '
        cargo build --locked --release -p hex-cli -p hex-runtime
        cp /build/release/hex /build/release/libhex_runtime.a /out/
        strip --strip-debug /out/libhex_runtime.a
        /out/hex --version'
docker run --rm --platform "$platform" "$image" sh -euc '
    part() {
        printf "%s\n" "==============================================================================" "$1" "Licence: $2" ""
        cat "/usr/share/doc/$3/copyright"
        echo
    }
    part "libffi (in hex for Linux, through LLVM)" "MIT" libffi-dev
    part "zlib (in hex for Linux, through LLVM)" "Zlib" zlib1g-dev
    part "libstdc++ of GCC 10 (in hex for Linux)" "GPL-3.0-or-later WITH GCC-exception-3.1" gcc-10-base
    echo "The GNU General Public License, version 3, which the text above names:"
    echo
    cat /usr/share/common-licenses/GPL-3' >"$out/LICENSES"
docker run --rm --platform "$platform" "$image" cat /usr/share/doc/llvm-19-dev/copyright >"$out/LLVM-LICENSE"
docker run --rm --platform "$platform" "$image" cat /usr/share/doc/libzstd-dev/copyright >"$out/ZSTD-LICENSE"
scripts/release-check.sh "$out/hex"
echo "in $out"
