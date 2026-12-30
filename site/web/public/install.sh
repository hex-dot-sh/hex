#!/bin/sh
# Install Hex from a published release.
#
#   curl -fsSL https://hex.sh/install.sh | sh
#
# Recognises macOS and Linux (arm64 and x86-64), downloads the archive for
# this machine, checks its SHA-256, and puts it in ~/.hex/versions/<version>:
# `hex` with its runtime beside it, the crates that packages with Rust code
# are built with (hex-ffi, hex-ffi-macros) and the runtime for programs for
# Windows. ~/.hex/bin/hex, the one for PATH, runs the version that
# ~/.hex/version names; `hex upgrade` and `hex use` change it later. It does
# not edit the shell; it prints the PATH line. Nothing is replaced before the
# new archive has been checked, so a failed download leaves the old install
# as it was.
#
# The release list is $HEX_RELEASES_URL/latest (default
# https://hex.sh/releases/latest), or $HEX_RELEASES_URL/<version> with
# --version. Each list is text, one record a line:
#
#   version 0.1.0
#   aarch64-macos <sha256> <url>
#   x86_64-macos <sha256> <url>
#   aarch64-linux <sha256> <url>
#   x86_64-linux <sha256> <url>
#
# The url is where that archive is (https). HEX_HOME overrides ~/.hex.
# HEX_INSTALL_OS and HEX_INSTALL_ARCH override uname, and HEX_INSTALL_LIBC
# overrides getconf (for tests).
#
# People working in this repository build from a checkout with
# scripts/install.sh instead. This file is the one hex.sh serves.
set -eu

releases_url=${HEX_RELEASES_URL:-https://hex.sh/releases}
releases_url=${releases_url%/}
hex_home=${HEX_HOME:-$HOME/.hex}
os_name=${HEX_INSTALL_OS:-$(uname -s)}
arch_name=${HEX_INSTALL_ARCH:-$(uname -m)}

fail() {
  echo "install.sh: $*" >&2
  exit 1
}

have() {
  command -v "$1" >/dev/null 2>&1
}

# $_dest and $_url are set by the caller of download.
download() {
  _dest=$1
  _url=$2
  if have curl; then
    curl -fsSL "$_url" -o "$_dest"
  elif have wget; then
    wget -q -O "$_dest" "$_url"
  else
    fail "need curl or wget to download Hex"
  fi
}

case "$os_name" in
  Darwin) os=macos ;;
  Linux) os=linux ;;
  MINGW*|MSYS*|CYGWIN*|Windows_NT)
    fail "Windows is not supported yet. Hex runs on macOS and Linux; on Windows, use WSL."
    ;;
  *)
    fail "unsupported operating system: $os_name. Hex is built for macOS and Linux."
    ;;
esac

case "$arch_name" in
  arm64|aarch64) arch=aarch64 ;;
  x86_64|amd64) arch=x86_64 ;;
  *)
    fail "unsupported architecture: $arch_name. Hex is built for arm64 and x86-64."
    ;;
esac

target="${arch}-${os}"

# On Linux `hex` needs glibc 2.31. Elsewhere the shell would only say that
# it is "not found".
if [ "$os" = linux ]; then
  needs="Hex on Linux needs glibc 2.31 or newer (Debian 11, Ubuntu 20.04, or later)"
  libc=${HEX_INSTALL_LIBC:-$(getconf GNU_LIBC_VERSION 2>/dev/null || true)}
  case "$libc" in
    "glibc 2."*)
      minor=${libc#glibc 2.}
      minor=${minor%%[!0-9]*}
      if [ "${minor:-0}" -lt 31 ]; then
        fail "$needs; this machine has $libc. Nothing was installed."
      fi
      ;;
    "")
      # No getconf that knows. glibc has a loader by this name.
      if ! ls /lib/ld-linux-* /lib64/ld-linux-* 2>/dev/null | grep -q .; then
        fail "$needs. Alpine and other systems with musl are not supported yet. Nothing was installed."
      fi
      ;;
    *)
      fail "$needs. Alpine and other systems with musl are not supported yet. Nothing was installed."
      ;;
  esac
fi
version=""

