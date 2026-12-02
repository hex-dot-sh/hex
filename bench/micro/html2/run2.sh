#!/bin/bash
# usage: run2.sh  -> per-render cost by differencing two round counts: mode rounds_small rounds_big [rows]
M=$(cd "$(dirname "$0")/.." && pwd)/m.sh
export HEXS=1
for spec in "build 200 2000 50" "buildB 200 2000 50" "const 200 2000 50" "rows 200 2000 50" "rowsB 200 2000 50" "css 2000 20000 50" "divcss 2000 20000 50" \
  "page 100 1000 25" "page 100 1000 100" "page 50 500 200" "page 20 200 400" "pageB 100 1000 25" "pageB 100 1000 100" "pageB 50 500 200" "pageB 20 200 400"; do
  set -- $spec
  $M "$1 r=$2 rows=$4" ./main $1 $2 $4
  $M "$1 r=$3 rows=$4" ./main $1 $3 $4
done
