#!/usr/bin/env bash
# Builds the pages of hex.sh and publishes them on Cloudflare (D375, DEP6).
#
#   scripts/site-deploy.sh             # build site/cloudflare/dist only
#   scripts/site-deploy.sh --serve     # and serve it here, on port 8787
#   scripts/site-deploy.sh --publish   # and publish it
#
# Publishing needs `npx wrangler login` once, or CLOUDFLARE_API_TOKEN. The
# Run buttons send to RUN_URL, the machine of site/run/ on Fly.io; RUN_URL=off
# leaves them out. Another address also goes into connect-src of
# site/cloudflare/_headers. HEX names the `hex` to use (target/debug/hex).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
hex=${HEX:-$root/target/debug/hex}
wrangler=wrangler@4.177.0
action=${1:-}
case $action in
    "" | --serve | --publish) ;;
    *) echo "usage: scripts/site-deploy.sh [--serve | --publish]" >&2; exit 2 ;;
esac
if [[ $action == --publish && -n $(git -C "$root" status --porcelain -- site lib crates) ]]; then
    echo "site-deploy.sh: commit the changes in site/, lib/ and crates/ first" >&2
    exit 1
fi
# Publishing from behind main takes back what others published: once it put an
# older release in releases/latest.
if [[ $action == --publish ]]; then
    git -C "$root" fetch --quiet origin main
    if [[ -n $(git -C "$root" diff --name-only HEAD...FETCH_HEAD -- site lib) ]]; then
        echo "site-deploy.sh: main has changes in site/ or lib/ that are not here; merge it first" >&2
        exit 1
    fi
fi

dist=$root/site/cloudflare/dist
rm -rf "$dist"
cd "$root/site/web"
"$hex" doc --json
"$hex" build
RUN_URL=${RUN_URL:-https://run.hex.sh/run} ./web --build --out-dir "$dist"
"$root/scripts/site-lastmod.py" "$dist/sitemap.xml"
cp "$root/site/cloudflare/_headers" "$root/site/cloudflare/_redirects" "$dist/"
# The lists install.sh reads (scripts/release-publish.sh).
cp -R "$root/site/cloudflare/releases" "$dist/releases"

cd "$root/site/cloudflare"
case $action in
    --serve) exec npx --yes "$wrangler" dev --port 8787 ;;
    --publish) exec npx --yes "$wrangler" deploy ;;
esac