if [ $# -gt 0 ]; then
  case "$1" in
    --help|-h)
      echo "Usage: install.sh [--version <version>]"
      echo "Installs Hex into ~/.hex. See https://hex.sh/install"
      exit 0
      ;;
    --version)
      shift
      version=${1:-}
      if [ $# -ne 1 ] || [ -z "$version" ]; then
        fail "--version needs a version, such as 0.1.0"
      fi
      case "$version" in
        *[!0-9A-Za-z._-]*)
          fail "--version must look like 0.1.0, not $version"
          ;;
      esac
      ;;
    *)
      fail "unknown argument: $1 (try --help)"
      ;;
  esac
fi

if ! have sha256sum && ! have shasum; then
  fail "need sha256sum or shasum to check the download. Nothing was installed."
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

list_name=latest
if [ -n "$version" ]; then
  list_name=$version
fi

if ! download "$tmp/list" "$releases_url/$list_name"; then
  if [ -n "$version" ]; then
    fail "could not download release $version from $releases_url/$list_name. Nothing was installed."
  fi
  fail "could not download the release list from $releases_url/latest. Hex may not be released yet; see https://hex.sh/install. Nothing was installed."
fi

found_version=""
found_sha=""
found_url=""
cr=$(printf '\r')
while IFS= read -r line || [ -n "$line" ]; do
  line=${line%"$cr"}
  case "$line" in
    ""|\#*) continue ;;
  esac
  set -f
  # The list is three words: the target, the checksum, and the url.
  # shellcheck disable=SC2086
  set -- $line
  set +f
  key=$1
  if [ "$key" = "version" ]; then
    if [ -z "$found_version" ]; then
      found_version=${2:-}
    fi
    continue
  fi
  if [ "$key" = "$target" ]; then
    found_sha=${2:-}
    found_url=${3:-}
  fi
done < "$tmp/list"

if [ -z "$found_version" ]; then
  fail "the release list at $releases_url/$list_name has no version line. Nothing was installed."
fi
case "$found_version" in
  [!0-9]*|*[!0-9A-Za-z.-]*)
    fail "the release list at $releases_url/$list_name has a version that is not one: $found_version. Nothing was installed."
    ;;
esac
if [ -n "$version" ] && [ "$version" != "$found_version" ]; then
  fail "the release list $list_name says version $found_version, not $version. Nothing was installed."
fi
if [ -z "$found_sha" ] || [ -z "$found_url" ]; then
  fail "Hex $found_version has no build for $target. See https://hex.sh/install. Nothing was installed."
fi

case "$found_sha" in
  *[!0-9A-Fa-f]*)
    fail "the release list has a checksum for $target that is not SHA-256. Nothing was installed."
    ;;
esac
if [ ${#found_sha} -ne 64 ]; then
  fail "the release list has a checksum for $target that is not SHA-256. Nothing was installed."
fi

case "$found_url" in
  http://*|https://*) ;;
  *)
    fail "the release list has a url for $target that is not http or https. Nothing was installed."
    ;;
esac

archive="$tmp/hex.tar.gz"
if ! download "$archive" "$found_url"; then
  fail "could not download $found_url. Nothing was installed."
fi

if have sha256sum; then
  got=$(sha256sum "$archive" | awk '{print $1}')
else
  got=$(shasum -a 256 "$archive" | awk '{print $1}')
fi
got=$(printf '%s' "$got" | tr 'ABCDEF' 'abcdef')
want=$(printf '%s' "$found_sha" | tr 'ABCDEF' 'abcdef')
if [ "$got" != "$want" ]; then
  echo "install.sh: the download failed its checksum check. Nothing was installed." >&2
  echo "install.sh: expected $want" >&2
  echo "install.sh: got      $got" >&2
  exit 1
fi

if ! tar -tzf "$archive" > "$tmp/names"; then
  fail "could not read the archive. Nothing was installed."
fi
while IFS= read -r entry || [ -n "$entry" ]; do
  entry=${entry%"$cr"}
  case "$entry" in
    /*|*"/../"*|../*|*/..|..)
      fail "the archive has an unsafe path ($entry). Nothing was installed."
      ;;
  esac
done < "$tmp/names"

extract="$tmp/extract"
mkdir -p "$extract"
if ! tar -xzf "$archive" -C "$extract"; then
  fail "could not open the archive. Nothing was installed."
fi

if [ -d "$extract/bin" ] && [ -n "$(find "$extract/bin" -type l)" ]; then
  fail "the archive must contain regular files, not links. Nothing was installed."
