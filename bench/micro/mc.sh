#!/bin/bash
# concurrency variant: label cmd args -> instr, wall/user/sys of the best-instr run of 3, peak
label=$1; shift
best=""; line=""
for r in 1 2 3; do
  out=$( { /usr/bin/time -l "$@" >/dev/null; } 2>&1 )
  ins=$(echo "$out" | awk '/instructions retired/ {print $1}')
  pm=$(echo "$out" | awk '/peak memory footprint/ {print $1}')
  t=$(echo "$out" | awk '/ real / {print "wall=" $1 " user=" $3 " sys=" $5}')
  if [ -z "$best" ] || [ "$ins" -lt "$best" ]; then best=$ins; line="$t peak=$(echo "$pm/1048576" | bc -l | cut -c1-6)MB"; fi
done
printf "%-26s instr=%8.1fM  %s" "$label" "$(echo "$best/1000000" | bc -l)" "$line"
if [ -n "$HEXS" ]; then
  s=$(HEX_STATS=1 "$@" 2>&1 >/dev/null | sed -n 's/^hex stats: //p' | tr ' ' '\n' | grep -E '^(allocated|inc|dec|atomic_inc|shared)=' | tr '\n' ' ')
  printf "  %s" "$s"
fi
echo
