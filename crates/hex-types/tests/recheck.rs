//! The second look at the types ([`hex_types::recheck`]): it finds nothing
//! in a program the checker got right, and it does find a type that was
//! written down wrong. Each test below writes one wrong on purpose, as a
//! mistake in the checker would.

use hex_syntax::ast::SourceModule;
use hex_syntax::{parse, SourceFile, Span};
use hex_types::recheck::recheck;
use hex_types::types::{collect_vars, substitute, DeclBody, Trait, TyCon, TyVar, Type};
use hex_types::{check, resolve, Checked, DefId, DefKind, Resolution};

struct Program {
    file: SourceFile,
    module: SourceModule,
    res: Resolution,
    checked: Checked,
}

impl Program {
    /// `text`, which has no errors.
    fn new(text: &str) -> Program {
        let file = SourceFile::new("test.hex", text);
        let module = parse(&file).module;
        let mut res = resolve(&module);
        let checked = check(&module, &mut res);
        let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
        assert!(errors.is_empty(), "{errors:?}");
        Program {
            file,
            module,
            res,
            checked,
        }
    }

    /// What the second look reports, rendered.
    fn reports(&self) -> String {
        recheck(&self.module, &self.res, &self.checked)
            .iter()
            .map(|d| d.render(&self.file))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The `nth` place where `text` is written.
    fn span(&self, text: &str, nth: usize) -> Span {
        let (at, _) = self.file.text().match_indices(text).nth(nth).unwrap();
        Span::new(at as u32, (at + text.len()) as u32)
    }

    /// The binding `name` of the program.
    fn def(&self, name: &str) -> DefId {
        let mut ids = self.checked.def_types.keys().copied().filter(|id| {
            let def = self.res.def(*id);
            def.file == 0 && def.name == name && matches!(def.kind, DefKind::Value { .. })
        });
        let id = ids.next().unwrap_or_else(|| panic!("no binding `{name}`"));
        assert!(ids.next().is_none(), "two bindings `{name}`");
        id
    }

    /// The type `name` of the program.
    fn def_type(&self, name: &str) -> DefId {
        let mut ids = self.checked.types.keys().copied();
        ids.find(|id| self.res.def(*id).file == 0 && self.res.def(*id).name == name)
            .unwrap_or_else(|| panic!("no type `{name}`"))
    }

    /// Makes `name` generic in every variable of its type.
    fn generalize(&mut self, name: &str) {
        let id = self.def(name);
        let scheme = self.checked.def_types.get_mut(&id).unwrap();
        collect_vars(&scheme.ty, &mut scheme.vars);
        assert!(!scheme.vars.is_empty(), "`{name}` has no type variable");
    }
}

#[test]
fn a_program_that_is_right_has_no_reports() {
    for text in [NAMES, SUMS, COPIED] {
        assert_eq!(Program::new(text).reports(), "");
    }
}

const NAMES: &str = "let keep = (x: 'a) => {
  let made = Shared.make(x)
  let again = () => x
  (again(), made->Shared.get)
}
";

#[test]
fn a_type_that_grows_without_end_is_looked_at_for_a_while() {
    // Each step has a type twice as large, and this never ended.
    let program = Program::new(
        "type rec nest<'a> = Flat('a) | Nest(nest<('a, 'a)>)
let x: nest<int> = Nest(Flat((1, 2)))
let text = `${x}`
let same = x == x
",
    );
    assert_eq!(program.reports(), "");
}

#[test]
fn a_let_generic_in_a_variable_of_the_code_around_it() {
    // `again` would give `x`, of one type, at any type.
    let mut program = Program::new(NAMES);
    program.generalize("again");
    insta::assert_snapshot!(program.reports());
}

#[test]
fn a_generic_let_that_is_computed_once() {
    // One `Shared` would be read at two types.
    let mut program = Program::new(NAMES);
    program.generalize("made");
    insta::assert_snapshot!(program.reports());
}

