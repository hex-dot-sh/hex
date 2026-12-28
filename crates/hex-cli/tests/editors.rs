//! Zed, Neovim and Helix (T441, F7b of `docs/plan-m7.md`): the files in
//! `editors/zed`, `editors/neovim` and `editors/helix` name what exists, their
//! queries are those of the tree-sitter grammar (`editors/tree-sitter-hex`)
//! with each editor's capture names, and the editors that are installed take
//! them: Neovim highlights a file and talks to `hex lsp`, and Helix builds the
//! grammar and finds the queries.
//!
//! The editors, Node (for the tree-sitter CLI) and a C compiler are not on
//! every machine: without one, its test says it was skipped and passes, unless
//! `HEX_REQUIRE_EDITORS=1` (Neovim and Helix) or `HEX_REQUIRE_TREESITTER=1`
//! (the CLI) is set.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    let full = repo().join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

fn skip(variable: &str, why: &str) -> bool {
    if std::env::var_os(variable).is_some() {
        panic!("{why}, and {variable} is set");
    }
    eprintln!("editors: skipped, {why} (set {variable}=1 to make this an error)");
    true
}

fn found(program: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {program}")])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// The lines of a query that are not comments, with each capture renamed
/// by `names`.
fn translated(query: &str, names: &[(&str, &str)]) -> Vec<String> {
    query
        .lines()
        .filter(|line| !line.starts_with(';'))
        .map(|line| {
            let mut out = String::new();
            let mut rest = line;
            while let Some(at) = rest.find('@') {
                out.push_str(&rest[..=at]);
                rest = &rest[at + 1..];
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
                    .unwrap_or(rest.len());
                let name = &rest[..end];
                let renamed = names
                    .iter()
                    .find(|(from, _)| *from == name)
                    .map_or(name, |(_, to)| to);
                out.push_str(renamed);
                rest = &rest[end..];
            }
            out.push_str(rest);
            out
        })
        .skip_while(|line| line.is_empty())
        .collect()
}

fn assert_translation(source: &str, target: &str, names: &[(&str, &str)]) {
    let want = translated(&read(source), names);
    let got = translated(&read(target), &[]);
    if want != got {
        let first = want.iter().zip(&got).position(|(a, b)| a != b);
        panic!(
            "{target} is not {source} with the editor's capture names (first difference at \
             line {first:?} of the code). Change both, or translate the new lines with \
             these names: {names:?}"
        );
    }
}

/// Helix (since 25.07) and Zed read patterns as nvim-treesitter does, the
/// later one winning, so their queries are the grammar's, renamed.
#[test]
fn helix_and_zed_queries_are_the_grammar_queries_renamed() {
    let queries = "editors/tree-sitter-hex/queries";
    assert_translation(
        &format!("{queries}/highlights.scm"),
        "editors/helix/queries/hex/highlights.scm",
        &[
            ("comment.documentation", "comment.block.documentation"),
            ("module", "namespace"),
            ("number", "constant.numeric.integer"),
            ("number.float", "constant.numeric.float"),
            ("boolean", "constant.builtin.boolean"),
            ("string.escape", "constant.character.escape"),
            ("property", "variable.other.member"),
            ("function.call", "function"),
            ("keyword.repeat", "keyword.control.repeat"),
            ("keyword.return", "keyword.control.return"),
            ("keyword.conditional", "keyword.control.conditional"),
            ("keyword.modifier", "keyword.storage.modifier"),
        ],
    );
    assert_translation(
        &format!("{queries}/locals.scm"),
        "editors/helix/queries/hex/locals.scm",
        &[
            ("local.definition.var", "local.definition.variable"),
            (
                "local.definition.parameter",
                "local.definition.variable.parameter",
            ),
        ],
    );
    assert_translation(
        &format!("{queries}/highlights.scm"),
        "editors/zed/languages/hex/highlights.scm",
        &[
            ("comment.documentation", "comment.doc"),
            ("variable.builtin", "variable.special"),
            ("number.float", "number"),
        ],
    );
    for injections in [
        "editors/helix/queries/hex/injections.scm",
        "editors/zed/languages/hex/injections.scm",
    ] {
        assert_translation(&format!("{queries}/injections.scm"), injections, &[]);
    }
}

#[test]
fn neovim_reads_the_grammar_queries() {
    // A link, so they cannot drift apart.
    let linked = repo().join("editors/neovim/queries/hex");
    assert!(
        std::fs::symlink_metadata(&linked).is_ok_and(|m| m.file_type().is_symlink()),
        "editors/neovim/queries/hex is a link to ../../tree-sitter-hex/queries"
    );
    assert_eq!(
        linked.canonicalize().unwrap(),
        repo()
            .join("editors/tree-sitter-hex/queries")
            .canonicalize()
            .unwrap()
    );
    let plugin = read("editors/neovim/plugin/hex.lua");
    for needed in [
        "\"lsp\"",
        "vim.lsp.config(\"hex\"",
        "vim.lsp.enable(\"hex\")",
        "hex = \"hex\"",
        "vim.treesitter.start",
        "hex.toml",
    ] {
        assert!(plugin.contains(needed), "plugin/hex.lua lacks {needed}");
    }
}

/// The value of `key = "..."` on its own line of a TOML file.
fn toml_string(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let (k, v) = line.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
        })
        .collect()
}

