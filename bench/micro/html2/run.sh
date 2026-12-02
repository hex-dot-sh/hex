#!/bin/bash
# usage: run.sh   (in this folder; needs ./main built with --release)
M=$(cd "$(dirname "$0")/.." && pwd)/m.sh
export HEXS=1
for a in "empty 0" "page 200" "page 2000" "pageB 200" "pageB 2000" "sheet 1000" "sheet 5000" "sheet1 1000" "sheet1 5000"; do
  $M "$a" ./main $a
done
