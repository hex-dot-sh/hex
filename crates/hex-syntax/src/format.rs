//! `hex fmt`: the one layout of a source file (overview, D18).
//!
//! The file is parsed and printed again from its syntax tree: indentation of
//! two spaces, lines within 80 columns, `|` cases in line with their
//! `switch`, a trailing comma in a list split over lines, spaces around
//! binary operators, and no `return` on the last line of a function, where
//! it adds nothing (§4). A `where` clause that would pass 80 columns breaks
//! before `where`, and between its bounds when those still would not fit. What the tree does not hold is taken from the
//! source: the digits and escapes of literals, the comments, and single
//! blank lines between items, statements and cases.
//!
//! A comment stays where it was when it is on a line of its own between two
//! items, statements, cases or elements of a list, or at the end of the line
//! of one; at the end of a line it keeps its distance from the code before
//! it, and does not count in the width. A comment anywhere else, such as in
//! the middle of an expression, moves to a line of its own after the
//! statement or element that holds it.
//!
//! Before giving the result, the formatter parses it again and checks that
//! the program and the comments are unchanged.

mod doc;

use crate::ast::*;
use crate::print::print_module;
use crate::{lex, parse, Comment, CommentKind, Diagnostic, Severity, SourceFile, Span};
use doc::*;

/// Why a file was not formatted.
#[derive(Debug)]
pub enum FormatError {
    /// The file does not parse; it is left as it is.
    Syntax(Vec<Diagnostic>),
    /// The formatter would have changed the program or lost a comment.
    Internal(String),
}

/// The formatted text of `file`.
pub fn format(file: &SourceFile) -> Result<String, FormatError> {
    let parsed = parse(file);
    // A doc comment with no item is a warning. It does not stop formatting.
    let errors: Vec<Diagnostic> = parsed
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .cloned()
        .collect();
    if !errors.is_empty() {
        return Err(FormatError::Syntax(errors));
    }
    let comments = lex(file).comments;
    let count = comments.len();
    let mut module = parsed.module;
    strip_returns(&mut module);
    let mut f = Formatter {
        file,
        comments,
        next: 0,
    };
    let doc = f.module(&module);
    let out = render(&doc, WIDTH);

    let again = SourceFile::new(file.name(), out.clone());
    let reparsed = parse(&again);
    if let Some(d) = reparsed
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
    {
        return Err(FormatError::Internal(format!(
            "the formatted file does not parse:\n{}",
            d.render(&again)
        )));
    }
    if print_module(&module) != print_module(&reparsed.module) {
        return Err(FormatError::Internal(
            "formatting would change the program".to_string(),
        ));
    }
    if lex(&again).comments.len() != count {
        return Err(FormatError::Internal(
            "formatting would lose a comment".to_string(),
        ));
    }
    Ok(out)
}

/// The text of a template between two of its expressions, or before the
/// first, or after the last, with the `/* ... */` comments in it at the
/// places `comments` give. What is inside the `${ }` is tidied: the spaces
/// go, except one before each comment that stands after an expression and
/// one between a comment and the expression after it. `first` is whether
/// the text starts the template, `before_expr` whether an expression
/// comes after it.
fn template_text(
    chunk: &str,
    comments: &[(usize, usize)],
    first: bool,
    before_expr: bool,
) -> String {
    let comment_at = |at: usize| comments.iter().find(|(start, _)| *start == at);
    let comment_ending = |at: usize| comments.iter().find(|(_, end)| *end == at);
    let mut out = String::new();
    // The end of the last expression: its comments, then the `}`.
    let mut from = 0;
    if !first {
        let mut at = 0;
        loop {
            let rest = &chunk[at..];
            let skipped = rest.len() - rest.trim_start().len();
            at += skipped;
            match comment_at(at) {
                Some((start, end)) => {
                    out.push(' ');
                    out.push_str(&chunk[*start..*end]);
                    at = *end;
                }
                None => break,
            }
        }
        // What is left starts with the `}`.
        from = at;
    }
    // The start of the next expression: the `${`, then its comments.
    let mut to = chunk.len();
    let mut leading: Vec<&str> = Vec::new();
    if before_expr {
        let mut at = chunk.len();
        loop {
            at = chunk[..at].trim_end().len();
            match comment_ending(at) {
                Some((start, end)) if *start >= from => {
                    leading.push(&chunk[*start..*end]);
                    at = *start;
                }
                _ => break,
            }
        }
        // What is left ends with the `${`.
        to = at.max(from);
    }
    out.push_str(&chunk[from..to]);
    leading.reverse();
    out.push_str(&leading.join(" "));
    if !leading.is_empty() {
        out.push(' ');
    }
    out
}

/// How tightly an expression binds: it needs parentheses where less is
/// needed (reference §3).
const POSTFIX: u8 = 8;
const UNARY: u8 = 7;

fn level(expr: &Expr) -> u8 {
    match &expr.kind {
        ExprKind::Assign { .. } | ExprKind::Function(_) | ExprKind::Return(Some(_)) => 0,
        ExprKind::Binary { op, .. } => op.precedence(),
        ExprKind::Unary { .. } | ExprKind::Try(_) | ExprKind::TryCatch { .. } => UNARY,
        ExprKind::Call { .. }
        | ExprKind::Field { .. }
        | ExprKind::Index { .. }
        | ExprKind::Pipe { .. } => POSTFIX,
        _ => 9,
    }
}

/// What a `try` is before, or the expression itself: `try f(x)` breaks as
/// `f(x)` does.
fn tried(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Try(value) => tried(value),
        _ => expr,
    }
}

/// Whether `expr` is a chain of more than one `->`.
fn is_chain(expr: &Expr) -> bool {
    matches!(&tried(expr).kind,
        ExprKind::Pipe { value, .. } if matches!(value.kind, ExprKind::Pipe { .. }))
}

/// Where an expression is printed.
#[derive(Clone, Copy)]
struct Ctx {
    /// The level it must bind at least as tightly as.
    min: u8,
    /// In the head of `if`, `while`, `switch` or `for`, where `{` starts the
    /// body, so a record needs parentheses.
    head: bool,
    /// In the guard of a case, where `x =>` would end it.
    guard: bool,
}

const TOP: Ctx = Ctx {
    min: 0,
    head: false,
    guard: false,
};

const HEAD: Ctx = Ctx {
    min: 0,
    head: true,
    guard: false,
};

impl Ctx {
    fn at(self, min: u8) -> Ctx {
        Ctx { min, ..self }
    }
}

