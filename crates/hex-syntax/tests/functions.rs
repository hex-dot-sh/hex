//! Snapshot tests for functions and calls (reference §5).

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
fn parameter_forms() {
    insta::assert_snapshot!(dump(
        "let a = x => x + 1\n\
         let b = _ => 0\n\
         let c = () => 42\n\
         let d = (a, b) => a + b\n\
         let e = (w: float, h: float): float => w * h\n\
         let f = (mut v: array<float>) => v\n\
         let g = (_, _x) => 1\n\
         let h = (a,\n  b,\n) => a\n"
    ));
}

#[test]
fn labeled_parameters() {
    insta::assert_snapshot!(dump(
        "let greet = (~name, ~greeting=\"Hello\") => `${greeting}, ${name}`\n\
         let dial = (~host, ~port: option<int>=?) => Net.dial(host, port->Option.getOr(443))\n\
         let typed = (~x: int, ~y: int=0) => x + y\n\
         let mixed = (a, ~b) => a\n"
    ));
}

#[test]
fn return_types_and_bounds() {
    insta::assert_snapshot!(dump(
        "let max = (a: 'a, b: 'a): 'a where 'a: Ord => a\n\
         let show = (x: 'a) where 'a: Show => x\n\
         let two = (a: 'a, b: 'b) where 'a: Ord, 'b: Show => a\n\
         let main = (_args: array<string>): result<unit, Error.t> => {\n  Ok()\n}\n"
    ));
}

#[test]
fn bodies() {
    insta::assert_snapshot!(dump(
        "let area = (s: shape): float =>\n  s.w * s.h\n\
         let set = item => total = total + item.price\n\
         let nested = a => b => a + b\n\
         let block = () => {\n  let x = 1\n  x\n}\n"
    ));
}

#[test]
fn functions_as_arguments() {
    insta::assert_snapshot!(dump(
        "let a = items->Array.forEach(item => total = total + item.price)\n\
         let b = xs->Array.reduce(0.0, (a, b) => a + b)\n\
         let c = router->Http.get(\"/hit\", _ => {\n  Ok(Http.text(\"ok\"))\n})\n\
         let d = f((x) => x, (y))\n"
    ));
}

#[test]
fn arguments() {
    insta::assert_snapshot!(dump(
        "let a = greet(~name=\"Ada\")\n\
         let b = greet(~name)\n\
         let c = f(1, 2, ~x=3, ~y)\n\
         let d = add(10, ...)\n\
         let e = items->Array.map(Tag.apply(_, New))\n\
         let g = f(_)\n"
    ));
}

#[test]
fn parenthesized_expressions_are_not_functions() {
    insta::assert_snapshot!(dump(
        "let a = (x)\nlet b = (x, y)\nlet c = (f(x))[0]\nlet d = ()\n"
    ));
}

#[test]
fn function_errors() {
    insta::assert_snapshot!(dump(
        "let a = (x = 1) => x\n\
         let b = (1) => x\n\
         let c = (x): int x\n\
         let d = (x) where a: Ord => x\n\
         let e = f(~a=1, 2)\n\
         let g = add(..., 1)\n\
         let h = _ + 1\n\
         let i = (~X) => 1\n"
    ));
}

#[test]
fn type_arguments_before_equals() {
    // The lexer reads `>=` as one token; after type arguments it is `>` `=`.
    insta::assert_snapshot!(dump(
        "let f = (~port: option<int>=?) => port\n\
         let g = (~xs: array<int>=[]) => xs\n\
         let x: option<int>= None\n\
         type t<'a>= array<'a>\n\
         let ok = a >= b\n"
    ));
}
