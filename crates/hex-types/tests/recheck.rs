//! The second look at the types ([`hex_types::recheck`]): it finds nothing
//! in a program the checker got right, and it does find a type that was
//! written down wrong. Each test below writes one wrong on purpose, as a
//! mistake in the checker would.

use hex_syntax::ast::SourceModule;
use hex_syntax::{parse, SourceFile, Span};
use hex_types::recheck::recheck;
use hex_types::types::{collect_vars, DeclBody, TyCon, Type};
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
