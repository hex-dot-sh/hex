# Hex in Helix

Highlighting, indentation and text objects from the tree-sitter grammar of
Hex, and `hex lsp` for errors as you type, hover, go to definition, rename,
completion and formatting. Helix 25.07 or later.

## Set it up

1. Add the tables of `languages.toml` to `~/.config/helix/languages.toml`,
   with `/path/to/hex` replaced by the folder of a checkout of the Hex
   repository.
2. Copy the queries:

   ```sh
   mkdir -p ~/.config/helix/runtime/queries
   cp -R editors/helix/queries/hex ~/.config/helix/runtime/queries/
   ```

3. Build the grammar and check:

   ```sh
   hx --grammar build
   hx --health hex
   ```

`hex` must be on `PATH` (`~/.hex/bin` after the installer). Helix formats
with `hex lsp` when a file is saved.

## The queries

`queries/hex/highlights.scm` and `locals.scm` are those of the grammar
(`editors/tree-sitter-hex/queries`) with Helix's capture names, in the same
order; `indents.scm` and `textobjects.scm` are Helix's own (`mif`, `mat`,
`mia`, `mic`). `cargo test -p hex-cli --test editors` checks that the
translation still holds, that every query compiles, and, where `hx` is
installed, that `hx --health hex` finds the parser, the queries and
`hex lsp`.

Once the Hex repository is public, Hex goes to Helix's own
`languages.toml`, with a git source for the grammar, and these steps are no
longer needed.
