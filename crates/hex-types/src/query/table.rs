//! `@deriving(Query.Table)` (reference §8, stdlib §6; D102, D153, T179),
//! on the reflection layer.
//!
//! A record with the derive is a table: each field a column, named after
//! the field in snake case (`createdAt` is `created_at`) or by
//! `@Query.Table.column`, and the table named by `@Query.Table.name` or
//! after the type in snake case; a `type t` must write its name (D179),
//! which is a contract with the database. This checks the record when
//! compiling and gives:
//!
//! - the `impl` of the trait `Query.Table`, whose operation `table` is
//!   `tableOf` of `lib/hex/Query.hex`, with the value of the table that the
//!   derive computed (tier 2: its name and its columns);
//! - two names in the type's module (tier 3, [`Capability::NewTypes`]):
//!   the value of the table, named like it (`users`), and the type of a
//!   row to insert (`userInsert`, or `insert` for a type `t`), whose
//!   fields that the database can fill in are optional, without the one
//!   it always numbers (`@Query.Table.autoIncrement`, D181);
//! - the description of the table ([`Table`]), which the dialects write as
//!   DDL (`super::dialect`).
//!
//! The derive stands alone (D153): it needs no `@deriving(Sql)`.

use crate::reflect::{
    ArgKind, At, Attr, AttrSchema, Capability, Const, Cx, Derived, Deriver, Field, NewField,
    NewKind, NewName, NewType, Owner, Report, Shape, ShapeBody, Target, TypeShape, Value,
};
use crate::resolve::Place;

const fn attr(
    name: &'static str,
    place: Place,
    args: &'static [ArgKind],
    meaning: &'static str,
    example: &'static str,
) -> AttrSchema {
    AttrSchema {
        name,
        place,
        args: Some(args),
        optional: 0,
        meaning,
        example,
    }
}

/// [`attr`] whose last argument, a name, may be left out (T241).
const fn named(
    name: &'static str,
    place: Place,
    args: &'static [ArgKind],
    meaning: &'static str,
    example: &'static str,
) -> AttrSchema {
    AttrSchema {
        optional: 1,
        ..attr(name, place, args, meaning, example)
    }
}

/// The attributes of `Query.Table`.
pub const ATTRIBUTES: &[AttrSchema] = &[
    attr(
        "name",
        Place::Type,
        &[ArgKind::String],
        "the table's name",
        "(\"users\")",
    ),
    attr("primary", Place::Field, &[], "", ""),
    attr("uuid", Place::Field, &[], "", ""),
    attr("unique", Place::Field, &[], "", ""),
    attr(
        "default",
        Place::Field,
        &[ArgKind::Literal],
        "the value",
        "(0)",
    ),
    attr(
        "maxLength",
        Place::Field,
        &[ArgKind::Int],
        "the most characters",
        "(40)",
    ),
    attr(
        "column",
        Place::Field,
        &[ArgKind::String],
        "the column's name",
        "(\"user_id\")",
    ),
    attr(
        "references",
        Place::Field,
        &[ArgKind::Type],
        "the type of the table",
        "(user)",
    ),
    // D179 (T239).
    attr("autoIncrement", Place::Field, &[], "", ""),
    attr("defaultNow", Place::Field, &[], "", ""),
    attr(
        "onDelete",
        Place::Field,
        &[ArgKind::Constructor],
        "what deleting the referenced row does",
        "(Cascade)",
    ),
    // D185 (T241): an index of a field, named or not, and an index or a
    // unique key over several fields of the type.
    named(
        "index",
        Place::Field,
        &[ArgKind::String],
        "the index's name",
        "",
    ),
    named(
        "index",
        Place::Type,
        &[ArgKind::Strings, ArgKind::String],
        "the fields and the index's name",
        "([\"userId\", \"createdAt\"])",
    ),
    named(
        "unique",
        Place::Type,
        &[ArgKind::Strings, ArgKind::String],
        "the fields and the key's name",
        "([\"tenantId\", \"email\"])",
    ),
];

const _: () = assert!(crate::reflect::language_name_in(ATTRIBUTES).is_none());

/// The longest `varchar` Postgres has.
const MAX_LENGTH: i128 = 10_485_760;

/// The longest name Postgres keeps, in bytes: it cuts a longer one, so two
/// names that differ only after it would be one.
const MAX_NAME: usize = 63;

/// A table, as the derive describes it to the dialects: what `hex db`
/// writes as DDL (T183) and what `Query` reads and writes (T180–T182).
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// Its name in the database: `users`.
    pub name: String,
    /// In the order of the record's fields.
    pub columns: Vec<Column>,
    /// The indexes the program writes (`@Query.Table.index`, D185): those
    /// of a field in the order of the fields, then those of the type in
    /// the order written. Each is a `create index` after `create table`.
    pub indexes: Vec<Index>,
    /// The unique keys over several columns (`@Query.Table.unique([...])`
    /// on the type, D185), in the order written: each a `create unique
    /// index` after `create table` (D187 (a)). Their columns are never
    /// NULL.
    pub unique_keys: Vec<Index>,
}

/// An index, or a unique key over several columns (T241).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    /// Written by the program, or `<table>_<column>_<column>_idx` (`_key`
    /// for a unique key).
    pub name: String,
    /// Their names in the database, in the order written.
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// Its name in the database: `user_id`.
    pub name: String,
    /// The record's field: `userId`.
    pub field: String,
    pub kind: ColumnKind,
    /// An optional field, or one of type `option`: NULL is `None`.
    pub nullable: bool,
    pub primary: bool,
    pub unique: bool,
    /// What the database fills the column with when a row leaves it out:
    /// `@Query.Table.uuid`, `autoIncrement` or `defaultNow`.
    pub generated: Option<Generated>,
    pub default: Option<Literal>,
    /// The most characters a string may have (`@Query.Table.maxLength`).
    pub max_length: Option<u32>,
    pub references: Option<Reference>,
}

