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
//!
//! A case that says nothing about a test, or a range that overlaps another,
//! goes to both sides of the test, so a tree can be exponential in its
//! cases. After [`TESTS`] tests it stops, and where it is not done it goes
//! to code that tries the cases left one after the other, which is there
//! once, however many places of the tree need it.

use std::collections::HashMap;

use hex_syntax::ast::{Expr, LiteralKind, Name, Pattern, PatternKind};
use hex_syntax::{FloatSuffix, IntSuffix};
use hex_types::{DeclBody, DefId, TyCon, Type};

use super::arrays::I64;
use super::{int_value, slots, Builder, Shape};
use crate::ir::{CmpOp, Const, Stmt, Ty, Value, VarId};

/// How many tests a decision tree has at most, and one for each case more.
const TESTS: usize = 1_000;

/// How many rows the or-patterns of one case may give at once.
const ROWS: usize = 64;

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
    /// The variable each name of a case has, which the leaves assign.
    named: Vec<(usize, DefId, VarId)>,
    /// How many tests the tree may still have.
    tests: usize,
    /// For each case, the label of the code that tries it and those after
    /// it one after the other, if the tree goes there.
    in_turn: Vec<Option<u32>>,
}

/// What a tuple or record is made of, as far as patterns look at it.
struct Product<'p> {
    /// The names of the fields; none for a tuple.
    names: Vec<&'p str>,
    /// Each part's slot, storage and type.
    parts: Vec<(Option<u32>, Ty, Type)>,
    /// The tag, and how every field is stored, for releasing the value
    /// without its drop function.
    full: Option<(u32, Vec<Ty>)>,
}

