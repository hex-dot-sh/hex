//! Copy-on-write checks done once per loop (T248), for a `--release`
//! build.
//!
//! Changing an array in place first makes it unique (see
//! `lower::arrays`):
//!
//! ```text
//! u = runtime hex_array_is_unique(xs)
//! if u {} else { c = runtime hex_array_copy(xs); xs = c }
//! ```
//!
//! In `for i in 0 to n - 1 { xs[i] = v }` that test runs in every round,
//! though after the first the array is the loop's own: nothing in the loop
//! can take another reference to it. Here such a test is done once each
//! time the loop starts, the first time a round reaches it:
//!
//! ```text
//! done = false
//! loop { ... if done {} else { u = ...; if u {} else { ... }; done = true } ... }
//! ```
//!
//! It is done so for a variable `xs` when every statement of the loop that
//! uses it is one of these tests, or reads its length or an element,
//! stores or releases an element, or makes room for one or removes one
//! (`push`, `unshift`, `pop`, `shift`). None of these gives the array to
//! anything else, so after its test `xs` holds the only reference to an
//! array that owns its buffer, and keeps it to the end of the loop:
//!
//! - nothing else sets `xs`;
//! - no other reference can be taken, as that reads `xs`, or one that
//!   already existed, which the test saw;
//! - its arena tag stays the task's: an arena the loop enters inside a
//!   call is gone when the call returns, and code that changes `xs` inside
//!   a closure changes the box that holds it, not this variable;
//! - no other task can see it, so none marks it shared.
//!
//! A test the loop never reaches still copies nothing, as before.

use std::collections::HashSet;

use crate::inline::reads;
use crate::ir::{Const, FuncId, Program, Stmt, Ty, Value, VarId};

/// Takes the copy-on-write tests of arrays out of the rounds of the loops
/// of every function but the uncounted ones, in a program that counts
/// nothing yet.
pub fn hoist(program: &mut Program, uncounted: &HashSet<FuncId>) {
    for (i, function) in program.functions.iter_mut().enumerate() {
        if !uncounted.contains(&FuncId(i as u32)) {
            in_block(&mut function.body, &mut function.vars, &HashSet::new());
        }
    }
}

/// Does so for the loops in `stmts`, but not for the arrays in `done`,
/// whose tests a loop around these already took out.
fn in_block(stmts: &mut Vec<Stmt>, vars: &mut Vec<Ty>, done: &HashSet<VarId>) {
    let mut i = 0;
    while i < stmts.len() {
        let mut flags = Vec::new();
        match &mut stmts[i] {
            Stmt::If { then, else_, .. } => {
                in_block(then, vars, done);
                in_block(else_, vars, done);
            }
            Stmt::Block { body, .. } => in_block(body, vars, done),
            Stmt::Loop { body, step, .. } => {
                let mut inner = done.clone();
                for array in hoistable(body, step, done) {
                    let flag = new_var(vars, Ty::Bool);
                    rewrite(body, array, flag, vars);
                    rewrite(step, array, flag, vars);
                    flags.push(Stmt::Let(flag, Value::Const(Const::Bool(false))));
                    inner.insert(array);
                }
                in_block(body, vars, &inner);
                in_block(step, vars, &inner);
            }
            _ => {}
        }
        let added = flags.len();
        stmts.splice(i..i, flags);
        i += added + 1;
    }
}

fn new_var(vars: &mut Vec<Ty>, ty: Ty) -> VarId {
    vars.push(ty);
    VarId(vars.len() as u32 - 1)
}

/// The array that the test starting at `stmts[at]` makes unique, if one
/// starts there: a `let` of `hex_array_is_unique`, then the `if` that
/// copies.
fn test_at(stmts: &[Stmt], at: usize) -> Option<VarId> {
    let Stmt::Let(unique, Value::Runtime("hex_array_is_unique", args)) = stmts.get(at)? else {
        return None;
    };
    let &[array] = args.as_slice() else {
        return None;
    };
    let Stmt::If { cond, then, else_ } = stmts.get(at + 1)? else {
        return None;
    };
    let copies = matches!(
        else_.as_slice(),
        [Stmt::Let(copy, Value::Runtime("hex_array_copy", from)), Stmt::Assign(to, set)]
            if from.as_slice() == [array] && *to == array && set == copy
    );
    (cond == unique && then.is_empty() && copies).then_some(array)
}

