#!/usr/bin/env bash
# Autobahn's fuzzing client against Http.WebSocket (T214, D200), in Docker.
#
#   scripts/autobahn.sh            # the echo server on this machine
#   scripts/autobahn.sh --linux    # the echo server on Linux, in Docker
#
# Runs scripts/autobahn/echo.hex on port 9001 and crossbario/autobahn-
# testsuite against it. The subset is sections 1 to 7, 9 and 10: 12 and 13
# are permessage-deflate, which Http.WebSocket does not offer.
#
# On this machine the server is built with target/debug/hex, and Autobahn
# reaches it through host.docker.internal; on macOS, with Autobahn's
# x86-64 image emulated, that path has dropped a connection now and then,
# which ends the run early. With --linux the server is built and run in
# the hex-linux:arm64 image of scripts/linux.sh, with its shared target
# volume, on a Docker network of its own with Autobahn.
#
# The reports go to target/autobahn/ (index.html); the summary counts each
# behaviour, and the script fails when a case failed or not all of them ran.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/target/autobahn"
linux=0
if [[ ${1:-} == --linux ]]; then
    linux=1
fi
rm -rf "$out"
mkdir -p "$out/reports"

network=hex-autobahn
echo_name=hex-autobahn-echo
cleanup() {
    if [[ -n ${server:-} ]]; then
        kill "$server" 2> /dev/null || true
    fi
    if [[ $linux -eq 1 ]]; then
        docker stop "$echo_name" > /dev/null 2>&1 || true
        docker network rm "$network" > /dev/null 2>&1 || true
    fi
}
trap cleanup EXIT

if [[ $linux -eq 1 ]]; then
    docker network create "$network" > /dev/null 2>&1 || true
    docker run -d --rm --name "$echo_name" --network "$network" \
        --platform linux/arm64 \
        -v "$root:/src" \
        -v hex-linux-target-arm64:/src/target \
        -v hex-linux-cargo-registry:/usr/local/cargo/registry \
        -v hex-linux-cargo-git:/usr/local/cargo/git \
        -w /src \
        -e RUSTUP_TOOLCHAIN=1.99.1 \
        -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}" \
        hex-linux:arm64 \
        bash -c 'cargo build -q -p hex-cli -p hex-runtime \
            && mkdir -p /tmp/echo && cp scripts/autobahn/echo.hex /tmp/echo \
            && cd /tmp/echo && /src/target/debug/hex build echo.hex \
            && exec ./echo 9001' > /dev/null
    # Building may take minutes on a cold volume.
    until docker logs "$echo_name" 2>&1 | grep -q "listening on 9001"; do
        if ! docker ps --format '{{.Names}}' | grep -qx "$echo_name"; then
            echo "autobahn.sh: the echo server did not start" >&2
            exit 1
        fi
        sleep 2
    done
    url="ws://$echo_name:9001"
    docker_network=(--network "$network")
else
    cp "$root/scripts/autobahn/echo.hex" "$out/echo.hex"
    (cd "$out" && "$root/target/debug/hex" build echo.hex)
    "$out/echo" 9001 > "$out/server.log" 2>&1 &
    server=$!
    for _ in $(seq 100); do
        nc -z 127.0.0.1 9001 2> /dev/null && break
        sleep 0.1
    done
    url="ws://host.docker.internal:9001"
    docker_network=()
fi

sed "s|ws://host.docker.internal:9001|$url|" \
    "$root/scripts/autobahn/fuzzingclient.json" > "$out/fuzzingclient.json"
docker run --rm --name hex-autobahn ${docker_network[@]+"${docker_network[@]}"} \
    -v "$out/fuzzingclient.json:/config/fuzzingclient.json:ro" \
    -v "$out/reports:/reports" \
    crossbario/autobahn-testsuite \
    wstest -m fuzzingclient -s /config/fuzzingclient.json > "$out/autobahn.log" 2>&1

python3 - "$out/reports/index.json" "$out/autobahn.log" <<'PY'
import ast, collections, json, sys
try:
    cases = json.load(open(sys.argv[1])).get("hex", {})
except FileNotFoundError:
    cases = {}
if not cases:
    sys.exit("no case ran: see target/autobahn/autobahn.log")
behavior = collections.Counter(c["behavior"] for c in cases.values())
close = collections.Counter(c["behaviorClose"] for c in cases.values())
print(f"{len(cases)} cases: {dict(behavior)}; close: {dict(close)}")
for name, c in sorted(cases.items(), key=lambda kv: [int(p) for p in kv[0].split(".")]):
    if c["behavior"] != "OK" or c["behaviorClose"] != "OK":
        print(f"  {name}: {c['behavior']}, close {c['behaviorClose']}")
failed = behavior["FAILED"] + close["FAILED"]
# Autobahn stops at a connection it could not make, with the rest unrun.
listed = [l for l in open(sys.argv[2]) if l.startswith("Cases = ")]
wanted = len(ast.literal_eval(listed[0][len("Cases = "):])) if listed else len(cases)
if len(cases) < wanted:
    print(f"only {len(cases)} of {wanted} cases ran: see target/autobahn/autobahn.log")
    failed += 1
sys.exit(1 if failed else 0)
PY
