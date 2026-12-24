# Install Hex

**This is a preview, `0.1.0-pre.1`.** It is not stable, and can change
without notice. It is built for:

- **macOS** on Apple silicon.
- **Linux** on arm64 and x86-64, with glibc 2.31 or newer: Debian 11,
  Ubuntu 20.04, or later. Alpine does not work yet.

On another machine the command says so, and installs nothing.

```bash
curl -fsSL https://hex.sh/install.sh | sh
```

That is [install.sh](/install.sh). It downloads the build for your machine,
checks its SHA-256, and copies `hex` and its runtime to `~/.hex/bin`. It changes nothing in your
shell. It prints the line to add to `~/.zshrc`, which puts `~/.hex/bin` in
front of `PATH`:

```bash
export PATH="$HOME/.hex/bin:$PATH"
hex --version
```

A C compiler (`cc`) is what `hex build` uses to link programs. On macOS,
`xcode-select --install`. On Linux, install `gcc` (Debian and Ubuntu:
`build-essential`). `zig` is only for `hex build --target`.

A particular version:

```bash
curl -fsSL https://hex.sh/install.sh | sh -s -- --version 0.1.0-pre.1
```

Run the same command again to put a newer release in place of the old one.
Remove Hex with `rm -rf ~/.hex`.

## Build from a checkout

On macOS or Linux. Windows comes later.

### What you need

- **Rust**, from [rustup](https://rustup.rs): the repository names its
  toolchain, so `cargo` picks the right one.
- **A C compiler** (`cc`): `hex build` uses it to link programs.
- **LLVM 19**, for release builds: `brew install llvm@19` on macOS. Debug
  builds use Cranelift and need no LLVM.

From the root of the checkout:

```bash
scripts/install.sh
```

It builds `hex` and its runtime with `cargo build --release` and copies
both to `~/.hex/bin`, with the commit it was built from in
`~/.hex/bin/VERSION`. It changes nothing in your shell: it prints the same
`PATH` line as the release installer.

## Your first program

A file is a program when it has a `pub let main`:

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("Hello, Hex!")
  Ok()
}
```

```bash
hex build hello.hex   # writes ./hello
./hello
hex dev hello.hex     # builds and runs it again at every save
```

A package is a folder with a `hex.toml` and its files in `src/`. `hex new`
makes one that builds and passes its test as it is, and `hex init` makes
one of the folder you are in:

```bash
hex new hello
cd hello
hex build && ./hello
hex test
```

The `hex.toml` it writes names the package, and `src/` has `main.hex` and a
test file beside it:

```toml
[package]
name = "hello"
version = "0.1.0"
hex = "0.1"
```

`hex build` in that folder writes the program, `hex test` runs the tests of
the `.test.hex` files, and `hex fmt` formats them. `hex new --lib` makes a
library for other packages, without a `main`. `hex lsp` is the language
server for an editor, and `hex help` lists every command.

## Next

The [overview](/overview) is the language in a few pages, the
[reference](/reference) is all of it, and the
[standard library](/std) has every module, with examples.
