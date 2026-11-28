#!/bin/bash
# like run3 but also runs main_rs_nochk
d=$1; shift
cd "$(dirname "$0")/$d"
HEXS=1 ../m.sh "hex $*" ./main "$@"
[ -x ./main_go ] && ../m.sh "go  $*" ./main_go "$@"
[ -f ./main.js ] && [ -z "$NOJS" ] && ../m.sh "node $*" node main.js "$@"
[ -x ./main_rs ] && [ -n "$RS" ] && ../m.sh "rust+chk $*" ./main_rs "$@"
[ -x ./main_rs_nochk ] && [ -n "$RS" ] && ../m.sh "rust $*" ./main_rs_nochk "$@"
exit 0
