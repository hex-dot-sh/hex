//! Compiling patterns to tests (T42), for `switch`, `let`, `let ... else`,
//! parameters and `for`.
//!
//! The cases become a decision tree, as in Maranget's "Compiling Pattern
//! Matching to Good Decision Trees" (2008): a matrix with a row per case
//! and a column per value still to test. Each step tests the first column
//! the first row needs, so a constructor tag or a field is read once per
//! path, however many cases look at it. A leaf binds the names of its case,
//! checks the guard, and leaves for the case's body; a failed guard goes on
//! with the rows below.
//!
//! The bodies are not part of the tree, which may reach one case from
//! several leaves (`A | B`, or a guard). Each is placed once, after a block
//! that the leaves leave with `exit`. The names of a case have one variable
//! each, which every leaf of the case assigns.

use std::collections::HashMap;

use hex_syntax::ast::{Expr, LiteralKind, Name, Pattern, PatternKind};
use hex_types::{DeclBody, DefId, TyCon, Type};

use super::{int_value, slots, Builder, Shape};
use crate::ir::{CmpOp, Const, Stmt, Ty, Value, VarId};

/// One case: a pattern and its guard.
pub(super) struct Case<'p> {
    pub pattern: &'p Pattern,
    pub guard: Option<&'p Expr>,
}

/// A cell of the matrix.
#[derive(Clone, Copy)]
enum Pat<'p> {
    /// Matches anything, binding nothing.
    Any,
    Ast(&'p Pattern),
    /// The field name of a punned record pattern, `{name}`, which binds it.
    Bind(&'p Name),
}

#[derive(Clone)]
struct Row<'p> {
    pats: Vec<Pat<'p>>,
    /// The names bound so far, with the variable each one is.
    binds: Vec<(&'p Name, VarId)>,
    case: usize,
}

/// A value still to test, and its type.
#[derive(Clone)]
struct Occ {
    var: VarId,
    ty: Type,
}

/// The labels the leaves leave for, and which of them some leaf reaches.
struct Exits<'p> {
    cases: &'p [Case<'p>],
    labels: Vec<u32>,
    reached: Vec<bool>,
    /// Where to go when no case matches; `None` when that cannot happen.
    fail: Option<u32>,
    fail_reached: bool,
    /// Where the shapes told by the tests start in [`Builder::shapes`].
    first_shape: usize,
    /// For each case, the shapes every leaf reaching it knows, which its
    /// body starts by telling again (T84).
    shapes: Vec<Option<Vec<Shape>>>,
}

/// A literal's value, to tell whether two patterns test the same thing.
/// Floats compare as in `==` (SameValueZero, §2): `-0.0` is `0.0`.
#[derive(Clone, Debug, PartialEq)]
enum Lit {
    Int(i128),
    Float(u64),
    Str(String),
    Char(char),
    Bool(bool),
}

