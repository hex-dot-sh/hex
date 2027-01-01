#!/usr/bin/env bash
# Makes the archive of a release for one target (REL4).
#
#   scripts/release.sh                              # builds this machine's
#   scripts/release.sh --from <folder> --target x86_64-linux
#                                                   # packs a `hex` and a
#                                                   # libhex_runtime.a built elsewhere
#
# The runtime for Windows, which every archive has (D407), is the one that
# scripts/release-windows.sh left in target/dist/runtimes/; run that first.
#
# It writes hex-<version>-<target>.tar.gz and SHA256SUMS to target/dist/,
# as site/web/public/install.sh reads them:
#
#   bin/hex  bin/libhex_runtime.a  bin/hex-ffi/  bin/hex-ffi-macros/
#   bin/runtimes/x86_64-windows/libhex_runtime.a
#   bin/runtimes/wasm32-browser/libhex_runtime.a  VERSION
#   LICENSE-MIT  LICENSE-APACHE  THIRD-PARTY-LICENSES
#
# The build is of the commit, in a clean copy outside this checkout, so that
# neither changes here nor the paths of this machine get into the binary. The
# runtime for the browser (D394) is the same for every target, and always
# built here: `rustup target add wasm32-unknown-unknown` for that Rust.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$root"

# The Rust of scripts/linux.Dockerfile, not whatever `stable` is today:
# `rustup toolchain install 1.99.1 --profile minimal`.
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.99.1}
fail() { echo "release.sh: $*" >&2; exit 1; }

from='' target=''
while [[ $# -gt 0 ]]; do
    case "$1" in
        --from) from=${2:?--from needs a folder}; shift 2 ;;
        --target) target=${2:?--target needs a value, such as x86_64-linux}; shift 2 ;;
        *) fail "unknown argument $1" ;;
    esac
done
case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) host=aarch64-macos ;;
    Darwin-x86_64) host=x86_64-macos ;;
    Linux-aarch64) host=aarch64-linux ;;
    Linux-x86_64) host=x86_64-linux ;;
    *) fail "no release for this machine" ;;
esac
target=${target:-$host}
case $target in
    aarch64-macos | x86_64-macos | aarch64-linux | x86_64-linux) ;;
    *) fail "no target $target" ;;
esac
[[ -n $from || $target == "$host" ]] || fail "this machine builds $host; give --from for $target"

changes=$(git status --porcelain -- crates lib Cargo.toml Cargo.lock LICENSE-MIT LICENSE-APACHE scripts)
[[ -z $changes ]] || fail "commit these first:"$'\n'"$changes"
commit=$(git rev-parse --short=7 HEAD)
date=$(TZ=UTC0 git log -1 --date=format-local:%Y-%m-%d --format=%cd)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
dist=$root/target/dist
mkdir -p "$dist"
windows=$dist/runtimes/x86_64-windows
[[ -f $windows/libhex_runtime.a && $(cat "$windows/COMMIT" 2>/dev/null) == $(git rev-parse HEAD) ]] ||
    fail "no runtime for Windows of this commit in $windows; run scripts/release-windows.sh first"

source=${TMPDIR:-/tmp}/hex-release-source
rm -rf "$source"
mkdir -p "$source"
git archive HEAD Cargo.toml Cargo.lock .cargo rust-toolchain.toml crates lib scripts docs/spec | tar -xf - -C "$source"
flags="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$source=/hex"
flags+=" --remap-path-prefix=$(rustc --print sysroot)=/rust --remap-path-prefix=$dist/build=/build"
[[ -d $(rustc --print sysroot)/lib/rustlib/wasm32-unknown-unknown ]] ||
    fail "run \`rustup target add wasm32-unknown-unknown --toolchain $RUSTUP_TOOLCHAIN\` first"
(
    # As scripts/runtimes.sh.
    cd "$source"
    export RUSTFLAGS=$flags CARGO_TARGET_DIR=$dist/build
    export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_PANIC=abort
    cargo build --locked --release -p hex-runtime --target wasm32-unknown-unknown
)
browser=$dist/build/wasm32-unknown-unknown/release/libhex_runtime.a
if [[ -z $from ]]; then
    [[ $target != x86_64-linux ]] || flags+=" -C force-frame-pointers=yes"
    (
        cd "$source"
        export HEX_COMMIT=$commit HEX_COMMIT_DATE=$date RUSTFLAGS=$flags
        export CARGO_TARGET_DIR=$dist/build CARGO_PROFILE_RELEASE_STRIP=symbols
        # What Rust itself asks for; the C code of the runtime follows it.
        export MACOSX_DEPLOYMENT_TARGET=11.0
        cargo build --locked --release -p hex-cli -p hex-runtime
    )
    from=$dist/build/release
