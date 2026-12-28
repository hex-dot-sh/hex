//! `Markdown.toHtml` (DOC4, stdlib §6, D192, D212): the HTML of a document
//! is what CommonMark's and GFM's reference renderers write, with the
//! additions of the spec; raw HTML and dangerous destinations are made
//! safe unless `~allowHtml=true`.
//!
//! The conformance test reads the examples of the `pulldown-cmark` crate
//! that the workspace already has in the cargo registry (found with `cargo
//! metadata`; nothing is downloaded and no example is copied into the
//! repository), runs them all through one Hex program, and compares the
//! HTML with the expected one after [`normalize`]. What does not match is
//! listed one by one, with the reason, in `markdown_html.mismatches`.
//!
//! Every program runs with `HEX_LEAK_CHECK=1`. As in `e2e.rs`, the suite
//! runs twice: with Cranelift, and again with `HEX_E2E_RELEASE=1` (LLVM).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it, once for all tests.
fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

/// A fresh directory for one test.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-mdhtml-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whether this run builds with `--release` (T94).
fn release() -> bool {
    std::env::var_os("HEX_E2E_RELEASE").is_some()
}

#[test]
#[cfg(feature = "llvm")]
fn every_test_passes_with_release_builds() {
    // The suite again, in a second run of this test binary, with every
    // program built with `--release` (LLVM, D60).
    if release() {
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .env("HEX_E2E_RELEASE", "1")
        .args(["--skip", "every_test_passes_with_release_builds"])
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
}

fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// What happened to a program.
struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

/// Builds the program `source` (with `--release` in the release run) and
/// runs it with `args`, under the leak check.
fn run(name: &str, source: &str, args: &[&str]) -> Run {
    runtime();
    let dir = workdir(name);
    let file = dir.join(format!("{name}.hex"));
    std::fs::write(&file, source).unwrap();
    let mut build = Command::new(env!("CARGO_BIN_EXE_hex"));
    build.arg("build");
    if release() {
        build.arg("--release");
    }
    let built = build
        .arg(&file)
        .current_dir(&dir)
        .output()
        .expect("hex runs");
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "hex build failed:\n{stderr}");
    let output = Command::new(dir.join(name))
        .args(args)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .expect("the program runs");
    let (stdout, stderr) = text(&output);
    let _ = std::fs::remove_dir_all(&dir);
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

/// The HTML of each text in `texts`, as `Markdown.toHtml` writes it,
/// with `allow` as `~allowHtml`. One program runs them all.
fn html_of(name: &str, texts: &[String], allow: bool) -> Vec<String> {
    let dir = workdir(&format!("{name}-cases"));
    for (i, t) in texts.iter().enumerate() {
        std::fs::write(dir.join(format!("{i}.md")), t).unwrap();
    }
    let flag = if allow { "true" } else { "false" };
    let source = format!(
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {{
  let dir = args->Array.unsafeGet(0)
  let n = Int.parse(args->Array.unsafeGet(1))->Option.getOr(0)
  for i in 0 to n - 1 {{
    let text = try Fs.readText(`${{dir}}/${{i}}.md`)
    let page = Markdown.toHtml(Markdown.parse(text), ~allowHtml={flag})
    try Fs.writeText(`${{dir}}/${{i}}.out`, Html.toString(page))
  }}
  Ok()
}}
"#
    );
    let path = dir.to_string_lossy().into_owned();
    let count = texts.len().to_string();
    let run = run(name, &source, &[&path, &count]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stderr, "");
    let out = (0..texts.len())
        .map(|i| std::fs::read_to_string(dir.join(format!("{i}.out"))).unwrap())
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    out
}

// ---------------------------------------------------------------------
// Normalizing HTML

/// The elements around which a line break means nothing.
const BLOCKS: &[&str] = &[
    "p",
    "ul",
    "ol",
    "li",
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "pre",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "hr",
    "div",
    "section",
    "dl",
    "dt",
    "dd",
];

#[derive(Clone)]
enum Token {
    Text(String),
    /// Comments, declarations and the like, as written.
    Other(String),
    Tag {
        name: String,
        close: bool,
        attrs: Vec<(String, Option<String>)>,
    },
}

/// A tag at the start of `s` (which starts with `<`): its token and its
/// length, or nothing when it is not a tag.
fn read_tag(s: &str) -> Option<(Token, usize)> {
    for (open, end) in [("<!--", "-->"), ("<?", "?>"), ("<![CDATA[", "]]>")] {
        if let Some(rest) = s.strip_prefix(open) {
            let len = rest.find(end).map(|i| i + open.len() + end.len())?;
            return Some((Token::Other(s[..len].to_string()), len));
        }
    }
    if s.starts_with("<!") && s[2..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        let len = s.find('>')? + 1;
        return Some((Token::Other(s[..len].to_string()), len));
    }
    let b = s.as_bytes();
    let mut i = 1;
    let close = b.get(1) == Some(&b'/');
    if close {
        i += 1;
    }
    if !b.get(i).is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let start = i;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-') {
        i += 1;
    }
    let name = s[start..i].to_ascii_lowercase();
    let mut attrs = Vec::new();
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        match b.get(i)? {
            b'>' => {
                i += 1;
                break;
            }
            b'/' => i += 1,
            _ => {
                let from = i;
                while i < b.len()
                    && !b[i].is_ascii_whitespace()
                    && !matches!(b[i], b'=' | b'>' | b'/')
                {
                    i += 1;
                }
                let key = s[from..i].to_ascii_lowercase();
                while i < b.len() && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                let mut value = None;
                if b.get(i) == Some(&b'=') {
                    i += 1;
                    while i < b.len() && b[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    let q = *b.get(i)?;
                    if q == b'"' || q == b'\'' {
                        let from = i + 1;
                        let len = s[from..].find(q as char)?;
                        value = Some(s[from..from + len].to_string());
                        i = from + len + 1;
                    } else {
                        let from = i;
                        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                            i += 1;
                        }
                        value = Some(s[from..i].to_string());
                    }
                }
                if key.is_empty() {
                    return None;
                }
                attrs.push((key, value));
            }
        }
    }
    Some((Token::Tag { name, close, attrs }, i))
}

