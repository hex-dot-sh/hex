#!/usr/bin/env bash
# Checks that a `hex` binary can be moved to another machine (REL2, REL3).
#
#   scripts/release-check.sh [path/to/hex]     default: target/release/hex
#
# Every library a macOS binary needs has to come with the system, under
# /usr/lib or /System: one of Homebrew's, or of this checkout, would keep it
# from starting on a machine without it. A Linux binary may need only glibc
# and libgcc_s, and no glibc newer than 2.31, that of Debian 11 (D380).
#
# It reads the binary and does not run it, so a Mac can check one for Linux,
# and either architecture. It needs `otool` for a macOS binary, and `objdump`
# for a Linux one: both come with Xcode's tools, the second with binutils.
set -euo pipefail

glibc=2.31
root=$(cd "$(dirname "$0")/.." && pwd)
hex=${1:-$root/target/release/hex}
unknown() { echo "release-check.sh: $*" >&2; exit 2; }
refuse() {
    echo "release-check.sh: $hex $1:" >&2
    printf '%s\n' "$2" | sed 's/^/  /' >&2
    echo "$3" >&2
    exit 1
}

[[ -f $hex ]] || unknown "no file $hex; build it with \`cargo build --release -p hex-cli\`."

macos() {
    command -v otool >/dev/null || unknown "no \`otool\` to read a macOS binary; check it on a Mac."
    # The first line of each architecture names the file, with no tab.
    local libraries outside oldest
    libraries=$(otool -L "$hex" | sed -n 's/^	\(.*\) (compatibility version.*/\1/p')
    [[ -n $libraries ]] || unknown "otool lists no library for $hex; every macOS program has one."
    outside=$(printf '%s\n' "$libraries" | grep -vE '^(/usr/lib|/System)/' || true)
    [[ -z $outside ]] || refuse "needs libraries that do not come with macOS" "$outside" \
        "Link them statically (crates/hex-cli/build.rs does that for zstd)."
    oldest=$(otool -l "$hex" | awk '$1 == "minos" { print $2; exit }')
    echo "ok: $hex ($(lipo -archs "$hex")) needs only the libraries of macOS ${oldest:-?} or newer"
}

linux() {
    command -v objdump >/dev/null || unknown "no \`objdump\` to read a Linux binary; install binutils."
    local read libraries outside newest
    read=$(objdump -p "$hex")
    libraries=$(printf '%s\n' "$read" | awk '$1 == "NEEDED" { print $2 }')
    [[ -n $libraries ]] || unknown "objdump lists no library for $hex, which should need glibc (D380)."
    outside=$(printf '%s\n' "$libraries" |
        grep -vE '^(lib(c|m|dl|pthread|rt)\.so\.[0-9]+|libgcc_s\.so\.1|ld-linux.*\.so\.[0-9]+)$' || true)
    [[ -z $outside ]] || refuse "needs libraries that not every Linux has" "$outside" \
        "Link them statically (scripts/release-linux.Dockerfile, /opt/static)."
    newest=$(printf '%s\n' "$read" | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sed 's/GLIBC_//' | sort -uV | tail -n 1)
    [[ -n $newest ]] || unknown "objdump lists no version of glibc for $hex."
    if [[ $(printf '%s\n' "$glibc" "$newest" | sort -V | tail -n 1) != "$glibc" ]]; then
        refuse "needs a newer glibc than $glibc" "GLIBC_$newest" \
            "Build it with scripts/release-linux.sh, in Debian 11."
    fi
    echo "ok: $hex needs only glibc $newest or newer, and libgcc_s"
}

# The first four bytes: ELF, or Mach-O of one architecture or of several.
case $(od -An -tx1 -N4 "$hex" | tr -d ' \n') in
    7f454c46) linux ;;
    cffaedfe | cafebabe) macos ;;
    *) unknown "$hex is not a macOS or Linux binary." ;;
esac
