#!/usr/bin/env bash
# Sourced by the bench runners. One run's wall, user, system and peak
# memory is appended to bench/profile.tsv. The regression guard does not
# read this file.
#
#   trees.hex.wall  2.41  s
#   trees.hex.user  2.30  s
#   trees.hex.sys   0.08  s
#   trees.hex.peak  96    MB

profile=${PROFILE:-$root/bench/profile.tsv}

# Drops every row whose name starts with `$1.`, keeping the other benches.
profile_reset() {
    local prefix=$1
    mkdir -p "$(dirname "$profile")"
    if [[ -f $profile ]]; then
        grep -E -v "^${prefix}[.]" "$profile" >"$profile.tmp" || true
        mv "$profile.tmp" "$profile"
    else
        : >"$profile"
    fi
}

# `profile_one <key> <label> <command> [args...]`
# Prints one Markdown row and records the four numbers.
profile_one() {
    local key=$1 label=$2
    shift 2
    local stats
    if [[ $(uname -s) == Darwin ]]; then
        stats=$(/usr/bin/time -l "$@" 2>&1 >/dev/null)
        awk -v key="$key" -v label="$label" -v file="$profile" '
            / real / { r = $1; u = $3; s = $5 }
            /maximum resident/ { m = $1 / 1048576 }
            END {
                printf "%s.wall\t%.2f\ts\n", key, r >> file
                printf "%s.user\t%.2f\ts\n", key, u >> file
                printf "%s.sys\t%.2f\ts\n", key, s >> file
                printf "%s.peak\t%.0f\tMB\n", key, m >> file
                printf "| %s | %.2f | %.2f | %.2f | %.0f |\n", label, r, u, s, m
            }
        ' <<<"$stats"
    else
        stats=$(/usr/bin/time -v "$@" 2>&1 >/dev/null)
        awk -v key="$key" -v label="$label" -v file="$profile" '
            /^[[:space:]]*User time/ { u = $NF }
            /^[[:space:]]*System time/ { s = $NF }
            /^[[:space:]]*Elapsed/ {
                n = split($NF, t, ":")
                if (n == 3) r = t[1] * 3600 + t[2] * 60 + t[3]
                else if (n == 2) r = t[1] * 60 + t[2]
                else r = $NF
            }
            /^[[:space:]]*Maximum resident/ { m = $NF / 1024 }
            END {
                printf "%s.wall\t%.2f\ts\n", key, r >> file
                printf "%s.user\t%.2f\ts\n", key, u >> file
                printf "%s.sys\t%.2f\ts\n", key, s >> file
                printf "%s.peak\t%.0f\tMB\n", key, m >> file
                printf "| %s | %.2f | %.2f | %.2f | %.0f |\n", label, r, u, s, m
            }
        ' <<<"$stats"
    fi
}
