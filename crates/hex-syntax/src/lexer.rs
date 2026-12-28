//! Turns source text into tokens (reference section 1).

use crate::diagnostic::Diagnostic;
use crate::source::{SourceFile, Span};
use crate::token::{Comment, CommentKind, FloatSuffix, IntSuffix, Token, TokenKind};

const ESCAPES_HELP: &str = r#"the escapes are `\n`, `\t`, `\\`, `\"`, `\'` and `\u{...}`"#;
const TEMPLATE_ESCAPES_HELP: &str = r#"the escapes are `\n`, `\t`, `\\`, `\"`, `\'` and `\u{...}`, and in a template string `` \` `` and `\$`"#;

/// The value of a char, string or template token: the text between its
/// delimiters (quotes, backticks, `}` and `${`), with escapes replaced and
/// `\r\n` read as `\n`.
/// Tokens with errors still give some value, so this never panics.
pub fn unquote(literal: &str) -> String {
    let inner = literal.get(1..).unwrap_or_default();
    let inner = inner
        .strip_suffix("${")
        .or_else(|| inner.strip_suffix(['"', '\'', '`']))
        .unwrap_or(inner);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        // A line break in a template string is `\n`, also in a file
        // written with `\r\n`, as in JavaScript (D325).
        if c == '\r' && chars.clone().next() == Some('\n') {
            continue;
        }
        if c != '\\' {
            out.push(c);
            continue;
        }
        let value = match chars.next() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('u') => {
                let hex: String = chars.by_ref().skip(1).take_while(|&c| c != '}').collect();
                u32::from_str_radix(&hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or(char::REPLACEMENT_CHARACTER)
            }
            Some(other) => other,
            None => break,
        };
        out.push(value);
    }
    out
}

/// The tokens of one file, ending with [`TokenKind::Eof`], its comments in
/// source order, and any errors.
#[derive(Debug)]
pub struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub diagnostics: Vec<Diagnostic>,
    /// The template strings that span lines, as the spans of their opening
    /// and closing backticks: the parser names one when an error follows
    /// its end on that line, as a missing backtick does (D325).
    pub multiline: Vec<(Span, Span)>,
}

pub fn lex(file: &SourceFile) -> Lexed {
    let mut lexer = Lexer {
        text: file.text(),
        pos: 0,
        newline_before: false,
        tokens: Vec::new(),
        comments: Vec::new(),
        diagnostics: Vec::new(),
        interpolations: Vec::new(),
        reported: Vec::new(),
        first_multiline: None,
        spanning: Vec::new(),
        multiline: Vec::new(),
    };
    lexer.run();
    let mut lexed = Lexed {
        tokens: lexer.tokens,
        comments: lexer.comments,
        diagnostics: lexer.diagnostics,
        multiline: lexer.multiline,
    };
    let base = file.base();
    if base != 0 {
        let shift = |span: &mut Span| *span = Span::new(span.start + base, span.end + base);
        lexed.tokens.iter_mut().for_each(|t| shift(&mut t.span));
        lexed.comments.iter_mut().for_each(|c| shift(&mut c.span));
        lexed.diagnostics.iter_mut().for_each(|d| d.shift(base));
        for (open, close) in lexed.multiline.iter_mut() {
            shift(open);
            shift(close);
        }
    }
    lexed
}

struct Lexer<'a> {
    text: &'a str,
    pos: usize,
    newline_before: bool,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    diagnostics: Vec<Diagnostic>,
    /// The `${` interpolations that are open, innermost last. While one is
    /// open the lexer reads code; its closing `}` switches back to text.
    interpolations: Vec<Interpolation>,
    /// The opening backticks of the template strings whose `${` was
    /// reported unclosed, so their end of file is not reported again.
    reported: Vec<usize>,
    /// Where the first template string that spans lines opens: when a
    /// backtick is never closed, the one missing may be its (D325).
    first_multiline: Option<usize>,
    /// The opening backticks of the template strings read so far that span
    /// lines.
    spanning: Vec<usize>,
    multiline: Vec<(Span, Span)>,
}

struct Interpolation {
    /// Where the `${` starts.
    start: usize,
    /// Where the template's opening backtick is.
    template_start: usize,
    /// How many `{` inside the interpolation are still open.
    braces: u32,
}