/// What a column holds.
#[derive(Clone, Debug, PartialEq)]
pub enum ColumnKind {
    Int,
    Float,
    String,
    /// A `string` that holds a UUID: one with `@Query.Table.uuid`, or one
    /// that references one.
    Uuid,
    Bool,
    Bytes,
    Date,
    /// A variant without payloads, stored as the name of its constructor.
    Enum(Vec<String>),
}

/// What the database fills a column with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generated {
    /// A new UUID: `@Query.Table.uuid` on a `string`.
    Uuid,
    /// The next number: `@Query.Table.autoIncrement` on an `int` primary
    /// key.
    Identity,
    /// The time the row is inserted: `@Query.Table.defaultNow` on a
    /// `Date.t`.
    Now,
}

impl Generated {
    /// What fills the column, for messages.
    fn what(self) -> &'static str {
        match self {
            Generated::Uuid => "a UUID",
            Generated::Identity => "the next number",
            Generated::Now => "the time of the insert",
        }
    }
}

/// The value of `@Query.Table.default`, checked against its column.
#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Int(i128),
    Float(f64),
    String(String),
    Bool(bool),
    /// A constructor of the column's variant.
    Constructor(String),
}

/// The column of another table a column references.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub table: String,
    pub column: String,
    /// `@Query.Table.onDelete`; without it the database's own (`no
    /// action`).
    pub on_delete: Option<OnDelete>,
}

/// What deleting a referenced row does to the rows that reference it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnDelete {
    /// They are deleted too.
    Cascade,
    /// Their column becomes NULL: only on a nullable column.
    SetNull,
    /// The delete is refused while they exist.
    Restrict,
}

impl OnDelete {
    fn of(name: &str) -> Option<OnDelete> {
        Some(match name {
            "Cascade" => OnDelete::Cascade,
            "SetNull" => OnDelete::SetNull,
            "Restrict" => OnDelete::Restrict,
            _ => return None,
        })
    }

    /// As SQL writes it: `cascade`.
    pub fn sql(self) -> &'static str {
        match self {
            OnDelete::Cascade => "cascade",
            OnDelete::SetNull => "set null",
            OnDelete::Restrict => "restrict",
        }
    }
}

pub struct TableDerive;

impl Deriver for TableDerive {
    fn name(&self) -> &'static str {
        "Query.Table"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Compute, Capability::NewTypes]
    }

    fn attributes(&self) -> &'static [AttrSchema] {
        ATTRIBUTES
    }

    fn new_names(&self, type_name: &str, attrs: &[Attr]) -> Vec<NewName> {
        let value = written_name(attrs)
            .filter(|name| is_value_name(name))
            .unwrap_or(type_name);
        vec![
            NewName {
                kind: NewKind::Value {
                    ty: "table",
                    function: "tableOf",
                },
                role: "table",
                name: value.to_string(),
            },
            NewName {
                kind: NewKind::Type,
                role: "insert",
                name: insert_name(type_name),
            },
        ]
    }

    fn derive(&self, shape: &Shape, cx: &mut Cx) -> Option<Derived> {
        let fields = match &shape.body {
            ShapeBody::Record(fields) => fields,
            ShapeBody::Variant(_) | ShapeBody::Alias => {
                let what = match shape.body {
                    ShapeBody::Variant(_) => "a variant",
                    _ => "another name for a type",
                };
                cx.report(
                    Report::new(
                        At::Type,
                        format!(
                            "`@deriving(Query.Table)` needs a record, and `{}` is {what}",
                            shape.name
                        ),
                        "not a record",
                    )
                    .help(
                        "a table is a record of its columns, as in \
                         `type user = {id: string, name: string}`",
                    ),
                );
                return None;
            }
        };
        if shape.params > 0 {
            cx.report(
                Report::new(
                    At::Type,
                    format!("the table `{}` has type parameters", shape.name),
                    "a table takes none",
                )
                .help("give each column its type in the record"),
            );
            return None;
        }
        let name = table_name(shape, cx);
        // A name that is missing or wrong is reported, and the rest goes
        // on with the type's: the value and `insert` keep their fields, so
        // their uses add no errors of their own.
        let named = cx.reports().len();
        let mut columns: Vec<Option<Column>> = fields
            .iter()
            .enumerate()
            .map(|(i, field)| column(i, field, cx))
            .collect();
        primary_keys(fields, cx);
        for (i, field) in fields.iter().enumerate() {
            if let Some(column) = &mut columns[i] {
                reference(shape, &name, i, field, column, cx);
            }
        }
        same_columns(&columns, cx);
        constraint_names(&name, fields, &columns, cx);
        let (indexes, unique_keys) = keys(shape, &name, fields, &columns, cx);
        // A field of a type already reported has no column, and no report.
        if cx.reports().len() > named || columns.iter().any(Option::is_none) {
            return None;
        }
        let columns: Vec<Column> = columns.into_iter().flatten().collect();
        // A column the database always numbers is not in it at all: the
        // program never gives its value (`generated always`, D181).
        let insert = NewType {
            role: "insert",
            fields: (columns.iter().enumerate())
                .filter(|(_, c)| c.generated != Some(Generated::Identity))
                .map(|(i, c)| NewField {
                    field: i,
                    optional: c.nullable || c.generated.is_some() || c.default.is_some(),
                })
                .collect(),
        };
        let computed = Const::Fields(vec![
            Const::String(name.clone()),
            Const::Array(
                columns
                    .iter()
                    .map(|c| Const::String(c.name.clone()))
                    .collect(),
            ),
        ]);
        Some(Derived {
            members: vec![("table", "tableOf")],
            computed: Some(("tableOf", computed)),
            types: vec![insert],
            table: Some(Table {
                name,
                columns,
                indexes,
                unique_keys,
            }),
        })
    }
}

/// `user_id` for `userId`, as `@Sql.case("snake_case")` writes it.
pub fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The type of a row to insert into the table of `type_name`: `userInsert`,
/// or `insert` for a type `t` (D102).
pub fn insert_name(type_name: &str) -> String {
    if type_name == "t" {
        "insert".to_string()
    } else {
        format!("{type_name}Insert")
    }
}

