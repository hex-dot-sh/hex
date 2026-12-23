//! Snapshot tests for types and type declarations (reference §7, §13).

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
fn type_expressions() {
    insta::assert_snapshot!(dump(
        "type a = array<'a>\n\
         type b = Map.t<'k, 'v>\n\
         type c = ('a, 'b)\n\
         type d = int => string\n\
         type e = (int, string) => bool\n\
         type f = () => unit\n\
         type g = int => int => int\n\
         type h = (int => int) => int\n\
         type i = array<(int, string) => unit>\n\
         type j = (int)\n\
         type k = ((int, int), bool)\n"
    ));
}

#[test]
fn spec_type_declarations() {
    insta::assert_snapshot!(dump(
        "type point = {x: float, y: float}\n\
         type user = {id: int, mut name: string, mut tags: array<string>, age?: int}\n\
         type shape = Circle({radius: float}) | Square(float)\n\
         type rec tree<'a> = Leaf | Node(tree<'a>, 'a, tree<'a>)\n\
         type color = Red | Green | Rgb(int, int, int)\n\
         type pair<'a, 'b> = ('a, 'b)\n\
         pub opaque type id = int\n\
         pub opaque type t = Shared.t<state>\n"
    ));
}

#[test]
fn multi_line_declarations() {
    insta::assert_snapshot!(dump(
        "type shape =\n  | Circle({radius: float})\n  | Rect({w: float, h: float})\n  | Square(float)\n\
         type user = {\n  id: int,\n  mut name: string,\n  age?: int,\n}\n\
         type rec expr =\n  | Num(int)\n  | Add(expr, expr)\nand stmt =\n  | Expr(expr)\n\
         let x = 1\n"
    ));
}

#[test]
fn decorators_after_and() {
    // R25 (D368): each type of a `type rec` after the first has the
    // decorators written after its `and`.
    insta::assert_snapshot!(dump(
        "@deriving(Json)\ntype rec a = {n: int, bs: array<b>}\n\
         and @deriving(Json) @noShow b = {xs: array<a>}\n\
         and c = Leaf | Node(a)\n"
    ));
}

#[test]
fn function_types_in_annotations() {
    insta::assert_snapshot!(dump(
        "let update = (store: t, id: int, f: Todo.t => Todo.t): option<Todo.t> => None\n\
         let apply = (f: (int, int) => int, x: int) => f(x, x)\n\
         let make = (): (int => int) => x => x\n\
         let pair = (): (int, int) => (1, 2)\n\
         let k: int => int = x => x\n"
    ));
}

#[test]
fn declarations_without_body() {
    insta::assert_snapshot!(dump(
        "pub let slugify: string => string\n\
         pub let resizeImage: (array<u8>, u32) => result<array<u8>, string>\n\
         let length: string => int\n\
         pub let sort: array<'a> => array<'a> where 'a: Ord\n"
    ));
}

#[test]
fn type_declaration_errors() {
    insta::assert_snapshot!(dump(
        "type a = int and b = string\n\
         type c = | lower\n\
         type d = A()\n\
         type e = A({x: int}, int)\n\
         type f = {}\n\
         type g = {x}\n\
         type h = ()\n\
         let i: int\n\
         let j = (x): int => int => x\n"
    ));
}

#[test]
fn type_spread() {
    insta::assert_snapshot!(dump(
        "type admin = {...user, perms: array<string>}\n\
         type both = {...a, x: int, ...Geometry.point}\n\
         type next<'a> = {...page<'a>, next: int}\n\
         type event = Signup({...user, at: int}) | Quit\n"
    ));
}

#[test]
fn type_spread_errors() {
    insta::assert_snapshot!(dump("type a = {mut ...user}\n"));
    insta::assert_snapshot!(dump("type b = {@Json.skip ...user}\n"));
}
