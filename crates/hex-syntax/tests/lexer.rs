//! Snapshot tests for the lexer.

use std::fmt::Write;

use hex_syntax::{lex, SourceFile};

/// One line per token: position, `nl` when a newline comes before it, kind
/// and source text; then the comments and any diagnostics, rendered.
fn dump(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let lexed = lex(&file);
    let mut out = String::new();
    for token in &lexed.tokens {
        let at = file.line_col(token.span.start);
        let position = format!("{}:{}", at.line, at.col);
        let newline = if token.newline_before { "nl" } else { "" };
        let kind = format!("{:?}", token.kind);
        let line = format!(
            "{position:<6} {newline:<2} {kind:<16} {}",
            file.slice(token.span)
        );
        let _ = writeln!(out, "{}", line.trim_end());
    }
    if !lexed.comments.is_empty() {
        let _ = writeln!(out, "\ncomments:");
    }
    for comment in &lexed.comments {
        let at = file.line_col(comment.span.start);
        let position = format!("{}:{}", at.line, at.col);
        let kind = format!("{:?}", comment.kind);
        let _ = writeln!(
            out,
            "{position:<6}    {kind:<16} {:?}",
            file.slice(comment.span)
        );
    }
    for diagnostic in &lexed.diagnostics {
        let _ = write!(out, "\n{}", diagnostic.render(&file));
    }
    out
}

#[test]
fn keywords() {
    insta::assert_snapshot!(dump(
        "and as break continue derive downto else false for if impl in include let\n\
         module mut opaque open pub rec return self switch to trait true type where\n\
         while"
    ));
}

#[test]
fn names_and_type_variables() {
    insta::assert_snapshot!(dump(
        "count parseUser x1 Some Http Foo_bar _ _x _args __ letter selfish\n\
         option<'a> result<'ok, 'err> 'T"
    ));
}

#[test]
fn operators_and_punctuation() {
    insta::assert_snapshot!(dump(
        ". -> ? ! * / % *% + - +% -% == != < <= > >= && || =\n\
         => ... .. ~ @ : , | ( ) [ ] { }"
    ));
}

#[test]
fn longest_match_without_spaces() {
    insta::assert_snapshot!(dump(
        "try x->f(a) {...u, id: v} a<=b!=c a+%b-%c*%d ~port=? option<option<int>>"
    ));
}

#[test]
fn newline_before_tokens() {
    insta::assert_snapshot!(dump(
        "let area = (s: shape): float =>\n\
         \x20 switch s {\n\
         \x20 | Rect({w, h}) => w * h\n\
         \r\n\
         \x20 }\n"
    ));
}

#[test]
fn empty_input() {
    insta::assert_snapshot!(dump(""));
}

#[test]
fn unexpected_characters() {
    insta::assert_snapshot!(dump(
        "let x = a; b & c\nlet y = d ^ e\nlet héllo = 'é + 'b(\n\
         Élan ünder\nlet z = '(\n"
    ));
}

#[test]
fn line_and_doc_comments() {
    insta::assert_snapshot!(dump(
        "/*** The module. */\n\
         // header\n\
         /// three slashes are a comment like two\n\
         /** Area of a shape. */\n\
         let area = s => s // trailing\r\n\
         //// and four\n\
         /**\n * Several lines,\n * as in JSDoc.\n */\n\
         a / b //\n\
         /**/ /***/ /**** a banner */\n\
         // last line without newline"
    ));
}

#[test]
fn block_comments_nest() {
    insta::assert_snapshot!(dump(
        "let x /* inline */ = y\n\
         /* outer /* inner */ still outer */ z\n\
         a /**/ b /*/ odd * / */ c\n\
         d /* spans\n\
         two lines */ e"
    ));
}

#[test]
fn unclosed_block_comment() {
    insta::assert_snapshot!(dump("let x = y\n/* never closed\nlet z = w\n"));
}

#[test]
fn unclosed_nested_block_comment() {
    insta::assert_snapshot!(dump("a /* outer\n  /* inner */\n  /* still open\nb\n"));
}

#[test]
fn integer_literals() {
    insta::assert_snapshot!(dump(
        "0 42 1_000_000 007 0xff 0xFF 0x_ff 0o17 0b1010 0b_1010_0101\n\
         42i8 7i32 1i64 9i128 255u8 0xffu32 0b1u16 0o7u64 3u128\n\
         0x1f32 0xfi8"
    ));
}

#[test]
fn float_literals() {
    insta::assert_snapshot!(dump(
        "3.14 0.5 1_000.000_1 1e9 1E9 2.5e-3 6.02e+23 1e1_0\n\
         1.5f32 1f32 2e3f32"
    ));
}

#[test]
fn numbers_next_to_dots() {
    insta::assert_snapshot!(dump("1..9 0..n a[1...] x.0 1. .5 1.e5 1.max"));
}

#[test]
fn invalid_number_literals() {
    insta::assert_snapshot!(dump(
        "let a = 1.5f64\n\
         let b = 3x\n\
         let c = 1.5i32\n\
         let d = 0b102\n\
         let e = 0o98\n\
         let f = 0x\n\
         let g = 0b_\n\
         let h = 0b1f32\n\
         let i = 1e\n\
         let k = 2.5e-\n\
         let j = 10u\n"
    ));
}

