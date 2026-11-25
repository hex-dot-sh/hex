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
//!   program as a value ([`Const`]).
//!
//! The rules of a derive stay in its own module (`reflect/route.rs`), so
//! the checker and the code generator know nothing about routes: the
//! checker builds the shape and registers the `impl`, and the code
//! generator lowers the value a derive computed and the reading and
//! building of values by constructor and field ([`TextForm`]). The older
//! derives (`Json`, `Sql`, `Flag`, `From`) are not on this layer yet
//! (D112); `@deriving(Table)` (T179) is meant to be.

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
}

impl ArgKind {
    pub fn describe(self) -> &'static str {
        match self {
            ArgKind::String => "a string",
            ArgKind::Int => "an integer",
            ArgKind::Bool => "`true` or `false`",
        }
    }
}

/// One attribute of a derive: its name after the derive's (`get` in
/// `@Http.Route.get`), where it goes, and its arguments. `args` is `None`
/// for a derive that checks its arguments itself (those not yet on this
/// layer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttrSchema {
    pub name: &'static str,
    pub place: Place,
    pub args: Option<&'static [ArgKind]>,
    /// What the arguments are, for messages: `"the path"`.
    pub meaning: &'static str,
}

impl AttrSchema {
    pub const fn unchecked(name: &'static str, place: Place) -> AttrSchema {
        AttrSchema {
            name,
            place,
            args: None,
            meaning: "",
        }
    }
}

/// The decorators of the language itself, written without a dot: those
/// of a program (`@deriving`, `@noShow`, `@noEq`; §8) and those of
/// stdlib declarations (`@inout`, `@givesBack`, `@stores`, `@onTask`; see
/// [`crate::stdlib`]). A short attribute such as `@key` is looked for
/// among a type's derives (D177), so a derive may not have an attribute
/// named like one of these: they always mean the language's.
pub const LANGUAGE_DECORATORS: &[&str] = &[
    "deriving",
    "noShow",
    "noEq",
    "inout",
    "givesBack",
    "stores",
    "onTask",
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
    /// Tier 3: make new types (associated types; for `Table`).
    NewTypes,
    /// Tier 4: read lambdas as trees (for `Query`).
    ReadLambdas,
}

/// The shape of a type with a derive.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The type's name as its module writes it: `t`.
    pub name: String,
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
    Float {
        bits: u8,
    },
    String,
    Bool,
    Char,
    Bytes,
    /// A variant whose constructors carry nothing, with their names.
    Enum {
        name: String,
        constructors: Vec<String>,
    },
    Option(Box<TypeShape>),
    Array(Box<TypeShape>),
    /// Anything else, as the program writes it.
    Other(String),
}

impl TypeShape {
    /// Whether text can be read into a value of this type, and written
    /// from one, by [`TextForm`]: a number, a string, or a variant
    /// without payloads.
    pub fn has_text_form(&self) -> bool {
        matches!(
            self,
            TypeShape::Int { .. }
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
            TypeShape::Float { bits: 64 } => "float".to_string(),
            TypeShape::Float { bits } => format!("f{bits}"),
            TypeShape::String => "string".to_string(),
            TypeShape::Bool => "bool".to_string(),
            TypeShape::Char => "char".to_string(),
            TypeShape::Bytes => "bytes".to_string(),
            TypeShape::Enum { name, .. } | TypeShape::Other(name) => name.clone(),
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
}

/// What a derive is given besides the shape.
#[derive(Default)]
pub struct Cx {
    pub(crate) reports: Vec<Report>,
    pub(crate) compute: bool,
}

impl Cx {
    pub fn new(capabilities: &[Capability]) -> Cx {
        Cx {
            reports: Vec::new(),
            compute: capabilities.contains(&Capability::Compute),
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
}

/// Runs `deriver` on `shape`: the `impl`, and what it reported. A derive
/// that computed a value without asking for [`Capability::Compute`] gives
/// no `impl`.
pub fn run(deriver: &dyn Deriver, shape: &Shape) -> (Option<Derived>, Vec<Report>) {
    let mut cx = Cx::new(deriver.capabilities());
    let derived = deriver.derive(shape, &mut cx);
    let derived = derived.filter(|d| d.computed.is_none() || cx.may_compute());
    (derived, cx.reports)
}

/// The derive on this layer named `derive`.
pub fn deriver(derive: crate::resolve::Derive) -> Option<&'static dyn Deriver> {
    match derive {
        crate::resolve::Derive::Route => Some(&route::Route),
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
