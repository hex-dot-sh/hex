#!/usr/bin/env bash
# Arrays of records (T229, D132), Hex against Rust and Go, part by part:
# median time, instructions (macOS: the smaller of two runs of
# `/usr/bin/time -l`), peak memory, and Hex's HEX_STATS per record. For
# A/B work on the record layout (T230); bench/suite.sh times the same parts
# for the regression guard.
#
#   bench/records/run.sh
#   N=100000 ROUNDS=100 RUNS=5 bench/records/run.sh
#   HEX=/path/to/hex bench/records/run.sh      # another compiler, for A/B
#
# Rounds per part as in bench/suite.sh: about the same time for each part
# in Hex.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
n=${N:-100000}
rounds=${ROUNDS:-100}
runs=${RUNS:-5}
hex=${HEX:-$root/target/release/hex}
export HEX_RUNTIME_LIB=${HEX_RUNTIME_LIB:-$(dirname "$hex")/libhex_runtime.a}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(cd "$root/bench" && cargo build --release --quiet -p hex-bench-tools -p hex-bench-records)
tools=$root/bench/target/release
timeit=$tools/timeit
cp "$root/bench/records/hex/records.hex" "$work/"
(cd "$work" && "$hex" build --release records.hex >/dev/null)
(cd "$root/bench/records/go" && go build -o "$work/records-go" .)

# The smaller instruction count of two runs, in millions, and the peak
# memory of that run in MB; "-" where `/usr/bin/time -l` has neither.
instructions() {
    local best="" peak="-" out ins mem
    for _ in 1 2; do
        out=$({ /usr/bin/time -l "$@" >/dev/null; } 2>&1) || true
        ins=$(awk '/instructions retired/ { print $1 }' <<<"$out")
        mem=$(awk '/peak memory footprint/ { print $1 }' <<<"$out")
        [[ -z $ins ]] && break
        if [[ -z $best || $ins -lt $best ]]; then best=$ins peak=$mem; fi
    done
    if [[ -z $best ]]; then
        echo "- -"
    else
        awk -v i="$best" -v m="$peak" 'BEGIN { printf "%.1f %.1f\n", i / 1e6, m / 1048576 }'
    fi
}

echo "| Part | Language | ms | Instructions (M) | Peak (MB) | Allocations / record | Bytes / record |"
echo "| --- | --- | ---: | ---: | ---: | ---: | ---: |"
for part in build read update mapfilter sort strings; do
    case $part in
        read) r=$((rounds * 10)) ;;
        update) r=$((rounds * 2)) ;;
        sort) r=$((rounds / 5)) ;;
        *) r=$rounds ;;
    esac
    want=$("$work/records" "$part" 1000 3)
    for lang in hex rust go; do
        case $lang in
            hex) cmd=("$work/records") ;;
            rust) cmd=("$tools/records") ;;
            go) cmd=("$work/records-go") ;;
        esac
        if [[ $("${cmd[@]}" "$part" 1000 3) != "$want" ]]; then
            echo "records: $lang prints another checksum for $part" >&2
            exit 1
        fi
        ms=$("$timeit" -n "$runs" "${cmd[@]}" "$part" "$n" "$r")
        read -r ins peak < <(instructions "${cmd[@]}" "$part" "$n" "$r")
        per="| | |"
        if [[ $lang == hex ]]; then
            per=$(HEX_STATS=1 "${cmd[@]}" "$part" "$n" "$r" 2>&1 >/dev/null |
                sed -n 's/^hex stats: //p' | tr ' ' '\n' |
                awk -F= -v n="$((n * r))" '
                    $1 == "allocated" { a = $2 } $1 == "bytes" { b = $2 }
                    END { printf "| %.2f | %.1f |", a / n, b / n }')
        fi
        echo "| $part × $r | $lang | $ms | $ins | $peak $per"
    done
done
