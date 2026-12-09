//! The tree-sitter grammar of Hex (`editors/tree-sitter-hex`, T440) does not
//! fall behind the language, and does not break on what the language
//! rejects.
//!
//! - the generated parser is the one `grammar.js` makes (`parser.c` is
//!   committed, so editors need no tree-sitter CLI);
//! - the corpus and the highlight tests of the grammar pass, and its four
//!   queries compile;
//! - every `.hex` file of `examples/` and `lib/` that `hex-syntax` accepts
//!   parses without an `ERROR` or `MISSING` node;
//! - sources that `hex-syntax` rejects (the real files, cut short or with a
//!   bracket or a quote gone) still parse, quickly, into a tree.
//!
//! The grammar runs with the `tree-sitter` CLI, a devDependency of
//! `editors/tree-sitter-hex`, and needs Node and a C compiler. Without
//! them, or without `npm ci` there, these tests say so and stop, so a
//! machine with only Rust still passes; set `HEX_REQUIRE_TREESITTER=1` (as
//! a machine that is meant to check this should) to make that a failure.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use hex_syntax::{parse, Severity, SourceFile};

/// The CLI compiles the parser into one cache; two of them at once would
/// write the same library.
static CLI: Mutex<()> = Mutex::new(());

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn grammar_dir() -> PathBuf {
    root().join("editors/tree-sitter-hex")
}

fn cli() -> PathBuf {
    grammar_dir().join("node_modules/.bin/tree-sitter")
}

/// Whether `command` starts and succeeds. A missing program is not always
/// an error: under x86-64 emulation in Docker on arm64 it starts and exits
/// with 127.
fn runs(command: &mut Command) -> bool {
    command.output().is_ok_and(|o| o.status.success())
}

/// Why the grammar cannot be run, if it cannot.
fn unavailable() -> Option<String> {
    if !runs(Command::new("node").arg("--version")) {
        return Some("`node` is not installed".to_string());
    }
    if !cli().exists() {
        return Some("run `npm ci` in editors/tree-sitter-hex first".to_string());
    }
    if !runs(Command::new("cc").arg("--version")) {
        return Some("there is no C compiler (`cc`)".to_string());
    }
    None
}

fn skip(why: &str) -> bool {
    if std::env::var_os("HEX_REQUIRE_TREESITTER").is_some() {
        panic!("the tree-sitter grammar test cannot run: {why}");
    }
    eprintln!("tree-sitter: skipped, {why} (set HEX_REQUIRE_TREESITTER=1 to make this an error)");
    true
}

/// Runs the CLI in the grammar's folder.
fn run(args: &[&str]) -> Output {
    let _guard = CLI.lock().unwrap_or_else(|e| e.into_inner());
    Command::new(cli())
        .args(args)
        .current_dir(grammar_dir())
        .output()
        .expect("the tree-sitter CLI starts")
}

/// The text of what the CLI printed, both streams.
fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A folder of this test's own, empty.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-treesitter-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Every `.hex` file under `dir`, in order.
fn hex_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name != "target" && name != "node_modules" && !name.starts_with('.') {
                hex_files(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "hex") {
            out.push(path);
        }
    }
}

fn source_files() -> Vec<PathBuf> {
    let mut files = vec![root().join("crates/hex-syntax/tests/textmate/syntax.hex")];
    hex_files(&root().join("examples"), &mut files);
    hex_files(&root().join("lib"), &mut files);
    assert!(files.len() > 100, "found only {} files", files.len());
    files
}

/// Whether `hex-syntax` accepts `text`.
fn hex_accepts(text: &str) -> bool {
    let file = SourceFile::new("t.hex", text);
    parse(&file)
        .diagnostics
        .iter()
        .all(|d| d.severity != Severity::Error)
}

/// What `tree-sitter parse --quiet --stat` said about a list of files: how
/// many it parsed and, for each tree with an error, the file and what the
/// CLI printed after it (`Parse: 1.2 ms ...` and the first `ERROR` or
/// `MISSING` node).
struct Parses {
    total: usize,
    failed: Vec<(PathBuf, String)>,
}

