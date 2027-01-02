//! The reflection layer of the derives (D112, D150 point 5, T172).
//!
//! A derive written on this layer never sees the syntax tree, a `DefId`
//! or a span:
//!
//! - it is given the shape of the type as plain data ([`Shape`]): a record
//!   or the constructors of a variant, each with its payload, the fields
//!   with their name, type ([`TypeShape`]), whether they are optional, and
//!   the attributes on each;
//! - the attributes it is given were checked by the layer against the
//!   derive's schema ([`AttrSchema`]: name, place and arguments), so the
//!   derive reads values, never expressions;
//! - it reports problems at a place of the shape ([`At`]), with a label
//!   and a suggestion ([`Report`]); the layer finds the span;
//! - it answers with an `impl` of its trait ([`Derived`]): which
//!   functions of the trait's module implement each operation;
//! - what goes beyond reading the shape is a capability it asks for
//!   ([`Capability`]). `Http.Route` asks for [`Capability::Compute`], to
//!   check and order its paths when compiling and hand the result to the
//!   program as a value ([`Const`]). `Query.Table` asks for that one too,
//!   and for [`Capability::NewTypes`]: names it adds to the module of the
//!   type ([`NewName`]), which the resolver declares before any type is
//!   checked, and the fields of the new types ([`NewType`]);
//! - tier 4 reads lambdas as trees ([`lambda`], [`Capability::ReadLambdas`],
//!   T180): a [`lambda::Reader`] names the functions of its module whose
//!   calls it reads, and is given each as plain data. `Query` reads the
//!   chains of its calls with it (`query/lambdas.rs`).
//!
//! The rules of a derive stay in its own module (`reflect/route.rs`, and
//! `query/table.rs` for `Query.Table`, T179), so the checker and the code
//! generator know nothing about routes or tables: the checker builds the
//! shape, registers the `impl` and declares the new names, and the code
//! generator lowers the value a derive computed and the reading and
//! building of values by constructor and field ([`TextForm`]). The older
//! derives (`Json`, `Sql`, `Flag`, `From`) are not on this layer yet
//! (D112).

pub mod contract;
pub mod lambda;
pub mod route;

use crate::resolve::Place;

/// The type of an argument of an attribute, as its schema gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgKind {
    /// A string literal.
    String,
    /// An integer literal.
    Int,
    /// `true` or `false`.
    Bool,
    /// A literal of any of those kinds, a float, or a constructor without
    /// payload: `@Query.Table.default(0)`, `@Query.Table.default(Active)`.
    /// The derive checks it against the field.
    Literal,
    /// The name of a type: `@Query.Table.references(user)`. The layer
    /// gives the derive the type's shape when the type has the same
    /// derive ([`TypeRef`]).
    Type,
    /// A name written like a constructor, which the derive reads and
    /// nothing declares: `@Query.Table.onDelete(Cascade)`.
    Constructor,
    /// An array of string literals: `@Query.Table.index(["userId",
    /// "createdAt"])` (T241). The layer gives the span of each element
    /// ([`At::Item`]).
    Strings,
}

impl ArgKind {
    pub fn describe(self) -> &'static str {
        match self {
            ArgKind::String => "a string",
            ArgKind::Int => "an integer",
            ArgKind::Bool => "`true` or `false`",
            ArgKind::Literal => "a literal",
            ArgKind::Type => "the name of a type",
            ArgKind::Constructor => "a name such as `Cascade`",
            ArgKind::Strings => "an array of strings",
        }
    }
}

/// One attribute of a derive: its name after the derive's (`get` in
/// `@Http.Route.get`), where it goes, and its arguments. `args` is `None`
/// for a derive that checks its arguments itself (those not yet on this
/// layer). A derive may have two attributes of one name in two places,
/// each with its own arguments: `@Query.Table.unique` on a field and
/// `@Query.Table.unique([...])` on the type (T241).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttrSchema {
    pub name: &'static str,
    pub place: Place,
    pub args: Option<&'static [ArgKind]>,
    /// How many of the last `args` may be left out: 1 for the name of
    /// `@Query.Table.index("name")` (T241).
    pub optional: usize,
    /// What the arguments are, for messages: `"the path"`.
    pub meaning: &'static str,
    /// The arguments of an example, for messages: `("/users/:id")`.
    pub example: &'static str,
}

