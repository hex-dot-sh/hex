# Hex in Neovim

Highlighting from the tree-sitter grammar of Hex, and `hex lsp` for errors as
you type, hover, go to definition, rename, completion and formatting. Neovim
0.11 or later, with no plugin: it uses Neovim's own LSP client and
tree-sitter.

## Set it up

From a checkout of the Hex repository:

```sh
editors/neovim/build.sh        # builds parser/hex.so here; needs a C compiler
```

Then put the folder on the runtimepath, in `init.lua`:

```lua
vim.opt.rtp:append("/path/to/hex/editors/neovim")
```

or, with lazy.nvim, `{ dir = "/path/to/hex/editors/neovim" }`. Run
`build.sh` again after the grammar changes.

`plugin/hex.lua` does three things:

- `.hex` files get the filetype `hex`, with two spaces and `//` comments;
- `hex lsp` starts for them, in the folder of the nearest `hex.toml`;
- highlighting starts once `parser/hex.so` is built.

`hex` is looked for in `vim.g.hex_server_path`, then `~/.hex/bin/hex`, then
on `PATH`. The queries (`queries/hex`) are a link to those of the grammar,
`editors/tree-sitter-hex/queries`.

## With nvim-treesitter and nvim-lspconfig

Hex is in neither: nvim-lspconfig takes servers that many people use, and
nvim-treesitter languages whose filetype Neovim knows, while Neovim takes
`.hex` for Intel HEX files. This folder needs neither plugin, and makes
`.hex` files Hex.

## Checked

`cargo test -p hex-cli --test editors` runs `check.lua` in a headless Neovim:
on `examples/m1/hello.hex` the tree has no error, `pub` is a keyword and
`Console` a module, `hex lsp` attaches, answers hover and formats, and a file
with a type error gets its diagnostic.
