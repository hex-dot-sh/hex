# Changelog

## 0.1.0

First release.

- Syntax highlighting for `.hex` files: keywords, numbers with type
  suffixes, strings and template strings with nested `${ }`, chars,
  comments and doc comments (`/** */`, `/*** */`), decorators such as
  `@deriving(Json)`, type variables, modules and constructors.
- Language server support through `hex lsp` when the `hex` compiler is
  installed: diagnostics, hover, go to definition and type definition,
  references, outline, completion, signature help, rename, code actions,
  inlay hints and formatting.
- Looks for `hex` in the `hex.serverPath` setting, then `~/.hex/bin/hex`,
  then `PATH`. Without it, highlighting still works and a message says
  how to install it.
