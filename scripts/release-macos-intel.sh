#!/usr/bin/env bash
# LLVM 19 and zstd for building `hex` on an Intel Mac (REL9), where Homebrew
# no longer has them built.
#
#   scripts/release-macos-intel.sh <folder> >>"$GITHUB_ENV"
#
# LLVM is the project's own build, with only what `hex` is built from taken
# out of it; zstd, which LLVM uses, is built here. It prints the variables
# that the build and scripts/licenses.py find them with.
set -euo pipefail

llvm=19.1.7
llvm_sum=49405e75fbe7ad6f8139a33f59ec8c5112b75b3027405c7b92d19f4c6f02c78a
licence_sum=8d85c1057d742e597985c7d4e6320b015a9139385cff4cbae06ffc0ebe89afee
zstd=1.6.0
zstd_sum=2ba599ae2a257976278e7e71e998433a387bfd18aa7b78678229fd5d84f5e9b8

mkdir -p "${1:?usage: scripts/release-macos-intel.sh <folder>}"
cd "$1"
out=$(pwd -P)
fetch() {
    curl -fsSL --retry 3 -o "$1" "$2"
    echo "$3  $1" | shasum -a 256 -c >&2
}

fetch llvm.tar.xz "https://github.com/llvm/llvm-project/releases/download/llvmorg-$llvm/LLVM-$llvm-macOS-X64.tar.xz" "$llvm_sum"
tar -xJf llvm.tar.xz --include '*/bin/llvm-config' --include '*/lib/libLLVM*.a' \
    --include '*/lib/libPolly*.a' --include '*/include/llvm-c/*' --include '*/include/llvm/Config/*'
rm llvm.tar.xz
# Not in there.
fetch LLVM-LICENSE.TXT "https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-$llvm/llvm/LICENSE.TXT" "$licence_sum"
fetch zstd.tar.gz "https://github.com/facebook/zstd/releases/download/v$zstd/zstd-$zstd.tar.gz" "$zstd_sum"
tar -xzf zstd.tar.gz
MACOSX_DEPLOYMENT_TARGET=11.0 make -C "zstd-$zstd/lib" libzstd.a CC="cc -arch x86_64" -j4 >&2

# `llvm-config` names the zstd of the machine LLVM was built on, and the
# build stops when that file is not here.
bin=$out/LLVM-$llvm-macOS-X64/bin
mv "$bin/llvm-config" "$bin/llvm-config-19"
cat >"$bin/llvm-config" <<SH
#!/bin/bash
set -o pipefail
"$bin/llvm-config-19" "\$@" | sed 's|/usr/local/lib/libzstd.a|$out/zstd-$zstd/lib/libzstd.a|'
SH
chmod +x "$bin/llvm-config"

echo "LLVM_SYS_191_PREFIX=$out/LLVM-$llvm-macOS-X64"
echo "HEX_LLVM_LICENSE=$out/LLVM-LICENSE.TXT"
echo "HEX_ZSTD_STATIC=$out/zstd-$zstd/lib/libzstd.a"
echo "HEX_ZSTD_LICENSE=$out/zstd-$zstd/LICENSE"
