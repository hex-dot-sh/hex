#!/usr/bin/env bash
# Programs built with `hex build --target aarch64-ios-simulator` (D462), and
# run in the simulator of iOS, where they must do what they do on this Mac.
#
#   scripts/ios.sh               # all of them, debug and --release
#   scripts/ios.sh tails native  # some
#
# The programs are those of examples/m1 and, as for Windows
# (scripts/windows.sh), of crates/hex-cli/tests/windows, and those of
# crates/hex-cli/tests/ios. They run inside the system of the simulator but not
# as apps, so nothing is on its screen. One is linked for a real iPhone too.
#
# It needs a Mac with Xcode, target/debug/hex with its runtime beside it, and
# `scripts/runtimes.sh target/debug aarch64-ios aarch64-ios-simulator`. The
# simulator is one of its own, which is gone afterwards.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
export hex=$root/target/debug/hex
work=$(mktemp -d)
cp "$root"/examples/m1/*.hex "$root"/crates/hex-cli/tests/many_parts.hex "$work"
for file in "$root"/crates/hex-cli/tests/windows/*.hex; do
    # That one goes on until it is ended, which `simctl` cannot do.
    [[ $file == */server.hex ]] || cp "$file" "$work"
done
cp -R "$root"/crates/hex-cli/tests/{windows/native,windows/cmake,ios/start} "$work"

device=$(xcrun simctl create hex-test "iPhone 16")
export device
trap 'xcrun simctl shutdown "$device" 2>/dev/null; xcrun simctl delete "$device"; rm -rf "$work"' EXIT
xcrun simctl boot "$device"

# What is the same in every run: what Rust says of a panic without the thread
# it was on, and a log without the time.
same() {
    sed -E "s/^thread '[^']*' \([0-9]+\)/thread/; s/^time=[^ ]* //" "$1"
}

# Builds the program $1 here and for iOS, and compares what each does.
check() {
    local name=$1 file= args=(--port "two words" "hé") mode flags status wanted
    if [[ -d $name ]]; then
        cd "$name"
    else
        mkdir "$name-alone"
        mv "$name.hex" "$name-alone"
        cd "$name-alone"
        file=$name.hex
    fi
    "$hex" build ${file:+"$file"}
    wanted=0
    HEX_LEAK_CHECK=1 "./$name" "${args[@]}" >here.out 2>here.err || wanted=$?
    for mode in debug release; do
        flags=(--target aarch64-ios-simulator)
        [[ $mode == debug ]] || flags+=(--release)
        "$hex" build "${flags[@]}" ${file:+"$file"}
        status=0
        SIMCTL_CHILD_HEX_LEAK_CHECK=1 perl -e 'alarm 60; exec @ARGV' xcrun simctl spawn \
            "$device" "$PWD/$name" "${args[@]}" >got.out 2>got.err || status=$?
        if diff here.out got.out && diff <(same here.err) <(same got.err) &&
            [[ $status == "$wanted" ]]; then
            echo "ok      $name-$mode"
        else
            echo "FAILED  $name-$mode: status $status, not $wanted"
            return 1
        fi
    done
}
export -f same check

mkdir "$work/phone"
cd "$work/phone"
cp "$root/examples/m1/fib.hex" .
"$hex" build --release --target aarch64-ios fib.hex
xcrun vtool -show-build fib | grep 'platform IOS$' >/dev/null
echo "ok      linked for a phone"
cd "$work"
rm -r phone

if [[ $# -gt 0 ]]; then
    printf '%s\n' "$@"
else
    for name in *; do echo "${name%.hex}"; done
fi | xargs -P 4 -I{} bash -euo pipefail -c 'check {}'
