# Editor support

`vscode/` is the Hex extension for VS Code, Cursor, VSCodium and Windsurf
(D314, F7b of `docs/plan-m7.md`): a TextMate grammar for highlighting, the
language configuration, and a client that starts `hex lsp`. Its README is the
one users see; this one is for working on it.

`tree-sitter-hex/` is the tree-sitter grammar and queries that Zed, Neovim and
Helix use (T440); its README says how to work on it. `zed/` is the Zed
extension, `neovim/` a folder for Neovim's runtimepath, and `helix/` the
`languages.toml` tables and queries for Helix (T441); each has a README with
its setup. `linguist/` is what GitHub Linguist asks for, prepared and not
sent (T442).

`cargo test -p hex-cli --test editors` checks the three: the queries of Zed
and Helix are the grammar's with their capture names and compile, the files
name what exists, a headless Neovim highlights `examples/m1/hello.hex` and
gets hover, formatting and diagnostics from `hex lsp`, and `hx --health hex`
finds the parser, the queries and `hex lsp`. Without `nvim`, `hx` or Node
those parts say they were skipped; `HEX_REQUIRE_EDITORS=1` and
`HEX_REQUIRE_TREESITTER=1` make that a failure.

## Work on it

```bash
cd editors/vscode
npm ci              # once
npm test            # typechecks, then runs the unit tests and the .vsix tests
npm run build       # dist/extension.js: the client and its library in one file
```

The extension runs from `dist/extension.js` (bundled by esbuild, not tsc), so
a checkout linked into an editor by hand
(`ln -sfn "$PWD" ~/.cursor/extensions/hex-dot-sh.hex-lang-0.1.0`) needs `npm run build`
once, and again after a change in `src/`.

| What | Where | Checked by |
| --- | --- | --- |
| Where `hex` is looked for | `src/server.ts` | `src/server.test.ts` (`npm test`) |
| The package | `.vscodeignore`, `package.json` | `scripts/vscode-check-vsix.sh`, run by `test/vsix.test.mjs` |
| The grammar | `syntaxes/hex.tmLanguage.json` | `crates/hex-syntax/tests/textmate.rs` |

## The grammar keeps up with the language

`cargo test -p hex-syntax --test textmate` tokenizes every `.hex` file in
`examples/` and `lib/`, and a fixture with every token of reference section 1
(`crates/hex-syntax/tests/textmate/syntax.hex`), with the grammar, the way
VS Code does (`vscode-textmate`, Node). It compares the result with the
lexer of `hex-syntax`, byte by byte, for keywords, strings, chars, numbers
and comments, and pins the scopes of the fixture in
`crates/hex-syntax/tests/snapshots/textmate__scopes.snap`.

So a task that changes the lexical syntax (a keyword, a literal, a comment)
fails this test until the grammar follows. It needs Node and `npm ci` in
`editors/vscode`; without them it says it was skipped, unless
`HEX_REQUIRE_TEXTMATE=1` is set, which turns that into a failure. A scope
change that is meant shows up as a snapshot diff: `cargo insta review`.

Files that the lexer rejects are left out of the comparison (today
`lib/core/float.hex` and `lib/core/integer.hex`, which hold `#float` template
markers that are not Hex), and the test says which.

## Package

```bash
scripts/vscode-package.sh           # target/vscode/hex-<version>.vsix
scripts/vscode-check-vsix.sh some.vsix
```

The first bundles, packs with `vsce` and runs the second, which fails when
the package lacks the grammar, the configuration, the bundled client, the
icon or the documents, or holds a source file, `node_modules` or anything
else. Nothing here publishes.

## Publish

The extension is `hex-dot-sh.hex-lang` in both stores (D408).

```bash
scripts/vscode-publish.sh --dry-run        # package, check, and say what would be sent
VSCE_PAT=... OVSX_PAT=... scripts/vscode-publish.sh
```

The script sends one `.vsix` to the Visual Studio Marketplace and to Open
VSX, and stops before the first when a token is missing. A new version needs
its number in `package.json` and a section in `CHANGELOG.md`.

Once, by hand:

- **Marketplace:** make the publisher `hex-dot-sh` at
  <https://marketplace.visualstudio.com/manage>. Its id can never change.
  The first `.vsix` can be uploaded on that page, without a token.
  Microsoft retires the tokens for all organizations on 2027-01-27; after
  that, publish from GitHub Actions with a Trusted Publishing policy, which
  the script uses there by itself.
