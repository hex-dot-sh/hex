//! The TextMate grammar of the editor extension
//! (`editors/vscode/syntaxes/hex.tmLanguage.json`, T438) does not fall
//! behind the language: every `.hex` file of `examples/` and `lib/`, and
//! a fixture with every token of reference section 1, is tokenized by the
//! grammar and compared with the lexer, byte by byte, for keywords,
//! strings, chars, numbers and comments.
//!
//! The grammar runs in Node, with the tokenizer and the regex engine VS
//! Code itself uses (`vscode-textmate`, `vscode-oniguruma`), through
//! `editors/vscode/test/tokenize.mjs`. Without Node or without
//! `npm install` in `editors/vscode` the tests say so and stop, so a
//! machine with only Rust still passes; set `HEX_REQUIRE_TEXTMATE=1`
//! (as a machine that is meant to check this should) to make that a
//! failure instead.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_syntax::{lex, SourceFile, TokenKind};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What a byte of the source is, as far as this test tells. The lexer and
/// the grammar must agree on every byte that is not whitespace.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Other,
    Keyword,
    String,
    Char,
    Number,
    Comment,
}

/// The class of every byte of `text` by the lexer.
fn lexer_classes(text: &str) -> Option<Vec<Class>> {
    let file = SourceFile::new("t.hex", text);
    let lexed = lex(&file);
    if !lexed.diagnostics.is_empty() {
        return None;
    }
    let mut classes = vec![Class::Other; text.len()];
    let mut paint = |start: u32, end: u32, class: Class| {
        for c in &mut classes[start as usize..end as usize] {
            *c = class;
        }
    };
    for comment in &lexed.comments {
        paint(comment.span.start, comment.span.end, Class::Comment);
    }
    for token in &lexed.tokens {
        let (start, end) = (token.span.start, token.span.end);
        match token.kind {
            TokenKind::String | TokenKind::Template => paint(start, end, Class::String),
            // `${` and `}` belong to the interpolation, not to the string.
            TokenKind::TemplateHead => paint(start, end - 2, Class::String),
            TokenKind::TemplateMiddle => paint(start + 1, end - 2, Class::String),
            TokenKind::TemplateTail => paint(start + 1, end, Class::String),
            TokenKind::Char => paint(start, end, Class::Char),
            TokenKind::Int(_) | TokenKind::Float(_) => paint(start, end, Class::Number),
            kind if is_keyword(kind) => paint(start, end, Class::Keyword),
            _ => {}
        }
    }
    Some(classes)
}

fn is_keyword(kind: TokenKind) -> bool {
    use TokenKind::*;
    matches!(
        kind,
        And | As
            | Break
            | Catch
            | Continue
            | Derive
            | Downto
            | Else
            | False
            | For
            | If
            | Impl
            | In
            | Include
            | Let
            | Module
            | Mut
            | Opaque
            | Open
            | Pub
            | Rec
            | Return
            | SelfValue
            | Switch
            | Try
            | To
            | Trait
            | True
            | Type
            | Where
            | While
    )
}

/// One token of the grammar: bytes `start..end` and its scopes.
struct Scoped {
    start: usize,
    end: usize,
    scopes: Vec<String>,
}

/// The class a grammar's token gets. Inside `${ }` only what is inside
/// counts: the template's own scope stays on the stack below it.
fn grammar_class(scopes: &[String]) -> Class {
    let inner = match scopes.iter().rposition(|s| s == "meta.interpolation.hex") {
        Some(at) => &scopes[at + 1..],
        None => scopes,
    };
    let mut class = Class::Other;
    for scope in inner {
        let s = scope.as_str();
        let found = if s.starts_with("comment.") {
            Class::Comment
        } else if s.starts_with("string.quoted.single") {
            Class::Char
        } else if s.starts_with("string.") {
            Class::String
        } else if s.starts_with("constant.numeric") {
            Class::Number
        } else if s.starts_with("keyword.control")
            || s.starts_with("keyword.other")
            || s.starts_with("constant.language")
            || s.starts_with("variable.language")
        {
            Class::Keyword
        } else {
            continue;
        };
        class = found;
        break;
    }
    class
}

/// Whether `command` starts and succeeds. A missing program is not always
/// an error: under x86-64 emulation in Docker on arm64 it starts and exits
/// with 127.
fn runs(command: &mut Command) -> bool {
    command.output().is_ok_and(|o| o.status.success())
}

/// Why the grammar cannot be run, if it cannot.
fn unavailable() -> Option<String> {
    let vscode = root().join("editors/vscode");
    if !runs(Command::new("node").arg("--version")) {
        return Some("`node` is not installed".to_string());
    }
    if !vscode.join("node_modules/vscode-textmate").exists() {
        return Some("run `npm install` in editors/vscode first".to_string());
    }
    None
}

