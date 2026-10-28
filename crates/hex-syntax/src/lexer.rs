//! Turns source text into tokens (reference section 1).

use crate::diagnostic::Diagnostic;
use crate::source::{SourceFile, Span};
use crate::token::{Comment, CommentKind, FloatSuffix, IntSuffix, Token, TokenKind};

/// The tokens of one file, ending with [`TokenKind::Eof`], its comments in
/// source order, and any errors.
#[derive(Debug)]
pub struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn lex(file: &SourceFile) -> Lexed {
    let mut lexer = Lexer {
        text: file.text(),
        pos: 0,
        newline_before: false,
        tokens: Vec::new(),
        comments: Vec::new(),
        diagnostics: Vec::new(),
    };
    lexer.run();
    Lexed {
        tokens: lexer.tokens,
        comments: lexer.comments,
        diagnostics: lexer.diagnostics,
    }
}

struct Lexer<'a> {
    text: &'a str,
    pos: usize,
    newline_before: bool,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    diagnostics: Vec<Diagnostic>,
}

impl Lexer<'_> {
    fn run(&mut self) {
        while let Some(c) = self.peek() {
            let start = self.pos;
            match c {
                '\n' => {
                    self.pos += 1;
                    self.newline_before = true;
                }
                ' ' | '\t' | '\r' => self.pos += 1,
                c if c.is_alphabetic() || c == '_' => self.name(start),
                '0'..='9' => self.number(start),
                '\'' => self.type_var(start),
                '/' if self.rest().starts_with("//") => self.line_comment(start),
                '/' if self.rest().starts_with("/*") => self.block_comment(start),
                _ => match self.punctuation() {
                    Some((kind, len)) => {
                        self.pos += len;
                        self.push(kind, start);
                    }
                    None => self.unexpected(c, start),
                },
            }
        }
        let start = self.pos;
        self.push(TokenKind::Eof, start);
    }

    fn rest(&self) -> &str {
        &self.text[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat_while(&mut self, mut keep: impl FnMut(char) -> bool) {
        let rest = self.rest();
        self.pos += rest.find(|c| !keep(c)).unwrap_or(rest.len());
    }

    fn line_comment(&mut self, start: usize) {
        let is_doc = self.rest().starts_with("///") && !self.rest().starts_with("////");
        let line = self.rest().split('\n').next().unwrap_or_default();
        self.pos += line.strip_suffix('\r').unwrap_or(line).len();
        let kind = if is_doc {
            CommentKind::Doc
        } else {
            CommentKind::Line
        };
        self.comments.push(Comment {
            kind,
            span: self.span(start),
        });
    }

    /// A newline inside a block comment counts as a newline between the
    /// tokens around it, like a line comment's does.
    fn block_comment(&mut self, start: usize) {
        // Start offsets of the comments that are still open, outermost first.
        let mut open = vec![start];
        self.pos += 2;
        while let Some(&innermost) = open.last() {
            let rest = self.rest();
            let Some(next) = rest.find(['/', '*', '\n']) else {
                self.pos = self.text.len();
                let outermost = open[0];
                let mut diagnostic = Diagnostic::error(
                    "unclosed block comment",
                    Span::new(outermost as u32, outermost as u32 + 2),
                )
                .with_label("this comment is never closed")
                .with_help(
                    "close it with `*/`; block comments nest, so every `/*` needs its own `*/`",
                );
                if innermost != outermost {
                    diagnostic = diagnostic.with_secondary(
                        Span::new(innermost as u32, innermost as u32 + 2),
                        "this nested comment is not closed either",
                    );
                }
                self.diagnostics.push(diagnostic);
                break;
            };
            self.pos += next;
            if self.rest().starts_with("/*") {
                open.push(self.pos);
                self.pos += 2;
            } else if self.rest().starts_with("*/") {
                open.pop();
                self.pos += 2;
            } else {
                if self.rest().starts_with('\n') {
                    self.newline_before = true;
                }
                self.pos += 1;
            }
        }
        self.comments.push(Comment {
            kind: CommentKind::Block,
            span: self.span(start),
        });
    }

    fn push(&mut self, kind: TokenKind, start: usize) {
        self.tokens.push(Token {
            kind,
            span: Span::new(start as u32, self.pos as u32),
            newline_before: self.newline_before,
        });
        self.newline_before = false;
    }

    /// Eats the rest of a name. Non-ASCII letters are eaten too, so that a
    /// name like `héllo` stays one token, and reported once (D21.1).
    fn eat_name_chars(&mut self) {
        let start = self.pos;
        let rest = &self.text[self.pos..];
        let len = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        self.pos += len;
        if let Some((offset, c)) = rest[..len].char_indices().find(|(_, c)| !c.is_ascii()) {
            let at = (start + offset) as u32;
            self.diagnostics.push(
                Diagnostic::error(
                    format!("invalid character `{c}` in a name"),
                    Span::new(at, at + c.len_utf8() as u32),
                )
                .with_label("not an ASCII letter or digit")
                .with_help("names may only contain ASCII letters, digits and `_`"),
            );
        }
    }

    fn name(&mut self, start: usize) {
        self.eat_name_chars();
        let text = &self.text[start..self.pos];
        let kind = if text == "_" {
            TokenKind::Underscore
        } else if let Some(keyword) = TokenKind::keyword(text) {
            keyword
        } else if text.starts_with(char::is_uppercase) {
            TokenKind::UpperIdent
        } else {
            TokenKind::LowerIdent
        };
        self.push(kind, start);
    }

    fn type_var(&mut self, start: usize) {
        self.pos += 1;
        if self.peek().is_some_and(|c| c.is_alphabetic() || c == '_') {
            self.eat_name_chars();
            self.push(TokenKind::TypeVar, start);
        } else {
            self.diagnostics.push(
                Diagnostic::error("expected a type variable name after `'`", self.span(start))
                    .with_label("type variable names start with a letter")
                    .with_help("write a type variable like `'a` or `'err`"),
            );
        }
    }

    /// A number literal (reference §2). Range checks happen in the type
    /// checker, which knows the literal's type.
    fn number(&mut self, start: usize) {
        let (base, base_name, article) = match self.rest().get(..2) {
            Some("0x") => (16, "hex", "a"),
            Some("0o") => (8, "octal", "an"),
            Some("0b") => (2, "binary", "a"),
            _ => (10, "decimal", "a"),
        };
        if base != 10 {
            self.pos += 2;
        }

        // Decimal digits are eaten in every base, so `0b102` reports the `2`
        // as a bad digit instead of as the start of a suffix.
        let digits_start = self.pos;
        self.eat_while(|c| c.is_ascii_digit() || c == '_' || (base == 16 && c.is_ascii_hexdigit()));
        let digits_end = self.pos;

        let mut is_float = false;
        if base == 10 {
            // D21.3: a float needs a digit on both sides of the dot, so
            // `1..9` is a range and `1.` is not a float.
            let rest = self.rest().as_bytes();
            if rest.first() == Some(&b'.') && rest.get(1).is_some_and(u8::is_ascii_digit) {
                self.pos += 1;
                self.eat_while(|c| c.is_ascii_digit() || c == '_');
                is_float = true;
            }
            let rest = self.rest().as_bytes();
            if matches!(rest.first(), Some(b'e' | b'E')) {
                let sign = usize::from(matches!(rest.get(1), Some(b'+' | b'-')));
                if rest.get(1 + sign).is_some_and(u8::is_ascii_digit) {
                    self.pos += 1 + sign;
                    self.eat_while(|c| c.is_ascii_digit() || c == '_');
                    is_float = true;
                }
            }
        }

        let suffix_start = self.pos;
        self.eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
        let suffix = &self.text[suffix_start..self.pos];
        let suffix_span = self.span(suffix_start);

        let digits = &self.text[digits_start..digits_end];
        if !digits.contains(|c: char| c != '_') {
            self.diagnostics.push(
                Diagnostic::error(
                    format!("missing digits after `{}`", &self.text[start..digits_start]),
                    Span::new(start as u32, digits_end as u32),
                )
                .with_label(format!("this {base_name} literal has no digits"))
                .with_help(format!(
                    "write at least one digit, as in `{}0`",
                    &self.text[start..digits_start]
                )),
            );
        } else if let Some((offset, digit)) = digits
            .char_indices()
            .find(|&(_, c)| c.to_digit(base).is_none() && c != '_')
        {
            let at = (digits_start + offset) as u32;
            let allowed = if base == 2 { "0 and 1" } else { "0 to 7" };
            self.diagnostics.push(
                Diagnostic::error(
                    format!("digit `{digit}` is not valid in {article} {base_name} literal"),
                    Span::new(at, at + 1),
                )
                .with_label(format!("not {article} {base_name} digit"))
                .with_help(format!(
                    "{base_name} literals use only the digits {allowed}"
                )),
            );
        }

        let kind = match (suffix, IntSuffix::parse(suffix)) {
            ("", _) if is_float => TokenKind::Float(None),
            ("", _) => TokenKind::Int(None),
            (_, Some(int)) if !is_float => TokenKind::Int(Some(int)),
            (_, Some(_)) => {
                self.diagnostics.push(
                    Diagnostic::error(
                        format!("integer suffix `{suffix}` on a float literal"),
                        suffix_span,
                    )
                    .with_label("not a float suffix")
                    .with_help("remove the suffix for a `float`, or write `f32`"),
                );
                TokenKind::Float(None)
            }
            ("f32", _) if base == 10 => TokenKind::Float(Some(FloatSuffix::F32)),
            ("f32", _) => {
                self.diagnostics.push(
                    Diagnostic::error(
                        format!("float suffix `f32` on {article} {base_name} literal"),
                        suffix_span,
                    )
                    .with_label("not an integer suffix")
                    .with_help("hex, octal and binary literals are always integers; write the value in decimal"),
                );
                TokenKind::Int(None)
            }
            ("e" | "E", _) if base == 10 => {
                self.diagnostics.push(
                    Diagnostic::error("missing digits in the exponent", suffix_span)
                        .with_label(format!("expected digits after `{suffix}`"))
                        .with_help("write the exponent as in `1e9` or `2.5e-3`"),
                );
                TokenKind::Float(None)
            }
            _ => {
                let help = if suffix == "f64" {
                    "`float` is already 64-bit, so write the literal without a suffix"
                } else {
                    "the suffixes are `i8`, `i16`, `i32`, `i64`, `i128`, `u8`, `u16`, `u32`, `u64`, `u128` and `f32`"
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        format!("invalid suffix `{suffix}` on a number literal"),
                        suffix_span,
                    )
                    .with_label("not a type suffix")
                    .with_help(help),
                );
                if is_float {
                    TokenKind::Float(None)
                } else {
                    TokenKind::Int(None)
                }
            }
        };
        self.push(kind, start);
    }

    /// The longest operator or punctuation token at the current position.
    fn punctuation(&self) -> Option<(TokenKind, usize)> {
        use TokenKind::*;
        let rest = &self.text.as_bytes()[self.pos..];
        let three: &[(&[u8], TokenKind)] = &[(b"...", DotDotDot)];
        let two: &[(&[u8], TokenKind)] = &[
            (b"..", DotDot),
            (b"->", Arrow),
            (b"=>", FatArrow),
            (b"*%", StarPercent),
            (b"+%", PlusPercent),
            (b"-%", MinusPercent),
            (b"==", EqEq),
            (b"!=", BangEq),
            (b"<=", LtEq),
            (b">=", GtEq),
            (b"&&", AndAnd),
            (b"||", OrOr),
        ];
        for &(spelling, kind) in three.iter().chain(two) {
            if rest.starts_with(spelling) {
                return Some((kind, spelling.len()));
            }
        }
        let kind = match rest.first()? {
            b'.' => Dot,
            b'?' => Question,
            b'!' => Bang,
            b'*' => Star,
            b'/' => Slash,
            b'%' => Percent,
            b'+' => Plus,
            b'-' => Minus,
            b'<' => Lt,
            b'>' => Gt,
            b'=' => Eq,
            b'~' => Tilde,
            b'@' => At,
            b':' => Colon,
            b',' => Comma,
            b'|' => Pipe,
            b'(' => LParen,
            b')' => RParen,
            b'[' => LBracket,
            b']' => RBracket,
            b'{' => LBrace,
            b'}' => RBrace,
            _ => return None,
        };
        Some((kind, 1))
    }

    fn unexpected(&mut self, c: char, start: usize) {
        self.pos += c.len_utf8();
        let help = match c {
            ';' => Some("Hex has no semicolons; start the next statement on a new line"),
            '&' => Some("use `&&` for logical and; Hex has no bitwise operators"),
            '^' => Some("Hex has no bitwise operators"),
            _ => None,
        };
        let mut diagnostic = Diagnostic::error(
            format!("unexpected character `{}`", c.escape_debug()),
            self.span(start),
        );
        if let Some(help) = help {
            diagnostic = diagnostic.with_help(help);
        }
        self.diagnostics.push(diagnostic);
    }

    fn span(&self, start: usize) -> Span {
        Span::new(start as u32, self.pos as u32)
    }
}