impl Builder<'_, '_> {
    /// Matches `value`, of type `ty`, against `cases` in order. `body(i)`
    /// emits what follows a match of case `i`, with its names bound; it is
    /// called once, and only if the case can match. `fail` emits what
    /// happens when no case matches, or is `None` when type checking showed
    /// that one always does.
    pub(super) fn match_cases(
        &mut self,
        value: VarId,
        ty: &Type,
        cases: &[Case],
        body: &mut dyn FnMut(&mut Self, usize),
        fail: Option<&mut dyn FnMut(&mut Self)>,
    ) {
        let mut exits = Exits {
            cases,
            labels: cases.iter().map(|_| self.label()).collect(),
            reached: vec![false; cases.len()],
            fail: fail.is_some().then(|| self.label()),
            fail_reached: false,
            first_shape: self.shapes.len(),
            shapes: vec![None; cases.len()],
        };
        let rows = cases
            .iter()
            .enumerate()
            .map(|(case, c)| Row {
                pats: vec![Pat::Ast(c.pattern)],
                binds: Vec::new(),
                case,
            })
            .collect();
        let occ = Occ {
            var: value,
            ty: ty.clone(),
        };
        let (mut code, _) = self.nested(|s| s.compile(vec![occ], rows, &mut exits));

        // Each body after the block its leaves leave; the failure first,
        // so that the last case's body can run on past the end.
        let done = self.label();
        let mut targets: Vec<(u32, bool, Option<usize>)> = Vec::new();
        if let Some(label) = exits.fail {
            targets.push((label, exits.fail_reached, None));
        }
        for (i, label) in exits.labels.iter().enumerate() {
            targets.push((*label, exits.reached[i], Some(i)));
        }
        let mut fail = fail;
        let mut falls = false;
        let last = targets.iter().rposition(|(_, reached, _)| *reached);
        for (index, (label, reached, case)) in targets.into_iter().enumerate() {
            code = wrap(label, code);
            if !reached {
                continue;
            }
            let mut left = false;
            let (then, _) = self.nested(|s| {
                match case {
                    Some(i) => {
                        for shape in exits.shapes[i].take().unwrap_or_default() {
                            s.tell_shape(shape);
                        }
                        body(s, i)
                    }
                    None => (fail.as_mut().expect("a failure label"))(s),
                }
                left = s.dead;
                if Some(index) != last && !s.dead {
                    s.leave(Stmt::Exit(done));
                }
            });
            falls |= !left;
            code.extend(then);
        }
        for stmt in wrap(done, code) {
            self.push(stmt);
        }
        self.dead = self.dead || !falls;
    }

