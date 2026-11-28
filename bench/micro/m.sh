#!/bin/bash
# usage: m.sh label cmd args...   -> prints: label  instr(min of 2)  peakMB  wall  [hex stats]
label=$1; shift
best=""; mem=""; wall=""
for r in 1 2; do
  out=$( { /usr/bin/time -l "$@" >/dev/null; } 2>&1 )
  ins=$(echo "$out" | awk '/instructions retired/ {print $1}')
  pm=$(echo "$out" | awk '/peak memory footprint/ {print $1}')
  w=$(echo "$out" | awk '/ real / {print $1}')
  if [ -z "$best" ] || [ "$ins" -lt "$best" ]; then best=$ins; mem=$pm; wall=$w; fi
done
printf "%-28s instr=%8.1fM  peak=%7.1fMB  wall=%ss" "$label" "$(echo "$best/1000000" | bc -l)" "$(echo "$mem/1048576" | bc -l)" "$wall"
if [ -n "$HEXS" ]; then
  s=$(HEX_STATS=1 "$@" 2>&1 >/dev/null | sed -n 's/^hex stats: //p' | tr ' ' '\n' | grep -E '^(allocated|bytes|inc|dec)=' | tr '\n' ' ')
  printf "  %s" "$s"
fi
echo
