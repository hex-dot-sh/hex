# Editor support

`vscode/` is the Hex extension for VS Code, Cursor, VSCodium and Windsurf
(D314, F7b of `docs/plan-m7.md`): a TextMate grammar for highlighting, the
language configuration, and a client that starts `hex lsp`. Its README is the
one users see; this one is for working on it.

`tree-sitter-hex/` is the tree-sitter grammar and queries that Zed, Neovim and
Helix use (T440); its README says how to work on it. `linguist/` is what
GitHub Linguist asks for, prepared and not sent (T442).

## Work on it

```bash
cd editors/vscode
npm ci              # once
npm test            # typechecks, then runs the unit tests and the .vsix tests
npm run build       # dist/extension.js: the client and its library in one file
```

The extension runs from `dist/extension.js` (bundled by esbuild, not tsc), so
a checkout linked into an editor by hand
(`ln -sfn "$PWD" ~/.cursor/extensions/hex.hex-0.1.0`) needs `npm run build`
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
else. Nothing here publishes (T439).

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

- [ ] The extension is listed as Hex 0.1.0, and `errors.hex` opens in the Hex language.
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
