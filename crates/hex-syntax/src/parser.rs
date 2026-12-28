//! Turns tokens into a syntax tree (reference sections 4–9).
//!
//! Each parse function reports its own errors and returns `Err(Reported)`;
//! the item loop then skips ahead to the next item, so one mistake gives
//! one error instead of a cascade.

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::lexer::{lex, unquote};
use crate::source::{SourceFile, Span};
use crate::token::{Comment, CommentKind, Token, TokenKind};

/// The syntax tree of one file, plus every lexer and parser error.
#[derive(Debug)]
pub struct Parsed {
    pub module: SourceModule,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parses `file` on a thread of its own with a large stack, so that the
/// nesting limit ([`MAX_DEPTH`]) does not depend on the caller's stack.
pub fn parse(file: &SourceFile) -> Parsed {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("hex-parse".to_string())
            .stack_size(PARSER_STACK)
            .spawn_scoped(scope, || parse_here(file))
            .expect("failed to start the parser thread")
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn parse_here(file: &SourceFile) -> Parsed {
    let lexed = lex(file);
    let multiline = lexed.multiline;
    let lex_errors = lexed.diagnostics.iter().map(|d| d.primary.span).collect();
    let comments = lexed.comments;
    let doc_used = vec![false; comments.len()];
    let mut parser = Parser {
        file,
        tokens: lexed.tokens,
        comments,
        doc_used,
        doc_from: file.full_span().start,
        pos: 0,
        diagnostics: lexed.diagnostics,
        lex_errors,
        depth: 0,
        too_deep: false,
        newlines: true,
        stmt_start: 0,
        no_record: false,
        no_lambda: false,
    };
    let doc = parser.module_doc();
    let items = parser.items(false);
    parser.warn_unused_docs();
    let mut diagnostics = parser.diagnostics;
    note_open_backtick(file, &multiline, &mut diagnostics);
    Parsed {
        module: SourceModule { doc, items },
        diagnostics,
    }
}

/// A template string that is never closed takes the next backtick as its
/// end (D325), so the first error is often on that backtick's line, after
/// it. The first error of the file then names where the template opens,
/// which is where its closing backtick is missing.
fn note_open_backtick(
    file: &SourceFile,
    multiline: &[(Span, Span)],
    diagnostics: &mut [Diagnostic],
) {
    use crate::diagnostic::Severity;
    let Some(first) = (diagnostics.iter_mut())
        .filter(|d| d.severity == Severity::Error)
        .min_by_key(|d| d.primary.span.start)
    else {
        return;
    };
    let at = first.primary.span.start;
    let line = file.line_col(at).line;
    let Some((open, _)) = (multiline.iter())
        .rfind(|(_, close)| close.end <= at && file.line_col(close.start).line == line)
    else {
        return;
    };
    let opened = file.line_col(open.start).line;
    first.secondary.push(crate::diagnostic::Label {
        span: *open,
        message: format!(
            "this template string runs to the backtick on line {line}; if it ends on line \
             {opened}, its closing backtick is missing"
        ),
    });
}

/// How deeply expressions, patterns and types may nest: far beyond real
/// code. A level takes about 20 KiB of stack in a debug build.
const MAX_DEPTH: usize = 256;

/// The parser thread's stack: room for [`MAX_DEPTH`] levels in a debug
/// build, with plenty to spare.
const PARSER_STACK: usize = 64 * 1024 * 1024;

/// An error that has already been added to the diagnostics.
struct Reported;

type PResult<T> = Result<T, Reported>;

struct Parser<'a> {
    file: &'a SourceFile,
    /// Owned so that `>=` can be split in two after a type (see `close_angle`).
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    /// `comments[i]` was attached to an item.
    doc_used: Vec<bool>,
    /// Doc comments before this offset belong to an earlier item.
    doc_from: u32,
    pos: usize,
    diagnostics: Vec<Diagnostic>,
    /// Where the lexer reported errors, such as a stray `&`.
    lex_errors: Vec<Span>,
    /// How many expressions, patterns and types enclose the current one.
    depth: usize,
    /// Whether "nested too deeply" was reported, so it is reported once.
    too_deep: bool,
    /// Whether a newline ends the current expression. True at the top level
    /// and in blocks, false inside `()` and `[]` (reference §1).
    newlines: bool,
    /// The token that starts the current statement. A token on a new line
    /// there is reported as itself, not as "end of line".
    stmt_start: usize,
    /// In the head of `if`, `while`, `switch` and `for`, a `{` ends the
    /// head, so a record literal there needs parentheses (D3).
    no_record: bool,
    /// In a `switch` guard, `x => ...` is the end of the guard, not a
    /// function.
    no_lambda: bool,
}

/// What a `let` parses into.
enum LetForm {
    Let(Box<Let>),
    Rec(Vec<RecBinding>),
    /// `let name: t where 'a: Ord` without a value, at the top level.
    Decl(Name, TypeExpr, Vec<Bound>),
}

/// Tokens that can start an item. After an error the parser skips ahead to
/// one of these at the start of a line.
const ITEM_STARTS: &[TokenKind] = &[
    TokenKind::At,
    TokenKind::Pub,
    TokenKind::Let,
    TokenKind::Type,
    TokenKind::Opaque,
    TokenKind::Module,
    TokenKind::Open,
    TokenKind::Include,
    TokenKind::Trait,
    TokenKind::Impl,
    TokenKind::Derive,
];

impl Parser<'_> {
    // Token helpers.

    fn peek(&self) -> Token {
        self.tokens[self.pos]
    }

    fn nth(&self, n: usize) -> Token {
        self.tokens[(self.pos + n).min(self.tokens.len() - 1)]
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.peek().kind == kind
    }

    fn bump(&mut self) -> Token {
        let token = self.peek();
        if token.kind != TokenKind::Eof {
            self.pos += 1;
        }
        token
    }

    fn eat(&mut self, kind: TokenKind) -> Option<Token> {
        self.at(kind).then(|| self.bump())
    }

    fn text(&self, token: Token) -> &str {
        self.file.slice(token.span)
    }

    fn name(&self, token: Token) -> Name {
        Name {
            text: self.text(token).to_string(),
            span: token.span,
        }
    }

    fn bump_name(&mut self) -> Name {
        let token = self.bump();
        self.name(token)
    }

    /// Whether the current token continues the line, so postfix forms such
    /// as calls may apply to what came before.
    fn same_line(&self) -> bool {
        !self.peek().newline_before || !self.newlines
    }

    /// Runs `f` inside brackets (newlines not significant) or a block
    /// (significant). Head and guard restrictions do not reach inside.
    fn with_newlines<T>(&mut self, significant: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = (self.newlines, self.no_record, self.no_lambda);
        self.newlines = significant;
        self.no_record = false;
        self.no_lambda = false;
        let result = f(self);
        (self.newlines, self.no_record, self.no_lambda) = saved;
        result
    }

    /// The head of `if`, `while`, `switch` or `for`, which ends at `{`.
    fn head_expr(&mut self) -> PResult<Expr> {
        let saved = std::mem::replace(&mut self.no_record, true);
        let result = self.expr();
        self.no_record = saved;
        result
    }

    /// Whether a `;` comes right before the current token. The lexer has
    /// reported it already (D2), so the parser treats it as a line break.
    fn semicolon_before(&self) -> bool {
        let between = Span::new(self.prev_end(), self.peek().span.start);
        self.file.slice(between).contains(';')
    }

    /// Runs `f` one nesting level deeper. Past [`MAX_DEPTH`] levels it
    /// reports an error instead, so deeply nested input cannot overflow the
    /// stack.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        if self.depth >= MAX_DEPTH {
            if !self.too_deep {
                self.too_deep = true;
                let diagnostic = Diagnostic::error("this is nested too deeply", self.peek().span)
                    .with_label(format!("more than {MAX_DEPTH} levels deep"))
                    .with_help("split the expression into smaller parts with `let`");
                self.report(diagnostic);
            }
            return Err(Reported);
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    /// Where the last consumed token ends.
    fn prev_end(&self) -> u32 {
        match self.pos {
            0 => 0,
            pos => self.tokens[pos - 1].span.end,
        }
    }

    /// The span from `start` to the end of the last consumed token.
    fn since(&self, start: Span) -> Span {
        Span::new(start.start, self.prev_end().max(start.start))
    }

    // Errors.

    /// Reports that `expected` was wanted where the current token is.
    fn expected(&mut self, expected: &str) -> Reported {
        self.report(self.expected_error(expected))
    }

    /// "expected X, found Y". In the middle of a construct, a token on the
    /// next line is reported as the end of this line, at the end of the last
    /// token, since that is where something is missing.
    fn expected_error(&self, expected: &str) -> Diagnostic {
        self.expected_error_with(expected, true)
    }

    fn expected_error_with(&self, expected: &str, mid_construct: bool) -> Diagnostic {
        let token = self.peek();
        let (found, span) = if token.kind == TokenKind::Eof {
            ("end of file".to_string(), Span::empty(self.prev_end()))
        } else if token.newline_before
            && mid_construct
            && self.newlines
            && self.pos != self.stmt_start
        {
            ("end of line".to_string(), Span::empty(self.prev_end()))
        } else {
            let found = match token.kind {
                TokenKind::String
                | TokenKind::Template
                | TokenKind::TemplateHead
                | TokenKind::TemplateMiddle
                | TokenKind::TemplateTail => "a string".to_string(),
                TokenKind::Char => "a character".to_string(),
                _ => format!("`{}`", self.text(token)),
            };
            (found, token.span)
        };
        Diagnostic::error(format!("expected {expected}, found {found}"), span)
            .with_label(format!("expected {expected}"))
    }

    /// Adds `diagnostic`, unless it is about the current token and the
    /// lexer already reported a character just before it: `a & b` gives one
    /// error for `&`, not a second one for `b`.
    fn report(&mut self, diagnostic: Diagnostic) -> Reported {
        let gap = Span::new(self.prev_end(), self.peek().span.start.max(self.prev_end()));
        let at_current = diagnostic.primary.span == self.peek().span
            || diagnostic.primary.span == Span::empty(self.prev_end());
        let after_lex_error = self
            .lex_errors
            .iter()
            .any(|span| span.start >= gap.start && span.end <= gap.end);
        if !(at_current && after_lex_error) {
            self.diagnostics.push(diagnostic);
        }
        Reported
    }

    fn expect(&mut self, kind: TokenKind, expected: &str) -> PResult<Token> {
        self.eat(kind).ok_or_else(|| self.expected(expected))
    }

    /// Skips to the next token that starts an item on a new line, or to the
    /// `}` that ends the enclosing module. Brackets opened since the failed
    /// item began (at token `item_start`) are skipped as a whole, so a `let`
    /// inside them is not taken for an item. One exception: in a file's top
    /// level, an item keyword in the first column always starts an item,
    /// so a bracket left open does not swallow the rest of the file.
    fn recover(&mut self, in_module: bool, item_start: usize) {
        let mut depth = 0usize;
        for token in &self.tokens[item_start..self.pos] {
            depth = bracket_depth(depth, token.kind);
        }
        loop {
            let token = self.peek();
            let starts_item = token.newline_before && ITEM_STARTS.contains(&token.kind);
            match token.kind {
                TokenKind::Eof => return,
                TokenKind::RBrace if depth == 0 && in_module => return,
                _ if starts_item && depth == 0 => return,
                _ if starts_item && !in_module && self.file.line_col(token.span.start).col == 1 => {
                    return
                }
                kind => depth = bracket_depth(depth, kind),
            }
            self.bump();
        }
    }

    // Items.

