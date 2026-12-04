# Hex in GitHub Linguist (T442)

Linguist decides how github.com colours a file and what language it counts
it as. Hex is not in it, and it cannot be yet. This folder holds what Linguist
asks for, so that the pull request is a matter of copying when the day
comes. **Nothing here has been sent to GitHub.**

## What Linguist requires (read 2026-12-05)

From `CONTRIBUTING.md` of `github-linguist/linguist`:

| Requirement | State |
| --- | --- |
| **Use in the wild.** Checked with GitHub code search over the last year, forks left out: at least 2000 indexed files with the extension (200 if it usually appears once per repository), spread over many `user/repo` pairs. A hobby language is turned down. | **Not met.** Hex is used in this repository and its examples only. The count for `.hex` was not measured, and could not be: the code is not on GitHub. |
| **A TextMate grammar** under an accepted licence, in a public repository, added with `script/add-grammar <repo-url>`. Tree-sitter is not used for this. | **Ready, not placed.** `editors/vscode/syntaxes/hex.tmLanguage.json` is kept in step with the lexer (T438). It needs a public repository of its own, and a licence file: this repository has none yet although `Cargo.toml` says `MIT OR Apache-2.0`. |
| **Samples** in `samples/Hex/`: real code, not "hello world", small enough for a diff view, with the licence of each stated. | **Ready.** `samples/Hex/` here: `api.hex` (an HTTP API), `store.hex` (a SQLite store), `titles.hex` (a page title reader), from `examples/`. The licence line waits for the licence file above. |
| **The `languages.yml` entry**: name, `type`, `extensions` (primary first), `tm_scope` equal to the grammar's scope, `ace_mode` (`text` if none fits), optional `color`; `language_id` written by `script/update-ids`, never by hand. | **Ready.** `languages-entry.yml`. |
| **Heuristics**, only when another language already claims the extension. | **Not needed today.** `.hex` is in neither `languages.yml` nor `heuristics.yml` (the nearest is ImHex's `.hexpat`). Look again when the pull request is made: Intel HEX files use the same extension and may have been added by then. |
| **The pull request**: its template filled in, with links to code-search results and the licence of the samples; a +1 from GitHub staff; releases by them. | Not made. |

## Until then

The Hex repository does not borrow another language's colours with
`.gitattributes` (`*.hex linguist-language=...`): it would colour Hex like
that language but also count it as that language in the statistics. Decided
by Damaera, 2026-12-05. A file on github.com is plain text until Linguist
accepts Hex.

## When the conditions are met

1. Put the TextMate grammar (and its licence) in a public repository; run
   `script/add-grammar <url>` in a fork of Linguist.
2. Add `languages-entry.yml` to `lib/linguist/languages.yml` and
   `samples/Hex/` to `samples/Hex/`, with the licence of each sample in the
   pull request; run `script/update-ids`.
3. Run `script/bootstrap`, then `bundle exec rake test` and
   `bundle exec script/cross-validation --test`.
4. Check `.hex` against `languages.yml` and `heuristics.yml` once more and
   add heuristics if it is claimed. Fill in the pull request template with
   the code-search links.

`cargo test -p hex-syntax --test linguist` checks that the entry names the
grammar's scope and an extension, and that the samples are valid Hex, so the
folder does not drift while it waits.
