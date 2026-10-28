//! Snapshot tests for blocks, statements and newlines (reference §1, §4).

use hex_syntax::print::print_module;
use hex_syntax::{parse, SourceFile};

fn dump(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let mut out = print_module(&parsed.module);
    for diagnostic in &parsed.diagnostics {
        out.push('\n');
        out.push_str(&diagnostic.render(&file));
    }
    out
}

#[test]
fn block_value_is_last_line() {
    insta::assert_snapshot!(dump(
        "let total = {\n  let base = 100\n  let tax = base * 2 / 10\n  base + tax\n}\n"
    ));
}

#[test]
fn empty_and_single_line_blocks() {
    insta::assert_snapshot!(dump(
        "let a = {}\nlet b = { x }\nlet c = {x}\nlet d = { f(x) }\n"
    ));
}

#[test]
fn let_mut_and_open_in_blocks() {
    insta::assert_snapshot!(dump(
        "let f = {\n  let mut total = 0\n  open Float\n  let r: float = pi\n  total\n}\n"
    ));
}

#[test]
fn nested_blocks() {
    insta::assert_snapshot!(dump("let a = {\n  let b = {\n    1\n  }\n  { b }\n}\n"));
}

#[test]
fn line_ending_with_operator_continues() {
    insta::assert_snapshot!(dump(
        "let a = {\n  let x = 1 +\n    2 *\n    3\n  x ||\n    y\n}\n"
    ));
}

#[test]
fn line_starting_with_operator_continues() {
    insta::assert_snapshot!(dump(
        "let a = {\n  let x = 1\n    + 2\n    - 3\n  x\n    && y\n    == z\n}\n"
    ));
}

#[test]
fn pipe_continues_but_postfix_does_not() {
    insta::assert_snapshot!(dump(
        "let a = {\n  xs\n    ->Array.map(f)\n    ->Array.length\n  f\n  (x)\n  g\n  [1]\n  !done\n}\n"
    ));
}

#[test]
fn newlines_ignored_inside_parens_and_brackets() {
    insta::assert_snapshot!(dump(
        "let a = f(\n  x,\n  y\n)\n\
         let b = [\n  1,\n  2,\n]\n\
         let c = (\n  a\n  + b\n)\n\
         let d = (a,\n  b)\n\
         let e = items[\n  i\n]\n\
         let g = (f\n  (x))\n"
    ));
}

#[test]
fn block_inside_parens_restores_newlines() {
    insta::assert_snapshot!(dump("let a = f({\n  let x = 1\n  x\n}, (\n  2\n))\n"));
}

#[test]
fn pipe_line_does_not_join_with_bar() {
    // `|` is not an operator (D1), so a line that starts with it never
    // continues the line before; here it is simply an error.
    insta::assert_snapshot!(dump("let a = {\n  x\n  | y\n}\n"));
}

#[test]
fn semicolons_are_reported_once() {
    insta::assert_snapshot!(dump("let a = { let x = 1; x }\nlet b = 1; let c = 2\n"));
}

#[test]
fn two_statements_on_one_line() {
    insta::assert_snapshot!(dump("let a = {\n  let x = 1 x\n  x\n}\n"));
}

#[test]
fn record_like_braces() {
    insta::assert_snapshot!(dump("let a = {x: 1}\nlet b = {x, y}\nlet c = {...u}\n"));
}

#[test]
fn statement_errors_recover_at_next_line() {
    insta::assert_snapshot!(dump(
        "let a = {\n  let = 1\n  let y = (2,\n    3 +)\n  y\n}\nlet b = 2\n"
    ));
}

#[test]
fn unclosed_block_at_end_of_file() {
    insta::assert_snapshot!(dump("let a = {\n  let x = 1\n  x\n"));
}

#[test]
fn unclosed_block_before_next_item() {
    insta::assert_snapshot!(dump(
        "let a = {\n  let x = 1\n\ntype t = int\npub let b = 2\n"
    ));
}

#[test]
fn top_level_let_mut() {
    insta::assert_snapshot!(dump("let mut counter = 0\n"));
}