    /// Items up to the end of the file, or up to the `}` of a module.
    fn items(&mut self, in_module: bool) -> Vec<Item> {
        let mut items = Vec::new();
        loop {
            match self.peek().kind {
                TokenKind::Eof => break,
                TokenKind::RBrace if in_module => break,
                _ => {}
            }
            let start = self.pos;
            match self.item() {
                Ok(item) => {
                    self.doc_from = item.span.end;
                    items.push(item);
                    if self.end_of_item(in_module).is_err() {
                        self.recover(in_module, start);
                    }
                }
                Err(Reported) => {
                    if self.pos == start {
                        self.bump();
                    }
                    self.recover(in_module, start);
                }
            }
        }
        items
    }

    /// An item must be followed by a new line, the end of the file, or the
    /// `}` of its module.
    fn end_of_item(&mut self, in_module: bool) -> PResult<()> {
        let token = self.peek();
        let ends = token.kind == TokenKind::Eof
            || token.newline_before
            || (in_module && token.kind == TokenKind::RBrace)
            || self.semicolon_before();
        if ends {
            return Ok(());
        }
        let diagnostic = self
            .expected_error("a new line after this item")
            .with_help("start the next item on its own line");
        Err(self.report(diagnostic))
    }

    fn item(&mut self) -> PResult<Item> {
        let start = self.peek().span;
        let mut decorators = Vec::new();
        while self.at(TokenKind::At) {
            decorators.push(self.decorator()?);
        }
        // A doc comment sits directly above the item, or between its
        // decorators and the keyword (T111).
        let head = self.peek().span.start;
        let doc = self.find_doc(head).or_else(|| {
            if head == start.start {
                None
            } else {
                self.find_doc(start.start)
            }
        });
        let visibility = self.visibility()?;
        let kind = match self.peek().kind {
            TokenKind::Let => match self.let_binding(true)? {
                LetForm::Let(binding) => ItemKind::Let(*binding),
                LetForm::Rec(bindings) => ItemKind::LetRec(bindings),
                LetForm::Decl(name, annotation, bounds) => ItemKind::LetDecl {
                    name,
                    annotation,
                    bounds,
                },
            },
            TokenKind::Type => ItemKind::Type(self.type_item(false)?),
            TokenKind::Opaque => {
                self.bump();
                if !self.at(TokenKind::Type) {
                    let diagnostic = self
                        .expected_error("`type` after `opaque`")
                        .with_help("only types can be opaque, as in `pub opaque type id = int`");
                    return Err(self.report(diagnostic));
                }
                ItemKind::Type(self.type_item(true)?)
            }
            TokenKind::Module => self.module_item()?,
            TokenKind::Trait => self.trait_item()?,
            TokenKind::Impl => self.impl_item()?,
            TokenKind::Derive => self.derive_item()?,
            TokenKind::Open | TokenKind::Include => {
                let keyword = self.bump();
                if visibility != Visibility::Private {
                    let text = self.text(keyword).to_string();
                    self.report(
                        Diagnostic::error(format!("`{text}` cannot be `pub`"), start)
                            .with_label("remove this `pub`")
                            .with_help(format!(
                                "`{text}` only affects the current file, so it is never exported"
                            )),
                    );
                }
                let path = self.module_path()?;
                if keyword.kind == TokenKind::Open {
                    ItemKind::Open(path)
                } else {
                    ItemKind::Include(path)
                }
            }
            _ => {
                // Items start lines, so report the token itself.
                let token = self.peek();
                let other_language = token.kind == TokenKind::LowerIdent
                    && matches!(self.text(token), "function" | "fun" | "fn" | "func" | "def");
                let help = if other_language {
                    "functions are values bound with `let`: `let add = (a, b) => a + b`"
                } else {
                    "a file holds `let`, `type`, `module`, `open` and `include` items; \
                     put other code inside a function such as `main`"
                };
                let diagnostic = self.expected_error_with("an item", false).with_help(help);
                return Err(self.report(diagnostic));
            }
        };
        if let Some((_, indexes)) = &doc {
            for &index in indexes {
                self.doc_used[index] = true;
            }
        }
        Ok(Item {
            decorators,
            doc: doc.map(|(span, _)| span),
            visibility,
            kind,
            span: self.since(start),
        })
    }

    /// The `/*** */` comment before the first token of the file: the
    /// documentation of the file's module (D103).
    fn module_doc(&mut self) -> Option<Span> {
        let first_token = self.tokens.first().map(|token| token.span.start)?;
        let index = self
            .comments
            .iter()
            .position(|comment| comment.kind == CommentKind::ModuleDoc)?;
        let comment = self.comments[index];
        if comment.span.start > first_token {
            return None;
        }
        self.doc_used[index] = true;
        Some(comment.span)
    }

    /// The `/** */` comment that ends at `at`, with only whitespace and at
    /// most one newline between it and `at`. A blank line, or any other
    /// comment in between, means there is none.
    fn find_doc(&self, at: u32) -> Option<(Span, Vec<usize>)> {
        let (index, comment) = self
            .comments
            .iter()
            .enumerate()
            .rev()
            .find(|(_, comment)| comment.span.end <= at)?;
        if comment.span.start < self.doc_from
            || comment.kind != CommentKind::Doc
            || !self.tight(comment.span.end, at)
        {
            return None;
        }
        Some((comment.span, vec![index]))
    }

    /// Whether `from..to` is whitespace with at most one newline.
    fn tight(&self, from: u32, to: u32) -> bool {
        if from > to {
            return false;
        }
        let gap = self.file.slice(Span::new(from, to));
        gap.chars().all(char::is_whitespace)
            && gap.bytes().filter(|byte| *byte == b'\n').count() < 2
    }

    /// Doc comments that document nothing: a `/** */` inside a function,
    /// before a blank line, or with nothing after it, and a `/*** */` that
    /// is not at the top of the file.
    fn warn_unused_docs(&mut self) {
        for index in 0..self.comments.len() {
            let comment = self.comments[index];
            if self.doc_used[index] {
                continue;
            }
            let diagnostic = match comment.kind {
                CommentKind::Doc => Diagnostic::warning(
                    "this doc comment is not followed by an item or a constructor",
                    comment.span,
                )
                .with_label("nothing for this comment to document")
                .with_help(
                    "put it on the line above the item or constructor it documents, with \
                         no blank line in between; `/* */` is a comment that documents nothing",
                ),
                CommentKind::ModuleDoc => Diagnostic::warning(
                    "this module doc comment is not at the top of the file",
                    comment.span,
                )
                .with_label("`/***` documents the file's module")
                .with_help(
                    "move it above the first item of the file, or write `/** */` to document \
                     the item below it",
                ),
                CommentKind::Line | CommentKind::Block => continue,
            };
            self.diagnostics.push(diagnostic);
        }
    }

    /// `pub`, `pub(package)`, or nothing.
    fn visibility(&mut self) -> PResult<Visibility> {
        if self.eat(TokenKind::Pub).is_none() {
            return Ok(Visibility::Private);
        }
        if !self.at(TokenKind::LParen) || !self.same_line() {
            return Ok(Visibility::Public);
        }
        self.bump();
        let token = self.peek();
        if token.kind != TokenKind::LowerIdent || self.text(token) != "package" {
            let diagnostic = self
                .expected_error("`package`")
                .with_help("the only restricted visibility is `pub(package)`");
            return Err(self.report(diagnostic));
        }
        self.bump();
        self.expect(TokenKind::RParen, "`)`")?;
        Ok(Visibility::Package)
    }

    /// `@name`, `@Json.key`, `@name(arg, ...)`. An attribute of a derive is
    /// named after it, so its segments may start with a capital (D151).
    fn decorator(&mut self) -> PResult<Decorator> {
        let at = self.bump();
        let mut segments = vec![self.decorator_segment("a decorator name after `@`")?];
        while self.at(TokenKind::Dot) {
            self.bump();
            segments.push(self.decorator_segment("a name after `.`")?);
        }
        let name = Path {
            span: segments[0]
                .span
                .to(segments.last().expect("one segment").span),
            segments,
        };
        let mut labeled: Vec<LabeledArg> = Vec::new();
        let args = if self.at(TokenKind::LParen) && self.same_line() {
            let open = self.bump();
            let items = self.comma_list(TokenKind::RParen, "`)`", open, Self::decorator_arg)?;
            let mut args = Vec::new();
            for item in items {
                match item {
                    Ok(arg) => {
                        if let Some(before) = labeled.last() {
                            let diagnostic = Diagnostic::error(
                                "a positional argument after a labeled one",
                                arg.span,
                            )
                            .with_label("positional")
                            .with_secondary(before.span, "labeled")
                            .with_help(
                                "write the labeled arguments last, as in `@min(0, ~message=\"...\")`",
                            );
                            self.report(diagnostic);
                        }
                        args.push(arg);
                    }
                    Err(arg) => labeled.push(arg),
                }
            }
            Some(args)
        } else {
            None
        };
        Ok(Decorator {
            name,
            args,
            labeled,
            span: self.since(at.span),
        })
    }

    /// One argument of a decorator: an expression, or `~label=value`
    /// (T458).
    fn decorator_arg(&mut self) -> PResult<Result<Expr, LabeledArg>> {
        if !self.at(TokenKind::Tilde) {
            return Ok(Ok(self.expr()?));
        }
        let start = self.bump().span;
        let label = self.lower_name("a label name after `~`")?;
        if self.eat(TokenKind::Eq).is_none() {
            let diagnostic = self
                .expected_error("`=` after the label")
                .with_help(format!(
                    "write `~{0}=value`; a decorator does not take `~{0}` alone",
                    label.text
                ));
            return Err(self.report(diagnostic));
        }
        let value = self.expr()?;
        Ok(Err(LabeledArg {
            label,
            value,
            span: self.since(start),
        }))
    }

    fn decorator_segment(&mut self, expected: &str) -> PResult<Name> {
        if self.at(TokenKind::UpperIdent) {
            let token = self.bump();
            return Ok(self.name(token));
        }
        self.lower_name(expected)
    }

    fn lower_name(&mut self, expected: &str) -> PResult<Name> {
        let token = self.expect(TokenKind::LowerIdent, expected)?;
        Ok(self.name(token))
    }

    /// The name bound by a `let` or `type`, which must be lowercase.
    fn binding_name(&mut self, what: &str, example: &str) -> PResult<Name> {
        let token = self.peek();
        if token.kind == TokenKind::LowerIdent {
            self.bump();
            return Ok(self.name(token));
        }
        let mut diagnostic = self.expected_error(&format!("a {what} name"));
        if token.kind == TokenKind::UpperIdent && !token.newline_before {
            diagnostic = diagnostic.with_help(format!(
                "{what} names start with a lowercase letter, as in `{example}`"
            ));
        }
        Err(self.report(diagnostic))
    }

    /// `let name: t = value` or `let mut name = value`.
    fn let_binding(&mut self, top_level: bool) -> PResult<LetForm> {
        self.bump();
        if self.eat(TokenKind::Rec).is_some() {
            return self.let_rec().map(LetForm::Rec);
        }
        let mutable = self.eat(TokenKind::Mut);
        if let (Some(token), true) = (mutable, top_level) {
            self.report(
                Diagnostic::error("`let mut` is only allowed inside functions", token.span)
                    .with_label("top-level values never change")
                    .with_help("remove `mut`, or move the variable into a function"),
            );
        }
        let pattern = self.pattern()?;
        let annotation = match self.eat(TokenKind::Colon) {
            Some(_) => Some(self.type_expr()?),
            None => None,
        };
        if let (true, None, Some(annotation), PatternKind::Var(name)) =
            (top_level, mutable, &annotation, &pattern.kind)
        {
            if !self.at(TokenKind::Eq) {
                let bounds = self.where_clause()?;
                return Ok(LetForm::Decl(name.clone(), annotation.clone(), bounds));
            }
        }
        if !self.at(TokenKind::Eq) {
            let mut diagnostic = self.expected_error("`=`");
            if self.at(TokenKind::EqEq) {
                diagnostic =
                    diagnostic.with_help("bind a value with `=`; `==` compares two values");
            }
            return Err(self.report(diagnostic));
        }
        self.bump();
        let value = self.expr()?;
        let else_block = match self.eat(TokenKind::Else) {
            Some(else_token) => {
                if top_level {
                    self.report(
                        Diagnostic::error(
                            "`let ... else` is only allowed inside functions",
                            else_token.span,
                        )
                        .with_label("the else block must leave a function or loop")
                        .with_help("use `switch` to handle the other cases"),
                    );
                }
                Some(Box::new(self.block("`{` after `else`")?))
            }
            None => None,
        };
        Ok(LetForm::Let(Box::new(Let {
            mutable: mutable.is_some(),
            pattern,
            annotation,
            value,
            else_block,
        })))
    }