fn tokens(html: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rest = html;
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            if let Some((token, len)) = read_tag(rest) {
                if !text.is_empty() {
                    out.push(Token::Text(std::mem::take(&mut text)));
                }
                out.push(token);
                rest = &rest[len..];
                continue;
            }
        }
        text.push(c);
        rest = &rest[c.len_utf8()..];
    }
    if !text.is_empty() {
        out.push(Token::Text(text));
    }
    out
}

/// What makes the two renderers' output the same, apart from what the spec
/// of `Markdown.toHtml` says differs:
///
/// - tags are written alike: lower case names, attributes sorted, no `/`
///   before `>`, and an attribute with an empty value is written bare
///   (`disabled=""` is `disabled`);
/// - `"` and `'` are written as characters, not as `&quot;`, `&#39;` or
///   `&#x27;` (the renderers disagree about which they escape);
/// - a line break next to a block element's tag means nothing, and after
///   an `<input>` any white space is one space (the reference writes a
///   line break, GitHub a space);
/// - the `id` of a heading is dropped: the reference renderers write none,
///   and the spec of `Markdown.toHtml` adds it;
/// - a table cell's alignment is `align="center"`, as the spec says, not
///   `style="text-align: center"`, which pulldown-cmark writes.
fn normalize(html: &str) -> String {
    normalize_tokens(&tokens(html))
}

fn normalize_tokens(toks: &[Token]) -> String {
    let is_block = |t: Option<&Token>| match t {
        Some(Token::Tag { name, .. }) => BLOCKS.contains(&name.as_str()),
        _ => false,
    };
    let after_input = |t: Option<&Token>| match t {
        Some(Token::Tag { name, close, .. }) => name == "input" && !close,
        _ => false,
    };
    let chars = |s: &str| {
        s.replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&#x27;", "'")
    };
    let mut out = String::new();
    for (i, t) in toks.iter().enumerate() {
        let prev = if i > 0 { toks.get(i - 1) } else { None };
        let next = toks.get(i + 1);
        match t {
            Token::Text(s) => {
                let mut s = chars(s);
                if is_block(prev) {
                    s = s.trim_start_matches('\n').to_string();
                }
                if is_block(next) {
                    s = s.trim_end_matches('\n').to_string();
                }
                if after_input(prev) && s.starts_with(|c: char| c.is_whitespace()) {
                    s = format!(" {}", s.trim_start());
                }
                out.push_str(&s);
            }
            Token::Other(s) => out.push_str(s),
            Token::Tag { name, close, attrs } => {
                out.push('<');
                if *close {
                    out.push('/');
                }
                out.push_str(name);
                let mut attrs: Vec<(String, Option<String>)> = attrs
                    .iter()
                    .filter(|(k, _)| !(k == "id" && name.len() == 2 && name.starts_with('h')))
                    .map(|(k, v)| match (name.as_str(), k.as_str(), v) {
                        ("th" | "td", "style", Some(v)) if v.starts_with("text-align: ") => (
                            "align".to_string(),
                            Some(v["text-align: ".len()..].to_string()),
                        ),
                        _ => (k.clone(), v.clone().filter(|v| !v.is_empty())),
                    })
                    .collect();
                attrs.sort();
                for (k, v) in attrs {
                    out.push(' ');
                    out.push_str(&k);
                    if let Some(v) = v {
                        out.push_str(&format!("=\"{}\"", chars(&v)));
                    }
                }
                out.push('>');
            }
        }
    }
    out
}

// ---------------------------------------------------------------------
// Footnotes

/// The part of an attribute of a tag token, if it is one.
fn attr_of<'a>(t: &'a Token, key: &str) -> Option<&'a str> {
    match t {
        Token::Tag { attrs, .. } => attrs
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_deref()),
        _ => None,
    }
}

fn is_tag(t: &Token, name: &str, close: bool) -> bool {
    matches!(t, Token::Tag { name: n, close: c, .. } if n == name && *c == close)
}

/// The index of the tag that closes the one at `at` (the same element
/// name, counting nesting), or the end.
fn matching_close(toks: &[Token], at: usize) -> usize {
    let name = match &toks[at] {
        Token::Tag { name, .. } => name.clone(),
        _ => unreachable!("a tag"),
    };
    let mut depth = 0;
    for (i, t) in toks.iter().enumerate().skip(at) {
        if is_tag(t, &name, false) {
            depth += 1;
        } else if is_tag(t, &name, true) {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
    }
    toks.len()
}

/// `toks` with each footnote reference written as the text `{^label}`:
/// `reference` is the class of the `<sup>` around it and `prefix` what
/// its `href` starts with before the label.
fn mark_references(toks: &[Token], reference: &str, prefix: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if is_tag(&toks[i], "sup", false)
            && attr_of(&toks[i], "class") == Some(reference)
            && toks.get(i + 1).is_some_and(|t| is_tag(t, "a", false))
        {
            let label = attr_of(&toks[i + 1], "href")
                .and_then(|h| h.strip_prefix(prefix))
                .unwrap_or("?");
            out.push(Token::Text(format!("{{^{label}}}")));
            i = matching_close(toks, i) + 1;
        } else {
            out.push(toks[i].clone());
            i += 1;
        }
    }
    out
}

/// `toks` with the text tokens that follow each other made one.
fn coalesced(toks: Vec<Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    for t in toks {
        match (out.last_mut(), t) {
            (Some(Token::Text(a)), Token::Text(b)) => a.push_str(&b),
            (_, t) => out.push(t),
        }
    }
    out
}

/// A document's footnotes apart from its text: what is left of the
/// document, and the blocks of each footnote by label.
struct Notes {
    main: Vec<Token>,
    defs: BTreeMap<String, Vec<Token>>,
}