/// Runs `tree-sitter parse` over `files`. Fails if the CLI does not finish
/// in `limit`, dies, or does not answer for every file.
fn parse_all(files: &[PathBuf], name: &str, limit: Duration) -> Parses {
    let dir = scratch(name);
    let list = dir.join("paths.txt");
    let paths: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    std::fs::write(&list, paths.join("\n")).unwrap();
    // Files, not pipes: the output of hundreds of broken trees is longer
    // than a pipe holds, and the CLI would wait for us to read it.
    let stdout = dir.join("stdout.txt");
    let stderr = dir.join("stderr.txt");

    let _guard = CLI.lock().unwrap_or_else(|e| e.into_inner());
    let mut child = Command::new(cli())
        .args(["parse", "--quiet", "--stat", "--paths"])
        .arg(&list)
        .current_dir(grammar_dir())
        .stdout(std::fs::File::create(&stdout).unwrap())
        .stderr(std::fs::File::create(&stderr).unwrap())
        .spawn()
        .expect("the tree-sitter CLI starts");
    let started = Instant::now();
    let status = loop {
        match child.try_wait().expect("wait for the CLI") {
            Some(status) => break status,
            None if started.elapsed() > limit => {
                let _ = child.kill();
                panic!(
                    "tree-sitter parse of {} files did not finish in {limit:?}: a source \
                     makes the grammar stall",
                    files.len()
                );
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    // It exits with 1 when a tree has an error; only a signal is a crash.
    assert!(
        status.code().is_some(),
        "tree-sitter parse was killed by a signal: {status}"
    );
    let out = format!(
        "{}{}",
        std::fs::read_to_string(&stdout).unwrap_or_default(),
        std::fs::read_to_string(&stderr).unwrap_or_default()
    );
    let _ = std::fs::remove_dir_all(&dir);

    let mut failed = Vec::new();
    let mut total = None;
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("Total parses: ") {
            total = rest.split(';').next().and_then(|n| n.trim().parse().ok());
        } else if let Some((file, rest)) = line.split_once('\t') {
            if rest.contains("Parse:") {
                failed.push((PathBuf::from(file.trim()), rest.to_string()));
            }
        }
    }
    let total = total.unwrap_or_else(|| panic!("no summary from tree-sitter parse:\n{out}"));
    assert_eq!(
        total,
        files.len(),
        "tree-sitter parse answered for {total} of {} files:\n{out}",
        files.len()
    );
    Parses { total, failed }
}

#[test]
fn the_committed_parser_is_what_the_grammar_generates() {
    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let out = scratch("generate");
    let output = run(&["generate", "--abi", "14", "-o", out.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "tree-sitter generate failed:\n{}",
        text(&output)
    );
    let mut stale = Vec::new();
    for file in [
        "parser.c",
        "grammar.json",
        "node-types.json",
        "tree_sitter/parser.h",
        "tree_sitter/array.h",
        "tree_sitter/alloc.h",
    ] {
        let committed = std::fs::read(grammar_dir().join("src").join(file));
        let generated = std::fs::read(out.join(file)).expect("generated file");
        if committed.ok().as_deref() != Some(generated.as_slice()) {
            stale.push(file);
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    assert!(
        stale.is_empty(),
        "editors/tree-sitter-hex/src is out of date: {stale:?}; run `npm run generate` there \
         and commit the result"
    );
}

#[test]
fn the_corpus_and_the_highlight_tests_pass() {
    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let output = run(&["test"]);
    assert!(
        output.status.success(),
        "tree-sitter test failed:\n{}",
        text(&output)
    );
}

#[test]
fn the_four_queries_compile() {
    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let sample = root().join("examples/m1/shapes.hex");
    for query in ["highlights", "injections", "locals", "indents"] {
        let path = grammar_dir().join(format!("queries/{query}.scm"));
        let output = run(&["query", path.to_str().unwrap(), sample.to_str().unwrap()]);
        assert!(
            output.status.success(),
            "queries/{query}.scm does not compile:\n{}",
            text(&output)
        );
    }
}

#[test]
fn every_source_file_parses_without_an_error_node() {
    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    for file in source_files() {
        let name = file
            .strip_prefix(root())
            .unwrap_or(&file)
            .display()
            .to_string();
        // A file `hex-syntax` rejects (an example of an error, or a stdlib
        // template with `#float` markers) is not Hex, so there is nothing
        // to expect of the grammar.
        if hex_accepts(&std::fs::read_to_string(&file).unwrap()) {
            files.push(file);
        } else {
            skipped.push(name);
        }
    }
    let parsed = parse_all(&files, "parse", Duration::from_secs(120));
    let problems: Vec<String> = parsed
        .failed
        .iter()
        .map(|(file, result)| {
            let name = file
                .strip_prefix(root())
                .unwrap_or(file)
                .display()
                .to_string();
            let at = result.split("Parse:").nth(1).unwrap_or(result);
            format!("{name}:{}", at.trim())
        })
        .collect();
    eprintln!(
        "tree-sitter: parsed {} files; {} that hex-syntax rejects were left out: {skipped:?}",
        files.len(),
        skipped.len()
    );
    assert!(
        files.len() > 100,
        "only {} files could be parsed; the rest: {skipped:?}",
        files.len()
    );
    assert!(
        problems.is_empty(),
        "the grammar has fallen behind the language; these have an error node:\n{}",
        problems.join("\n")
    );
}

/// The variants of one source that a reader of half-written code meets:
/// cut short, a closing bracket gone, a quote added, an arrow gone.
fn broken_variants(text: &str) -> Vec<String> {
    let mut variants = Vec::new();
    let cut = |at: usize| {
        let mut at = at.min(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        text[..at].to_string()
    };
    variants.push(cut(text.len() / 3));
    variants.push(cut(text.len() * 2 / 3));
    for (needle, replacement) in [("}", ""), (")", ""), ("]", ""), ("=>", "="), ("{", "")] {
        // The middle one of its kind, so the damage is inside a body.
        let at: Vec<usize> = text.match_indices(needle).map(|(i, _)| i).collect();
        if let Some(&i) = at.get(at.len() / 2) {
            let mut s = text.to_string();
            s.replace_range(i..i + needle.len(), replacement);
            variants.push(s);
        }
    }
    if let Some(i) = text.find('\n') {
        let mut s = text.to_string();
        s.insert(i, '"');
        variants.push(s);
        let mut s = text.to_string();
        s.insert(i, '`');
        variants.push(s);
    }
    variants
}

#[test]
fn sources_the_parser_rejects_do_not_jam_the_grammar() {
    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let dir = scratch("broken");
    let mut files = Vec::new();
    for (n, source) in source_files().iter().enumerate() {
        let text = std::fs::read_to_string(source).unwrap();
        // The shorter files, so that many kinds of damage are tried quickly.
        if text.len() > 30_000 {
            continue;
        }
        for (k, variant) in broken_variants(&text).into_iter().enumerate() {
            if hex_accepts(&variant) {
                continue;
            }
            let path = dir.join(format!("v{n}-{k}.hex"));
            std::fs::write(&path, variant).unwrap();
            files.push(path);
        }
    }
    assert!(
        files.len() > 100,
        "only {} rejected variants were made",
        files.len()
    );
    // Each must come back with a tree, in the CLI's own time and ours.
    let started = Instant::now();
    let parsed = parse_all(&files, "broken-run", Duration::from_secs(180));
    eprintln!(
        "tree-sitter: {} rejected sources parsed in {:?}; {} of them have an error node",
        parsed.total,
        started.elapsed(),
        parsed.failed.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every reserved word of reference section 1 is a keyword of the grammar,
/// not a name: a word new to the language and used nowhere yet is caught
/// here, as in the TextMate grammar's test.
#[test]
fn every_reserved_word_is_a_keyword_of_the_grammar() {
    let reference = std::fs::read_to_string(root().join("docs/spec/reference.md")).unwrap();
    let block = reference
        .split("Reserved keywords:")
        .nth(1)
        .and_then(|rest| rest.split("```").nth(1))
        .expect("the reserved keywords of section 1");
    let words: Vec<&str> = block.split_whitespace().collect();
    assert!(words.len() >= 28, "found only {words:?}");
    let grammar = std::fs::read_to_string(grammar_dir().join("src/grammar.json"))
        .expect("the committed src/grammar.json");
    let missing: Vec<&&str> = words
        .iter()
        .filter(|word| !grammar.contains(&format!("\"value\": \"{word}\"")))
        .collect();
    assert!(
        missing.is_empty(),
        "reference section 1 reserves these, which the tree-sitter grammar does not know: \
         {missing:?}"
    );
}
