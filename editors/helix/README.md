# Hex in Helix

Highlighting, indentation and text objects from the tree-sitter grammar of
Hex, and `hex lsp` for errors as you type, hover, go to definition, rename,
completion and formatting. Helix 25.07 or later.

## Set it up

1. Add the tables of `languages.toml` to `~/.config/helix/languages.toml`.
2. Copy the queries, from a checkout of the Hex repository:

   ```sh
   mkdir -p ~/.config/helix/runtime/queries
   cp -R editors/helix/queries/hex ~/.config/helix/runtime/queries/
   ```

3. Fetch and build the grammar, and check:

   ```sh
   hx --grammar fetch
   hx --grammar build
   hx --health hex
   ```

`hex` must be on `PATH` (`~/.hex/bin` after the installer). Helix formats
with `hex lsp` when a file is saved.

## The queries

`queries/hex/highlights.scm` and `locals.scm` are those of the grammar
(`editors/tree-sitter-hex/queries`) with Helix's capture names, in the same
order; `indents.scm`, `textobjects.scm` (`mif`, `mat`, `mia`, `mic`) and
`rainbows.scm` (for a Helix newer than 25.07) are Helix's own. `cargo test -p hex-cli --test editors` checks that the
translation still holds, that every query compiles, and, where `hx` is
installed, that `hx --health hex` finds the parser, the queries and
`hex lsp`.

Once Hex is in Helix's own `languages.toml`, these steps are no longer
needed.