const SUMS: &str = "let half = (n: int) => n / 2
let sum = half(40) + 1
let name = if sum > 20 { \"big\" } else { \"small\" }
";

#[test]
fn an_expression_with_the_type_of_another() {
    // An argument, an operand and a branch.
    for (text, other) in [("40", "\"big\""), ("1", "\"big\""), ("\"small\"", "40")] {
        let mut program = Program::new(SUMS);
        let ty = program.checked.expr_types[&program.span(other, 0)].clone();
        let changed = program.checked.expr_types.insert(program.span(text, 0), ty);
        assert!(changed.is_some(), "{text} is no expression");
        assert!(!program.reports().is_empty(), "{text} is not found");
        if text == "40" {
            insta::assert_snapshot!(program.reports());
        }
    }
}

const COPIED: &str = "trait Look = { let look: self => string }
derive Look for record = {
  @attribute(Field)
  let twice = (f: 'field => array<'field>): ('field => array<'field>) => f
  let look = value => {
    let shown = Fields.map(value, f => switch f.attrs.twice {
      | Some(g) => `${g(f.value)->Array.length}`
      | None => \"-\"
    })
    shown->Array.join(\",\")
  }
}
@deriving(Look)
type page<'a> = {@twice(x => [x, x]) item: 'a}
@deriving(Look)
type ints = {...page<int>}
@deriving(Look)
type names = {...page<string>}
";

#[test]
fn a_copied_attribute_with_the_types_of_another_copy() {
    // The types of `x => [x, x]` were once those of the last type that
    // copies it, and an `int` ran as a `string`.
    let mut program = Program::new(COPIED);
    let (ints, names) = (program.def_type("ints"), program.def_type("names"));
    let last = program.checked.derive_attrs[&names][0].clone();
    let first = &mut program.checked.derive_attrs.get_mut(&ints).unwrap()[0];
    assert_ne!(first.types, last.types);
    (first.types, first.names) = (last.types, last.names);
    insta::assert_snapshot!(program.reports());
}

const TRAITS: &str = "type point = {x: int, y: int}
type box<'a> = {v: 'a}
impl Eq for box<'a> where 'a: Num, 'a: Eq = { let equal = (a, b) => a.v + a.v == b.v + b.v }
type held = {at: array<box<int>>, p: point}
let same = (a: 'a, b: 'a): bool where 'a: Eq => a == b
let points = (a: point, b: point) => a < b
let helds = (a: held, b: held) => same(a, b)
let shown = (p: point) => `${p}`
let sum = (a: 'a, b: 'a): 'a where 'a: Num => a + b
let three = sum(1, 2)
";

#[test]
fn a_type_without_the_trait_that_code_needs_of_it() {
    assert_eq!(Program::new(TRAITS).reports(), "");
    let mut reports = Vec::new();
    // A field that is a function, deep in the type that is compared.
    let mut program = Program::new(TRAITS);
    let point = program.def_type("point");
    let function = Type::Fun(Vec::new(), Box::new(Type::unit()));
    let DeclBody::Record(fields) = &mut program.checked.types.get_mut(&point).unwrap().body else {
        panic!("a record");
    };
    fields[1].ty = function;
    reports.push(program.reports());
    // `@noEq`, as if it had not been seen.
    let mut program = Program::new(TRAITS);
    let held = program.def_type("held");
    program.checked.types.get_mut(&held).unwrap().no_eq = true;
    reports.push(program.reports());
    // A generic function that needs more than it says.
    for name in ["same", "sum"] {
        let mut program = Program::new(TRAITS);
        let id = program.def(name);
        let scheme = program.checked.def_types.get_mut(&id).unwrap();
        assert!(!scheme.bounds.is_empty());
        scheme.bounds.clear();
        reports.push(program.reports());
    }
    // An `impl` for a type that has not what it asks.
    let mut program = Program::new(TRAITS);
    let held = program.def_type("held");
    let DeclBody::Record(fields) = &mut program.checked.types.get_mut(&held).unwrap().body else {
        panic!("a record");
    };
    let Type::Con(_, args) = &mut fields[0].ty else {
        panic!("an array");
    };
    let Type::Con(_, args) = &mut args[0] else {
        panic!("a box");
    };
    args[0] = Type::con(TyCon::String);
    reports.push(program.reports());
    assert!(reports.iter().all(|r| !r.is_empty()), "{reports:?}");
    insta::assert_snapshot!(reports.join("\n---\n"));
}

/// Random patterns for the types of [`SHAPES`].
struct Patterns(u64);