impl<'p> Product<'p> {
    /// The pattern for the part `i` in the tuple or record pattern `pat`.
    fn pat(&self, pat: Pat<'p>, i: usize) -> Pat<'p> {
        match pat {
            Pat::Ast(Pattern {
                kind: PatternKind::Tuple(elements),
                ..
            }) => Pat::Ast(&elements[i]),
            Pat::Ast(Pattern {
                kind: PatternKind::Record(fields),
                ..
            }) => match fields.iter().find(|f| f.name.text == self.names[i]) {
                Some(field) => match &field.pattern {
                    Some(pattern) => Pat::Ast(pattern),
                    None => Pat::Bind(&field.name),
                },
                None => Pat::Any,
            },
            _ => Pat::Any,
        }
    }
}

/// What a constructor holds.
struct Payload {
    tag: u32,
    /// It is the inline record of the constructor.
    inline: bool,
    slots: Vec<Option<u32>>,
    types: Vec<Type>,
    storage: Vec<Ty>,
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
            named: Vec::new(),
            tests: TESTS + cases.len(),
            in_turn: vec![None; cases.len()],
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
        let (mut code, _) = self.nested(|s| s.compile(vec![occ.clone()], rows, &mut exits));
        let mut goes_on = false;
        for case in 0..cases.len() {
            if let Some(label) = exits.in_turn[case] {
                code = wrap(label, code);
                goes_on = true;
            }
            if goes_on {
                let (tried, dead) = self.nested(|s| s.in_turn(&occ, case, &mut exits));
                code.extend(tried);
                goes_on = !dead;
            }
        }
        if goes_on {
            code.extend(self.nested(|s| s.no_case(&mut exits)).0);
        }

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
                        // A closure changes these, so they live in a box.
                        for (case, id, var) in &exits.named {
                            if *case == i && s.cx.boxed.contains(id) {
                                s.bind_local(*id, *var);
                            }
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
        exits.tests = exits.tests.saturating_sub(1);
        if exits.tests == 0 || rows.iter().any(|row| split_into(row) > ROWS) {
            let Some(row) = rows.first() else {
                return self.no_case(exits);
            };
            // The cases above this one did not match, or their guards said
            // no, so none of them is tried again.
            let label = *exits.in_turn[row.case].get_or_insert_with(|| self.label());
            self.leave(Stmt::Exit(label));
            return;
        }
        let rows: Vec<Row> = rows
            .into_iter()
            .flat_map(|row| self.clean(row, &occs))
            .collect();
        let Some(first) = rows.first() else {
            return self.no_case(exits);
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

    /// No case matches.
    fn no_case(&mut self, exits: &mut Exits) {
        match exits.fail {
            Some(label) => {
                exits.fail_reached = true;
                self.leave(Stmt::Exit(label));
            }
            None => {
                self.leave(Stmt::Unreachable);
            }
        }
    }

    /// Emits the tests of the case `case` for the whole value `occ`: leaves
    /// for its body when it matches, and goes on when it does not.
    fn in_turn(&mut self, occ: &Occ, case: usize, exits: &mut Exits) {
        let next = self.label();
        let (code, _) = self.nested(|s| {
            let pattern = Pat::Ast(exits.cases[case].pattern);
            s.match_part(pattern, occ, case, next, exits);
            s.matched(case, exits, |s, _| {
                s.leave(Stmt::Exit(next));
            });
        });
        let always = !exits_to(&code, next);
        for stmt in wrap(next, code) {
            self.push(stmt);
        }
        self.dead = always;
    }

    /// Emits the tests of `pat` for the value `occ`, and binds its names:
    /// goes on when it matches, and leaves for `next` when not.
    fn match_part<'p>(
        &mut self,
        pat: Pat<'p>,
        occ: &Occ,
        case: usize,
        next: u32,
        exits: &mut Exits<'p>,
    ) {
        let pattern = match pat {
            Pat::Any => return,
            Pat::Bind(name) => return self.name(name, occ.var, case, exits),
            Pat::Ast(pattern) => pattern,
        };
        match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Unit => {}
            PatternKind::Var(name) => self.name(name, occ.var, case, exits),
            PatternKind::As { pattern, name } => {
                self.name(name, occ.var, case, exits);
                self.match_part(Pat::Ast(pattern), occ, case, next, exits);
            }
            PatternKind::Or(alternatives) => {
                let done = self.label();
                let Some((last, others)) = alternatives.split_last() else {
                    return;
                };
                let (code, _) = self.nested(|s| {
                    for alternative in others {
                        let other = s.label();
                        let (code, _) = s.nested(|s| {
                            s.match_part(Pat::Ast(alternative), occ, case, other, exits);
                            s.leave(Stmt::Exit(done));
                        });
                        for stmt in wrap(other, code) {
                            s.push(stmt);
                        }
                    }
                    s.match_part(Pat::Ast(last), occ, case, next, exits);
                });
                for stmt in wrap(done, code) {
                    self.push(stmt);
                }
            }
            PatternKind::Constructor { path, .. } => {
                let Some(&ctor) = self.cx.res.uses.get(&path.last().span) else {
                    return;
                };
                let tag = self.tag_of(occ.var, &occ.ty, occ_span());
                if self.cx.constructors(&occ.ty).len() > 1 {
                    let cond = self.is_tag(tag, ctor);
                    self.or_leave(cond, next);
                }
                let payload = self.payload(ctor, occ);
                for (i, _) in payload.types.iter().enumerate() {
                    let sub = payload_pat(pat, i);
                    if tests(sub) {
                        let part = self.payload_part(&payload, occ, i);
                        self.match_part(sub, &part, case, next, exits);
                    }
                }
            }
            PatternKind::Tuple(_) | PatternKind::Record(_) => {
                let product = self.parts_of(occ, &[pat]);
                for (i, _) in product.parts.iter().enumerate() {
                    let sub = product.pat(pat, i);
                    if tests(sub) {
                        let part = self.product_part(&product, occ, i);
                        self.match_part(sub, &part, case, next, exits);
                    }
                }
            }
            PatternKind::Literal(_) | PatternKind::Range { .. } => {
                let cond = self.test(occ.var, pattern);
                self.or_leave(cond, next);
            }
            PatternKind::Array { elements, rest } => {
                let cond = self.has_length(occ, elements.len(), rest.is_some());
                self.or_leave(cond, next);
                for (i, element) in elements.iter().enumerate() {
                    if tests(Pat::Ast(element)) {
                        let part = self.element_at(occ, i, pattern.span);
                        self.match_part(Pat::Ast(element), &part, case, next, exits);
                    }
                }
                if let Some(rest) = rest.as_deref().filter(|rest| tests(Pat::Ast(rest))) {
                    let part = self.rest_from(occ, elements.len());
                    self.match_part(Pat::Ast(rest), &part, case, next, exits);
                }
            }
        }
    }

