#!/usr/bin/env bash
# Uploads the archives of target/dist/ and writes the release list (DEP14).
#
#   scripts/release-publish.sh
#
# The archives go to the R2 bucket `hex-releases`, which answers at
# https://dl.hex.sh. The list is site/cloudflare/releases/<version> and
# `latest`, which install.sh reads; commit it and publish the site
# (scripts/site-deploy.sh --publish) for the release to be there. An archive
# that was published is never replaced: a list may name its checksum.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
base=https://dl.hex.sh
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)
lists=$root/site/cloudflare/releases
list=$(mktemp)
trap 'rm -f "$list"' EXIT

echo "version $version" >"$list"
for target in aarch64-macos x86_64-macos aarch64-linux x86_64-linux; do
    name=hex-$version-$target.tar.gz
    file=$root/target/dist/$name
    old=$(grep "^$target " "$lists/$version" 2>/dev/null || true)
    if [[ ! -f $file ]]; then
        [[ -z $old ]] || echo "$old" >>"$list"
        continue
    fi
    sum=$(shasum -a 256 "$file" | awk '{ print $1 }')
    if [[ -z $old ]]; then
        if [[ $(curl -s -o /dev/null -w '%{http_code}' -I "$base/$name") == 200 ]]; then
            echo "$name is there already; checking it below"
        else
            (cd "$root/site/cloudflare" && npx --yes wrangler@4.177.0 r2 object put "hex-releases/$name" \
                --file "$file" --remote --content-type application/gzip \
                --cache-control "public, max-age=31536000, immutable")
        fi
    fi
    there=$(curl -fsSL "$base/$name" | shasum -a 256 | awk '{ print $1 }')
    if [[ $there != "$sum" ]]; then
        echo "release-publish.sh: $base/$name has the checksum $there, not $sum; give the release a new version" >&2
        exit 1
    fi
    echo "$target $sum $base/$name" >>"$list"
done
mkdir -p "$lists"
cp "$list" "$lists/$version"
cp "$list" "$lists/latest"
chmod 644 "$lists/$version" "$lists/latest"
cat "$lists/latest"
