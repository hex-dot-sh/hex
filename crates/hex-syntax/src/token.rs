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
    Continue,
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
            "continue" => Continue,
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
    /// `// ...`, and also `//// ...` (four or more slashes).
    Line,
    /// `/// ...`, attached to the next item.
    Doc,
    /// `/* ... */`, which can nest.
    Block,
}
