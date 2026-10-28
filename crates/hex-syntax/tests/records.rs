//! Snapshot tests for record literals and assignment (reference §3, §7).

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
fn record_literals() {
    insta::assert_snapshot!(dump(
        "let ada = {id: 1, name: \"Ada\", tags: []}\n\
         let p = {x: 1.0, y: 0.0,}\n\
         let punned = {email, name: form.name}\n\
         let two = {x, y}\n\
         let linus = {id: 2, age: ?maybeAge}\n\
         let nested = {a: {b: 1}, c: {x}}\n"
    ));
}

#[test]
fn spread() {
    insta::assert_snapshot!(dump(
        "let copy = {...u, id: 99}\nlet same = {...u}\nlet item = {...items[0], done: true}\n"
    ));
}

#[test]
fn records_across_lines() {
    insta::assert_snapshot!(dump(
        "let user = {\n  id: 1,\n  name: \"Ada\",\n  age: ?age,\n}\n\
         let config = {\n  ...defaults,\n  port: 8080\n}\n"
    ));
}

#[test]
fn blocks_are_not_records() {
    insta::assert_snapshot!(dump(
        "let a = {x}\nlet b = {}\nlet c = { x + 1 }\nlet d = {f(x)}\n"
    ));
}

#[test]
fn assignment() {
    insta::assert_snapshot!(dump(
        "let f = {\n  total = total + x\n  u.name = \"Ada L.\"\n  u.address.city = c\n  \
         items[0] = {...items[0], done: true}\n  grid[i][j] = 0\n  a = b = c\n}\n"
    ));
}

#[test]
fn assignment_binds_loosest() {
    insta::assert_snapshot!(dump(
        "let f = {\n  x = a || b\n  x = xs->Array.length + 1\n}\n"
    ));
}

#[test]
fn record_errors() {
    insta::assert_snapshot!(dump(
        "let a = {id: 1, ...u}\n\
         let b = {...u, ...v}\n\
         let c = {id: 1, Name: 2}\n\
         let d = {id: 1 name: 2}\n\
         let e = {id: 1,\n"
    ));
}

#[test]
fn assignment_errors() {
    insta::assert_snapshot!(dump(
        "let f = {\n  f(x) = 1\n  Float.pi = 3.0\n  1 = x\n  a + b = c\n  x == 1\n}\n"
    ));
}
