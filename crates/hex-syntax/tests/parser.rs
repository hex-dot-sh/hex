//! Snapshot tests for the parser.

use hex_syntax::ast::{Item, ItemKind, TypeBody};
use hex_syntax::print::print_module;
use hex_syntax::{parse, SourceFile};

/// The printed tree, then any diagnostics, rendered.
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
fn let_items() {
    insta::assert_snapshot!(dump(
        "let port = 8080\n\
         let port: int = port\n\
         let name = \"Hex\"\n\
         let c = 'x'\n\
         let ok = true\n\
         let nothing = ()\n\
         let pi = Float.pi\n\
         let none = None\n\
         let get = Http.Get\n\
         let deep = Net.Http.defaultPort\n\
         let small = 7i32\n\
         let half = 0.5f32\n"
    ));
}

#[test]
fn type_items() {
    insta::assert_snapshot!(dump(
        "type id = int\n\
         type pair<'a, 'b> = result<'a, 'b>\n\
         pub opaque type t = Shared.t<state>\n\
         type table = HashMap.t<int, array<Todo.t>>\n"
    ));
}

#[test]
fn modules_open_include() {
    insta::assert_snapshot!(dump(
        "open Geometry\n\
         include Net.Http\n\
         pub module Vec = {\n\
         \x20 pub let zero = 0\n\
         \x20 module Inner = { let x = 1 }\n\
         \x20 open Float\n\
         }\n\
         module Empty = {}\n"
    ));
}

#[test]
fn visibility_and_decorators() {
    insta::assert_snapshot!(dump(
        "pub let a = 1\n\
         pub(package) let b = 2\n\
         @deriving(From, Json)\n\
         pub type appError = Error.t\n\
         @noShow\n\
         @Json.case(\"snake_case\")\n\
         type secret = string\n\
         @inline() let c = 3\n"
    ));
}

#[test]
fn recovers_at_the_next_item() {
    insta::assert_snapshot!(dump(
        "let a = 1\n\
         let = 2\n\
         let b = 3\n\
         Console.log(b)\n\
         let c = 4 let d = 5\n\
         type T = int\n\
         module m = {}\n\
         let e = 6\n"
    ));
}

#[test]
fn recovery_skips_brackets() {
    insta::assert_snapshot!(dump(
        "let a = (\n\
         \x20 let inside = 1\n\
         )\n\
         let b = 2\n"
    ));
}

#[test]
fn unclosed_bracket_stops_at_first_column_item() {
    insta::assert_snapshot!(dump("let a = f(x\nlet b = [1, 2\nlet c = 3\n"));
}

#[test]
fn item_errors() {
    insta::assert_snapshot!(dump(
        "pub open Foo\n\
         pub(crate) let x = 1\n\
         opaque let y = 2\n\
         let z: option<Some> = None\n\
         let w =\n\
         let v = 1\n\
         open foo\n"
    ));
}

#[test]
fn unclosed_module() {
    insta::assert_snapshot!(dump("module A = {\n  let x = 1\n"));
}

#[test]
fn decorator_without_item() {
    insta::assert_snapshot!(dump(
        "@deriving(Json)\nConsole.log(1)\n@noShow pub\nlet a = 1\n"
    ));
}

/// The module's doc, the doc attached to each item, then any warning for a
/// doc comment that documents nothing.
fn docs(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let mut out = String::new();
    fn walk(file: &SourceFile, items: &[Item], out: &mut String) {
        for item in items {
            let head = file.slice(item.span).lines().next().unwrap_or("");
            match item.doc {
                Some(span) => out.push_str(&format!("DOC {head}\n{}\n", file.slice(span))),
                None => out.push_str(&format!("(no doc) {head}\n")),
            }
            match &item.kind {
                ItemKind::Module { items, .. }
                | ItemKind::Trait { members: items, .. }
                | ItemKind::Impl { items, .. } => walk(file, items, out),
                ItemKind::Type(item) => {
                    for def in &item.defs {
                        let TypeBody::Variant(constructors) = &def.body else {
                            continue;
                        };
                        for constructor in constructors {
                            let head = file.slice(constructor.span);
                            match constructor.doc {
                                Some(span) => out
                                    .push_str(&format!("  DOC | {head}\n  {}\n", file.slice(span))),
                                None => out.push_str(&format!("  (no doc) | {head}\n")),
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(span) = parsed.module.doc {
        out.push_str(&format!("MODULE DOC\n{}\n", file.slice(span)));
    }
    walk(&file, &parsed.module.items, &mut out);
    for diagnostic in &parsed.diagnostics {
        out.push('\n');
        out.push_str(&diagnostic.render(&file));
    }
    out
}

#[test]
fn doc_comments_attach_to_the_next_item() {
    insta::assert_snapshot!(docs(
        "\
// A header comment.
/*** What this file is for. */

/** The port. */
let port = 8080
@deriving(Json)
/** After the decorator. */
pub type user = { name: string }
/**
 * Before the decorator,
 * on two lines.
 */
@noShow
type hidden = int
/** The module. */
module Box = {
  /**
  The value.
  */
  let value = 1
}
/// Three slashes are a comment, not a doc.
let plain = 1
/* A block comment is not one either. */
let block = 2
/** The program. */
let main = () => {
  /** inside */
  let x = 1
  x
}
/** first */
/** second wins */
let twice = 3

/*** not at the top */
/** detached */
"
    ));
}

#[test]
fn doc_comments_attach_to_the_constructors_of_a_variant() {
    insta::assert_snapshot!(docs(
        "\
/** The state of an order. */
pub type status =
  /** Nothing is paid yet. */
  Cart
  /**
   * The provider was asked to charge,
   * and has not answered.
   */
  | AwaitingPayment
  | Paid
  /** Sent, with its tracking code. */
  | Shipped(string)
  /** Taken back. */
  | Returned({reason: string})

/** The pages. */
type route =
  /** The home page. */
  @Http.Route.get(\"/\") Home
  /** The about page. */
  | @Http.Route.get(\"/about\") About

type gap =
  /** A blank line is in between. */

  | Far
  | /** After the bar, the same place. */ Near
  | @Http.Route.get(\"/\") /** After the attribute: not a doc. */ Attributed
  | Plain(/** Inside the payload. */ int)

type flat = /** On one line. */ A | /** Same line. */ B
"
    ));
}

#[test]
fn a_module_doc_comes_before_the_first_item() {
    insta::assert_snapshot!(docs("let first = 1\n/*** too late */\nlet second = 2\n"));
}
