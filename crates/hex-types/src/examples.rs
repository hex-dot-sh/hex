//! Examples in doc comments (stdlib §7): each fence tagged `hex` under
//! `## Examples`, in the `/** */` of an item other files see or of a
//! constructor of one, or in the `/*** */` of a module, is a test that
//! `hex test` runs.
//!
//! An example is code in another file, so it sees the module it documents
//! as another file of the package does. A `type`, an `impl` or another
//! declaration at the start is an item of that file; the lines after it
//! are the body of a function. Both are parsed from the comment's own
//! text at the comment's own place, so every span is a place in the
//! comment, and an error or a failed line points there. The examples of
//! one file share that module, so a declaration's name is the file's.

use std::collections::HashMap;

use hex_syntax::ast::*;
use hex_syntax::{doc_lines, parse, Diagnostic, SourceFile, Span};

/// The heading the examples of a doc comment are under.
pub const HEADING: &str = "## Examples";

/// What the line that opens a fence says after the backticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FenceTag {
    /// `hex`: compiled and run.
    Run,
    /// `hex ignore`: shown, never compiled.
    Ignore,
    /// Anything else, which is text.
    Text,
}

/// A fenced block of a doc comment. Offsets are in the comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fence<'a> {
    pub tag: FenceTag,
    /// Whether it is under `## Examples`.
    pub examples: bool,
    /// Where the line that opens it starts and ends, without the
    /// indentation: the backticks and the tag.
    pub open: (usize, usize),
    /// The lines between, each with where it starts.
    pub lines: Vec<(usize, &'a str)>,
    /// Where the backticks that close it start; `None` when the comment
    /// ends first.
    pub close: Option<usize>,
}

impl Fence<'_> {
    /// Whether it counts as an example of its item: `hex` or `hex ignore`
    /// under `## Examples`.
    pub fn is_example(&self) -> bool {
        self.examples && self.tag != FenceTag::Text
    }
}

/// The fences of the doc comment `comment`, which has its `/**` and `*/`.
pub fn fences(comment: &str) -> Vec<Fence<'_>> {
    let mut out: Vec<Fence> = Vec::new();
    // The backticks of the fence that is open.
    let mut open: Option<usize> = None;
    let mut examples = false;
    for (at, line) in doc_lines(comment) {
        let text = line.trim_start();
        let at = at + (line.len() - text.len());
        let ticks = text.len() - text.trim_start_matches('`').len();
        if let Some(opened) = open {
            let closes = ticks >= opened && text[ticks..].trim().is_empty();
            let fence = out.last_mut().expect("a fence is open");
            if closes {
                fence.close = Some(at);
                open = None;
            } else {
                fence.lines.push((at, text));
            }
            continue;
        }
        if ticks >= 3 {
            let mut words = text[ticks..].split_whitespace();
            let tag = match (words.next(), words.next(), words.next()) {
                (Some("hex"), None, _) => FenceTag::Run,
                (Some("hex"), Some("ignore"), None) => FenceTag::Ignore,
                _ => FenceTag::Text,
            };
            out.push(Fence {
                tag,
                examples,
                open: (at, at + text.len()),
                lines: Vec::new(),
                close: None,
            });
            open = Some(ticks);
            continue;
        }
        // A heading of the same level or above ends the section.
        let level = text.len() - text.trim_start_matches('#').len();
        if text == HEADING {
            examples = true;
        } else if (1..=2).contains(&level) && text[level..].starts_with(' ') {
            examples = false;
        }
    }
    out
}