    /// Emits the tests that pick the first row matching the values `occs`.
    fn compile<'p>(&mut self, occs: Vec<Occ>, rows: Vec<Row<'p>>, exits: &mut Exits<'p>) {
        let rows: Vec<Row> = rows
            .into_iter()
            .flat_map(|row| self.clean(row, &occs))
            .collect();
        let Some(first) = rows.first() else {
            match exits.fail {
                Some(label) => {
                    exits.fail_reached = true;
                    self.leave(Stmt::Exit(label));
                }
                None => {
                    self.leave(Stmt::Unreachable);
                }
            }
            return;
        };
        let Some(column) = first.pats.iter().position(|p| !matches!(p, Pat::Any)) else {
            return self.leaf(occs, rows, exits);
        };
        let Pat::Ast(head) = first.pats[column] else {
            unreachable!("cleaned rows hold only `Any` and patterns that test")
        };
        match &head.kind {
            PatternKind::Constructor { .. } => self.constructors(occs, rows, column, exits),
            PatternKind::Tuple(_) | PatternKind::Record(_) => {
                self.product(occs, rows, column, exits)
            }
            PatternKind::Literal(_) | PatternKind::Range { .. } => {
                self.literal(occs, rows, column, head, exits)
            }
            PatternKind::Array { .. } => self.array_pattern(occs, rows, column, head, exits),
            _ => unreachable!("cleaned rows hold only `Any` and patterns that test"),
        }
    }

    /// The row with its names bound and its or-patterns split into rows of
    /// their own, until each cell is `Any` or a pattern that tests.
    fn clean<'p>(&mut self, mut row: Row<'p>, occs: &[Occ]) -> Vec<Row<'p>> {
        for (column, occ) in occs.iter().enumerate() {
            loop {
                let pattern = match row.pats[column] {
                    Pat::Any => break,
                    Pat::Bind(name) => {
                        row.binds.push((name, occ.var));
                        row.pats[column] = Pat::Any;
                        break;
                    }
                    Pat::Ast(pattern) => pattern,
                };
                match &pattern.kind {
                    PatternKind::Wildcard | PatternKind::Unit => row.pats[column] = Pat::Any,
                    PatternKind::Var(name) => row.pats[column] = Pat::Bind(name),
                    PatternKind::As { pattern, name } => {
                        row.binds.push((name, occ.var));
                        row.pats[column] = Pat::Ast(pattern);
                    }
                    PatternKind::Or(alternatives) => {
                        return alternatives
                            .iter()
                            .flat_map(|alternative| {
                                let mut split = row.clone();
                                split.pats[column] = Pat::Ast(alternative);
                                self.clean(split, occs)
                            })
                            .collect();
                    }
                    _ => break,
                }
            }
        }
        vec![row]
    }

    /// The first row matches: bind its names, then check its guard.
    fn leaf<'p>(&mut self, occs: Vec<Occ>, mut rows: Vec<Row<'p>>, exits: &mut Exits<'p>) {
        let row = rows.remove(0);
        for (name, var) in &row.binds {
            let Some(&id) = self.cx.res.bindings.get(&name.span) else {
                continue;
            };
            let named = match self.locals.get(&id) {
                Some(named) => *named,
                None => {
                    let named = self.var(self.vars[var.0 as usize]);
                    self.locals.insert(id, named);
                    named
                }
            };
            self.push(Stmt::Assign(named, *var));
        }
        exits.reached[row.case] = true;
        // A guard runs code between the tests and the body, which could
        // change what they tested.
        let mut known: Vec<Shape> = Vec::new();
        if exits.cases[row.case].guard.is_none() {
            for shape in &self.shapes[exits.first_shape..] {
                if !known.iter().any(|k| k.0 == shape.0) {
                    known.push(shape.clone());
                }
            }
        }
        let shapes = &mut exits.shapes[row.case];
        *shapes = Some(match shapes.take() {
            None => known,
            Some(before) => before.into_iter().filter(|s| known.contains(s)).collect(),
        });
        let label = exits.labels[row.case];
        match exits.cases[row.case].guard {
            None => {
                self.leave(Stmt::Exit(label));
            }
            Some(guard) => {
                let cond = self.expr(guard);
                let (then, _) = self.nested(|s| {
                    s.leave(Stmt::Exit(label));
                });
                let (else_, _) = self.nested(|s| s.compile(occs, rows, exits));
                self.push(Stmt::If { cond, then, else_ });
                self.dead = true;
            }
        }
    }

    /// A tuple or record in `column`: its parts become columns of their own.
    fn product<'p>(
        &mut self,
        occs: Vec<Occ>,
        rows: Vec<Row<'p>>,
        column: usize,
        exits: &mut Exits<'p>,
    ) {
        let occ = occs[column].clone();
        let ty = self.cx.unfold(&occ.ty);
        // The parts: every element of a tuple, or the fields some row names.
        let mut names: Vec<&str> = Vec::new();
        for row in &rows {
            if let Pat::Ast(Pattern {
                kind: PatternKind::Record(fields),
                ..
            }) = row.pats[column]
            {
                for field in fields {
                    if !names.contains(&field.name.text.as_str()) {
                        names.push(&field.name.text);
                    }
                }
            }
        }
        let parts: Vec<(Option<u32>, Ty, Type)> = match &ty {
            Type::Tuple(types) => {
                let storage: Vec<Ty> = types.iter().map(|t| self.cx.ty(t, occ_span())).collect();
                slots(&storage)
                    .into_iter()
                    .zip(storage)
                    .zip(types.iter().cloned())
                    .map(|((slot, storage), ty)| (slot, storage, ty))
                    .collect()
            }
            _ => names
                .iter()
                .filter_map(|name| self.field_of(&ty, name, occ_span()))
                .collect(),
        };
        // Every field, for releasing the value without its drop function.
        let full = match &ty {
            Type::Tuple(types) => Some(types.iter().map(|t| self.cx.ty(t, occ_span())).collect()),
            _ => self.record_storage(&ty, occ_span()),
        };
        let sub = |pat: Pat<'p>, part: usize| -> Pat<'p> {
            match pat {
                Pat::Ast(Pattern {
                    kind: PatternKind::Tuple(elements),
                    ..
                }) => Pat::Ast(&elements[part]),
                Pat::Ast(Pattern {
                    kind: PatternKind::Record(fields),
                    ..
                }) => match fields.iter().find(|f| f.name.text == names[part]) {
                    Some(field) => match &field.pattern {
                        Some(pattern) => Pat::Ast(pattern),
                        None => Pat::Bind(&field.name),
                    },
                    None => Pat::Any,
                },
                _ => Pat::Any,
            }
        };
        self.expand(
            occs,
            rows,
            column,
            parts.len(),
            &sub,
            |s, part| {
                let (slot, storage, ty) = parts[part].clone();
                if let Some(full) = &full {
                    s.shape(occ.var, full);
                }
                Occ {
                    var: s.field(occ.var, slot, storage),
                    ty,
                }
            },
            exits,
        );
    }

    /// Replaces `column` with `arity` columns: the rows' parts `sub(pat,
    /// i)`, and the values `part(i)`, read only for the columns some row
    /// tests.
    #[allow(clippy::too_many_arguments)]
    fn expand<'p>(
        &mut self,
        occs: Vec<Occ>,
        rows: Vec<Row<'p>>,
        column: usize,
        arity: usize,
        sub: &dyn Fn(Pat<'p>, usize) -> Pat<'p>,
        mut part: impl FnMut(&mut Self, usize) -> Occ,
        exits: &mut Exits<'p>,
    ) {
        let needed: Vec<usize> = (0..arity)
            .filter(|i| rows.iter().any(|row| tests(sub(row.pats[column], *i))))
            .collect();
        let mut new_occs = occs[..column].to_vec();
        new_occs.extend(needed.iter().map(|i| part(self, *i)));
        new_occs.extend(occs[column + 1..].iter().cloned());
        let rows = rows
            .into_iter()
            .map(|mut row| {
                let pat = row.pats[column];
                let parts = needed.iter().map(|i| sub(pat, *i));
                row.pats.splice(column..=column, parts);
                row
            })
            .collect();
        self.compile(new_occs, rows, exits);
    }

    /// Constructors in `column`: a test of the tag for each constructor the
    /// rows name, in order; the rows of the others go on together.
    fn constructors<'p>(
        &mut self,
        occs: Vec<Occ>,
        rows: Vec<Row<'p>>,
        column: usize,
        exits: &mut Exits<'p>,
    ) {
        let occ = occs[column].clone();
        let ctor_of = |s: &Self, pat: Pat| match pat {
            Pat::Ast(Pattern {
                kind: PatternKind::Constructor { path, .. },
                ..
            }) => s.cx.res.uses.get(&path.last().span).copied(),
            _ => None,
        };
        let mut named: Vec<DefId> = Vec::new();
        for row in &rows {
            if let Some(ctor) = ctor_of(self, row.pats[column]) {
                if !named.contains(&ctor) && self.cx.is_possible(ctor) {
                    named.push(ctor);
                }
            }
        }
        let all = self.cx.possible_constructors(&occ.ty);
        let complete = all.iter().all(|c| named.contains(c));
        let tag = self.tag_of(occ.var, &occ.ty, occ_span());
        self.constructor_chain(&occs, &rows, column, &named, complete, tag, exits);
    }

    /// The test for `named[0]`, else the tests for the rest.
    #[allow(clippy::too_many_arguments)]
    fn constructor_chain<'p>(
        &mut self,
        occs: &[Occ],
        rows: &[Row<'p>],
        column: usize,
        named: &[DefId],
        complete: bool,
        tag: VarId,
        exits: &mut Exits<'p>,
    ) {
        let Some((&ctor, rest)) = named.split_first() else {
            // The constructors no row names.
            let rows = rows
                .iter()
                .filter(|row| matches!(row.pats[column], Pat::Any))
                .cloned()
                .collect();
            return self.compile(occs.to_vec(), rows, exits);
        };
        if rest.is_empty() && complete {
            return self.specialize(occs, rows, column, ctor, exits);
        }
        let wanted = self.cx.tags.get(&ctor).copied().unwrap_or(0);
        let i32_ = Ty::Int {
            bits: 32,
            signed: true,
        };
        let wanted = self.let_(i32_, Value::Const(Const::Int(i128::from(wanted))));
        let cond = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, wanted));
        let (then, _) = self.nested(|s| s.specialize(occs, rows, column, ctor, exits));
        let (else_, _) =
            self.nested(|s| s.constructor_chain(occs, rows, column, rest, complete, tag, exits));
        self.push(Stmt::If { cond, then, else_ });
        self.dead = true;
    }

    /// The rows that can match when the value in `column` was built by
    /// `ctor`, with its payload in place of the column.
    fn specialize<'p>(
        &mut self,
        occs: &[Occ],
        rows: &[Row<'p>],
        column: usize,
        ctor: DefId,
        exits: &mut Exits<'p>,
    ) {
        let occ = occs[column].clone();
        let types = self.payload_types(ctor, &occ.ty);
        let inline = self.cx.checked.types.contains_key(&ctor);
        let rows: Vec<Row> = rows
            .iter()
            .filter(|row| match row.pats[column] {
                Pat::Ast(Pattern {
                    kind: PatternKind::Constructor { path, .. },
                    ..
                }) => self.cx.res.uses.get(&path.last().span) == Some(&ctor),
                _ => true,
            })
            .cloned()
            .collect();
        let sub = |pat: Pat<'p>, i: usize| match pat {
            Pat::Ast(Pattern {
                kind:
                    PatternKind::Constructor {
                        args: Some(args), ..
                    },
                ..
            }) => args.get(i).map_or(Pat::Any, Pat::Ast),
            _ => Pat::Any,
        };
        let storage: Vec<Ty> = types.iter().map(|t| self.cx.ty(t, occ_span())).collect();
        let slots = slots(&storage);
        self.expand(
            occs.to_vec(),
            rows,
            column,
            types.len(),
            &sub,
            |s, i| {
                // An inline record is the variant's object itself, and
                // the `Some` of an `option` of objects what it holds.
                let var = if inline {
                    occ.var
                } else if s.cx.bare_none(&occ.ty, occ_span()).is_some() {
                    s.payload_of(occ.var, &occ.ty, storage[i], occ_span())
                } else {
                    s.shape(occ.var, &storage);
                    s.field(occ.var, slots[i], storage[i])
                };
                Occ {
                    var,
                    ty: types[i].clone(),
                }
            },
            exits,
        );
    }

    /// A literal or range in `column`, as in the first row: the rows that
    /// can still match when the value passes the test, and when it fails.
    fn literal<'p>(
        &mut self,
        occs: Vec<Occ>,
        rows: Vec<Row<'p>>,
        column: usize,
        head: &'p Pattern,
        exits: &mut Exits<'p>,
    ) {
        let occ = occs[column].clone();
        let cond = self.test(occ.var, head);
        let same = |pat: Pat| match pat {
            Pat::Ast(p) => pattern_key(p) == pattern_key(head),
            _ => false,
        };
        // Two different values never both equal the value.
        let other_value = |pat: Pat| match (pat, &head.kind) {
            (Pat::Ast(p), PatternKind::Literal(_)) => {
                matches!(p.kind, PatternKind::Literal(_)) && !same(pat)
            }
            _ => false,
        };
        let mut then_rows = Vec::new();
        let mut else_rows = Vec::new();
        for row in rows {
            let pat = row.pats[column];
            if same(pat) {
                let mut passed = row;
                passed.pats[column] = Pat::Any;
                then_rows.push(passed);
            } else {
                if !other_value(pat) {
                    then_rows.push(row.clone());
                }
                else_rows.push(row);
            }
        }
        let (then, _) = self.nested(|s| s.compile(occs.clone(), then_rows, exits));
        let (else_, _) = self.nested(|s| s.compile(occs, else_rows, exits));
        self.push(Stmt::If { cond, then, else_ });
        self.dead = true;
    }

    /// An array pattern in `column`, as in the first row: a test of the
    /// length, `len == n` or, with a rest, `len >= n`. When it passes, the
    /// elements, and the rest as a slice, become columns of their own; the
    /// array stays too, for the rows with other array patterns that may
    /// still match. When it fails, the rows that need it to pass go.
    fn array_pattern<'p>(
        &mut self,
        occs: Vec<Occ>,
        rows: Vec<Row<'p>>,
        column: usize,
        head: &'p Pattern,
        exits: &mut Exits<'p>,
    ) {
        let occ = occs[column].clone();
        let (count, rest) = array_shape(Pat::Ast(head)).expect("an array pattern");
        let element = self.cx.element_type(&occ.ty).unwrap_or(Type::Error);
        let stored = self.cx.ty(&element, head.span);
        let i64_ = Ty::Int {
            bits: 64,
            signed: true,
        };
        let len = self.let_(i64_, Value::Length(occ.var));
        let wanted = self.let_(i64_, Value::Const(Const::Int(count as i128)));
        let op = if rest { CmpOp::Ge } else { CmpOp::Eq };
        let cond = self.let_(Ty::Bool, Value::Compare(op, len, wanted));

        // Whether a row with `shape` can match when the test passes, and
        // when it fails.
        let when_passed = |shape: (usize, bool)| match (rest, shape) {
            (false, (n, false)) => n == count,
            (false, (n, true)) => n <= count,
            (true, (n, false)) => n >= count,
            (true, (_, true)) => true,
        };
        let when_failed = |shape: (usize, bool)| match (rest, shape) {
            (false, (n, false)) => n != count,
            (false, (_, true)) => true,
            (true, (n, _)) => n < count,
        };
        let mut then_rows = Vec::new();
        let mut else_rows = Vec::new();
        for row in rows {
            match array_shape(row.pats[column]) {
                None => {
                    then_rows.push(row.clone());
                    else_rows.push(row);
                }
                Some(shape) => {
                    if when_passed(shape) {
                        then_rows.push(row.clone());
                    }
                    if when_failed(shape) {
                        else_rows.push(row);
                    }
                }
            }
        }

        // Part 0 is the array itself, then the elements, then the rest.
        let same = |pat: Pat| array_shape(pat) == Some((count, rest));
        let sub = |pat: Pat<'p>, part: usize| -> Pat<'p> {
            let Pat::Ast(Pattern {
                kind: PatternKind::Array { elements, rest },
                ..
            }) = pat
            else {
                return Pat::Any;
            };
            if !same(pat) {
                return if part == 0 { pat } else { Pat::Any };
            }
            match (part, rest) {
                (0, _) => Pat::Any,
                (i, _) if i <= elements.len() => Pat::Ast(&elements[i - 1]),
                (_, Some(rest)) => Pat::Ast(rest),
                _ => Pat::Any,
            }
        };
        let arity = 1 + count + usize::from(rest);
        let (then, _) = self.nested(|s| {
            s.expand(
                occs.clone(),
                then_rows,
                column,
                arity,
                &sub,
                |s, part| match part {
                    0 => occ.clone(),
                    i if i <= count => {
                        let index = s.let_(i64_, Value::Const(Const::Int(i as i128 - 1)));
                        Occ {
                            var: s.let_(stored, Value::Element(occ.var, index)),
                            ty: element.clone(),
                        }
                    }
                    _ => {
                        let start = s.let_(i64_, Value::Const(Const::Int(count as i128)));
                        Occ {
                            var: s.let_(
                                Ty::Obj,
                                Value::Runtime("hex_array_slice", vec![occ.var, start]),
                            ),
                            ty: occ.ty.clone(),
                        }
                    }
                },
                exits,
            )
        });
        let (else_, _) = self.nested(|s| s.compile(occs, else_rows, exits));
        self.push(Stmt::If { cond, then, else_ });
        self.dead = true;
    }

    /// Whether `value` matches the literal or range `pattern`, as a `bool`.
    fn test(&mut self, value: VarId, pattern: &Pattern) -> VarId {
        let ty = self.vars[value.0 as usize];
        match &pattern.kind {
            PatternKind::Literal(literal) => {
                let constant = self.literal_value(&literal.kind, ty);
                match literal.kind {
                    LiteralKind::String(_) => self.let_(
                        Ty::Bool,
                        Value::Runtime("hex_string_eq", vec![value, constant]),
                    ),
                    _ => self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, value, constant)),
                }
            }
            PatternKind::Range { start, end } => {
                let low = self.literal_value(&start.kind, ty);
                let high = self.literal_value(&end.kind, ty);
                let above = self.let_(Ty::Bool, Value::Compare(CmpOp::Ge, value, low));
                let result = self.var(Ty::Bool);
                let (then, _) = self.nested(|s| {
                    let below = s.let_(Ty::Bool, Value::Compare(CmpOp::Le, value, high));
                    s.push(Stmt::Assign(result, below));
                });
                let (else_, _) = self.nested(|s| {
                    let no = s.let_(Ty::Bool, Value::Const(Const::Bool(false)));
                    s.push(Stmt::Assign(result, no));
                });
                self.push(Stmt::If {
                    cond: above,
                    then,
                    else_,
                });
                result
            }
            _ => unreachable!("only literals and ranges are tested this way"),
        }
    }

    fn literal_value(&mut self, literal: &LiteralKind, ty: Ty) -> VarId {
        let value = match literal {
            LiteralKind::Int {
                negative, digits, ..
            } => {
                let n = int_value(digits);
                Const::Int(if *negative { n.wrapping_neg() } else { n })
            }
            LiteralKind::Float {
                negative, digits, ..
            } => {
                let x: f64 = digits.replace('_', "").parse().unwrap_or(f64::NAN);
                Const::Float(if *negative { -x } else { x })
            }
            LiteralKind::String(text) => {
                let id = self.cx.string(text);
                return self.let_(Ty::Obj, Value::Const(Const::Str(id)));
            }
            LiteralKind::Char(c) => Const::Char(*c),
            LiteralKind::Bool(b) => Const::Bool(*b),
        };
        self.let_(ty, Value::Const(value))
    }

    /// The type of each payload value of constructor `ctor`, for a value
    /// of type `ty`.
    pub(super) fn payload_types(&mut self, ctor: DefId, ty: &Type) -> Vec<Type> {
        let scheme = self.cx.checked.def_types[&ctor].clone();
        let Type::Fun(params, ret) = &scheme.ty else {
            return Vec::new();
        };
        let mut subst = HashMap::new();
        super::bind(ret, &self.cx.unfold(ty), &mut subst);
        params
            .iter()
            .map(|p| hex_types::types::substitute(&p.ty, &subst))
            .collect()
    }

    pub(super) fn label(&mut self) -> u32 {
        self.labels += 1;
        self.labels - 1
    }
}