fi
if [ ! -f "$extract/bin/hex" ] || [ ! -f "$extract/bin/libhex_runtime.a" ]; then
  fail "the archive has no bin/hex and bin/libhex_runtime.a. Nothing was installed."
fi

bindir="$hex_home/bin"
versions="$hex_home/versions"

# Copy under a temporary name, then mv, so a running `hex` never sees a
# half-written file. The runtime goes first, as scripts/install.sh does.
install_file() {
  from=$1
  name=$2
  mode=$3
  stage="$bindir/.$name.new.$$"
  cp "$from" "$stage"
  chmod "$mode" "$stage"
  mv -f "$stage" "$bindir/$name"
}

install_folder() {
  from=$1
  name=$2
  stage="$bindir/.$name.new.$$"
  rm -rf "$stage"
  cp -R "$from" "$stage"
  rm -rf "${bindir:?}/$name"
  mv "$stage" "$bindir/$name"
}

# The releases from before `hex use` cannot run another version, so they are
# never the `hex` on PATH when there are versions to choose from.
case "$found_version" in
  0.1.0-pre.[1-5]) chooses=no ;;
  *) chooses=yes ;;
esac

if [ "$chooses" = no ] && { [ ! -d "$versions" ] || [ ! -f "$bindir/hex" ]; }; then
  # On its own in ~/.hex/bin.
  mkdir -p "$bindir"
  rm -f "$hex_home/version"
  for crate in hex-ffi hex-ffi-macros; do
    if [ -d "$extract/bin/$crate" ]; then
      install_folder "$extract/bin/$crate" "$crate"
    fi
  done
  # The runtimes for `hex build --target` are of one version of `hex`.
  if [ -d "$extract/bin/runtimes" ]; then
    install_folder "$extract/bin/runtimes" runtimes
  else
    rm -rf "${bindir:?}/runtimes"
  fi
  install_file "$extract/bin/libhex_runtime.a" libhex_runtime.a 644
  install_file "$extract/bin/hex" hex 755
  if [ -f "$extract/bin/VERSION" ]; then
    install_file "$extract/bin/VERSION" VERSION 644
  elif [ -f "$extract/VERSION" ]; then
    install_file "$extract/VERSION" VERSION 644
  fi
  for extra in "$extract"/LICENSE* "$extract"/THIRD-PARTY-LICENSES; do
    if [ -f "$extra" ]; then
      cp "$extra" "$hex_home/"
    fi
  done
else
  mkdir -p "$bindir" "$versions"
  # The folder gets its name when all of it is there.
  stage="$versions/.new.$$"
  rm -rf "$stage"
  cp -R "$extract" "$stage"
  chmod 755 "$stage/bin/hex"
  if [ -d "$versions/$found_version" ]; then
    rm -rf "$versions/.old.$$"
    mv "$versions/$found_version" "$versions/.old.$$"
  fi
  mv "$stage" "$versions/$found_version"
  rm -rf "$versions/.old.$$"

  echo "$found_version" > "$hex_home/.version.new.$$"
  mv -f "$hex_home/.version.new.$$" "$hex_home/version"
  if [ "$chooses" = yes ]; then
    # One file under two names where the disk can: `hex` need not start twice.
    stage="$bindir/.hex.new.$$"
    rm -f "$stage"
    ln "$versions/$found_version/bin/hex" "$stage" 2>/dev/null ||
      cp "$versions/$found_version/bin/hex" "$stage"
    mv -f "$stage" "$bindir/hex"
    # What an older install.sh, or one from source, put beside it.
    rm -rf "$bindir/libhex_runtime.a" "$bindir/VERSION" "$bindir/runtimes" \
      "$bindir/hex-ffi" "$bindir/hex-ffi-macros"
  fi
fi

echo "installed hex $found_version in $hex_home"
if [ "$bindir" = "$HOME/.hex/bin" ]; then
  line='export PATH="$HOME/.hex/bin:$PATH"'
else
  line="export PATH=\"$bindir:\$PATH\""
fi
echo "Put this in ~/.zshrc, in front of other PATH entries:"
echo "  $line"

if ! have cc; then
  echo "warning: no C compiler (cc) on PATH. hex build uses it to link programs." >&2
  case "$os" in
    macos)
      echo "warning: install one with: xcode-select --install" >&2
      ;;
    linux)
      echo "warning: install one with the packages of your system (Debian and Ubuntu: build-essential; Fedora: gcc)." >&2
      ;;
  esac
fi
