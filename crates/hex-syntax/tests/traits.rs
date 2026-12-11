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

#[test]
fn derive_declarations() {
    // T406, D329: one block per shape, with `where 'field: ...` and
    // attributes as functions of the block.
    insta::assert_snapshot!(dump(
        "pub derive Encode for record where 'field: Encode = {\n  \
         @attribute(Field)\n  let hide = ()\n  \
         let encode = value => Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value))))\n}\n\
         derive Encode for variant = { let encode = v => Json.null }\n\
         pub(package) derive From<dbError> for record where 'field: Show, 'field: Eq = {}\n"
    ));
}

#[test]
fn the_witness_of_a_field_is_read_after_a_dot() {
    // T407, D329: `f.type` is a field read, though `type` is a keyword; on
    // a new line `type` still starts a type item.
    insta::assert_snapshot!(dump(
        "let schema = () => Fields.list(f => Describe.of(f.type))\n\
         let a = x.y\n\
         type t = int\n"
    ));
}

#[test]
fn the_attributes_of_another_derive_are_read_by_its_name() {
    // T409, D329: after `.attrs`, a capital names a derive, as in
    // `f.attrs.Json.key`; elsewhere a field name after `.` is lowercase.
    insta::assert_snapshot!(dump(
        "let key = f => f.attrs.Json.key\n\
         let bad = x => x.Json\n"
    ));
}

#[test]
fn derive_declaration_errors() {
    // A derive is written for a shape, and holds only `let` definitions.
    insta::assert_snapshot!(dump(
        "derive Encode for user = {}\n\
         derive Encode record = {}\n\
         derive Encode for variant = {\n  type t = int\n  let encode: self => string\n}\n"
    ));
}

#[test]
fn decorators_take_labeled_arguments() {
    // T458 (D338 (a)): `~label=value` after the positional arguments of a
    // decorator; one before a positional argument, and `~label` alone, are
    // errors.
    insta::assert_snapshot!(dump(
        "@deriving(Validate)\n\
         type form = {\n  @min(1, ~message=\"too small\") a: int,\n  \
         @check(~code=7, ~message=`m ${x}`) b: int,\n  \
         @nonEmpty() c: string,\n}\n\
         type bad = {@min(~message=\"m\", 1) a: int}\n\
         type alone = {@min(1, ~message) a: int}\n"
    ));
}