impl super::Lowerer<'_> {
    /// Every constructor of the variant type `ty`, in order, for code that
    /// may build any of them, as a reader of JSON does ([`super::unbuilt`]).
    pub(super) fn constructors(&self, ty: &Type) -> Vec<DefId> {
        let all = self.declared_constructors(ty);
        self.built.borrow_mut().extend(&all);
        all
    }

    /// Those of [`Self::constructors`] that a value of `ty` can have, for
    /// code that only looks at one.
    pub(super) fn possible_constructors(&self, ty: &Type) -> Vec<DefId> {
        let mut all = self.declared_constructors(ty);
        all.retain(|ctor| self.is_possible(*ctor));
        all
    }

    fn declared_constructors(&self, ty: &Type) -> Vec<DefId> {
        match self.unfold(ty) {
            Type::Con(TyCon::Option, _) => self.prelude_ctors(&["None", "Some"]),
            Type::Con(TyCon::Result, _) => self.prelude_ctors(&["Ok", "Error"]),
            Type::Con(TyCon::Named(id), _) => match self.checked.types.get(&id) {
                Some(hex_types::TypeDecl {
                    body: DeclBody::Variant(ctors),
                    ..
                }) => ctors.iter().map(|c| c.id).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn prelude_ctors(&self, names: &[&str]) -> Vec<DefId> {
        names
            .iter()
            .filter_map(|name| {
                self.res
                    .defs
                    .iter()
                    .position(|d| d.span.is_none() && d.name == *name)
                    .map(|i| DefId(i as u32))
            })
            .collect()
    }
}

/// Whether a cell needs its value: `_` and `()` do not.
fn tests(pat: Pat) -> bool {
    match pat {
        Pat::Any => false,
        Pat::Ast(p) => !matches!(p.kind, PatternKind::Wildcard | PatternKind::Unit),
        Pat::Bind(_) => true,
    }
}

/// The number of elements an array pattern lists, and whether it has a
/// rest; `None` for any other cell.
fn array_shape(pat: Pat) -> Option<(usize, bool)> {
    match pat {
        Pat::Ast(Pattern {
            kind: PatternKind::Array { elements, rest },
            ..
        }) => Some((elements.len(), rest.is_some())),
        _ => None,
    }
}

/// What a literal or range pattern tests, to compare two of them.
fn pattern_key(pattern: &Pattern) -> Option<(Lit, Option<Lit>)> {
    match &pattern.kind {
        PatternKind::Literal(literal) => Some((lit(&literal.kind), None)),
        PatternKind::Range { start, end } => Some((lit(&start.kind), Some(lit(&end.kind)))),
        _ => None,
    }
}

fn lit(literal: &LiteralKind) -> Lit {
    match literal {
        LiteralKind::Int {
            negative, digits, ..
        } => {
            let n = int_value(digits);
            Lit::Int(if *negative { n.wrapping_neg() } else { n })
        }
        LiteralKind::Float {
            negative, digits, ..
        } => {
            let x: f64 = digits.replace('_', "").parse().unwrap_or(f64::NAN);
            let x = if *negative { -x } else { x };
            // `-0.0` matches what `0.0` matches.
            Lit::Float(if x == 0.0 { 0 } else { x.to_bits() })
        }
        LiteralKind::String(text) => Lit::Str(text.clone()),
        LiteralKind::Char(c) => Lit::Char(*c),
        LiteralKind::Bool(b) => Lit::Bool(*b),
    }
}

/// Where a part of a value is, for the internal error a type that is not
/// concrete reports; there is no better place than the file's start.
fn occ_span() -> hex_syntax::Span {
    hex_syntax::Span::empty(0)
}

/// `body` in a block labeled `label`, or as it is when nothing leaves the
/// block early. An `exit` at the very end of the block goes nowhere new.
fn wrap(label: u32, mut body: Vec<Stmt>) -> Vec<Stmt> {
    strip_final_exit(&mut body, label);
    if exits_to(&body, label) {
        vec![Stmt::Block { label, body }]
    } else {
        body
    }
}

/// Removes `exit label` where it is the last thing to run in `stmts`.
fn strip_final_exit(stmts: &mut Vec<Stmt>, label: u32) {
    match stmts.last_mut() {
        Some(Stmt::Exit(l)) if *l == label => {
            stmts.pop();
        }
        Some(Stmt::If { then, else_, .. }) => {
            strip_final_exit(then, label);
            strip_final_exit(else_, label);
        }
        Some(Stmt::Block { body, .. }) => strip_final_exit(body, label),
        _ => {}
    }
}

fn exits_to(stmts: &[Stmt], label: u32) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Exit(l) => *l == label,
        Stmt::If { then, else_, .. } => exits_to(then, label) || exits_to(else_, label),
        Stmt::Loop { body, step, .. } => exits_to(body, label) || exits_to(step, label),
        Stmt::Block { body, .. } => exits_to(body, label),
        _ => false,
    })
}
