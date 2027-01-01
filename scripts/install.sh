#!/usr/bin/env bash
# Install `hex` on this machine, from a clean checkout (DOC0).
#
# This is the build for people working in the repository. The installer
# published at https://hex.sh/install.sh is site/web/public/install.sh,
# which downloads a release instead of compiling one.
#
#   scripts/install.sh
#
# Builds `hex` and its runtime with `cargo build --release`, then copies
# `hex` and `libhex_runtime.a` to ~/.hex/bin (the runtime must sit beside
# the executable, so a symlink into target/ is not enough). The stdlib is
# embedded in `hex`, so what is installed is a snapshot of one commit: run
# this again after a change to crates/ or lib/ that you need.
#
# It refuses when crates/, lib/, Cargo.toml or Cargo.lock have changes that
# are not committed, and names the files: the commit that `hex --version`
# and ~/.hex/bin/VERSION name has to be the one that was built. It does not touch your shell config; it prints the
# line to add to ~/.zshrc.
#
# With Rust's `wasm32-unknown-unknown` target installed, the runtime for the
# browser goes to runtimes/wasm32-browser/ there (D394).
#
# HEX_INSTALL_DIR overrides ~/.hex/bin (for trying the script out).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
dest=${HEX_INSTALL_DIR:-$HOME/.hex/bin}
paths=(crates lib Cargo.toml Cargo.lock)

cd "$root"

# Prints the uncommitted changes under the paths that go into `hex`.
dirty() {
    git status --porcelain -- "${paths[@]}"
}

changes=$(dirty)
if [[ -n $changes ]]; then
    echo "install.sh: refusing to install; these files have changes that are not committed:" >&2
    echo "$changes" | sed 's/^/  /' >&2
    echo "Commit them (or wait for whoever is editing them), then run this again." >&2
    exit 1
fi

commit=$(git rev-parse HEAD)

# `hex` and the runtime it links into every program; not the whole workspace.
cargo build --release -p hex-cli -p hex-runtime
browser=0
if [[ -d $(rustc --print sysroot)/lib/rustlib/wasm32-unknown-unknown ]]; then
    browser=1
    scripts/runtimes.sh target/release wasm32-browser
fi

# Something may have been edited while cargo ran: then the binary is not a
# build of `$commit`, and a VERSION that says so would be wrong.
changes=$(dirty)
if [[ -n $changes || $(git rev-parse HEAD) != "$commit" ]]; then
    echo "install.sh: the checkout changed during the build; nothing was installed:" >&2
    echo "$changes" | sed 's/^/  /' >&2
    echo "Run this again when it is clean." >&2
    exit 1
fi

mkdir -p "$dest"

# Copy under a temporary name, then `mv` (atomic on one volume), so that a
# session running `hex` meanwhile never sees a half-copied file.
install_file() {
    local from=$1 name=$2 mode=$3
    local tmp="$dest/.${name//\//-}.new.$$"
    cp "$from" "$tmp"
    chmod "$mode" "$tmp"
    mv -f "$tmp" "$dest/$name"
}

# The runtime first: a new `hex` never finds an older runtime than its own.
if [[ $browser == 1 ]]; then
    mkdir -p "$dest/runtimes/wasm32-browser"
    install_file target/release/runtimes/wasm32-browser/libhex_runtime.a \
        runtimes/wasm32-browser/libhex_runtime.a 644
fi
install_file target/release/libhex_runtime.a libhex_runtime.a 644
install_file target/release/hex hex 755

# Those of a release, for `--target`, are not of this commit.
rm -rf "$dest/runtimes"

printf 'commit %s\ndate %s\n' "$commit" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    >"$dest/.VERSION.new.$$"
mv -f "$dest/.VERSION.new.$$" "$dest/VERSION"

echo "installed hex $(git rev-parse --short "$commit") in $dest"

line="export PATH=\"$dest:\$PATH\""
if [[ $dest == "$HOME/.hex/bin" ]]; then
    line='export PATH="$HOME/.hex/bin:$PATH"'
fi
echo "Put this in ~/.zshrc, in front of other PATH entries:"
echo "  $line"

found=$(command -v hex || true)
if [[ $found != "$dest/hex" ]]; then
    echo "warning: \`hex\` on your PATH is ${found:-nothing}, not $dest/hex" >&2
    echo "         (open a new shell after editing ~/.zshrc, and check \`command -v hex\`)" >&2
fi
