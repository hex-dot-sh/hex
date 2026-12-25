#!/bin/sh
# The first process of the Run machine (DEP10). It closes the way out, then
# starts the service as a user without rights. If a rule cannot be made, the
# machine does not start.
set -eu

for table in iptables ip6tables; do
  $table -A OUTPUT -o lo -j ACCEPT
  # Answers to the requests that came in.
  $table -A OUTPUT -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT
done
# IPv6 finds its neighbours with ICMP.
ip6tables -A OUTPUT -p ipv6-icmp --icmpv6-type neighbour-solicitation -j ACCEPT
ip6tables -A OUTPUT -p ipv6-icmp --icmpv6-type neighbour-advertisement -j ACCEPT
iptables -A OUTPUT -j REJECT
ip6tables -A OUTPUT -j REJECT

# The programs are written here, and nowhere else: at most this much.
mkdir -p /work
mount -t tmpfs -o size=256m,mode=0700,uid=1000,gid=1000,nosuid,nodev tmpfs /work

cd /srv
exec setpriv --reuid=1000 --regid=1000 --clear-groups --no-new-privs \
  env -i PATH=/opt/hex/bin:/usr/bin:/bin HOME=/work TMPDIR=/work LANG=C.UTF-8 \
  HEX=/opt/hex/bin/hex RUN_HTMX=/opt/htmx/src/htmx.hex RUN_SANDBOX=/usr/local/bin/sandbox \
  RUN_ORIGIN="${RUN_ORIGIN:-https://hex.sh}" \
  /srv/web --only-run --port 8080