/// pulldown-cmark writes each definition where it stands, as
/// `<div class="footnote-definition" id="label"><sup ...>1</sup>...</div>`.
fn pulldown_notes(toks: &[Token]) -> Notes {
    let mut main = Vec::new();
    let mut defs = BTreeMap::new();
    let mut i = 0;
    while i < toks.len() {
        if is_tag(&toks[i], "div", false)
            && attr_of(&toks[i], "class") == Some("footnote-definition")
        {
            let end = matching_close(toks, i);
            let mut body = &toks[i + 1..end];
            if body.first().is_some_and(|t| is_tag(t, "sup", false)) {
                body = &body[3.min(body.len())..];
            }
            let label = attr_of(&toks[i], "id").unwrap_or("?").to_string();
            let body = mark_references(body, "footnote-reference", "#");
            defs.insert(label, coalesced(body));
            i = end + 1;
        } else {
            main.push(toks[i].clone());
            i += 1;
        }
    }
    Notes {
        main: coalesced(mark_references(&main, "footnote-reference", "#")),
        defs,
    }
}

/// `body` without the links back that `Markdown.toHtml` adds at the end of
/// a footnote (and the paragraph that holds only them).
fn without_backrefs(body: &[Token]) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    while i < body.len() {
        let backref =
            is_tag(&body[i], "a", false) && attr_of(&body[i], "class") == Some("footnote-backref");
        if backref {
            if let Some(Token::Text(last)) = out.last_mut() {
                if last.ends_with(' ') {
                    last.pop();
                }
            }
            i = matching_close(body, i) + 1;
        } else {
            out.push(body[i].clone());
            i += 1;
        }
    }
    let mut kept = Vec::new();
    let mut j = 0;
    while j < out.len() {
        if is_tag(&out[j], "p", false) && out.get(j + 1).is_some_and(|t| is_tag(t, "p", true)) {
            j += 2;
        } else {
            kept.push(out[j].clone());
            j += 1;
        }
    }
    kept
}

/// `Markdown.toHtml` writes the footnotes in one
/// `<section class="footnotes">`, an `<li id="fn-label">` for each.
fn our_notes(toks: &[Token]) -> Notes {
    let mut main = Vec::new();
    let mut defs = BTreeMap::new();
    let mut i = 0;
    while i < toks.len() {
        if is_tag(&toks[i], "section", false) && attr_of(&toks[i], "class") == Some("footnotes") {
            let end = matching_close(toks, i);
            let mut j = i + 1;
            while j < end {
                let id = attr_of(&toks[j], "id").and_then(|id| id.strip_prefix("fn-"));
                if let (true, Some(label)) = (is_tag(&toks[j], "li", false), id) {
                    let close = matching_close(toks, j);
                    let body = without_backrefs(&toks[j + 1..close]);
                    let body = mark_references(&body, "footnote-ref", "#fn-");
                    defs.insert(label.to_string(), coalesced(body));
                    j = close + 1;
                } else {
                    j += 1;
                }
            }
            i = end + 1;
        } else {
            main.push(toks[i].clone());
            i += 1;
        }
    }
    Notes {
        main: coalesced(mark_references(&main, "footnote-ref", "#fn-")),
        defs,
    }
}

/// What differs between the pulldown-cmark HTML of a document with
/// footnotes and `Markdown.toHtml`'s, apart from the shape of the
/// footnotes (the spec writes them as GitHub does: a `<section>` after the
/// document, numbered by the first reference, with links back): the text
/// of the document with each reference as `{^label}`, and the blocks of
/// each footnote that is referred to. Nothing when they agree.
fn footnote_difference(expected: &str, ours: &str) -> Option<String> {
    let want = pulldown_notes(&tokens(expected));
    let got = our_notes(&tokens(ours));
    let want_main = normalize_tokens(&want.main).trim_matches('\n').to_string();
    let got_main = normalize_tokens(&got.main).trim_matches('\n').to_string();
    let mut problems = Vec::new();
    if want_main != got_main {
        problems.push(format!("text:\n{want_main}\n--- ours\n{got_main}"));
    }
    for (label, blocks) in &got.defs {
        let ours = normalize_tokens(blocks).trim_matches('\n').to_string();
        match want.defs.get(label) {
            Some(b) => {
                let expected = normalize_tokens(b).trim_matches('\n').to_string();
                if expected != ours {
                    problems.push(format!("footnote {label}:\n{expected}\n--- ours\n{ours}"));
                }
            }
            None => problems.push(format!("footnote {label} is not in the expected HTML")),
        }
    }
    for label in want.defs.keys() {
        if !got.defs.contains_key(label) && want_main.contains(&format!("{{^{label}}}")) {
            problems.push(format!("footnote {label} is referred to but not written"));
        }
    }
    if problems.is_empty() {
        None
    } else {
        Some(problems.join("\n"))
    }
}

// ---------------------------------------------------------------------
// The examples of pulldown-cmark

/// One example: `(file, number)` is its name, `original` the Markdown and
/// `expected` the HTML.
struct Example {
    suite: String,
    number: usize,
    original: String,
    expected: String,
}

/// The `tests/suite` folder of the `pulldown-cmark` crate in the cargo
/// registry: the version in `Cargo.lock` under `$CARGO_HOME/registry/src`,
/// or else where `cargo metadata` says it is. The registry is looked at
/// first because `cargo metadata --offline` needs the manifests of every
/// platform's packages, which a registry filled by a Linux build (the
/// Docker check) does not have.
fn suite_dir() -> PathBuf {
    if let Some(dir) = suite_dir_in_registry() {
        return dir;
    }
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--offline"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "cargo metadata failed:\n{}",
        text(&output).1
    );
    let meta: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let manifest = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "pulldown-cmark")
        .expect("pulldown-cmark is in the workspace")["manifest_path"]
        .as_str()
        .unwrap()
        .to_string();
    let dir = Path::new(&manifest).parent().unwrap().join("tests/suite");
    assert!(
        dir.is_dir(),
        "the sources of pulldown-cmark have no tests/suite folder ({}); nothing is downloaded",
        dir.display()
    );
    dir
}

