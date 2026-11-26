//! `@deriving(Http.Route)` (reference §8, stdlib §5 "Typed routes"; D109,
//! D143, T172), on the reflection layer.
//!
//! Each constructor of the variant is a route: one of `@Http.Route.get`,
//! `post`, `put`, `patch`, `delete` or `query` with a literal path, and one record
//! of parameters or nothing. A field named in the path (`:id`) is read from
//! the path, and the others from the query string.
//!
//! This checks the paths and the parameters when compiling, and computes
//! the routes' table (a tier 2 capability, D150): for each constructor its
//! method, its segments, which field each parameter fills, and its query
//! fields, ordered so that the first entry that matches a request is the
//! one to take. The `impl` it gives is made of functions of
//! `lib/hex/Http.hex` (`routeParse`, `routeMethod`, `routeHref`), which
//! read that table; the table's type is `routeTable` there.

use super::{
    ArgKind, At, Attr, AttrSchema, Capability, Const, Constructor, Cx, Derived, Deriver, Field,
    Owner, Payload, Report, Shape, ShapeBody, TypeShape, Value,
};
use crate::resolve::Place;

/// The methods, as the attributes name them.
const METHODS: [(&str, &str); 6] = [
    ("get", "GET"),
    ("post", "POST"),
    ("put", "PUT"),
    ("patch", "PATCH"),
    ("delete", "DELETE"),
    ("query", "QUERY"),
];

const PATH: &[ArgKind] = &[ArgKind::String];

const fn method(name: &'static str) -> AttrSchema {
    AttrSchema {
        name,
        place: Place::Constructor,
        args: Some(PATH),
        optional: 0,
        meaning: "the path",
        example: "(\"/users/:id\")",
    }
}

/// The attributes of `Http.Route`: one per method, on a constructor, with
/// the path.
pub const ATTRIBUTES: &[AttrSchema] = &[
    method("get"),
    method("post"),
    method("put"),
    method("patch"),
    method("delete"),
    method("query"),
];

const HELP_TYPES: &str =
    "a parameter is an `int`, a `string`, another number, or a variant without payloads";

pub struct Route;

/// One segment of a path.
#[derive(Clone, Debug, PartialEq)]
enum Segment {
    Static(String),
    /// A parameter, with the index of the field it fills.
    Param(String, usize),
}

/// A constructor's route, once checked.
struct Checked {
    constructor: usize,
    method: &'static str,
    segments: Vec<Segment>,
    /// Where its path is written.
    at: At,
}

impl Deriver for Route {
    fn name(&self) -> &'static str {
        "Http.Route"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Compute]
    }

    fn attributes(&self) -> &'static [AttrSchema] {
        ATTRIBUTES
    }

    fn derive(&self, shape: &Shape, cx: &mut Cx) -> Option<Derived> {
        let ShapeBody::Variant(constructors) = &shape.body else {
            cx.report(
                Report::new(
                    At::Type,
                    format!(
                        "`@deriving(Http.Route)` needs a variant, and `{}` is not one",
                        shape.name
                    ),
                    "not a variant",
                )
                .help(
                    "write each route as a constructor: \
                     `type t = | @Http.Route.get(\"/\") Home`",
                ),
            );
            return None;
        };
        if shape.params > 0 {
            cx.report(
                Report::new(
                    At::Type,
                    format!("the routes `{}` have type parameters", shape.name),
                    "a route type takes none",
                )
                .help("give each parameter its type in the constructor's record"),
            );
            return None;
        }
        let mut routes = Vec::new();
        for (index, constructor) in constructors.iter().enumerate() {
            if let Some(route) = check_constructor(index, constructor, cx) {
                routes.push(route);
            }
        }
        conflicts(&routes, constructors, cx);
        if cx.failed() {
            return None;
        }
        Some(Derived {
            members: vec![
                ("parse", "routeParse"),
                ("method", "routeMethod"),
                ("href", "routeHref"),
            ],
            computed: Some(("routeTable", table(routes, constructors))),
            types: Vec::new(),
            table: None,
        })
    }
}

