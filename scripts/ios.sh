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
# as apps, so nothing is on its screen. One is linked for a real iPhone too,
# and one that has `[app]` is made into an app, which the simulator opens.
#
# It needs a Mac with Xcode, target/debug/hex with its runtime beside it, and
# `scripts/runtimes.sh target/debug aarch64-ios aarch64-ios-simulator`. The
# simulator is one of its own, which is gone afterwards.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
export root hex=$root/target/debug/hex
work=$(mktemp -d)
apps=$(mktemp -d)
export apps
cp "$root"/examples/m1/*.hex "$root"/crates/hex-cli/tests/many_parts.hex "$work"
for file in "$root"/crates/hex-cli/tests/windows/*.hex; do
    # That one goes on until it is ended, which `simctl` cannot do.
    [[ $file == */server.hex ]] || cp "$file" "$work"
done
cp -R "$root"/crates/hex-cli/tests/{windows/native,windows/cmake,ios/start} "$work"

device=$(xcrun simctl create hex-test "iPhone 16")
export device
trap 'xcrun simctl shutdown "$device" 2>/dev/null; xcrun simctl delete "$device"; rm -rf "$work" "$apps"' EXIT
xcrun simctl boot "$device"

# What is the same in every run: what Rust says of a panic without the thread
# it was on, and a log without the time.
same() {
    sed -E "s/^thread '[^']*' \([0-9]+\)/thread/; s/^time=[^ ]* //" "$1"
}

# Builds the program $1 here and for iOS, and compares what each does.
check() {
    local name=$1 file= args=(--port "two words" "hé") mode flags status wanted app made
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
        made=$PWD/$name
        for app in *.app; do
            [[ ! -d $app ]] || made=$PWD/$app/$name
        done
        SIMCTL_CHILD_HEX_LEAK_CHECK=1 perl -e 'alarm 60; exec @ARGV' xcrun simctl spawn \
            "$device" "$made" "${args[@]}" >got.out 2>got.err || status=$?
        if diff here.out got.out && diff <(same here.err) <(same got.err) &&
            [[ $status == "$wanted" ]]; then
            echo "ok      $name-$mode"
        else
            echo "FAILED  $name-$mode: status $status, not $wanted"
            return 1
        fi
        # Opened as apps at the end, when nothing else uses the simulator.
        [[ $made != *.app/* ]] || cp -R "${made%/*}" "$apps/$name-$mode.app"
    done
}

# Opens the app $1 as a tap on its icon does. It has all that iOS asks for,
# and what `[app]` lists.
check_app() {
    local name said id
    name=$(basename "$1" .app)
    codesign --verify --deep --strict "$1"
    diff "$root/crates/hex-cli/tests/ios/start/words/one.txt" "$1/words/one.txt"
    [[ -s $1/Assets.car && -s $1/AppIcon60x60@2x.png ]]
    id=$(plutil -extract CFBundleIdentifier raw "$1/Info.plist")
    # A file outside of /var, as an app in a simulator has a /var of its own.
    said=$root/target/ios-$name
    # On GitHub the simulator now and then takes an app and never starts it,
    # also one that it opened the day before. Then it is started again itself.
    for _ in 1 2 3; do
        if ! limit 120 xcrun simctl bootstatus "$device" >/dev/null 2>&1; then
            # Some Macs run programs in a simulator that never shows its screen.
            echo "NOT RUN $name, opened as an app: the simulator does not finish starting"
            [[ -z ${CI:-} ]]
            return
        fi
        rm -f "$said".*
        limit 60 xcrun simctl install "$device" "$1" || true
        limit 60 xcrun simctl launch --stdout="$said.out" --stderr="$said.err" \
            "$device" "$id" || true
        for _ in $(seq 40); do
            if grep '^0' "$said.out" >/dev/null 2>&1; then
                echo "ok      $name, opened as an app"
                return
            fi
            sleep 0.5
        done
        echo "again   $name, opened as an app: it said nothing"
        cat "$said.out" "$said.err" 2>/dev/null || true
        # How it crashed, if it began at all.
        find ~/Library/Logs/DiagnosticReports -name 'start*' -mmin -3 \
            -exec head -c 6000 {} + 2>/dev/null || true
        xcrun simctl shutdown "$device" || true
        xcrun simctl boot "$device"
    done
    echo "FAILED  $name, opened as an app"
    return 1
}
limit() { perl -e 'alarm shift; exec @ARGV' "$@"; }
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
for app in "$apps"/*.app; do
    [[ ! -d $app ]] || check_app "$app"
done
