#!/bin/bash
# Runs one command for a visitor of Run (DEP10), shut in by bubblewrap:
#
#   sandbox <folder> <offline|serve> <command> [argument...]
#
# The command sees a read-only system, a /tmp of its own and <folder>, which
# it may write. It sees no other process, and whatever it started ends with
# it. `offline` gives it no network at all; `serve` leaves the loopback of
# the machine, where the service asks a server program for `/`. The firewall
# of start.sh keeps both from the internet.
#
# When memory runs out, the kernel ends this command before the service. The
# service keeps what a command prints in memory, so it gets 1 MB at most.
set -eu

folder=$1
network=$2
shift 2

set -- --chdir "$folder" -- "$@"
if [ "$network" != serve ]; then
  set -- --unshare-net "$@"
fi

exec choom -n 1000 -- prlimit --nproc=600 --nofile=512 --core=0 --fsize=67108864 -- \
  bwrap --unshare-user --unshare-pid --unshare-ipc --unshare-uts \
  --die-with-parent --new-session --cap-drop ALL \
  --ro-bind /usr /usr --ro-bind /opt/hex /opt/hex \
  --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
  --ro-bind /etc/ld.so.cache /etc/ld.so.cache --ro-bind /etc/alternatives /etc/alternatives \
  --ro-bind /etc/ssl /etc/ssl --ro-bind /etc/hosts /etc/hosts \
  --proc /proc --dev /dev --size 134217728 --tmpfs /tmp \
  --bind "$folder" "$folder" --remount-ro / \
  --clearenv --setenv PATH /opt/hex/bin:/usr/bin --setenv HOME /tmp \
  --setenv TMPDIR /tmp --setenv LANG C.UTF-8 --setenv PORT "${PORT:-0}" \
  "$@" \
  > >(head -c 1048576) 2> >(head -c 1048576 >&2)
