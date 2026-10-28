//! Snapshot tests for control flow (reference §4, §6).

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
fn if_else_chains() {
    insta::assert_snapshot!(dump(
        "let sign = if n < 0 { \"negative\" } else if n == 0 { \"zero\" } else { \"positive\" }\n\
         let f = () => {\n  if x { log(x) }\n  if a {\n    1\n  }\n  else {\n    2\n  }\n}\n"
    ));
}

#[test]
fn switch_cases_and_guards() {
    insta::assert_snapshot!(dump(
        "let route = req =>\n  switch req {\n  | path if path->String.startsWith(\"/u/\") => page(path)\n  \
         | x if x => y\n  | _ => notFound\n  }\n\
         let one = switch x { | a => 1 | _ => 2 }\n\
         let none = switch x {}\n\
         let multi = switch x {\n  | a =>\n    a + 1\n  | _ => {\n    let y = 2\n    y\n  }\n  }\n"
    ));
}

#[test]
fn loops() {
    insta::assert_snapshot!(dump(
        "let f = () => {\n  for i in 0 to 9 { log(i) }\n  for i in 9 downto 0 { log(i) }\n  \
         for user in users { log(user.name) }\n  for _ in xs->Array.reverse { break }\n  \
         while Time.now() < deadline { poll() }\n  while true { continue }\n}\n"
    ));
}

#[test]
fn returns() {
    insta::assert_snapshot!(dump(
        "let f = () => {\n  if bad { return Error(e) }\n  if done { return }\n  return\n}\n\
         let g = x => switch x { | a => return | _ => return 1 }\n\
         let h = () => {\n  return x->f\n}\n"
    ));
}

#[test]
fn let_else_and_patterns_in_let() {
    insta::assert_snapshot!(dump(
        "let f = () => {\n  let owner = repo.owner else { return Error(NoOwner(repo.id)) }\n  \
         let _ = sideEffect()\n  let x: int = 1 else {\n    panic(\"no\")\n  }\n  owner\n}\n"
    ));
}

#[test]
fn let_rec_and() {
    insta::assert_snapshot!(dump(
        "let rec isEven = n => n == 0 || isOdd(n - 1)\nand isOdd = n => n != 0 && isEven(n - 1)\n\
         let rec fib = (n: int): int => if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n\
         pub let rec go: int = 1\n\
         let f = () => {\n  let rec loop = i => loop(i + 1)\n  loop(0)\n}\n"
    ));
}

#[test]
fn records_in_heads_need_parentheses() {
    insta::assert_snapshot!(dump(
        "let f = () => {\n  if x == {a: 1} { y }\n  if x == ({a: 1}) { y }\n  \
         if f({a: 1}) { y }\n  if {x} { y }\n  for p in [{a: 1}] { p }\n  \
         switch {...u} { | _ => 1 }\n}\n"
    ));
}

#[test]
fn control_flow_errors() {
    insta::assert_snapshot!(dump(
        "let a = if x 1 else 2\n\
         let b = switch x { a => 1 }\n\
         let c = switch x { | a => 1 2 | b => 3 }\n\
         let d = for i 0 to 9 { i }\n\
         let e = while x\n\
         let g = 1 else { 2 }\n\
         let h = switch x {\n  | a => 1\n"
    ));
}
