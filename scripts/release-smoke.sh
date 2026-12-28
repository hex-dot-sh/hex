#!/usr/bin/env bash
# Tries the archive of a release as someone who has only that (REL5).
#
#   scripts/release-smoke.sh target/dist/hex-0.1.0-pre.4-aarch64-macos.tar.gz
#
# The programs run with an empty home and the PATH of a new machine. On
# macOS they also cannot read Homebrew, Rust, or this checkout, so a binary
# that needs one of them fails here. Linux runs this in a container that
# has `cc` and no more.
#
# With HEX_SMOKE_ZIG, a folder with `zig`, it also builds programs for
# Windows into the folder HEX_SMOKE_WINDOWS, each with what it prints here
# in <name>.out, to be run there.
set -euo pipefail

archive=${1:?usage: scripts/release-smoke.sh <archive>}
archive=$(cd "$(dirname "$archive")" && pwd -P)/$(basename "$archive")
root=$(cd "$(dirname "$0")/.." && pwd -P)
if [[ -n ${HEX_SMOKE_ZIG:-} ]]; then
    exes=${HEX_SMOKE_WINDOWS:?a folder for the programs for Windows}
    mkdir -p "$exes"
    exes=$(cd "$exes" && pwd -P)
fi
work=$(cd "$(mktemp -d)" && pwd -P)
server=''
trap '[[ -z $server ]] || kill "$server" 2>/dev/null; rm -rf "$work"' EXIT

mkdir "$work/hex" "$work/home" "$work/tmp" "$work/try"
tar -xzf "$archive" -C "$work/hex"
cp "$root"/examples/m1/{fib,shapes,mutation}.hex "$work/try/"
cat >"$work/try/serve.hex" <<'H'
let app = Http.router()->Http.get("/", _ => Ok(Http.text("Hello from Hex")))

pub let main = (_args: array<string>): result<unit, Error.t> => {
  try Http.serve(app, ~port=38417)->Error.context("serving")
  Ok()
}
H
cd "$work/try"

clean=(env -i "HOME=$work/home" "TMPDIR=$work/tmp" "PATH=$work/hex/bin:/usr/bin:/bin:/usr/sbin:/sbin")
if [[ $(uname -s) == Darwin ]]; then
    clean+=(sandbox-exec -p "(version 1)(allow default)(deny file-read*
        (subpath \"/opt/homebrew\") (subpath \"/usr/local\") (subpath \"$HOME/.cargo\")
        (subpath \"$HOME/.rustup\") (subpath \"$HOME/.hex\") (subpath \"$root\"))")
fi
step() {
    local what=$1
    shift
    if ! "${clean[@]}" "$@" >"$work/out" 2>&1; then
        echo "FAIL $what: $*" >&2
        cat "$work/out" >&2
        exit 1
    fi
    echo "ok   $what"
}

step "hex --version" hex --version
cat "$work/out"
step "hex new" hex new hello
cd hello
step "hex build" hex build
step "the program" ./hello
step "hex build --release" hex build --release
step "the release program" ./hello
step "hex test" hex test
step "hex fmt" hex fmt
cd ..
for program in fib shapes mutation; do
    step "$program.hex" hex build "$program.hex"
    step "$program" "./$program"
done
step "serve.hex" hex build --release serve.hex
"${clean[@]}" ./serve >"$work/served" 2>&1 &
server=$!
for _ in $(seq 1 50); do
    got=$(curl -s http://127.0.0.1:38417/ || true)
    [[ -z $got ]] || break
    sleep 0.1
done
[[ $got == "Hello from Hex" ]] || { echo "FAIL the server answered \"$got\"" >&2; cat "$work/served" >&2; exit 1; }
echo "ok   the server answers"
body='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}'
printf 'Content-Length: %d\r\n\r\n%s' "${#body}" "$body" | "${clean[@]}" hex lsp >"$work/out" 2>&1 || true
grep -q '"serverInfo"' "$work/out" || { echo "FAIL hex lsp" >&2; cat "$work/out" >&2; exit 1; }
echo "ok   hex lsp"

# The runtime for Windows is in the archive; `zig` is not on a new machine.
if "${clean[@]}" hex build --target x86_64-windows fib.hex >"$work/out" 2>&1 ||
    ! grep -q 'https://ziglang.org/download/' "$work/out"; then
    echo "FAIL hex build --target x86_64-windows does not ask for zig" >&2
    cat "$work/out" >&2
    exit 1
fi
echo "ok   --target x86_64-windows asks for zig"
[[ -n ${HEX_SMOKE_ZIG:-} ]] || exit 0
clean+=(env "PATH=$work/hex/bin:$HEX_SMOKE_ZIG:/usr/bin:/bin:/usr/sbin:/sbin")
for program in fib shapes mutation; do
    "${clean[@]}" "./$program" >"$exes/$program.out"
    for mode in debug release; do
        flags=()
        [[ $mode == debug ]] || flags=(--release)
        step "$program.exe ($mode)" hex build "${flags[@]+"${flags[@]}"}" --target x86_64-windows "$program.hex"
        mv "$program.exe" "$exes/$program-$mode.exe"
    done
done