    /// `f = ... and g = ...`, after `let rec`.
    fn let_rec(&mut self) -> PResult<Vec<RecBinding>> {
        let mut bindings = Vec::new();
        loop {
            let name = self.binding_name("function", "let rec loop = ...")?;
            let annotation = match self.eat(TokenKind::Colon) {
                Some(_) => Some(self.type_expr()?),
                None => None,
            };
            self.expect(TokenKind::Eq, "`=`")?;
            let value = self.expr()?;
            bindings.push(RecBinding {
                span: self.since(name.span),
                name,
                annotation,
                value,
            });
            if self.eat(TokenKind::And).is_none() {
                return Ok(bindings);
            }
        }
    }

    /// A pattern (reference §6): alternatives joined by `|`, then an
    /// optional `as name` for the whole.
    fn pattern(&mut self) -> PResult<Pattern> {
        self.nested(Self::pattern_inner)
    }

    fn pattern_inner(&mut self) -> PResult<Pattern> {
        let first = self.pattern_primary()?;
        let mut pattern = if self.at(TokenKind::Pipe) {
            let mut alternatives = vec![first];
            while self.eat(TokenKind::Pipe).is_some() {
                alternatives.push(self.pattern_primary()?);
            }
            let span = self.since(alternatives[0].span);
            Pattern {
                kind: PatternKind::Or(alternatives),
                span,
            }
        } else {
            first
        };
        if self.eat(TokenKind::As).is_some() {
            let name = self.lower_name("a name after `as`")?;
            pattern = Pattern {
                span: pattern.span.to(name.span),
                kind: PatternKind::As {
                    pattern: Box::new(pattern),
                    name,
                },
            };
        }
        Ok(pattern)
    }

    fn pattern_primary(&mut self) -> PResult<Pattern> {
        let token = self.peek();
        let kind = match token.kind {
            TokenKind::Underscore => {
                self.bump();
                PatternKind::Wildcard
            }
            TokenKind::LowerIdent => {
                self.bump();
                PatternKind::Var(self.name(token))
            }
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::String
            | TokenKind::Char
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Minus => return self.literal_pattern(),
            TokenKind::Template | TokenKind::TemplateHead => {
                let diagnostic =
                    Diagnostic::error("a template string cannot be a pattern", token.span)
                        .with_label("template string")
                        .with_help("match a plain string such as `\"GET\"`, or use a guard");
                return Err(self.report(diagnostic));
            }
            TokenKind::UpperIdent => self.constructor_pattern()?,
            TokenKind::LParen => return self.with_newlines(false, |p| p.paren_pattern()),
            TokenKind::LBrace => {
                let open = self.bump();
                let fields =
                    self.comma_list(TokenKind::RBrace, "`}`", open, Self::field_pattern)?;
                PatternKind::Record(fields)
            }
            TokenKind::LBracket => self.with_newlines(false, |p| p.array_pattern())?,
            _ => return Err(self.expected("a pattern")),
        };
        Ok(Pattern {
            kind,
            span: self.since(token.span),
        })
    }

    /// A literal, or a range of two: `'a'..'z'`, `-5..5`.
    fn literal_pattern(&mut self) -> PResult<Pattern> {
        let start = self.literal()?;
        if self.eat(TokenKind::DotDot).is_none() {
            return Ok(Pattern {
                span: start.span,
                kind: PatternKind::Literal(start),
            });
        }
        let end = self.literal()?;
        let rangeable = |literal: &Literal| {
            matches!(literal.kind, LiteralKind::Int { .. } | LiteralKind::Char(_))
        };
        let same_kind = std::mem::discriminant(&start.kind) == std::mem::discriminant(&end.kind);
        if !(rangeable(&start) && rangeable(&end) && same_kind) {
            self.report(
                Diagnostic::error(
                    "a range needs two integers or two characters",
                    start.span.to(end.span),
                )
                .with_label("not a range of integers or characters")
                .with_help("write a range as `1..9` or `'a'..'z'`"),
            );
        }
        Ok(Pattern {
            span: start.span.to(end.span),
            kind: PatternKind::Range { start, end },
        })
    }

    /// `42`, `-1`, `1.5`, `"GET"`, `'a'`, `true`.
    fn literal(&mut self) -> PResult<Literal> {
        let start = self.peek().span;
        let negative = self.eat(TokenKind::Minus).is_some();
        let token = self.peek();
        let number = |text: &str, suffix_len: usize| text[..text.len() - suffix_len].to_string();
        let kind = match token.kind {
            TokenKind::Int(suffix) => LiteralKind::Int {
                negative,
                digits: number(self.text(token), suffix.map_or(0, |s| s.as_str().len())),
                suffix,
            },
            TokenKind::Float(suffix) => LiteralKind::Float {
                negative,
                digits: number(self.text(token), suffix.map_or(0, |s| s.as_str().len())),
                suffix,
            },
            _ if negative => return Err(self.expected("a number after `-`")),
            TokenKind::String => LiteralKind::String(unquote(self.text(token))),
            TokenKind::Char => {
                let value = unquote(self.text(token)).chars().next();
                LiteralKind::Char(value.unwrap_or(char::REPLACEMENT_CHARACTER))
            }
            TokenKind::True | TokenKind::False => LiteralKind::Bool(token.kind == TokenKind::True),
            _ => return Err(self.expected("a literal")),
        };
        self.bump();
        Ok(Literal {
            kind,
            span: self.since(start),
        })
    }

    /// `None`, `Http.Get`, `Some(x)`, `Ok()`.
    fn constructor_pattern(&mut self) -> PResult<PatternKind> {
        let start = self.peek().span;
        let mut segments = vec![self.bump_name()];
        while self.at(TokenKind::Dot) && self.same_line() {
            self.bump();
            let token = self.peek();
            if token.kind != TokenKind::UpperIdent {
                let diagnostic = self
                    .expected_error("a constructor name")
                    .with_help("patterns match constructors such as `Http.Get`, not values");
                return Err(self.report(diagnostic));
            }
            segments.push(self.bump_name());
        }
        let path = Path {
            segments,
            span: self.since(start),
        };
        let args = if self.at(TokenKind::LParen) && self.same_line() {
            let open = self.bump();
            Some(self.comma_list(TokenKind::RParen, "`)`", open, Self::pattern)?)
        } else {
            None
        };
        Ok(PatternKind::Constructor { path, args })
    }

    /// `()`, `(p)` or `(a, b, ...)`.
    fn paren_pattern(&mut self) -> PResult<Pattern> {
        let open = self.bump();
        if self.eat(TokenKind::RParen).is_some() {
            return Ok(Pattern {
                kind: PatternKind::Unit,
                span: self.since(open.span),
            });
        }
        let first = self.pattern()?;
        if self.eat(TokenKind::Comma).is_none() {
            self.close(TokenKind::RParen, "`)`", open)?;
            return Ok(Pattern {
                kind: first.kind,
                span: self.since(open.span),
            });
        }
        let mut elements = vec![first];
        elements.extend(self.comma_list(TokenKind::RParen, "`)`", open, Self::pattern)?);
        if elements.len() < 2 {
            self.report(
                Diagnostic::error("a tuple needs at least two elements", elements[0].span)
                    .with_label("only one element")
                    .with_help("remove the `,`, or add another element"),
            );
        }
        Ok(Pattern {
            kind: PatternKind::Tuple(elements),
            span: self.since(open.span),
        })
    }

    /// `name: pattern`, or `name` alone.
    fn field_pattern(&mut self) -> PResult<FieldPattern> {
        if let Some(dots) = self.eat(TokenKind::DotDotDot) {
            let diagnostic =
                Diagnostic::error("`...` is not needed in a record pattern", dots.span)
                    .with_label("remove this")
                    .with_help("a record pattern ignores the fields it does not list");
            return Err(self.report(diagnostic));
        }
        let name = self.field_name_in_record()?;
        let pattern = match self.eat(TokenKind::Colon) {
            Some(_) => Some(self.pattern()?),
            None => None,
        };
        Ok(FieldPattern {
            span: self.since(name.span),
            name,
            pattern,
        })
    }

