#!/usr/bin/env bash
# Build the container image of the pages of hex.sh (DEP4).
#
#   scripts/site-image.sh                          # x86_64-linux, for the host
#   scripts/site-image.sh --target aarch64-linux   # to try on Apple Silicon
#   scripts/site-image.sh --tag registry.fly.io/hex-site:1
#
# `web` is built here, static, with `hex build --release --target`, and the
# image only copies it: it needs no compiler, so the image is a few MB. That
# needs `zig`, and the runtime of the target beside `hex`:
#
#   scripts/runtimes.sh target/release x86_64-linux
#
# HEX names the `hex` to use (target/debug/hex, or else the one on PATH), and
# HEX_RUNTIME_DIR the folder of the runtimes (target/release/runtimes).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
site="$root/site/web"
target=x86_64-linux
tag=hex-site

while [[ $# -gt 0 ]]; do
    case "$1" in
        --target) target=${2:?--target needs a value, such as x86_64-linux}; shift 2 ;;
        --tag) tag=${2:?--tag needs a name}; shift 2 ;;
        *) echo "site-image.sh: unknown argument $1" >&2; exit 2 ;;
    esac
done
case $target in
    x86_64-linux) platform=linux/amd64 ;;
    aarch64-linux) platform=linux/arm64 ;;
    *) echo "site-image.sh: --target is x86_64-linux or aarch64-linux, not $target" >&2; exit 2 ;;
esac

hex=${HEX:-}
if [[ -z $hex ]]; then
    if [[ -x $root/target/debug/hex ]]; then hex="$root/target/debug/hex"; else hex=hex; fi
fi
if [[ $("$hex" --version 2>&1 | head -n 1) != "hex "* ]]; then
    echo "site-image.sh: $hex is not the Hex toolchain; name it in HEX." >&2
    exit 1
fi
export HEX_RUNTIME_DIR=${HEX_RUNTIME_DIR:-$root/target/release/runtimes}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Built in a copy: `hex build` writes `web` beside hex.toml, where the
# binary for this machine is.
mkdir -p "$work/src" "$work/context/site/spec"
for package in web aurelle; do
    mkdir "$work/src/$package"
    (cd "$root/site/$package" && tar -cf - --exclude ./target --exclude ./dist --exclude ./web .) |
        tar -xf - -C "$work/src/$package"
done
cd "$work/src/web"
"$hex" doc --json
"$hex" build --release --target "$target"

context="$work/context"
cp web "$context/site/web"
cp -R content public "$context/site/"
cp "$root"/docs/spec/{overview,reference,stdlib}.md "$context/site/spec/"
cp target/doc/doc.json "$context/site/doc.json"
chmod -R a+rX "$context/site"

docker build --quiet --platform "$platform" --tag "$tag" \
    --file "$site/Dockerfile" "$context"
