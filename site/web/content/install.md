# Install Hex

**This is a preview, `0.1.0-pre.4`.** It is not stable, and can change
without notice. It is built for:

- **macOS** on Apple silicon and Intel.
- **Linux** on arm64 and x86-64, with glibc 2.31 or newer: Debian 11,
  Ubuntu 20.04, or later. Alpine does not work yet.

On another machine the command says so, and installs nothing.

```bash
curl -fsSL https://hex.sh/install.sh | sh
```

That is [install.sh](/install.sh). It downloads the build for your machine,
checks its SHA-256, and puts `hex` and its runtime in `~/.hex`. It changes nothing in your
shell. It prints the line to add to `~/.zshrc`, which puts `~/.hex/bin` in
front of `PATH`:

```bash
export PATH="$HOME/.hex/bin:$PATH"
hex --version
```

A C compiler (`cc`) is what `hex build` uses to link programs. On macOS,
`xcode-select --install`. On Linux, install `gcc` (Debian and Ubuntu:
`build-essential`). `zig` is only for `hex build --target`,
such as `--target x86_64-windows`, which makes an `.exe` for Windows.

A particular version:

```bash
curl -fsSL https://hex.sh/install.sh | sh -s -- --version 0.1.0-pre.4
```

### Newer and older versions

These come with releases after `0.1.0-pre.5`; with an older one, run the
install command again first.

```bash
hex upgrade              # install the newest release, and use it
hex upgrade --check      # only say whether there is one
hex use 0.1.0-pre.4      # use that version, and download it if needed
hex use                  # list the installed versions
```

To keep a project on one version, write it in a file `.hex-version` in the
project's folder. `hex` runs that version there, whatever `hex use` chose:

```text
0.1.0-pre.4
```

Each version is a folder in `~/.hex/versions`, about 150 MB; delete the
folder to remove it. Remove all of Hex with `rm -rf ~/.hex`.

## Build from a checkout

The source is [on GitHub](https://github.com/hex-dot-sh/hex). It builds on
macOS and Linux.

```bash
git clone https://github.com/hex-dot-sh/hex.git
cd hex
```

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

A file is a program when it has a `pub let main`. Save this one as
`hello.hex`:

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("Hello, Hex!")
  Ok()
}
```

Then build it and run it:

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

## Editors

Every editor talks to Hex through `hex lsp`, the language server that
comes with `hex`: errors as you type, hover, go to definition, rename,
completion and formatting. What differs from one editor to another is the
highlighting.

**VS Code, Cursor, VSCodium and Windsurf.** The Hex extension highlights
`.hex` files and starts `hex lsp`. It is not on the Marketplace or Open VSX
yet, so build it from a checkout of the repository, with Node installed,
and install the file it writes:

```bash
scripts/vscode-package.sh
code --install-extension target/vscode/hex-0.1.0.vsix
```

For Cursor, the second command is `cursor --install-extension`. The
extension looks for `hex` in the setting `hex.serverPath`, then in
`~/.hex/bin`, then on `PATH`. Without `hex`, highlighting still works, and
a message links back to this page.

**Zed, Neovim and Helix** highlight Hex with its tree-sitter grammar, and
start `hex lsp` too. They are not in these editors' own lists yet, so set
them up from a checkout of the repository:

- **Zed:** in `editors/zed/extension.toml`, point the grammar at your
  checkout, then run **zed: install dev extension** on `editors/zed`. Its
  README says how.
- **Neovim** 0.11 or later, with no plugin: run `editors/neovim/build.sh`,
  then put that folder on the runtimepath:

  ```lua
  vim.opt.rtp:append("/path/to/hex/editors/neovim")
  ```

- **Helix** 25.07 or later: add the tables of
  `editors/helix/languages.toml` to `~/.config/helix/languages.toml`, copy
  `editors/helix/queries/hex` to `~/.config/helix/runtime/queries/`, then:

  ```bash
  hx --grammar build
  hx --health hex
  ```

Any other editor with a language client works too: start `hex lsp` for
`.hex` files.

## Next

[Learn](/learn) teaches the language in short lessons, and the
[standard library](/std) has every module, with examples.
