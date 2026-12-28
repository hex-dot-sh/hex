//! Tokens produced by the lexer (reference section 1 and 3).

use crate::source::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// True when at least one newline separates this token from the one
    /// before it. The parser uses this to end expressions (reference §1).
    pub newline_before: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    // Names. Their text is read back from the source through the span.
    /// `count`, `parseUser`, and names that start with `_` such as `_args`.
    LowerIdent,
    /// `Some`, `Http`, `Eq`.
    UpperIdent,
    /// `'a`, `'err`.
    TypeVar,
    /// The wildcard `_` on its own.
    Underscore,

    // Number literals (reference §2). The value is read back from the span.
    /// `42`, `1_000`, `0xff`, `7i32`, `0xffu32`.
    Int(Option<IntSuffix>),
    /// `3.14`, `1e9`, `2.5e-3`, `1.5f32`, `1f32`.
    Float(Option<FloatSuffix>),
    /// `'a'`, `'\n'`, `'\u{1F600}'`. The value comes from [`unquote`].
    ///
    /// [`unquote`]: crate::lexer::unquote
    Char,
    /// `"hi"`. The value comes from [`unquote`].
    ///
    /// [`unquote`]: crate::lexer::unquote
    String,

    // Template strings (reference §2). `` `a ${x} b ${y} c` `` lexes as
    // TemplateHead `` `a ${ ``, `x`, TemplateMiddle `} b ${`, `y`,
    // TemplateTail `` } c` ``. Values come from [`unquote`] as well.
    //
    // [`unquote`]: crate::lexer::unquote
    /// `` `no interpolation` ``
    Template,
    /// `` `text${ ``
    TemplateHead,
    /// `}text${`
    TemplateMiddle,
    /// `` }text` ``
    TemplateTail,

    // Keywords, in the order of reference §1.
    And,
    As,
    Break,
    Catch,
    Continue,
    Derive,
    Downto,
    Else,
    False,
    For,
    If,
    Impl,
    In,
    Include,
    Let,
    Module,
    Mut,
    Opaque,
    Open,
    Pub,
    Rec,
    Return,
    SelfValue,
    Switch,
    To,
    Trait,
    True,
    Try,
    Type,
    Where,
    While,

    // Operators (reference §3).
    /// `.`
    Dot,
    /// `->`
    Arrow,
    /// `?`
    Question,
    /// `!`
    Bang,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `*%`
    StarPercent,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `+%`
    PlusPercent,
    /// `-%`
    MinusPercent,
    /// `==`
    EqEq,
    /// `!=`
    BangEq,
    /// `<`
    Lt,
    /// `<=`
    LtEq,
    /// `>`
    Gt,
    /// `>=`
    GtEq,
    /// `&&`
    AndAnd,
    /// `||`
    OrOr,
    /// `??`
    QuestionQuestion,
    /// `=`
    Eq,

    // Other punctuation.
    /// `=>`
    FatArrow,
    /// `...`
    DotDotDot,
    /// `..`
    DotDot,
    /// `~`
    Tilde,
    /// `@`
    At,
    /// `:`
    Colon,
    /// `,`
    Comma,
    /// `|`
    Pipe,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `{`
    LBrace,
    /// `}`
    RBrace,

    /// End of file. Its span is empty and sits at the end of the text.
    Eof,
}

/// The type suffix of an integer literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntSuffix {
    I8,
    I16,
    I32,
    I64,
    I128,
    U8,
    U16,
    U32,
    U64,
    U128,
}

/// The type suffix of a float literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatSuffix {
    F32,
}

impl FloatSuffix {
    pub fn as_str(self) -> &'static str {
        match self {
            FloatSuffix::F32 => "f32",
        }
    }
}

impl IntSuffix {
    pub fn as_str(self) -> &'static str {
        use IntSuffix::*;
        match self {
            I8 => "i8",
            I16 => "i16",
            I32 => "i32",
            I64 => "i64",
            I128 => "i128",
            U8 => "u8",
            U16 => "u16",
            U32 => "u32",
            U64 => "u64",
            U128 => "u128",
        }
    }

    pub fn parse(text: &str) -> Option<IntSuffix> {
        use IntSuffix::*;
        Some(match text {
            "i8" => I8,
            "i16" => I16,
            "i32" => I32,
            "i64" => I64,
            "i128" => I128,
            "u8" => U8,
            "u16" => U16,
            "u32" => U32,
            "u64" => U64,
            "u128" => U128,
            _ => return None,
        })
    }
}

impl TokenKind {
    /// The keyword spelled `text`, if any.
    pub fn keyword(text: &str) -> Option<TokenKind> {
        use TokenKind::*;
        Some(match text {
            "and" => And,
            "as" => As,
            "break" => Break,
            "catch" => Catch,
            "continue" => Continue,
            "derive" => Derive,
            "downto" => Downto,
            "else" => Else,
            "false" => False,
            "for" => For,
            "if" => If,
            "impl" => Impl,
            "in" => In,
            "include" => Include,
            "let" => Let,
            "module" => Module,
            "mut" => Mut,
            "opaque" => Opaque,
            "open" => Open,
            "pub" => Pub,
            "rec" => Rec,
            "return" => Return,
            "self" => SelfValue,
            "switch" => Switch,
            "to" => To,
            "trait" => Trait,
            "true" => True,
            "try" => Try,
            "type" => Type,
            "where" => Where,
            "while" => While,
            _ => return None,
        })
    }
}

