#!/bin/bash
# usage: run3.sh dir mode n   (in dir: ./main (hex), ./main_go, main.js, optional ./main_rs)
d=$1; shift
cd "$(dirname "$0")/$d"
HEXS=1 ../m.sh "hex $*" ./main "$@"
[ -x ./main_go ] && ../m.sh "go  $*" ./main_go "$@"
[ -f ./main.js ] && ../m.sh "node $*" node main.js "$@"
[ -x ./main_rs ] && ../m.sh "rust $*" ./main_rs "$@"
exit 0
