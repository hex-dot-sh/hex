#!/usr/bin/env bash
# Writes the VS Code extension of editors/vscode as a .vsix (T437), then
# checks what is in it:
#
#   scripts/vscode-package.sh [out.vsix]
#
# The default is target/vscode/hex-<version>.vsix. It bundles the extension
# and its language client into one file (esbuild), packs it with vsce, and
# runs scripts/vscode-check-vsix.sh on the result. Needs Node and, once,
# `npm ci` in editors/vscode (done here when node_modules is missing).
# Nothing is published: that is T439, with its own script and its own token.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
ext=$root/editors/vscode

version=$(node -p "require('$ext/package.json').version")
out=${1:-$root/target/vscode/hex-$version.vsix}
mkdir -p "$(dirname "$out")"
# vsce is given a path, and a relative one means relative to editors/vscode.
out=$(cd "$(dirname "$out")" && pwd)/$(basename "$out")

cd "$ext"
if [[ ! -d node_modules/@vscode/vsce ]]; then
    npm ci
fi
npm run --silent build -- --minify
# No repository field yet (the project has no public URL): vsce would stop
# to ask about it.
npx --no-install vsce package --no-dependencies --allow-missing-repository --out "$out"
"$root/scripts/vscode-check-vsix.sh" "$out"
echo "$out"