/// A comment, kept as trivia next to the tokens so `hex fmt` can print it
/// back. The span covers the whole comment, delimiters included, but not the
/// newline after a line comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comment {
    pub kind: CommentKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommentKind {
    /// `// ...`, with any number of slashes: `/// ...` is `//` and a `/`.
    Line,
    /// `/** ... */`, attached to the next item (D103).
    Doc,
    /// `/*** ... */`, the documentation of a file's module when it is the
    /// first thing in the file.
    ModuleDoc,
    /// `/* ... */`, which can nest. `/**/` and `/**** ... */` are block
    /// comments too.
    Block,
}

/// The text of a doc comment, `comment`, without its `/**` (or `/***`)
/// and `*/`, for a hover or a page of `hex doc`.
///
/// A comment on one line is its text. In one of several lines, the
/// lines lose the indentation they share, and when each starts with `*`,
/// as in JSDoc, that `*` and one space after it.
pub fn doc_text(comment: &str) -> String {
    let lines: Vec<&str> = doc_lines(comment)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    lines.join("\n").trim().to_string()
}

/// The lines of [`doc_text`] before the blank ones at its ends go, each
/// with the offset in `comment` where it starts: what is in a doc comment
/// can be pointed at, as the lines of an example are.
pub fn doc_lines(comment: &str) -> Vec<(usize, &str)> {
    let body = comment
        .strip_prefix("/***")
        .or_else(|| comment.strip_prefix("/**"))
        .unwrap_or(comment);
    let body = body.strip_suffix("*/").unwrap_or(body);
    let mut lines: Vec<&str> = body.lines().collect();
    // The text after the opener is on the comment's own line, so it has
    // no indentation to share with the lines below it.
    let Some(first) = lines.first().map(|line| line.trim()) else {
        return Vec::new();
    };
    let rest: Vec<&str> = lines.split_off(1);
    let starred = rest.iter().any(|line| !line.trim().is_empty())
        && rest
            .iter()
            .filter(|line| !line.trim().is_empty())
            .all(|line| line.trim_start().starts_with('*'));
    let rest: Vec<&str> = if starred {
        rest.iter()
            .map(|line| {
                let line = line.trim_start();
                let line = line.strip_prefix('*').unwrap_or(line);
                line.strip_prefix(' ').unwrap_or(line)
            })
            .collect()
    } else {
        let shared = rest
            .iter()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start().len())
            .min()
            .unwrap_or(0);
        rest.iter()
            .map(|line| line.get(shared..).unwrap_or_else(|| line.trim_start()))
            .collect()
    };
    // Each line is a part of `comment`, so where it starts is known.
    let start = comment.as_ptr() as usize;
    std::iter::once(first)
        .chain(rest)
        .map(|line| {
            let line = line.trim_end();
            (line.as_ptr() as usize - start, line)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{doc_lines, doc_text};

    #[test]
    fn the_lines_of_a_doc_comment_know_where_they_are() {
        let comment = "/**\n  `f(x)` does it.\n\n  ```hex\n    f(1) == 2\n  ```\n  */";
        for (at, line) in doc_lines(comment) {
            assert_eq!(&comment[at..at + line.len()], line);
        }
        let lines = doc_lines(comment);
        assert_eq!(lines[4], (34, "  f(1) == 2"));
        // JSDoc: the `*` and the space after it are not in the line.
        let starred = "/**\n * Adds.\n *\n *   indented\n */";
        let lines = doc_lines(starred);
        assert_eq!(lines[1], (7, "Adds."));
        assert_eq!(lines[3], (19, "  indented"));
    }

    #[test]
    fn a_doc_comment_loses_its_markers() {
        assert_eq!(doc_text("/** One line. */"), "One line.");
        assert_eq!(doc_text("/*** The module. */"), "The module.");
        assert_eq!(doc_text("/** */"), "");
        assert_eq!(doc_text("/**\nFirst.\n\nSecond.\n*/"), "First.\n\nSecond.");
        // The lines lose the indentation they share, and no more.
        assert_eq!(
            doc_text("/**\n  `f(x)` does it.\n\n  ```hex\n    f(1) == 2\n  ```\n  */"),
            "`f(x)` does it.\n\n```hex\n  f(1) == 2\n```"
        );
        // JSDoc: a `*` at the start of each line goes, with one space.
        assert_eq!(
            doc_text("/**\n * Adds.\n *\n *   indented\n */"),
            "Adds.\n\n  indented"
        );
        assert_eq!(
            doc_text("/** Starts here\n * and goes on. */"),
            "Starts here\nand goes on."
        );
    }
}