/// The route of a constructor: its method attribute, path and fields.
fn check_constructor(index: usize, constructor: &Constructor, cx: &mut Cx) -> Option<Checked> {
    let owner = Owner::Constructor(index);
    let name = &constructor.name;
    let methods: Vec<(usize, &Attr)> = constructor
        .attrs
        .iter()
        .enumerate()
        .filter(|(_, a)| METHODS.iter().any(|(m, _)| *m == a.name))
        .collect();
    let (attr_index, attr) = match methods.as_slice() {
        [] => {
            cx.report(
                Report::new(
                    At::Constructor(index),
                    format!("`{name}` has no route"),
                    "no method and path",
                )
                .help(format!(
                    "write the route before it, as `@Http.Route.get(\"/...\") {name}`"
                )),
            );
            return None;
        }
        [one] => *one,
        [(first, _), (second, a), ..] => {
            cx.report(
                Report::new(
                    At::Attr(owner, *second),
                    format!("`{name}` has two routes"),
                    "a second route",
                )
                .also(At::Attr(owner, *first), "the first")
                .help(format!(
                    "keep one; for another method, add a constructor with `{}`",
                    a.written
                )),
            );
            return None;
        }
    };
    let method = METHODS
        .iter()
        .find(|(m, _)| *m == attr.name)
        .map(|(_, m)| *m)
        .expect("a method attribute");
    let fields: &[Field] = match &constructor.payload {
        Payload::None => &[],
        Payload::Record(fields) => fields,
        Payload::Tuple(_) => {
            cx.report(
                Report::new(
                    At::Constructor(index),
                    format!("the route `{name}` carries values without names"),
                    "not a record of parameters",
                )
                .help(format!(
                    "a route carries one record of parameters, or nothing: \
                     `{name}({{id: int}})`"
                )),
            );
            return None;
        }
    };
    let [Value::String(path)] = attr.args.as_slice() else {
        // The layer checked the arguments against the schema.
        return None;
    };
    let at = At::Arg(owner, attr_index, 0);
    let segments = parse_path(path, name, fields, at, cx)?;
    // The fields read from the query string.
    let mut ok = true;
    for (field_index, field) in fields.iter().enumerate() {
        let in_path = segments
            .iter()
            .any(|s| matches!(s, Segment::Param(_, i) if *i == field_index));
        let field_at = At::Field(Some(index), field_index);
        let fname = &field.name;
        if in_path && field.optional {
            cx.report(
                Report::new(
                    field_at,
                    format!("`{fname}` is in the path of `{name}`, so it cannot be optional"),
                    "optional",
                )
                .help(format!(
                    "write `{fname}: {}`, or take `:{fname}` out of the path to read it from \
                     the query string",
                    field.ty.shown()
                )),
            );
            ok = false;
        } else if !field.ty.has_text_form() && field.ty != TypeShape::Unknown {
            let from = if in_path {
                "the path"
            } else {
                "the query string"
            };
            cx.report(
                Report::new(
                    field_at,
                    format!("`{fname}` cannot be read from {from}"),
                    format!("its type is `{}`", field.ty.shown()),
                )
                .help(HELP_TYPES),
            );
            ok = false;
        }
    }
    ok.then_some(Checked {
        constructor: index,
        method,
        segments,
        at,
    })
}