    /// `[a, b]` or `[first, ...rest]`; the rest is a name or `_`.
    fn array_pattern(&mut self) -> PResult<PatternKind> {
        let open = self.bump();
        let mut elements = Vec::new();
        let mut rest: Option<Box<Pattern>> = None;
        while !self.at(TokenKind::RBracket) {
            if let Some(dots) = self.eat(TokenKind::DotDotDot) {
                let token = self.peek();
                let kind = match token.kind {
                    TokenKind::LowerIdent => PatternKind::Var(self.name(token)),
                    TokenKind::Underscore => PatternKind::Wildcard,
                    _ => return Err(self.expected("a name or `_` after `...`")),
                };
                self.bump();
                if rest.is_some() {
                    self.report(
                        Diagnostic::error(
                            "an array pattern has at most one `...`",
                            self.since(dots.span),
                        )
                        .with_label("second rest"),
                    );
                }
                rest = Some(Box::new(Pattern {
                    kind,
                    span: token.span,
                }));
            } else {
                let element = self.pattern()?;
                if let Some(rest) = &rest {
                    self.report(
                        Diagnostic::error("the `...` rest must come last", element.span)
                            .with_label("after the rest")
                            .with_secondary(rest.span, "rest")
                            .with_help("write the rest at the end, as in `[first, ...rest]`"),
                    );
                }
                elements.push(element);
            }
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.close(TokenKind::RBracket, "`,` or `]`", open)?;
        Ok(PatternKind::Array { elements, rest })
    }

    /// `type name<'a> = ...`, after `opaque` if any. `type rec` may join
    /// several definitions with `and`, which may start a new line.
    fn type_item(&mut self, opaque: bool) -> PResult<TypeItem> {
        self.bump();
        let rec_ = self.eat(TokenKind::Rec).is_some();
        let mut defs = vec![self.type_def()?];
        while let Some(and) = self.eat(TokenKind::And) {
            if !rec_ {
                self.report(
                    Diagnostic::error("`and` joins types only in a `type rec`", and.span)
                        .with_label("`and` without `rec`")
                        .with_help("write `type rec a = ... and b = ...`"),
                );
            }
            // Each type after `and` has decorators of its own (R25, D368).
            let mut decorators = Vec::new();
            while self.at(TokenKind::At) {
                decorators.push(self.decorator()?);
            }
            let mut def = self.type_def()?;
            def.decorators = decorators;
            defs.push(def);
        }
        Ok(TypeItem { opaque, rec_, defs })
    }

    /// `name<'a, 'b> = body`
    fn type_def(&mut self) -> PResult<TypeDef> {
        let name = self.binding_name("type", "type user = ...")?;
        let params = self.type_params()?;
        self.expect(TokenKind::Eq, "`=`")?;
        let body = match self.peek().kind {
            TokenKind::Pipe | TokenKind::At => TypeBody::Variant(self.constructors()?),
            TokenKind::UpperIdent if self.nth(1).kind != TokenKind::Dot => {
                TypeBody::Variant(self.constructors()?)
            }
            TokenKind::LBrace => TypeBody::Record(self.record_fields()?),
            _ => TypeBody::Alias(self.type_expr()?),
        };
        Ok(TypeDef {
            decorators: Vec::new(),
            span: self.since(name.span),
            name,
            params,
            body,
        })
    }

    /// `| A | B(int) | C({x: int})`; the first `|` is optional.
    /// A constructor's doc comment sits directly before it: above its `|`,
    /// or between the `|` and its attributes or name, which `hex fmt` moves
    /// above the `|`.
    fn constructors(&mut self) -> PResult<Vec<ConstructorDecl>> {
        let mut constructors = Vec::new();
        loop {
            let at = self.peek().span.start;
            let piped = self.eat(TokenKind::Pipe).is_some();
            if !piped && !constructors.is_empty() {
                return Ok(constructors);
            }
            let head = self.peek().span.start;
            let doc = self.find_doc(at).or_else(|| {
                if head == at {
                    None
                } else {
                    self.find_doc(head)
                }
            });
            let mut constructor = self.constructor_decl()?;
            if let Some((span, indexes)) = doc {
                for index in indexes {
                    self.doc_used[index] = true;
                }
                constructor.doc = Some(span);
            }
            constructors.push(constructor);
        }
    }

    /// `Leaf`, `Node(tree<'a>, 'a, tree<'a>)` or `Circle({radius: float})`,
    /// after the attributes of a derive, as in `@Http.Route.get("/")`.
    fn constructor_decl(&mut self) -> PResult<ConstructorDecl> {
        let start = self.peek().span;
        let mut decorators = Vec::new();
        while self.at(TokenKind::At) {
            decorators.push(self.decorator()?);
        }
        let token = self.peek();
        if token.kind != TokenKind::UpperIdent {
            let mut diagnostic = self.expected_error("a constructor name");
            if token.kind == TokenKind::LowerIdent {
                diagnostic =
                    diagnostic.with_help("constructor names start with an uppercase letter");
            }
            return Err(self.report(diagnostic));
        }
        let name = self.bump_name();
        let payload = if self.at(TokenKind::LParen) && self.same_line() {
            let open = self.bump();
            Some(self.with_newlines(false, |p| p.payload(open))?)
        } else {
            None
        };
        Ok(ConstructorDecl {
            span: self.since(start),
            decorators,
            doc: None,
            name,
            payload,
        })
    }

    /// The types inside a constructor's parentheses, after `open`.
    fn payload(&mut self, open: Token) -> PResult<Payload> {
        if self.at(TokenKind::LBrace) {
            let fields = self.record_fields()?;
            self.eat(TokenKind::Comma);
            if !self.at(TokenKind::RParen) {
                let diagnostic = self
                    .expected_error("`)`")
                    .with_help("an inline record must be the only argument");
                return Err(self.report(diagnostic));
            }
            self.bump();
            return Ok(Payload::Record(fields));
        }
        let types = self.comma_list(TokenKind::RParen, "`)`", open, Self::type_expr)?;
        if types.is_empty() {
            let diagnostic = Diagnostic::error("empty constructor payload", self.since(open.span))
                .with_label("no types inside")
                .with_help("leave out the parentheses for a case without payload");
            return Err(self.report(diagnostic));
        }
        Ok(Payload::Tuple(types))
    }

    /// `{mut name?: t, ...other}` in a type.
    fn record_fields(&mut self) -> PResult<Vec<RecordEntry>> {
        let open = self.bump();
        let fields = self.comma_list(TokenKind::RBrace, "`}`", open, Self::record_entry)?;
        if fields.is_empty() {
            let diagnostic = Diagnostic::error("a record type needs at least one field", open.span)
                .with_label("empty record")
                .with_help("use `unit` for a type without data");
            self.report(diagnostic);
        }
        Ok(fields)
    }

    /// `@Json.key("id") mut name?: t`, or `...user` (D28).
    fn record_entry(&mut self) -> PResult<RecordEntry> {
        let start = self.peek().span;
        if self.eat(TokenKind::DotDotDot).is_some() {
            let ty = self.type_expr()?;
            let span = self.since(start);
            return Ok(RecordEntry::Spread(TypeSpread { ty, span }));
        }
        let mut decorators = Vec::new();
        while self.at(TokenKind::At) {
            decorators.push(self.decorator()?);
        }
        let mutable = self.eat(TokenKind::Mut);
        if self.at(TokenKind::DotDotDot) {
            let diagnostic = Diagnostic::error(
                "a type spread cannot have `mut` or attributes",
                self.since(start),
            )
            .with_label("before `...`")
            .with_help("the copied fields keep their own `mut`, `?` and attributes");
            return Err(self.report(diagnostic));
        }
        let mutable = mutable.is_some();
        let name = self.field_name_in_record()?;
        let optional = self.eat(TokenKind::Question).is_some();
        self.expect(TokenKind::Colon, "`:` and the field's type")?;
        let ty = self.type_expr()?;
        Ok(RecordEntry::Field(FieldDecl {
            decorators,
            mutable,
            name,
            optional,
            ty,
            span: self.since(start),
        }))
    }

    /// `module Name = { items }`
    fn module_item(&mut self) -> PResult<ItemKind> {
        self.bump();
        let token = self.peek();
        if token.kind != TokenKind::UpperIdent {
            let mut diagnostic = self.expected_error("a module name");
            if token.kind == TokenKind::LowerIdent && !token.newline_before {
                diagnostic = diagnostic.with_help(
                    "module names start with an uppercase letter, as in `module Vec = { ... }`",
                );
            }
            return Err(self.report(diagnostic));
        }
        self.bump();
        let name = self.name(token);
        let items = self.item_body("module", name.span)?;
        Ok(ItemKind::Module { name, items })
    }

    /// `= { items }` after the head of a module, trait or impl. A missing
    /// `}` is reported but the items are kept.
    fn item_body(&mut self, what: &str, head: Span) -> PResult<Vec<Item>> {
        self.expect(TokenKind::Eq, "`=`")?;
        let open = self.expect(TokenKind::LBrace, "`{`")?;
        let saved = self.doc_from;
        self.doc_from = open.span.end;
        let items = self.items(true);
        self.doc_from = saved;
        if self.eat(TokenKind::RBrace).is_none() {
            self.report(
                Diagnostic::error(format!("unclosed {what}"), open.span)
                    .with_label("this `{` is never closed")
                    .with_secondary(head, format!("in this {what}"))
                    .with_help(format!("close the {what} with `}}`")),
            );
        }
        Ok(items)
    }

    /// `trait Name<'a> = { let member: t ... }`. Members are declarations
    /// only; v0.1 has no default methods.
    fn trait_item(&mut self) -> PResult<ItemKind> {
        self.bump();
        let token = self.peek();
        if token.kind != TokenKind::UpperIdent {
            let mut diagnostic = self.expected_error("a trait name");
            if token.kind == TokenKind::LowerIdent {
                diagnostic = diagnostic.with_help("trait names start with an uppercase letter");
            }
            return Err(self.report(diagnostic));
        }
        let name = self.bump_name();
        let params = self.type_params()?;
        let members = self.item_body("trait", name.span)?;
        for member in &members {
            if !matches!(member.kind, ItemKind::LetDecl { .. }) {
                self.report(
                    Diagnostic::error("a trait holds only declarations", member.span)
                        .with_label("not a declaration")
                        .with_help(
                            "declare each operation with its type, as in `let show: self => string`; \
                             implementations go in an `impl`",
                        ),
                );
            }
        }
        Ok(ItemKind::Trait {
            name,
            params,
            members,
        })
    }

    /// `impl Trait<args> for type = { let ... }`
    fn impl_item(&mut self) -> PResult<ItemKind> {
        let start = self.bump().span;
        let trait_ref = self.trait_ref()?;
        self.expect(TokenKind::For, "`for` and a type")?;
        let for_type = self.type_expr()?;
        let bounds = self.where_clause()?;
        let items = self.item_body("impl", start.to(for_type.span))?;
        for item in &items {
            if !matches!(item.kind, ItemKind::Let(_) | ItemKind::LetRec(_)) {
                let label = match item.kind {
                    ItemKind::LetDecl { .. } => "a declaration without a value",
                    _ => "not a `let`",
                };
                self.report(
                    Diagnostic::error("an impl holds only `let` definitions", item.span)
                        .with_label(label)
                        .with_help("define each operation of the trait with `let`"),
                );
            }
        }
        Ok(ItemKind::Impl {
            trait_ref,
            for_type,
            bounds,
            items,
        })
    }

    /// `derive Trait for record where 'field: Trait = { let ... }`, or
    /// `for variant` (D329).
    fn derive_item(&mut self) -> PResult<ItemKind> {
        let start = self.bump().span;
        let trait_ref = self.trait_ref()?;
        self.expect(TokenKind::For, "`for` and `record` or `variant`")?;
        let token = self.peek();
        let shape = match (token.kind, self.text(token)) {
            (TokenKind::LowerIdent, "record") => DeriveShape::Record,
            (TokenKind::LowerIdent, "variant") => DeriveShape::Variant,
            _ => {
                let diagnostic = self.expected_error("`record` or `variant`").with_help(
                    "a derive is written for a shape, not a type: `derive Encode for \
                         record = { ... }`, and `for variant` for variants",
                );
                return Err(self.report(diagnostic));
            }
        };
        let shape_span = self.bump().span;
        let bounds = self.where_clause()?;
        let items = self.item_body("derive", start.to(shape_span))?;
        for item in &items {
            if !matches!(item.kind, ItemKind::Let(_) | ItemKind::LetRec(_)) {
                let label = match item.kind {
                    ItemKind::LetDecl { .. } => "a declaration without a value",
                    _ => "not a `let`",
                };
                self.report(
                    Diagnostic::error("a derive holds only `let` definitions", item.span)
                        .with_label(label)
                        .with_help(
                            "define each operation of the trait with `let`, and each \
                             attribute with `@attribute(...) let`",
                        ),
                );
            }
        }
        Ok(ItemKind::Derive(DeriveItem {
            trait_ref,
            shape,
            shape_span,
            head: start.to(shape_span),
            bounds,
            items,
        }))
    }

    /// `Show`, `Http.Handler`, `From<dbError>`.
    fn trait_ref(&mut self) -> PResult<TraitRef> {
        let path = self.module_path()?;
        let mut args = Vec::new();
        if self.at(TokenKind::Lt) && self.same_line() {
            self.bump();
            loop {
                args.push(self.type_expr()?);
                if self.eat(TokenKind::Comma).is_none() || self.at(TokenKind::Gt) {
                    break;
                }
            }
            self.close_angle()?;
        }
        Ok(TraitRef {
            span: self.since(path.span),
            path,
            args,
        })
    }

    /// `<'a, 'b>` after a type or trait name, or nothing.
    fn type_params(&mut self) -> PResult<Vec<Name>> {
        let mut params = Vec::new();
        if self.at(TokenKind::Lt) && self.same_line() {
            self.bump();
            loop {
                let param = self.expect(TokenKind::TypeVar, "a type variable such as `'a`")?;
                params.push(self.name(param));
                if self.eat(TokenKind::Comma).is_none() || self.at(TokenKind::Gt) {
                    break;
                }
            }
            self.close_angle()?;
        }
        Ok(params)
    }

    /// The `>` that ends type arguments. The lexer reads `>=` as one token,
    /// so in `~port: option<int>=?` it is split into `>` and `=` here.
    fn close_angle(&mut self) -> PResult<Token> {
        let token = self.peek();
        if token.kind == TokenKind::GtEq {
            let gt = Span::new(token.span.start, token.span.start + 1);
            let eq = Span::new(token.span.start + 1, token.span.end);
            self.tokens[self.pos] = Token {
                kind: TokenKind::Gt,
                span: gt,
                newline_before: token.newline_before,
            };
            let eq_token = Token {
                kind: TokenKind::Eq,
                span: eq,
                newline_before: false,
            };
            self.tokens.insert(self.pos + 1, eq_token);
        }
        self.expect(TokenKind::Gt, "`,` or `>`")
    }

    /// `Geometry`, `Net.Http`.
    fn module_path(&mut self) -> PResult<Path> {
        let first = self.expect(TokenKind::UpperIdent, "a module name")?;
        let mut segments = vec![self.name(first)];
        while self.at(TokenKind::Dot) && self.nth(1).kind == TokenKind::UpperIdent {
            self.bump();
            segments.push(self.bump_name());
        }
        Ok(Path {
            span: self.since(first.span),
            segments,
        })
    }

    // Types. Only names and type variables so far; the rest comes in T16.

    fn type_expr(&mut self) -> PResult<TypeExpr> {
        self.type_expr_with(true)
    }

    /// A type. With `arrows` false, a `=>` after it is left alone: in a
    /// return type, `=>` starts the function body, so a function type
    /// there needs parentheses.
    fn type_expr_with(&mut self, arrows: bool) -> PResult<TypeExpr> {
        self.nested(|p| p.type_expr_inner(arrows))
    }

    fn type_expr_inner(&mut self, arrows: bool) -> PResult<TypeExpr> {
        let start = self.peek().span;
        let mut params = if self.at(TokenKind::LParen) {
            let open = self.bump();
            self.comma_list(TokenKind::RParen, "`)`", open, Self::type_expr)?
        } else {
            vec![self.type_atom()?]
        };
        if arrows && self.eat(TokenKind::FatArrow).is_some() {
            let ret = self.type_expr_with(true)?;
            return Ok(TypeExpr {
                span: start.to(ret.span),
                kind: TypeExprKind::Function {
                    params,
                    ret: Box::new(ret),
                },
            });
        }
        let span = self.since(start);
        match params.len() {
            1 => Ok(TypeExpr {
                kind: params.pop().expect("one element").kind,
                span,
            }),
            0 => {
                let diagnostic = Diagnostic::error("`()` is not a type", span)
                    .with_label("empty parentheses")
                    .with_help("the type of `()` is `unit`; `() => t` is a function type");
                Err(self.report(diagnostic))
            }
            _ => Ok(TypeExpr {
                kind: TypeExprKind::Tuple(params),
                span,
            }),
        }
    }

    /// `'a`, `self` (in a trait), or a named type with arguments: `int`,
    /// `Map.t<'k, 'v>`.
    fn type_atom(&mut self) -> PResult<TypeExpr> {
        let token = self.peek();
        match token.kind {
            TokenKind::SelfValue => {
                self.bump();
                let name = self.name(token);
                Ok(TypeExpr {
                    kind: TypeExprKind::Named {
                        path: Path {
                            segments: vec![name],
                            span: token.span,
                        },
                        args: Vec::new(),
                    },
                    span: token.span,
                })
            }
            TokenKind::TypeVar => {
                self.bump();
                Ok(TypeExpr {
                    kind: TypeExprKind::Var(self.name(token)),
                    span: token.span,
                })
            }
            TokenKind::LowerIdent | TokenKind::UpperIdent => {
                let path = self.type_path()?;
                let mut args = Vec::new();
                if self.at(TokenKind::Lt) && self.same_line() {
                    self.bump();
                    loop {
                        args.push(self.type_expr()?);
                        if self.eat(TokenKind::Comma).is_none() || self.at(TokenKind::Gt) {
                            break;
                        }
                    }
                    self.close_angle()?;
                }
                Ok(TypeExpr {
                    kind: TypeExprKind::Named { path, args },
                    span: self.since(token.span),
                })
            }
            _ => Err(self.expected("a type")),
        }
    }

    /// `int`, `Error.t`, `Net.Http.request`: modules, then a lowercase name.
    fn type_path(&mut self) -> PResult<Path> {
        let start = self.peek().span;
        let mut segments = Vec::new();
        while self.at(TokenKind::UpperIdent) {
            segments.push(self.bump_name());
            if self.eat(TokenKind::Dot).is_none() {
                let diagnostic = self.expected_error("`.` and a type name").with_help(
                    "type names start with a lowercase letter; uppercase names are modules or constructors",
                );
                return Err(self.report(diagnostic));
            }
        }
        segments.push(self.lower_name("a type name")?);
        Ok(Path {
            segments,
            span: self.since(start),
        })
    }

    // Expressions (reference §3). Blocks, records, functions and control
    // flow come in T11–T14.

    /// An expression, including assignment: `=` binds loosest and groups
    /// from the right (reference §3, level 8).
    fn expr(&mut self) -> PResult<Expr> {
        self.nested(Self::expr_inner)
    }

    fn expr_inner(&mut self) -> PResult<Expr> {
        let target = self.binary(1)?;
        if !self.at(TokenKind::Eq) {
            return Ok(target);
        }
        let eq = self.bump();
        if self.no_record {
            // In the head of `if`, `while`, `switch` or `for`.
            self.report(
                Diagnostic::error("expected a condition, found an assignment", eq.span)
                    .with_label("`=` assigns a value")
                    .with_help("to compare two values, use `==`"),
            );
        } else if !is_place(&target) {
            self.report(
                Diagnostic::error("cannot assign to this expression", target.span)
                    .with_label("not a variable, field or index")
                    .with_secondary(eq.span, "assignment")
                    .with_help(
                        "`=` changes a `let mut` variable, or a field or element reached \
                         through one; to compare values, use `==`",
                    ),
            );
        }
        let value = self.expr()?;
        Ok(Expr {
            span: target.span.to(value.span),
            kind: ExprKind::Assign {
                target: Box::new(target),
                value: Box::new(value),
            },
        })
    }

    /// Operators that bind at least as tightly as `min`, by precedence
    /// climbing. A binary operator may end a line or start the next one; the
    /// line continues either way (reference §1).
    fn binary(&mut self, min: u8) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        // The comparison already in `lhs`, to reject `a < b < c`.
        let mut comparison: Option<(Span, Span)> = None;
        while let Some(op) = binary_op(self.peek().kind) {
            if op.precedence() < min {
                break;
            }
            let op_token = self.bump();
            if op == BinaryOp::Coalesce {
                lhs = self.coalesce(lhs, op_token.span)?;
                continue;
            }
            let rhs = self.binary(op.precedence() + 1)?;
            if op.is_comparison() {
                if let Some((first_op, first_rhs)) = comparison {
                    self.chained_comparison(&lhs, first_op, first_rhs, op_token.span, &rhs);
                }
                comparison = Some((op_token.span, rhs.span));
            }
            lhs = Expr {
                span: lhs.span.to(rhs.span),
                kind: ExprKind::Binary {
                    op,
                    op_span: op_token.span,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
            };
        }
        Ok(lhs)
    }

    /// `lhs ?? ...`, after the `??` at `op`. It groups from the right, so
    /// in `a ?? b ?? 0` both `a` and `b` are options, and it does not mix
    /// with `&&` and `||` without parentheses, as in JavaScript (D409).
    fn coalesce(&mut self, lhs: Expr, op: Span) -> PResult<Expr> {
        use TokenKind::*;
        if matches!(
            self.peek().kind,
            RParen | RBracket | RBrace | Comma | Dot | Arrow | Question | Pipe | Eof
        ) {
            let value = self.file.slice(lhs.span);
            let help = format!(
                "`??` takes a fallback for `None`, as in `{value} ?? 0`; to return the error of \
                 a `result`, write `try {value}`"
            );
            let diagnostic = self
                .expected_error("a value after `??`")
                .with_secondary(op, "for this `??`")
                .with_help(help);
            return Err(self.report(diagnostic));
        }
        let rhs = self.nested(|p| p.binary(BinaryOp::Coalesce.precedence()))?;
        let coalesce = |lhs: Expr, rhs: Expr| Expr {
            span: lhs.span.to(rhs.span),
            kind: ExprKind::Binary {
                op: BinaryOp::Coalesce,
                op_span: op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            },
        };
        // Parsing goes on as if the operand next to `??` belonged to it.
        if let Some(mixed) = bare_logical(&lhs) {
            let whole = regroup_last(lhs, |last| {
                regroup_first(rhs, |first| coalesce(last, first))
            });
            self.mixed_with_logical(op, mixed, &whole);
            return Ok(whole);
        }
        if let Some(mixed) = bare_logical(&rhs) {
            let whole = regroup_first(rhs, |first| coalesce(lhs, first));
            self.mixed_with_logical(op, mixed, &whole);
            return Ok(whole);
        }
        Ok(coalesce(lhs, rhs))
    }

    /// Reports `a ?? b || c` and suggests `(a ?? b) || c`; `whole` is the
    /// expression grouped that way.
    fn mixed_with_logical(&mut self, op: Span, (other, at): (BinaryOp, Span), whole: &Expr) {
        fn find(expr: &Expr, op: Span) -> Option<Span> {
            match &expr.kind {
                ExprKind::Binary { op_span, .. } if *op_span == op => Some(expr.span),
                ExprKind::Binary { lhs, rhs, .. } => find(lhs, op).or_else(|| find(rhs, op)),
                _ => None,
            }
        }
        let inner = find(whole, op).unwrap_or(whole.span);
        let (from, to) = (whole.span.start, whole.span.end);
        let text = |from: u32, to: u32| self.file.slice(Span::new(from, to)).to_string();
        let suggestion = format!(
            "{}({}){}",
            text(from, inner.start),
            text(inner.start, inner.end),
            text(inner.end, to),
        );
        let other = other.as_str();
        let diagnostic =
            Diagnostic::error(format!("`??` and `{other}` need parentheses together"), op)
                .with_label(format!("mixed with `{other}`"))
                .with_secondary(at, format!("this `{other}`"))
                .with_help(format!("say which one comes first: `{suggestion}`"));
        self.report(diagnostic);
    }

    /// Reports `a < b < c` and suggests `a < b && b < c`. Parsing goes on
    /// as if the comparisons were grouped from the left.
    fn chained_comparison(
        &mut self,
        lhs: &Expr,
        first_op: Span,
        middle: Span,
        second_op: Span,
        rhs: &Expr,
    ) {
        let ExprKind::Binary { lhs: first, .. } = &lhs.kind else {
            return;
        };
        let text = |span: Span| self.file.slice(span).to_string();
        let suggestion = format!(
            "{} {} {} && {} {} {}",
            text(first.span),
            text(first_op),
            text(middle),
            text(middle),
            text(second_op),
            text(rhs.span),
        );
        let diagnostic = Diagnostic::error("comparisons cannot be chained", second_op)
            .with_label("second comparison")
            .with_secondary(first_op, "first comparison")
            .with_help(format!("join two comparisons with `&&`: `{suggestion}`"));
        self.report(diagnostic);
    }

    /// `try x`, or `try x catch { | E => ... }` (§11, D410). It takes what
    /// `-` and `!` take, as `await` in JavaScript: `try a->f ?? b` is
    /// `(try a->f) ?? b`.
    fn try_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        let value = Box::new(self.unary()?);
        if self.eat(TokenKind::Catch).is_none() {
            return Ok(Expr {
                kind: ExprKind::Try(value),
                span: self.since(start),
            });
        }
        if !self.at(TokenKind::LBrace) {
            let diagnostic = self
                .expected_error("`{` to start the cases of the error")
                .with_help("write the cases in braces: `try x catch { | NotFound => 0 }`");
            return Err(self.report(diagnostic));
        }
        let open = self.bump();
        let arms = self.with_newlines(true, |p| p.arms(open));
        Ok(Expr {
            kind: ExprKind::TryCatch { value, arms },
            span: self.since(start),
        })
    }

