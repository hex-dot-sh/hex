# Hex for VS Code

Language support for [Hex](https://hex.sh), a language with ReScript-style
syntax that compiles to native binaries.

## What you get

**Always, with nothing else installed**

- Syntax highlighting for `.hex` files.
- Bracket matching, auto-closing pairs and comment toggling.

**With the `hex` compiler installed** (the extension starts `hex lsp`)

- Errors and warnings as you type.
- Types and documentation on hover.
- Go to definition, go to type definition, find references and rename.
- Outline and workspace symbols.
- Completion, signature help and inlay hints.
- Code actions and format document.

## Getting `hex`

Hex has no public release yet, so there is nothing to download. `hex` is
built from a checkout of the repository with `scripts/install.sh`, which
puts it in `~/.hex/bin`. See [hex.sh/install](https://hex.sh/install) for
the steps and what they need.

The extension looks for the compiler in this order:

1. The `hex.serverPath` setting. If it is set and there is no program at
   that path, the extension says so and does not try the others.
2. `target/debug/hex`, then `target/release/hex`, when the open folder is
   a checkout of the Hex repository itself (only in a trusted workspace).
3. `~/.hex/bin/hex`, where `scripts/install.sh` puts it.
4. `hex` on your `PATH`, if it is the Hex compiler. Other programs are
   called `hex` too, so the extension asks it before using it.

If none is found, highlighting still works and the extension shows one
message with a link to the install page. After installing `hex`, run
**Developer: Reload Window**.

## Settings

| Setting | Meaning |
| --- | --- |
| `hex.serverPath` | Path to the `hex` compiler. Empty means search as above. |

## Trouble

- **No hover or errors:** open the **Hex** output panel (View, Output, then
  choose Hex). It shows what `hex lsp` printed. Run `hex lsp --help` in a
  terminal to check that the `hex` the extension found is the compiler.
- **Wrong `hex` is used:** set `hex.serverPath`.
- **Cursor, VSCodium and Windsurf** get the extension from Open VSX, not
  from the Visual Studio Marketplace.

## License

MIT or Apache-2.0, at your option (see `LICENSE`).