const SHAPES: &str = "type small = Low | High(bool) | Both(bool, u8)
type held = {on: bool, n: u8, o?: small}
type tree<'a> = Leaf | One('a) | Rec({at: 'a, more: bool}) | All(array<'a>)
";

/// The types that a `switch` of [`Patterns`] is on.
const ON: [&str; 13] = [
    "bool",
    "small",
    "held",
    "tree<bool>",
    "tree<small>",
    "option<small>",
    "result<unit, bool>",
    "(bool, small)",
    "(u8, option<bool>)",
    "array<bool>",
    "array<option<bool>>",
    "char",
    "i128",
];

impl Patterns {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % below
    }

    fn one_of<'t>(&mut self, all: &[&'t str]) -> &'t str {
        all[self.next(all.len() as u64) as usize]
    }

    fn pattern(&mut self, ty: &str, depth: u32) -> String {
        if depth == 0 || self.next(4) == 0 {
            return "_".to_string();
        }
        if self.next(6) == 0 {
            let (a, b) = (self.pattern(ty, depth), self.pattern(ty, depth));
            return if a == "_" || b == "_" {
                a
            } else {
                format!("({a} | {b})")
            };
        }
        let depth = depth - 1;
        match ty {
            "unit" => "()".to_string(),
            "bool" => self.one_of(&["true", "false"]).to_string(),
            "u8" => {
                let all = [
                    "0u8",
                    "255u8",
                    "0u8..127u8",
                    "128u8..255u8",
                    "3u8..200u8",
                    "0x80u8",
                ];
                self.one_of(&all).to_string()
            }
            "i128" => {
                let low = "-170141183460469231731687303715884105728i128";
                let high = "170141183460469231731687303715884105727i128";
                match self.next(4) {
                    0 => format!("{low}..-1i128"),
                    1 => format!("0i128..{high}"),
                    2 => "0i128".to_string(),
                    _ => format!("1i128..{high}"),
                }
            }
            "char" => {
                let all = ["'a'", "'a'..'z'", "'\\u{0}'..'`'", "'b'..'\\u{10FFFF}'"];
                self.one_of(&all).to_string()
            }
            "small" => match self.next(3) {
                0 => "Low".to_string(),
                1 => format!("High({})", self.pattern("bool", depth)),
                _ => {
                    let first = self.pattern("bool", depth);
                    format!("Both({first}, {})", self.pattern("u8", depth))
                }
            },
            "held" => {
                let mut fields = Vec::new();
                for (name, ty) in [("on", "bool"), ("n", "u8"), ("o", "option<small>")] {
                    if self.next(3) > 0 || (name == "o" && fields.is_empty()) {
                        fields.push(format!("{name}: {}", self.pattern(ty, depth)));
                    }
                }
                format!("{{{}}}", fields.join(", "))
            }
            "(bool, small)" => {
                let first = self.pattern("bool", depth);
                format!("({first}, {})", self.pattern("small", depth))
            }
            "(u8, option<bool>)" => {
                let first = self.pattern("u8", depth);
                format!("({first}, {})", self.pattern("option<bool>", depth))
            }
            "result<unit, bool>" => match self.next(2) {
                0 => "Ok()".to_string(),
                _ => format!("Error({})", self.pattern("bool", depth)),
            },
            _ => {
                let (outer, inner) = ty.trim_end_matches('>').split_once('<').unwrap();
                // `option<bool` of `array<option<bool>>`.
                let inner = match inner.contains('<') {
                    true => format!("{inner}>"),
                    false => inner.to_string(),
                };
                match (outer, self.next(4)) {
                    ("option", 0 | 1) => "None".to_string(),
                    ("option", _) => format!("Some({})", self.pattern(&inner, depth)),
                    ("tree", 0) => "Leaf".to_string(),
                    ("tree", 1) => format!("One({})", self.pattern(&inner, depth)),
                    ("tree", 2) => {
                        let at = self.pattern(&inner, depth);
                        format!("Rec({{at: {at}, more: {}}})", self.pattern("bool", depth))
                    }
                    ("tree", _) => {
                        format!("All({})", self.pattern(&format!("array<{inner}>"), depth))
                    }
                    _ => {
                        let mut parts: Vec<String> = (0..self.next(3))
                            .map(|_| self.pattern(&inner, depth))
                            .collect();
                        if self.next(2) == 0 {
                            parts.push("...rest".to_string());
                        }
                        format!("[{}]", parts.join(", "))
                    }
                }
            }
        }
    }

    fn switch(&mut self, name: usize) -> String {
        let ty = ON[self.next(ON.len() as u64) as usize];
        let mut text = format!("let f{name} = (v: {ty}, g: bool) => switch v {{\n");
        for _ in 0..=self.next(7) {
            // `...rest` in one side of an `|` only is an error of its own.
            let pattern = self.pattern(ty, 3).replace("...rest", "..._");
            let guard = if self.next(8) == 0 { " if g" } else { "" };
            text.push_str(&format!("| {pattern}{guard} => 0\n"));
        }
        text + "}\n"
    }
}