impl AttrSchema {
    pub const fn unchecked(name: &'static str, place: Place) -> AttrSchema {
        AttrSchema {
            name,
            place,
            args: None,
            optional: 0,
            meaning: "",
            example: "",
        }
    }
}

/// The decorators of the language itself, written without a dot: those
/// of a program (`@deriving`, `@noShow`, `@noEq`, `@noWildcard`; §6, §8)
/// and those of stdlib declarations (`@inout`, `@givesBack`, `@stores`,
/// `@onTask`; see [`crate::stdlib`]). A short attribute such as `@key` is looked for
/// among a type's derives (D177), so a derive may not have an attribute
/// named like one of these: they always mean the language's.
pub const LANGUAGE_DECORATORS: &[&str] = &[
    "deriving",
    "noShow",
    "noEq",
    "noWildcard",
    "inout",
    "givesBack",
    "runsHere",
    "stores",
    "onTask",
    // What marks the attributes of a derive written in Hex (D329).
    "attribute",
];

/// Whether `name` is one of [`LANGUAGE_DECORATORS`].
pub fn is_language_decorator(name: &str) -> bool {
    LANGUAGE_DECORATORS.contains(&name)
}

/// The first attribute of `schema` named like a decorator of the language
/// (D177), which a derive may not have. A `const fn`, so a derive's schema
/// is checked when the compiler is built: `const _: () =
/// assert!(language_name_in(SCHEMA).is_none());`.
pub const fn language_name_in(schema: &[AttrSchema]) -> Option<&'static str> {
    let mut i = 0;
    while i < schema.len() {
        let mut j = 0;
        while j < LANGUAGE_DECORATORS.len() {
            if same(schema[i].name, LANGUAGE_DECORATORS[j]) {
                return Some(schema[i].name);
            }
            j += 1;
        }
        i += 1;
    }
    None
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// What a derive may do beyond reading the shape of a type (D150 point 4):
/// each tier is its own capability, asked for by the derive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    /// Tier 2: compute when compiling, and give the program the result as
    /// a value ([`Derived::computed`]).
    Compute,
    /// Tier 3: add names to the module of the type, declared before the
    /// types are checked ([`Deriver::new_names`]): new record types whose
    /// fields are some of the type's ([`Derived::types`]; associated types
    /// in M7), and values that hold what the derive computed for the type
    /// ([`NewKind::Value`]). For `Query.Table`: `userInsert` and `users`.
    NewTypes,
    /// Tier 4: read lambdas as trees ([`lambda`]), for `Query` (T180).
    /// A [`lambda::Reader`] has it by being one: it is asked for no
    /// derive.
    ReadLambdas,
}

