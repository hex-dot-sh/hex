#!/usr/bin/env bash
# Checks what is inside a .vsix of the Hex extension (T437):
#
#   scripts/vscode-check-vsix.sh hex-0.1.0.vsix
#
# It must hold the grammar, the language configuration, the client in one
# file, the icon and the documents, and nothing else: no sources, no
# node_modules, no maps, no build files. Exits 1 and says what is wrong.
set -euo pipefail

if [[ $# -ne 1 || ! -f $1 ]]; then
    echo "usage: vscode-check-vsix.sh <file.vsix>" >&2
    exit 2
fi
vsix=$1
status=0
fail() {
    echo "vscode-check-vsix: $1" >&2
    status=1
}

# One path per line, as the zip stores them.
listing=$(unzip -Z1 "$vsix")

# What the extension is made of; every other path in the package is an error.
required=(
    "extension/package.json"
    "extension/readme.md"
    "extension/changelog.md"
    "extension/LICENSE.txt"
    "extension/media/icon.png"
    "extension/language-configuration.json"
    "extension/syntaxes/hex.tmLanguage.json"
    "extension/dist/extension.js"
)
# vsce lowercases README.md and CHANGELOG.md and gives LICENSE a .txt. It also
# writes the two files below itself.
generated=("extension.vsixmanifest" "[Content_Types].xml")

for path in "${required[@]}"; do
    grep -qxF -- "$path" <<<"$listing" || fail "missing $path"
done
while IFS= read -r path; do
    known=0
    for ok in "${required[@]}" "${generated[@]}"; do
        [[ $path == "$ok" ]] && known=1
    done
    [[ $known == 1 ]] || fail "does not belong in the package: $path"
done <<<"$listing"

# The client is bundled: no copy of a package to find at run time, and the
# one thing left outside is `vscode`, which the editor provides.
if grep -qxF "extension/dist/extension.js" <<<"$listing"; then
    code=$(unzip -p "$vsix" extension/dist/extension.js)
    grep -qE 'require\("vscode"\)' <<<"$code" || fail "dist/extension.js does not require \"vscode\""
    if grep -qE 'require\("vscode-languageclient' <<<"$code"; then
        fail "dist/extension.js still requires vscode-languageclient: it is not bundled"
    fi
    grep -q "hex.serverPath" <<<"$code" || fail "dist/extension.js does not read hex.serverPath"
fi

# The manifest points at files that are in the package.
if grep -qxF "extension/package.json" <<<"$listing"; then
    manifest=$(unzip -p "$vsix" extension/package.json)
    paths=$(node -e '
        const m = JSON.parse(require("fs").readFileSync(0, "utf8"));
        const out = [m.main, m.icon];
        for (const g of m.contributes.grammars) out.push(g.path);
        for (const l of m.contributes.languages) out.push(l.configuration);
        console.log(out.map((p) => p.replace(/^\.\//, "")).join("\n"));
        if (m.dependencies && Object.keys(m.dependencies).length) {
            console.log("DEPENDENCIES");
        }
    ' <<<"$manifest") || fail "package.json is not valid JSON"
    while IFS= read -r path; do
        if [[ $path == DEPENDENCIES ]]; then
            fail "package.json has dependencies, but node_modules is not in the package"
        elif ! grep -qxF -- "extension/$path" <<<"$listing"; then
            fail "package.json names $path, which is not in the package"
        fi
    done <<<"$paths"
fi

if [[ $status == 0 ]]; then
    echo "vscode-check-vsix: $(wc -l <<<"$listing" | tr -d ' ') files, ok"
fi
exit $status
