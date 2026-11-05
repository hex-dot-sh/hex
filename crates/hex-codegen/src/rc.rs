//! Explicit reference counting (D31): a reference is released right after
//! its last use, not at the end of its block.
//!
//! Every variable of type `obj` owns one reference while it is live, that
//! is, while a later statement may still use it. A statement either
//! consumes a variable, taking over its reference (calls to Hex functions,
//! constructors, assignment, `return`, `store`), or borrows it (runtime
//! calls, `tag`, `field`). So:
//!
//! - a consuming use of a variable that stays live gets an `inc` first;
//! - a borrowing use after which the variable is dead gets a `dec` after;
//! - a variable dead right where it is defined gets a `dec` there;
//! - a branch of an `if` starts by releasing what is live before the `if`
//!   but not in that branch, and a function starts by releasing the
//!   parameters it never uses.
//!
//! Liveness is computed backward over the structured statements, round
//! loops until nothing changes. A `break`, `continue`, `exit` or `return`
//! needs no release of its own: whatever is live before it is live where
//! it goes.
//! M1 counts every reference; Perceus (M3) will remove pairs that cancel.
//!
//! A statement that can panic gets an `on panic` list first (D22): the
//! objects the function holds while it runs, which unwinding releases.
//! Because each live variable owns one reference, those are the variables
//! live after it, and those it borrows for the last time; the ones a call
//! takes over are its callee's to release.

use std::collections::BTreeSet;

use crate::ir::{ArithOp, Function, Stmt, Ty, Value, VarId};

type Live = BTreeSet<VarId>;

/// Where a jump goes, with the variables live there: `break` and
/// `continue` in a loop, `exit` from a block.
#[derive(Clone)]
enum Target {
    Loop { exit: Live, next: Live },
    Block { label: u32, exit: Live },
}

/// What is live where `stmt`, a `break`, `continue` or `exit`, goes.
fn target(stmt: &Stmt, loops: &[Target]) -> Live {
    let found = loops.iter().rev().find_map(|l| match (stmt, l) {
        (Stmt::Break, Target::Loop { exit, .. }) => Some(exit),
        (Stmt::Continue, Target::Loop { next, .. }) => Some(next),
        (Stmt::Exit(wanted), Target::Block { label, exit }) if label == wanted => Some(exit),
        _ => None,
    });
    found.expect("a jump inside its target").clone()
}

/// Adds `inc` and `dec` to a function that has none.
pub fn insert(function: &mut Function) {
    let vars = function.vars.clone();
    let is_obj = |v: &VarId| vars[v.0 as usize] == Ty::Obj;
    let body = std::mem::take(&mut function.body);
    let live = live_in(&body, &Live::new(), &[]);
    let mut out: Vec<Stmt> = function
        .params
        .iter()
        .filter(|p| is_obj(p) && !live.contains(p))
        .map(|p| Stmt::Dec(*p))
        .collect();
    out.extend(insert_block(&body, &Live::new(), &[], &vars));
    function.body = out;
    function.entry_cleanup = function.params.iter().copied().filter(is_obj).collect();
}

/// Whether `stmt` can panic: a call, `panic`, or integer arithmetic that
/// checks for overflow (D17).
fn may_panic(stmt: &Stmt, vars: &[Ty]) -> bool {
    let is_int = |v: &VarId| matches!(vars[v.0 as usize], Ty::Int { .. });
    match stmt {
        Stmt::Panic(..) | Stmt::Unwind => true,
        Stmt::Let(_, value) => match value {
            Value::Call(..) | Value::CallClosure(..) | Value::Borrow(..) => true,
            Value::Arith(op, a, _, _) => {
                is_int(a)
                    && !matches!(
                        op,
                        ArithOp::WrappingAdd | ArithOp::WrappingSub | ArithOp::WrappingMul
                    )
            }
            Value::Neg(v, _) => is_int(v),
            _ => false,
        },
        _ => false,
    }
}