- **Open VSX:** log in at <https://open-vsx.org> with GitHub, link an
  Eclipse account and sign the Publisher Agreement, make a token, then
  `OVSX_PAT=... npx ovsx@1.5.0 create-namespace hex-dot-sh`.

## Send to the editors

- **Zed:** one pull request to `zed-industries/extensions`, from a personal
  fork, with this repository as the submodule `extensions/hex`, at a commit
  of `main`, and in `extensions.toml`:

  ```toml
  [hex]
  submodule = "extensions/hex"
  path = "editors/zed"
  version = "0.1.0"
  ```

  Zed asks for a test in Zed at that commit (the checklist below), and that a
  person opens the pull request and writes its text (their `AI_POLICY.md`).
- **Helix:** the tables of `helix/languages.toml` and `helix/queries/hex` in
  a pull request to `helix-editor/helix`, with `"scope" "all"` in
  `indents.scm` written `"scope" "header"`. There, `cargo xtask docgen`,
  `query-check hex`, `indent-check hex` and `highlight-check hex`. Helix has
  no AI policy yet; its maintainers like Ghostty's (their discussion 15408):
  say which AI tool was used and how much, and the person who sends it
  understands every line and edits the text.
- **Neovim:** not yet. nvim-lspconfig asks for about 100 stars or other
  signs of use. nvim-treesitter asks for a filetype that Neovim knows, and
  Neovim takes `.hex` for Intel HEX. `neovim/` works without either.

## Checklist for a release by hand

Do this once on the `.vsix` before it is published, in VS Code and in Cursor
(each gets its own extensions folder, so your own editor is left alone):

```bash
VSIX=$PWD/target/vscode/hex-0.1.0.vsix
code   --extensions-dir /tmp/hex-vs --user-data-dir /tmp/hex-vs-data --install-extension "$VSIX"
cursor --extensions-dir /tmp/hex-cu --user-data-dir /tmp/hex-cu-data --install-extension "$VSIX"
# then open an editor on the same folders:
code   --extensions-dir /tmp/hex-vs --user-data-dir /tmp/hex-vs-data examples/m1
cursor --extensions-dir /tmp/hex-cu --user-data-dir /tmp/hex-cu-data examples/m1
```

In each editor, with `hex` installed (`~/.hex/bin/hex`):

- [ ] The extension is listed as Hex Language 0.1.0, and `errors.hex` opens in the Hex language.
- [ ] Highlighting: keywords, strings, a template with `${ }`, numbers, comments, `@deriving`.
- [ ] No message about `hex` not found; the **Hex** output panel shows the server started.
- [ ] Introduce a type error: a diagnostic appears with its line.
- [ ] Hover on a name shows its type.
- [ ] Go to definition, find references and rename work on a function.
- [ ] Format document changes an ugly file and the result equals `hex fmt`.

And once without `hex`: start the editor with `PATH=/usr/bin:/bin` and
`HOME` pointing at an empty folder, or set `hex.serverPath` to
`/nowhere/hex`:

- [ ] Highlighting still works.
- [ ] One message says that `hex` was not found, with a **How to install**
      button that opens the install page (`https://hex.sh/install`: it
      exists only once the site is published, D251).
- [ ] With `hex.serverPath` set wrong, the message names the setting.

## Checklist for Zed, Neovim and Helix by hand

Once per editor, on `examples/m1`, with `hex` on `PATH`; set each up as its
README says (Zed: **zed: install dev extension** on `editors/zed`; Neovim:
`editors/neovim/build.sh` and the folder on the runtimepath; Helix: the
tables of `editors/helix/languages.toml` and its queries in a configuration
of its own, `XDG_CONFIG_HOME=/tmp/hex-hx hx examples/m1/shapes.hex`):

- [ ] Highlighting: keywords, strings, a template with `${ }`, numbers,
      comments, `@deriving`, a module and a constructor in different colours.
- [ ] Introduce a type error: a diagnostic appears with its line.
- [ ] Hover on a name shows its type.
- [ ] Go to definition works on a function.
- [ ] Format (Zed: format on save; Neovim: `vim.lsp.buf.format()`; Helix:
      `:format`) gives what `hex fmt` gives.
- [ ] Zed only: the outline lists the `let`s and types of the file, not the
      `let`s inside functions.