fi
rm -rf "$source"
[[ -f $from/hex && -f $from/libhex_runtime.a ]] || fail "$from has no hex and libhex_runtime.a"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin/runtimes/x86_64-windows" "$work/bin/runtimes/wasm32-browser"
install -m 644 "$windows/libhex_runtime.a" "$work/bin/runtimes/x86_64-windows/"
install -m 644 "$browser" "$work/bin/runtimes/wasm32-browser/"
cp "$from/hex" "$from/libhex_runtime.a" "$work/bin/"
chmod 755 "$work/bin/hex"
chmod 644 "$work/bin/libhex_runtime.a"
if [[ $target == *-macos ]]; then
    # The assembly of `ring` has debug information, with the paths it came from.
    strip -S "$work/bin/libhex_runtime.a"
    scripts/release-check.sh "$work/bin/hex"
    # Apple silicon does not start a binary without a good signature. The
    # linker signs for it alone; an Intel Mac needs none.
    [[ $target != aarch64-macos ]] || codesign --verify --strict "$work/bin/hex" || fail "the signature of hex is broken"
fi
if [[ $target == "$host" ]]; then
    said=$("$work/bin/hex" --version)
    [[ $said == "hex $version ($commit $date, $target)" ]] || fail "hex says \"$said\", not $version of $commit"
fi
if LC_ALL=C grep -qF -e "$HOME" "$work/bin/hex" "$work/bin/libhex_runtime.a" "$work"/bin/runtimes/*/libhex_runtime.a; then
    fail "the binaries hold paths of $HOME"
fi
# The crates a `[native]` package is built with, which `hex` looks for beside
# itself (D117, D386), without what only their tests need.
for crate in hex-ffi hex-ffi-macros; do
    mkdir "$work/bin/$crate"
    git archive HEAD "crates/$crate/src" | tar -xf - -C "$work/bin/$crate" --strip-components 2
    rm -rf "$work/bin/$crate/src/snapshots"
    git show "HEAD:crates/$crate/Cargo.toml" | sed '/^\[dev-dependencies\]/,$d' >"$work/bin/$crate/Cargo.toml"
    ! grep -q 'workspace = true' "$work/bin/$crate/Cargo.toml" || fail "$crate takes values from the workspace"
done
printf 'version %s\ncommit %s\ndate %s\n' "$version" "$commit" "$date" >"$work/VERSION"
cp LICENSE-MIT LICENSE-APACHE "$work/"
# Those of the LLVM and zstd it was built with, if they came with it.
for part in LLVM ZSTD; do
    [[ ! -f $from/$part-LICENSE ]] || export "HEX_${part}_LICENSE=$from/$part-LICENSE"
done
scripts/licenses.py "$work/THIRD-PARTY-LICENSES"
# What only this build has inside, as libstdc++ on Linux.
if [[ -f $from/LICENSES ]]; then
    printf '\n' >>"$work/THIRD-PARTY-LICENSES"
    cat "$from/LICENSES" >>"$work/THIRD-PARTY-LICENSES"
fi

name=hex-$version-$target.tar.gz
if [[ $(tar --version) == *GNU* ]]; then
    owner=(--owner=root:0 --group=root:0)
else
    owner=(--uid 0 --gid 0 --uname root --gname root)
fi
# GNU tar warns about the attributes that macOS keeps.
COPYFILE_DISABLE=1 tar --no-xattrs -C "$work" "${owner[@]}" -cf - \
    bin/hex bin/libhex_runtime.a bin/hex-ffi bin/hex-ffi-macros bin/runtimes VERSION LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES |
    gzip -9n >"$dist/$name"
cd "$dist"
if command -v sha256sum >/dev/null; then sha256sum hex-"$version"-*.tar.gz; else shasum -a 256 hex-"$version"-*.tar.gz; fi >SHA256SUMS
ls -l "$name" | awk '{ printf "%s: %.1f MB\n", $NF, $5 / 1000000 }'
grep -F "$name" SHA256SUMS
