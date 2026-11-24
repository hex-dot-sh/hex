//! Snapshot tests for traits, impls and decorators (reference §8). These are
//! parsed only; the M1 type checker rejects them.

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
fn spec_trait_and_impl() {
    insta::assert_snapshot!(dump(
        "trait Show = {\n  let show: self => string\n}\n\n\
         impl Show for point = {\n  let show = p => `(${p.x}, ${p.y})`\n}\n"
    ));
}

#[test]
fn trait_parameters_and_impl_arguments() {
    insta::assert_snapshot!(dump(
        "pub trait From<'a> = {\n  let from: 'a => self\n}\n\
         impl From<dbError> for appError = { let from = e => Database(e) }\n\
         impl Show for array<'a> = {\n  let rec show = xs => \"[...]\"\n}\n\
         trait Empty = {}\n"
    ));
}

#[test]
fn decorators_on_items_and_fields() {
    insta::assert_snapshot!(dump(
        "@deriving(Json)\n\
         @Json.case(\"snake_case\")\n\
         type user = {\n  userId: int,\n  @Json.key(\"full_name\") name: string,\n  \
         @Json.skip password?: string,\n  @Json.default(false) admin: bool,\n  \
         @Json.string @Json.key(\"big\") mut id: i64,\n}\n\
         @deriving(From, Json)\ntype appError = Database(dbError) | Network(Http.httpError)\n\
         @noShow\ntype secret = string\n"
    ));
}

#[test]
fn decorators_on_constructors() {
    // T172: the attributes of a derive go before a constructor, also the
    // first one without its `|`.
    insta::assert_snapshot!(dump(
        "@deriving(Http.Route)\n\
         type t =\n  | @Http.Route.get(\"/\") Home\n  \
         | @Http.Route.get(\"/users/:id\") @Other.mark User({id: int})\n\
         type u = @Http.Route.post(\"/a\") A | B\n\
         type v = | @Http.Route.get(\"/\")\n"
    ));
}

#[test]
fn trait_and_impl_errors() {
    insta::assert_snapshot!(dump(
        "trait show = {}\n\
         trait Show = {\n  let show = x => x\n  type t = int\n}\n\
         impl Show point = {}\n\
         impl Show for point = {\n  let show: self => string\n  open Foo\n}\n\
         impl Show for point = {\n  let show = x => x\n"
    ));
}