/// The argument of `@Query.Table.name` among `attrs`, if written.
fn written_name(attrs: &[Attr]) -> Option<&str> {
    attrs
        .iter()
        .find(|a| a.name == "name")
        .and_then(|a| match a.args.as_slice() {
            [Value::String(name)] => Some(name.as_str()),
            _ => None,
        })
}

/// Whether a value can be named `name`, as the table's value is.
fn is_value_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && hex_syntax::TokenKind::keyword(name).is_none()
}

/// The name of the table of `shape`: its `@Query.Table.name`, checked, or
/// its type's name in snake case.
fn table_name(shape: &Shape, cx: &mut Cx) -> String {
    let fallback = snake_case(&shape.name);
    let Some(index) = shape.attrs.iter().position(|a| a.name == "name") else {
        if shape.name == "t" {
            unnamed_t(shape, cx);
        }
        return fallback;
    };
    let Some(name) = written_name(&shape.attrs[index..]) else {
        return fallback;
    };
    if !is_value_name(name) {
        cx.report(
            Report::new(
                At::Arg(Owner::Type, index, 0),
                format!("\"{name}\" cannot name the table's value"),
                "not a name",
            )
            .help(
                "the derive names a value after the table, so write a name such as \
                 \"users\": a lowercase letter, then letters, digits and `_`",
            ),
        );
        return fallback;
    }
    name.to_string()
}

/// A `type t` without `@Query.Table.name` (D179): its table would be named
/// after the file, which a rename would change under the database.
fn unnamed_t(shape: &Shape, cx: &mut Cx) {
    let suggested = snake_case(&shape.module);
    let help = if is_value_name(&suggested) {
        format!(
            "write `@name(\"{suggested}\")` above the type: a table's name is a contract \
             with the database, so it is written, not taken from the module `{}`",
            shape.module
        )
    } else {
        "write `@name(\"...\")` above the type, with the table's name in the database: \
         a table's name is a contract with it, so it is written, not taken from a file"
            .to_string()
    };
    cx.report(
        Report::new(
            At::Type,
            "the table of a `type t` needs `@name`",
            "no `@name(...)`",
        )
        .help(help),
    );
}

/// The name of the table of a type the derive does not run on, without
/// reports: its own derive reports.
fn quiet_name(shape: &Shape) -> String {
    written_name(&shape.attrs)
        .filter(|name| is_value_name(name))
        .map(str::to_string)
        .unwrap_or_else(|| snake_case(&shape.name))
}

/// What a field of type `ty` is as a column, or why it cannot be one: a
/// label and a help.
fn kind_of(ty: &TypeShape) -> Result<ColumnKind, (String, String)> {
    Ok(match ty {
        TypeShape::Int {
            bits: 64,
            signed: true,
        } => ColumnKind::Int,
        TypeShape::Float { bits: 64 } => ColumnKind::Float,
        TypeShape::String => ColumnKind::String,
        TypeShape::Bool => ColumnKind::Bool,
        TypeShape::Bytes => ColumnKind::Bytes,
        TypeShape::Date => ColumnKind::Date,
        TypeShape::Enum { constructors, .. } => ColumnKind::Enum(constructors.clone()),
        TypeShape::Int { .. } | TypeShape::I64 | TypeShape::Float { .. } => {
            let wide = if matches!(ty, TypeShape::Float { .. }) {
                "float"
            } else {
                "int"
            };
            return Err((
                format!("`{}` has no column", ty.shown()),
                format!("write `{wide}`: a column holds 64-bit numbers"),
            ));
        }
        TypeShape::Variant(_) => {
            return Err((
                format!("`{}` is a variant with data", ty.shown()),
                "a column holds a variant without payloads; put the data in a table of \
                 its own, or store it as JSON text with `Json.print`"
                    .to_string(),
            ));
        }
        TypeShape::Record(_) => {
            return Err((
                format!("`{}` is a record", ty.shown()),
                "a nested record is not a column: write its fields in this record, or make \
                 it a table of its own whose rows `@references(...)` this one"
                    .to_string(),
            ));
        }
        TypeShape::Array(_) => {
            return Err((
                format!("`{}` is an array", ty.shown()),
                "an array is not a column: make its elements rows of a table that \
                 `@references(...)` this one"
                    .to_string(),
            ));
        }
        TypeShape::Option(_) | TypeShape::Char | TypeShape::Other(_) | TypeShape::Unknown => {
            return Err((
                format!("`{}` has no column", ty.shown()),
                "a column holds `int`, `float`, `string`, `bool`, `bytes`, a `Date.t`, a \
                 variant without payloads, or an `option` of one of them"
                    .to_string(),
            ));
        }
    })
}

