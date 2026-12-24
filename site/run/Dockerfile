# The machine of Run, run.hex.sh (DEP10). scripts/run-image.sh fills the
# context: `web`, `hex` with its runtime, start.sh and sandbox.sh.
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends gcc libc6-dev libstdc++6 \
        bubblewrap iptables util-linux ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY hex/ /opt/hex/bin/
COPY web /srv/web
COPY start.sh /usr/local/bin/start
COPY sandbox.sh /usr/local/bin/sandbox
RUN useradd --uid 1000 --no-create-home --shell /usr/sbin/nologin run \
    && chmod 755 /usr/local/bin/start /usr/local/bin/sandbox /srv/web /opt/hex/bin/hex
EXPOSE 8080
CMD ["/usr/local/bin/start"]