/// The shape of a type with a derive.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The type's name as its module writes it: `t`.
    pub name: String,
    /// The name of the module that declares it, the innermost one
    /// (`Orders`, or `Order` for a nested `module Order`); empty for the
    /// main file.
    pub module: String,
    /// How many type parameters it has.
    pub params: usize,
    pub body: ShapeBody,
    /// The attributes on the type that belong to this derive.
    pub attrs: Vec<Attr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ShapeBody {
    Record(Vec<Field>),
    Variant(Vec<Constructor>),
    /// Another name for a type.
    Alias,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constructor {
    pub name: String,
    pub attrs: Vec<Attr>,
    pub payload: Payload,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    None,
    /// An inline record: `User({id: int})`.
    Record(Vec<Field>),
    /// Values without names: `Point(int, int)`.
    Tuple(Vec<TypeShape>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    /// For an optional field (`q?: string`), the type inside the option.
    pub ty: TypeShape,
    /// `q?: string`, or a field of type `option<...>`.
    pub optional: bool,
    pub attrs: Vec<Attr>,
}

/// A type as a derive sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeShape {
    Int {
        bits: u8,
        signed: bool,
    },
    /// `i64`, which is not `int` though it holds the same numbers.
    I64,
    Float {
        bits: u8,
    },
    String,
    Bool,
    Char,
    Bytes,
    /// `Date.t` of the standard library.
    Date,
    /// A variant whose constructors carry nothing, with their names.
    Enum {
        name: String,
        constructors: Vec<String>,
    },
    /// A variant with a constructor that carries values, by its name.
    Variant(String),
    /// A record type, by its name.
    Record(String),
    Option(Box<TypeShape>),
    Array(Box<TypeShape>),
    /// Anything else, as the program writes it.
    Other(String),
    /// A type that was already reported as wrong: a derive says nothing
    /// more about it.
    Unknown,
}

impl TypeShape {
    /// Whether text can be read into a value of this type, and written
    /// from one, by [`TextForm`]: a number, a string, or a variant
    /// without payloads.
    pub fn has_text_form(&self) -> bool {
        matches!(
            self,
            TypeShape::Int { .. }
                | TypeShape::I64
                | TypeShape::Float { .. }
                | TypeShape::String
                | TypeShape::Enum { .. }
        )
    }

    /// The type as the program writes it.
    pub fn shown(&self) -> String {
        match self {
            TypeShape::Int {
                bits: 64,
                signed: true,
            } => "int".to_string(),
            TypeShape::Int { bits, signed } => format!("{}{bits}", if *signed { "i" } else { "u" }),
            TypeShape::I64 => "i64".to_string(),
            TypeShape::Float { bits: 64 } => "float".to_string(),
            TypeShape::Float { bits } => format!("f{bits}"),
            TypeShape::String => "string".to_string(),
            TypeShape::Bool => "bool".to_string(),
            TypeShape::Char => "char".to_string(),
            TypeShape::Bytes => "bytes".to_string(),
            TypeShape::Date => "Date.t".to_string(),
            TypeShape::Enum { name, .. }
            | TypeShape::Variant(name)
            | TypeShape::Record(name)
            | TypeShape::Other(name) => name.clone(),
            TypeShape::Unknown => "_".to_string(),
            TypeShape::Option(inner) => format!("option<{}>", inner.shown()),
            TypeShape::Array(inner) => format!("array<{}>", inner.shown()),
        }
    }
}

/// An attribute of the derive, its arguments checked against its schema.
#[derive(Clone, Debug, PartialEq)]
pub struct Attr {
    /// Its name after the derive's: `get`.
    pub name: String,
    /// As the program writes it: `@Http.Route.get`.
    pub written: String,
    pub args: Vec<Value>,
}

/// The value of an argument of an attribute.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    String(String),
    Int(i128),
    Bool(bool),
    /// For [`ArgKind::Literal`].
    Float(f64),
    /// A constructor without payload, for [`ArgKind::Literal`]: `Active`;
    /// and the name of [`ArgKind::Constructor`].
    Name(String),
    /// For [`ArgKind::Strings`].
    Strings(Vec<String>),
    /// For [`ArgKind::Type`].
    Type(TypeRef),
}

/// A type an attribute names, as `user` in `@Query.Table.references(user)`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeRef {
    /// As the program writes it.
    pub name: String,
    pub target: Target,
}

/// What a [`TypeRef`] names.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// The type the derive runs on, also where the key of another refers
    /// back to it.
    Itself,
    /// Another type with the same derive, with its shape. Of the types its
    /// own attributes name only that of its key is read, and that of the
    /// key's in turn; the others are only named ([`Target::Unread`]).
    Derives(Box<Shape>),
    /// A type without the derive.
    Other,
    /// Inside a [`Target::Derives`] shape: not read.
    Unread,
}