/// The line that says where Helix gets the grammar, and the commit in it.
fn helix_source(languages: &str) -> (&str, String) {
    let line = languages
        .lines()
        .find(|line| line.starts_with("source = { git = \"https://github.com/hex-dot-sh/hex\""))
        .expect("languages.toml has the grammar's source");
    let rev = line.split("rev = \"").nth(1).expect("with a rev");
    (line, rev.split('"').next().unwrap().to_string())
}

#[test]
fn the_configurations_name_what_exists() {
    // Helix: `hex lsp`, and the grammar folder.
    let helix = read("editors/helix/languages.toml");
    assert_eq!(toml_string(&helix, "command"), ["hex"]);
    assert!(helix.contains("args = [\"lsp\"]"));
    assert!(helix.contains("language-servers = [\"hex-lsp\"]"));
    assert!(helix.contains("[language-server.hex-lsp]"));
    assert!(helix.contains("subpath = \"editors/tree-sitter-hex\""));
    assert_eq!(
        toml_string(&read("editors/zed/extension.toml"), "rev"),
        [helix_source(&helix).1],
        "Helix and Zed take the grammar at the same commit"
    );
    for query in [
        "highlights",
        "injections",
        "locals",
        "indents",
        "textobjects",
        "rainbows",
    ] {
        let path = repo().join(format!("editors/helix/queries/hex/{query}.scm"));
        assert!(path.is_file(), "{} is missing", path.display());
    }

    // Zed: the grammar at a commit of this repository, the language its
    // server is for, and the queries it reads.
    let extension = read("editors/zed/extension.toml");
    let path = toml_string(&extension, "path");
    assert_eq!(path, ["editors/tree-sitter-hex"]);
    assert!(repo().join(&path[0]).join("src/parser.c").is_file());
    let rev = toml_string(&extension, "rev");
    assert_eq!(rev.len(), 1);
    let in_git = Command::new("git")
        .args(["cat-file", "-e"])
        .arg(format!("{}:editors/tree-sitter-hex/src/parser.c", rev[0]))
        .current_dir(repo())
        .status();
    if in_git.as_ref().is_ok_and(|s| !s.success()) && repo().join(".git").exists() {
        panic!(
            "extension.toml: `rev = \"{}\"` is no commit of this repository with the grammar",
            rev[0]
        );
    }
    assert!(extension.contains("[language_servers.hex-lsp]"));
    assert!(extension.contains("languages = [\"Hex\"]"));
    let config = read("editors/zed/languages/hex/config.toml");
    assert_eq!(toml_string(&config, "name"), ["Hex"]);
    assert_eq!(toml_string(&config, "grammar"), ["hex"]);
    assert!(extension.contains("[grammars.hex]"));
    let lib = read("editors/zed/src/lib.rs");
    assert!(lib.contains("\"lsp\"") && lib.contains("which(\"hex\")"));
    for query in ["highlights", "injections", "brackets", "indents", "outline"] {
        let path = repo().join(format!("editors/zed/languages/hex/{query}.scm"));
        assert!(path.is_file(), "{} is missing", path.display());
    }
    let workspace = read("Cargo.toml");
    assert!(
        workspace.contains("exclude = [\"editors/zed\"]"),
        "the Zed extension stays out of the workspace"
    );
}

