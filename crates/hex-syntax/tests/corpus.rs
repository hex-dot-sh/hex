//! Every example program, and every `rescript` code block in the spec,
//! parses without errors.

use std::path::{Path, PathBuf};

use hex_syntax::{parse, SourceFile};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Parses `text` and returns its diagnostics, rendered.
fn errors(name: &str, text: &str) -> Vec<String> {
    let file = SourceFile::new(name, text);
    parse(&file)
        .diagnostics
        .iter()
        .map(|d| d.render(&file))
        .collect()
}

#[test]
fn examples_parse() {
    let mut files = Vec::new();
    for dir in ["examples/m1", "examples/todo-api/src"] {
        for entry in std::fs::read_dir(root().join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "hex") {
                files.push(path);
            }
        }
    }
    assert!(files.len() >= 10, "found only {files:?}");
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let errors = errors(&path.display().to_string(), &text);
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}

enum Mode {
    /// Statements and expressions, not items: parse the block as the body
    /// of a function.
    Statements,
    /// Not meant to parse, or blocked on an open decision.
    Skip,
}

/// Spec blocks that do not parse as a file on their own, found by file
/// and the start of their first line, with the reason.
const SPECIAL: &[(&str, &str, Mode, &str)] = &[
    (
        "overview.md",
        "let fetchAll",
        Mode::Statements,
        "Shared calls at the top level",
    ),
    (
        "reference.md",
        "let port = 8080",
        Mode::Statements,
        "§4 bindings, including `let ... else`",
    ),
    (
        "reference.md",
        "let mut total = 0\nfor x in scores",
        Mode::Statements,
        "§4 mutable variables",
    ),
    (
        "reference.md",
        "let add = (a, b)",
        Mode::Statements,
        "§5 calls at the top level",
    ),
    (
        "reference.md",
        "let mut total = 0\nitems->",
        Mode::Statements,
        "§5 closures that change a variable",
    ),
    (
        "reference.md",
        "for i in 0 to 9",
        Mode::Statements,
        "§6 loops",
    ),
    (
        "reference.md",
        "type point = {x: float",
        Mode::Skip,
        "§7 mixes type declarations with statements",
    ),
    (
        "reference.md",
        "let mut labels = Map.make()",
        Mode::Statements,
        "§8 float examples",
    ),
    (
        "reference.md",
        "// Sketch for a later version",
        Mode::Skip,
        "§8 sketch of compile-time reflection, after v0.1",
    ),
    (
        "reference.md",
        "switch Task.isolate",
        Mode::Statements,
        "§11 a switch on its own",
    ),
    (
        "reference.md",
        "// Task: run things at once",
        Mode::Statements,
        "§12 Task, Shared and Channel calls at the top level",
    ),
    (
        "stdlib.md",
        "let config = Fs.readText",
        Mode::Statements,
        "§4 calls at the top level",
    ),
    (
        "reference.md",
        "@deriving(route)",
        Mode::Skip,
        "§8 attributes on constructors come with `@deriving(route)` (D109)",
    ),
    (
        "stdlib.md",
        "// api.hex",
        Mode::Skip,
        "§5 attributes on constructors come with `@deriving(route)` (D109)",
    ),
    (
        "stdlib.md",
        "// routes.hex",
        Mode::Skip,
        "§5 attributes on constructors come with `@deriving(route)` (D109)",
    ),
];

/// The `rescript` code blocks of a Markdown file.
fn code_blocks(markdown: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in markdown.lines() {
        let fence = line.trim_start().starts_with("```");
        match &mut current {
            None if fence && line.trim_start().starts_with("```rescript") => {
                current = Some(String::new())
            }
            Some(_) if fence => blocks.extend(current.take()),
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            }
            None => {}
        }
    }
    blocks
}

#[test]
fn spec_code_blocks_parse() {
    let mut used = vec![false; SPECIAL.len()];
    let mut checked = 0;
    for name in ["overview.md", "reference.md", "stdlib.md"] {
        let markdown = std::fs::read_to_string(root().join("docs/spec").join(name)).unwrap();
        for block in code_blocks(&markdown) {
            let special = SPECIAL
                .iter()
                .position(|(file, start, ..)| *file == name && block.starts_with(start));
            let text = match special.map(|i| {
                used[i] = true;
                &SPECIAL[i].2
            }) {
                Some(Mode::Skip) => continue,
                Some(Mode::Statements) => format!("let _block = () => {{\n{block}}}\n"),
                None => block.clone(),
            };
            let first = block.lines().next().unwrap_or_default();
            let errors = errors(&format!("{name} ({first})"), &text);
            assert!(errors.is_empty(), "{}", errors.join("\n"));
            checked += 1;
        }
    }
    assert!(checked >= 20, "checked only {checked} blocks");
    let unused: Vec<_> = SPECIAL
        .iter()
        .zip(used)
        .filter(|(_, used)| !used)
        .map(|((file, start, ..), _)| format!("{file}: {start}"))
        .collect();
    assert!(unused.is_empty(), "stale entries in SPECIAL: {unused:?}");
}
