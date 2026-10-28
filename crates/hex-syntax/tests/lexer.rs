//! Snapshot tests for the lexer.

use std::fmt::Write;

use hex_syntax::{lex, SourceFile};

/// One line per token: position, `nl` when a newline comes before it, kind
/// and source text; then any diagnostics, rendered.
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
            "{position:<6} {newline:<2} {kind:<12} {}",
            file.slice(token.span)
        );
        let _ = writeln!(out, "{}", line.trim_end());
    }
    for diagnostic in &lexed.diagnostics {
        let _ = write!(out, "\n{}", diagnostic.render(&file));
    }
    out
}

#[test]
fn keywords() {
    insta::assert_snapshot!(dump(
        "and as break continue downto else false for if impl in include let module\n\
         mut opaque open pub rec return self switch to trait true type where while"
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
        "x->f(a)? {...u, id: v} a<=b!=c a+%b-%c*%d ~port=? option<option<int>>"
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