/// `pulldown-cmark-<version>/tests/suite` in a source folder of the cargo
/// registry, with the version that `Cargo.lock` locks.
fn suite_dir_in_registry() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).ok()?;
    let at = lock.find("name = \"pulldown-cmark\"\nversion = \"")?;
    let rest = &lock[at + "name = \"pulldown-cmark\"\nversion = \"".len()..];
    let version = &rest[..rest.find('"')?];
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")))?;
    std::fs::read_dir(home.join("registry/src"))
        .ok()?
        .flatten()
        .map(|index| {
            index
                .path()
                .join(format!("pulldown-cmark-{version}/tests/suite"))
        })
        .find(|dir| dir.is_dir())
}

/// The text of the raw string literal that follows `marker` in `src`
/// (`r##"..."##`).
fn raw_string<'a>(src: &'a str, marker: &str) -> Option<&'a str> {
    let at = src.find(marker)? + marker.len();
    let rest = &src[at..];
    let open = rest.find("r##\"")? + 4;
    let body = &rest[open..];
    let close = body.find("\"##")?;
    Some(&body[..close])
}

/// The examples of one generated suite file that run with the default
/// options (every flag of `test_markdown_html` false).
fn examples_of(dir: &Path, suite: &str) -> Vec<Example> {
    let src = std::fs::read_to_string(dir.join(format!("{suite}.rs"))).unwrap();
    let mut out = Vec::new();
    for chunk in src.split("#[test]\nfn ").skip(1) {
        let name = &chunk[..chunk.find('(').unwrap()];
        let number: usize = name.rsplit('_').next().unwrap().parse().unwrap();
        let call = &chunk[chunk.find("test_markdown_html(").unwrap()..];
        let flags: Vec<&str> = call["test_markdown_html(".len()..call.find(");").unwrap()]
            .split(',')
            .map(str::trim)
            .skip(2)
            .collect();
        if flags.iter().any(|f| *f != "false") {
            continue;
        }
        out.push(Example {
            suite: suite.to_string(),
            number,
            original: raw_string(chunk, "let original =").unwrap().to_string(),
            expected: raw_string(chunk, "let expected =").unwrap().to_string(),
        });
    }
    out
}

/// The files of the suite that `Markdown` aims to match: the CommonMark
/// spec, and what the GFM extensions that `Markdown` reads have.
const SUITES: &[&str] = &[
    "spec",
    "gfm_table",
    "gfm_strikethrough",
    "gfm_tasklist",
    "footnotes",
];

/// The mismatches that are known, with the reason: `suite number | reason`.
fn known_mismatches() -> BTreeMap<String, String> {
    let list = include_str!("markdown_html.mismatches");
    let mut out = BTreeMap::new();
    for line in list.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, reason) = line.split_once('|').expect("`suite number | reason`");
        let previous = out.insert(key.trim().to_string(), reason.trim().to_string());
        assert!(previous.is_none(), "{key} is listed twice");
    }
    out
}

#[test]
fn markdown_html_matches_commonmark_and_gfm() {
    // DOC4: every example of the CommonMark spec (652), and the tables,
    // strikethrough, task list and footnote examples of GFM, through one
    // program; what does not match is listed, with why, in
    // `markdown_html.mismatches`, and a listed example that matches fails
    // the test as much as a new mismatch does.
    let dir = suite_dir();
    let mut examples = Vec::new();
    for suite in SUITES {
        examples.extend(examples_of(&dir, suite));
    }
    assert!(examples.len() > 690, "{} examples", examples.len());
    let originals: Vec<String> = examples.iter().map(|e| e.original.clone()).collect();
    let actual = html_of("mdconform", &originals, true);

    let mut mismatched: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (e, got) in examples.iter().zip(&actual) {
        let c = counts.entry(e.suite.as_str()).or_default();
        c.1 += 1;
        let difference = if e.suite == "footnotes" {
            footnote_difference(&e.expected, got).map(|d| (String::new(), d))
        } else {
            let (want, got_n) = (normalize(&e.expected), normalize(got));
            (want != got_n).then_some((want, got_n))
        };
        match difference {
            None => c.0 += 1,
            Some((want, got_n)) => {
                mismatched.insert(
                    format!("{} {}", e.suite, e.number),
                    (e.original.clone(), want, got_n),
                );
            }
        }
    }
    let total: (usize, usize) = counts.values().fold((0, 0), |a, c| (a.0 + c.0, a.1 + c.1));
    let mut summary = String::new();
    for (suite, (ok, all)) in &counts {
        summary.push_str(&format!("{suite}: {ok} of {all}\n"));
    }
    summary.push_str(&format!("all: {} of {}\n", total.0, total.1));
    println!("{summary}");

    if let Ok(path) = std::env::var("HEX_MD_DUMP") {
        let mut dump = summary.clone();
        for (key, (original, want, got)) in &mismatched {
            dump.push_str(&format!(
                "=== {key}\n--- markdown\n{original}--- expected\n{want}\n--- ours\n{got}\n"
            ));
        }
        std::fs::write(path, dump).unwrap();
    }

    let known = known_mismatches();
    let new: Vec<&String> = mismatched
        .keys()
        .filter(|k| !known.contains_key(*k))
        .collect();
    let fixed: Vec<&String> = known
        .keys()
        .filter(|k| !mismatched.contains_key(*k))
        .collect();
    let mut message = String::new();
    for key in &new {
        let (original, want, got) = &mismatched[*key];
        message.push_str(&format!(
            "{key} does not match:\n{original}--- expected\n{want}\n--- ours\n{got}\n\n"
        ));
    }
    for key in &fixed {
        message.push_str(&format!(
            "{key} is listed in markdown_html.mismatches but now matches\n"
        ));
    }
    assert!(message.is_empty(), "{summary}{message}");
}

// ---------------------------------------------------------------------
// What the examples of the suites do not cover