/// The segments of `path`, each `:name` a field of `fields`.
fn parse_path(
    path: &str,
    name: &str,
    fields: &[Field],
    at: At,
    cx: &mut Cx,
) -> Option<Vec<Segment>> {
    let Some(rest) = path.strip_prefix('/') else {
        cx.report(
            Report::new(
                at,
                format!("the path \"{path}\" does not start with `/`"),
                "not a path",
            )
            .help(format!("write \"/{path}\"")),
        );
        return None;
    };
    if rest.is_empty() {
        return Some(Vec::new());
    }
    let mut segments = Vec::new();
    let mut ok = true;
    for part in rest.split('/') {
        if part.is_empty() {
            cx.report(
                Report::new(
                    at,
                    format!("the path \"{path}\" has an empty segment"),
                    "`//`, or `/` at the end",
                )
                .help("a segment is never empty: remove the extra `/`"),
            );
            return None;
        }
        if let Some(param) = part.strip_prefix(':') {
            let valid = param
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
                && param.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                cx.report(
                    Report::new(
                        at,
                        format!("`:{param}` in \"{path}\" is not a parameter name"),
                        "not a field name",
                    )
                    .help("name a field of the route's record after `:`, as in `/users/:id`"),
                );
                ok = false;
                continue;
            }
            if segments
                .iter()
                .any(|s| matches!(s, Segment::Param(p, _) if p == param))
            {
                cx.report(
                    Report::new(
                        at,
                        format!("the path \"{path}\" has `:{param}` twice"),
                        "twice",
                    )
                    .help("each field fills one segment; rename or remove one"),
                );
                ok = false;
                continue;
            }
            let Some(field) = fields.iter().position(|f| f.name == param) else {
                let help = if fields.is_empty() {
                    format!("give `{name}` a record with the parameter: `{name}({{{param}: int}})`")
                } else {
                    let names: Vec<String> =
                        fields.iter().map(|f| format!("`{}`", f.name)).collect();
                    format!(
                        "add `{param}` to the record of `{name}`, whose fields are {}",
                        names.join(", ")
                    )
                };
                cx.report(
                    Report::new(
                        at,
                        format!("`:{param}` in \"{path}\" names no field of `{name}`"),
                        format!("no field `{param}`"),
                    )
                    .help(help),
                );
                ok = false;
                continue;
            };
            segments.push(Segment::Param(param.to_string(), field));
        } else {
            if let Some(c) = part
                .chars()
                .find(|c| matches!(c, '?' | '#' | '%') || c.is_whitespace())
            {
                let shown = if c.is_whitespace() {
                    "a space".to_string()
                } else {
                    format!("`{c}`")
                };
                cx.report(
                    Report::new(
                        at,
                        format!("the path \"{path}\" has {shown}"),
                        "not in a path",
                    )
                    .help(
                        "a path is segments of plain text and `:name` parameters; the query \
                             string comes from the record's other fields",
                    ),
                );
                ok = false;
                continue;
            }
            segments.push(Segment::Static(part.to_string()));
        }
    }
    ok.then_some(segments)
}

/// Two routes that the same request could match: the same method and the
/// same segments, whatever their parameters are named. A static segment
/// beside a parameter is not one: the static segment is taken first, as
/// for routes written as strings.
fn conflicts(routes: &[Checked], constructors: &[Constructor], cx: &mut Cx) {
    for (i, route) in routes.iter().enumerate() {
        let earlier = routes[..i].iter().find(|other| {
            other.method == route.method && same_shape(&other.segments, &route.segments)
        });
        if let Some(other) = earlier {
            let (first, second) = (
                &constructors[other.constructor].name,
                &constructors[route.constructor].name,
            );
            cx.report(
                Report::new(
                    route.at,
                    format!("`{second}` and `{first}` match the same requests"),
                    format!("the same route as `{first}`"),
                )
                .also(other.at, format!("the route of `{first}`"))
                .help(
                    "change one of the paths; a static segment such as `/users/me` can stand \
                     beside `/users/:id`, and is taken first",
                ),
            );
        }
    }
}

fn same_shape(a: &[Segment], b: &[Segment]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|pair| match pair {
            (Segment::Static(x), Segment::Static(y)) => x == y,
            (Segment::Param(..), Segment::Param(..)) => true,
            _ => false,
        })
}

