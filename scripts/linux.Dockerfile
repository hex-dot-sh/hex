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

RUN rustup component add rustfmt clippy

WORKDIR /src