#[test]
fn markdown_html_escapes_raw_html_and_invalidates_dangerous_urls() {
    // D192 (b), D243 (f): without `~allowHtml`, raw HTML shows as text and
    // a destination that runs a script is `about:invalid`, as `Attr.href`
    // writes it; with `~allowHtml=true`
    // both are written as they are. Each row is a text, its HTML by
    // default and its HTML with `~allowHtml=true`.
    let rows: &[(&str, &str, &str)] = &[
        (
            "<script>alert(1)</script>\n",
            "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>\n",
            "<script>alert(1)</script>\n",
        ),
        (
            "a <script>x</script> b\n",
            "<p>a &lt;script&gt;x&lt;/script&gt; b</p>\n",
            "<p>a <script>x</script> b</p>\n",
        ),
        (
            "<div>\nhi *there*\n</div>\n",
            "<p>&lt;div&gt;\nhi *there*\n&lt;/div&gt;</p>\n",
            "<div>\nhi *there*\n</div>\n",
        ),
        ("<!-- x -->\n", "<p>&lt;!-- x --&gt;</p>\n", "<!-- x -->\n"),
        (
            "x <img src=x onerror=alert(1)> y\n",
            "<p>x &lt;img src=x onerror=alert(1)&gt; y</p>\n",
            "<p>x <img src=x onerror=alert(1)> y</p>\n",
        ),
        (
            "[x](javascript:alert(1)) [x](JaVaScRiPt:alert(1)) [x](vbscript:msgbox)\n",
            "<p><a href=\"about:invalid\">x</a> <a href=\"about:invalid\">x</a> <a href=\"about:invalid\">x</a></p>\n",
            "<p><a href=\"javascript:alert(1)\">x</a> <a href=\"JaVaScRiPt:alert(1)\">x</a> \
             <a href=\"vbscript:msgbox\">x</a></p>\n",
        ),
        (
            "[x](file:///etc/passwd) [x](data:text/html;base64,PHNjcmlwdD4=)\n",
            "<p><a href=\"about:invalid\">x</a> <a href=\"about:invalid\">x</a></p>\n",
            "<p><a href=\"file:///etc/passwd\">x</a> \
             <a href=\"data:text/html;base64,PHNjcmlwdD4=\">x</a></p>\n",
        ),
        (
            "[x](data:image/svg+xml;base64,PHN2Zz4=) [x](<java&#9;script:alert(1)>)\n",
            "<p><a href=\"about:invalid\">x</a> <a href=\"about:invalid\">x</a></p>\n",
            "<p><a href=\"data:image/svg+xml;base64,PHN2Zz4=\">x</a> \
             <a href=\"java%09script:alert(1)\">x</a></p>\n",
        ),
        (
            "[x](&#106;avascript:alert(1)) [x](<  javascript:alert(1)>)\n",
            "<p><a href=\"about:invalid\">x</a> <a href=\"about:invalid\">x</a></p>\n",
            "<p><a href=\"javascript:alert(1)\">x</a> \
             <a href=\"%20%20javascript:alert(1)\">x</a></p>\n",
        ),
        (
            "![x](javascript:alert(1)) ![y](data:image/png;base64,AAAA)\n",
            "<p><img src=\"about:invalid\" alt=\"x\"> <img src=\"data:image/png;base64,AAAA\" alt=\"y\"></p>\n",
            "<p><img src=\"javascript:alert(1)\" alt=\"x\"> \
             <img src=\"data:image/png;base64,AAAA\" alt=\"y\"></p>\n",
        ),
        (
            "[a](data:image/gif;base64,AA) [b](data:image/jpeg;base64,AA) \
             [c](data:image/webp;base64,AA)\n",
            "<p><a href=\"data:image/gif;base64,AA\">a</a> \
             <a href=\"data:image/jpeg;base64,AA\">b</a> \
             <a href=\"data:image/webp;base64,AA\">c</a></p>\n",
            "<p><a href=\"data:image/gif;base64,AA\">a</a> \
             <a href=\"data:image/jpeg;base64,AA\">b</a> \
             <a href=\"data:image/webp;base64,AA\">c</a></p>\n",
        ),
        (
            "[x](https://hex.sh/a?b=c&d=e#f) [y](mailto:ana@hex.sh) [z](/é) [w](#top) \
             <https://hex.sh> <ana@hex.sh>\n",
            "<p><a href=\"https://hex.sh/a?b=c&amp;d=e#f\">x</a> \
             <a href=\"mailto:ana@hex.sh\">y</a> <a href=\"/%C3%A9\">z</a> \
             <a href=\"#top\">w</a> <a href=\"https://hex.sh\">https://hex.sh</a> \
             <a href=\"mailto:ana@hex.sh\">ana@hex.sh</a></p>\n",
            "<p><a href=\"https://hex.sh/a?b=c&amp;d=e#f\">x</a> \
             <a href=\"mailto:ana@hex.sh\">y</a> <a href=\"/%C3%A9\">z</a> \
             <a href=\"#top\">w</a> <a href=\"https://hex.sh\">https://hex.sh</a> \
             <a href=\"mailto:ana@hex.sh\">ana@hex.sh</a></p>\n",
        ),
        (
            "[x](a \"he said \\\"hi\\\" & <b>\")\n",
            "<p><a href=\"a\" title=\"he said &quot;hi&quot; &amp; &lt;b&gt;\">x</a></p>\n",
            "<p><a href=\"a\" title=\"he said &quot;hi&quot; &amp; &lt;b&gt;\">x</a></p>\n",
        ),
    ];
    let texts: Vec<String> = rows.iter().map(|r| r.0.to_string()).collect();
    let safe = html_of("mdsafe", &texts, false);
    let open = html_of("mdopen", &texts, true);
    for (i, (md, want_safe, want_open)) in rows.iter().enumerate() {
        assert_eq!(&safe[i], want_safe, "by default: {md:?}");
        assert_eq!(&open[i], want_open, "with ~allowHtml=true: {md:?}");
    }
    // Nothing an attacker writes is a tag by default.
    for html in &safe {
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<img src=x"), "{html}");
        assert!(!html.contains("javascript:"), "{html}");
    }
}