/// The items of a module that an example can be written for, each with
/// the name the example has (`Array.length`) and its doc comment: the
/// module itself, and every item other files see, in nested modules too.
fn documented(module: &SourceModule, name: &str) -> Vec<(String, Span)> {
    fn walk(items: &[Item], prefix: &str, out: &mut Vec<(String, Span)>) {
        for item in items {
            if item.visibility == Visibility::Private {
                continue;
            }
            let own = match &item.kind {
                ItemKind::Let(binding) => match &binding.pattern.kind {
                    PatternKind::Var(name) => Some(name.text.as_str()),
                    _ => None,
                },
                ItemKind::LetRec(bindings) => bindings.first().map(|b| b.name.text.as_str()),
                ItemKind::LetDecl { name, .. }
                | ItemKind::Module { name, .. }
                | ItemKind::Trait { name, .. } => Some(name.text.as_str()),
                ItemKind::Type(item) => item.defs.first().map(|def| def.name.text.as_str()),
                ItemKind::Impl { .. }
                | ItemKind::Derive(_)
                | ItemKind::Open(_)
                | ItemKind::Include(_) => continue,
            };
            let name = match own {
                Some(own) => format!("{prefix}.{own}"),
                None => prefix.to_string(),
            };
            if let Some(doc) = item.doc {
                out.push((name.clone(), doc));
            }
            match &item.kind {
                ItemKind::Module { items, .. } => walk(items, &name, out),
                // The constructors of a type other files see, named as
                // they are written there: `Orders.Cart`.
                ItemKind::Type(type_item) if !type_item.opaque => {
                    for def in &type_item.defs {
                        let TypeBody::Variant(constructors) = &def.body else {
                            continue;
                        };
                        for constructor in constructors {
                            if let Some(doc) = constructor.doc {
                                let name = format!("{prefix}.{}", constructor.name.text);
                                out.push((name, doc));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    if let Some(doc) = module.doc {
        out.push((name.to_string(), doc));
    }
    walk(&module.items, name, &mut out);
    out
}

/// Whether the module `module`, read from `file`, has an example to run.
pub(crate) fn any(file: &SourceFile, module: &SourceModule) -> bool {
    documented(module, "").iter().any(|(_, doc)| {
        fences(file.slice(*doc))
            .iter()
            .any(|fence| fence.examples && fence.tag == FenceTag::Run)
    })
}

/// The examples of a module as the items of a module of their own.
#[derive(Debug, Default)]
pub(crate) struct Examples {
    /// One function per example, which takes nothing and gives `unit`.
    pub items: Vec<Item>,
    /// The name each runs under, by the span of the function's name.
    pub names: Vec<(Span, String)>,
    /// The statements that are expressions, by their spans: the lines that
    /// must be `true` when they are a `bool`.
    pub lines: Vec<Span>,
    pub diagnostics: Vec<Diagnostic>,
}

/// What an example's lines are put after, so that they parse as the body
/// of a function. The `()` makes the body a block whatever its first
/// line is (`{name, ...` starts a record).
const HEAD: &str = "let e=()=>{()";

/// The examples of `module`, named `name`, which was read from a file
/// with the text of `copy` that starts at `base`. Their spans are in
/// `copy`: the same text at a place of its own, so the functions are the
/// items of another file.
pub(crate) fn of_module(
    copy: &SourceFile,
    module: &SourceModule,
    base: u32,
    name: &str,
) -> Examples {
    let mut out = Examples::default();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (item, doc) in documented(module, name) {
        // Where the comment is in the file's text.
        let comment_at = (doc.start - base) as usize;
        let comment = &copy.text()[comment_at..comment_at + doc.len() as usize];
        for fence in fences(comment) {
            if !fence.examples || fence.tag != FenceTag::Run {
                continue;
            }
            let count = seen.entry(item.clone()).or_default();
            *count += 1;
            let shown = match *count {
                1 => item.clone(),
                n => format!("{item}#{n}"),
            };
            let index = out.items.len();
            function(copy, comment_at, &fence, index, shown, &mut out);
        }
    }
    out
}

/// A line of an example: a declaration, the blank or comment above one,
/// or a line of the function.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Item,
    Gap,
    Statement,
}

/// Whether the line is still inside a declaration that started above it.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Code,
    Template,
    Block,
}

#[derive(Default)]
struct Scan {
    paren: i32,
    bracket: i32,
    brace: i32,
    mode: Mode,
    /// The brace depth at which a `` `${` `` returns to its template.
    interp: Vec<i32>,
}

impl Scan {
    fn inside(&self) -> bool {
        self.mode == Mode::Block
            || self.paren > 0
            || self.bracket > 0
            || self.brace > 0
            || !self.interp.is_empty()
    }

    fn feed(&mut self, line: &str) {
        let mut i = 0;
        while i < line.len() {
            match self.mode {
                Mode::Block => {
                    if line[i..].starts_with("*/") {
                        self.mode = Mode::Code;
                        i += 2;
                    } else {
                        i += line[i..].chars().next().map_or(1, char::len_utf8);
                    }
                }
                Mode::Template => {
                    let Some((c, next)) = next_char(line, i) else {
                        break;
                    };
                    if c == '\\' {
                        i = skip_escaped(line, next);
                    } else if c == '`' {
                        self.mode = Mode::Code;
                        i = next;
                    } else if c == '$' && line[next..].starts_with('{') {
                        self.brace += 1;
                        self.interp.push(self.brace - 1);
                        self.mode = Mode::Code;
                        i = next + 1;
                    } else {
                        i = next;
                    }
                }
                Mode::Code => {
                    let Some((c, next)) = next_char(line, i) else {
                        break;
                    };
                    if c == '/' && line[next..].starts_with('/') {
                        break;
                    }
                    if c == '/' && line[next..].starts_with('*') {
                        self.mode = Mode::Block;
                        i = next + 1;
                        continue;
                    }
                    if c == '"' {
                        i = skip_string(line, next);
                        continue;
                    }
                    if c == '\'' {
                        i = skip_quote(line, next);
                        continue;
                    }
                    if c == '`' {
                        self.mode = Mode::Template;
                        i = next;
                        continue;
                    }
                    match c {
                        '(' => self.paren += 1,
                        ')' => self.paren = (self.paren - 1).max(0),
                        '[' => self.bracket += 1,
                        ']' => self.bracket = (self.bracket - 1).max(0),
                        '{' => self.brace += 1,
                        '}' => {
                            self.brace = (self.brace - 1).max(0);
                            if self.interp.last().copied() == Some(self.brace) {
                                self.interp.pop();
                                self.mode = Mode::Template;
                            }
                        }
                        _ => {}
                    }
                    i = next;
                }
            }
        }
        // A template ends at the line, as the lexer reads it. An
        // interpolation is code, so it may continue on the next line.
        if self.mode == Mode::Template {
            self.mode = Mode::Code;
        }
    }
}

fn next_char(line: &str, i: usize) -> Option<(char, usize)> {
    let c = line[i..].chars().next()?;
    Some((c, i + c.len_utf8()))
}

fn skip_escaped(line: &str, i: usize) -> usize {
    let Some((c, next)) = next_char(line, i) else {
        return i;
    };
    if c == 'u' && line[next..].starts_with('{') {
        if let Some(end) = line[next..].find('}') {
            return next + end + 1;
        }
    }
    next
}

fn skip_string(line: &str, mut i: usize) -> usize {
    while i < line.len() {
        let Some((c, next)) = next_char(line, i) else {
            return i;
        };
        if c == '\\' {
            i = skip_escaped(line, next);
            continue;
        }
        if c == '"' {
            return next;
        }
        i = next;
    }
    i
}

/// A character literal or a type variable, from the character after `'`.
fn skip_quote(line: &str, i: usize) -> usize {
    let Some((first, after)) = next_char(line, i) else {
        return i;
    };
    let second = next_char(line, after).map(|(c, _)| c);
    if (first.is_alphabetic() || first == '_') && second != Some('\'') {
        let mut j = after;
        while let Some((c, next)) = next_char(line, j) {
            if c.is_ascii_alphanumeric() || c == '_' {
                j = next;
            } else {
                break;
            }
        }
        return j;
    }
    let j = if first == '\\' {
        skip_escaped(line, after)
    } else {
        after
    };
    if line[j..].starts_with('\'') {
        j + 1
    } else {
        j
    }
}

fn ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '\''
}

fn keyword_at(text: &str, keyword: &str) -> bool {
    let Some(rest) = text.strip_prefix(keyword) else {
        return false;
    };
    !rest.chars().next().is_some_and(ident_continue)
}

/// A declaration. `open` and `let` are statements of the function: the
/// examples of one file share a module, and an `open` hoisted out of each
/// of them would mix their names.
fn is_item_start(text: &str) -> bool {
    let text = text.trim_start();
    if text.starts_with('@') {
        return true;
    }
    const ITEM: &[&str] = &["type", "opaque", "impl", "module", "trait", "derive"];
    if ITEM.iter().any(|keyword| keyword_at(text, keyword)) {
        return true;
    }
    if keyword_at(text, "pub") {
        let rest = text["pub".len()..].trim_start();
        const PUB: &[&str] = &["type", "opaque", "impl", "module", "trait", "derive"];
        return PUB.iter().any(|keyword| keyword_at(rest, keyword));
    }
    false
}

enum Preface {
    Gap,
    Item,
    Statement,
}

/// What a line at depth zero starts, ignoring a comment around it.
fn preface(line: &str) -> Preface {
    let mut i = 0;
    while i < line.len() {
        let Some((c, next)) = next_char(line, i) else {
            break;
        };
        if c.is_whitespace() {
            i = next;
            continue;
        }
        if c == '/' && line[next..].starts_with('/') {
            return Preface::Gap;
        }
        if c == '/' && line[next..].starts_with('*') {
            if let Some(end) = line[next + 1..].find("*/") {
                i = next + 1 + end + 2;
                continue;
            }
            return Preface::Gap;
        }
        return if is_item_start(&line[i..]) {
            Preface::Item
        } else {
            Preface::Statement
        };
    }
    Preface::Gap
}

/// The kind of each line. A declaration runs until its brackets close, so
/// the `let` inside an `impl` stays with the `impl`.
fn line_kinds(lines: &[(usize, &str)]) -> Vec<LineKind> {
    let mut scan = Scan::default();
    let mut leading = true;
    let mut kinds = Vec::with_capacity(lines.len());
    for (_, line) in lines {
        if !leading {
            kinds.push(LineKind::Statement);
            continue;
        }
        if scan.inside() {
            kinds.push(LineKind::Item);
            scan.feed(line);
            continue;
        }
        match preface(line) {
            Preface::Gap => {
                kinds.push(LineKind::Gap);
                scan.feed(line);
            }
            Preface::Item => {
                kinds.push(LineKind::Item);
                scan.feed(line);
            }
            Preface::Statement => {
                leading = false;
                kinds.push(LineKind::Statement);
            }
        }
    }
    kinds
}

fn spaced(copy: &SourceFile, from: usize, to: usize) -> Vec<u8> {
    copy.text().as_bytes()[from..to]
        .iter()
        .map(|&byte| match byte {
            b'\n' | b'\r' => byte,
            _ => b' ',
        })
        .collect()
}

/// Copies the lines of `kind` into `body`, which is spaces the width of
/// the example. `items` keeps declarations and the gaps between them;
/// the function keeps only its own lines. Either way a line stays at its
/// own place, so a span in the parse is that place in the comment.
fn write_lines(
    body: &mut [u8],
    comment_at: usize,
    from: usize,
    fence: &Fence,
    kinds: &[LineKind],
    items: bool,
) {
    for ((at, line), kind) in fence.lines.iter().zip(kinds) {
        let keep = if items {
            *kind != LineKind::Statement
        } else {
            *kind == LineKind::Statement
        };
        if !keep {
            continue;
        }
        let at = comment_at + at - from;
        body[at..at + line.len()].copy_from_slice(line.as_bytes());
    }
}

/// Reports `diagnostics` that fall in the example, and a bracket the
/// example leaves open as its own error. True when there was one.
fn rejected(diagnostics: Vec<Diagnostic>, region: Span, out: &mut Examples) -> bool {
    if diagnostics.is_empty() {
        return false;
    }
    // An error at the braces put around the lines is about a bracket the
    // lines leave open, or close without opening it.
    let inside =
        |d: &Diagnostic| region.start <= d.primary.span.start && d.primary.span.start < region.end;
    let around = !diagnostics.iter().all(inside);
    out.diagnostics
        .extend(diagnostics.into_iter().filter(inside));
    if around {
        out.diagnostics.push(
            Diagnostic::error(
                "the brackets of this example do not pair up",
                Span::new(region.end, region.end + 3),
            )
            .with_label("the example ends here")
            .with_help(
                "an example is the lines of a block: close every `(`, `[` and `{` that \
                 it opens, and none that it does not",
            ),
        );
    }
    true
}

/// Adds the function of the example in `fence` to `out`, or says why it
/// is not one.
fn function(
    copy: &SourceFile,
    comment_at: usize,
    fence: &Fence,
    index: usize,
    shown: String,
    out: &mut Examples,
) {
    let in_file = |at: usize| copy.base() + (comment_at + at) as u32;
    let opener = Span::new(in_file(fence.open.0), in_file(fence.open.1));
    let Some(close) = fence.close else {
        out.diagnostics.push(
            Diagnostic::error("this example has no end", opener)
                .with_label("the comment ends before this fence is closed")
                .with_help("end the example with a line of ```"),
        );
        return;
    };
    // From the end of the line that opens the fence to the backticks that
    // close it: the lines as they are, and spaces for what a doc comment
    // has around them (indentation, the `*` of a JSDoc comment).
    let (from, to) = (comment_at + fence.open.1, comment_at + close);
    let Some(start) = from.checked_sub(HEAD.len()) else {
        return;
    };
    let kinds = line_kinds(&fence.lines);
    let has_item = kinds.contains(&LineKind::Item);
    let region = Span::new(copy.base() + from as u32, copy.base() + to as u32);
    let hoisted = if has_item {
        let mut body = spaced(copy, from, to);
        write_lines(&mut body, comment_at, from, fence, &kinds, true);
        let Ok(body) = String::from_utf8(body) else {
            return;
        };
        // The declarations have no `HEAD` in front: their spans are the
        // comment's own bytes, not the function's shifted ones.
        let source = SourceFile::with_base(copy.name(), body, copy.base() + from as u32);
        let parsed = parse(&source);
        if rejected(parsed.diagnostics, region, out) {
            return;
        }
        parsed.module.items
    } else {
        Vec::new()
    };
    let mut body = spaced(copy, from, to);
    write_lines(&mut body, comment_at, from, fence, &kinds, false);
    let Ok(body) = String::from_utf8(body) else {
        return;
    };
    let text = format!("{HEAD}{body}}}");
    let source = SourceFile::with_base(copy.name(), text, copy.base() + start as u32);
    let parsed = parse(&source);
    if rejected(parsed.diagnostics, region, out) {
        return;
    }
    let mut items = parsed.module.items;
    let whole = match (items.pop(), items.is_empty()) {
        (Some(item), true) => statements(item),
        _ => None,
    };
    let Some((mut item, lines)) = whole else {
        out.diagnostics.push(
            Diagnostic::error("this example is not a list of statements", opener)
                .with_label("a `}` in it closes a block that it did not open")
                .with_help(
                    "write the lines as inside a function: `let` for what the example needs, \
                     then the expressions that must be `true`. A `type` or an `impl` goes \
                     before those lines",
                ),
        );
        return;
    };
    // The function gives `unit`, whatever its last line is.
    let end = Span::new(copy.base() + to as u32, copy.base() + to as u32 + 3);
    if let ItemKind::Let(binding) = &mut item.kind {
        if let PatternKind::Var(name) = &mut binding.pattern.kind {
            name.text = format!("doc{index}");
            out.names.push((name.span, shown));
        }
        if let ExprKind::Function(function) = &mut binding.value.kind {
            if let ExprKind::Block(stmts) = &mut function.body.kind {
                stmts.push(Stmt {
                    kind: StmtKind::Expr(Expr {
                        kind: ExprKind::Unit,
                        span: end,
                    }),
                    span: end,
                });
            }
        }
    }
    out.items.extend(hoisted);
    out.lines.extend(lines);
    out.items.push(item);
}

/// `item` when it is the function an example was parsed as, with the
/// spans of its statements that are expressions, but for the `()` of
/// [`HEAD`].
fn statements(item: Item) -> Option<(Item, Vec<Span>)> {
    let ItemKind::Let(binding) = &item.kind else {
        return None;
    };
    let PatternKind::Var(_) = &binding.pattern.kind else {
        return None;
    };
    let ExprKind::Function(function) = &binding.value.kind else {
        return None;
    };
    let ExprKind::Block(stmts) = &function.body.kind else {
        return None;
    };
    let lines = (stmts.iter().skip(1))
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Expr(e) => Some(e.span),
            _ => None,
        })
        .collect();
    Some((item, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fences_are_found_with_their_tags() {
        let comment = "/**\n`f(x)` does it.\n\n```hex\nnot(an_example)\n```\n\n## Examples\n\n\
                       ```hex\nf(1) == 2\n```\n\n```hex ignore\nf(net) == 3\n```\n\n```js\nf(1)\n\
                       ```\n\n## Notes\n\n```hex\nf(1) == 4\n```\n*/";
        let found = fences(comment);
        let tags: Vec<(FenceTag, bool)> = found.iter().map(|f| (f.tag, f.examples)).collect();
        assert_eq!(
            tags,
            [
                (FenceTag::Run, false),
                (FenceTag::Run, true),
                (FenceTag::Ignore, true),
                (FenceTag::Text, true),
                (FenceTag::Run, false),
            ]
        );
        let example = &found[1];
        assert_eq!(&comment[example.open.0..example.open.1], "```hex");
        let (at, line) = example.lines[0];
        assert_eq!(&comment[at..at + line.len()], "f(1) == 2");
        assert_eq!(&comment[example.close.unwrap()..][..3], "```");
        assert!(found[1].is_example() && found[2].is_example());
        assert!(!found[0].is_example() && !found[3].is_example());
    }

    #[test]
    fn a_fence_without_an_end_and_a_heading_inside_one() {
        // A `#` line inside a fence is code, not a heading.
        let found = fences("/**\n## Examples\n```text\n## Notes\n```\n```hex\ntrue\n*/");
        assert_eq!(found.len(), 2);
        assert!(found[1].examples);
        assert_eq!(found[1].close, None);
        // A deeper heading stays in the section.
        let found = fences("/**\n## Examples\n### More\n```hex\ntrue\n```\n*/");
        assert!(found[0].examples);
    }

    fn parse_examples(text: &str) -> (SourceFile, Examples) {
        let file = SourceFile::new("demo.hex", text);
        let parsed = parse(&file);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let found = of_module(&file, &parsed.module, file.base(), "Demo");
        (file, found)
    }

    #[test]
    fn an_example_may_declare_a_type_before_its_lines() {
        let (file, found) = parse_examples(
            "/**\n## Examples\n\n```hex\ntype mode = | On | Off\nlet picked = On\n\
             picked == On\n```\n*/\npub let flag = true\n",
        );
        assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
        assert_eq!(found.items.len(), 2);
        let ItemKind::Type(ty) = &found.items[0].kind else {
            panic!("the type is an item, not a line of the function");
        };
        assert_eq!(file.slice(ty.defs[0].name.span), "mode");
        assert_eq!(file.slice(found.lines[0]), "picked == On");
    }

    #[test]
    fn a_declaration_keeps_its_brackets_and_the_lines_after_it() {
        let (file, found) = parse_examples(
            "/**\n## Examples\n\n```hex\n@deriving(\n  Eq,\n)\ntype marker = {n: int}\n\
             impl Show for marker = {\n  let show = _ => \"{\"\n}\nlet m = {n: 1}\n\
             m.n == 1\n```\n*/\npub let flag = true\n",
        );
        assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
        assert_eq!(found.items.len(), 3);
        assert!(file
            .slice(found.items[0].decorators[0].span)
            .starts_with("@deriving"));
        assert!(matches!(found.items[1].kind, ItemKind::Impl { .. }));
        assert_eq!(file.slice(found.lines[0]), "m.n == 1");
    }

    #[test]
    fn open_stays_a_statement_of_the_function() {
        let (_, found) = parse_examples(
            "/**\n## Examples\n\n```hex\nopen M\nlet n = 1\nn == 1\n```\n*/\n\
             pub let flag = true\n",
        );
        assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
        assert_eq!(found.items.len(), 1);
        let ItemKind::Let(binding) = &found.items[0].kind else {
            panic!("open is not its own item");
        };
        let ExprKind::Function(function) = &binding.value.kind else {
            panic!("the example is a function");
        };
        let ExprKind::Block(stmts) = &function.body.kind else {
            panic!("the example is a block");
        };
        assert!(matches!(stmts[1].kind, StmtKind::Open(_)));
    }

    #[test]
    fn a_type_after_a_statement_is_not_hoisted() {
        let (_, found) = parse_examples(
            "/**\n## Examples\n\n```hex\nlet n = 1\ntype mode = | On | Off\nn == 1\n```\n*/\n\
             pub let flag = true\n",
        );
        assert!(!found.diagnostics.is_empty(), "{:?}", found.diagnostics);
        assert!(found
            .items
            .iter()
            .all(|item| !matches!(item.kind, ItemKind::Type(_))));
    }
}
