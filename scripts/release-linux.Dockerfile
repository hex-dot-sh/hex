# Where `hex` for Linux is built for a release (REL3, D380): Debian 11, whose
# glibc 2.31 is older than that of the distributions Hex supports, with LLVM
# 19 from apt.llvm.org and the Rust of scripts/linux.Dockerfile.
# scripts/release-linux.sh uses it.
#
# Debian 11 is out of support, and its packages leave the mirrors one by
# one, so both the image and the packages are those of one day, from the
# archive Debian keeps (the image names it, in lines that are comments).
FROM debian:bullseye-20260824
RUN sed -i -e '/^deb /d' -e 's/^# deb /deb /' /etc/apt/sources.list \
    && echo 'Acquire::Check-Valid-Until "false"; Acquire::Retries "5";' >/etc/apt/apt.conf.d/snapshot \
    && apt-get update \
    && apt-get install -y --no-install-recommends build-essential ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key \
        -o /etc/apt/trusted.gpg.d/apt.llvm.org.asc \
    && echo "deb https://apt.llvm.org/bullseye/ llvm-toolchain-bullseye-19 main" \
        >/etc/apt/sources.list.d/llvm.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends llvm-19-dev libpolly-19-dev \
        libzstd-dev zlib1g-dev libffi-dev \
    && rm -rf /var/lib/apt/lists/*

# The libraries LLVM needs, each with only its static form: the linker looks
# here first, so `hex` takes them in and does not need them where it runs.
RUN mkdir /opt/static \
    && ln -s "$(gcc -print-file-name=libstdc++.a)" /opt/static/libstdc++.a \
    && for name in zstd z ffi; do \
        ln -s "$(gcc -print-file-name=lib$name.a)" "/opt/static/lib$name.a"; \
        test -f "/opt/static/lib$name.a" || exit 1; \
    done

RUN curl -fsSL https://sh.rustup.rs \
    | RUSTUP_HOME=/rust CARGO_HOME=/cargo sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.99.1
ENV LLVM_SYS_191_PREFIX=/usr/lib/llvm-19 RUSTUP_HOME=/rust RUSTUP_TOOLCHAIN=1.99.1 \
    PATH=/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
