# The machine of Run, run.hex.sh (DEP10). scripts/run-image.sh fills the
# context: hex/ is the archive of a release, site/ the sources of the site,
# htmx/ the package.
#
# The linker is lld: GNU ld takes 213 MB of its own for a program with HTTP,
# and four at once ran out of memory. lld takes 66 MB and is twice as fast.
FROM debian:12-slim AS machine
RUN apt-get update \
    && apt-get install -y --no-install-recommends gcc libc6-dev lld \
        bubblewrap iptables util-linux tini ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && ln -sf ld.lld /usr/bin/ld
COPY hex/ /opt/hex/

FROM machine AS build
COPY site/ /site/
RUN cd /site/web && HOME=/tmp /opt/hex/bin/hex build --release

FROM machine
COPY --from=build /site/web/web /srv/web
COPY start.sh /usr/local/bin/start
COPY sandbox.sh /usr/local/bin/sandbox
# The package htmx, for the programs of the pages that use it (D387).
COPY htmx/ /opt/htmx/
RUN useradd --uid 1000 --no-create-home --shell /usr/sbin/nologin run \
    && chmod 755 /usr/local/bin/start /usr/local/bin/sandbox
EXPOSE 8080
# tini collects the processes that a stopped program leaves behind (-s: on
# Fly.io another process is the first).
CMD ["tini", "-s", "--", "/usr/local/bin/start"]
