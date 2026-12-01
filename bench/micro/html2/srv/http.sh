#!/bin/bash
# usage: http.sh <path> [conns] [duration]  -> server instructions per request (server run under time -l, killed after the load)
d=$(cd "$(dirname "$0")" && pwd); cd "$d"
path=$1; conns=${2:-64}; dur=${3:-4s}; port=$((9000 + RANDOM % 500))
/usr/bin/time -l ./srv $port >/dev/null 2>time.$$.txt &
sleep_s() { perl -e "select(undef,undef,undef,$1)"; }
sleep_s 1.5
out=$(./load -addr 127.0.0.1:$port -path $path -c $conns -d $dur -w 0s)
spid=$(pgrep -f "^./srv $port")
kill $spid; sleep_s 1
rps=$(echo "$out" | awk '{print $1}')
secs=${dur%s}
ins=$(awk '/instructions retired/ {print $1}' time.$$.txt)
echo "$path: $out"
echo "$path: server instr=$ins  approx requests=$(echo "$rps*$secs" | bc -l | cut -d. -f1)  instr/request=$(echo "$ins/($rps*$secs)" | bc -l | cut -d. -f1)"
rm -f time.$$.txt