/// The table `routeTable` in `lib/hex/Http.hex` reads:
/// `{entries: array<routeEntry>, byConstructor: array<int>}`, the entries
/// ordered so that the first that matches a request is the one to take:
/// fewer segments first, then, segment by segment, a static one before a
/// parameter, then in the order written.
fn table(mut routes: Vec<Checked>, constructors: &[Constructor]) -> Const {
    let key = |route: &Checked| {
        (
            route.segments.len(),
            route
                .segments
                .iter()
                .map(|s| matches!(s, Segment::Param(..)))
                .collect::<Vec<bool>>(),
        )
    };
    routes.sort_by_key(key);
    let mut by_constructor = vec![0; constructors.len()];
    let entries = routes
        .iter()
        .enumerate()
        .map(|(position, route)| {
            by_constructor[route.constructor] = position as i128;
            let fields: &[Field] = match &constructors[route.constructor].payload {
                Payload::Record(fields) => fields,
                _ => &[],
            };
            let segments = route
                .segments
                .iter()
                .map(|s| match s {
                    Segment::Static(text) => Const::String(text.clone()),
                    Segment::Param(..) => Const::String(String::new()),
                })
                .collect();
            let params = route
                .segments
                .iter()
                .map(|s| match s {
                    Segment::Static(_) => Const::Int(-1),
                    Segment::Param(_, field) => Const::Int(*field as i128),
                })
                .collect();
            let query = fields
                .iter()
                .enumerate()
                .filter(|(i, _)| {
                    !route
                        .segments
                        .iter()
                        .any(|s| matches!(s, Segment::Param(_, f) if f == i))
                })
                .map(|(i, f)| {
                    Const::Fields(vec![Const::String(f.name.clone()), Const::Int(i as i128)])
                })
                .collect();
            Const::Fields(vec![
                Const::Int(route.constructor as i128),
                Const::String(route.method.to_string()),
                Const::Array(segments),
                Const::Array(params),
                Const::Array(query),
                Const::Int(fields.len() as i128),
            ])
        })
        .collect();
    Const::Fields(vec![
        Const::Array(entries),
        Const::Array(by_constructor.into_iter().map(Const::Int).collect()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflect::{run, TypeShape};

    fn get(path: &str) -> Attr {
        Attr {
            name: "get".into(),
            written: "@Http.Route.get".into(),
            args: vec![Value::String(path.into())],
        }
    }

    fn ctor(name: &str, attrs: Vec<Attr>, fields: Vec<(&str, TypeShape, bool)>) -> Constructor {
        let payload = if fields.is_empty() {
            Payload::None
        } else {
            Payload::Record(
                fields
                    .into_iter()
                    .map(|(n, ty, optional)| Field {
                        name: n.into(),
                        ty,
                        optional,
                        attrs: Vec::new(),
                    })
                    .collect(),
            )
        };
        Constructor {
            name: name.into(),
            attrs,
            payload,
        }
    }

    fn shape(constructors: Vec<Constructor>) -> Shape {
        Shape {
            name: "t".into(),
            module: String::new(),
            params: 0,
            body: ShapeBody::Variant(constructors),
            attrs: Vec::new(),
        }
    }

    const INT: TypeShape = TypeShape::Int {
        bits: 64,
        signed: true,
    };

    #[test]
    fn orders_static_segments_first() {
        let (derived, reports) = run(
            &Route,
            &shape(vec![
                ctor("User", vec![get("/users/:id")], vec![("id", INT, false)]),
                ctor("Me", vec![get("/users/me")], vec![]),
                ctor("Home", vec![get("/")], vec![]),
            ]),
        );
        assert!(reports.is_empty(), "{reports:?}");
        let Some((_, Const::Fields(parts))) = derived.unwrap().computed else {
            panic!("a table");
        };
        // Home, then Me before User; by constructor: User 2, Me 1, Home 0.
        assert_eq!(
            parts[1],
            Const::Array(vec![Const::Int(2), Const::Int(1), Const::Int(0)])
        );
    }

    #[test]
    fn reports_a_parameter_without_a_field() {
        let (derived, reports) = run(
            &Route,
            &shape(vec![ctor("User", vec![get("/users/:id")], vec![])]),
        );
        assert!(derived.is_none());
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].at, At::Arg(Owner::Constructor(0), 0, 0));
    }
}