/// The column of field `i`, checked with its attributes, but for
/// `@Query.Table.references`, which [`reference`] reads.
fn column(i: usize, field: &Field, cx: &mut Cx) -> Option<Column> {
    let at = At::Field(None, i);
    let owner = Owner::Field(None, i);
    let fname = &field.name;
    if field.ty == TypeShape::Unknown {
        return None;
    }
    let kind = match kind_of(&field.ty) {
        Ok(kind) => kind,
        Err((label, help)) => {
            cx.report(
                Report::new(at, format!("the field `{fname}` cannot be a column"), label)
                    .help(help),
            );
            return None;
        }
    };
    let mut column = Column {
        name: snake_case(fname),
        field: fname.clone(),
        kind,
        nullable: field.optional,
        primary: false,
        unique: false,
        generated: None,
        default: None,
        max_length: None,
        references: None,
    };
    let mut ok = true;
    let mut seen: Vec<(&str, usize)> = Vec::new();
    let mut default = None;
    let mut fills: Vec<(Generated, usize)> = Vec::new();
    for (k, attr) in field.attrs.iter().enumerate() {
        let attr_at = At::Attr(owner, k);
        if let Some(&(_, first)) = seen.iter().find(|(n, _)| *n == attr.name) {
            cx.report(
                Report::new(
                    attr_at,
                    format!("`{}` is written twice on `{fname}`", attr.written),
                    "again",
                )
                .also(At::Attr(owner, first), "first here")
                .help("remove one of them"),
            );
            ok = false;
            continue;
        }
        seen.push((&attr.name, k));
        match (attr.name.as_str(), attr.args.as_slice()) {
            ("primary", _) => {
                if field.optional {
                    cx.report(
                        Report::new(
                            attr_at,
                            format!("the primary key `{fname}` cannot be optional"),
                            "on an optional field",
                        )
                        .help(format!(
                            "write `{fname}: {}`: a primary key is never NULL",
                            field.ty.shown()
                        )),
                    );
                    ok = false;
                }
                column.primary = true;
            }
            ("unique", _) => column.unique = true,
            ("uuid", _) => {
                if field.ty != TypeShape::String {
                    cx.report(
                        Report::new(
                            attr_at,
                            format!("`{}` needs a `string` field", attr.written),
                            format!("`{fname}` is {}", a(&field.ty.shown())),
                        )
                        .help(format!("a UUID is text: write `{fname}: string`")),
                    );
                    ok = false;
                } else {
                    column.kind = ColumnKind::Uuid;
                    fills.push((Generated::Uuid, k));
                }
            }
            ("autoIncrement", _) => {
                if !matches!(column.kind, ColumnKind::Int) {
                    cx.report(
                        Report::new(
                            attr_at,
                            format!("`{}` needs an `int` field", attr.written),
                            format!("`{fname}` is {}", a(&field.ty.shown())),
                        )
                        .help(format!(
                            "the database counts with `int`: write `{fname}: int`, or `@uuid` \
                             for a `string` key"
                        )),
                    );
                    ok = false;
                } else if !field.attrs.iter().any(|a| a.name == "primary") {
                    cx.report(
                        Report::new(
                            attr_at,
                            format!("`{}` is for the primary key", attr.written),
                            format!("`{fname}` is not `@primary`"),
                        )
                        .help(format!(
                            "write `@primary {} {fname}: int`, or remove `{}`",
                            attr.written, attr.written
                        )),
                    );
                    ok = false;
                } else {
                    fills.push((Generated::Identity, k));
                }
            }
            ("defaultNow", _) => {
                if field.ty != TypeShape::Date {
                    cx.report(
                        Report::new(
                            attr_at,
                            format!("`{}` needs a `Date.t` field", attr.written),
                            format!("`{fname}` is {}", a(&field.ty.shown())),
                        )
                        .help(format!(
                            "it fills in the time a row is inserted: write `{fname}: Date.t`, \
                             or `@default(...)` for a literal"
                        )),
                    );
                    ok = false;
                } else if field.optional {
                    cx.report(
                        Report::new(
                            attr_at,
                            format!("`{fname}` is optional, so it is NULL when it is left out"),
                            "on an optional field",
                        )
                        .help(format!(
                            "remove `{}`, or make the field required: `{fname}: Date.t`",
                            attr.written
                        )),
                    );
                    ok = false;
                } else {
                    fills.push((Generated::Now, k));
                }
            }
            ("onDelete", [Value::Name(name)]) => {
                ok &= on_delete(field, owner, k, attr, name, cx);
            }
            ("column", [Value::String(name)]) => {
                if name.is_empty() {
                    cx.report(
                        Report::new(
                            At::Arg(owner, k, 0),
                            "a column needs a name",
                            "an empty name",
                        )
                        .help(format!("write `{}(\"{}\")`", attr.written, column.name)),
                    );
                    ok = false;
                } else if name.contains(char::is_control) {
                    // Two of them stand in the text of a query (T181).
                    cx.report(
                        Report::new(
                            At::Arg(owner, k, 0),
                            "a column's name cannot have a control character",
                            "has one",
                        )
                        .help(format!("write `{}(\"{}\")`", attr.written, column.name)),
                    );
                    ok = false;
                } else {
                    column.name = name.clone();
                }
            }
            ("maxLength", [Value::Int(n)]) => {
                if !(1..=MAX_LENGTH).contains(n) {
                    cx.report(
                        Report::new(
                            At::Arg(owner, k, 0),
                            format!("`{}({n})` is not a length", attr.written),
                            format!("not between 1 and {MAX_LENGTH}"),
                        )
                        .help("give the most characters the column holds, as `(40)`"),
                    );
                    ok = false;
                } else {
                    column.max_length = Some(*n as u32);
                }
            }
            ("default", [value]) => default = Some((k, attr, value)),
            _ => {}
        }
    }
    // At most one: `@uuid`, `@autoIncrement` and `@defaultNow` each need
    // a type of their own.
    column.generated = fills.first().map(|&(fill, _)| fill);
    if let Some(k) = seen.iter().find(|(n, _)| *n == "maxLength").map(|s| s.1) {
        if column.kind != ColumnKind::String {
            let label = if column.generated == Some(Generated::Uuid) {
                "a UUID has its own length".to_string()
            } else {
                format!("`{fname}` is {}", a(&field.ty.shown()))
            };
            cx.report(
                Report::new(
                    At::Attr(owner, k),
                    format!("`{}` is for a `string` field", field.attrs[k].written),
                    label,
                )
                .help("remove it"),
            );
            ok = false;
        }
    }
    if let Some((k, attr, value)) = default {
        let fill = fills
            .first()
            .map(|&(fill, at)| (fill, &field.attrs[at].written));
        match default_value(field, &column, fill, attr, value) {
            Ok(literal) => column.default = Some(literal),
            Err(Wrong {
                on_value,
                message,
                label,
                help,
            }) => {
                let at = if on_value {
                    At::Arg(owner, k, 0)
                } else {
                    At::Attr(owner, k)
                };
                cx.report(Report::new(at, message, label).help(help));
                ok = false;
            }
        }
    }
    ok.then_some(column)
}

/// Why an attribute does not fit, at the attribute or at its value.
struct Wrong {
    on_value: bool,
    message: String,
    label: String,
    help: String,
}

fn wrong(on_value: bool, message: String, label: &str, help: String) -> Wrong {
    Wrong {
        on_value,
        message,
        label: label.to_string(),
        help,
    }
}