/// The variables a statement uses, each with whether it takes over the
/// reference.
fn uses(stmt: &Stmt) -> Vec<(VarId, bool)> {
    match stmt {
        Stmt::Let(_, value) => value.uses(),
        Stmt::Assign(_, v) | Stmt::Return(v) | Stmt::SetGlobal(_, v) => vec![(*v, true)],
        Stmt::Panic(v, _) | Stmt::DecField(v, _) => vec![(*v, false)],
        Stmt::Store(object, _, v) => vec![(*object, false), (*v, true)],
        Stmt::DecElement(array, i) => vec![(*array, false), (*i, false)],
        Stmt::StoreElement(array, i, v) => vec![(*array, false), (*i, false), (*v, true)],
        Stmt::If { cond, .. } => vec![(*cond, false)],
        _ => Vec::new(),
    }
}

/// The variables live before `stmts`, when `out` are live after them.
fn live_in(stmts: &[Stmt], out: &Live, loops: &[Target]) -> Live {
    let mut live = out.clone();
    for stmt in stmts.iter().rev() {
        live = live_before(stmt, &live, loops);
    }
    live
}

fn live_before(stmt: &Stmt, after: &Live, loops: &[Target]) -> Live {
    let mut live = after.clone();
    match stmt {
        Stmt::Let(x, _) | Stmt::Assign(x, _) => {
            live.remove(x);
        }
        Stmt::If { then, else_, .. } => {
            live = live_in(then, after, loops);
            live.extend(live_in(else_, after, loops));
        }
        Stmt::Loop { body, step, .. } => live = loop_head(body, step, after, loops).0,
        Stmt::Block { label, body } => {
            let mut inner = loops.to_vec();
            inner.push(Target::Block {
                label: *label,
                exit: after.clone(),
            });
            live = live_in(body, after, &inner);
        }
        Stmt::Break | Stmt::Continue | Stmt::Exit(_) => live = target(stmt, loops),
        Stmt::Return(_) | Stmt::Panic(..) | Stmt::Unwind | Stmt::Unreachable => live.clear(),
        Stmt::Inc(_)
        | Stmt::Dec(_)
        | Stmt::DecField(..)
        | Stmt::Store(..)
        | Stmt::DecElement(..)
        | Stmt::StoreElement(..)
        | Stmt::SetGlobal(..)
        | Stmt::DecGlobal(_)
        | Stmt::OnPanic(_) => {}
    }
    live.extend(uses(stmt).into_iter().map(|(v, _)| v));
    live
}

/// The variables live at the start of a loop, and before its `step`.
fn loop_head(body: &[Stmt], step: &[Stmt], exit: &Live, loops: &[Target]) -> (Live, Live) {
    let mut head = Live::new();
    loop {
        let mut inner = loops.to_vec();
        inner.push(Target::Loop {
            exit: exit.clone(),
            next: Live::new(),
        });
        let next = live_in(step, &head, &inner);
        inner.pop();
        inner.push(Target::Loop {
            exit: exit.clone(),
            next: next.clone(),
        });
        let start = live_in(body, &next, &inner);
        if start == head {
            return (head, next);
        }
        head.extend(start);
    }
}

