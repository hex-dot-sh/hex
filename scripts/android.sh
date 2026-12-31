#!/usr/bin/env bash
# Programs built with `hex build --target aarch64-android` (D479), and run in
# an emulator of Android, where they must do what they do on this computer.
# On an Intel computer they are built for `x86_64-android`.
#
#   scripts/android.sh               # all of them, debug and --release
#   scripts/android.sh tails native  # some
#
# The programs are those of examples/m1 and, as for Windows
# (scripts/windows.sh), of crates/hex-cli/tests/windows. They run from the
# shell of the emulator, not as apps. One is linked for a phone too, and
# `start`, of crates/hex-cli/tests/ios, is made into an app, which is opened.
#
# It needs Android's SDK, at ANDROID_HOME or where Android Studio puts it, with
# an NDK, Build-Tools, a Platform of 36 or newer, the emulator and a system
# image for the processor of this computer; Java; and target/debug/hex with its runtime beside
# it and `scripts/runtimes.sh target/debug aarch64-android x86_64-android`. The
# emulator is one of its own, which is gone afterwards.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
export hex=$root/target/debug/hex
if [[ $(uname -s) == Darwin ]]; then
    sdk=${ANDROID_HOME:-$HOME/Library/Android/sdk}
else
    sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
fi
export ANDROID_HOME=$sdk
if [[ $(uname -m) == x86_64 ]]; then
    export target=x86_64-android abi=x86_64
else
    export target=aarch64-android abi=arm64-v8a
fi
export adb=$sdk/platform-tools/adb
export ANDROID_SERIAL=emulator-5590

work=$(mktemp -d)
export ANDROID_AVD_HOME=$work/avd
mkdir "$work/avd" "$work/programs"
stop() {
    "$adb" emu kill >/dev/null 2>&1 || true
    [[ -z ${emulator:-} ]] || wait "$emulator" 2>/dev/null || true
    rm -rf "$work"
}
trap stop EXIT

# The newest system image that is installed, as `android-36;google_apis`.
image=$(cd "$sdk/system-images" && printf '%s\n' */*/"$abi" | sort -V | tail -1)
[[ $image != '*'* ]] || { echo "no system image for $abi in $sdk" >&2; exit 1; }
echo "Android: ${image%/*}"
"$sdk/cmdline-tools/latest/bin/avdmanager" create avd -n hex-test \
    -k "system-images;${image//\//;}" >"$work/avd.txt" 2>&1 <<<no ||
    { cat "$work/avd.txt" >&2; exit 1; }
"$sdk/emulator/emulator" -avd hex-test -port 5590 -no-window -no-audio -no-boot-anim \
    -no-snapshot -gpu swiftshader_indirect -partition-size 2048 >"$work/emulator.txt" 2>&1 &
emulator=$!

# What is the same in every run: what Rust says of a panic without the thread
# it was on, and a log without the time.
same() {
    sed -E "s/^thread '[^']*' \([0-9]+\)/thread/; s/^time=[^ ]* //" "$1"
}

# Builds the program $1 here and for Android, and compares what each does.
check() {
    local name=$1 file= mode flags status wanted there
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
    HEX_LEAK_CHECK=1 "./$name" --port "two words" "hé" >here.out 2>here.err </dev/null || wanted=$?
    for mode in debug release; do
        flags=(--target "$target")
        [[ $mode == debug ]] || flags+=(--release)
        "$hex" build "${flags[@]}" ${file:+"$file"}
        there=/data/local/tmp/$name-$mode
        "$adb" shell "rm -rf $there && mkdir $there" </dev/null
        "$adb" push "$name" "$there/" >/dev/null </dev/null
        status=0
        perl -e 'alarm 60; exec @ARGV' "$adb" shell \
            "cd $there && HEX_LEAK_CHECK=1 ./$name --port 'two words' 'hé'" \
            >got.out 2>got.err </dev/null || status=$?
        if diff here.out got.out && diff <(same here.err) <(same got.err) &&
            [[ $status == "$wanted" ]]; then
            echo "ok      $name-$mode"
        else
            echo "FAILED  $name-$mode: status $status, not $wanted"
            return 1
        fi
    done
}

# Makes the app of `[app]` and opens it as a tap on its icon does. The Java of
# its crate gives the program the size of a file that `[app]` lists.
check_app() {
    local mode flags app=start wanted
    cd start
    wanted=$(printf '%s\n' 0 "[\"$(wc -c <words/one.txt | tr -d ' ')\"]" "error: ends" "status 1")
    for mode in debug release; do
        flags=(--target "$target")
        [[ $mode == debug ]] || flags+=(--release)
        "$hex" build "${flags[@]}"
        "$zipalign" -c -P 16 4 "Start & run.apk"
        "$adb" install -r "Start & run.apk" >/dev/null </dev/null
        "$adb" logcat -c </dev/null
        "$adb" shell am start -W -n sh.hex.start/.Main >opened.txt </dev/null
        for _ in $(seq 60); do
            "$adb" logcat -d -v raw -s hex:I </dev/null | grep -v '^-' >got.txt || true
            ! grep '^status' got.txt >/dev/null || break
            sleep 0.5
        done
        if diff <(echo "$wanted") <(grep -v '^s_gl' got.txt); then
            echo "ok      $app-$mode, opened as an app"
        else
            echo "FAILED  $app-$mode, opened as an app"
            cat opened.txt
            "$adb" logcat -d -s AndroidRuntime libc DEBUG </dev/null | tail -30
            return 1
        fi
    done
}
export -f same check check_app
zipalign=$(printf '%s\n' "$sdk"/build-tools/*/zipalign | sort -V | tail -1)
export zipalign

mkdir "$work/phone"
cd "$work/phone"
cp "$root/examples/m1/fib.hex" .
"$hex" build --release --target aarch64-android fib.hex
# A phone whose memory has pages of 16 KB takes no other program.
"$(printf '%s\n' "${ANDROID_NDK_HOME:-$(printf '%s\n' "$sdk"/ndk/* | sort -V | tail -1)}"/toolchains/llvm/prebuilt/*/bin/llvm-readelf)" \
    -hlW fib >fib.txt
grep 'Machine:.*AArch64' fib.txt >/dev/null
[[ $(awk '$1 == "LOAD" { print $NF }' fib.txt | sort -u) == 0x4000 ]]
echo "ok      linked for a phone"

for _ in $(seq 150); do
    kill -0 "$emulator" 2>/dev/null || { cat "$work/emulator.txt" >&2; exit 1; }
    [[ $("$adb" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r') != 1 ]] || break
    sleep 2
done
"$adb" shell getconf PAGE_SIZE | sed 's/^/its pages of memory have bytes: /'

cd "$work/programs"
cp "$root"/examples/m1/*.hex "$root"/crates/hex-cli/tests/many_parts.hex .
for file in "$root"/crates/hex-cli/tests/windows/*.hex; do
    # That one goes on until it is ended.
    [[ $file == */server.hex ]] || cp "$file" .
done
cp -R "$root"/crates/hex-cli/tests/{windows/native,windows/cmake,ios/start} .
if [[ $# -gt 0 ]]; then
    printf '%s\n' "$@"
else
    for name in *; do echo "${name%.hex}"; done
fi | xargs -P 4 -I{} bash -euo pipefail -c 'if [[ {} == start ]]; then check_app; else check {}; fi'