/// `a `int``, `an `int``: the type `shown` after an article.
fn a(shown: &str) -> String {
    let vowel = shown.starts_with(['a', 'e', 'i', 'o', 'u']);
    format!("{} `{shown}`", if vowel { "an" } else { "a" })
}

/// The value of `@Query.Table.default` on `field`, or why it does not fit.
fn default_value(
    field: &Field,
    column: &Column,
    fill: Option<(Generated, &String)>,
    attr: &Attr,
    value: &Value,
) -> Result<Literal, Wrong> {
    let fname = &field.name;
    let written = &attr.written;
    if field.optional {
        return Err(wrong(
            false,
            format!("`{fname}` is optional, so it is NULL when it is left out"),
            "on an optional field",
            format!(
                "remove `{written}`, or make the field required: `{fname}: {}`",
                field.ty.shown()
            ),
        ));
    }
    if let Some((fill, written)) = fill {
        return Err(wrong(
            false,
            format!("`{fname}` is filled in with {} already", fill.what()),
            &format!("beside `{written}`"),
            "remove one of the two".to_string(),
        ));
    }
    let shown = field.ty.shown();
    let literal = match (&column.kind, value) {
        (ColumnKind::Int, Value::Int(n)) => Literal::Int(*n),
        (ColumnKind::Float, Value::Float(x)) => Literal::Float(*x),
        (ColumnKind::Float, Value::Int(n)) => Literal::Float(*n as f64),
        (ColumnKind::String, Value::String(s)) => Literal::String(s.clone()),
        (ColumnKind::Bool, Value::Bool(b)) => Literal::Bool(*b),
        (ColumnKind::Enum(constructors), Value::Name(name)) if constructors.contains(name) => {
            Literal::Constructor(name.clone())
        }
        (ColumnKind::Date, _) => {
            return Err(wrong(
                false,
                "a `Date.t` column has no literal default".to_string(),
                "no default for this type",
                format!(
                    "write `@defaultNow` for the time a row is inserted, or remove `{written}` \
                     and give `{fname}` its value when inserting a row"
                ),
            ));
        }
        (ColumnKind::Bytes | ColumnKind::Uuid, _) => {
            return Err(wrong(
                false,
                format!("{} column has no default", a(&shown)),
                "no default for this type",
                format!("remove `{written}`, and give `{fname}` its value when inserting a row"),
            ));
        }
        (ColumnKind::Enum(constructors), _) => {
            return Err(wrong(
                true,
                format!("the default of `{fname}` is not {}", a(&shown)),
                &format!("not a constructor of `{shown}`"),
                format!("write one of {}", constructors.join(", ")),
            ));
        }
        _ => {
            return Err(wrong(
                true,
                format!("the default of `{fname}` is not {}", a(&shown)),
                &format!("not {}", a(&shown)),
                format!(
                    "write {} literal, as `{written}{}`",
                    a(&shown),
                    example(&column.kind)
                ),
            ));
        }
    };
    if matches!(&literal, Literal::String(s) if s.contains('\0')) {
        return Err(wrong(
            true,
            format!("the default of `{fname}` has the character `\\u{{0}}`"),
            "no SQL text can hold it",
            format!("remove it, or give `{fname}` its value when inserting a row"),
        ));
    }
    if let (Some(max), Literal::String(s)) = (column.max_length, &literal) {
        if s.chars().count() > max as usize {
            return Err(wrong(
                true,
                format!("the default of `{fname}` is longer than {max} characters"),
                "too long",
                "shorten it, or raise the most characters".to_string(),
            ));
        }
    }
    Ok(literal)
}

fn example(kind: &ColumnKind) -> &'static str {
    match kind {
        ColumnKind::Int => "(0)",
        ColumnKind::Float => "(0.0)",
        ColumnKind::Bool => "(false)",
        _ => "(\"\")",
    }
}

/// The primary keys: one at most (D179).
fn primary_keys(fields: &[Field], cx: &mut Cx) {
    let primary = |field: &Field| field.attrs.iter().position(|a| a.name == "primary");
    let keys: Vec<(usize, usize)> = (fields.iter().enumerate())
        .filter_map(|(i, f)| primary(f).map(|k| (i, k)))
        .collect();
    if let [(first, k1), (second, k2), ..] = keys.as_slice() {
        cx.report(
            Report::new(
                At::Attr(Owner::Field(None, *second), *k2),
                "a table has one primary key",
                format!("`{}` is a second one", fields[*second].name),
            )
            .also(
                At::Attr(Owner::Field(None, *first), *k1),
                format!("`{}` is the first", fields[*first].name),
            )
            .help("keep one `@primary`; mark the other `@unique`"),
        );
    }
}

/// The primary key of a table: its column, kind and field type, when it
/// has exactly one that can be a column. A key that is a reference is what
/// the key it refers to is, also when that is the key of the table the derive
/// runs on, whose fields are `own`.
fn key_of(
    fields: &[Field],
    own: Option<&[Field]>,
) -> Option<(String, ColumnKind, TypeShape, String)> {
    let mut keys = fields
        .iter()
        .filter(|f| f.attrs.iter().any(|a| a.name == "primary"));
    let field = keys.next()?;
    if keys.next().is_some() {
        return None;
    }
    let mut kind = kind_of(&field.ty).ok()?;
    let mut name = snake_case(&field.name);
    for attr in &field.attrs {
        match (attr.name.as_str(), attr.args.as_slice()) {
            ("uuid", _) if kind == ColumnKind::String => kind = ColumnKind::Uuid,
            ("column", [Value::String(column)]) if !column.is_empty() => name = column.clone(),
            ("references", [Value::Type(target)]) => {
                let referred = match &target.target {
                    Target::Derives(other) => match &other.body {
                        ShapeBody::Record(fields) => key_of(fields, own),
                        _ => None,
                    },
                    // Once: two keys may refer to each other.
                    Target::Itself => own.and_then(|fields| key_of(fields, None)),
                    _ => None,
                };
                if let Some((_, referred, ..)) = referred {
                    kind = referred;
                }
            }
            _ => {}
        }
    }
    Some((name, kind, field.ty.clone(), field.name.clone()))
}