/// The arrays of the loop with `body` and `step` whose tests can be done
/// once (see the module), but for those in `done`.
fn hoistable(body: &[Stmt], step: &[Stmt], done: &HashSet<VarId>) -> Vec<VarId> {
    let (mut tested, mut other) = (Vec::new(), HashSet::new());
    scan(body, &mut tested, &mut other);
    scan(step, &mut tested, &mut other);
    let mut arrays: Vec<VarId> = Vec::new();
    for array in tested {
        if !other.contains(&array) && !done.contains(&array) && !arrays.contains(&array) {
            arrays.push(array);
        }
    }
    arrays
}

/// Adds to `tested` the arrays tested in `stmts`, nested ones too, and to
/// `other` every variable a statement there uses or sets in any other way
/// than the ones the module lists.
fn scan(stmts: &[Stmt], tested: &mut Vec<VarId>, other: &mut HashSet<VarId>) {
    let mut at = 0;
    while at < stmts.len() {
        if let Some(array) = test_at(stmts, at) {
            tested.push(array);
            at += 2;
            continue;
        }
        let stmt = &stmts[at];
        let allowed = changes_in_place(stmt);
        reads(stmt, &mut |v| {
            if Some(v) != allowed {
                other.insert(v);
            }
        });
        if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
            other.insert(*v);
        }
        match stmt {
            Stmt::If { then, else_, .. } => {
                scan(then, tested, other);
                scan(else_, tested, other);
            }
            Stmt::Loop { body, step, .. } => {
                scan(body, tested, other);
                scan(step, tested, other);
            }
            Stmt::Block { body, .. } => scan(body, tested, other),
            _ => {}
        }
        at += 1;
    }
}

/// The array `stmt` reads the length or an element of, or changes in
/// place without giving it to anything, when it uses that variable in no
/// other way.
fn changes_in_place(stmt: &Stmt) -> Option<VarId> {
    let (array, others): (VarId, &[VarId]) = match stmt {
        Stmt::Let(_, Value::Length(a)) => (*a, &[]),
        Stmt::Let(_, Value::Element(a, i)) | Stmt::DecElement(a, i) => {
            (*a, std::slice::from_ref(i))
        }
        Stmt::StoreElement(a, i, v) => {
            return (a != i && a != v).then_some(*a);
        }
        Stmt::Let(
            _,
            Value::Runtime(
                "hex_array_push_slot" | "hex_array_unshift_slot" | "hex_array_remove",
                args,
            ),
        ) => (*args.first()?, &args[1..]),
        _ => return None,
    };
    (!others.contains(&array)).then_some(array)
}

/// Puts each test of `array` in `stmts`, nested ones too, under `flag`:
/// it runs while the flag is false, then sets it.
fn rewrite(stmts: &mut Vec<Stmt>, array: VarId, flag: VarId, vars: &mut Vec<Ty>) {
    let mut at = 0;
    while at < stmts.len() {
        if test_at(stmts, at) == Some(array) {
            let test: Vec<Stmt> = stmts.drain(at..at + 2).collect();
            let yes = new_var(vars, Ty::Bool);
            let mut else_ = test;
            else_.push(Stmt::Let(yes, Value::Const(Const::Bool(true))));
            else_.push(Stmt::Assign(flag, yes));
            stmts.insert(
                at,
                Stmt::If {
                    cond: flag,
                    then: Vec::new(),
                    else_,
                },
            );
        } else {
            match &mut stmts[at] {
                Stmt::If { then, else_, .. } => {
                    rewrite(then, array, flag, vars);
                    rewrite(else_, array, flag, vars);
                }
                Stmt::Loop { body, step, .. } => {
                    rewrite(body, array, flag, vars);
                    rewrite(step, array, flag, vars);
                }
                Stmt::Block { body, .. } => rewrite(body, array, flag, vars),
                _ => {}
            }
        }
        at += 1;
    }
}
