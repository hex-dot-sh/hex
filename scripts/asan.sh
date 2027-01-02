#!/usr/bin/env bash
# The runtime, and programs that Hex compiles, under AddressSanitizer
# (D421), which reports a read or write of memory that was freed or is not
# the program's, though nothing crashes:
#
#   scripts/asan.sh                 # everything below
#   scripts/asan.sh runtime         # the runtime's own tests
#   scripts/asan.sh debug           # the end-to-end tests, debug builds
#   scripts/asan.sh release         # the same with `--release`, whose code
#                                   # the sanitizer sees too, not only the
#                                   # runtime
#   scripts/asan.sh fuzz            # the random programs of scripts/fuzz
#   scripts/asan.sh debug json_     # only the tests with `json_` in their name
#   HEX_ASAN_SHARE=2/3 scripts/asan.sh release      # the second of three
#   HEX_ASAN_SEEDS=200 HEX_ASAN_START=5000 scripts/asan.sh fuzz
#   HEX_ASAN_KINDS=calls,mutants scripts/asan.sh fuzz
#
# Every part but `runtime` first makes errors on purpose in a compiled
# program (`HEX_ASAN_PROBE`, crates/hex-runtime/src/asan.rs), and stops
# unless each is reported: a setup that sees nothing fails.
#
# The sanitizer comes with Rust; `-Zsanitizer` on a stable toolchain needs
# RUSTC_BOOTSTRAP, set for the runtime alone. Everything goes in
# target/asan, the reports in target/asan/reports. HEX_ASAN_JOBS says how
# many tests run at once (4).
set -euo pipefail

cd "$(dirname "$0")/.."
root=$PWD
host=$(rustc -vV | sed -n 's/^host: //p')
out="$root/target/asan"
reports="$out/reports"
jobs=${HEX_ASAN_JOBS:-4}
libs="$(rustc --print sysroot)/lib/rustlib/$host/lib"

case "$(uname -s)" in
    Darwin) rt=("$libs"/librustc-*_rt.asan.dylib) ;;
    *) rt=("$libs"/librustc-*_rt.asan.a) ;;
esac
[[ -f ${rt[0]} ]] || {
    echo "asan.sh: this Rust has no AddressSanitizer for $host (looked in $libs)" >&2
    exit 1
}

# Names in the reports. Not macOS's own `atos`, which the sanitizer would
# start: it stops the process to read it, and both then wait for ever.
for tool in "${LLVM_SYS_191_PREFIX:-/opt/homebrew/opt/llvm@19}/bin/llvm-symbolizer" \
    llvm-symbolizer-19 llvm-symbolizer; do
    if found=$(command -v "$tool"); then
        export ASAN_SYMBOLIZER_PATH=$found
        break
    fi
done
symbolize=1
if [[ -z ${ASAN_SYMBOLIZER_PATH:-} ]]; then
    echo "asan.sh: no llvm-symbolizer: reports have addresses, not names" >&2
    symbolize=0
fi

# - A task's header is found from the address of a local, so locals have to
#   be on the task's stack: no fake stacks.
# - Leaks are for HEX_LEAK_CHECK: the runtime leaves its own as it exits.
# - Each report in a file, wherever a test sends the program's output, and
#   a status no program exits with.
# - A test that runs out of memory on purpose gets null, as everywhere.
options=detect_stack_use_after_return=0:detect_leaks=0:symbolize=$symbolize
options+=:allocator_may_return_null=1:exitcode=99

sanitized_cargo() {
    RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Zsanitizer=address -Cforce-frame-pointers=yes" \
        ASAN_OPTIONS="$options:log_path=$reports/asan" \
        cargo "$@"
}

# The tests of the runtime itself. `--target` keeps the proc macros and
# build scripts, which rustc and cargo load, without the sanitizer.
runtime() {
    sanitized_cargo test --locked --target "$host" --target-dir "$out" \
        -p hex-runtime-core --features asan --no-fail-fast -- --test-threads "$jobs" "$@"
}

# `libhex_runtime.a` for the sanitizer, `hex` as always, and an environment
# in which `hex build` links the two (scripts/asan/cc).
ready=0
programs() {
    [[ $ready -eq 0 ]] || return 0
    sanitized_cargo build --locked --target "$host" --target-dir "$out" \
        -p hex-runtime --features asan
    cargo build --locked -p hex-cli -p hex-runtime
    HEX_ASAN_CC=$(command -v cc)
    export HEX_ASAN_CC HEX_ASAN_RT="${rt[0]}"
    export HEX_RUNTIME_LIB="$out/$host/debug/libhex_runtime.a"
    export PATH="$root/scripts/asan:$PATH"
    export ASAN_OPTIONS="$options:log_path=$reports/asan"
    # The tests leave their folders; here they go with target/.
    export TMPDIR="$out/tmp"
    rm -rf "$TMPDIR"
    mkdir -p "$TMPDIR"
    check
    ready=1
}