/// The constraints Postgres names after the table and the column
/// (`<table>_pkey`, `<table>_<column>_key`, `_fkey` and, for a variant's
/// constructors, `_check`) when `create table` writes them inline: a name
/// of more than 63 bytes is cut by Postgres its own way, and a migration
/// that drops or renames the constraint would not find it (D189 (c)).
/// Like an index's name, the limit holds for both dialects.
fn constraint_names(table: &str, fields: &[Field], columns: &[Option<Column>], cx: &mut Cx) {
    for (i, field) in fields.iter().enumerate() {
        let Some(column) = &columns[i] else {
            continue;
        };
        let mut made: Vec<(String, &str)> = Vec::new();
        if column.primary {
            made.push((format!("{table}_pkey"), "primary key"));
        }
        if column.unique {
            made.push((format!("{table}_{}_key", column.name), "unique"));
        }
        if column.references.is_some() {
            made.push((format!("{table}_{}_fkey", column.name), "foreign key"));
        }
        if matches!(column.kind, ColumnKind::Enum(_)) {
            made.push((format!("{table}_{}_check", column.name), "check"));
        }
        for (name, what) in made {
            if name.len() <= MAX_NAME {
                continue;
            }
            let help = if what == "primary key" {
                "name the table with a shorter `@name(\"...\")`".to_string()
            } else {
                "shorten the table's name with `@name(\"...\")` or the column's with \
                 `@column(\"...\")`: the constraint's name is made of both"
                    .to_string()
            };
            cx.report(
                Report::new(
                    At::Field(None, i),
                    format!(
                        "the name \"{name}\" of the {what} constraint of `{}` is longer than \
                         {MAX_NAME} bytes",
                        field.name
                    ),
                    format!("Postgres keeps {MAX_NAME} bytes of a name"),
                )
                .help(help),
            );
        }
    }
}

/// The `@Query.Table.references` of field `i`, if it has one: the table
/// it names must derive `Query.Table`, with one primary key of the field's
/// type.
fn reference(
    shape: &Shape,
    table: &str,
    i: usize,
    field: &Field,
    column: &mut Column,
    cx: &mut Cx,
) {
    let owner = Owner::Field(None, i);
    let Some((k, Value::Type(target))) = field
        .attrs
        .iter()
        .enumerate()
        .find(|(_, a)| a.name == "references")
        .and_then(|(k, a)| a.args.first().map(|v| (k, v)))
    else {
        return;
    };
    let at = At::Arg(owner, k, 0);
    let tname = &target.name;
    let (other, fields) = match &target.target {
        Target::Itself => match &shape.body {
            ShapeBody::Record(fields) => (table.to_string(), fields),
            _ => return,
        },
        Target::Derives(other) => match &other.body {
            ShapeBody::Record(fields) => (quiet_name(other), fields),
            // Its own derive reports it.
            _ => return,
        },
        Target::Other => {
            cx.report(
                Report::new(
                    at,
                    format!("`{tname}` is not a table"),
                    "no `@deriving(Query.Table)`",
                )
                .help(format!(
                    "add `@deriving(Query.Table)` above `type {tname}`, or remove `{}`",
                    field.attrs[k].written
                )),
            );
            return;
        }
        Target::Unread => return,
    };
    let own = match &shape.body {
        ShapeBody::Record(fields) => Some(fields.as_slice()),
        _ => None,
    };
    let Some((key, kind, ty, key_field)) = key_of(fields, own) else {
        cx.report(
            Report::new(
                at,
                format!("`{tname}` has no primary key to reference"),
                "no `@primary` field",
            )
            .help(format!(
                "mark the field of `{tname}` that names a row `@primary`"
            )),
        );
        return;
    };
    if ty != field.ty {
        cx.report(
            Report::new(
                At::Field(None, i),
                format!(
                    "`{}` is {}, and the key `{key_field}` of `{tname}` is {}",
                    field.name,
                    a(&field.ty.shown()),
                    a(&ty.shown())
                ),
                "not the key's type",
            )
            .also(at, format!("references `{tname}`"))
            .help(format!("write `{}: {}`", field.name, ty.shown())),
        );
        return;
    }
    column.kind = kind;
    let on_delete = (field.attrs.iter())
        .find(|a| a.name == "onDelete")
        .and_then(|a| match a.args.as_slice() {
            [Value::Name(name)] => OnDelete::of(name),
            _ => None,
        });
    // A table that references itself through a required field could never
    // insert its first row, as two tables of a cycle could not (D186).
    if matches!(target.target, Target::Itself) && !column.nullable {
        cx.report(
            Report::new(
                At::Field(None, i),
                format!(
                    "the table `{table}` references itself through `{}`, which is not optional",
                    field.name
                ),
                "required, so the first row has no row to reference",
            )
            .also(at, format!("references `{tname}`"))
            .help(format!(
                "make `{0}` optional, as `{0}?: {1}`: the first row of the table is inserted \
                 before the row it references exists",
                field.name,
                field.ty.shown()
            )),
        );
    }
    column.references = Some(Reference {
        table: other,
        column: key,
        on_delete,
    });
}

