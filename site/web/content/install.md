# Install Hex

Hex is not released yet. For now it is built from a checkout of its
repository, on macOS or Linux; Windows comes later.

## What you need

- **Rust**, from [rustup](https://rustup.rs): the repository names its
  toolchain, so `cargo` picks the right one.
- **A C compiler** (`cc`): `hex build` uses it to link programs.
- **LLVM 19**, for release builds: `brew install llvm@19` on macOS. Debug
  builds use Cranelift and need no LLVM.

## Build and install

From the root of the checkout:

```bash
scripts/install.sh
```

It builds `hex` and its runtime with `cargo build --release` and copies
both to `~/.hex/bin`, with the commit it was built from in
`~/.hex/bin/VERSION`. It changes nothing in your shell: it prints the line
to add to `~/.zshrc`, which puts `~/.hex/bin` in front of `PATH`.

```bash
export PATH="$HOME/.hex/bin:$PATH"
hex --version
```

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