fn insert_block(stmts: &[Stmt], out: &Live, loops: &[Target], vars: &[Ty]) -> Vec<Stmt> {
    let is_obj = |v: &VarId| vars[v.0 as usize] == Ty::Obj;
    // What is live after each statement: for a jump, what is live where
    // it goes, not after it in this block.
    let mut after = vec![Live::new(); stmts.len()];
    let mut live = out.clone();
    for (i, stmt) in stmts.iter().enumerate().rev() {
        after[i] = match stmt {
            Stmt::Return(_) | Stmt::Panic(..) | Stmt::Unwind | Stmt::Unreachable => Live::new(),
            Stmt::Break | Stmt::Continue | Stmt::Exit(_) => target(stmt, loops),
            _ => live.clone(),
        };
        live = live_before(stmt, &after[i], loops);
    }

    let mut body = Vec::new();
    for (i, stmt) in stmts.iter().enumerate() {
        let after = &after[i];
        match stmt {
            Stmt::If { cond, then, else_ } => {
                let before = live_before(stmt, after, loops);
                let branch = |stmts: &[Stmt]| {
                    let start = live_in(stmts, after, loops);
                    let mut out: Vec<Stmt> = before
                        .iter()
                        .filter(|v| is_obj(v) && !start.contains(v) && *v != cond)
                        .map(|v| Stmt::Dec(*v))
                        .collect();
                    out.extend(insert_block(stmts, after, loops, vars));
                    out
                };
                body.push(Stmt::If {
                    cond: *cond,
                    then: branch(then),
                    else_: branch(else_),
                });
                continue;
            }
            Stmt::Loop {
                body: inner, step, ..
            } => {
                let (head, next) = loop_head(inner, step, after, loops);
                let mut nested = loops.to_vec();
                nested.push(Target::Loop {
                    exit: after.clone(),
                    next: next.clone(),
                });
                body.push(Stmt::Loop {
                    body: insert_block(inner, &next, &nested, vars),
                    step: insert_block(step, &head, &nested, vars),
                    // What each round starts with, released if the task is
                    // cancelled at its budget point.
                    held: head.iter().filter(|v| is_obj(v)).copied().collect(),
                });
                continue;
            }
            Stmt::Block { label, body: inner } => {
                let mut nested = loops.to_vec();
                nested.push(Target::Block {
                    label: *label,
                    exit: after.clone(),
                });
                body.push(Stmt::Block {
                    label: *label,
                    body: insert_block(inner, after, &nested, vars),
                });
                continue;
            }
            _ => {}
        }
        let used: Vec<(VarId, bool)> = uses(stmt).into_iter().filter(|(v, _)| is_obj(v)).collect();
        let mut released = Vec::new();
        let mut seen: Vec<VarId> = Vec::new();
        for (v, _) in &used {
            if seen.contains(v) {
                continue;
            }
            seen.push(*v);
            let consumed = used.iter().filter(|(u, c)| u == v && *c).count();
            let stays = after.contains(v);
            // The last use may take over the variable's own reference.
            let incs = if stays {
                consumed
            } else {
                consumed.saturating_sub(1)
            };
            body.extend(std::iter::repeat_n(Stmt::Inc(*v), incs));
            if !stays && consumed == 0 && !matches!(stmt, Stmt::Panic(..)) {
                released.push(Stmt::Dec(*v));
            }
        }
        if may_panic(stmt, vars) {
            let defined = match stmt {
                Stmt::Let(x, _) => Some(*x),
                _ => None,
            };
            let mut held: Vec<VarId> = after
                .iter()
                .filter(|v| is_obj(v) && Some(**v) != defined)
                .copied()
                .collect();
            for (v, consumed) in &used {
                if !consumed && !after.contains(v) && !held.contains(v) {
                    held.push(*v);
                }
            }
            held.sort();
            if !held.is_empty() {
                body.push(Stmt::OnPanic(held));
            }
        }
        body.push(stmt.clone());
        if let Stmt::Let(x, _) | Stmt::Assign(x, _) = stmt {
            if is_obj(x) && !after.contains(x) {
                released.push(Stmt::Dec(*x));
            }
        }
        body.extend(released);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{ArithOp, Const, FuncId, LocId, Location, Program, StrId, Value};

    fn function(params: Vec<VarId>, vars: Vec<Ty>, body: Vec<Stmt>) -> Function {
        Function {
            name: "f".to_string(),
            export: None,
            conv: crate::ir::Conv::Hex,
            params,
            ret: Ty::Unit,
            vars,
            body,
            entry_cleanup: Vec::new(),
        }
    }

    fn show(f: Function) -> String {
        let mut f = f;
        insert(&mut f);
        Program {
            functions: vec![f],
            ..Program::default()
        }
        .to_string()
    }

    #[test]
    fn release_after_last_use() {
        let v = VarId;
        let body = vec![
            Stmt::Let(v(1), Value::Const(Const::Str(StrId(0)))),
            Stmt::Let(v(2), Value::Runtime("log", vec![v(1)])),
            Stmt::Let(v(3), Value::Call(FuncId(0), vec![v(0), v(0)])),
            Stmt::Let(v(4), Value::Const(Const::Str(StrId(0)))),
            Stmt::Return(v(2)),
        ];
        let vars = vec![Ty::Obj, Ty::Obj, Ty::Unit, Ty::Unit, Ty::Obj];
        insta::assert_snapshot!(show(function(vec![v(0)], vars, body)), @r"
        fn f(v0: obj) -> unit {
          v1: obj = str0
          v2: unit = runtime log(v1)
          dec v1
          inc v0
          v3: unit = call f(v0, v0)
          v4: obj = str0
          dec v4
          return v2
        }
        ");
    }

    #[test]
    fn unused_parameters_are_released_first() {
        let v = VarId;
        let body = vec![
            Stmt::Let(v(2), Value::Const(Const::Unit)),
            Stmt::Let(v(3), Value::Call(FuncId(0), vec![v(1)])),
            Stmt::Let(v(4), Value::Runtime("log", vec![v(1)])),
            Stmt::Return(v(2)),
        ];
        let vars = vec![Ty::Obj, Ty::Obj, Ty::Unit, Ty::Unit, Ty::Unit];
        insta::assert_snapshot!(show(function(vec![v(0), v(1)], vars, body)), @r"
        fn f(v0: obj, v1: obj) -> unit {
          dec v0
          v2: unit = ()
          inc v1
          on panic dec v1
          v3: unit = call f(v1)
          v4: unit = runtime log(v1)
          dec v1
          return v2
        }
        ");
    }

    #[test]
    fn returning_early_takes_the_reference() {
        // `if c { return v1 }` then a later use of `v1`: the `return`
        // passes on the variable's own reference, with no `inc`.
        let v = VarId;
        let body = vec![
            Stmt::If {
                cond: v(0),
                then: vec![Stmt::Return(v(1))],
                else_: Vec::new(),
            },
            Stmt::Let(v(2), Value::Call(FuncId(0), vec![v(1)])),
            Stmt::Return(v(2)),
        ];
        let vars = vec![Ty::Bool, Ty::Obj, Ty::Obj];
        insta::assert_snapshot!(show(function(vec![v(0), v(1)], vars, body)), @r"
        fn f(v0: bool, v1: obj) -> unit {
          if v0 {
            return v1
          }
          v2: obj = call f(v1)
          return v2
        }
        ");
    }

    #[test]
    fn panicking_statements_list_what_is_held() {
        // A borrowed variable used for the last time is still held while
        // the call runs; one a call takes over is the callee's; a runtime
        // call never panics, and nothing is listed when nothing is held.
        let v = VarId;
        let body = vec![
            Stmt::Let(v(1), Value::Const(Const::Str(StrId(0)))),
            Stmt::Let(v(2), Value::Const(Const::Str(StrId(0)))),
            Stmt::Let(v(3), Value::Borrow(FuncId(0), vec![v(1)])),
            Stmt::Let(v(4), Value::Arith(ArithOp::Add, v(0), v(0), LocId(0))),
            Stmt::Let(v(5), Value::Runtime("log", vec![v(2)])),
            Stmt::Let(v(6), Value::Call(FuncId(0), vec![v(2)])),
            Stmt::Let(
                v(7),
                Value::Arith(ArithOp::WrappingAdd, v(4), v(4), LocId(0)),
            ),
            Stmt::Return(v(6)),
        ];
        let int = Ty::Int {
            bits: 64,
            signed: true,
        };
        let vars = vec![
            int,
            Ty::Obj,
            Ty::Obj,
            Ty::Unit,
            int,
            Ty::Unit,
            Ty::Unit,
            int,
        ];
        let mut f = function(vec![v(0)], vars, body);
        insert(&mut f);
        assert!(f.entry_cleanup.is_empty());
        let program = Program {
            functions: vec![f],
            locations: vec![Location {
                file: "f.hex".to_string(),
                line: 1,
                col: 2,
            }],
            ..Program::default()
        };
        insta::assert_snapshot!(program.to_string(), @r"
        fn f(v0: i64) -> unit {
          v1: obj = str0
          v2: obj = str0
          on panic dec v1, v2
          v3: unit = borrow call f(v1)
          dec v1
          on panic dec v2
          v4: i64 = add v0, v0 at 1:2
          v5: unit = runtime log(v2)
          v6: unit = call f(v2)
          v7: i64 = wrappingadd v4, v4
          return v6
        }
        ");
    }
}