    /// `-x`, `!x`, `try x`, or a postfix expression.
    fn unary(&mut self) -> PResult<Expr> {
        let op = match self.peek().kind {
            TokenKind::Minus => UnaryOp::Neg,
            TokenKind::Bang => UnaryOp::Not,
            TokenKind::Try => return self.nested(Self::try_expr),
            _ => return self.postfix(),
        };
        let op_token = self.bump();
        let operand = self.nested(Self::unary)?;
        Ok(Expr {
            span: op_token.span.to(operand.span),
            kind: ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
        })
    }

    /// Calls, fields, indexing and pipes, strictly left to right
    /// (level 1 of reference §3). Only `->` may start a new line.
    fn postfix(&mut self) -> PResult<Expr> {
        let mut expr = self.primary()?;
        loop {
            let start = expr.span;
            let token = self.peek();
            let same_line = self.same_line();
            let kind = match token.kind {
                TokenKind::LParen if same_line => {
                    let args = self.call_args()?;
                    ExprKind::Call {
                        callee: Box::new(expr),
                        args,
                    }
                }
                TokenKind::LBracket if same_line => {
                    let open = self.bump();
                    let index = self.with_newlines(false, |p| {
                        let index = p.expr()?;
                        p.close(TokenKind::RBracket, "`]`", open)?;
                        Ok(index)
                    })?;
                    ExprKind::Index {
                        value: Box::new(expr),
                        index: Box::new(index),
                    }
                }
                TokenKind::Dot if same_line => {
                    self.bump();
                    // `f.attrs.Json.key`: the attributes of another derive,
                    // named like it is in `@deriving` (D329).
                    let derive = matches!(&expr.kind, ExprKind::Field { name, .. } if name.text == "attrs")
                        && self.at(TokenKind::UpperIdent)
                        && !self.peek().newline_before;
                    let name = if derive {
                        self.bump_name()
                    } else {
                        self.field_name()?
                    };
                    ExprKind::Field {
                        value: Box::new(expr),
                        name,
                    }
                }
                // `x?` was `try x` before D410.
                TokenKind::Question if same_line => {
                    let question = self.bump();
                    let value = self.file.slice(expr.span);
                    let written = match self.peek().kind {
                        TokenKind::Dot | TokenKind::Arrow | TokenKind::LBracket => {
                            format!("(try {value})")
                        }
                        _ => format!("try {value}"),
                    };
                    let diagnostic = Diagnostic::error(
                        "`?` after a value is written `try` before it",
                        question.span,
                    )
                    .with_label("not an operator")
                    .with_help(format!(
                        "to take the `Ok` value, or return the error, write `{written}`"
                    ));
                    self.report(diagnostic);
                    ExprKind::Try(Box::new(expr))
                }
                TokenKind::Arrow => {
                    self.bump();
                    let func = self.pipe_target()?;
                    let args = if self.at(TokenKind::LParen) && self.same_line() {
                        Some(self.call_args()?)
                    } else {
                        None
                    };
                    ExprKind::Pipe {
                        value: Box::new(expr),
                        func: Box::new(func),
                        args,
                    }
                }
                _ => return Ok(expr),
            };
            expr = Expr {
                kind,
                span: self.since(start),
            };
        }
    }