#[test]
fn markdown_html_gives_headings_ids_and_tasks_tables_code_what_the_spec_says() {
    // Stdlib §6: a heading's `id` (a later one with the same text gets
    // `-1`, `-2`), a task item's disabled checkbox (inside the `<p>` of a
    // loose item), `align` on cells (and a header-only table has no
    // `<tbody>`), `class="language-<lang>"` on a code block with a
    // language, and tight lists without `<p>`.
    let rows: &[(&str, &str)] = &[
        (
            "# A\n\n## A\n\n### A *x*\n\n## A\n\n# Hello, World!\n",
            "<h1 id=\"a\">A</h1>\n<h2 id=\"a-1\">A</h2>\n<h3 id=\"a-x\">A <em>x</em></h3>\n\
             <h2 id=\"a-2\">A</h2>\n<h1 id=\"hello-world\">Hello, World!</h1>\n",
        ),
        (
            "- [ ] a\n- [x] b\n  - [ ] c\n",
            "<ul>\n<li><input type=\"checkbox\" disabled> a</li>\n\
             <li><input type=\"checkbox\" disabled checked> b\n<ul>\n\
             <li><input type=\"checkbox\" disabled> c</li>\n</ul>\n</li>\n</ul>\n",
        ),
        (
            "- [ ] a\n\n- [x] b\n\n  more\n",
            "<ul>\n<li>\n<p><input type=\"checkbox\" disabled> a</p>\n</li>\n\
             <li>\n<p><input type=\"checkbox\" disabled checked> b</p>\n<p>more</p>\n</li>\n</ul>\n",
        ),
        (
            "- tight\n- items\n  - nested\n\n1. one\n2. two\n\n3. three\n",
            "<ul>\n<li>tight</li>\n<li>items\n<ul>\n<li>nested</li>\n</ul>\n</li>\n</ul>\n\
             <ol>\n<li>\n<p>one</p>\n</li>\n<li>\n<p>two</p>\n</li>\n\
             <li>\n<p>three</p>\n</li>\n</ol>\n",
        ),
        (
            "| a | b | c | d |\n|:--|:-:|--:|---|\n| 1 | 2 | 3 | 4 |\n| 5 |\n",
            "<table>\n<thead>\n<tr>\n<th align=\"left\">a</th>\n<th align=\"center\">b</th>\n\
             <th align=\"right\">c</th>\n<th>d</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n\
             <td align=\"left\">1</td>\n<td align=\"center\">2</td>\n\
             <td align=\"right\">3</td>\n<td>4</td>\n</tr>\n<tr>\n\
             <td align=\"left\">5</td>\n<td align=\"center\"></td>\n\
             <td align=\"right\"></td>\n<td></td>\n</tr>\n</tbody>\n</table>\n",
        ),
        (
            "| a |\n|---|\n",
            "<table>\n<thead>\n<tr>\n<th>a</th>\n</tr>\n</thead>\n</table>\n",
        ),
        (
            "```hex ignore\nlet a = 1 < 2\n```\n\n    indented\n\n```\nplain\n```\n",
            "<pre><code class=\"language-hex\">let a = 1 &lt; 2\n</code></pre>\n\
             <pre><code>indented\n</code></pre>\n<pre><code>plain\n</code></pre>\n",
        ),
        (
            "> quote\n>\n> - item\n\n---\n\nline one\\\nline two\nsoft\n",
            "<blockquote>\n<p>quote</p>\n<ul>\n<li>item</li>\n</ul>\n</blockquote>\n<hr>\n\
             <p>line one<br>\nline two\nsoft</p>\n",
        ),
    ];
    let texts: Vec<String> = rows.iter().map(|r| r.0.to_string()).collect();
    let html = html_of("mdshapes", &texts, false);
    for (i, (md, want)) in rows.iter().enumerate() {
        assert_eq!(&html[i], want, "{md:?}");
    }
}

#[test]
fn markdown_html_writes_footnotes_as_github_does() {
    // Stdlib §6: numbered by the first reference, the definitions after
    // the document in a `<section class="footnotes">` in that order with a
    // link back for each reference, the second reference to a footnote
    // with its own id and link, one nothing refers to left out, a
    // reference without a definition left as text, and the links back in a
    // paragraph of their own after a last block that is not a paragraph.
    let rows: &[(&str, &str)] = &[
        (
            "B[^b] then A[^a] and again B[^b].\n\n[^a]: First *a*.\n\n[^b]: The b.\n\n    \
             Second paragraph of b.\n\n[^c]: Never referred to.\n\nEnd[^zz].\n",
            "<p>B<sup class=\"footnote-ref\"><a href=\"#fn-b\" id=\"fnref-b\" data-footnote-ref>1</a></sup> \
             then A<sup class=\"footnote-ref\"><a href=\"#fn-a\" id=\"fnref-a\" data-footnote-ref>2</a></sup> \
             and again B<sup class=\"footnote-ref\"><a href=\"#fn-b\" id=\"fnref-b-2\" data-footnote-ref>1</a></sup>.</p>\n\
             <p>End[^zz].</p>\n\
             <section class=\"footnotes\" data-footnotes>\n<ol>\n<li id=\"fn-b\">\n<p>The b.</p>\n\
             <p>Second paragraph of b. \
             <a href=\"#fnref-b\" class=\"footnote-backref\" data-footnote-backref data-footnote-backref-idx=\"1\" aria-label=\"Back to reference 1\">\u{21a9}</a> \
             <a href=\"#fnref-b-2\" class=\"footnote-backref\" data-footnote-backref data-footnote-backref-idx=\"1-2\" aria-label=\"Back to reference 1-2\">\u{21a9}<sup class=\"footnote-ref\">2</sup></a></p>\n\
             </li>\n<li id=\"fn-a\">\n<p>First <em>a</em>. \
             <a href=\"#fnref-a\" class=\"footnote-backref\" data-footnote-backref data-footnote-backref-idx=\"2\" aria-label=\"Back to reference 2\">\u{21a9}</a></p>\n\
             </li>\n</ol>\n</section>\n",
        ),
        (
            "Text[^l].\n\n[^l]:\n    - one\n    - two\n",
            "<p>Text<sup class=\"footnote-ref\"><a href=\"#fn-l\" id=\"fnref-l\" data-footnote-ref>1</a></sup>.</p>\n\
             <section class=\"footnotes\" data-footnotes>\n<ol>\n<li id=\"fn-l\">\n\
             <ul>\n<li>one</li>\n<li>two</li>\n</ul>\n\
             <p><a href=\"#fnref-l\" class=\"footnote-backref\" data-footnote-backref data-footnote-backref-idx=\"1\" aria-label=\"Back to reference 1\">\u{21a9}</a></p>\n\
             </li>\n</ol>\n</section>\n",
        ),
        (
            "No footnotes[^x] here.\n\n[^y]: Unused.\n",
            "<p>No footnotes[^x] here.</p>\n",
        ),
    ];
    let texts: Vec<String> = rows.iter().map(|r| r.0.to_string()).collect();
    let html = html_of("mdnotes", &texts, false);
    for (i, (md, want)) in rows.iter().enumerate() {
        assert_eq!(&html[i], want, "{md:?}");
    }
}

