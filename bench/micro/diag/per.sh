#!/bin/bash
# instructions per iteration: (instr(n) - instr(0)) / n
bin=$1; mode=$2; n=$3
i0=$( { /usr/bin/time -l $bin $mode 0 >/dev/null; } 2>&1 | awk '/instructions retired/ {print $1}')
i1=$( { /usr/bin/time -l $bin $mode $n >/dev/null; } 2>&1 | awk '/instructions retired/ {print $1}')
s=$(HEX_STATS=1 $bin $mode $n 2>&1 >/dev/null | sed -n 's/^hex stats: //p' | tr ' ' '\n' | grep -E '^(allocated|inc)=' | tr '\n' ' ')
printf "%-12s %7.1f instr/iter   %s\n" "$mode" "$(echo "($i1-$i0)/$n" | bc -l)" "$s"