/// `@Query.Table.onDelete(name)`, attribute `k` of `field`: one of the
/// three actions, beside `@references`, and `SetNull` on a nullable
/// field. Whether it fits.
fn on_delete(field: &Field, owner: Owner, k: usize, attr: &Attr, name: &str, cx: &mut Cx) -> bool {
    let fname = &field.name;
    let written = &attr.written;
    let Some(action) = OnDelete::of(name) else {
        cx.report(
            Report::new(
                At::Arg(owner, k, 0),
                format!("`{name}` is not what `{written}` can do"),
                "not `Cascade`, `SetNull` or `Restrict`",
            )
            .help(
                "write `Cascade` to delete this row with the one it references, `SetNull` to \
                 clear the field, or `Restrict` to refuse the delete",
            ),
        );
        return false;
    };
    if !field.attrs.iter().any(|a| a.name == "references") {
        cx.report(
            Report::new(
                At::Attr(owner, k),
                format!("`{written}` needs `@references` on `{fname}`"),
                "references no table",
            )
            .help(format!(
                "write the table it references, as `@references(user) {written}({name})`, \
                 or remove `{written}`"
            )),
        );
        return false;
    }
    if action == OnDelete::SetNull && !field.optional {
        cx.report(
            Report::new(
                At::Arg(owner, k, 0),
                format!("`SetNull` needs an optional field, and `{fname}` is required"),
                "cannot be NULL",
            )
            .help(format!(
                "make the field optional, `{fname}?: {}`, or write `Cascade` or `Restrict`",
                field.ty.shown()
            )),
        );
        return false;
    }
    true
}

/// The indexes and the unique keys over several columns of a table named
/// `table` (D185, T241): `@index` on a field, and `@index([...])` and
/// `@unique([...])` on the type, which name fields, two or more.
fn keys(
    shape: &Shape,
    table: &str,
    fields: &[Field],
    columns: &[Option<Column>],
    cx: &mut Cx,
) -> (Vec<Index>, Vec<Index>) {
    let mut indexes = Vec::new();
    let mut unique_keys = Vec::new();
    // Each name, where it is written: indexes and unique keys share them in
    // Postgres, whose unique key is an index of that name.
    let mut names: Vec<(String, At)> = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        let owner = Owner::Field(None, i);
        let Some((k, attr)) = (field.attrs.iter().enumerate()).find(|(_, a)| a.name == "index")
        else {
            continue;
        };
        let Some(column) = &columns[i] else {
            continue;
        };
        if column.primary || column.unique {
            let what = if column.primary {
                "the primary key"
            } else {
                "a `@unique` column"
            };
            cx.report(
                Report::new(
                    At::Attr(owner, k),
                    format!("`{}` is indexed already", field.name),
                    what,
                )
                .help(format!(
                    "the database indexes {what} itself: remove `{}`",
                    attr.written
                )),
            );
            continue;
        }
        let made = || format!("{table}_{}_idx", column.name);
        if let Some(name) = index_name(attr, owner, k, 0, made, &mut names, cx) {
            indexes.push(Index {
                name,
                columns: vec![column.name.clone()],
            });
        }
    }
    for (k, attr) in shape.attrs.iter().enumerate() {
        let unique = match attr.name.as_str() {
            "index" => false,
            "unique" => true,
            _ => continue,
        };
        let Some(Value::Strings(list)) = attr.args.first() else {
            continue;
        };
        let Some(chosen) = key_columns(attr, k, list, unique, fields, columns, cx) else {
            continue;
        };
        let suffix = if unique { "key" } else { "idx" };
        let made = || format!("{table}_{}_{suffix}", chosen.join("_"));
        if let Some(name) = index_name(attr, Owner::Type, k, 1, made, &mut names, cx) {
            let index = Index {
                name,
                columns: chosen,
            };
            if unique {
                unique_keys.push(index);
            } else {
                indexes.push(index);
            }
        }
    }
    (indexes, unique_keys)
}

/// The columns of the fields `list` names, argument 0 of attribute `k` of
/// the type, `@index([...])` or (`unique`) `@unique([...])`: fields of the
/// table, each once, two or more, and required in a unique key.
fn key_columns(
    attr: &Attr,
    k: usize,
    list: &[String],
    unique: bool,
    fields: &[Field],
    columns: &[Option<Column>],
    cx: &mut Cx,
) -> Option<Vec<String>> {
    let written = &attr.written;
    let mut chosen = Vec::new();
    let mut ok = true;
    for (e, fname) in list.iter().enumerate() {
        let at = At::Item(Owner::Type, k, 0, e);
        let Some(i) = fields.iter().position(|f| &f.name == fname) else {
            // The column's name, or a field misspelt.
            let by_column = (columns.iter().flatten()).find(|c| &c.name == fname);
            let help = match by_column {
                Some(c) => format!(
                    "write the field `{}`: \"{fname}\" is its column, and `{written}` takes \
                     the names of fields",
                    c.field
                ),
                None => {
                    match crate::suggest::closest(fname, fields.iter().map(|f| f.name.as_str())) {
                        Some(near) => format!("did you mean \"{near}\"?"),
                        None => {
                            let all: Vec<String> =
                                fields.iter().map(|f| format!("\"{}\"", f.name)).collect();
                            format!("its fields are {}", all.join(", "))
                        }
                    }
                }
            };
            cx.report(
                Report::new(
                    at,
                    format!("the table has no field `{fname}`"),
                    "not a field of the record",
                )
                .help(help),
            );
            ok = false;
            continue;
        };
        if let Some(first) = list[..e].iter().position(|f| f == fname) {
            cx.report(
                Report::new(at, format!("`{fname}` is named twice"), "again")
                    .also(At::Item(Owner::Type, k, 0, first), "first here")
                    .help("name each field once"),
            );
            ok = false;
            continue;
        }
        let field = &fields[i];
        if unique && field.optional {
            cx.report(
                Report::new(
                    at,
                    format!("`{fname}` is optional, and a unique key's fields are required"),
                    "may be NULL",
                )
                .help(format!(
                    "the database never finds two NULLs equal, while in Hex `None == None`, so \
                     a key with NULL would not be unique as Hex reads it: make the field \
                     required, `{fname}: {}`, or leave it out of the key",
                    field.ty.shown()
                )),
            );
            ok = false;
            continue;
        }
        match &columns[i] {
            Some(column) => chosen.push(column.name.clone()),
            // Its type was reported.
            None => ok = false,
        }
    }
    if !ok {
        return None;
    }
    if let [one] = list {
        let short = if unique { "@unique" } else { "@index" };
        cx.report(
            Report::new(
                At::Arg(Owner::Type, k, 0),
                format!("`{written}([...])` spans one field"),
                "one field",
            )
            .help(format!(
                "write `{short}` on the field `{one}`; on the type, `{written}` takes two \
                 fields or more"
            )),
        );
        return None;
    }
    if list.is_empty() {
        cx.report(
            Report::new(
                At::Arg(Owner::Type, k, 0),
                format!("`{written}([])` names no field"),
                "no fields",
            )
            .help(format!(
                "name two fields or more, as `{written}{}`",
                if unique {
                    "([\"tenantId\", \"email\"])"
                } else {
                    "([\"userId\", \"createdAt\"])"
                }
            )),
        );
        return None;
    }
    Some(chosen)
}

