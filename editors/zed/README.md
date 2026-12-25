# Hex in Zed

The Hex extension for Zed: highlighting, brackets, indentation and the
outline from the tree-sitter grammar of Hex, and `hex lsp` for errors as you
type, hover, go to definition, rename, completion and formatting.

## Install it from a checkout

Zed builds the extension itself, so it needs Rust from rustup.

1. In `extension.toml`, point the grammar at your checkout:
   `repository = "file:///path/to/hex"` and `rev` the output of
   `git rev-parse HEAD` there. The grammar is read from
   `editors/tree-sitter-hex` of that commit.
2. In Zed, run **zed: install dev extension** and choose this folder.

Once the Hex repository is public, the extension goes to Zed's list of
extensions, and is installed from **zed: extensions** instead.

## `hex`

`src/lib.rs` starts `hex lsp`. `hex` is the one in the settings, then the one
on `PATH`, then `~/.hex/bin/hex`:

```json
{
  "lsp": {
    "hex-lsp": {
      "binary": { "path": "/path/to/hex", "arguments": ["lsp"] }
    }
  }
}
```

## Work on it

`languages/hex/highlights.scm` is the grammar's
(`editors/tree-sitter-hex/queries/highlights.scm`) with Zed's capture names;
`cargo test -p hex-cli --test editors` checks that, and that every query
compiles. `cargo build --release --target wasm32-wasip2` here builds what
Zed builds. The folder is outside the Cargo workspace of the repository.