#[test]
fn string_literals() {
    insta::assert_snapshot!(dump(
        r#""" "hi" "GET" "a \"quoted\" word" "tab\there\n" "back\\slash" "it\'s" "\u{1F600}\u{e9}" "héllo 😀"
"#
    ));
}

#[test]
fn char_literals_and_type_variables() {
    insta::assert_snapshot!(dump(
        r"'a' 'Z' '_' 'é' '😀' ' ' '(' '\n' '\t' '\\' '\'' '\u{1F600}' '0'
'a'..'z' option<'a> 'err ('a, 'b) 'a'b' 'x"
    ));
}

#[test]
fn invalid_escapes() {
    insta::assert_snapshot!(dump(
        r#"let a = "\q"
let b = '\r'
let c = "\u1F600"
let d = "\u{}"
let e = "\u{1234567}"
let f = "\u{D800}"
let g = "\u{110000}"
let h = "\u{12x}"
let i = "\u{12"
"#
    ));
}

#[test]
fn invalid_char_literals() {
    insta::assert_snapshot!(dump(
        "let a = ''\nlet b = 'ab'\nlet c = '12'\nlet d = '(\nlet e = 'a b'\n"
    ));
}

#[test]
fn unclosed_strings() {
    insta::assert_snapshot!(dump(
        "let a = \"no end\nlet b = \"crlf\r\nlet c = \"line \\\nnext\"\nlet d = \"eof"
    ));
}

#[test]
fn unquote_values() {
    use hex_syntax::unquote;
    assert_eq!(unquote(r#""""#), "");
    assert_eq!(unquote(r#""a \"b\" \\ \' c""#), r#"a "b" \ ' c"#);
    assert_eq!(unquote(r#""\n\t""#), "\n\t");
    assert_eq!(unquote(r#""\u{1F600}\u{e9}x""#), "😀éx");
    assert_eq!(unquote(r"'\''"), "'");
    assert_eq!(unquote("'é'"), "é");
}

#[test]
fn template_strings() {
    insta::assert_snapshot!(dump(
        "`plain` `` `total: ${total}` `${a}${b}` `x ${f(y)} and ${z} end` `$5 {not} $ {x}`"
    ));
}

#[test]
fn nested_templates() {
    insta::assert_snapshot!(dump(
        "`a ${ {x: 1}.x } b ${ \"}\" } c ${ `inner ${n} done` } d`\n\
         `${ switch x { | _ => `${y}` } }` next"
    ));
}

#[test]
fn template_escapes() {
    insta::assert_snapshot!(dump(r#"`tab\t \"q\" \' \\ \u{e9}` `bad \q`"#));
}

#[test]
fn unclosed_templates() {
    // D325 (T446): a template string may span lines, so one never closed
    // runs to the end of the file and is reported at its backtick; the
    // code in `${ }` stays on one line, and after its error the template
    // goes on from the line break, with no second error for it.
    insta::assert_snapshot!(dump("let c = 1\nlet d = `open ${ f(x)\nlet e = 2\n"));
    insta::assert_snapshot!(
        "unclosed_templates_to_the_end",
        dump("let a = `no end\nlet b = 1\n")
    );
}

#[test]
fn templates_span_lines() {
    // D325 (T446): the text of a template string is kept as written, line
    // breaks and indentation included, around `${ }` too; `\r\n` reads as
    // `\n`, and a `"..."` string still ends at its line (D23).
    insta::assert_snapshot!(dump(
        "let page = `<ul>\n  <li>${a}</li>\n</ul>`\nlet s = \"one\nlet t = 2\n"
    ));
    use hex_syntax::{lex, unquote, SourceFile};
    let file = SourceFile::new("t.hex", "`a\r\n  b`");
    let token = &lex(&file).tokens[0];
    assert_eq!(unquote(file.slice(token.span)), "a\n  b");
}

#[test]
fn unquote_templates() {
    use hex_syntax::{lex, unquote, SourceFile};
    let file = SourceFile::new("t.hex", r"`a\t${x}b ${y} \u{e9}`");
    let chunks: Vec<String> = lex(&file)
        .tokens
        .iter()
        .filter(|t| {
            matches!(
                t.kind,
                hex_syntax::TokenKind::TemplateHead
                    | hex_syntax::TokenKind::TemplateMiddle
                    | hex_syntax::TokenKind::TemplateTail
            )
        })
        .map(|t| unquote(file.slice(t.span)))
        .collect();
    assert_eq!(chunks, ["a\t", "b ", " é"]);
}

#[test]
fn nested_unclosed_interpolation_reports_outermost() {
    insta::assert_snapshot!(dump("`a ${ `b ${ c\nlet d = {}\n"));
}

#[test]
fn template_backtick_and_dollar_escapes() {
    // D345 (T446): a template string writes a backtick as `` \` `` and a
    // `${` as `\${`, as in JavaScript; they stay unknown escapes in a
    // `"..."` string and a char, whose help does not offer them.
    use hex_syntax::{lex, unquote, SourceFile};
    let file = SourceFile::new("t.hex", r"`a \` b \${c} d`");
    let lexed = lex(&file);
    assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
    assert_eq!(unquote(file.slice(lexed.tokens[0].span)), "a ` b ${c} d");
    insta::assert_snapshot!(dump("let a = \"\\`\"\nlet b = '\\$'\nlet c = `\\q`\n"));
}