    fn field_name(&mut self) -> PResult<Name> {
        let token = self.peek();
        // `f.type`, the witness of a field's type in a derive (D329).
        let witness = token.kind == TokenKind::Type && !token.newline_before;
        if token.kind == TokenKind::LowerIdent || witness {
            return Ok(self.bump_name());
        }
        let mut diagnostic = self.expected_error("a field name after `.`");
        if token.kind == TokenKind::UpperIdent && !token.newline_before {
            diagnostic = diagnostic.with_help(
                "field names start with a lowercase letter; \
                 to use a module, write its name first, as in `Float.pi`",
            );
        } else if token.kind == TokenKind::Open && !token.newline_before {
            // D25: `Fs.open` is the name a JavaScript or Node user tries.
            diagnostic = diagnostic.with_help(
                "`open` is a keyword, so nothing can be named `open`; \
                 to open a file, write `Fs.openFile(path)`",
            );
        } else if TokenKind::keyword(self.text(token)) == Some(token.kind) && !token.newline_before
        {
            diagnostic = diagnostic.with_help(format!(
                "`{}` is a keyword, so nothing can be named `{}`",
                self.text(token),
                self.text(token)
            ));
        }
        Err(self.report(diagnostic))
    }

    /// The function after `->`: `f`, `Array.map`, `Some`.
    fn pipe_target(&mut self) -> PResult<Expr> {
        let token = self.peek();
        let kind = match token.kind {
            TokenKind::LowerIdent => {
                self.bump();
                ExprKind::Var(Path {
                    segments: vec![self.name(token)],
                    span: token.span,
                })
            }
            TokenKind::UpperIdent => self.upper_path(),
            _ => {
                let diagnostic = self
                    .expected_error("a function name after `->`")
                    .with_help("pipe into a named function, as in `xs->Array.map(f)`");
                return Err(self.report(diagnostic));
            }
        };
        Ok(Expr {
            kind,
            span: self.since(token.span),
        })
    }

    /// `(a, ~b=c, _, ...)` after a callee. The current token is the `(`.
    /// Labeled and positional arguments may be mixed in any order (D24);
    /// `...` comes last.
    fn call_args(&mut self) -> PResult<Vec<Arg>> {
        let open = self.bump();
        let args = self.comma_list(TokenKind::RParen, "`)`", open, Self::arg)?;
        let last = args.len().saturating_sub(1);
        for arg in &args[..last] {
            if matches!(arg.kind, ArgKind::Partial) {
                self.report(
                    Diagnostic::error("`...` must be the last argument", arg.span)
                        .with_label("not last")
                        .with_help("write `...` at the end, as in `add(10, ...)`"),
                );
            }
        }
        Ok(args)
    }

    /// One call argument: `e`, `~name=e`, `~name`, `_` or `...`.
    fn arg(&mut self) -> PResult<Arg> {
        let start = self.peek().span;
        let next = self.nth(1).kind;
        let kind = match self.peek().kind {
            TokenKind::Tilde => {
                self.bump();
                let label = self.lower_name("a label name after `~`")?;
                let value = match self.eat(TokenKind::Eq) {
                    Some(_) => Some(self.expr()?),
                    None => None,
                };
                ArgKind::Labeled { label, value }
            }
            TokenKind::Underscore if matches!(next, TokenKind::Comma | TokenKind::RParen) => {
                self.bump();
                ArgKind::Placeholder
            }
            TokenKind::DotDotDot if matches!(next, TokenKind::Comma | TokenKind::RParen) => {
                self.bump();
                ArgKind::Partial
            }
            _ => ArgKind::Positional(self.expr()?),
        };
        Ok(Arg {
            kind,
            span: self.since(start),
        })
    }

