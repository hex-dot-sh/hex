#!/usr/bin/env bash
# Checks that a `hex` binary can be moved to another machine (REL2).
#
#   scripts/release-check.sh [path/to/hex]     default: target/release/hex
#
# On macOS it reads `otool -L`: every library has to be one that comes with
# the system, under /usr/lib or /System. A path of Homebrew's, or of this
# checkout, is an error, since the binary would not start on a machine
# without it. It reads a binary of either architecture. It also prints the
# oldest macOS the binary says it runs on.
#
# Linux is REL3: this refuses there rather than pass without looking.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
hex=${1:-$root/target/release/hex}

if [[ ! -f $hex ]]; then
    echo "release-check.sh: no file $hex; build it with \`cargo build --release -p hex-cli\`." >&2
    exit 2
fi
if [[ $(uname -s) != Darwin ]]; then
    echo "release-check.sh: only macOS binaries can be checked yet (REL3 adds Linux)." >&2
    exit 2
fi

# The first line of each architecture names the file, with no tab.
if ! listed=$(otool -L "$hex" 2>&1) || [[ $listed == *"not an object file"* ]]; then
    echo "release-check.sh: $hex is not a macOS binary." >&2
    exit 2
fi
libraries=$(printf '%s\n' "$listed" | sed -n 's/^	\(.*\) (compatibility version.*/\1/p')
if [[ -z $libraries ]]; then
    echo "release-check.sh: otool lists no library for $hex; every macOS program has one." >&2
    exit 2
fi

outside=$(printf '%s\n' "$libraries" | grep -vE '^(/usr/lib|/System)/' || true)
if [[ -n $outside ]]; then
    echo "release-check.sh: $hex needs libraries that do not come with macOS:" >&2
    printf '%s\n' "$outside" | sed 's/^/  /' >&2
    echo "Link them statically (crates/hex-cli/build.rs does that for zstd)." >&2
    exit 1
fi

oldest=$(otool -l "$hex" | awk '$1 == "minos" { print $2; exit }')
echo "ok: $hex ($(lipo -archs "$hex")) needs only the libraries of macOS ${oldest:-?} or newer"
