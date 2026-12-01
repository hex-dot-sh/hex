#!/bin/bash
# usage: per.sh [./main]  -> cost of one round of each mode: instructions and
# allocations, from the difference between two round counts (min of 2 runs).
bin=${1:-./main}
one() { # mode rounds rows -> "instr allocs"
  local best="" 
  for r in 1 2; do
    i=$( { /usr/bin/time -l "$bin" "$1" "$2" "$3" >/dev/null; } 2>&1 | awk '/instructions retired/ {print $1}')
    if [ -z "$best" ] || [ "$i" -lt "$best" ]; then best=$i; fi
  done
  a=$(HEX_STATS=1 "$bin" "$1" "$2" "$3" 2>&1 >/dev/null | tr ' ' '\n' | sed -n 's/^allocated=//p')
  echo "$best $a"
}
for spec in "page 100 1000 50" "pageB 100 1000 50" "const 200 2000 50" "rows 200 2000 50" \
  "css 2000 20000 50" "cssattr 2000 20000 50" "divcss 2000 20000 50" "href 2000 20000 50" "sheet 100 1000 50"; do
  set -- $spec
  read i1 a1 <<< "$(one $1 $2 $4)"; read i2 a2 <<< "$(one $1 $3 $4)"
  n=$(( $3 - $2 ))
  printf "%-8s rows=%-3s instr/round=%9d  allocs/round=%7.1f\n" "$1" "$4" $(( (i2 - i1) / n )) "$(echo "($a2 - $a1) / $n" | bc -l)"
done