impl Lexer<'_> {
    fn run(&mut self) {
        while let Some(c) = self.peek() {
            let start = self.pos;
            match c {
                '\n' if !self.interpolations.is_empty() => {
                    // The code inside `${ }` stays on one line (D325): the
                    // `${` is reported, and the template string goes on
                    // from the line break.
                    let template = self.interpolations[0].template_start;
                    self.close_interpolations();
                    self.reported.push(template);
                    self.template_part(start, template);
                }
                '\n' => {
                    self.pos += 1;
                    self.newline_before = true;
                }
                ' ' | '\t' | '\r' => self.pos += 1,
                c if c.is_alphabetic() || c == '_' => self.name(start),
                '0'..='9' => self.number(start),
                '\'' => self.quote(start),
                '"' => self.string(start),
                '`' => self.template_part(start, start),
                '}' if self.interpolations.last().is_some_and(|i| i.braces == 0) => {
                    let interpolation = self.interpolations.pop().expect("checked above");
                    self.template_part(start, interpolation.template_start);
                }
                '/' if self.rest().starts_with("//") => self.line_comment(start),
                '/' if self.rest().starts_with("/*") => self.block_comment(start),
                _ => match self.punctuation() {
                    Some((kind, len)) => {
                        self.pos += len;
                        if let Some(interpolation) = self.interpolations.last_mut() {
                            match kind {
                                TokenKind::LBrace => interpolation.braces += 1,
                                TokenKind::RBrace => interpolation.braces -= 1,
                                _ => {}
                            }
                        }
                        self.push(kind, start);
                    }
                    None => self.unexpected(c, start),
                },
            }
        }
        self.close_interpolations();
        let start = self.pos;
        self.push(TokenKind::Eof, start);
    }

    /// Reports the interpolations still open at the end of a line or file,
    /// outermost only, and goes back to reading code.
    fn close_interpolations(&mut self) {
        let Some(outermost) = self.interpolations.first() else {
            return;
        };
        let at = outermost.start as u32;
        let template = outermost.template_start as u32;
        self.diagnostics.push(
            Diagnostic::error("unclosed interpolation", Span::new(at, at + 2))
                .with_label("this `${` is never closed")
                .with_secondary(Span::new(template, template + 1), "in this template string")
                .with_help(
                    "close it with `}` on the same line: the code in `${ }` stays on one line",
                ),
        );
        self.interpolations.clear();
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
        let line = self.rest().split('\n').next().unwrap_or_default();
        self.pos += line.strip_suffix('\r').unwrap_or(line).len();
        self.comments.push(Comment {
            kind: CommentKind::Line,
            span: self.span(start),
        });
    }

    /// A newline inside a block comment counts as a newline between the
    /// tokens around it, like a line comment's does.
    fn block_comment(&mut self, start: usize) {
        // `/**` opens a doc comment and `/***` a module's (D103), unless
        // the comment ends there (`/**/`, `/***/`) or more stars follow.
        let kind = match self.rest().as_bytes() {
            [b'/', b'*', b'*', b'*', b'*' | b'/', ..] => CommentKind::Block,
            [b'/', b'*', b'*', b'*', ..] => CommentKind::ModuleDoc,
            [b'/', b'*', b'*', b'/', ..] => CommentKind::Block,
            [b'/', b'*', b'*', ..] => CommentKind::Doc,
            _ => CommentKind::Block,
        };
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
            kind,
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

    /// A `'`: a char literal such as `'a'` or `'\n'`, or a type variable
    /// such as `'a`. A name with a closing quote right after its first
    /// character is a char; without one it is a type variable (D21.2).
    fn quote(&mut self, start: usize) {
        self.pos += 1;
        let mut ahead = self.rest().chars();
        let first = ahead.next();
        let second = ahead.next();
        if first.is_some_and(|c| c.is_alphabetic() || c == '_') && second != Some('\'') {
            self.eat_name_chars();
            if self.peek() == Some('\'') {
                // `'ab'`: meant as a char, but holds more than one character.
                self.pos += 1;
                self.too_many_chars(start);
                self.push(TokenKind::Char, start);
            } else {
                self.push(TokenKind::TypeVar, start);
            }
            return;
        }

        match self.peek() {
            Some('\'') => {
                self.pos += 1;
                self.diagnostics.push(
                    Diagnostic::error("empty character literal", self.span(start))
                        .with_label("a character literal holds exactly one character")
                        .with_help(r"for a single quote, write `'\''`"),
                );
                self.push(TokenKind::Char, start);
                return;
            }
            None | Some('\n') => {}
            Some('\\') => {
                self.escape(false);
            }
            Some(c) => self.pos += c.len_utf8(),
        }

        if self.peek() == Some('\'') {
            self.pos += 1;
        } else {
            // `'12'`: look for the closing quote on this line, as long as no
            // space comes first, so the whole literal is reported once.
            let line = self.rest().split('\n').next().unwrap_or_default();
            match line.find(['\'', ' ', '\t']) {
                Some(end) if line[end..].starts_with('\'') => {
                    self.pos += end + 1;
                    self.too_many_chars(start);
                }
                _ => self.diagnostics.push(
                    Diagnostic::error(
                        "unclosed character literal",
                        Span::new(start as u32, start as u32 + 1),
                    )
                    .with_label("this character literal is never closed")
                    .with_help("close it with `'`, as in `'a'`"),
                ),
            }
        }
        self.push(TokenKind::Char, start);
    }

    fn too_many_chars(&mut self, start: usize) {
        let span = self.span(start);
        let inner = &self.text[start + 1..self.pos - 1];
        self.diagnostics.push(
            Diagnostic::error("character literal holds more than one character", span)
                .with_label("more than one character")
                .with_help(format!("for a string, use double quotes: `\"{inner}\"`")),
        );
    }

    /// A string literal. A raw newline ends it with an error (D23).
    fn string(&mut self, start: usize) {
        self.pos += 1;
        loop {
            match self.peek() {
                Some('"') => {
                    self.pos += 1;
                    break;
                }
                Some('\\') => {
                    self.escape(false);
                }
                None | Some('\n') => {
                    self.unclosed("string literal", "`\"`", start);
                    break;
                }
                Some(c) => self.pos += c.len_utf8(),
            }
        }
        self.push(TokenKind::String, start);
    }

    /// Reports a template string that reaches the end of the file, at its
    /// opening backtick (D325). An earlier template string that spans
    /// lines is named too: if its closing backtick is the one missing, the
    /// backticks after it pair up wrongly and the last one is left open.
    fn unclosed_template(&mut self, opening: usize) {
        if self.reported.contains(&opening) {
            return;
        }
        let at = Span::new(opening as u32, opening as u32 + 1);
        let mut diagnostic = Diagnostic::error("unclosed template string", at)
            .with_label("this template string is never closed")
            .with_help("close it with a backtick; a template string may span lines, so it ends at the next backtick");
        if let Some(first) = self.first_multiline.filter(|first| *first < opening) {
            let first = first as u32;
            diagnostic = diagnostic.with_secondary(
                Span::new(first, first + 1),
                "or this one, which spans lines, is the one missing its backtick",
            );
        }
        self.diagnostics.push(diagnostic);
    }

    /// Reports a string that reaches the end of its line (D23) or file.
    /// `opening` is where its opening quote is.
    fn unclosed(&mut self, what: &str, quote: &str, opening: usize) {
        if self.text[..self.pos].ends_with('\r') {
            self.pos -= 1;
        }
        self.diagnostics.push(
            Diagnostic::error(
                format!("unclosed {what}"),
                Span::new(opening as u32, opening as u32 + 1),
            )
            .with_label(format!("this {what} is never closed"))
            .with_help(format!(
                r"close it with {quote} on the same line; for a line break, write `\n`"
            )),
        );
    }

    /// The text of a template string from its opening backtick, or from the
    /// `}` that closes an interpolation, up to the closing backtick or the
    /// next `${`. `template_start` is where the opening backtick is.
    fn template_part(&mut self, start: usize, template_start: usize) {
        let head = self.text[start..].starts_with('`');
        // After an unclosed `${`, the part goes on from the line break.
        if self.text[start..].starts_with('\n') {
            self.first_multiline.get_or_insert(template_start);
        }
        self.pos += 1;
        let kind = loop {
            match self.peek() {
                Some('`') => {
                    if self.spanning.contains(&template_start) {
                        let open = Span::new(template_start as u32, template_start as u32 + 1);
                        let close = Span::new(self.pos as u32, self.pos as u32 + 1);
                        self.multiline.push((open, close));
                    }
                    self.pos += 1;
                    break if head {
                        TokenKind::Template
                    } else {
                        TokenKind::TemplateTail
                    };
                }
                Some('$') if self.rest().starts_with("${") => {
                    self.interpolations.push(Interpolation {
                        start: self.pos,
                        template_start,
                        braces: 0,
                    });
                    self.pos += 2;
                    break if head {
                        TokenKind::TemplateHead
                    } else {
                        TokenKind::TemplateMiddle
                    };
                }
                Some('\\') => {
                    self.escape(true);
                }
                Some('\n') => {
                    // A template string may span lines, as written (D325).
                    self.first_multiline.get_or_insert(template_start);
                    if !self.spanning.contains(&template_start) {
                        self.spanning.push(template_start);
                    }
                    self.pos += 1;
                }
                None => {
                    self.unclosed_template(template_start);
                    break if head {
                        TokenKind::Template
                    } else {
                        TokenKind::TemplateTail
                    };
                }
                Some(c) => self.pos += c.len_utf8(),
            }
        };
        self.push(kind, start);
    }

    /// Eats one escape sequence starting at its `\` (reference §2) and
    /// returns its value, or reports it and returns `None`. A template
    /// string also has `` \` `` and `\$` (D345).
    fn escape(&mut self, in_template: bool) -> Option<char> {
        let start = self.pos;
        self.pos += 1;
        let c = match self.peek() {
            None | Some('\n' | '\r') => {
                self.diagnostics.push(
                    Diagnostic::error(r"expected an escape after `\`", self.span(start))
                        .with_help(ESCAPES_HELP),
                );
                return None;
            }
            Some(c) => c,
        };
        self.pos += c.len_utf8();
        match c {
            'n' => Some('\n'),
            't' => Some('\t'),
            '\\' => Some('\\'),
            '"' => Some('"'),
            '\'' => Some('\''),
            '`' | '$' if in_template => Some(c),
            'u' => self.unicode_escape(start),
            _ => {
                let help = if in_template {
                    TEMPLATE_ESCAPES_HELP
                } else {
                    ESCAPES_HELP
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        format!(r"unknown escape `\{}`", c.escape_debug()),
                        self.span(start),
                    )
                    .with_label("not a valid escape")
                    .with_help(help),
                );
                None
            }
        }
    }

    /// The rest of `\u{...}`, after the `\u` that starts at `start`.
    fn unicode_escape(&mut self, start: usize) -> Option<char> {
        let help = r"write a Unicode escape as `\u{...}` with 1 to 6 hex digits, as in `\u{1F600}`";
        if !self.rest().starts_with('{') {
            self.diagnostics.push(
                Diagnostic::error(r"expected `{` after `\u`", self.span(start)).with_help(help),
            );
            return None;
        }
        self.pos += 1;
        let digits_start = self.pos;
        self.eat_while(|c| c.is_ascii_hexdigit());
        let digits = &self.text[digits_start..self.pos];
        if !self.rest().starts_with('}') {
            let label = match self.peek() {
                Some(c) if c != '"' && c != '\'' && c != '\n' => "expected a hex digit or `}`",
                _ => "expected `}`",
            };
            self.diagnostics.push(
                Diagnostic::error("unclosed Unicode escape", self.span(start))
                    .with_label(label)
                    .with_help(help),
            );
            return None;
        }
        self.pos += 1;
        let message = if digits.is_empty() {
            "empty Unicode escape".to_string()
        } else if digits.len() > 6 {
            "Unicode escape has more than 6 hex digits".to_string()
        } else {
            let value = u32::from_str_radix(digits, 16).expect("hex digits");
            match char::from_u32(value) {
                Some(c) => return Some(c),
                None => format!(r"`\u{{{digits}}}` is not a Unicode scalar value"),
            }
        };
        let help = if digits.is_empty() || digits.len() > 6 {
            help
        } else {
            "characters are 0 to D7FF and E000 to 10FFFF; surrogates (D800 to DFFF) are not allowed"
        };
        self.diagnostics
            .push(Diagnostic::error(message, self.span(start)).with_help(help));
        None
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
            (b"??", QuestionQuestion),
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