/// Every path under `editors/` that the documents name exists.
#[test]
fn the_documents_name_files_that_exist() {
    for doc in [
        "editors/README.md",
        "editors/neovim/README.md",
        "editors/helix/README.md",
        "editors/zed/README.md",
        "site/web/content/install.md",
        "README.md",
    ] {
        let text = read(doc);
        for piece in text.split('`').skip(1).step_by(2) {
            let Some(at) = piece.find("editors/") else {
                continue;
            };
            let path = piece[at..]
                .split(|c: char| c.is_whitespace() || matches!(c, ')' | ',' | '"' | '}'))
                .next()
                .unwrap();
            let path = path.trim_end_matches(['.', ':']);
            if path.contains("...") || path.contains('*') {
                continue;
            }
            assert!(
                repo().join(path).exists(),
                "{doc} names `{path}`, which does not exist"
            );
        }
    }
}

fn tree_sitter() -> PathBuf {
    repo().join("editors/tree-sitter-hex/node_modules/.bin/tree-sitter")
}

/// Whether the tree-sitter CLI runs: it is a script for `node`, which a
/// machine that sees the folder (such as the Linux check's container) may
/// not have.
fn tree_sitter_runs() -> bool {
    Command::new(tree_sitter())
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

#[test]
fn helix_and_zed_queries_compile() {
    if !tree_sitter_runs() {
        skip(
            "HEX_REQUIRE_TREESITTER",
            "no tree-sitter CLI that runs (`npm ci` in editors/tree-sitter-hex, and `node`)",
        );
        return;
    }
    let mut queries: Vec<PathBuf> = Vec::new();
    for dir in ["editors/helix/queries/hex", "editors/zed/languages/hex"] {
        for entry in std::fs::read_dir(repo().join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "scm") {
                queries.push(path);
            }
        }
    }
    queries.sort();
    let sample = repo().join("examples/m1/shapes.hex");
    for query in &queries {
        let out = Command::new(tree_sitter())
            .arg("query")
            .arg(query)
            .arg(&sample)
            .current_dir(repo().join("editors/tree-sitter-hex"))
            .output()
            .expect("tree-sitter runs");
        assert!(
            out.status.success(),
            "{} does not compile:\n{}",
            query.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(queries.len() >= 10, "{} queries", queries.len());
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-editors-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `check.lua` on `file`: its `ok`/`fail` lines and the diagnostics count.
fn neovim_check(parsers: &Path, file: &Path) -> (Vec<String>, usize) {
    let out = Command::new("nvim")
        .args(["--clean", "--headless", "-l"])
        .arg(repo().join("editors/neovim/check.lua"))
        .arg(repo().join("editors/neovim"))
        .arg(env!("CARGO_BIN_EXE_hex"))
        .arg(file)
        .arg(parsers)
        .output()
        .expect("nvim runs");
    // `print` in `-l` writes to stderr, a line each, the last without its
    // end of line.
    let text = String::from_utf8_lossy(&out.stderr).replace("diagnostics", "\ndiagnostics");
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    let failed: Vec<&String> = lines.iter().filter(|l| l.starts_with("fail")).collect();
    assert!(
        failed.is_empty() && out.status.success(),
        "Neovim on {}:\n{}",
        file.display(),
        lines.join("\n")
    );
    let diagnostics = lines
        .iter()
        .find_map(|l| l.strip_prefix("diagnostics "))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no diagnostics line:\n{}", lines.join("\n")));
    (lines, diagnostics)
}

#[test]
fn neovim_highlights_hex_and_talks_to_hex_lsp() {
    if !found("nvim") || !found("cc") {
        skip("HEX_REQUIRE_EDITORS", "no nvim or no cc");
        return;
    }
    let dir = TempDir::new("neovim");
    let built = Command::new(repo().join("editors/neovim/build.sh"))
        .arg(&dir.0)
        .output()
        .expect("build.sh runs");
    assert!(
        built.status.success(),
        "build.sh: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let (lines, diagnostics) = neovim_check(&dir.0, &repo().join("examples/m1/hello.hex"));
    for what in [
        "ok filetype",
        "ok tree without errors",
        "ok `pub` is a keyword",
        "ok `Console` is a module",
        "ok hex lsp attached",
        "ok hover",
        "ok format",
    ] {
        assert!(
            lines.iter().any(|l| l == what),
            "{what}:\n{}",
            lines.join("\n")
        );
    }
    assert_eq!(diagnostics, 0);
    let bad = dir.0.join("bad.hex");
    std::fs::write(
        &bad,
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let n: int = \"two\"\n  Console.log(n)\n  Ok()\n}\n",
    )
    .unwrap();
    let (_, diagnostics) = neovim_check(&dir.0, &bad);
    assert_eq!(diagnostics, 1, "the type error, from hex lsp");
}

#[test]
fn helix_builds_the_grammar_and_finds_the_queries() {
    if !found("hx") || !found("cc") {
        skip("HEX_REQUIRE_EDITORS", "no hx or no cc");
        return;
    }
    // A configuration of its own, so the user's is not read or changed.
    let dir = TempDir::new("helix");
    let config = dir.0.join("helix");
    std::fs::create_dir_all(config.join("runtime/grammars")).unwrap();
    std::fs::create_dir_all(config.join("runtime/queries/hex")).unwrap();
    let grammar = repo()
        .join("editors/tree-sitter-hex")
        .canonicalize()
        .unwrap();
    let languages = read("editors/helix/languages.toml")
        .replace(
            helix_source(&read("editors/helix/languages.toml")).0,
            &format!("source = {{ path = \"{}\" }}", grammar.display()),
        )
        .replace(
            "command = \"hex\"",
            &format!("command = \"{}\"", env!("CARGO_BIN_EXE_hex")),
        );
    std::fs::write(
        config.join("languages.toml"),
        format!("use-grammars = {{ only = [\"hex\"] }}\n{languages}"),
    )
    .unwrap();
    for entry in std::fs::read_dir(repo().join("editors/helix/queries/hex")).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(
            &path,
            config
                .join("runtime/queries/hex")
                .join(path.file_name().unwrap()),
        )
        .unwrap();
    }
    let hx = |args: &[&str]| {
        let out = Command::new("hx")
            .args(args)
            .env("XDG_CONFIG_HOME", &dir.0)
            // Helix takes `$CARGO_MANIFEST_DIR/../runtime` for its own
            // runtime when it is set, as `cargo test` sets it.
            .env_remove("CARGO_MANIFEST_DIR")
            .output()
            .expect("hx runs");
        let text = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        // Without its colours.
        let mut plain = String::new();
        let mut escape = false;
        for c in text.chars() {
            match (escape, c) {
                (false, '\x1b') => escape = true,
                (true, 'm') => escape = false,
                (true, _) => {}
                (false, c) => plain.push(c),
            }
        }
        (out.status.success(), plain)
    };
    let (ok, built) = hx(&["--grammar", "build"]);
    assert!(ok, "hx --grammar build:\n{built}");
    let (_, health) = hx(&["--health", "hex"]);
    for line in [
        "Tree-sitter parser: ✓",
        "Highlight queries: ✓",
        "Textobject queries: ✓",
        "Indent queries: ✓",
    ] {
        assert!(
            health.contains(line),
            "hx --health hex lacks {line}:\n{health}"
        );
    }
    assert!(
        health.contains(&format!("✓ hex-lsp: {}", env!("CARGO_BIN_EXE_hex"))),
        "hx --health hex:\n{health}"
    );
}