/// A place in the shape of a type, for a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum At {
    /// The type's name.
    Type,
    /// A constructor's name, by its index.
    Constructor(usize),
    /// A field: of a record (`None`) or of a constructor's record.
    Field(Option<usize>, usize),
    /// An attribute of the type, a constructor or a field, by its index
    /// among those of the derive there.
    Attr(Owner, usize),
    /// An argument of such an attribute.
    Arg(Owner, usize, usize),
    /// An element of such an argument, an array ([`ArgKind::Strings`]).
    Item(Owner, usize, usize, usize),
}

/// What carries an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Type,
    Constructor(usize),
    Field(Option<usize>, usize),
}

/// A problem a derive found, at a place of the shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub at: At,
    pub message: String,
    pub label: String,
    pub help: String,
    /// Another place the report points at, as the first of two routes.
    pub also: Option<(At, String)>,
}

impl Report {
    pub fn new(at: At, message: impl Into<String>, label: impl Into<String>) -> Report {
        Report {
            at,
            message: message.into(),
            label: label.into(),
            help: String::new(),
            also: None,
        }
    }

    pub fn help(mut self, help: impl Into<String>) -> Report {
        self.help = help.into();
        self
    }

    pub fn also(mut self, at: At, label: impl Into<String>) -> Report {
        self.also = Some((at, label.into()));
        self
    }
}

/// A value computed when compiling, which the program receives as a Hex
/// value of the type the derive's module declares for it.
#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i128),
    String(String),
    Bool(bool),
    Array(Vec<Const>),
    /// A tuple, or a record with its fields in declared order.
    Fields(Vec<Const>),
}

/// The `impl` a derive gives for a type (D150 point 4).
#[derive(Clone, Debug, PartialEq)]
pub struct Derived {
    /// Each operation of the trait, with the function of the trait's
    /// module that implements it. Those functions are generic in the type,
    /// so monomorphization writes them for it.
    pub members: Vec<(&'static str, &'static str)>,
    /// What [`Capability::Compute`] worked out, for the function of the
    /// trait's module named here, which takes no argument and gives it.
    pub computed: Option<(&'static str, Const)>,
    /// The fields of the new types of [`Capability::NewTypes`], by the
    /// role their [`NewName`] has.
    pub types: Vec<NewType>,
    /// What `Query.Table` tells the `Query` translator about the table
    /// (D137): its columns, for the dialects.
    pub table: Option<crate::query::Table>,
}

/// A name a derive adds to the module of the type it runs on
/// ([`Capability::NewTypes`]), declared by the resolver with the type's
/// visibility.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewName {
    pub kind: NewKind,
    /// What it is for the derive: `"insert"`, `"table"`.
    pub role: &'static str,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewKind {
    /// A record type, whose fields the derive gives ([`NewType`]).
    Type,
    /// A value of the type `ty` of the trait's module, applied to the
    /// type, which holds what the function `function` of the trait's
    /// module gives for it: `users`, a `Query.table<user>`, from
    /// `tableOf` (which the derive computed, [`Derived::computed`]).
    Value {
        ty: &'static str,
        function: &'static str,
    },
}

/// The fields of a new record type: some of the type's own, each with its
/// type, and optional when `optional` is set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewType {
    pub role: &'static str,
    pub fields: Vec<NewField>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewField {
    /// The index of the field of the type.
    pub field: usize,
    /// Written `name?: ...` in the new type, with the type inside an
    /// `option` when the field has one.
    pub optional: bool,
}

/// The reading and writing of a value by constructor and field as text
/// (D150 point 3, specialized to text in M6): the code generator writes
/// them for a type whose fields all have a [`TypeShape::has_text_form`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextForm {
    /// `(table, k, texts) => option<'r>`: constructor `k` built from the
    /// texts of its fields, `None` when a field's text does not read.
    Build,
    /// `(table, value) => array<option<string>>`: the texts of the fields.
    Texts,
    /// `(table, value) => int`: the index of the value's constructor.
    Constructor,
}

