# Security

## Reporting a problem

Report it privately on GitHub:
[Report a vulnerability](https://github.com/hex-dot-sh/hex/security/advisories/new).
Please do not open a public issue for it first.

Say what an attacker could do, and give the smallest program or request that
shows it, the output of `hex --version`, and your system. A report that is
not complete is still welcome.

## What counts

- A Hex program without Rust code of its own that reads or writes memory it
  should not, reads a value at another type, or has a data race.
- A program that does something else than its source says, when built by
  `hex build` or `hex build --release`.
- A hole in the standard library: in HTTP, TLS, cookies, SQL, HTML,
  cryptography, files or processes.
- A request that crashes or hangs a server written in Hex, or takes far more
  memory or time than it should.
- The tools: a package that gets past the checksums in `hex.lock`, the
  installer, the release archives, <https://hex.sh>, and the Run buttons
  there.

Building a package runs code when the package holds a Rust crate
(`[native]`), as Cargo does. That is not a hole by itself, so build only
packages that you trust.

## Versions

Hex is a preview. Fixes go into the next release, and older previews do not
get them, so use the latest one.

Previews still have mistakes of the kinds above, in the type checker too. Do
not rely on Hex yet where a mistake would cost you data or safety.
