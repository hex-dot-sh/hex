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
#   bench/check.sh --against <dir>   # the whole suite, against the `hex` and
#                                    # libhex_runtime.a in <dir>, here and now
#
# On GitHub it is .github/workflows/bench.yml: --stats-only for every push
# to main, and --against by hand.
#
# - A time more than 5% slower, or requests per second more than 5% fewer,
#   fails. Timings on a laptop are noisy, so a run that looks slower is run
#   again, and only what is slower both times fails.
# - HEX_STATS counts are compared exactly: more allocations or count
#   changes fail; fewer are an improvement, to record with --update.
# - A baseline belongs to one machine: timings from another are not
#   comparable. Stats depend only on the platform. --against needs no
#   baseline: both compilers build the same benchmarks and take turns, so it
#   also works on a machine that is a different one each time.
# - TOLERANCE is another percentage than 5. With REPORT=<dir>, the tables
#   and the numbers of every run are kept there.
# - With TIMINGS=report, a time or rate that is slower in both runs is
#   printed and does not fail: for a machine too noisy to judge by. Counts
#   and missing numbers still fail.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
update=
stats=
against=
usage() {
    echo "usage: bench/check.sh [--update] [--stats-only] | --against <dir>" >&2
    exit 2
}
while [[ $# -gt 0 ]]; do
    case $1 in
        --update) update=1 ;;
        --stats-only) stats=1 ;;
        --against)
            [[ $# -ge 2 ]] || usage
            against=$2
            shift
            ;;
        *) usage ;;
    esac
    shift
done
[[ -z $against || -z $update$stats ]] || usage
if [[ -n $against ]]; then
    against=$(cd "$against" && pwd)
    for file in hex libhex_runtime.a; do
        if [[ ! -f $against/$file ]]; then
            echo "there is no $file in $against" >&2
            exit 2
        fi
    done
fi
tolerance=${TOLERANCE:-5}
platform=$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)
baseline=$root/bench/baseline/$platform${stats:+-stats}.tsv
work=$(mktemp -d)
finish() {
    if [[ -n ${REPORT:-} ]]; then
        mkdir -p "$REPORT"
        cp "$work"/*.tsv "$work"/*.md "$work"/*.txt "$REPORT/" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap finish EXIT

# One run of the suite: its numbers in $work/<name>.tsv, its table in
# $work/<name>.md. A second argument is the folder of another `hex`.
run() {
    local name=$1 dir=${2:-}
    (
        if [[ -n $dir ]]; then
            export HEX_BIN=$dir/hex HEX_RUNTIME_LIB=$dir/libhex_runtime.a
        fi
        STATS_ONLY=$stats RESULTS=$work/$name.tsv "$root/bench/suite.sh" >"$work/$name.md"
    )
}

(cd "$root/bench" && cargo build --release --quiet -p hex-bench-tools)
compare=$root/bench/target/release/compare

if [[ -n $against ]]; then
    baseline=$work/base-first.tsv
    run base-first "$against"
fi
run first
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
if "$compare" "$baseline" "$work/first.tsv" "$tolerance" >"$work/first.txt"; then
    sed '/^regressed:$/,$d' "$work/first.txt"
    echo "no regression against ${against:-$baseline}"
    exit 0
fi
if [[ -n $stats ]]; then
    sed '/^regressed:$/,$d' "$work/first.txt"
    echo "regressed:" >&2
    regressed "$work/first.txt" >&2
    exit 1
fi
echo "slower than the baseline; running the suite again to tell noise from a regression" >&2
if [[ -n $against ]]; then
    baseline=$work/base-second.tsv
    run base-second "$against"
fi
run second
"$compare" "$baseline" "$work/second.tsv" "$tolerance" >"$work/second.txt" || true
sed '/^regressed:$/,$d' "$work/second.txt"
both=$(comm -12 <(regressed "$work/first.txt") <(regressed "$work/second.txt"))
if [[ -z $both ]]; then
    echo "slower only once: noise, no regression against ${against:-$baseline}"
    exit 0
fi
echo "regressed in both runs:" >&2
echo "$both" >&2
if [[ ${TIMINGS:-} == report ]]; then
    # A row is `| name | baseline | now | change | verdict |`.
    exact=$(awk -F' [|] ' '$NF ~ /^MISSING/ || ($NF ~ /^WORSE/ && $2 ~ / count$/) {
        sub(/^[|] /, "", $1); print $1 }' "$work/second.txt" | sort)
    if [[ -z $(comm -12 <(echo "$both") <(echo "$exact")) ]]; then
        echo "only timings, which are reported here and do not fail"
        exit 0
    fi
fi
exit 1
