# Linux image for Hex tests (D47, T56a).
# Rust matches the toolchain that accepted M1 (1.99.1) plus a C compiler,
# which `hex build` uses to link Cranelift objects with libhex_runtime.a.
# The toolchain is installed as 1.99.1, not as the name "stable".
# scripts/linux.sh sets RUSTUP_TOOLCHAIN=1.99.1 so rust-toolchain.toml
# does not make rustup download the stable channel again.
FROM rust:1.99.1-bookworm

# Go and curl are for the benchmark suite only (bench/, T80): Go 1.19 runs
# the servers and tools that Hex is compared with.
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential ca-certificates \
        curl golang-go \
    && rm -rf /var/lib/apt/lists/*

# LLVM 19 from apt.llvm.org, for the `llvm` feature of `hex build --release`
# (D60, T92). llvm-sys links it statically, which needs Polly, zstd and
# zlib as well.
RUN curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key \
        -o /etc/apt/trusted.gpg.d/apt.llvm.org.asc \
    && echo "deb http://apt.llvm.org/bookworm/ llvm-toolchain-bookworm-19 main" \
        >/etc/apt/sources.list.d/llvm.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends llvm-19-dev libpolly-19-dev \
        libzstd-dev zlib1g-dev \
    && rm -rf /var/lib/apt/lists/*
ENV LLVM_SYS_191_PREFIX=/usr/lib/llvm-19

RUN rustup component add rustfmt clippy

# `hex build --target` (T141, D127): zig links the static musl binaries and
# compiles the runtime's C code for them, and Rust's musl targets build
# that runtime.
ARG ZIG_VERSION=0.17.1
RUN arch=$(uname -m) \
    && curl -fsSL "https://ziglang.org/download/${ZIG_VERSION}/zig-${arch}-linux-${ZIG_VERSION}.tar.xz" \
        | tar -xJ -C /opt \
    && ln -s "/opt/zig-${arch}-linux-${ZIG_VERSION}/zig" /usr/local/bin/zig \
    && zig version
RUN rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl

# Programs for the browser (D390): Rust's target for their runtime, and
# Node, which runs them in the tests.
RUN rustup target add wasm32-unknown-unknown
ARG NODE_VERSION=24.14.0
RUN case $(uname -m) in x86_64) arch=x64 ;; *) arch=arm64 ;; esac \
    && curl -fsSL "https://nodejs.org/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-${arch}.tar.gz" \
        | tar -xz -C /usr/local --strip-components=1 \
        --exclude='*.md' --exclude=LICENSE \
    && node --version
ENV HEX_REQUIRE_WASM=1

WORKDIR /src