/// The name of the index or unique key of attribute `k` of `owner`: its
/// argument `arg` when written, or `made`; a name Postgres keeps whole,
/// and not one of `names`, to which it is added.
fn index_name(
    attr: &Attr,
    owner: Owner,
    k: usize,
    arg: usize,
    made: impl FnOnce() -> String,
    names: &mut Vec<(String, At)>,
    cx: &mut Cx,
) -> Option<String> {
    let written = &attr.written;
    let (name, at) = match attr.args.get(arg) {
        Some(Value::String(name)) => (name.clone(), At::Arg(owner, k, arg)),
        _ => (made(), At::Attr(owner, k)),
    };
    if name.is_empty() {
        cx.report(
            Report::new(at, "an index needs a name", "an empty name")
                .help("write its name, or leave the argument out for the one Hex makes"),
        );
        return None;
    }
    if name.len() > MAX_NAME {
        let help = if attr.args.get(arg).is_some() {
            "write a shorter name".to_string()
        } else if arg == 0 {
            format!("name it yourself, as `{written}(\"...\")`")
        } else {
            format!("name it yourself, as `{written}([...], \"...\")`")
        };
        cx.report(
            Report::new(
                at,
                format!("the index name \"{name}\" is longer than {MAX_NAME} bytes"),
                format!("Postgres keeps {MAX_NAME} bytes of a name"),
            )
            .help(help),
        );
        return None;
    }
    if let Some((_, first)) = names.iter().find(|(n, _)| *n == name) {
        cx.report(
            Report::new(
                at,
                format!("two indexes are named \"{name}\""),
                "the second",
            )
            .also(*first, "the first")
            .help("remove one of them, or give it another name as its last argument"),
        );
        return None;
    }
    names.push((name.clone(), at));
    Some(name)
}

/// Two fields with the same column.
fn same_columns(columns: &[Option<Column>], cx: &mut Cx) {
    for (i, column) in columns.iter().enumerate() {
        let Some(column) = column else {
            continue;
        };
        let earlier = columns[..i]
            .iter()
            .flatten()
            .find(|c| c.name == column.name);
        if let Some(earlier) = earlier {
            let first = columns
                .iter()
                .position(|c| c.as_ref() == Some(earlier))
                .unwrap_or(0);
            cx.report(
                Report::new(
                    At::Field(None, i),
                    format!(
                        "`{}` and `{}` are both the column `{}`",
                        earlier.field, column.field, column.name
                    ),
                    "the same column",
                )
                .also(At::Field(None, first), "the first")
                .help("name one of them with `@column(...)`"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflect::{run, TypeRef};

    fn attr(name: &str, args: Vec<Value>) -> Attr {
        Attr {
            name: name.into(),
            written: format!("@{name}"),
            args,
        }
    }

    fn field(name: &str, ty: TypeShape, optional: bool, attrs: Vec<Attr>) -> Field {
        Field {
            name: name.into(),
            ty,
            optional,
            attrs,
        }
    }

    fn shape(name: &str, attrs: Vec<Attr>, fields: Vec<Field>) -> Shape {
        Shape {
            name: name.into(),
            module: "Orders".into(),
            params: 0,
            body: ShapeBody::Record(fields),
            attrs,
        }
    }

    const INT: TypeShape = TypeShape::Int {
        bits: 64,
        signed: true,
    };

    #[test]
    fn names_the_value_and_the_insert_type() {
        let named = [attr("name", vec![Value::String("users".into())])];
        let names = TableDerive.new_names("user", &named);
        assert_eq!(names[0].name, "users");
        assert_eq!(names[1].name, "userInsert");
        let names = TableDerive.new_names("t", &[]);
        assert_eq!(
            (names[0].name.as_str(), names[1].name.as_str()),
            ("t", "insert")
        );
        // Not a name: the type's, and `derive` reports it.
        let bad = [attr("name", vec![Value::String("user-list".into())])];
        assert_eq!(TableDerive.new_names("user", &bad)[0].name, "user");
    }

    #[test]
    fn columns_are_snake_case_and_references_take_the_key() {
        let user = shape(
            "user",
            vec![attr("name", vec![Value::String("users".into())])],
            vec![field(
                "id",
                TypeShape::String,
                false,
                vec![attr("primary", vec![]), attr("uuid", vec![])],
            )],
        );
        let order = shape(
            "orderItem",
            Vec::new(),
            vec![
                field("id", INT, false, vec![attr("primary", vec![])]),
                field(
                    "userId",
                    TypeShape::String,
                    false,
                    vec![attr(
                        "references",
                        vec![Value::Type(TypeRef {
                            name: "user".into(),
                            target: Target::Derives(Box::new(user)),
                        })],
                    )],
                ),
                field(
                    "total",
                    INT,
                    false,
                    vec![attr("default", vec![Value::Int(0)])],
                ),
            ],
        );
        let (derived, reports) = run(&TableDerive, &order);
        assert!(reports.is_empty(), "{reports:?}");
        let derived = derived.unwrap();
        let table = derived.table.unwrap();
        assert_eq!(table.name, "order_item");
        assert_eq!(table.columns[1].name, "user_id");
        assert_eq!(table.columns[1].kind, ColumnKind::Uuid);
        assert_eq!(
            table.columns[1].references,
            Some(Reference {
                table: "users".into(),
                column: "id".into(),
                on_delete: None,
            })
        );
        let optional: Vec<bool> = derived.types[0].fields.iter().map(|f| f.optional).collect();
        assert_eq!(optional, [false, false, true]);
    }
}