#[test]
fn markdown_html_renders_documents_built_by_hand_and_one_block_at_a_time() {
    // Stdlib §6: a part of a document is a document. A heading with no id
    // has no `id` attribute; a level outside 1 to 6 is the nearest; a
    // reference whose footnote is not in the document is text; rendering a
    // document a block at a time loses the footnotes' numbering, and a
    // program may write its own for one kind of block.
    let run = run(
        "mdhand",
        r##"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let show = (doc: Markdown.t) =>
    Console.log(`[${Html.toString(Markdown.toHtml(doc))}]`)
  show([Markdown.Heading({level: 2, id: "", children: [Markdown.Text("x < y")]})])
  show([Markdown.Heading({level: 9, id: "z", children: []})])
  show([
    Markdown.Paragraph([Markdown.Text("a"), Markdown.FootnoteReference("x")]),
    Markdown.FootnoteDefinition({
      label: "y",
      children: [Markdown.Paragraph([Markdown.Text("y")])],
    }),
  ])
  let withNote = Markdown.parse("A[^n] B.\n\nC.\n\n[^n]: Note.\n")
  let blockwise = withNote->Array.map(b => Markdown.toHtml([b]))->Html.fragment
  Console.log(`[${Html.toString(blockwise)}]`)
  show([
    Markdown.List({
      start: Some(3),
      tight: true,
      items: [{checked: Some(true), children: []}, {checked: None, children: []}],
    }),
    Markdown.Table({align: [], head: [[Markdown.Text("h")]], rows: []}),
    Markdown.CodeBlock({lang: Some(""), info: "", text: "x\n"}),
    Markdown.HtmlBlock("<b>x</b>\n"),
    Markdown.Rule,
  ])
  let custom = Markdown.parse("# T\n\n```hex\nlet a = 1\n```\n\ntext\n")->Array.map(b =>
    switch b {
    | Markdown.CodeBlock({lang: Some("hex"), text}) =>
      Html.pre([Attr.class("hex")], [Html.text(text)])
    | other => Markdown.toHtml([other])
    })
  Console.log(`[${Html.toString(Html.fragment(custom))}]`)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stderr, "");
    let want = [
        "[<h2>x &lt; y</h2>\n]",
        "[<h6 id=\"z\"></h6>\n]",
        "[<p>a[^x]</p>\n]",
        "[<p>A[^n] B.</p>\n<p>C.</p>\n]",
        "[<ol start=\"3\">\n<li><input type=\"checkbox\" disabled checked></li>\n<li></li>\n</ol>\n\
         <table>\n<thead>\n<tr>\n<th>h</th>\n</tr>\n</thead>\n</table>\n\
         <pre><code>x\n</code></pre>\n<p>&lt;b&gt;x&lt;/b&gt;</p>\n<hr>\n]",
        "[<h1 id=\"t\">T</h1>\n<pre class=\"hex\">let a = 1\n</pre><p>text</p>\n]",
    ];
    assert_eq!(run.stdout, format!("{}\n", want.join("\n")));
}

/// A Markdown document with every case of `Markdown.block` and
/// `Markdown.inline`: the one `markdown_parses_every_kind_of_block_and_inline`
/// of `e2e.rs` reads (DOC3).
const EVERY_CASE: &str = r##"Setext heading
==============

## ATX *heading* with `code`

