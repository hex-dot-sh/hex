#!/usr/bin/env bash
# Check an image of scripts/site-image.sh (DEP4, DEP5): it answers what the
# `web` of this machine answers, within the memory of the host's smallest
# machine, and stops when it is told to.
#
#   scripts/site-image-check.sh hex-site        # with 256 MB
#   scripts/site-image-check.sh hex-site 512
#
# Build `site/web/web` first (`hex doc --json` and `hex build` in site/web).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
image=${1:?give the name of the image}
memory=${2:-256}
work=$(mktemp -d)
name="hex-site-check-$$"
local_pid=
finish() {
    docker rm -f "$name" >/dev/null 2>&1 || true
    [[ -z $local_pid ]] || kill "$local_pid" 2>/dev/null || true
    rm -rf "$work"
}
trap finish EXIT

free_port() {
    python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'
}
wait_for() {
    for _ in $(seq 100); do
        curl -fs -o /dev/null "$1/health" && return 0
        sleep 0.1
    done
    echo "site-image-check: $1 did not start" >&2
    docker logs "$name" >&2 || true
    exit 1
}

here="http://127.0.0.1:$(free_port)"
(cd "$root/site/web" && RUN_URL=off exec ./web --port "${here##*:}" >/dev/null) &
local_pid=$!
docker run -d --name "$name" --memory "${memory}m" --memory-swap "${memory}m" \
    --read-only -p 127.0.0.1::8080 "$image" >/dev/null
there="http://$(docker port "$name" 8080/tcp | head -n 1)"
wait_for "$here"
wait_for "$there"

# The same status, type and body, for every page the search knows, and for
# files, an address with nothing, and `/run`, which must not be there.
curl -fs "$here/search.json" >"$work/search.json"
python3 - "$work/search.json" >"$work/paths" <<'PY'
import json, sys
pages = {e["url"].split("#")[0] for e in json.load(open(sys.argv[1]))}
pages |= {"/", "/docs", "/install", "/design", "/play", "/std/all", "/search.json",
          "/aurelle.css", "/install.sh", "/search.js", "/favicon.svg", "/nothing-here", "/run"}
print("\n".join(sorted(pages)))
PY
answer() { curl -s -w '\n%{http_code} %{content_type}\n' "$1"; }
count=0
while read -r path; do
    answer "$here$path" >"$work/a"
    answer "$there$path" >"$work/b"
    if ! cmp -s "$work/a" "$work/b"; then
        echo "site-image-check: $path differs from the local server:" >&2
        diff "$work/a" "$work/b" | cut -c1-300 | head -n 6 >&2
        exit 1
    fi
    count=$((count + 1))
done <"$work/paths"
echo "$count addresses answer the same"

# Twenty readers at a time, over every page.
sed "s|^|url = $there|; s|\$|\noutput = /dev/null|" "$work/paths" >"$work/urls"
for _ in 1 2 3; do cat "$work/urls"; done >"$work/load"
curl -s --parallel --parallel-max 20 --config "$work/load"
# The index of the search, fifty readers at once: made for each of them, it
# took all the memory (D374).
for _ in $(seq 500); do printf 'url = %s/search.json\noutput = /dev/null\n' "$there"; done >"$work/search-load"
curl -s --compressed --parallel --parallel-max 50 --config "$work/search-load"
if [[ $(docker inspect -f '{{.State.Running}} {{.State.OOMKilled}}' "$name") != "true false" ]]; then
    echo "site-image-check: the image did not live through the load with $memory MB" >&2
    exit 1
fi
echo "with $memory MB, after the load: $(docker stats --no-stream --format '{{.MemUsage}}' "$name")"

docker stop --timeout 10 "$name" >/dev/null
code=$(docker inspect -f '{{.State.ExitCode}}' "$name")
if [[ $code != 0 ]]; then
    echo "site-image-check: it exited with $code when it was told to stop" >&2
    exit 1
fi
echo "it stops when it is told to"
docker image inspect -f 'size {{.Size}} bytes' "$image"
