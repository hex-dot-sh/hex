#!/usr/bin/env bash
# Write the site, hex.sh with its documentation, from a clean checkout
# (DOC14, WEB5).
#
#   scripts/docs.sh               # writes site/web/dist/
#   scripts/docs.sh /path/to/www  # writes that folder instead
#
# Uses the `hex` of the HEX variable, or else the one on PATH, and does not
# build anything from Rust: install one first with scripts/install.sh, and
# put ~/.hex/bin in front of PATH (a `hex` that is a different program, such
# as the npm package of that name, is refused, naming what it is).
#
# In site/web/ it runs `hex doc --json` (the data of the library pages, in
# target/doc/doc.json), `hex build` (the program `web`) and `./web --build`,
# which checks every link of the pages and writes nothing if one is broken.
# It prints what those print: `wrote <folder>/`, and a line with the number
# of pages and of links checked.
#
# The folder is emptied first, because a build only adds files: it is
# replaced only when it is empty, does not exist, or holds a site written
# before (an `index.html` and a `search.json`); any other folder is left
# alone and named, so that `scripts/docs.sh .` cannot remove a project.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
site="$root/site/web"

hex=${HEX:-hex}
if ! command -v "$hex" >/dev/null 2>&1; then
    echo "docs.sh: no \`$hex\` to run; install one with scripts/install.sh and put ~/.hex/bin in front of PATH, or name it in HEX." >&2
    exit 1
fi
hex=$(command -v "$hex")
version=$("$hex" --version 2>&1 | head -n 1 || true)
if [[ $version != "hex "* ]]; then
    echo "docs.sh: $hex is not the Hex toolchain (\`$hex --version\` says: ${version:-nothing})." >&2
    echo "  Install it with scripts/install.sh, and put ~/.hex/bin in front of PATH, or name it in HEX." >&2
    exit 1
fi

# The folder, as an absolute path: ./web runs in site/web/, and a relative
# one is meant from where this was run.
out=${1:-$site/dist}
case $out in
    /*) ;;
    *) out="$PWD/$out" ;;
esac
while [[ $out != / && $out == */ ]]; do
    out=${out%/}
done
# A folder that exists, by its real name (`.`, `..` and links resolved), so
# that the check below sees what it is.
if [[ -d $out ]]; then
    out=$(cd "$out" && pwd -P)
fi

# The folder must not be, or hold, the checkout; nor be a folder that is not
# an earlier site.
case "$root/" in
    "$out"/*)
        echo "docs.sh: $out holds this checkout; give a folder of its own." >&2
        exit 1
        ;;
esac
if [[ -e $out ]]; then
    if [[ ! -d $out ]]; then
        echo "docs.sh: $out exists and is not a folder." >&2
        exit 1
    fi
    if [[ -n $(ls -A "$out") && ! ( -f $out/index.html && -f $out/search.json ) ]]; then
        echo "docs.sh: $out has files that are not a site written by this script; empty it or give another folder." >&2
        exit 1
    fi
fi

cd "$site"
"$hex" doc --json
"$hex" build
# Emptied only now that `hex doc` and `hex build` have worked. The build checks
# the links before it writes anything, but a failure after that (a disk that is
# full) must not leave half a site that looks like a finished one.
rm -rf "$out"
if ! ./web --build --out-dir "$out"; then
    rm -rf "$out"
    exit 1
fi