A paragraph with *emphasis*, **strong**, ~~struck~~ and ~struck~, `` a `code` span ``,
a [link](https://hex.sh "Hex"), a [reference][hex], an ![image *alt*](cat.png 'Cat'),
autolinks <https://hex.sh> and <ana@hex.sh>, a bare https://hex.sh, a footnote[^note],
<span class="x">inline HTML</span>, entities &amp; &copy; &#35; and escapes \* \_ \`.
After two spaces\
and a backslash.

> A quote
>
> > nested

- tight
- [ ] open task
- [x] done task
  - nested

3. loose
   and long

4. list

```hex ignore
let a = 1
```

    indented code

| left | center | right | none |
|:-----|:------:|------:|------|
| a | **b** | c | d |
| short |
| one | two | three | four | five |

[^note]: The footnote, with *emphasis*.

<div>
an HTML block
</div>

***

[hex]: https://hex.sh "Hex site"
"##;

#[test]
fn markdown_html_of_every_kind_of_block_and_inline() {
    // The HTML of the document of `markdown_parses_every_kind_of_block_and_inline`
    // (DOC3), by default and with `~allowHtml=true`: the two differ in the
    // inline HTML and the HTML block only.
    let safe = html_of("mdevery", &[EVERY_CASE.to_string()], false).remove(0);
    let open = html_of("mdevery_open", &[EVERY_CASE.to_string()], true).remove(0);
    assert!(safe.contains("&lt;span class=\"x\"&gt;inline HTML&lt;/span&gt;"));
    assert!(open.contains("<span class=\"x\">inline HTML</span>"));
    insta::assert_snapshot!("every_kind_default", safe);
    insta::assert_snapshot!("every_kind_allow_html", open);
}

#[test]
fn markdown_html_runs_the_example_of_the_spec() {
    // Stdlib §6 shows a program that draws the code blocks itself and
    // leaves every other block to `Markdown.toHtml([other])`. The example
    // is taken from the spec and built as it is, over a document of its
    // own, with a `highlight` made up here.
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/spec/stdlib.md");
    let text = std::fs::read_to_string(&spec).unwrap();
    let start = text.find("Markdown.toHtml([other])").expect("the example");
    let from = text[..start].rfind("```rescript\n").unwrap() + "```rescript\n".len();
    let to = start + text[start..].find("\n```").unwrap();
    let dir = workdir("mdspecexample-doc");
    let doc = dir.join("doc.md");
    std::fs::write(
        &doc,
        "# Title\n\n## One *here*\n\nText.\n\n```hex\nlet a = 1 < 2\n```\n\n\
         ## One *here*\n\n```rescript\nlet b = 2\n```\n\n- item\n",
    )
    .unwrap();
    let example = text[from..to]
        .replace("docs/spec/stdlib.md", &doc.to_string_lossy())
        .lines()
        .map(|l| format!("  {l}"))
        .collect::<Vec<_>>()
        .join("\n");
    // The example names `Heading` and `CodeBlock` without `Markdown.`, which
    // a program can only do with `open Markdown`; the spec does not say so
    // (see the note of DOC4).
    let source = format!(
        "open Markdown\n\nlet highlight = (code: string): Html.t =>\n  \
         Html.pre([Attr.class(\"hex\")], [Html.text(code)])\n\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {{\n{example}\n  \
         Console.log(`${{Array.length(toc)}} headings`)\n  \
         Console.log(Html.toString(page))\n  Ok()\n}}\n"
    );
    let run = run("mdspecexample", &source, &[]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(run.status, 0, "{}\n{source}", run.stderr);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "2 headings\n<h1 id=\"title\">Title</h1>\n\
         <h2 id=\"one-here\">One <em>here</em></h2>\n<p>Text.</p>\n\
         <pre class=\"hex\">let a = 1 &lt; 2\n</pre>\
         <h2 id=\"one-here-1\">One <em>here</em></h2>\n\
         <pre><code class=\"language-rescript\">let b = 2\n</code></pre>\n\
         <ul>\n<li>item</li>\n</ul>\n\n"
    );
}

#[test]
fn the_normalizer_tells_real_differences_apart() {
    // The comparison above is only worth something if it fails for what is
    // wrong and passes for what is only written another way.
    let same = [
        ("<p>a</p>\n<p>b</p>\n", "<p>a</p><p>b</p>"),
        ("<hr />\n", "<hr>\n"),
        ("<br />", "<BR>"),
        ("<h1 id=\"x\">T</h1>", "<h1>T</h1>"),
        (
            "<th style=\"text-align: left\">a</th>",
            "<th align=\"left\">a</th>",
        ),
        (
            "<input disabled=\"\" type=\"checkbox\"/>\nfoo",
            "<input type=\"checkbox\" disabled> foo",
        ),
        (
            "<a href=\"x\" title=\"&quot;q&quot;\">a</a>",
            "<a title='\"q\"' href=\"x\">a</a>",
        ),
        ("a&#39;b a&#x27;b", "a'b a'b"),
    ];
    for (a, b) in same {
        assert_eq!(normalize(a), normalize(b), "{a:?} and {b:?}");
    }
    let different = [
        ("<p>a</p>", "<p>b</p>"),
        ("<em>a</em>", "<strong>a</strong>"),
        ("<pre><code>a\n</code></pre>", "<pre><code>a</code></pre>"),
        ("<p>a b</p>", "<p>a  b</p>"),
        ("<em>a</em> <em>b</em>", "<em>a</em><em>b</em>"),
        ("<a href=\"x\">a</a>", "<a href=\"y\">a</a>"),
        ("<a href=\"x\">a</a>", "<a>a</a>"),
        ("<td>a</td>", "<th>a</th>"),
        ("<td align=\"left\">a</td>", "<td align=\"right\">a</td>"),
        (
            "<input disabled type=\"checkbox\">",
            "<input disabled type=\"checkbox\" checked>",
        ),
    ];
    for (a, b) in different {
        assert_ne!(normalize(a), normalize(b), "{a:?} and {b:?}");
    }
    // Footnotes: the same text and blocks, written in the two shapes.
    let pulldown = "<p>a<sup class=\"footnote-reference\"><a href=\"#n\">1</a></sup></p>\n\
                    <div class=\"footnote-definition\" id=\"n\"><sup class=\"footnote-definition-label\">1</sup>\n\
                    <p>Note.</p>\n</div>\n";
    let ours = |text: &str| {
        format!(
            "<p>a<sup class=\"footnote-ref\"><a href=\"#fn-n\" id=\"fnref-n\" data-footnote-ref>1</a></sup></p>\n\
             <section class=\"footnotes\" data-footnotes>\n<ol>\n<li id=\"fn-n\">\n\
             <p>{text} <a href=\"#fnref-n\" class=\"footnote-backref\" data-footnote-backref>\u{21a9}</a></p>\n\
             </li>\n</ol>\n</section>\n"
        )
    };
    assert_eq!(footnote_difference(pulldown, &ours("Note.")), None);
    assert!(footnote_difference(pulldown, &ours("Other.")).is_some());
    assert!(footnote_difference(pulldown, "<p>a</p>\n").is_some());
}
