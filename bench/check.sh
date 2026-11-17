#!/usr/bin/env bash
# The regression guard of M3 (T81, D61): runs bench/suite.sh and compares
# it with the baseline of this platform in bench/baseline/, with
# bench/tools/rust's `compare`. Run it before committing a task that touches the
# compiler or the runtime.
#
#   bench/check.sh                   # the whole suite, against the baseline
#   bench/check.sh --update          # the run becomes the baseline
#   bench/check.sh --stats-only      # HEX_STATS only: fast, no timing,
#                                    # for Docker (D47) as for macOS
#
# - A time more than 5% slower, or requests per second more than 5% fewer,
#   fails. Timings on a laptop are noisy, so a run that looks slower is run
#   again, and only what is slower both times fails.
# - HEX_STATS counts are compared exactly: more allocations or count
#   changes fail; fewer are an improvement, to record with --update.
# - A baseline belongs to one machine: timings from another are not
#   comparable. Stats depend only on the platform.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
update=
stats=
for arg in "$@"; do
    case $arg in
        --update) update=1 ;;
        --stats-only) stats=1 ;;
        *)
            echo "usage: bench/check.sh [--update] [--stats-only]" >&2
            exit 2
            ;;
    esac
done
platform=$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)
baseline=$root/bench/baseline/$platform${stats:+-stats}.tsv
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

run() {
    if [[ -n $stats ]]; then
        STATS_ONLY=1 RESULTS=$1 "$root/bench/suite.sh" >/dev/null
    else
        RESULTS=$1 "$root/bench/suite.sh" >/dev/null
    fi
}

(cd "$root/bench" && cargo build --release --quiet -p hex-bench-tools)
compare=$root/bench/target/release/compare

run "$work/first.tsv"
if [[ -n $update ]]; then
    mkdir -p "$(dirname "$baseline")"
    cp "$work/first.tsv" "$baseline"
    echo "the baseline is now $baseline"
    exit 0
fi
if [[ ! -f $baseline ]]; then
    echo "there is no baseline for $platform; make one with bench/check.sh --update${stats:+ --stats-only}" >&2
    exit 2
fi

regressed() { sed -n '/^regressed:$/,$p' "$1" | tail -n +2 | sort; }
if "$compare" "$baseline" "$work/first.tsv" >"$work/first.txt"; then
    sed '/^regressed:$/,$d' "$work/first.txt"
    echo "no regression against $baseline"
    exit 0
fi
if [[ -n $stats ]]; then
    sed '/^regressed:$/,$d' "$work/first.txt"
    echo "regressed:" >&2
    regressed "$work/first.txt" >&2
    exit 1
fi
echo "slower than the baseline; running the suite again to tell noise from a regression" >&2
run "$work/second.tsv"
"$compare" "$baseline" "$work/second.tsv" >"$work/second.txt" || true
sed '/^regressed:$/,$d' "$work/second.txt"
both=$(comm -12 <(regressed "$work/first.txt") <(regressed "$work/second.txt"))
if [[ -z $both ]]; then
    echo "slower only once: noise, no regression against $baseline"
    exit 0
fi
echo "regressed in both runs:" >&2
echo "$both" >&2
exit 1
