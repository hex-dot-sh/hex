//! Turns tokens into a syntax tree (reference sections 4–9).
//!
//! Each parse function reports its own errors and returns `Err(Reported)`;
//! the item loop then skips ahead to the next item, so one mistake gives
//! one error instead of a cascade.

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::lexer::{lex, unquote};
use crate::source::{SourceFile, Span};
use crate::token::{Token, TokenKind};

/// The syntax tree of one file, plus every lexer and parser error.
#[derive(Debug)]
pub struct Parsed {
    pub module: SourceModule,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn parse(file: &SourceFile) -> Parsed {
    let lexed = lex(file);
    let mut parser = Parser {
        file,
        tokens: &lexed.tokens,
        pos: 0,
        diagnostics: lexed.diagnostics,
    };
    let items = parser.items(false);
    Parsed {
        module: SourceModule { items },
        diagnostics: parser.diagnostics,
    }
}

/// An error that has already been added to the diagnostics.
struct Reported;

type PResult<T> = Result<T, Reported>;

struct Parser<'a> {
    file: &'a SourceFile,
    tokens: &'a [Token],
    pos: usize,
    diagnostics: Vec<Diagnostic>,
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
        } else if token.newline_before && mid_construct {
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

    fn report(&mut self, diagnostic: Diagnostic) -> Reported {
        self.diagnostics.push(diagnostic);
        Reported
    }

    fn expect(&mut self, kind: TokenKind, expected: &str) -> PResult<Token> {
        self.eat(kind).ok_or_else(|| self.expected(expected))
    }

    /// Skips to the next token that starts an item on a new line, or to the
    /// `}` that ends the enclosing module, without leaving any brackets.
    fn recover(&mut self, in_module: bool) {
        let mut depth = 0usize;
        loop {
            let token = self.peek();
            match token.kind {
                TokenKind::Eof => return,
                TokenKind::RBrace if depth == 0 && in_module => return,
                kind if depth == 0 && token.newline_before && ITEM_STARTS.contains(&kind) => return,
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::TemplateHead => depth += 1,
                TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
                | TokenKind::TemplateTail => depth = depth.saturating_sub(1),
                _ => {}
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
                    items.push(item);
                    if self.end_of_item(in_module).is_err() {
                        self.recover(in_module);
                    }
                }
                Err(Reported) => {
                    if self.pos == start {
                        self.bump();
                    }
                    self.recover(in_module);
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
            || (in_module && token.kind == TokenKind::RBrace);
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
        let visibility = self.visibility()?;
        let kind = match self.peek().kind {
            TokenKind::Let => ItemKind::Let(self.let_item()?),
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
                let diagnostic = self.expected_error_with("an item", false).with_help(
                    "a file holds `let`, `type`, `module`, `open` and `include` items; \
                         put other code inside a function such as `main`",
                );
                return Err(self.report(diagnostic));
            }
        };
        Ok(Item {
            decorators,
            visibility,
            kind,
            span: self.since(start),
        })
    }

    /// `pub`, `pub(package)`, or nothing.
    fn visibility(&mut self) -> PResult<Visibility> {
        if self.eat(TokenKind::Pub).is_none() {
            return Ok(Visibility::Private);
        }
        if !self.at(TokenKind::LParen) || self.peek().newline_before {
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

    /// `@name`, `@name.sub`, `@name(arg, ...)`.
    fn decorator(&mut self) -> PResult<Decorator> {
        let at = self.bump();
        let mut segments = vec![self.lower_name("a decorator name after `@`")?];
        while self.at(TokenKind::Dot) {
            self.bump();
            segments.push(self.lower_name("a name after `.`")?);
        }
        let name = Path {
            span: segments[0]
                .span
                .to(segments.last().expect("one segment").span),
            segments,
        };
        let args = if self.at(TokenKind::LParen) && !self.peek().newline_before {
            self.bump();
            let mut args = Vec::new();
            while !self.at(TokenKind::RParen) {
                args.push(self.expr()?);
                if self.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "`,` or `)`")?;
            Some(args)
        } else {
            None
        };
        Ok(Decorator {
            name,
            args,
            span: self.since(at.span),
        })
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

    /// `let name: t = value`
    fn let_item(&mut self) -> PResult<LetItem> {
        self.bump();
        let name = self.binding_name("value", "let total = 0")?;
        let annotation = match self.eat(TokenKind::Colon) {
            Some(_) => Some(self.type_expr()?),
            None => None,
        };
        self.expect(TokenKind::Eq, "`=`")?;
        let value = self.expr()?;
        Ok(LetItem {
            name,
            annotation,
            value,
        })
    }

    /// `type name<'a, 'b> = definition`
    fn type_item(&mut self, opaque: bool) -> PResult<TypeItem> {
        self.bump();
        let name = self.binding_name("type", "type user = ...")?;
        let mut params = Vec::new();
        if self.at(TokenKind::Lt) && !self.peek().newline_before {
            self.bump();
            loop {
                let param = self.expect(TokenKind::TypeVar, "a type variable such as `'a`")?;
                params.push(self.name(param));
                if self.eat(TokenKind::Comma).is_none() || self.at(TokenKind::Gt) {
                    break;
                }
            }
            self.expect(TokenKind::Gt, "`,` or `>`")?;
        }
        self.expect(TokenKind::Eq, "`=`")?;
        let definition = self.type_expr()?;
        Ok(TypeItem {
            opaque,
            name,
            params,
            definition,
        })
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
        self.expect(TokenKind::Eq, "`=`")?;
        let open = self.expect(TokenKind::LBrace, "`{`")?;
        let items = self.items(true);
        if self.eat(TokenKind::RBrace).is_none() {
            // Keep the items: only the closing brace is missing.
            self.report(
                Diagnostic::error("unclosed module", open.span)
                    .with_label("this `{` is never closed")
                    .with_secondary(name.span, "in this module")
                    .with_help("close the module with `}`"),
            );
        }
        Ok(ItemKind::Module { name, items })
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
        let token = self.peek();
        match token.kind {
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
                if self.at(TokenKind::Lt) && !self.peek().newline_before {
                    self.bump();
                    loop {
                        args.push(self.type_expr()?);
                        if self.eat(TokenKind::Comma).is_none() || self.at(TokenKind::Gt) {
                            break;
                        }
                    }
                    self.expect(TokenKind::Gt, "`,` or `>`")?;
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

    // Expressions. Only literals and names so far; the rest comes in T10.

    fn expr(&mut self) -> PResult<Expr> {
        let token = self.peek();
        let kind = match token.kind {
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
            TokenKind::LParen if self.nth(1).kind == TokenKind::RParen => {
                self.bump();
                self.bump();
                ExprKind::Unit
            }
            TokenKind::LowerIdent => {
                self.bump();
                ExprKind::Var(Path {
                    segments: vec![self.name(token)],
                    span: token.span,
                })
            }
            TokenKind::UpperIdent => self.upper_path(),
            _ => return Err(self.expected("an expression")),
        };
        Ok(Expr {
            kind,
            span: self.since(token.span),
        })
    }

    /// `None`, `Http.Get` (constructors) or `Float.pi` (a value in a module).
    fn upper_path(&mut self) -> ExprKind {
        let start = self.peek().span;
        let mut segments = vec![self.bump_name()];
        while self.at(TokenKind::Dot) {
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