    /// Items separated by commas up to `close`, which is eaten. Newlines do
    /// not matter inside, and a trailing comma is allowed.
    fn comma_list<T>(
        &mut self,
        close: TokenKind,
        close_text: &str,
        open: Token,
        mut item: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<Vec<T>> {
        self.with_newlines(false, |p| {
            let mut items = Vec::new();
            while !p.at(close) {
                items.push(item(p)?);
                if p.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            // Something on the same line, as in `[1 2]`: a missing comma.
            // On a later line, the closing bracket is more likely missing.
            if !p.at(close) && !p.at(TokenKind::Eof) && !p.peek().newline_before {
                let open_text = p.text(open).to_string();
                let diagnostic = p
                    .expected_error(&format!("`,` or {close_text}"))
                    .with_secondary(open.span, format!("to close this `{open_text}`"))
                    .with_help("separate the items with `,`");
                return Err(p.report(diagnostic));
            }
            p.close(close, &format!("`,` or {close_text}"), open)?;
            Ok(items)
        })
    }

    /// Whether the `(` at the current token starts a function's parameter
    /// list: its matching `)` is followed by `=>`, a return type or `where`.
    fn paren_starts_function(&self) -> bool {
        let mut depth = 0usize;
        for (i, token) in self.tokens[self.pos..].iter().enumerate() {
            match token.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        let after = self.tokens[self.pos + i + 1..].first();
                        return after.is_some_and(|t| {
                            matches!(
                                t.kind,
                                TokenKind::FatArrow | TokenKind::Colon | TokenKind::Where
                            )
                        });
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        false
    }

    /// `x => body`, `_ => body`, or `(params): t where 'a: Ord => body`.
    fn function(&mut self) -> PResult<Expr> {
        let start = self.peek().span;
        let params = if self.at(TokenKind::LParen) {
            let open = self.bump();
            self.comma_list(TokenKind::RParen, "`)`", open, Self::param)?
        } else {
            let token = self.bump();
            let kind = if token.kind == TokenKind::Underscore {
                PatternKind::Wildcard
            } else {
                PatternKind::Var(self.name(token))
            };
            vec![Param {
                kind: ParamKind::Positional {
                    mutable: false,
                    pattern: Pattern {
                        kind,
                        span: token.span,
                    },
                    annotation: None,
                },
                span: token.span,
            }]
        };
        let return_type = match self.eat(TokenKind::Colon) {
            Some(_) => Some(self.type_expr_with(false)?),
            None => None,
        };
        let bounds = self.where_clause()?;
        if !self.at(TokenKind::FatArrow) {
            let diagnostic = self
                .expected_error("`=>`")
                .with_help("a function is written `(params) => body`");
            return Err(self.report(diagnostic));
        }
        self.bump();
        let body = self.expr()?;
        Ok(Expr {
            span: start.to(body.span),
            kind: ExprKind::Function(Box::new(Function {
                params,
                return_type,
                bounds,
                body,
            })),
        })
    }

    /// `where 'a: Ord, 'b: Show`, or nothing.
    fn where_clause(&mut self) -> PResult<Vec<Bound>> {
        let mut bounds = Vec::new();
        if self.eat(TokenKind::Where).is_some() {
            loop {
                bounds.push(self.bound()?);
                if self.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
        }
        Ok(bounds)
    }

    /// `'a: Ord`
    fn bound(&mut self) -> PResult<Bound> {
        let var = self.expect(TokenKind::TypeVar, "a type variable such as `'a`")?;
        self.expect(TokenKind::Colon, "`:`")?;
        let trait_name = self.module_path()?;
        Ok(Bound {
            span: self.since(var.span),
            var: self.name(var),
            trait_name,
        })
    }

    /// One parameter: `x`, `_`, `mut v: t`, `~name`, `~name: t=default`,
    /// `~name: t=?`.
    fn param(&mut self) -> PResult<Param> {
        let start = self.peek().span;
        let kind = if self.eat(TokenKind::Tilde).is_some() {
            let label = self.lower_name("a label name after `~`")?;
            let annotation = match self.eat(TokenKind::Colon) {
                Some(_) => Some(self.type_expr()?),
                None => None,
            };
            let default = match self.eat(TokenKind::Eq) {
                None => None,
                Some(_) if self.eat(TokenKind::Question).is_some() => Some(ParamDefault::Optional),
                Some(_) => Some(ParamDefault::Value(self.expr()?)),
            };
            ParamKind::Labeled {
                label,
                annotation,
                default,
            }
        } else {
            let mutable = self.eat(TokenKind::Mut).is_some();
            let pattern = self.pattern()?;
            let annotation = match self.eat(TokenKind::Colon) {
                Some(_) => Some(self.type_expr()?),
                None => None,
            };
            if let Some(eq) = self.eat(TokenKind::Eq) {
                let name = self.file.slice(pattern.span).to_string();
                let diagnostic =
                    Diagnostic::error("only labeled parameters can have a default", eq.span)
                        .with_label("default value")
                        .with_help(format!("make it labeled: `~{name}=...`"));
                return Err(self.report(diagnostic));
            }
            ParamKind::Positional {
                mutable,
                pattern,
                annotation,
            }
        };
        Ok(Param {
            kind,
            span: self.since(start),
        })
    }

    /// Eats the token that closes `open`, or reports it missing and points
    /// back at `open`.
    fn close(&mut self, close: TokenKind, expected: &str, open: Token) -> PResult<Token> {
        if let Some(token) = self.eat(close) {
            return Ok(token);
        }
        let open_text = self.text(open).to_string();
        let mut diagnostic = self
            .expected_error(expected)
            .with_secondary(open.span, format!("to close this `{open_text}`"));
        let token = self.peek();
        if token.kind == TokenKind::Eof || token.newline_before {
            let close_text = match close {
                TokenKind::RParen => ")",
                TokenKind::RBracket => "]",
                _ => "}",
            };
            diagnostic = diagnostic.with_help(format!("add the missing `{close_text}`"));
        }
        Err(self.report(diagnostic))
    }

    fn primary(&mut self) -> PResult<Expr> {
        let token = self.peek();
        let next = self.nth(1).kind;
        let lambda_ok = !self.no_lambda;
        let kind = match token.kind {
            TokenKind::LowerIdent | TokenKind::Underscore
                if next == TokenKind::FatArrow && lambda_ok =>
            {
                return self.function();
            }
            TokenKind::LParen if lambda_ok && self.paren_starts_function() => {
                return self.function()
            }
            TokenKind::If => return self.if_expr(),
            TokenKind::Switch => return self.switch_expr(),
            TokenKind::For => return self.for_expr(),
            TokenKind::While => {
                self.bump();
                let cond = self.head_expr()?;
                let body = self.block_with_help(
                    "`{` to start the loop body",
                    Some("write the body in braces: `while cond { ... }`"),
                )?;
                ExprKind::While {
                    cond: Box::new(cond),
                    body: Box::new(body),
                }
            }
            TokenKind::Break => {
                self.bump();
                ExprKind::Break
            }
            TokenKind::Continue => {
                self.bump();
                ExprKind::Continue
            }
            TokenKind::Return => {
                self.bump();
                let next = self.peek();
                let ends = (next.newline_before && self.newlines)
                    || matches!(
                        next.kind,
                        TokenKind::RBrace
                            | TokenKind::RParen
                            | TokenKind::RBracket
                            | TokenKind::Comma
                            | TokenKind::Pipe
                            | TokenKind::Else
                            | TokenKind::Eof
                    );
                let value = if ends {
                    None
                } else {
                    Some(Box::new(self.expr()?))
                };
                ExprKind::Return(value)
            }
            TokenKind::Underscore => {
                let diagnostic = self.expected_error("an expression").with_help(
                    "`_` can stand for an argument directly inside a call, as in `f(_, x)`",
                );
                return Err(self.report(diagnostic));
            }
            TokenKind::Int(suffix) => {
                self.bump();
                let text = self.text(token);
                let digits = &text[..text.len() - suffix.map_or(0, |s| s.as_str().len())];
                ExprKind::Int {
                    digits: digits.to_string(),
                    suffix,
                }
            }
            TokenKind::Float(suffix) => {
                self.bump();
                let text = self.text(token);
                let digits = &text[..text.len() - suffix.map_or(0, |s| s.as_str().len())];
                ExprKind::Float {
                    digits: digits.to_string(),
                    suffix,
                }
            }
            TokenKind::String => {
                self.bump();
                ExprKind::String(unquote(self.text(token)))
            }
            TokenKind::Char => {
                self.bump();
                let value = unquote(self.text(token)).chars().next();
                ExprKind::Char(value.unwrap_or(char::REPLACEMENT_CHARACTER))
            }
            TokenKind::True | TokenKind::False => {
                self.bump();
                ExprKind::Bool(token.kind == TokenKind::True)
            }
            TokenKind::Template => {
                self.bump();
                let text = unquote(self.text(token));
                let parts = if text.is_empty() {
                    Vec::new()
                } else {
                    vec![TemplatePart::Text(text)]
                };
                ExprKind::Template(parts)
            }
            TokenKind::TemplateHead => self.template()?,
            TokenKind::LowerIdent => {
                self.bump();
                ExprKind::Var(Path {
                    segments: vec![self.name(token)],
                    span: token.span,
                })
            }
            // `self.name` in a derive (T408); `self` alone is a type.
            TokenKind::SelfValue if self.nth(1).kind == TokenKind::Dot => {
                self.bump();
                ExprKind::Var(Path {
                    segments: vec![self.name(token)],
                    span: token.span,
                })
            }
            TokenKind::UpperIdent => self.upper_path(),
            TokenKind::LParen => {
                return self.with_newlines(false, |p| p.paren());
            }
            TokenKind::LBrace => return self.brace(),
            TokenKind::LBracket => {
                let open = self.bump();
                ExprKind::Array(self.comma_list(TokenKind::RBracket, "`]`", open, Self::expr)?)
            }
            _ => return Err(self.expected("an expression")),
        };
        Ok(Expr {
            kind,
            span: self.since(token.span),
        })
    }

    /// `()`, `(e)` or `(a, b, ...)`. Parentheses around one expression only
    /// group it; the expression's span then includes them.
    fn paren(&mut self) -> PResult<Expr> {
        let open = self.bump();
        if self.eat(TokenKind::RParen).is_some() {
            return Ok(Expr {
                kind: ExprKind::Unit,
                span: self.since(open.span),
            });
        }
        let first = self.expr()?;
        if self.eat(TokenKind::Comma).is_none() {
            self.close(TokenKind::RParen, "`)`", open)?;
            return Ok(Expr {
                kind: first.kind,
                span: self.since(open.span),
            });
        }
        if self.at(TokenKind::RParen) {
            let diagnostic = Diagnostic::error("a tuple needs at least two elements", first.span)
                .with_label("only one element")
                .with_help("remove the `,` to group the expression, or add another element");
            self.report(diagnostic);
        }
        let mut elements = vec![first];
        elements.extend(self.comma_list(TokenKind::RParen, "`)`", open, Self::expr)?);
        Ok(Expr {
            kind: ExprKind::Tuple(elements),
            span: self.since(open.span),
        })
    }

    /// `{`: a record if the next tokens are `...`, `name:` or `name,`, and a
    /// block otherwise, so `{x}` is a block and `{}` is `()` (D3).
    fn brace(&mut self) -> PResult<Expr> {
        let next = self.nth(1);
        let is_record = next.kind == TokenKind::DotDotDot
            || (next.kind == TokenKind::LowerIdent
                && matches!(self.nth(2).kind, TokenKind::Colon | TokenKind::Comma));
        if is_record {
            let restricted = self.no_record;
            let record = self.with_newlines(false, |p| p.record())?;
            if restricted {
                self.report(
                    Diagnostic::error("a record here needs parentheses", record.span)
                        .with_fix(
                            "Put the record in parentheses",
                            vec![
                                (
                                    Span::new(record.span.start, record.span.start),
                                    "(".to_string(),
                                ),
                                (Span::new(record.span.end, record.span.end), ")".to_string()),
                            ],
                        )
                        .with_label("record literal")
                        .with_help(
                            "a `{` ends the head of `if`, `while`, `switch` and `for`; \
                             write `({...})`",
                        ),
                );
            }
            return Ok(record);
        }
        self.block("`{`")
    }

    /// A block, which must start at the current token.
    fn block(&mut self, expected: &str) -> PResult<Expr> {
        self.block_with_help(expected, None)
    }

    /// A block, with `help` for the error when the `{` is missing.
    fn block_with_help(&mut self, expected: &str, help: Option<&str>) -> PResult<Expr> {
        if !self.at(TokenKind::LBrace) {
            let mut diagnostic = self.expected_error(expected);
            if let Some(help) = help {
                diagnostic = diagnostic.with_help(help);
            }
            return Err(self.report(diagnostic));
        }
        let open = self.bump();
        let stmts = self.with_newlines(true, |p| p.block_body(open));
        Ok(Expr {
            kind: ExprKind::Block(stmts),
            span: self.since(open.span),
        })
    }

    /// `if cond { ... } else if cond { ... } else { ... }`. `else` may
    /// start a new line.
    fn if_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        let cond = self.head_expr()?;
        let then_block = self.block_with_help(
            "`{` to start the `if` body",
            Some("write the body in braces: `if cond { ... }`"),
        )?;
        let else_branch = match self.eat(TokenKind::Else) {
            None => None,
            Some(_) if self.at(TokenKind::If) => Some(Box::new(self.if_expr()?)),
            Some(_) => Some(Box::new(self.block_with_help(
                "`{` or `if` after `else`",
                Some("write the branch in braces: `else { ... }`"),
            )?)),
        };
        Ok(Expr {
            kind: ExprKind::If {
                cond: Box::new(cond),
                then_block: Box::new(then_block),
                else_branch,
            },
            span: self.since(start),
        })
    }

    /// `switch value { | pattern if guard => body ... }`. Each case starts
    /// with `|`, so cases may also share a line.
    fn switch_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        let value = self.head_expr()?;
        if !self.at(TokenKind::LBrace) {
            let diagnostic = self
                .expected_error("`{` to start the cases")
                .with_help("write the cases in braces: `switch x { | A => 1 | B => 2 }`");
            return Err(self.report(diagnostic));
        }
        let open = self.bump();
        let arms = self.with_newlines(true, |p| p.arms(open));
        Ok(Expr {
            kind: ExprKind::Switch {
                value: Box::new(value),
                arms,
            },
            span: self.since(start),
        })
    }

    fn arms(&mut self, open: Token) -> Vec<Arm> {
        let mut arms = Vec::new();
        loop {
            if self.eat(TokenKind::RBrace).is_some() {
                return arms;
            }
            if self.at(TokenKind::Eof) {
                self.report(
                    Diagnostic::error("unclosed cases", open.span)
                        .with_label("this `{` is never closed")
                        .with_help("close the cases with `}`"),
                );
                return arms;
            }
            let start = self.pos;
            match self.arm() {
                Ok(arm) => {
                    arms.push(arm);
                    let next = self.peek().kind;
                    if !matches!(next, TokenKind::Pipe | TokenKind::RBrace | TokenKind::Eof) {
                        let diagnostic = self
                            .expected_error("`|` or `}` after this case")
                            .with_help("start the next case with `|`");
                        self.report(diagnostic);
                        self.recover_arm(start);
                    }
                }
                Err(Reported) => {
                    if self.pos == start {
                        self.bump();
                    }
                    self.recover_arm(start);
                }
            }
        }
    }

    /// `| pattern if guard => body`
    fn arm(&mut self) -> PResult<Arm> {
        let start = self.peek().span;
        if self.eat(TokenKind::Pipe).is_none() {
            let diagnostic = self
                .expected_error_with("`|` to start a case", false)
                .with_help("each case is written `| pattern => value`");
            return Err(self.report(diagnostic));
        }
        let pattern = self.pattern()?;
        let guard = match self.eat(TokenKind::If) {
            Some(_) => {
                let saved = std::mem::replace(&mut self.no_lambda, true);
                let guard = self.expr();
                self.no_lambda = saved;
                Some(guard?)
            }
            None => None,
        };
        if !self.at(TokenKind::FatArrow) {
            let mut diagnostic = self.expected_error("`=>`");
            if self.at(TokenKind::Arrow) {
                diagnostic =
                    diagnostic.with_help("a case is written `| pattern => value`, with `=>`");
            }
            return Err(self.report(diagnostic));
        }
        self.bump();
        let body = self.expr()?;
        Ok(Arm {
            pattern,
            guard,
            body,
            span: self.since(start),
        })
    }

    /// Skips the rest of a case that failed: to the next `|` or the `}`
    /// of the switch, skipping brackets opened since token `start`.
    fn recover_arm(&mut self, start: usize) {
        let mut depth = 0usize;
        for token in &self.tokens[start..self.pos] {
            depth = bracket_depth(depth, token.kind);
        }
        loop {
            let token = self.peek();
            match token.kind {
                TokenKind::Eof => return,
                TokenKind::Pipe | TokenKind::RBrace if depth == 0 => return,
                kind => depth = bracket_depth(depth, kind),
            }
            self.bump();
        }
    }

    /// `for pattern in a to b { ... }`, `... downto ...`, or
    /// `for pattern in items { ... }`.
    fn for_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        let pattern = self.pattern()?;
        self.expect(TokenKind::In, "`in`")?;
        let first = self.head_expr()?;
        let iter = match self.peek().kind {
            TokenKind::To | TokenKind::Downto => {
                let down = self.bump().kind == TokenKind::Downto;
                let end = self.head_expr()?;
                ForIter::Range {
                    start: Box::new(first),
                    end: Box::new(end),
                    down,
                }
            }
            _ => ForIter::Each(Box::new(first)),
        };
        let body = self.block_with_help(
            "`{` to start the loop body",
            Some("write the body in braces: `for x in xs { ... }`"),
        )?;
        Ok(Expr {
            kind: ExprKind::For {
                pattern,
                iter,
                body: Box::new(body),
            },
            span: self.since(start),
        })
    }

    /// `{a: 1, b, age: ?x}` or `{...u, id: 99}`. Newlines do not matter
    /// inside, and a trailing comma is allowed.
    fn record(&mut self) -> PResult<Expr> {
        let open = self.bump();
        let mut spread = None;
        let mut fields = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if let Some(dots) = self.eat(TokenKind::DotDotDot) {
                let value = self.expr()?;
                let span = dots.span.to(value.span);
                if spread.is_some() || !fields.is_empty() {
                    self.report(
                        Diagnostic::error("a spread must come first in a record", span)
                            .with_label("not first")
                            .with_help("write one spread at the start, as in `{...u, id: 99}`"),
                    );
                } else {
                    spread = Some(Box::new(value));
                }
            } else {
                fields.push(self.record_field()?);
            }
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let token = self.peek();
        if !matches!(token.kind, TokenKind::RBrace | TokenKind::Eof) && !token.newline_before {
            let diagnostic = self
                .expected_error("`,` or `}`")
                .with_secondary(open.span, "to close this `{`")
                .with_help("separate the fields with `,`");
            return Err(self.report(diagnostic));
        }
        self.close(TokenKind::RBrace, "`,` or `}`", open)?;
        Ok(Expr {
            kind: ExprKind::Record { spread, fields },
            span: self.since(open.span),
        })
    }

    /// `name: value`, `name: ?value`, or `name` alone (punning).
    fn record_field(&mut self) -> PResult<RecordField> {
        let name = self.field_name_in_record()?;
        let (value, optional) = if self.eat(TokenKind::Colon).is_some() {
            let optional = self.eat(TokenKind::Question).is_some();
            (Some(self.expr()?), optional)
        } else {
            (None, false)
        };
        Ok(RecordField {
            span: self.since(name.span),
            name,
            value,
            optional,
        })
    }

    fn field_name_in_record(&mut self) -> PResult<Name> {
        let token = self.peek();
        if token.kind == TokenKind::LowerIdent {
            return Ok(self.bump_name());
        }
        let mut diagnostic = self.expected_error("a field name or `}`");
        if token.kind == TokenKind::UpperIdent {
            diagnostic = diagnostic.with_help("field names start with a lowercase letter");
        }
        Err(self.report(diagnostic))
    }

    /// Statements up to the `}` that closes `open`, which is eaten. They
    /// are separated by newlines.
    fn block_body(&mut self, open: Token) -> Vec<Stmt> {
        let mut stmts = Vec::new();
        loop {
            let token = self.peek();
            if self.eat(TokenKind::RBrace).is_some() {
                return stmts;
            }
            // An item keyword cannot start a statement, so the block was
            // never closed. Stop here and let the item parse normally.
            let item_keyword = token.newline_before
                && ITEM_STARTS.contains(&token.kind)
                && !matches!(token.kind, TokenKind::Let | TokenKind::Open);
            if token.kind == TokenKind::Eof || item_keyword {
                self.report(
                    Diagnostic::error("unclosed block", open.span)
                        .with_label("this `{` is never closed")
                        .with_help("close the block with `}`"),
                );
                return stmts;
            }
            let start = self.pos;
            match self.stmt() {
                Ok(stmt) => {
                    stmts.push(stmt);
                    if self.end_of_stmt().is_err() {
                        self.recover_stmt(start);
                    }
                }
                Err(Reported) => {
                    if self.pos == start {
                        self.bump();
                    }
                    self.recover_stmt(start);
                }
            }
        }
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        self.stmt_start = self.pos;
        let start = self.peek().span;
        let kind = match self.peek().kind {
            TokenKind::Let => match self.let_binding(false)? {
                LetForm::Let(binding) => StmtKind::Let(*binding),
                LetForm::Rec(bindings) => StmtKind::LetRec(bindings),
                LetForm::Decl(..) => unreachable!("declarations are top-level only"),
            },
            TokenKind::Open => {
                self.bump();
                StmtKind::Open(self.module_path()?)
            }
            _ => StmtKind::Expr(self.expr()?),
        };
        Ok(Stmt {
            kind,
            span: self.since(start),
        })
    }

    /// A statement must be followed by a new line or the `}` of its block.
    fn end_of_stmt(&mut self) -> PResult<()> {
        let token = self.peek();
        let ends = matches!(token.kind, TokenKind::RBrace | TokenKind::Eof)
            || token.newline_before
            || self.semicolon_before();
        if ends {
            return Ok(());
        }
        let diagnostic = self
            .expected_error("a new line after this statement")
            .with_help("start the next statement on its own line");
        Err(self.report(diagnostic))
    }

    /// Skips the rest of a statement that failed: to the next line, or to
    /// the `}` of the block, skipping brackets opened since token `start`.
    fn recover_stmt(&mut self, start: usize) {
        let mut depth = 0usize;
        for token in &self.tokens[start..self.pos] {
            depth = bracket_depth(depth, token.kind);
        }
        loop {
            let token = self.peek();
            match token.kind {
                TokenKind::Eof => return,
                TokenKind::RBrace if depth == 0 => return,
                _ if depth == 0 && token.newline_before => return,
                kind => depth = bracket_depth(depth, kind),
            }
            self.bump();
        }
    }

    /// `` `a ${x} b ${y} c` ``, from its TemplateHead token.
    fn template(&mut self) -> PResult<ExprKind> {
        let mut parts = Vec::new();
        let mut text_token = self.bump();
        loop {
            let text = unquote(self.text(text_token));
            if !text.is_empty() {
                parts.push(TemplatePart::Text(text));
            }
            if text_token.kind == TokenKind::TemplateTail {
                return Ok(ExprKind::Template(parts));
            }
            parts.push(TemplatePart::Expr(self.expr()?));
            match self.peek().kind {
                TokenKind::TemplateMiddle | TokenKind::TemplateTail => text_token = self.bump(),
                // The lexer already reported an interpolation left open.
                TokenKind::Eof => return Err(Reported),
                _ if self.peek().newline_before => return Err(Reported),
                _ => {
                    let diagnostic = self
                        .expected_error("`}` to end the interpolation")
                        .with_help("an interpolation holds one expression, as in `${count + 1}`");
                    return Err(self.report(diagnostic));
                }
            }
        }
    }

    /// `None`, `Http.Get` (constructors) or `Float.pi` (a value in a module).
    fn upper_path(&mut self) -> ExprKind {
        let start = self.peek().span;
        let mut segments = vec![self.bump_name()];
        while self.at(TokenKind::Dot) && self.same_line() {
            let next = self.nth(1);
            match next.kind {
                TokenKind::UpperIdent => {
                    self.bump();
                    segments.push(self.bump_name());
                }
                TokenKind::LowerIdent => {
                    self.bump();
                    segments.push(self.bump_name());
                    return ExprKind::Var(Path {
                        segments,
                        span: self.since(start),
                    });
                }
                _ => break,
            }
        }
        ExprKind::Constructor(Path {
            segments,
            span: self.since(start),
        })
    }
}

/// Whether `expr` can be assigned to: a variable, or a field or index
/// reached from one.
fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Var(path) => path.segments.len() == 1,
        ExprKind::Field { value, .. } | ExprKind::Index { value, .. } => is_place(value),
        _ => false,
    }
}

