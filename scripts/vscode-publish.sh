#!/usr/bin/env bash
# Publishes one .vsix to the Visual Studio Marketplace and to Open VSX
# (T439, D408): the same file to both.
#
#   scripts/vscode-publish.sh --dry-run            # check and show, send nothing
#   scripts/vscode-publish.sh                      # package, check, publish
#   scripts/vscode-publish.sh target/vscode/hex-0.1.0.vsix
#   scripts/vscode-publish.sh --only open-vsx some.vsix
#
# Tokens come from the environment, and are never printed or put on a
# command line:
#
#   VSCE_PAT   the Marketplace. Microsoft retires the tokens for all
#              organizations on 2027-01-27; in GitHub Actions, with
#              `id-token: write` and a Trusted Publishing policy of the
#              publisher, none is needed.
#   OVSX_PAT   Open VSX, https://open-vsx.org/user-settings/tokens
#
# A version is published once: a store that has it already is left as it is,
# so a run that failed halfway can be run again.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
ovsx=ovsx@1.5.0
usage() {
    echo "usage: vscode-publish.sh [--dry-run] [--only marketplace|open-vsx] [file.vsix]" >&2
    exit 2
}
fail() {
    echo "vscode-publish: $1" >&2
    exit 1
}

dry=
only=
vsix=
while [[ $# -gt 0 ]]; do
    case $1 in
        --dry-run) dry=1 ;;
        --only)
            [[ ${2:-} == marketplace || ${2:-} == open-vsx ]] || usage
            only=$2
            shift
            ;;
        -*) usage ;;
        *)
            [[ -z $vsix ]] || usage
            vsix=$1
            ;;
    esac
    shift
done

if [[ -z $vsix ]]; then
    vsix=$("$root/scripts/vscode-package.sh" | tail -n 1)
fi
[[ -f $vsix ]] || fail "there is no $vsix"
vsix=$(cd "$(dirname "$vsix")" && pwd)/$(basename "$vsix")
"$root/scripts/vscode-check-vsix.sh" "$vsix"

# What the file says it is, not what the checkout says.
read -r publisher name version < <(unzip -p "$vsix" extension/package.json |
    node -e 'const m = JSON.parse(require("fs").readFileSync(0, "utf8")); console.log(m.publisher, m.name, m.version)')
[[ $publisher == hex-dot-sh ]] || fail "the publisher is $publisher, not hex-dot-sh"
changes=$(unzip -p "$vsix" extension/changelog.md)
grep -qxF "## $version" <<<"$changes" || fail "CHANGELOG.md has no section \"## $version\""

# Every token first, so that one that is missing stops it before the first
# store has the version and the second does not.
marketplace=()
if [[ $only != open-vsx ]]; then
    if [[ -n ${VSCE_PAT:-} ]]; then
        how="VSCE_PAT"
    elif [[ -n ${ACTIONS_ID_TOKEN_REQUEST_URL:-} ]]; then
        how="Trusted Publishing"
        marketplace=(--oidc)
    else
        how="no token"
        [[ -n $dry ]] || fail "VSCE_PAT is not set; nothing was published"
    fi
    echo "Visual Studio Marketplace: $publisher.$name $version ($how)"
fi
if [[ $only != marketplace ]]; then
    if [[ -n ${OVSX_PAT:-} ]]; then
        how="OVSX_PAT"
    else
        how="no token"
        [[ -n $dry ]] || fail "OVSX_PAT is not set; nothing was published"
    fi
    echo "Open VSX: $publisher.$name $version ($how)"
fi
if [[ -n $dry ]]; then
    echo "dry run: nothing was published"
    exit 0
fi

if [[ $only != open-vsx ]]; then
    (cd "$root/editors/vscode" &&
        npx --no-install vsce publish --packagePath "$vsix" --skip-duplicate ${marketplace[@]+"${marketplace[@]}"})
fi
if [[ $only != marketplace ]]; then
    npx --yes "$ovsx" publish "$vsix" --skip-duplicate
fi
