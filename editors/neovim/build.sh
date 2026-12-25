#!/bin/sh
# Builds parser/hex.so from the tree-sitter grammar of Hex (T441), for
# Neovim's own tree-sitter: in this folder, or in the folder given (which
# then goes on the runtimepath too). Needs a C compiler. Run again after the
# grammar changes.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
grammar="$here/../tree-sitter-hex/src"
out=${1:-$here}
mkdir -p "$out/parser"
cc=${CC:-cc}
case "$(uname -s)" in
  Darwin) shared="-dynamiclib" ;;
  *) shared="-shared" ;;
esac
"$cc" -O2 -fPIC $shared -I "$grammar" \
  "$grammar/parser.c" "$grammar/scanner.c" -o "$out/parser/hex.so"
echo "built $out/parser/hex.so"