/// Runs the grammar over `files`; the result is keyed by file.
fn tokenize(files: &[PathBuf]) -> BTreeMap<PathBuf, Vec<Scoped>> {
    let output = Command::new("node")
        .arg(root().join("editors/vscode/test/tokenize.mjs"))
        .args(files)
        .output()
        .expect("node starts");
    assert!(
        output.status.success(),
        "tokenize.mjs failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("UTF-8 output");
    let mut result: BTreeMap<PathBuf, Vec<Scoped>> = BTreeMap::new();
    let mut current: Option<PathBuf> = None;
    for line in text.lines() {
        if let Some(file) = line.strip_prefix("FILE\t") {
            let file = PathBuf::from(file);
            result.insert(file.clone(), Vec::new());
            current = Some(file);
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let (Some(start), Some(end), scopes) = (parts.next(), parts.next(), parts.next()) else {
            panic!("bad line from tokenize.mjs: {line:?}");
        };
        result
            .get_mut(current.as_ref().expect("FILE line first"))
            .unwrap()
            .push(Scoped {
                start: start.parse().unwrap(),
                end: end.parse().unwrap(),
                scopes: scopes
                    .unwrap_or_default()
                    .split_whitespace()
                    .map(str::to_string)
                    .collect(),
            });
    }
    result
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
            // Build output and dependencies are not source.
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name != "target" && name != "node_modules" && !name.starts_with('.') {
                hex_files(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "hex") {
            out.push(path);
        }
    }
}

/// Where `offset` is, for a message: `line:column`, 1-based.
fn position(text: &str, offset: usize) -> String {
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    format!("{line}:{col}")
}

fn skip(why: &str) -> bool {
    if std::env::var_os("HEX_REQUIRE_TEXTMATE").is_some() {
        panic!("the TextMate grammar test cannot run: {why}");
    }
    eprintln!("textmate: skipped, {why} (set HEX_REQUIRE_TEXTMATE=1 to make this an error)");
    true
}

#[test]
fn grammar_agrees_with_the_lexer_on_every_source_file() {
    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let mut files = vec![root().join("crates/hex-syntax/tests/textmate/syntax.hex")];
    hex_files(&root().join("examples"), &mut files);
    hex_files(&root().join("lib"), &mut files);
    assert!(files.len() > 100, "found only {} files", files.len());

    let scoped = tokenize(&files);
    let mut problems = Vec::new();
    let mut compared = 0;
    let mut skipped = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        let name = file
            .strip_prefix(root())
            .unwrap_or(file)
            .display()
            .to_string();
        // A file the lexer rejects (an example of an error) may be coloured
        // any way; there is nothing to compare with.
        let Some(expected) = lexer_classes(&text) else {
            skipped.push(name);
            continue;
        };
        compared += 1;
        let mut actual = vec![Class::Other; text.len()];
        for token in &scoped[file] {
            let class = grammar_class(&token.scopes);
            for c in &mut actual[token.start..token.end] {
                *c = class;
            }
        }
        // The first byte of each run that differs, whitespace aside.
        let mut shown = 0;
        let mut i = 0;
        while i < text.len() {
            let ws = text.as_bytes()[i].is_ascii_whitespace();
            if ws || expected[i] == actual[i] {
                i += 1;
                continue;
            }
            let mut end = i;
            while end < text.len()
                && !text.as_bytes()[end].is_ascii_whitespace()
                && expected[end] == expected[i]
                && actual[end] == actual[i]
            {
                end += 1;
            }
            // Always a char boundary: classes change at token edges.
            let end = (i..=end.min(text.len()))
                .rev()
                .find(|&e| text.is_char_boundary(e))
                .unwrap_or(i);
            problems.push(format!(
                "{name}:{}: the lexer says {:?}, the grammar {:?}: {:?}",
                position(&text, i),
                expected[i],
                actual[i],
                &text[i..end.max(i + 1).min(text.len())]
            ));
            shown += 1;
            if shown == 5 {
                break;
            }
            i = end.max(i + 1);
        }
    }
    eprintln!(
        "textmate: compared {compared} files; {} the lexer rejects were left out: {skipped:?}",
        skipped.len()
    );
    assert!(
        compared > 100,
        "only {compared} files could be compared; the rest: {skipped:?}"
    );
    assert!(
        problems.is_empty(),
        "the grammar has fallen behind the lexer:\n{}",
        problems.join("\n")
    );
}

/// The fixture is the one file whose scopes are pinned, every token of
/// reference section 1 at once.
#[test]
fn scopes_of_the_fixture() {
    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let file = root().join("crates/hex-syntax/tests/textmate/syntax.hex");
    let text = std::fs::read_to_string(&file).unwrap();
    let scoped = tokenize(std::slice::from_ref(&file));
    let mut out = String::new();
    for token in &scoped[&file] {
        // Names, punctuation and the like have no scope of their own and
        // would only make the snapshot long.
        if token.scopes.is_empty() {
            continue;
        }
        let shown = text[token.start..token.end].replace('\n', "\\n");
        out.push_str(&format!(
            "{:<7} {:<44} {}\n",
            position(&text, token.start),
            format!("{shown:?}"),
            token.scopes.join(" ")
        ));
    }
    insta::assert_snapshot!("scopes", out);
}

/// The fixture itself must lex cleanly, or the comparison above would
/// silently leave it out.
#[test]
fn the_fixture_has_no_lexer_errors() {
    let file = root().join("crates/hex-syntax/tests/textmate/syntax.hex");
    let text = std::fs::read_to_string(file).unwrap();
    assert!(
        lexer_classes(&text).is_some(),
        "the fixture has lexer errors"
    );
}

/// Every reserved word of reference section 1 is a keyword for the lexer
/// and for the grammar. The files above only catch the words they use; this
/// catches a word that is new to the language and not used anywhere yet.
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
    for word in &words {
        assert!(
            TokenKind::keyword(word).is_some(),
            "reference section 1 reserves `{word}`, which the lexer does not know"
        );
    }

    if let Some(why) = unavailable() {
        skip(&why);
        return;
    }
    let file = std::env::temp_dir().join(format!("hex-keywords-{}.hex", std::process::id()));
    std::fs::write(&file, words.join("\n")).unwrap();
    let scoped = tokenize(std::slice::from_ref(&file));
    std::fs::remove_file(&file).unwrap();
    let tokens = &scoped[&file];
    for (i, word) in words.iter().enumerate() {
        let class = tokens
            .get(i)
            .map(|t| grammar_class(&t.scopes))
            .unwrap_or(Class::Other);
        assert_eq!(
            class,
            Class::Keyword,
            "the grammar does not know the keyword `{word}`"
        );
    }
}
