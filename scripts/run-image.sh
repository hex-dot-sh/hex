#!/usr/bin/env bash
# Builds the image of the Run machine (DEP10), from the archive of a release
# for Linux and the committed sources of the site.
#
#   scripts/run-image.sh target/dist/hex-0.1.0-pre.1-x86_64-linux.tar.gz
#   scripts/run-image.sh <archive for aarch64-linux> --tag hex-run:arm64
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
archive=${1:?usage: scripts/run-image.sh <archive> [--tag <tag>]}
tag=hex-run
[[ ${2:-} != --tag ]] || tag=${3:?--tag needs a name}
case $archive in
    *-x86_64-linux.tar.gz) platform=linux/amd64 ;;
    *-aarch64-linux.tar.gz) platform=linux/arm64 ;;
    *) echo "run-image.sh: $archive is not an archive for Linux" >&2; exit 2 ;;
esac

context=$(mktemp -d)
trap 'rm -rf "$context"' EXIT
mkdir "$context/hex"
tar -xzf "$archive" -C "$context/hex"
git -C "$root" archive HEAD site/web site/aurelle | tar -xf - -C "$context"
cp "$root"/site/run/{start,sandbox}.sh "$context/"
git -c advice.detachedHead=false clone --quiet --depth 1 --branch v0.0.1 \
    https://github.com/hex-dot-sh/htmx "$context/htmx"
rm -rf "$context/htmx/.git"
docker build --platform "$platform" --tag "$tag" --file "$root/site/run/Dockerfile" "$context"
