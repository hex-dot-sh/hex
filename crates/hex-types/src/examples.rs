//! Examples in doc comments (stdlib §7): each fence tagged `hex` under
//! `## Examples`, in the `/** */` of an item other files see or of a
//! constructor of one, or in the `/*** */` of a module, is a test that
//! `hex test` runs.
//!
//! An example is read as the body of a function of its own, in a module
//! apart from the one it documents, so it sees that module as another
//! file of the package does. The function is parsed from the comment's
//! own text at the comment's own place, so every span in it is a place
//! in the comment, and an error or a failed line points there.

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
    let mut body: Vec<u8> = copy.text().as_bytes()[from..to]
        .iter()
        .map(|&byte| match byte {
            b'\n' | b'\r' => byte,
            _ => b' ',
        })
        .collect();
    for (at, line) in &fence.lines {
        let at = comment_at + at - from;
        body[at..at + line.len()].copy_from_slice(line.as_bytes());
    }
    let Ok(body) = String::from_utf8(body) else {
        return;
    };
    let text = format!("{HEAD}{body}}}");
    let source = SourceFile::with_base(copy.name(), text, copy.base() + start as u32);
    let parsed = parse(&source);
    if !parsed.diagnostics.is_empty() {
        // An error at the braces put around the lines is about a bracket
        // the lines leave open, or close without opening it: it is said
        // in the example's own words.
        let lines = Span::new(copy.base() + from as u32, copy.base() + to as u32);
        let inside = |d: &Diagnostic| {
            lines.start <= d.primary.span.start && d.primary.span.start < lines.end
        };
        let around = !parsed.diagnostics.iter().all(inside);
        out.diagnostics
            .extend(parsed.diagnostics.into_iter().filter(inside));
        if around {
            out.diagnostics.push(
                Diagnostic::error(
                    "the brackets of this example do not pair up",
                    Span::new(lines.end, lines.end + 3),
                )
                .with_label("the example ends here")
                .with_help(
                    "an example is the lines of a block: close every `(`, `[` and `{` that \
                     it opens, and none that it does not",
                ),
            );
        }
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
                     then the expressions that must be `true`",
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
}