# Whether errors are seen at all, in a program of either build.
check() {
    local folder="$out/check" flags error output
    rm -rf "$folder"
    mkdir -p "$folder"
    cp scripts/asan/check.hex "$folder"
    for flags in "" --release; do
        (cd "$folder" && HEX_ASAN_CODE=1 "$root/target/debug/hex" build $flags check.hex)
        while read -r probe error; do
            # Its report is not one of an error found.
            output=$(HEX_ASAN_PROBE=$probe ASAN_OPTIONS="$options" "$folder/check" one 2>&1) || true
            if [[ $output != *"AddressSanitizer: $error"* ]]; then
                echo "asan.sh: the sanitizer does not see $probe in hex build $flags:" >&2
                echo "$output" >&2
                return 1
            fi
        done <<<"$probes"
        # A read by compiled code itself, which only --release asks about.
        if [[ $flags == --release && $symbolize -eq 1 ]]; then
            output=$(HEX_ASAN_PROBE=freed-arguments ASAN_OPTIONS="$options" \
                "$folder/check" one 2>&1) || true
            if ! grep -q '#0 .* in hex_main' <<<"$output"; then
                echo "asan.sh: the sanitizer does not see what compiled code reads:" >&2
                echo "$output" >&2
                return 1
            fi
        fi
    done
    echo "asan.sh: errors made on purpose are reported"
}
probes="use-after-free heap-use-after-free
double-free attempting double-free
past-the-end heap-buffer-overflow
after-release-in-arena heap-use-after-free
after-arena heap-use-after-free
finished-task-stack use-after-poison"

# Tests of the end-to-end suite that say nothing here or cannot pass:
# - its second run of itself with --release: the part `release` is that;
# - three that compare programs byte by byte, which the linker writes in
#   another way each time with the sanitizer;
# - one that measures memory, of which freed blocks stay a while;
# - one that limits how long a build takes;
# - one that reads a file in memory that was cut: the sanitizer's own handler
#   of faults is there instead of the runtime's;
# - three that look for what is not in a program: on Linux the sanitizer
#   keeps a table of all data, and so the linker all data.
skipped=(
    --skip every_test_passes_with_release_builds
    --skip a_debug_build_is_the_same_on_one_thread_and_on_many
    --skip a_release_build_compiles_only_the_units_that_changed
    --skip queries_are_written_for_the_dialect_of_the_database
    --skip a_thousand_event_streams
    --skip a_long_literal_of_constants_builds_in_seconds
    --skip a_cut_file_that_sqlite_has_in_memory_ends_the_program_with_a_message
    --skip tzdata_puts_the_database_in_the_binary_only_with_the_key
    --skip a_server_without_compress_has_no_encoders
    --skip markdown_is_left_out_of_programs_that_do_not_name_it
)

e2e() {
    programs
    local tests=() share=${HEX_ASAN_SHARE:-1/1}
    # By name, each once, so that all the shares together are all the tests.
    while read -r name; do
        tests+=("$name")
    done < <(cargo test --locked -q -p hex-cli --test e2e -- --list "${skipped[@]}" "$@" |
        sed -n 's/: test$//p' | awk -v part="${share%/*}" -v of="${share#*/}" 'NR % of == part % of')
    [[ ${#tests[@]} -gt 0 ]] || {
        echo "asan.sh: no such test" >&2
        return 1
    }
    cargo test --locked -p hex-cli --test e2e -- --test-threads "$jobs" --exact "${tests[@]}"
}

# The kinds of random programs that build and run them. Not `escapes`, which
# the compiler refuses, nor `rebuilds`, which are of the first kinds too and
# look at what a second build takes from the first.
kinds=${HEX_ASAN_KINDS:-values,tasks,loops,numbers,generics,switches,calls,mutants}

fuzz() {
    programs
    cargo build --locked -p hex-codegen --example mutants
    HEX_ASAN_CODE=1 scripts/fuzz/fuzz.py --kinds "$kinds" --count "${HEX_ASAN_SEEDS:-15}" \
        --start "${HEX_ASAN_START:-1}" --jobs "$jobs" --limit 300 --keep "$out/fuzz"
}

part() {
    local name=$1
    shift
    case "$name" in
        runtime) runtime "$@" ;;
        debug) e2e "$@" ;;
        release) HEX_ASAN_CODE=1 HEX_E2E_RELEASE=1 e2e "$@" ;;
        fuzz) fuzz ;;
    esac
}

parts=(runtime debug release fuzz)
filter=()
case "${1:-}" in
    "") ;;
    runtime | debug | release | fuzz)
        parts=("$1")
        filter=("${@:2}")
        ;;
    *)
        sed -n '2,/^set /p' "$0" | sed '$d; s/^# \{0,1\}//' >&2
        exit 2
        ;;
esac

rm -rf "$reports"
mkdir -p "$reports"
failed=()
for name in "${parts[@]}"; do
    echo "== $name =="
    # Not under `if` or `||`, where `set -e` does not hold.
    set +e
    (
        set -e
        part "$name" ${filter[@]+"${filter[@]}"}
    )
    status=$?
    set -e
    [[ $status -eq 0 ]] || failed+=("$name")
done

# A test may expect a program to fail, or not look at it: the reports count,
# whatever the tests said.
found=$(find "$reports" -type f | wc -l | tr -d ' ')
if [[ $found -gt 0 ]]; then
    echo "== $found reports of AddressSanitizer, in $reports ==" >&2
    grep -h '^SUMMARY' -r "$reports" | sort | uniq -c | sort -rn >&2 || true
    find "$reports" -type f | head -3 | while read -r file; do
        echo "-- $file" >&2
        head -60 "$file" >&2
    done
    exit 1
fi
if [[ ${#failed[@]} -gt 0 ]]; then
    echo "failed: ${failed[*]}" >&2
    exit 1
fi
echo "nothing found by AddressSanitizer"