/// The number of open brackets after `kind`, starting from `depth`.
fn bracket_depth(depth: usize, kind: TokenKind) -> usize {
    match kind {
        TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace | TokenKind::TemplateHead => {
            depth + 1
        }
        TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace | TokenKind::TemplateTail => {
            depth.saturating_sub(1)
        }
        _ => depth,
    }
}

/// The operator of `a && b` or `a || b`, unless it is in parentheses,
/// which the span of an expression includes.
fn bare_logical(expr: &Expr) -> Option<(BinaryOp, Span)> {
    match &expr.kind {
        ExprKind::Binary {
            op, op_span, lhs, ..
        } if op.is_logical() && lhs.span.start == expr.span.start => Some((*op, *op_span)),
        _ => None,
    }
}

/// `expr` with its last operand of `&&` or `||` outside parentheses
/// replaced by what `f` makes of it: `a || b` becomes `a || f(b)`.
fn regroup_last(expr: Expr, f: impl FnOnce(Expr) -> Expr) -> Expr {
    match bare_logical(&expr) {
        Some(_) => regroup(expr, |lhs, rhs| (lhs, Box::new(regroup_last(*rhs, f)))),
        None => f(expr),
    }
}

/// As [`regroup_last`] for the first operand: `a || b || c` becomes
/// `f(a) || b || c`.
fn regroup_first(expr: Expr, f: impl FnOnce(Expr) -> Expr) -> Expr {
    match bare_logical(&expr) {
        Some(_) => regroup(expr, |lhs, rhs| (Box::new(regroup_first(*lhs, f)), rhs)),
        None => f(expr),
    }
}

/// The binary expression `expr` with the operands `f` gives.
fn regroup(expr: Expr, f: impl FnOnce(Box<Expr>, Box<Expr>) -> (Box<Expr>, Box<Expr>)) -> Expr {
    match expr.kind {
        ExprKind::Binary {
            op,
            op_span,
            lhs,
            rhs,
        } => {
            let (lhs, rhs) = f(lhs, rhs);
            Expr {
                span: lhs.span.to(rhs.span),
                kind: ExprKind::Binary {
                    op,
                    op_span,
                    lhs,
                    rhs,
                },
            }
        }
        _ => expr,
    }
}

fn binary_op(kind: TokenKind) -> Option<BinaryOp> {
    use BinaryOp::*;
    Some(match kind {
        TokenKind::Star => Mul,
        TokenKind::Slash => Div,
        TokenKind::Percent => Rem,
        TokenKind::StarPercent => WrappingMul,
        TokenKind::Plus => Add,
        TokenKind::Minus => Sub,
        TokenKind::PlusPercent => WrappingAdd,
        TokenKind::MinusPercent => WrappingSub,
        TokenKind::EqEq => Eq,
        TokenKind::BangEq => NotEq,
        TokenKind::Lt => Lt,
        TokenKind::LtEq => LtEq,
        TokenKind::Gt => Gt,
        TokenKind::GtEq => GtEq,
        TokenKind::AndAnd => And,
        TokenKind::OrOr => Or,
        TokenKind::QuestionQuestion => Coalesce,
        _ => return None,
    })
}