/// A derive on the reflection layer.
pub trait Deriver {
    /// Its name as `@deriving(...)` writes it.
    fn name(&self) -> &'static str;
    /// The capabilities beyond tier 1 it uses.
    fn capabilities(&self) -> &'static [Capability];
    /// Its attributes.
    fn attributes(&self) -> &'static [AttrSchema];
    /// The `impl` for `shape`, or `None` after reporting why not.
    fn derive(&self, shape: &Shape, cx: &mut Cx) -> Option<Derived>;
    /// The names it adds to the module of a type named `type_name`, with
    /// the attributes `attrs` on the type ([`Capability::NewTypes`]). The
    /// resolver asks before anything is checked, so it gives only the
    /// attributes whose arguments are string, integer or boolean literals,
    /// and nothing is reported here: [`Deriver::derive`] reports.
    fn new_names(&self, _type_name: &str, _attrs: &[Attr]) -> Vec<NewName> {
        Vec::new()
    }
}

/// What a derive is given besides the shape.
#[derive(Default)]
pub struct Cx {
    pub(crate) reports: Vec<Report>,
    pub(crate) compute: bool,
    pub(crate) new_types: bool,
}

impl Cx {
    pub fn new(capabilities: &[Capability]) -> Cx {
        Cx {
            reports: Vec::new(),
            compute: capabilities.contains(&Capability::Compute),
            new_types: capabilities.contains(&Capability::NewTypes),
        }
    }

    pub fn report(&mut self, report: Report) {
        self.reports.push(report);
    }

    pub fn failed(&self) -> bool {
        !self.reports.is_empty()
    }

    pub fn reports(&self) -> &[Report] {
        &self.reports
    }

    /// Whether the derive asked for [`Capability::Compute`]: a derive
    /// without it cannot hand a computed value to the program.
    pub fn may_compute(&self) -> bool {
        self.compute
    }

    /// Whether the derive asked for [`Capability::NewTypes`].
    pub fn may_add_names(&self) -> bool {
        self.new_types
    }
}

/// Runs `deriver` on `shape`: the `impl`, and what it reported. A derive
/// that computed a value without asking for [`Capability::Compute`], or
/// gave new types without [`Capability::NewTypes`], gives no `impl`.
pub fn run(deriver: &dyn Deriver, shape: &Shape) -> (Option<Derived>, Vec<Report>) {
    let mut cx = Cx::new(deriver.capabilities());
    let derived = deriver.derive(shape, &mut cx);
    let derived = derived
        .filter(|d| d.computed.is_none() || cx.may_compute())
        .filter(|d| d.types.is_empty() || cx.may_add_names());
    (derived, cx.reports)
}

/// The names `deriver` adds for a type named `type_name` with `attrs`, or
/// none when it did not ask for [`Capability::NewTypes`].
pub fn new_names(deriver: &dyn Deriver, type_name: &str, attrs: &[Attr]) -> Vec<NewName> {
    if !deriver.capabilities().contains(&Capability::NewTypes) {
        return Vec::new();
    }
    deriver.new_names(type_name, attrs)
}

/// The derive on this layer named `derive`.
pub fn deriver(derive: crate::resolve::Derive) -> Option<&'static dyn Deriver> {
    match derive {
        crate::resolve::Derive::Route => Some(&route::Route),
        crate::resolve::Derive::Table => Some(&crate::query::table::TableDerive),
        crate::resolve::Derive::Contract => Some(&contract::ContractDerive),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolve::Derive;

    #[test]
    fn no_derive_has_an_attribute_named_like_a_language_decorator() {
        // D177 option (b): checked when the compiler is built, for each
        // derive's schema; here for all of them, and the check itself.
        for derive in Derive::ALL {
            assert_eq!(language_name_in(derive.attributes()), None, "{derive:?}");
        }
        let clash = [
            AttrSchema::unchecked("key", Place::Field),
            AttrSchema::unchecked("noShow", Place::Type),
        ];
        assert_eq!(language_name_in(&clash), Some("noShow"));
        assert_eq!(language_name_in(&clash[..1]), None);
        assert!(is_language_decorator("stores") && !is_language_decorator("key"));
    }
}