/// One element of a list in brackets.
enum Elem<'e> {
    Expr(&'e Expr),
    Spread(&'e Expr),
    Field(&'e RecordField),
    Arg(&'e Arg),
    Param(&'e Param),
    Pattern(&'e Pattern),
    FieldPattern(&'e FieldPattern),
    Rest(&'e Pattern),
    Type(&'e TypeExpr),
    Entry(&'e RecordEntry),
}

/// Whether the last argument `elem` can start on the line of the call and
/// break by itself: a function whose body is a block, a record or an array.
fn expands(elem: &Elem) -> bool {
    let Elem::Arg(Arg {
        kind: ArgKind::Positional(e) | ArgKind::Labeled { value: Some(e), .. },
        ..
    }) = elem
    else {
        return false;
    };
    let opens = |e: &Expr| {
        matches!(
            e.kind,
            ExprKind::Record { .. } | ExprKind::Array(_) | ExprKind::Block(_)
        )
    };
    matches!(&e.kind, ExprKind::Function(f) if opens(&f.body))
}

impl Elem<'_> {
    fn span(&self) -> Span {
        match self {
            Elem::Expr(e) | Elem::Spread(e) => e.span,
            Elem::Field(f) => f.span,
            Elem::Arg(a) => a.span,
            Elem::Param(p) => p.span,
            Elem::Pattern(p) | Elem::Rest(p) => p.span,
            Elem::FieldPattern(f) => f.span,
            Elem::Type(t) => t.span,
            Elem::Entry(RecordEntry::Field(f)) => f.span,
            Elem::Entry(RecordEntry::Spread(s)) => s.span,
        }
    }
}

struct Formatter<'a> {
    file: &'a SourceFile,
    comments: Vec<Comment>,
    /// The first comment not printed yet.
    next: usize,
}

impl Formatter<'_> {
    fn slice(&self, start: u32, end: u32) -> &str {
        self.file.slice(Span::new(start, end.max(start)))
    }

    // Comments.

    /// The next comment, if it starts before `before`.
    fn comment_before(&self, before: u32) -> Option<Comment> {
        self.comments
            .get(self.next)
            .filter(|c| c.span.start < before)
            .cloned()
    }

    /// Whether `comment` is a `/* ... */` on one line.
    fn inline(&self, comment: &Comment) -> bool {
        comment.kind == CommentKind::Block && !self.file.slice(comment.span).contains('\n')
    }

    fn comment_text(&self, comment: &Comment) -> String {
        self.file.slice(comment.span).trim_end().to_string()
    }

    /// The comment on lines of its own. A doc comment of several lines
    /// moves with the item under it: each line keeps the indentation it
    /// has beyond the comment's first line, and starts where the comment
    /// is printed.
    fn comment_doc(&self, comment: &Comment) -> Doc {
        let whole = self.comment_text(comment);
        let is_doc = matches!(comment.kind, CommentKind::Doc | CommentKind::ModuleDoc);
        if !is_doc || !whole.contains('\n') {
            return text(whole);
        }
        let before = self.slice(0, comment.span.start);
        let column = before.len() - before.rfind('\n').map_or(0, |at| at + 1);
        let mut docs = Vec::new();
        for (index, line) in whole.split('\n').enumerate() {
            let mut line = line.trim_end();
            if index > 0 {
                docs.push(hard());
                let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                line = &line[indent.min(column)..];
            }
            docs.push(text(line));
        }
        concat(docs)
    }

    /// Whether a blank line separates `end` from `start`.
    fn blank_between(&self, end: u32, start: u32) -> bool {
        self.slice(end, start).matches('\n').count() >= 2
    }

    /// The comments before `limit` at the end of the line on which
    /// something ending at `end` ends, as text for the end of the line,
    /// which keeps their distance from the code.
    fn trailing(&mut self, end: u32, limit: u32) -> Vec<Doc> {
        let mut docs = Vec::new();
        let mut from = end;
        while let Some(c) = self.comments.get(self.next).cloned() {
            if c.span.start < from
                || c.span.start >= limit
                || self.slice(from, c.span.start).contains('\n')
            {
                break;
            }
            let before = self.slice(end.min(c.span.start), c.span.start);
            let gap = before.len() - before.trim_end_matches([' ', '\t']).len();
            let comment = format!("{}{}", " ".repeat(gap.max(1)), self.comment_text(&c));
            if self.inline(&c) {
                // `/* ... */` stays in the line, which can go on after it.
                docs.push(text(comment));
            } else {
                docs.push(line_suffix(comment));
                docs.push(break_parent());
            }
            self.next += 1;
            from = c.span.end;
        }
        docs
    }

    /// The comments before `before` that nothing else took, such as those
    /// inside an expression, each on a line of its own after `hard`.
    fn leftover(&mut self, before: u32) -> Vec<Doc> {
        let mut docs = Vec::new();
        while let Some(c) = self.comment_before(before) {
            docs.push(hard());
            docs.push(self.comment_doc(&c));
            docs.push(break_parent());
            self.next += 1;
        }
        docs
    }

    /// Elements on lines of their own, as items, statements and cases are,
    /// with the comments and single blank lines between them, and the
    /// comments before `end` after the last.
    fn lines<T>(
        &mut self,
        elems: &[T],
        span: impl Fn(&T) -> Span,
        build: impl Fn(&mut Self, &T) -> Doc,
        end: u32,
    ) -> Doc {
        let mut parts = Vec::new();
        let mut prev: Option<u32> = None;
        let separate = |f: &Self, parts: &mut Vec<Doc>, prev: Option<u32>, start: u32| {
            if let Some(prev) = prev {
                parts.push(hard());
                if f.blank_between(prev, start) {
                    parts.push(hard());
                }
            }
        };
        for (i, elem) in elems.iter().enumerate() {
            let at = span(elem);
            let limit = elems.get(i + 1).map_or(end, |next| span(next).start);
            while let Some(c) = self.comment_before(at.start) {
                separate(self, &mut parts, prev, c.span.start);
                parts.push(self.comment_doc(&c));
                self.next += 1;
                prev = Some(c.span.end);
            }
            separate(self, &mut parts, prev, at.start);
            parts.push(build(self, elem));
            let inner = self.leftover(at.end);
            parts.extend(self.trailing(at.end, limit));
            parts.extend(inner);
            prev = Some(at.end.max(self.consumed_end()));
        }
        while let Some(c) = self.comment_before(end) {
            separate(self, &mut parts, prev, c.span.start);
            parts.push(self.comment_doc(&c));
            self.next += 1;
            prev = Some(c.span.end);
        }
        concat(parts)
    }

    /// Where the last comment printed ends.
    fn consumed_end(&self) -> u32 {
        self.next
            .checked_sub(1)
            .map_or(0, |i| self.comments[i].span.end)
    }

    /// `open` elements `close`, on one line when they fit and otherwise
    /// one per line with a trailing comma. Comments before `end` after the
    /// last element are kept inside.
    fn comma_list(&mut self, open: &str, close: &str, elems: Vec<Elem>, end: Option<u32>) -> Doc {
        self.list(open, close, elems, end, false)
    }

    /// A list whose last element may start on the line of the others and
    /// break by itself, as the last argument of a call can:
    /// `f(a, x => {`.
    fn list(
        &mut self,
        open: &str,
        close: &str,
        elems: Vec<Elem>,
        end: Option<u32>,
        expand_last: bool,
    ) -> Doc {
        if elems.is_empty() {
            return text(format!("{open}{close}"));
        }
        let mut inner = vec![softline()];
        let last = elems.len() - 1;
        let limits: Vec<u32> = elems
            .iter()
            .skip(1)
            .map(|e| e.span().start)
            .chain([end.unwrap_or(0)])
            .collect();
        for (i, elem) in elems.iter().enumerate() {
            let at = elem.span();
            while let Some(c) = self.comment_before(at.start) {
                inner.push(self.comment_doc(&c));
                if self.inline(&c) && !self.slice(c.span.end, at.start).contains('\n') {
                    inner.push(text(" "));
                } else {
                    inner.push(hard());
                    inner.push(break_parent());
                }
                self.next += 1;
            }
            let doc = self.elem(elem);
            inner.push(if expand_last && i == last && expands(elem) {
                expand(doc)
            } else {
                doc
            });
            let leftover = self.leftover(at.end);
            inner.push(if i == last {
                if_break(text(","), text(""))
            } else {
                text(",")
            });
            inner.extend(self.trailing(at.end, limits[i]));
            inner.extend(leftover);
            if i < last {
                inner.push(line());
            }
        }
        if let Some(end) = end {
            while let Some(c) = self.comment_before(end) {
                inner.push(hard());
                inner.push(self.comment_doc(&c));
                inner.push(break_parent());
                self.next += 1;
            }
        }
        // Indented only when broken, so that a closure hugged on one line
        // keeps the indentation of the line it starts on.
        let inner = concat(inner);
        hug(concat(vec![
            text(open),
            if_break(nest(inner.clone()), inner),
            softline(),
            text(close),
        ]))
    }

    fn elem(&mut self, elem: &Elem) -> Doc {
        match elem {
            Elem::Expr(e) => self.expr(e, TOP),
            Elem::Spread(e) => concat(vec![text("..."), self.expr(e, TOP)]),
            Elem::Field(field) => {
                let name = text(&field.name.text);
                match &field.value {
                    None => name,
                    Some(value) => concat(vec![
                        name,
                        text(if field.optional { ": ?" } else { ": " }),
                        self.expr(value, TOP),
                    ]),
                }
            }
            Elem::Arg(arg) => match &arg.kind {
                ArgKind::Positional(e) => self.expr(e, TOP),
                ArgKind::Labeled { label, value } => {
                    let label = text(format!("~{}", label.text));
                    match value {
                        None => label,
                        Some(value) => concat(vec![label, text("="), self.expr(value, TOP)]),
                    }
                }
                ArgKind::Placeholder => text("_"),
                ArgKind::Partial => text("..."),
            },
            Elem::Param(param) => self.param(param),
            Elem::Pattern(p) => self.pattern(p),
            Elem::FieldPattern(field) => {
                let name = text(&field.name.text);
                match &field.pattern {
                    None => name,
                    Some(p) => concat(vec![name, text(": "), self.pattern(p)]),
                }
            }
            Elem::Rest(p) => concat(vec![text("..."), self.pattern(p)]),
            Elem::Type(t) => text(self.type_expr(t, true)),
            Elem::Entry(RecordEntry::Spread(spread)) => {
                text(format!("...{}", self.type_expr(&spread.ty, true)))
            }
            Elem::Entry(RecordEntry::Field(field)) => {
                let mut s = String::new();
                for d in &field.decorators {
                    s.push_str(&self.decorator_text(d));
                    s.push(' ');
                }
                if field.mutable {
                    s.push_str("mut ");
                }
                s.push_str(&field.name.text);
                if field.optional {
                    s.push('?');
                }
                s.push_str(": ");
                s.push_str(&self.type_expr(&field.ty, true));
                text(s)
            }
        }
    }

    // Items.

    fn module(&mut self, module: &SourceModule) -> Doc {
        self.lines(&module.items, |i| i.span, Self::item, u32::MAX)
    }

    fn item(&mut self, item: &Item) -> Doc {
        let mut parts = Vec::new();
        for d in &item.decorators {
            parts.push(text(self.decorator_text(d)));
            parts.push(hard());
        }
        let vis = match item.visibility {
            Visibility::Private => "",
            Visibility::Package => "pub(package) ",
            Visibility::Public => "pub ",
        };
        parts.push(match &item.kind {
            ItemKind::Let(binding) => self.let_(binding, &format!("{vis}let ")),
            ItemKind::LetRec(bindings) => self.let_rec(bindings, vis),
            ItemKind::LetDecl {
                name,
                annotation,
                bounds,
            } => with_where(
                format!(
                    "{vis}let {}: {}",
                    name.text,
                    self.type_expr(annotation, true)
                ),
                bounds,
                "",
            ),
            ItemKind::Type(item) => self.type_item(item, vis),
            ItemKind::Module { name, items } => concat(vec![
                text(format!("{vis}module {} = ", name.text)),
                self.item_block(items, item.span.end),
            ]),
            ItemKind::Trait {
                name,
                params,
                members,
            } => concat(vec![
                text(format!(
                    "{vis}trait {}{} = ",
                    name.text,
                    type_params(params)
                )),
                self.item_block(members, item.span.end),
            ]),
            ItemKind::Impl {
                trait_ref,
                for_type,
                bounds,
                items,
            } => {
                let args: Vec<String> = trait_ref
                    .args
                    .iter()
                    .map(|t| self.type_expr(t, true))
                    .collect();
                let args = if args.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", args.join(", "))
                };
                concat(vec![
                    with_where(
                        format!(
                            "{vis}impl {}{args} for {}",
                            path_text(&trait_ref.path),
                            self.type_expr(for_type, true),
                        ),
                        bounds,
                        " = ",
                    ),
                    self.item_block(items, item.span.end),
                ])
            }
            ItemKind::Derive(derive) => {
                let args: Vec<String> = (derive.trait_ref.args.iter())
                    .map(|t| self.type_expr(t, true))
                    .collect();
                let args = if args.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", args.join(", "))
                };
                concat(vec![
                    with_where(
                        format!(
                            "{vis}derive {}{args} for {}",
                            path_text(&derive.trait_ref.path),
                            derive.shape.word(),
                        ),
                        &derive.bounds,
                        " = ",
                    ),
                    self.item_block(&derive.items, item.span.end),
                ])
            }
            ItemKind::Open(path) => text(format!("open {}", path_text(path))),
            ItemKind::Include(path) => text(format!("include {}", path_text(path))),
        });
        concat(parts)
    }

    /// `{ items }` of a module, trait or impl.
    fn item_block(&mut self, items: &[Item], end: u32) -> Doc {
        let body = self.lines(items, |i| i.span, Self::item, end);
        concat(vec![
            text("{"),
            nest(concat(vec![hard(), body])),
            hard(),
            text("}"),
        ])
    }

    fn decorator_text(&mut self, d: &Decorator) -> String {
        let mut s = format!("@{}", path_text(&d.name));
        if let Some(args) = &d.args {
            let mut args: Vec<String> = args.iter().map(|a| self.flat(a)).collect();
            for arg in &d.labeled {
                args.push(format!("~{}={}", arg.label.text, self.flat(&arg.value)));
            }
            s.push_str(&format!("({})", args.join(", ")));
        }
        s
    }

    fn let_(&mut self, binding: &Let, prefix: &str) -> Doc {
        let mut parts = vec![text(prefix)];
        if binding.mutable {
            parts.push(text("mut "));
        }
        parts.push(self.pattern(&binding.pattern));
        if let Some(t) = &binding.annotation {
            parts.push(text(format!(": {}", self.type_expr(t, true))));
        }
        parts.push(text(" ="));
        parts.push(self.after_eq(&binding.value));
        if let Some(block) = &binding.else_block {
            parts.push(text(" else "));
            parts.push(self.expr(block, TOP));
        }
        concat(parts)
    }

    fn let_rec(&mut self, bindings: &[RecBinding], vis: &str) -> Doc {
        let mut parts = vec![text(format!("{vis}let rec "))];
        for (i, binding) in bindings.iter().enumerate() {
            if i > 0 {
                parts.push(hard());
                parts.push(text("and "));
            }
            parts.push(text(&binding.name.text));
            if let Some(t) = &binding.annotation {
                parts.push(text(format!(": {}", self.type_expr(t, true))));
            }
            parts.push(text(" ="));
            parts.push(self.after_eq(&binding.value));
        }
        concat(parts)
    }

    fn type_item(&mut self, item: &TypeItem, vis: &str) -> Doc {
        let mut parts = vec![text(vis)];
        if item.opaque {
            parts.push(text("opaque "));
        }
        parts.push(text("type "));
        if item.rec_ {
            parts.push(text("rec "));
        }
        for (i, def) in item.defs.iter().enumerate() {
            if i > 0 {
                parts.push(hard());
                parts.push(text("and "));
                // `and @deriving(Json) b = ...` (R25, D368).
                for d in &def.decorators {
                    parts.push(text(self.decorator_text(d)));
                    parts.push(text(" "));
                }
            }
            parts.push(text(format!(
                "{}{} =",
                def.name.text,
                type_params(&def.params)
            )));
            parts.push(match &def.body {
                TypeBody::Alias(t) => text(format!(" {}", self.type_expr(t, true))),
                TypeBody::Record(entries) => {
                    let elems = entries.iter().map(Elem::Entry).collect();
                    concat(vec![
                        text(" "),
                        self.comma_list("{", "}", elems, Some(def.span.end)),
                    ])
                }
                TypeBody::Variant(ctors) => self.variant(ctors, def.span.end),
            });
        }
        concat(parts)
    }

    /// ` A | B(int)`, or one `| A` per line when it does not fit.
    fn variant(&mut self, ctors: &[ConstructorDecl], end: u32) -> Doc {
        let mut inner = Vec::new();
        for (i, ctor) in ctors.iter().enumerate() {
            // The doc of the next constructor goes above it, not at the end
            // of this one's line.
            let limit = ctors.get(i + 1).map_or(end, |next| {
                next.doc
                    .map_or(next.span.start, |doc| doc.start.min(next.span.start))
            });
            inner.push(line());
            while let Some(c) = self.comment_before(ctor.span.start) {
                inner.push(self.comment_doc(&c));
                inner.push(hard());
                // A blank line under a doc comment keeps it from documenting
                // the constructor, so it stays.
                let after = self
                    .comments
                    .get(self.next + 1)
                    .map_or(ctor.span.start, |next| next.span.start.min(ctor.span.start));
                if c.kind == CommentKind::Doc && self.blank_between(c.span.end, after) {
                    inner.push(hard());
                }
                inner.push(break_parent());
                self.next += 1;
            }
            inner.push(if i == 0 {
                if_break(text("| "), text(""))
            } else {
                text("| ")
            });
            // A constructor with attributes is on a line of its own.
            for d in &ctor.decorators {
                inner.push(text(self.decorator_text(d)));
                inner.push(text(" "));
                inner.push(break_parent());
            }
            // Comments between the attributes and the name stay there.
            while let Some(c) = self.comment_before(ctor.name.span.start) {
                inner.push(self.comment_doc(&c));
                if c.kind == CommentKind::Line || self.file.slice(c.span).contains('\n') {
                    inner.push(hard());
                } else {
                    inner.push(text(" "));
                }
                self.next += 1;
            }
            inner.push(text(&ctor.name.text));
            match &ctor.payload {
                None => {}
                Some(Payload::Tuple(types)) => {
                    let elems = types.iter().map(Elem::Type).collect();
                    inner.push(self.comma_list("(", ")", elems, Some(ctor.span.end)));
                }
                Some(Payload::Record(entries)) => {
                    let elems = entries.iter().map(Elem::Entry).collect();
                    inner.push(text("("));
                    inner.push(self.comma_list("{", "}", elems, Some(ctor.span.end)));
                    inner.push(text(")"));
                }
            }
            let leftover = self.leftover(ctor.span.end);
            inner.extend(self.trailing(ctor.span.end, limit));
            inner.extend(leftover);
        }
        group(nest(concat(inner)))
    }

    // Statements and blocks.

    fn stmt(&mut self, stmt: &Stmt) -> Doc {
        match &stmt.kind {
            StmtKind::Let(binding) => self.let_(binding, "let "),
            StmtKind::LetRec(bindings) => self.let_rec(bindings, ""),
            StmtKind::Open(path) => text(format!("open {}", path_text(path))),
            StmtKind::Expr(e) => self.expr(e, TOP),
        }
    }

    /// A statement of a block. One after another that starts with `-` has
    /// parentheses: without them it is taken from the line before.
    fn block_stmt(&mut self, (stmt, first): &(&Stmt, bool)) -> Doc {
        match &stmt.kind {
            StmtKind::Expr(e) if !first && starts_with_minus(e) => {
                concat(vec![text("("), self.expr(e, TOP), text(")")])
            }
            _ => self.stmt(stmt),
        }
    }

    /// `{ stmts }`, on one line when it holds one statement that fits,
    /// unless `force`.
    fn block(&mut self, stmts: &[Stmt], span: Span, force: bool) -> Doc {
        group(self.block_parts(stmts, span, force))
    }

    /// A block without its own group, so that the blocks of an `if` break
    /// together.
    fn block_parts(&mut self, stmts: &[Stmt], span: Span, force: bool) -> Doc {
        let placed: Vec<(&Stmt, bool)> = (stmts.iter().enumerate())
            .map(|(i, stmt)| (stmt, i == 0))
            .collect();
        let body = self.lines(&placed, |(s, _)| s.span, Self::block_stmt, span.end);
        if stmts.is_empty() && !body.is_empty_concat() {
            return concat(vec![
                text("{"),
                nest(concat(vec![hard(), body])),
                hard(),
                text("}"),
            ]);
        }
        if stmts.is_empty() {
            return text("{}");
        }
        // A statement with a block of its own is not squeezed into one
        // line with this one: `for x in xs { if ok(x) { ... } }`.
        let nested = match stmts {
            [Stmt {
                kind: StmtKind::Expr(e),
                ..
            }] => matches!(
                e.kind,
                ExprKind::If { .. }
                    | ExprKind::For { .. }
                    | ExprKind::While { .. }
                    | ExprKind::Switch { .. }
                    | ExprKind::TryCatch { .. }
                    | ExprKind::Block(_)
            ),
            [Stmt {
                kind: StmtKind::Let(binding),
                ..
            }] => binding.else_block.is_some(),
            _ => false,
        };
        let sep = if force || nested { hard() } else { line() };
        concat(vec![
            text("{"),
            nest(concat(vec![sep.clone(), body])),
            sep,
            text("}"),
        ])
    }

    // Expressions.

    /// `expr`, with parentheses when `ctx` needs them.
    fn expr(&mut self, expr: &Expr, ctx: Ctx) -> Doc {
        let parens = level(expr) < ctx.min
            || (ctx.head && matches!(expr.kind, ExprKind::Record { .. }))
            || (ctx.guard && matches!(expr.kind, ExprKind::Function(_)));
        if parens {
            return concat(vec![text("("), self.expr_inner(expr, TOP), text(")")]);
        }
        self.expr_inner(expr, ctx)
    }

    /// `expr` on one line, for attributes and interpolations.
    fn flat(&mut self, expr: &Expr) -> String {
        let doc = self.expr(expr, TOP);
        render(&doc, usize::MAX / 4).trim_end().to_string()
    }

    fn expr_inner(&mut self, expr: &Expr, ctx: Ctx) -> Doc {
        let base = ctx.at(POSTFIX);
        match &expr.kind {
            ExprKind::Int { digits, suffix } => {
                text(format!("{digits}{}", suffix.map_or("", |s| s.as_str())))
            }
            ExprKind::Float { digits, suffix } => {
                text(format!("{digits}{}", suffix.map_or("", |s| s.as_str())))
            }
            ExprKind::String(_) | ExprKind::Char(_) => text(self.literal_text(expr.span)),
            ExprKind::Bool(b) => text(if *b { "true" } else { "false" }),
            ExprKind::Unit => text("()"),
            ExprKind::Var(path) | ExprKind::Constructor(path) => text(path_text(path)),
            ExprKind::Template(parts) => text(self.template(expr.span, parts)),
            ExprKind::Block(stmts) => self.block(stmts, expr.span, false),
            ExprKind::Record { spread, fields } => {
                let mut elems: Vec<Elem> = spread.iter().map(|s| Elem::Spread(s)).collect();
                elems.extend(fields.iter().map(Elem::Field));
                self.comma_list("{", "}", elems, Some(expr.span.end))
            }
            ExprKind::Function(function) => self.function(function),
            ExprKind::Tuple(elements) => {
                let elems = elements.iter().map(Elem::Expr).collect();
                self.comma_list("(", ")", elems, Some(expr.span.end))
            }
            ExprKind::Array(elements) => {
                let elems = elements.iter().map(Elem::Expr).collect();
                self.comma_list("[", "]", elems, Some(expr.span.end))
            }
            ExprKind::Call { callee, args } => {
                // `(x->f)(a)`: without parentheses, `a` would go to `f`.
                let callee = if matches!(callee.kind, ExprKind::Pipe { args: None, .. }) {
                    concat(vec![text("("), self.expr(callee, TOP), text(")")])
                } else {
                    self.expr(callee, base)
                };
                let args = self.args(args, expr.span.end);
                concat(vec![callee, args])
            }
            ExprKind::Field { value, name } => {
                let value = match value.kind {
                    ExprKind::Int { .. } | ExprKind::Float { .. } | ExprKind::Constructor(_) => {
                        concat(vec![text("("), self.expr(value, TOP), text(")")])
                    }
                    _ => self.expr(value, base),
                };
                concat(vec![value, text(format!(".{}", name.text))])
            }
            ExprKind::Index { value, index } => concat(vec![
                self.expr(value, base),
                text("["),
                self.expr(index, TOP),
                text("]"),
            ]),
            ExprKind::Pipe { .. } => self.pipe(expr, ctx),
            ExprKind::Try(value) => concat(vec![text("try "), self.expr(value, ctx.at(UNARY))]),
            ExprKind::Unary { op, operand } => {
                let op = text(match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                });
                let operand = if matches!(operand.kind, ExprKind::Unary { .. }) {
                    concat(vec![text("("), self.expr(operand, TOP), text(")")])
                } else {
                    self.expr(operand, ctx.at(UNARY))
                };
                concat(vec![op, operand])
            }
            ExprKind::Binary { .. } => self.binary(expr, ctx),
            ExprKind::Assign { target, value } => concat(vec![
                self.expr(target, base),
                text(" ="),
                self.after_eq(value),
            ]),
            ExprKind::If { .. } => self.if_(expr),
            ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
                let switch = matches!(expr.kind, ExprKind::Switch { .. });
                let (head, value, open) = if switch {
                    (text("switch "), self.expr(value, HEAD), " {")
                } else {
                    (text("try "), self.expr(value, base), " catch {")
                };
                if arms.is_empty() {
                    return concat(vec![head, value, text(format!("{open}}}"))]);
                }
                let body = self.lines(arms, |a| a.span, Self::arm, expr.span.end);
                group(concat(vec![
                    head,
                    value,
                    text(open),
                    hard(),
                    body,
                    hard(),
                    text("}"),
                ]))
            }
            ExprKind::For {
                pattern,
                iter,
                body,
            } => {
                let mut parts = vec![text("for "), self.pattern(pattern), text(" in ")];
                match iter {
                    ForIter::Range { start, end, down } => {
                        parts.push(self.expr(start, HEAD));
                        parts.push(text(if *down { " downto " } else { " to " }));
                        parts.push(self.expr(end, HEAD));
                    }
                    ForIter::Each(items) => parts.push(self.expr(items, HEAD)),
                }
                parts.push(text(" "));
                parts.push(self.expr(body, TOP));
                concat(parts)
            }
            ExprKind::While { cond, body } => concat(vec![
                text("while "),
                self.expr(cond, HEAD),
                text(" "),
                self.expr(body, TOP),
            ]),
            ExprKind::Break => text("break"),
            ExprKind::Continue => text("continue"),
            ExprKind::Return(None) => text("return"),
            ExprKind::Return(Some(value)) => {
                concat(vec![text("return "), self.expr(value, ctx.at(0))])
            }
        }
    }

    /// The source of a string or char literal, with its escapes as
    /// written, without parentheses around it.
    fn literal_text(&self, span: Span) -> String {
        let mut s = self.file.slice(span).trim();
        while s.starts_with('(') && s.ends_with(')') {
            s = s[1..s.len() - 1].trim();
        }
        s.to_string()
    }

    /// A template, with its text as written and its expressions formatted
    /// on one line: `` `total: ${n + 1}` ``. A `/* ... */` next to an
    /// expression, inside the `${ }`, stays where it is (D242).
    fn template(&mut self, span: Span, parts: &[TemplatePart]) -> String {
        let source = self.file.slice(span);
        let (Some(first), Some(last)) = (source.find('`'), source.rfind('`')) else {
            return source.to_string();
        };
        let start = span.start + first as u32;
        let end = span.start + last as u32 + 1;
        let mut out = String::new();
        let mut from = start;
        for part in parts {
            let TemplatePart::Expr(e) = part else {
                continue;
            };
            let chunk = self.slice(from, e.span.start).to_string();
            let comments = self.take_comments(from, e.span.start);
            out.push_str(&template_text(&chunk, &comments, from == start, true));
            // An expression with a comment inside it is kept as written:
            // its layout would put the comment on a line of its own, which
            // the `${ }` of a template cannot have.
            if (self.comments.get(self.next)).is_some_and(|c| c.span.start < e.span.end) {
                out.push_str(self.slice(e.span.start, e.span.end));
                self.take_comments(e.span.start, e.span.end);
            } else {
                // Neither can one that takes several lines, a `switch` or a
                // `try ... catch`.
                let laid = self.flat(e);
                let written = self.slice(e.span.start, e.span.end);
                if laid.contains('\n') && !written.contains('\n') {
                    out.push_str(written);
                } else {
                    out.push_str(&laid);
                }
            }
            from = e.span.end;
        }
        let chunk = self.slice(from, end).to_string();
        let comments = self.take_comments(from, end);
        out.push_str(&template_text(&chunk, &comments, from == start, false));
        out
    }

    /// Takes the comments between `from` and `limit` from the ones still
    /// to print, because the text that holds them is copied as it is. Where
    /// each is, in that text.
    fn take_comments(&mut self, from: u32, limit: u32) -> Vec<(usize, usize)> {
        let mut taken = Vec::new();
        while let Some(c) = self.comments.get(self.next) {
            if c.span.end > limit {
                break;
            }
            taken.push(((c.span.start - from) as usize, (c.span.end - from) as usize));
            self.next += 1;
        }
        taken
    }

    fn args(&mut self, args: &[Arg], end: u32) -> Doc {
        let elems = args.iter().map(Elem::Arg).collect();
        self.list("(", ")", elems, Some(end), true)
    }

    /// `a->f(x)->g`, with one `->` per line when the chain does not fit.
    fn pipe(&mut self, expr: &Expr, ctx: Ctx) -> Doc {
        let mut segments = Vec::new();
        let mut value = expr;
        while let ExprKind::Pipe {
            value: inner,
            func,
            args,
        } = &value.kind
        {
            segments.push((func, args, value.span.end));
            value = inner;
        }
        segments.reverse();
        let base = self.expr(value, ctx.at(POSTFIX));
        // Each `->` with the comments on lines of their own before it.
        let mut prev = value.span.end;
        let segments: Vec<(Vec<Doc>, Doc)> = segments
            .into_iter()
            .map(|(func, args, end)| {
                let mut comments = Vec::new();
                let first = self
                    .comment_before(func.span.start)
                    .map_or(func.span.start, |c| c.span.start);
                if self.blank_between(prev, first) {
                    comments.push(hard());
                }
                prev = end;
                while let Some(c) = self.comment_before(func.span.start) {
                    comments.push(self.comment_doc(&c));
                    comments.push(hard());
                    comments.push(break_parent());
                    self.next += 1;
                }
                let func = text(format!("->{}", self.flat(func)));
                let doc = match args {
                    Some(args) => concat(vec![func, self.args(args, end)]),
                    None => func,
                };
                (comments, doc)
            })
            .collect();
        // Broken, each `->` starts a line in line with the start of the
        // chain.
        let mut chain = vec![base];
        for (comments, doc) in segments.iter().cloned() {
            chain.push(softline());
            chain.extend(comments);
            chain.push(doc);
        }
        let chain = concat(chain);
        // One `->` may keep a closure argument on its line; a longer chain
        // has one `->` per line as soon as anything in it breaks.
        if segments.len() == 1 {
            hug(chain)
        } else {
            group(chain)
        }
    }

    /// A chain of operators of one precedence, broken before each operator
    /// when it does not fit. Comparisons do not chain.
    fn binary(&mut self, expr: &Expr, ctx: Ctx) -> Doc {
        let ExprKind::Binary { op, .. } = &expr.kind else {
            unreachable!("a binary expression");
        };
        if *op == BinaryOp::Coalesce {
            return self.coalesce(expr, ctx);
        }
        let precedence = op.precedence();
        let mut rest = Vec::new();
        let mut first = expr;
        while let ExprKind::Binary { op, lhs, rhs, .. } = &first.kind {
            if op.precedence() != precedence || (op.is_comparison() && !rest.is_empty()) {
                break;
            }
            rest.push((*op, &**rhs));
            first = lhs;
        }
        rest.reverse();
        let lhs_min = if op.is_comparison() {
            precedence + 1
        } else {
            precedence
        };
        let first = self.expr(first, ctx.at(lhs_min));
        let rest: Vec<Doc> = rest
            .into_iter()
            .map(|(op, rhs)| {
                concat(vec![
                    line(),
                    text(format!("{} ", op.as_str())),
                    self.expr(rhs, ctx.at(precedence + 1)),
                ])
            })
            .collect();
        group(concat(vec![first, nest(concat(rest))]))
    }

    /// `a ?? b ?? c`, which groups from the right. An operand with `&&` or
    /// `||` needs parentheses, and a `return` at the end needs none:
    /// nothing can follow it (D409).
    fn coalesce(&mut self, expr: &Expr, ctx: Ctx) -> Doc {
        let mut operands = Vec::new();
        let mut last = expr;
        while let ExprKind::Binary {
            op: BinaryOp::Coalesce,
            lhs,
            rhs,
            ..
        } = &last.kind
        {
            operands.push(&**lhs);
            last = rhs;
        }
        let ctx = ctx.at(BinaryOp::And.precedence() + 1);
        let first = self.expr(operands[0], ctx);
        let mut rest = Vec::new();
        for operand in &operands[1..] {
            rest.push(concat(vec![line(), text("?? "), self.expr(operand, ctx)]));
        }
        let last = if matches!(last.kind, ExprKind::Return(_)) {
            self.expr(last, ctx.at(0))
        } else {
            self.expr(last, ctx)
        };
        rest.push(concat(vec![line(), text("?? "), last]));
        group(concat(vec![first, nest(concat(rest))]))
    }

    /// `if`, with every block of its `else if` chain on one line or all
    /// broken.
    fn if_(&mut self, expr: &Expr) -> Doc {
        let mut parts = vec![text("if ")];
        let mut current = expr;
        loop {
            let ExprKind::If {
                cond,
                then_block,
                else_branch,
            } = &current.kind
            else {
                unreachable!("an if");
            };
            parts.push(self.expr(cond, HEAD));
            parts.push(text(" "));
            parts.push(self.branch(then_block));
            match else_branch.as_deref() {
                None => break,
                Some(
                    next @ Expr {
                        kind: ExprKind::If { .. },
                        ..
                    },
                ) => {
                    parts.push(text(" else if "));
                    current = next;
                }
                Some(block) => {
                    parts.push(text(" else "));
                    parts.push(self.branch(block));
                    break;
                }
            }
        }
        group(concat(parts))
    }

    fn branch(&mut self, block: &Expr) -> Doc {
        match &block.kind {
            ExprKind::Block(stmts) => self.block_parts(stmts, block.span, false),
            _ => self.expr(block, TOP),
        }
    }

    /// `| pattern if guard => body`
    fn arm(&mut self, arm: &Arm) -> Doc {
        let mut parts = vec![text("| "), self.pattern(&arm.pattern)];
        if let Some(guard) = &arm.guard {
            parts.push(text(" if "));
            parts.push(self.expr(guard, Ctx { guard: true, ..TOP }));
        }
        parts.push(text(" =>"));
        parts.push(self.after_arrow(&arm.body, false));
        concat(parts)
    }

    /// The body after `=>`: a block on the same line, broken when `force`;
    /// a `switch` on the next line; anything else on the same line when it
    /// fits and on the next line otherwise. A call stays on the same line
    /// as long as it fits up to its first new line, as with a closure
    /// argument.
    fn after_arrow(&mut self, body: &Expr, force: bool) -> Doc {
        match &body.kind {
            ExprKind::Block(stmts) => concat(vec![text(" "), self.block(stmts, body.span, force)]),
            ExprKind::Switch { .. } | ExprKind::TryCatch { .. } => {
                nest(concat(vec![hard(), self.expr(body, TOP)]))
            }
            ExprKind::Record { .. } | ExprKind::Array(_) | ExprKind::Tuple(_) => {
                concat(vec![text(" "), self.expr(body, TOP)])
            }
            // A chain of `->` goes to the next line when it breaks.
            _ if is_chain(body) => group(nest(concat(vec![line(), self.expr(body, TOP)]))),
            _ if matches!(
                tried(body).kind,
                ExprKind::Call { .. } | ExprKind::Pipe { .. }
            ) =>
            {
                let body = self.expr(body, TOP);
                hug(if_break(
                    nest(concat(vec![line(), body.clone()])),
                    concat(vec![text(" "), body]),
                ))
            }
            _ => group(nest(concat(vec![line(), self.expr(body, TOP)]))),
        }
    }

    /// The value after `=`: on the same line when it has its own way to
    /// break, as a call or a record, and otherwise on the next line when it
    /// does not fit.
    fn after_eq(&mut self, value: &Expr) -> Doc {
        match &tried(value).kind {
            _ if is_chain(value) => group(nest(concat(vec![line(), self.expr(value, TOP)]))),
            ExprKind::Function(_)
            | ExprKind::Switch { .. }
            | ExprKind::TryCatch { .. }
            | ExprKind::If { .. }
            | ExprKind::Block(_)
            | ExprKind::Record { .. }
            | ExprKind::Array(_)
            | ExprKind::Tuple(_)
            | ExprKind::Call { .. }
            | ExprKind::Pipe { .. }
            | ExprKind::Template(_)
            | ExprKind::String(_)
            | ExprKind::For { .. }
            | ExprKind::While { .. } => concat(vec![text(" "), self.expr(value, TOP)]),
            _ => group(nest(concat(vec![line(), self.expr(value, TOP)]))),
        }
    }

    /// `x => body`, or `(params): t where 'a: Ord => body`. A function
    /// body that is a block is always broken.
    fn function(&mut self, function: &Function) -> Doc {
        let simple = match function.params.as_slice() {
            [Param {
                kind:
                    ParamKind::Positional {
                        mutable: false,
                        pattern,
                        annotation: None,
                    },
                ..
            }] => matches!(pattern.kind, PatternKind::Var(_) | PatternKind::Wildcard),
            _ => false,
        } && function.return_type.is_none()
            && function.bounds.is_empty();
        let mut parts = Vec::new();
        if simple {
            parts.push(self.param(&function.params[0]));
        } else {
            let elems = function.params.iter().map(Elem::Param).collect();
            parts.push(self.comma_list("(", ")", elems, None));
            if let Some(t) = &function.return_type {
                parts.push(text(format!(": {}", self.type_expr(t, false))));
            }
            if !function.bounds.is_empty() {
                parts.push(where_doc(&function.bounds));
            }
        }
        parts.push(text(" =>"));
        parts.push(self.after_arrow(&function.body, true));
        concat(parts)
    }

    fn param(&mut self, param: &Param) -> Doc {
        match &param.kind {
            ParamKind::Positional {
                mutable,
                pattern,
                annotation,
            } => {
                let mut parts = Vec::new();
                if *mutable {
                    parts.push(text("mut "));
                }
                parts.push(self.pattern(pattern));
                if let Some(t) = annotation {
                    parts.push(text(format!(": {}", self.type_expr(t, true))));
                }
                concat(parts)
            }
            ParamKind::Labeled {
                label,
                annotation,
                default,
            } => {
                let mut parts = vec![text(format!("~{}", label.text))];
                if let Some(t) = annotation {
                    parts.push(text(format!(": {}", self.type_expr(t, true))));
                }
                match default {
                    None => {}
                    Some(ParamDefault::Optional) => parts.push(text("=?")),
                    Some(ParamDefault::Value(value)) => {
                        parts.push(text("="));
                        parts.push(self.expr(value, TOP));
                    }
                }
                concat(parts)
            }
        }
    }

    // Patterns and types.

    fn pattern(&mut self, pattern: &Pattern) -> Doc {
        match &pattern.kind {
            PatternKind::Wildcard => text("_"),
            PatternKind::Var(name) => text(&name.text),
            PatternKind::Literal(literal) => text(self.literal(literal)),
            PatternKind::Range { start, end } => {
                text(format!("{}..{}", self.literal(start), self.literal(end)))
            }
            PatternKind::Unit => text("()"),
            PatternKind::Constructor { path, args } => match args {
                None => text(path_text(path)),
                Some(args) => {
                    let elems = args.iter().map(Elem::Pattern).collect();
                    let args = self.comma_list("(", ")", elems, Some(pattern.span.end));
                    concat(vec![text(path_text(path)), args])
                }
            },
            PatternKind::Tuple(elements) => {
                let elems = elements.iter().map(Elem::Pattern).collect();
                self.comma_list("(", ")", elems, Some(pattern.span.end))
            }
            PatternKind::Record(fields) => {
                let elems = fields.iter().map(Elem::FieldPattern).collect();
                self.comma_list("{", "}", elems, Some(pattern.span.end))
            }
            PatternKind::Array { elements, rest } => {
                let mut elems: Vec<Elem> = elements.iter().map(Elem::Pattern).collect();
                elems.extend(rest.iter().map(|r| Elem::Rest(r)));
                self.comma_list("[", "]", elems, Some(pattern.span.end))
            }
            PatternKind::Or(alternatives) => {
                let mut parts = Vec::new();
                for (i, alternative) in alternatives.iter().enumerate() {
                    if i > 0 {
                        parts.push(text(" | "));
                    }
                    let doc = self.pattern(alternative);
                    let grouped = matches!(
                        alternative.kind,
                        PatternKind::As { .. } | PatternKind::Or(_)
                    );
                    parts.push(if grouped {
                        concat(vec![text("("), doc, text(")")])
                    } else {
                        doc
                    });
                }
                concat(parts)
            }
            PatternKind::As { pattern, name } => concat(vec![
                self.pattern(pattern),
                text(format!(" as {}", name.text)),
            ]),
        }
    }

    fn literal(&self, literal: &Literal) -> String {
        match &literal.kind {
            LiteralKind::Int {
                negative,
                digits,
                suffix,
            } => format!(
                "{}{digits}{}",
                if *negative { "-" } else { "" },
                suffix.map_or("", |s| s.as_str())
            ),
            LiteralKind::Float {
                negative,
                digits,
                suffix,
            } => format!(
                "{}{digits}{}",
                if *negative { "-" } else { "" },
                suffix.map_or("", |s| s.as_str())
            ),
            LiteralKind::String(_) | LiteralKind::Char(_) => self.literal_text(literal.span),
            LiteralKind::Bool(b) => b.to_string(),
        }
    }

    /// A type, on one line. Without `arrows`, as in a return type, a
    /// function type needs parentheses.
    fn type_expr(&self, ty: &TypeExpr, arrows: bool) -> String {
        match &ty.kind {
            TypeExprKind::Named { path, args } if args.is_empty() => path_text(path),
            TypeExprKind::Named { path, args } => {
                let args: Vec<String> = args.iter().map(|t| self.type_expr(t, true)).collect();
                format!("{}<{}>", path_text(path), args.join(", "))
            }
            TypeExprKind::Var(name) => name.text.clone(),
            TypeExprKind::Tuple(types) => {
                let types: Vec<String> = types.iter().map(|t| self.type_expr(t, true)).collect();
                format!("({})", types.join(", "))
            }
            TypeExprKind::Function { params, ret } => {
                let params = match params.as_slice() {
                    [one @ TypeExpr {
                        kind: TypeExprKind::Named { .. } | TypeExprKind::Var(_),
                        ..
                    }] => self.type_expr(one, true),
                    _ => {
                        let types: Vec<String> =
                            params.iter().map(|t| self.type_expr(t, true)).collect();
                        format!("({})", types.join(", "))
                    }
                };
                let s = format!("{params} => {}", self.type_expr(ret, true));
                if arrows {
                    s
                } else {
                    format!("({s})")
                }
            }
        }
    }
}

fn path_text(path: &Path) -> String {
    let names: Vec<&str> = path.segments.iter().map(|n| n.text.as_str()).collect();
    names.join(".")
}

fn type_params(params: &[Name]) -> String {
    if params.is_empty() {
        return String::new();
    }
    let names: Vec<&str> = params.iter().map(|n| n.text.as_str()).collect();
    format!("<{}>", names.join(", "))
}

/// `head`, then ` where 'a: Ord, 'b: Show` when there are bounds, then
/// `tail`. The clause breaks before `where` when the line would pass 80
/// columns, and each bound breaks onto its own line when those still
/// would not (FV41).
fn with_where(head: String, bounds: &[Bound], tail: &str) -> Doc {
    let mut parts = vec![text(head)];
    if !bounds.is_empty() {
        parts.push(where_doc(bounds));
    }
    if !tail.is_empty() {
        parts.push(text(tail));
    }
    concat(parts)
}

/// ` where 'a: Ord, 'b: Show`, from the current column.
fn where_doc(bounds: &[Bound]) -> Doc {
    let mut listed = Vec::new();
    for (i, bound) in bounds.iter().enumerate() {
        if i > 0 {
            listed.push(text(","));
            listed.push(line());
        }
        listed.push(text(format!(
            "{}: {}",
            bound.var.text,
            path_text(&bound.trait_name)
        )));
    }
    group(nest(concat(vec![
        line(),
        text("where "),
        group(concat(listed)),
    ])))
}

/// Whether `expr` starts with a `-` as it is written.
fn starts_with_minus(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Unary { op, .. } => *op == UnaryOp::Neg,
        ExprKind::Binary { lhs, .. } => starts_with_minus(lhs),
        _ => false,
    }
}

/// Removes `return` from the last statement of every function body, where
/// it adds nothing (§4): `return x` becomes `x`.
fn strip_returns(module: &mut SourceModule) {
    for item in &mut module.items {
        strip_item(item);
    }
}

fn strip_item(item: &mut Item) {
    match &mut item.kind {
        ItemKind::Let(binding) => strip_let(binding),
        ItemKind::LetRec(bindings) => bindings.iter_mut().for_each(|b| strip_expr(&mut b.value)),
        ItemKind::Module { items, .. }
        | ItemKind::Trait { members: items, .. }
        | ItemKind::Impl { items, .. }
        | ItemKind::Derive(DeriveItem { items, .. }) => items.iter_mut().for_each(strip_item),
        ItemKind::LetDecl { .. } | ItemKind::Type(_) | ItemKind::Open(_) | ItemKind::Include(_) => {
        }
    }
}

fn strip_let(binding: &mut Let) {
    strip_expr(&mut binding.value);
    if let Some(block) = &mut binding.else_block {
        strip_expr(block);
    }
}

fn strip_args(args: &mut [Arg]) {
    for arg in args {
        if let ArgKind::Positional(e) | ArgKind::Labeled { value: Some(e), .. } = &mut arg.kind {
            strip_expr(e);
        }
    }
}

fn strip_expr(expr: &mut Expr) {
    match &mut expr.kind {
        ExprKind::Function(function) => {
            for param in &mut function.params {
                if let ParamKind::Labeled {
                    default: Some(ParamDefault::Value(value)),
                    ..
                } = &mut param.kind
                {
                    strip_expr(value);
                }
            }
            strip_expr(&mut function.body);
            if let ExprKind::Block(stmts) = &mut function.body.kind {
                let alone = stmts.len() == 1;
                if let Some(last) = stmts.last_mut() {
                    if let StmtKind::Expr(Expr {
                        kind: ExprKind::Return(value),
                        ..
                    }) = &mut last.kind
                    {
                        // `return -1` after another statement stays: `-1`
                        // would go on from the line before.
                        if let Some(value) = value.take_if(|v| alone || !starts_with_minus(v)) {
                            last.kind = StmtKind::Expr(*value);
                        }
                    }
                }
            }
        }
        ExprKind::Block(stmts) => {
            for stmt in stmts {
                match &mut stmt.kind {
                    StmtKind::Let(binding) => strip_let(binding),
                    StmtKind::LetRec(bindings) => {
                        bindings.iter_mut().for_each(|b| strip_expr(&mut b.value))
                    }
                    StmtKind::Open(_) => {}
                    StmtKind::Expr(e) => strip_expr(e),
                }
            }
        }
        ExprKind::Template(parts) => {
            for part in parts {
                if let TemplatePart::Expr(e) = part {
                    strip_expr(e);
                }
            }
        }
        ExprKind::Record { spread, fields } => {
            if let Some(spread) = spread {
                strip_expr(spread);
            }
            for field in fields {
                if let Some(value) = &mut field.value {
                    strip_expr(value);
                }
            }
        }
        ExprKind::Tuple(elements) | ExprKind::Array(elements) => {
            elements.iter_mut().for_each(strip_expr)
        }
        ExprKind::Call { callee, args } => {
            strip_expr(callee);
            strip_args(args);
        }
        ExprKind::Field { value, .. } | ExprKind::Try(value) => strip_expr(value),
        ExprKind::Unary { operand, .. } => strip_expr(operand),
        ExprKind::Index { value, index } => {
            strip_expr(value);
            strip_expr(index);
        }
        ExprKind::Pipe { value, func, args } => {
            strip_expr(value);
            strip_expr(func);
            if let Some(args) = args {
                strip_args(args);
            }
        }
        ExprKind::Binary { lhs, rhs, .. } => {
            strip_expr(lhs);
            strip_expr(rhs);
        }
        ExprKind::Assign { target, value } => {
            strip_expr(target);
            strip_expr(value);
        }
        ExprKind::If {
            cond,
            then_block,
            else_branch,
        } => {
            strip_expr(cond);
            strip_expr(then_block);
            if let Some(e) = else_branch {
                strip_expr(e);
            }
        }
        ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
            strip_expr(value);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    strip_expr(guard);
                }
                strip_expr(&mut arm.body);
            }
        }
        ExprKind::For { iter, body, .. } => {
            match iter {
                ForIter::Range { start, end, .. } => {
                    strip_expr(start);
                    strip_expr(end);
                }
                ForIter::Each(items) => strip_expr(items),
            }
            strip_expr(body);
        }
        ExprKind::While { cond, body } => {
            strip_expr(cond);
            strip_expr(body);
        }
        ExprKind::Return(Some(value)) => strip_expr(value),
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Return(None) => {}
    }
}