    /// Leaves for `next` unless `cond`.
    fn or_leave(&mut self, cond: VarId, next: u32) {
        let (else_, _) = self.nested(|s| {
            s.leave(Stmt::Exit(next));
        });
        self.push(Stmt::If {
            cond,
            then: Vec::new(),
            else_,
        });
    }

    /// Whether `tag` is that of `ctor`.
    fn is_tag(&mut self, tag: VarId, ctor: DefId) -> VarId {
        let wanted = self.cx.tags.get(&ctor).copied().unwrap_or(0);
        let i32_ = Ty::Int {
            bits: 32,
            signed: true,
        };
        let wanted = self.let_(i32_, Value::Const(Const::Int(i128::from(wanted))));
        self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, wanted))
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
        self.names(&row, exits);
        // The guard is asked once, with the first alternative that matches.
        rows.retain(|other| other.case != row.case);
        self.matched(row.case, exits, |s, exits| s.compile(occs, rows, exits));
    }

    /// Binds the names of `row`.
    fn names(&mut self, row: &Row, exits: &mut Exits) {
        for (name, var) in &row.binds {
            self.name(name, *var, row.case, exits);
        }
    }

    /// Assigns the variable of `name`, bound by `case`, to `var`.
    fn name(&mut self, name: &Name, var: VarId, case: usize, exits: &mut Exits) {
        let Some(&id) = self.cx.res.bindings.get(&name.span) else {
            return;
        };
        let known = (exits.named.iter()).find(|(of, known, _)| *of == case && *known == id);
        let named = match known {
            Some((_, _, named)) => *named,
            None => {
                let named = self.var(self.vars[var.0 as usize]);
                exits.named.push((case, id, named));
                self.locals.insert(id, named);
                named
            }
        };
        self.push(Stmt::Assign(named, var));
    }

    /// `case` matches: leaves for its body, unless it has a guard that says
    /// no, after which `otherwise` goes on.
    fn matched<'p>(
        &mut self,
        case: usize,
        exits: &mut Exits<'p>,
        otherwise: impl FnOnce(&mut Self, &mut Exits<'p>),
    ) {
        exits.reached[case] = true;
        // A guard runs code between the tests and the body, which could
        // change what they tested.
        let mut known: Vec<Shape> = Vec::new();
        if exits.cases[case].guard.is_none() {
            for shape in &self.shapes[exits.first_shape..] {
                if !known.iter().any(|k| k.0 == shape.0) {
                    known.push(shape.clone());
                }
            }
        }
        let shapes = &mut exits.shapes[case];
        *shapes = Some(match shapes.take() {
            None => known,
            Some(before) => (before.into_iter())
                .filter_map(|(var, tag, tys)| {
                    let same = known.iter().find(|k| k.0 == var && k.2 == tys)?;
                    // Two constructors stored alike.
                    Some((var, tag.filter(|_| same.1 == tag), tys))
                })
                .collect(),
        });
        let label = exits.labels[case];
        match exits.cases[case].guard {
            None => {
                self.leave(Stmt::Exit(label));
            }
            Some(guard) => {
                let cond = self.expr(guard);
                let (then, _) = self.nested(|s| {
                    s.leave(Stmt::Exit(label));
                });
                let (else_, _) = self.nested(|s| otherwise(s, exits));
                self.push(Stmt::If { cond, then, else_ });
                self.dead = true;
            }
        }
    }

    /// What the tuple or record `occ` is made of: every element of a tuple,
    /// or the fields that one of `pats` names.
    fn parts_of<'p>(&mut self, occ: &Occ, pats: &[Pat<'p>]) -> Product<'p> {
        let ty = self.cx.unfold(&occ.ty);
        let mut names: Vec<&str> = Vec::new();
        for pat in pats {
            if let Pat::Ast(Pattern {
                kind: PatternKind::Record(fields),
                ..
            }) = pat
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
        let full = match &ty {
            Type::Tuple(types) => {
                let storage = types.iter().map(|t| self.cx.ty(t, occ_span()));
                Some((0, storage.collect()))
            }
            _ => self.record_storage(&ty, occ_span()),
        };
        Product { names, parts, full }
    }

    /// The value of the part `i` of `occ`.
    fn product_part(&mut self, product: &Product, occ: &Occ, i: usize) -> Occ {
        let (slot, storage, ty) = product.parts[i].clone();
        if let Some((tag, full)) = &product.full {
            self.shape(occ.var, *tag, full);
        }
        Occ {
            var: self.field(occ.var, slot, storage),
            ty,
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
        let pats: Vec<Pat> = rows.iter().map(|row| row.pats[column]).collect();
        let product = self.parts_of(&occ, &pats);
        self.expand(
            occs,
            rows,
            column,
            product.parts.len(),
            &|pat, part| product.pat(pat, part),
            |s, part| s.product_part(&product, &occ, part),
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
                if !named.contains(&ctor) {
                    named.push(ctor);
                }
            }
        }
        let all = self.cx.constructors(&occ.ty);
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
        let cond = self.is_tag(tag, ctor);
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
        let payload = self.payload(ctor, &occ);
        self.expand(
            occs.to_vec(),
            rows,
            column,
            payload.types.len(),
            &payload_pat,
            |s, i| s.payload_part(&payload, &occ, i),
            exits,
        );
    }

    /// What the constructor `ctor` of the type of `occ` holds.
    fn payload(&mut self, ctor: DefId, occ: &Occ) -> Payload {
        let types = self.payload_types(ctor, &occ.ty);
        let storage: Vec<Ty> = types.iter().map(|t| self.cx.ty(t, occ_span())).collect();
        Payload {
            tag: self.cx.tags.get(&ctor).copied().unwrap_or(0),
            inline: self.cx.checked.types.contains_key(&ctor),
            slots: slots(&storage),
            types,
            storage,
        }
    }

    /// The value of the payload `i` of `occ`.
    fn payload_part(&mut self, payload: &Payload, occ: &Occ, i: usize) -> Occ {
        // An inline record is the variant's object itself, and the `Some`
        // of an `option` of objects what it holds.
        let var = if payload.inline {
            occ.var
        } else if self.cx.bare_none(&occ.ty, occ_span()).is_some() {
            self.payload_of(occ.var, &occ.ty, payload.storage[i], occ_span())
        } else {
            self.shape(occ.var, payload.tag, &payload.storage);
            self.field(occ.var, payload.slots[i], payload.storage[i])
        };
        Occ {
            var,
            ty: payload.types[i].clone(),
        }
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
        let (from, to) = bounds(head).unzip();
        let mut then_rows = Vec::new();
        let mut else_rows = Vec::new();
        for row in rows {
            let pat = row.pats[column];
            let ends = match pat {
                Pat::Ast(p) => bounds(p),
                _ => None,
            };
            // What the test says of a pattern of the values in a range.
            let (whole, apart, inside) = match (from, to, ends) {
                (Some(from), Some(to), Some((a, b))) => (
                    a <= from && to <= b,
                    b < from || to < a,
                    from <= a && b <= to,
                ),
                _ => (same(pat), other_value(pat), same(pat)),
            };
            if !inside {
                else_rows.push(row.clone());
            }
            if !apart {
                let mut passed = row;
                if whole {
                    passed.pats[column] = Pat::Any;
                }
                then_rows.push(passed);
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
        let cond = self.has_length(&occ, count, rest);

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
                    i if i <= count => s.element_at(&occ, i - 1, head.span),
                    _ => s.rest_from(&occ, count),
                },
                exits,
            )
        });
        let (else_, _) = self.nested(|s| s.compile(occs, else_rows, exits));
        self.push(Stmt::If { cond, then, else_ });
        self.dead = true;
    }

    /// Whether the array `occ` has `count` elements or, with `rest`, as
    /// many or more.
    fn has_length(&mut self, occ: &Occ, count: usize, rest: bool) -> VarId {
        let len = self.let_(I64, Value::Length(occ.var));
        let wanted = self.let_(I64, Value::Const(Const::Int(count as i128)));
        let op = if rest { CmpOp::Ge } else { CmpOp::Eq };
        self.let_(Ty::Bool, Value::Compare(op, len, wanted))
    }

    /// The element `i` of the array `occ`.
    fn element_at(&mut self, occ: &Occ, i: usize, at: hex_syntax::Span) -> Occ {
        let ty = self.cx.element_type(&occ.ty).unwrap_or(Type::Error);
        let stored = self.cx.ty(&ty, at);
        let index = self.let_(I64, Value::Const(Const::Int(i as i128)));
        Occ {
            var: self.let_(stored, Value::Element(occ.var, index)),
            ty,
        }
    }

    /// The elements of the array `occ` after the first `count`.
    fn rest_from(&mut self, occ: &Occ, count: usize) -> Occ {
        let start = self.let_(I64, Value::Const(Const::Int(count as i128)));
        let slice = Value::Runtime("hex_array_slice", vec![occ.var, start]);
        Occ {
            var: self.let_(Ty::Obj, slice),
            ty: occ.ty.clone(),
        }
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
        self.cx.bind(ret, ty, &mut subst);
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
    /// Every constructor of the variant type `ty`, in order.
    pub(super) fn constructors(&self, ty: &Type) -> Vec<DefId> {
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

/// How many rows [`Builder::clean`] makes of `row`, at least one.
fn split_into(row: &Row) -> usize {
    fn of(pattern: &Pattern) -> usize {
        match &pattern.kind {
            PatternKind::As { pattern, .. } => of(pattern),
            PatternKind::Or(alternatives) => {
                (alternatives.iter().map(of)).fold(0, usize::saturating_add)
            }
            _ => 1,
        }
    }
    let cells = row.pats.iter().map(|pat| match pat {
        Pat::Ast(pattern) => of(pattern),
        _ => 1,
    });
    cells.fold(1, usize::saturating_mul)
}

/// The pattern for the payload `i` in the constructor pattern `pat`.
fn payload_pat(pat: Pat, i: usize) -> Pat {
    match pat {
        Pat::Ast(Pattern {
            kind: PatternKind::Constructor {
                args: Some(args), ..
            },
            ..
        }) => args.get(i).map_or(Pat::Any, Pat::Ast),
        _ => Pat::Any,
    }
}

/// The first and the last of the integers or characters a literal or range
/// matches. A `u128` above `i128::MAX` has none here: its bits are those of
/// a negative number.
fn bounds(pattern: &Pattern) -> Option<(i128, i128)> {
    let key = |literal: &LiteralKind| match literal {
        LiteralKind::Int {
            suffix: Some(IntSuffix::U128),
            ..
        } => None,
        LiteralKind::Int { .. } | LiteralKind::Char(_) => match lit(literal) {
            Lit::Int(n) => Some(n),
            Lit::Char(c) => Some(c as i128),
            _ => None,
        },
        _ => None,
    };
    match &pattern.kind {
        PatternKind::Literal(literal) => key(&literal.kind).map(|n| (n, n)),
        PatternKind::Range { start, end } => Some((key(&start.kind)?, key(&end.kind)?)),
        _ => None,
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
            negative,
            digits,
            suffix,
        } => {
            let x: f64 = digits.replace('_', "").parse().unwrap_or(f64::NAN);
            let x = if *negative { -x } else { x };
            // Two that are the same `f32` test the same.
            let x = match suffix {
                Some(FloatSuffix::F32) => f64::from(x as f32),
                None => x,
            };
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