/// Two ways to decide whether a `switch` handles every case give the same
/// answer, for random ones.
#[test]
fn both_checks_of_exhaustive_switches_agree() {
    let (mut handled, mut missing) = (0, 0);
    for seed in 1..=60u64 {
        let mut patterns = Patterns(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        // As many as are reported.
        let text = (0..10).fold(SHAPES.to_string(), |text, i| text + &patterns.switch(i));
        let file = SourceFile::new("test.hex", &text);
        let parsed = parse(&file);
        assert!(parsed.diagnostics.is_empty(), "{text}");
        let mut res = resolve(&parsed.module);
        let checked = check(&parsed.module, &mut res);
        let line = |span: Span| text[..span.start as usize].matches('\n').count();
        let errors: Vec<_> = (res.diagnostics.iter().chain(&checked.diagnostics))
            .filter(|d| d.severity == hex_syntax::Severity::Error)
            .collect();
        for d in &errors {
            assert!(
                d.message.contains("does not handle every"),
                "{}",
                d.render(&file)
            );
        }
        let mut first: Vec<usize> = errors.iter().map(|d| line(d.primary.span)).collect();
        let second = recheck(&parsed.module, &res, &checked);
        for d in &second {
            assert!(d.primary.message.contains("no case here takes"), "{d:?}");
        }
        let mut second: Vec<usize> = second.iter().map(|d| line(d.primary.span)).collect();
        first.sort_unstable();
        second.sort_unstable();
        assert_eq!(first, second, "seed {seed}:\n{text}");
        missing += first.len();
        handled += 10 - first.len();
    }
    assert!(handled > 100 && missing > 100, "{handled} and {missing}");
}

#[test]
fn a_value_that_no_pattern_takes() {
    // Programs the first check refuses, and the second must too.
    let file = SourceFile::new(
        "test.hex",
        "type color = Red | Green | Blue
let first = (c: color) => {
  let Red = c
  1
}
let second = ((Some(n), _): (option<int>, int)) => n
let third = (xs: array<option<int>>) => {
  for Some(x) in xs { Console.log(x) }
}
let fourth = (r: result<int, color>) => try r catch {
| Red => 1
| Green if true => 2
| Green => 3
}
let fifth = (x: float, s: string) => switch (x, s) {
| (0.0, _) | (_, \"a\") => 1
| (-0.0, _) => 2
}
",
    );
    let module = parse(&file).module;
    let mut res = resolve(&module);
    let checked = check(&module, &mut res);
    let reports: Vec<_> = (recheck(&module, &res, &checked).iter())
        .map(|d| d.render(&file))
        .collect();
    insta::assert_snapshot!(reports.join("\n"));
}

#[test]
fn a_constructor_the_first_check_did_not_see() {
    let mut program = Program::new(
        "type color = Red | Green
let name = (c: color) => switch c {
| Red => \"red\"
| Green => \"green\"
}
",
    );
    let color = program.def_type("color");
    let DeclBody::Variant(ctors) = &mut program.checked.types.get_mut(&color).unwrap().body else {
        panic!("a variant");
    };
    let mut blue = ctors[0].clone();
    blue.name = "Blue".to_string();
    ctors.push(blue);
    let reports = program.reports();
    assert!(reports.contains("no case here takes `Blue`"), "{reports}");
}

const WRITTEN: &str = "type point = {x: int, y: int}
let first = (a: 'a, _: 'b): 'a => a
let same = (a: 'a, b: 'a): bool where 'a: Eq => a == b
let origin: point = {x: 0, y: 0}
";

/// `ty` with `to` in place of `var`.
fn put(ty: &mut Type, var: TyVar, to: &Type) {
    *ty = substitute(ty, &[(var, to.clone())].into());
}

#[test]
fn a_type_that_is_not_the_one_written() {
    assert_eq!(Program::new(WRITTEN).reports(), "");
    let mut reports = Vec::new();
    // `'a` is `int`, as if the body had decided it, and `'b` is `'a`.
    for to in [Type::con(TyCon::Int), Type::unit()] {
        let mut program = Program::new(WRITTEN);
        let id = program.def("first");
        let vars = program.checked.def_types[&id].vars.clone();
        let (var, to) = match to {
            Type::Con(TyCon::Int, _) => (vars[0], to),
            _ => (vars[1], Type::Var(vars[0])),
        };
        let scheme = program.checked.def_types.get_mut(&id).unwrap();
        scheme.vars.retain(|v| *v != var);
        put(&mut scheme.ty, var, &to);
        for scheme in program.checked.def_types.values_mut() {
            put(&mut scheme.ty, var, &to);
        }
        for ty in program.checked.expr_types.values_mut() {
            put(ty, var, &to);
        }
        reports.push(program.reports());
    }
    // A trait that no `where` tells the caller of.
    let mut program = Program::new(WRITTEN);
    let id = program.def("same");
    let scheme = program.checked.def_types.get_mut(&id).unwrap();
    scheme.bounds[0].1.insert(Trait::Hash);
    reports.push(program.reports());
    // Another type for `origin`, its value and its name.
    let mut program = Program::new(WRITTEN);
    let id = program.def("origin");
    program.checked.def_types.get_mut(&id).unwrap().ty = Type::bool();
    let value = program.span("{x: 0, y: 0}", 0);
    program.checked.expr_types.insert(value, Type::bool());
    reports.push(program.reports());
    insta::assert_snapshot!(reports.join("\n---\n"));
}

#[test]
fn a_generic_let_that_is_not_the_same_at_each_use() {
    // `-` and `${}` may run code of the program, and `n` may have changed.
    let text = "let keep = (x: 'a, n: int) => {
  let mut count = 0
  let less = (-n, x)
  let told = (`${n}`, x)
  let read = () => (count, x)
  let rec again = (k: int) => if k == count { x } else { again(k - 1) }
  let fine = () => {
    let mut own = 1
    own = 2
    (-1, `one`, own, x)
  }
  count = 1
  (less, told, read(), again(3), fine())
}
";
    assert_eq!(Program::new(text).reports(), "");
    for (name, says) in [
        ("less", "computed once"),
        ("told", "computed once"),
        ("read", "reads `count`, which may change"),
        ("again", "reads `count`, which may change"),
    ] {
        let mut program = Program::new(text);
        program.generalize(name);
        let reports = program.reports();
        assert!(reports.contains(says), "{name}: {reports}");
    }
    let mut program = Program::new(text);
    program.generalize("fine");
    let reports = program.reports();
    assert!(
        !reports.contains("computed once") && !reports.contains("may change"),
        "{reports}"
    );
}

const TIES: &str = "@deriving(Query.Table)
@name(\"users\")
type user = {@primary @autoIncrement id: int, name: string, @default(0) age: int, bio?: string}
@deriving(Sql)
type row = {a: int}
@deriving(Flag)
type options = {port?: int}
@deriving(Json, Http.Schema)
type note = {id: int}
@deriving(Http.Route)
type route =
  | @Http.Route.get(\"/notes/:id\") Note({id: int})
  | @Http.Route.post(\"/notes\") Add
@deriving(Http.Contract)
@routes(route)
type api = {note: note, add: note => result<note, string>}
let handlers: apiHandlers<string> = {
  note: (_, {id}) => Ok({id: id}),
  add: (_, n) => Ok(Ok(n)),
}
let app: Http.router<string> = Http.router()->Http.contract(handlers)
let answer = (req: Http.request, r: route): result<Http.response, string> =>
  Http.Contract.handle(handlers, req, r)
let client: apiClient = Http.client(\"http://localhost\")
let insert = users->Query.insert({name: \"ana\"})
let rows = (rs: Sql.resultSet): result<array<row>, Sql.sqlError> => rs->Sql.rows
let any = rs => Sql.rows(rs)
let parsed: result<options, Flag.flagError> = Flag.parse([])
";

#[test]
fn what_no_type_ties_together() {
    assert_eq!(Program::new(TIES).reports(), "");
    let int = || Type::con(TyCon::Int);
    // A field of the record a derive made, of another type.
    for (made, field, says) in [
        ("userInsert", "name", "`insert` is given"),
        (
            "apiHandlers",
            "add",
            "has not the functions its contract says",
        ),
        (
            "apiClient",
            "note",
            "has not the functions its contract says",
        ),
    ] {
        let mut program = Program::new(TIES);
        let id = program.def_type(made);
        let DeclBody::Record(fields) = &mut program.checked.types.get_mut(&id).unwrap().body else {
            panic!("a record");
        };
        fields.iter_mut().find(|f| f.name == field).unwrap().ty = int();
        let reports = program.reports();
        assert!(reports.contains(says), "{made}: {reports}");
    }
    // A column the database does not fill in, left out.
    let mut program = Program::new(TIES);
    let id = program.def_type("userInsert");
    let DeclBody::Record(fields) = &mut program.checked.types.get_mut(&id).unwrap().body else {
        panic!("a record");
    };
    fields
        .iter_mut()
        .find(|f| f.name == "name")
        .unwrap()
        .optional = true;
    assert!(program.reports().contains("`insert` is given"));
    // The errors of the handlers and of the router, one of them `int`.
    let mut program = Program::new(TIES);
    let handlers = program.def_type("apiHandlers");
    let id = program.def("handlers");
    let other = Type::Con(TyCon::Named(handlers), vec![int()]);
    program.checked.def_types.get_mut(&id).unwrap().ty = other.clone();
    for nth in [1, 2] {
        program
            .checked
            .expr_types
            .insert(program.span("handlers", nth), other.clone());
    }
    let reports = program.reports();
    assert!(reports.contains("`contract` is given") && reports.contains("`handle` is given"));
    // Types that no derive was written for.
    let mut program = Program::new(TIES);
    program.checked.sql.clear();
    program.checked.flags.clear();
    program.checked.clients.clear();
    insta::assert_snapshot!(program.reports());
}

#[test]
fn a_tie_that_nothing_checks() {
    // Refused by the first check now; it once took them, and an `int` ran
    // as a `string`.
    let text = TIES.to_string()
        + "let mount = Http.contract(_, handlers)
let serve = Http.contract
let put = Query.insert(users, _)
";
    let file = SourceFile::new("test.hex", text);
    let module = parse(&file).module;
    let mut res = resolve(&module);
    let checked = check(&module, &mut res);
    let reports = recheck(&module, &res, &checked);
    let untied = (reports.iter()).filter(|d| d.primary.message.contains("nothing ties"));
    assert_eq!(untied.count(), 3, "{reports:?}");
}

#[test]
fn an_iterable_for_the_type_itself_goes_first() {
    // An `opaque` alias is what it stands for here, so the first `impl` that
    // fits may be for the other: the element was an `int` for this look.
    let program = Program::new(
        r#"type box<'a> = Box('a)
opaque type t = string
impl Iterable<int> for box<t> = { let toArray = _ => [1, 2] }
impl Iterable<string> for box<string> = { let toArray = _ => ["one"] }
let each = (b: box<string>): int => {
  let mut n = 0
  for i in b { n = n + String.length(i) }
  n
}
"#,
    );
    assert_eq!(program.reports(), "");
}

#[test]
fn an_alias_and_what_it_stands_for_have_their_own_impls() {
    // This look saw through the alias to find an `impl`: that of `array`
    // for `list`, and that of `k` for `r`.
    let program = Program::new(
        r#"trait Size = { let size: self => int }
impl Size for array<'a> where 'a: Size = { let size = _ => 1 }
type r = {a: int}
opaque type list = array<r>
impl Size for list = { let size = _ => 305 }
opaque type k = r
impl Eq for k = { let equal = (_, _) => true }
let gen = (x: 'a): int where 'a: Size => Size.size(x)
let f = (x: list) => gen(x)
let g = (x: r, y: r) => x < y && hash([x]) == hash([y])
"#,
    );
    assert_eq!(program.reports(), "");
}

#[test]
fn a_type_variable_that_no_caller_can_choose_is_unit() {
    let program = Program::new(
        r#"let first = (a: 'a): 'a => Iter.fromArray([])->Iter.reduce(a, (p: 'a, q: 'b) => {
  let r: 'b = q
  let _ = (r, (z: 'c) => z)
  p
})
"#,
    );
    assert_eq!(program.reports(), "");
}
