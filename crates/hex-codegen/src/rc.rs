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
//!
//! A statement that can panic gets an `on panic` list first (D22): the
//! objects the function holds while it runs, which unwinding releases.
//! Because each live variable owns one reference, those are the variables
//! live after it, and those it borrows for the last time; the ones a call
//! takes over are its callee's to release.
//!
//! # Borrowed parameters (T82)
//!
//! A parameter its function only reads is borrowed (overview, Memory
//! model 2; Lean 4 and Koka do the same): the caller keeps its reference
//! for the call, so neither side counts it. A borrowed parameter owns
//! nothing: each consuming use of it gets an `inc`, and it is never
//! released, nor listed for a panic, which the caller's own list covers.
//! So is a field or element read from a borrowed variable ([`borrowed`]),
//! read with `peek`: it stays valid while the parameter does.
//!
//! [`Modes::infer`] starts with every parameter borrowed and makes one
//! owned when its function, given what it knows so far, consumes it,
//! assigns it, changes it in place (copy-on-write checks whether it is
//! unique), or passes it to an owned parameter, round the whole program
//! until nothing changes, so recursion and calls between functions are
//! covered. Two more rules keep what the program did before:
//!
//! - a tail call `let r = call g(..); return r` must stay one (§5), so an
//!   argument the caller owns makes `g`'s parameter owned, as the caller
//!   could not release it after the call;
//! - only Hex functions called directly are inferred: the code of a
//!   closure, called through its address (`addr`), the functions the
//!   runtime calls, and the uncounted derived ones keep the old way, and
//!   what an uncounted function calls takes over everything.
//!
//! Runtime functions borrow, except [`crate::ir::TAKES_OVER`] (D31).
//!
//! # Releases of a known shape (T83)
//!
//! Where lowering tells the shape of an object (`shape`: after a `switch`
//! tested its constructor, for a record, a `?`, a closure's environment),
//! its `dec` checks whether it is unique and, if so, releases its fields
//! and frees it itself, without the drop function. A field read just
//! before is moved out instead, so the read's `inc` and the release's
//! `dec` cancel (Perceus' drop specialization; see [`specialize`]).

use std::collections::{BTreeSet, HashSet};

use crate::ir::{ArithOp, Conv, FuncId, Function, Program, Stmt, Ty, Value, VarId};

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

/// Which parameters of each function take over their argument (T82).
#[derive(Debug, Default)]
pub struct Modes {
    /// By function, then by parameter; what is missing owns.
    owned: Vec<Vec<bool>>,
}

impl Modes {
    /// Whether parameter `index` of `function` takes over its argument.
    pub fn owns(&self, function: FuncId, index: usize) -> bool {
        self.owned
            .get(function.0 as usize)
            .and_then(|params| params.get(index))
            .copied()
            .unwrap_or(true)
    }

    /// Infers the borrowed parameters of a program whose functions count
    /// nothing yet (see the module).
    pub fn infer(program: &Program, uncounted: &HashSet<FuncId>) -> Modes {
        let functions = &program.functions;
        let mut addressed = HashSet::new();
        for function in functions {
            each_block(&function.body, &mut |stmts| {
                for stmt in stmts {
                    if let Stmt::Let(_, Value::FuncAddr(id)) = stmt {
                        addressed.insert(*id);
                    }
                }
            });
        }
        let inferred = |id: FuncId| {
            let function = &functions[id.0 as usize];
            function.conv == Conv::Hex
                && function.export.is_none()
                && !addressed.contains(&id)
                && !uncounted.contains(&id)
        };
        let mut modes = Modes {
            owned: functions
                .iter()
                .enumerate()
                .map(|(i, function)| {
                    let inferred = inferred(FuncId(i as u32));
                    let params = function.params.iter();
                    params
                        .map(|p| !inferred || function.vars[p.0 as usize] != Ty::Obj)
                        .collect()
                })
                .collect(),
        };
        for id in uncounted {
            each_block(&functions[id.0 as usize].body, &mut |stmts| {
                for stmt in stmts {
                    if let Stmt::Let(_, Value::Call(callee, _)) = stmt {
                        modes.owned[callee.0 as usize].fill(true);
                    }
                }
            });
        }
        loop {
            let mut owned = Vec::new();
            for (i, function) in functions.iter().enumerate() {
                let id = FuncId(i as u32);
                if !uncounted.contains(&id) {
                    modes.owned_by(id, function, program, &mut owned);
                }
            }
            let mut changed = false;
            for (function, index) in owned {
                let param = &mut modes.owned[function.0 as usize][index];
                changed |= !*param;
                *param = true;
            }
            if !changed {
                return modes;
            }
        }
    }

    /// Adds to `owned` the parameters that `function` shows must own,
    /// given the modes so far: its own, and those of the functions it
    /// tail-calls.
    fn owned_by(
        &self,
        id: FuncId,
        function: &Function,
        program: &Program,
        owned: &mut Vec<(FuncId, usize)>,
    ) {
        let index = |v: &VarId| function.params.iter().position(|p| p == v);
        let params = (function.params.iter().enumerate())
            .filter(|(i, _)| !self.owns(id, *i))
            .map(|(_, p)| *p);
        let borrowed = borrowed(function, params);
        let own = |v: &VarId, owned: &mut Vec<(FuncId, usize)>| {
            if let Some(i) = index(v).filter(|_| borrowed.contains(v)) {
                owned.push((id, i));
            }
        };
        each_block(&function.body, &mut |stmts| {
            for (i, stmt) in stmts.iter().enumerate() {
                for (v, consumed) in uses_in(stmt, self, &borrowed) {
                    if consumed {
                        own(&v, owned);
                    }
                }
                match stmt {
                    Stmt::Let(x, value) => {
                        own(x, owned);
                        if let Value::Runtime("hex_is_unique" | "hex_array_is_unique", args) = value
                        {
                            args.iter().for_each(|v| own(v, owned));
                        }
                    }
                    Stmt::Assign(x, _)
                    | Stmt::Store(x, ..)
                    | Stmt::StoreElement(x, ..)
                    | Stmt::DecField(x, _)
                    | Stmt::DecElement(x, _) => own(x, owned),
                    _ => {}
                }
                // A tail call, which must stay one.
                if let (Stmt::Let(r, Value::Call(callee, args)), Some(Stmt::Return(ret))) =
                    (stmt, stmts.get(i + 1))
                {
                    let tail = r == ret
                        && function.conv == Conv::Hex
                        && program.functions[callee.0 as usize].conv == Conv::Hex;
                    for (k, arg) in args.iter().enumerate() {
                        let is_obj = function.vars[arg.0 as usize] == Ty::Obj;
                        if tail && is_obj && !borrowed.contains(arg) && !self.owns(*callee, k) {
                            owned.push((*callee, k));
                        }
                    }
                }
            }
        });
    }
}

/// Calls `f` with every list of statements in `stmts`, nested ones too.
fn each_block(stmts: &[Stmt], f: &mut impl FnMut(&[Stmt])) {
    f(stmts);
    for stmt in stmts {
        match stmt {
            Stmt::If { then, else_, .. } => {
                each_block(then, f);
                each_block(else_, f);
            }
            Stmt::Loop { body, step, .. } => {
                each_block(body, f);
                each_block(step, f);
            }
            Stmt::Block { body, .. } => each_block(body, f),
            _ => {}
        }
    }
}

/// The variables of `function` that own nothing, when `params` are its
/// borrowed parameters: those, and the objects read from a field or an
/// element of one of them (a borrowed variable), or copied from one, as
/// `switch` binds them.
/// Such an object stays valid while the parameter does, as the caller
/// holds it and nothing changes it in place, so long as the variable is
/// set only there and is not itself changed in place.
fn borrowed(function: &Function, params: impl Iterator<Item = VarId>) -> Live {
    let mut set: Live = params.collect();
    let mut sets = vec![0u32; function.vars.len()];
    let mut changed = HashSet::new();
    let mut reads = Vec::new();
    each_block(&function.body, &mut |stmts| {
        for stmt in stmts {
            match stmt {
                Stmt::Let(y, value) => {
                    sets[y.0 as usize] += 1;
                    match value {
                        Value::Field(x, _) | Value::Element(x, _) => reads.push((*y, *x)),
                        Value::Runtime("hex_is_unique" | "hex_array_is_unique", args) => {
                            changed.extend(args.iter().copied());
                        }
                        _ => {}
                    }
                }
                Stmt::Assign(y, x) => {
                    sets[y.0 as usize] += 1;
                    reads.push((*y, *x));
                }
                Stmt::Store(x, ..)
                | Stmt::StoreElement(x, ..)
                | Stmt::DecField(x, _)
                | Stmt::DecElement(x, _) => {
                    changed.insert(*x);
                }
                _ => {}
            }
        }
    });
    loop {
        let found: Vec<VarId> = (reads.iter())
            .filter(|(y, x)| {
                set.contains(x)
                    && !set.contains(y)
                    && sets[y.0 as usize] == 1
                    && !changed.contains(y)
                    && function.vars[y.0 as usize] == Ty::Obj
            })
            .map(|(y, _)| *y)
            .collect();
        if found.is_empty() {
            return set;
        }
        set.extend(found);
    }
}

/// Infers the borrowed parameters of every function, then adds `inc` and
/// `dec` to all but the uncounted ones.
pub fn insert_all(program: &mut Program, uncounted: &HashSet<FuncId>) {
    let modes = Modes::infer(program, uncounted);
    for (i, function) in program.functions.iter_mut().enumerate() {
        let id = FuncId(i as u32);
        function.borrowed = (function.params.iter().enumerate())
            .filter(|(index, _)| !modes.owns(id, *index))
            .map(|(_, p)| *p)
            .collect();
        if !uncounted.contains(&id) {
            insert(function, &modes);
        }
    }
}

/// What the counting of one function knows.
struct Cx<'a> {
    vars: &'a [Ty],
    modes: &'a Modes,
    /// The variables that own nothing: the borrowed parameters, and what
    /// is read from them.
    borrowed: &'a Live,
}

impl Cx<'_> {
    fn is_obj(&self, v: &VarId) -> bool {
        self.vars[v.0 as usize] == Ty::Obj
    }

    /// Whether the variable owns a reference: an object, and not a
    /// borrowed parameter.
    fn owns(&self, v: &VarId) -> bool {
        self.is_obj(v) && !self.borrowed.contains(v)
    }
}

/// Adds `inc` and `dec` to a function that has none, whose borrowed
/// parameters are set, with the modes of the functions it calls.
pub fn insert(function: &mut Function, modes: &Modes) {
    let borrowed = borrowed(function, function.borrowed.iter().copied());
    let cx = Cx {
        vars: &function.vars,
        modes,
        borrowed: &borrowed,
    };
    let body = std::mem::take(&mut function.body);
    let live = live_in(&body, &Live::new(), &[]);
    let mut out: Vec<Stmt> = function
        .params
        .iter()
        .filter(|p| cx.owns(p) && !live.contains(p))
        .map(|p| Stmt::Dec(*p))
        .collect();
    out.extend(insert_block(&body, &Live::new(), &[], &cx));
    let owned: Vec<VarId> = function
        .params
        .iter()
        .copied()
        .filter(|p| cx.owns(p))
        .collect();
    function.body = specialize(out, &Shapes::new(), &mut function.vars);
    function.entry_cleanup = owned;
}

/// The object fields of the variables whose shape is known (T83).
type Shapes = std::collections::HashMap<VarId, Vec<u32>>;

/// Drop specialization (Perceus, T83), on a counted list of statements:
/// each `dec x` of a variable whose shape lowering told ([`Stmt::Shape`])
/// becomes
///
/// ```text
/// u = runtime hex_is_unique(x)
/// if u { dec x.j for its other object fields; free x }
/// else { inc y for each field taken; dec x }
/// ```
///
/// A field taken is one read with `y = field x.s` earlier in the same list,
/// with nothing in between that could see `y`'s count: then `y` is read
/// with `peek`, and owns the field's reference when `x` is unique, so the
/// `inc` of the read and the `dec` of the drop function cancel. The
/// `shape` statements are removed.
fn specialize(stmts: Vec<Stmt>, shapes: &Shapes, vars: &mut Vec<Ty>) -> Vec<Stmt> {
    let mut shapes = shapes.clone();
    let mut out: Vec<Stmt> = Vec::new();
    for stmt in stmts {
        match stmt {
            Stmt::Shape(x, objects) => {
                shapes.insert(x, objects);
            }
            Stmt::Dec(x) if shapes.contains_key(&x) => {
                let objects = shapes[&x].clone();
                let taken = taken_fields(&out, x, &objects, vars);
                for (at, y, slot) in &taken {
                    out[*at] = Stmt::Let(*y, Value::Peek(x, *slot));
                }
                let unique = VarId(vars.len() as u32);
                vars.push(Ty::Bool);
                out.push(Stmt::Let(unique, Value::Runtime("hex_is_unique", vec![x])));
                let mut then: Vec<Stmt> = (objects.iter())
                    .filter(|slot| !taken.iter().any(|(_, _, s)| s == *slot))
                    .map(|slot| Stmt::DecField(x, *slot))
                    .collect();
                then.push(Stmt::Free(x));
                let mut else_: Vec<Stmt> = taken.iter().map(|(_, y, _)| Stmt::Inc(*y)).collect();
                else_.push(Stmt::Dec(x));
                out.push(Stmt::If {
                    cond: unique,
                    then,
                    else_,
                });
            }
            Stmt::If { cond, then, else_ } => out.push(Stmt::If {
                cond,
                then: specialize(then, &shapes, vars),
                else_: specialize(else_, &shapes, vars),
            }),
            Stmt::Loop { body, step, held } => {
                // A variable set in the loop may hold another object in a
                // later round.
                let mut inner = shapes.clone();
                each_block(&body, &mut |stmts| forget_set(stmts, &mut inner));
                each_block(&step, &mut |stmts| forget_set(stmts, &mut inner));
                out.push(Stmt::Loop {
                    body: specialize(body, &inner, vars),
                    step: specialize(step, &inner, vars),
                    held,
                });
                shapes = inner;
            }
            Stmt::Block { label, body } => out.push(Stmt::Block {
                label,
                body: specialize(body, &shapes, vars),
            }),
            stmt => {
                if let Stmt::Let(x, _) | Stmt::Assign(x, _) = &stmt {
                    shapes.remove(x);
                }
                out.push(stmt);
            }
        }
    }
    out
}

/// Forgets the shapes of the variables `stmts` set.
fn forget_set(stmts: &[Stmt], shapes: &mut Shapes) {
    for stmt in stmts {
        if let Stmt::Let(x, _) | Stmt::Assign(x, _) = stmt {
            shapes.remove(x);
        }
    }
}

/// The fields of `x` that the `dec x` after `out` can hand over: each
/// `y = field x.s` of an object field, in `out`'s own list, followed by
/// nothing that uses `y` but to read it, nor anything that changes `x`,
/// takes it over, could panic, or branches, as their count would then be
/// seen. At most one per slot, with its place in `out`.
fn taken_fields(out: &[Stmt], x: VarId, objects: &[u32], vars: &[Ty]) -> Vec<(usize, VarId, u32)> {
    let mut taken: Vec<(usize, VarId, u32)> = Vec::new();
    // The variables used after the place being looked at, and whether as
    // more than a read.
    let mut after: Vec<(VarId, bool)> = Vec::new();
    for (at, stmt) in out.iter().enumerate().rev() {
        match stmt {
            Stmt::Let(y, Value::Field(object, slot))
                if *object == x
                    && vars[y.0 as usize] == Ty::Obj
                    && objects.contains(slot)
                    && !taken.iter().any(|(_, _, s)| s == slot)
                    && !after.iter().any(|(v, more)| v == y && *more) =>
            {
                taken.push((at, *y, *slot));
            }
            Stmt::If { .. }
            | Stmt::Loop { .. }
            | Stmt::Block { .. }
            | Stmt::OnPanic(_)
            | Stmt::Inc(_)
            | Stmt::Dec(_)
            | Stmt::Free(_) => break,
            Stmt::Let(_, Value::Runtime("hex_is_unique" | "hex_array_is_unique", _)) => break,
            _ => {}
        }
        if matches!(stmt, Stmt::Let(v, _) | Stmt::Assign(v, _) if *v == x) {
            break;
        }
        let used = uses(stmt, &Modes::default());
        if used.iter().any(|(v, consumed)| *v == x && *consumed)
            || matches!(stmt, Stmt::Store(v, ..) | Stmt::DecField(v, _) if *v == x)
        {
            break;
        }
        let defined = match stmt {
            Stmt::Let(y, _) | Stmt::Assign(y, _) => Some(*y),
            _ => None,
        };
        // What this statement sets counts as more than a read: a variable
        // set again later cannot be taken.
        after.extend(defined.map(|y| (y, true)));
        after.extend(used);
    }
    taken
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
/// reference: a call to a Hex function takes over what its parameters
/// own.
fn uses(stmt: &Stmt, modes: &Modes) -> Vec<(VarId, bool)> {
    match stmt {
        Stmt::Let(_, Value::Call(callee, args)) => (args.iter().enumerate())
            .map(|(i, v)| (*v, modes.owns(*callee, i)))
            .collect(),
        Stmt::Let(_, value) => value.uses(),
        Stmt::Assign(_, v) | Stmt::Return(v) | Stmt::SetGlobal(_, v) | Stmt::Free(v) => {
            vec![(*v, true)]
        }
        Stmt::Panic(v, _) | Stmt::DecField(v, _) => vec![(*v, false)],
        Stmt::Store(object, _, v) => vec![(*object, false), (*v, true)],
        Stmt::DecElement(array, i) => vec![(*array, false), (*i, false)],
        Stmt::StoreElement(array, i, v) => vec![(*array, false), (*i, false), (*v, true)],
        Stmt::If { cond, .. } => vec![(*cond, false)],
        _ => Vec::new(),
    }
}

/// [`uses`] in a function whose variables `borrowed` own nothing: a copy
/// into one of them takes over nothing.
fn uses_in(stmt: &Stmt, modes: &Modes, borrowed: &Live) -> Vec<(VarId, bool)> {
    match stmt {
        Stmt::Assign(y, x) if borrowed.contains(y) => vec![(*x, false)],
        _ => uses(stmt, modes),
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
        | Stmt::Shape(..)
        | Stmt::Free(_)
        | Stmt::OnPanic(_) => {}
    }
    live.extend(uses(stmt, &Modes::default()).into_iter().map(|(v, _)| v));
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

fn insert_block(stmts: &[Stmt], out: &Live, loops: &[Target], cx: &Cx) -> Vec<Stmt> {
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
                        .filter(|v| cx.owns(v) && !start.contains(v) && *v != cond)
                        .map(|v| Stmt::Dec(*v))
                        .collect();
                    out.extend(insert_block(stmts, after, loops, cx));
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
                    body: insert_block(inner, &next, &nested, cx),
                    step: insert_block(step, &head, &nested, cx),
                    // What each round starts with, released if the task is
                    // cancelled at its budget point.
                    held: head.iter().filter(|v| cx.owns(v)).copied().collect(),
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
                    body: insert_block(inner, after, &nested, cx),
                });
                continue;
            }
            _ => {}
        }
        let used: Vec<(VarId, bool)> = uses_in(stmt, cx.modes, cx.borrowed)
            .into_iter()
            .filter(|(v, _)| cx.is_obj(v))
            .collect();
        let mut released = Vec::new();
        let mut seen: Vec<VarId> = Vec::new();
        for (v, _) in &used {
            if seen.contains(v) {
                continue;
            }
            seen.push(*v);
            let consumed = used.iter().filter(|(u, c)| u == v && *c).count();
            let borrowed = used.iter().any(|(u, c)| u == v && !c);
            if !cx.owns(v) {
                // A borrowed parameter: each use that consumes it takes a
                // new reference, and it is never released.
                body.extend(std::iter::repeat_n(Stmt::Inc(*v), consumed));
                continue;
            }
            // Held until the statement ends: live after it, or also
            // borrowed by it, as `g(x, x)` can be when `g` borrows one
            // parameter and owns the other, so `g` cannot free `x` while
            // it reads it.
            let stays = after.contains(v) || (borrowed && consumed > 0);
            // The last use may take over the variable's own reference.
            let incs = if stays {
                consumed
            } else {
                consumed.saturating_sub(1)
            };
            body.extend(std::iter::repeat_n(Stmt::Inc(*v), incs));
            if !after.contains(v) && (consumed == 0 || stays) && !matches!(stmt, Stmt::Panic(..)) {
                released.push(Stmt::Dec(*v));
            }
        }
        if may_panic(stmt, cx.vars) {
            let defined = match stmt {
                Stmt::Let(x, _) => Some(*x),
                _ => None,
            };
            let mut held: Vec<VarId> = after
                .iter()
                .filter(|v| cx.owns(v) && Some(**v) != defined)
                .copied()
                .collect();
            for (v, consumed) in &used {
                if !consumed && cx.owns(v) && !after.contains(v) && !held.contains(v) {
                    held.push(*v);
                }
            }
            held.sort();
            if !held.is_empty() {
                body.push(Stmt::OnPanic(held));
            }
        }
        body.push(match stmt {
            // Read without a new reference: it owns none.
            Stmt::Let(y, Value::Field(x, slot)) if cx.borrowed.contains(y) => {
                Stmt::Let(*y, Value::Peek(*x, *slot))
            }
            Stmt::Let(y, Value::Element(x, i)) if cx.borrowed.contains(y) => {
                Stmt::Let(*y, Value::PeekElement(*x, *i))
            }
            _ => stmt.clone(),
        });
        if let Stmt::Let(x, _) | Stmt::Assign(x, _) = stmt {
            if cx.owns(x) && !after.contains(x) {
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
            borrowed: Vec::new(),
        }
    }

    fn show(f: Function) -> String {
        let mut f = f;
        insert(&mut f, &Modes::default());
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
        insert(&mut f, &Modes::default());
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

    /// A function of the program `name`, with parameters `v0` up to the
    /// count of `params`.
    fn named(name: &str, params: &[Ty], vars: &[Ty], body: Vec<Stmt>) -> Function {
        let mut types = params.to_vec();
        types.extend_from_slice(vars);
        Function {
            name: name.to_string(),
            params: (0..params.len() as u32).map(VarId).collect(),
            ..function(Vec::new(), types, body)
        }
    }

    fn counted(functions: Vec<Function>) -> String {
        let mut program = Program {
            functions,
            strings: vec!["s".to_string()],
            ..Program::default()
        };
        insert_all(&mut program, &HashSet::new());
        program.to_string()
    }

    #[test]
    fn parameters_only_read_are_borrowed() {
        // `read` only reads; `keep` returns its parameter; `pass` reads one
        // and gives the other to `keep`; `again` calls itself, which keeps
        // it borrowed; `ping` gives its parameter to `pong`, which stores
        // it, so both own; `code` is a closure's, called through `addr`.
        let (v, o, u) = (VarId, Ty::Obj, Ty::Unit);
        let call =
            |f: u32, args: Vec<u32>| Value::Call(FuncId(f), args.into_iter().map(v).collect());
        let functions = vec![
            named(
                "read",
                &[o],
                &[u],
                vec![
                    Stmt::Let(v(1), Value::Runtime("log", vec![v(0)])),
                    Stmt::Return(v(1)),
                ],
            ),
            named("keep", &[o], &[], vec![Stmt::Return(v(0))]),
            named(
                "pass",
                &[o, o],
                &[u, o],
                vec![
                    Stmt::Let(v(2), call(0, vec![0])),
                    Stmt::Let(v(3), call(1, vec![1])),
                    Stmt::Return(v(3)),
                ],
            ),
            named(
                "again",
                &[o, Ty::Bool],
                &[u],
                vec![Stmt::If {
                    cond: v(1),
                    then: vec![Stmt::Let(v(2), call(3, vec![0, 1])), Stmt::Return(v(2))],
                    else_: vec![Stmt::Let(v(2), call(0, vec![0])), Stmt::Return(v(2))],
                }],
            ),
            named(
                "ping",
                &[o],
                &[o],
                vec![Stmt::Let(v(1), call(5, vec![0])), Stmt::Return(v(1))],
            ),
            named(
                "pong",
                &[o],
                &[o],
                vec![
                    Stmt::Let(
                        v(1),
                        Value::Construct {
                            tag: 0,
                            fields: vec![v(0)],
                            drop: None,
                        },
                    ),
                    Stmt::Return(v(1)),
                ],
            ),
            named(
                "code",
                &[o, o],
                &[u, u64_ty(), u],
                vec![
                    Stmt::Let(v(3), Value::FuncAddr(FuncId(6))),
                    Stmt::Let(v(2), call(0, vec![1])),
                    Stmt::Let(v(4), Value::Const(Const::Unit)),
                    Stmt::Return(v(4)),
                ],
            ),
        ];
        insta::assert_snapshot!(counted(functions), @r#"
        str0 = "s"

        fn read(v0: borrowed obj) -> unit {
          v1: unit = runtime log(v0)
          return v1
        }

        fn keep(v0: obj) -> unit {
          return v0
        }

        fn pass(v0: borrowed obj, v1: obj) -> unit {
          on panic dec v1
          v2: unit = call read(v0)
          v3: obj = call keep(v1)
          return v3
        }

        fn again(v0: borrowed obj, v1: bool) -> unit {
          if v1 {
            v2: unit = call again(v0, v1)
            return v2
          } else {
            v2: unit = call read(v0)
            return v2
          }
        }

        fn ping(v0: obj) -> unit {
          v1: obj = call pong(v0)
          return v1
        }

        fn pong(v0: obj) -> unit {
          v1: obj = construct #0(v0)
          return v1
        }

        fn code(v0: obj, v1: obj) -> unit {
          dec v0
          v3: u64 = addr code
          on panic dec v1
          v2: unit = call read(v1)
          dec v1
          v4: unit = ()
          return v4
        }
        "#);
    }

    fn u64_ty() -> Ty {
        Ty::Int {
            bits: 64,
            signed: false,
        }
    }

    #[test]
    fn tail_calls_stay_tail_calls() {
        // `fresh` tail-calls `use` with a string it owns, which it could
        // not release after the call: so `use` owns its parameter, while
        // `look`, which `relay` tail-calls with a borrowed one, borrows.
        let (v, o, u) = (VarId, Ty::Obj, Ty::Unit);
        let functions = vec![
            named(
                "use",
                &[o],
                &[u],
                vec![
                    Stmt::Let(v(1), Value::Runtime("log", vec![v(0)])),
                    Stmt::Return(v(1)),
                ],
            ),
            named(
                "look",
                &[o],
                &[u],
                vec![
                    Stmt::Let(v(1), Value::Runtime("log", vec![v(0)])),
                    Stmt::Return(v(1)),
                ],
            ),
            named(
                "fresh",
                &[o],
                &[o, u, u],
                vec![
                    Stmt::Let(v(1), Value::Const(Const::Str(StrId(0)))),
                    Stmt::Let(v(2), Value::Call(FuncId(1), vec![v(0)])),
                    Stmt::Let(v(3), Value::Call(FuncId(0), vec![v(1)])),
                    Stmt::Return(v(3)),
                ],
            ),
            named(
                "relay",
                &[o],
                &[u],
                vec![
                    Stmt::Let(v(1), Value::Call(FuncId(1), vec![v(0)])),
                    Stmt::Return(v(1)),
                ],
            ),
        ];
        insta::assert_snapshot!(counted(functions), @r#"
        str0 = "s"

        fn use(v0: obj) -> unit {
          v1: unit = runtime log(v0)
          dec v0
          return v1
        }

        fn look(v0: borrowed obj) -> unit {
          v1: unit = runtime log(v0)
          return v1
        }

        fn fresh(v0: borrowed obj) -> unit {
          v1: obj = str0
          on panic dec v1
          v2: unit = call look(v0)
          v3: unit = call use(v1)
          return v3
        }

        fn relay(v0: borrowed obj) -> unit {
          v1: unit = call look(v0)
          return v1
        }
        "#);
    }

    #[test]
    fn fields_of_borrowed_values_are_peeked() {
        // `walk` reads the fields of its borrowed parameter without a new
        // reference, and a copy of one is borrowed too; `change` checks
        // whether a field is unique to change it in place, so that field
        // gets a reference of its own. `both` gives `x` to `pair`,
        // which borrows the first and owns the second: `x` stays held
        // until `pair` returns.
        let (v, o, u) = (VarId, Ty::Obj, Ty::Unit);
        let functions = vec![
            named(
                "walk",
                &[o],
                &[o, o, u],
                vec![
                    Stmt::Let(v(1), Value::Field(v(0), 0)),
                    Stmt::Assign(v(2), v(1)),
                    Stmt::Let(v(3), Value::Call(FuncId(0), vec![v(2)])),
                    Stmt::Return(v(3)),
                ],
            ),
            named(
                "change",
                &[o],
                &[o, Ty::Bool, u],
                vec![
                    Stmt::Let(v(1), Value::Field(v(0), 0)),
                    Stmt::Let(v(2), Value::Runtime("hex_is_unique", vec![v(1)])),
                    Stmt::Let(v(3), Value::Const(Const::Unit)),
                    Stmt::Return(v(3)),
                ],
            ),
            named("pair", &[o, o], &[], vec![Stmt::Return(v(1))]),
            named(
                "both",
                &[],
                &[o, o, o],
                vec![
                    Stmt::Let(v(0), Value::Const(Const::Str(StrId(0)))),
                    Stmt::Let(v(1), Value::Call(FuncId(2), vec![v(0), v(0)])),
                    Stmt::Let(
                        v(2),
                        Value::Construct {
                            tag: 0,
                            fields: vec![v(1)],
                            drop: None,
                        },
                    ),
                    Stmt::Return(v(2)),
                ],
            ),
        ];
        insta::assert_snapshot!(counted(functions), @r#"
        str0 = "s"

        fn walk(v0: borrowed obj) -> unit {
          v1: obj = peek v0.0
          v2 = v1
          v3: unit = call walk(v2)
          return v3
        }

        fn change(v0: borrowed obj) -> unit {
          v1: obj = field v0.0
          v2: bool = runtime hex_is_unique(v1)
          dec v1
          v3: unit = ()
          return v3
        }

        fn pair(v0: borrowed obj, v1: obj) -> unit {
          return v1
        }

        fn both() -> unit {
          v0: obj = str0
          inc v0
          on panic dec v0
          v1: obj = call pair(v0, v0)
          dec v0
          v2: obj = construct #0(v1)
          return v2
        }
        "#);
    }

    #[test]
    fn releases_of_known_shapes_skip_the_drop_function() {
        // `x` is a pair of objects: reading its first field just before
        // its last use moves the field out when `x` is unique; `w`, whose
        // field is read and then given away before `w` dies, is released
        // the usual way for its shape; `z` is set again in the loop, so
        // its shape is forgotten there.
        let (v, o) = (VarId, Ty::Obj);
        let pair = || Stmt::Shape(v(0), vec![0, 1]);
        let body = vec![
            pair(),
            Stmt::Let(v(1), Value::Field(v(0), 0)),
            Stmt::Let(v(2), Value::Runtime("log", vec![v(1)])),
            Stmt::Shape(v(3), vec![0]),
            Stmt::Let(v(4), Value::Field(v(3), 0)),
            Stmt::Let(
                v(5),
                Value::Construct {
                    tag: 0,
                    fields: vec![v(4)],
                    drop: None,
                },
            ),
            Stmt::Let(v(6), Value::Runtime("log", vec![v(3)])),
            Stmt::Shape(v(7), Vec::new()),
            Stmt::Loop {
                body: vec![
                    Stmt::Let(v(8), Value::Runtime("log", vec![v(7)])),
                    Stmt::Let(v(7), Value::Const(Const::Str(StrId(0)))),
                    Stmt::Break,
                ],
                step: Vec::new(),
                held: Vec::new(),
            },
            Stmt::Let(v(9), Value::Runtime("log", vec![v(1)])),
            Stmt::Return(v(5)),
        ];
        let u = Ty::Unit;
        let vars = vec![o, o, u, o, o, o, u, o, u, u];
        let mut f = function(vec![v(0), v(3), v(7)], vars, body);
        insert(&mut f, &Modes::default());
        let program = Program {
            functions: vec![f],
            strings: vec!["s".to_string()],
            ..Program::default()
        };
        insta::assert_snapshot!(program.to_string(), @r#"
        str0 = "s"

        fn f(v0: obj, v3: obj, v7: obj) -> unit {
          v1: obj = peek v0.0
          v10: bool = runtime hex_is_unique(v0)
          if v10 {
            dec v0.1
            free v0
          } else {
            inc v1
            dec v0
          }
          v2: unit = runtime log(v1)
          v4: obj = field v3.0
          v5: obj = construct #0(v4)
          v6: unit = runtime log(v3)
          v11: bool = runtime hex_is_unique(v3)
          if v11 {
            dec v3.0
            free v3
          } else {
            dec v3
          }
          loop, on cancel dec v1, v5, v7 {
            v8: unit = runtime log(v7)
            dec v7
            v7: obj = str0
            dec v7
            break
          }
          v9: unit = runtime log(v1)
          dec v1
          return v5
        }
        "#);
    }

    #[test]
    fn fields_are_not_moved_past_what_could_see_their_count() {
        // A call that could panic between the read and the release lists
        // the field to release on a panic, so it needs its own reference;
        // so does a field given away before the release. Both are read
        // with `field`; only `v4` is moved.
        let (v, o, u) = (VarId, Ty::Obj, Ty::Unit);
        let body = vec![
            Stmt::Shape(v(0), vec![0]),
            Stmt::Let(v(1), Value::Field(v(0), 0)),
            Stmt::Let(v(2), Value::Borrow(FuncId(0), vec![v(0)])),
            Stmt::Shape(v(3), vec![0, 1]),
            Stmt::Let(v(4), Value::Field(v(3), 0)),
            Stmt::Let(v(5), Value::Field(v(3), 1)),
            Stmt::Assign(v(6), v(5)),
            Stmt::Let(v(7), Value::Runtime("log", vec![v(3)])),
            Stmt::Let(v(8), Value::Runtime("log", vec![v(1), v(4), v(6)])),
            Stmt::Return(v(8)),
        ];
        let vars = vec![o, o, u, o, o, o, o, u, u];
        let mut f = function(vec![v(0), v(3)], vars, body);
        insert(&mut f, &Modes::default());
        let program = Program {
            functions: vec![f],
            ..Program::default()
        };
        insta::assert_snapshot!(program.to_string(), @r"
        fn f(v0: obj, v3: obj) -> unit {
          v1: obj = field v0.0
          on panic dec v0, v1, v3
          v2: unit = borrow call f(v0)
          v9: bool = runtime hex_is_unique(v0)
          if v9 {
            dec v0.0
            free v0
          } else {
            dec v0
          }
          v4: obj = peek v3.0
          v5: obj = field v3.1
          v6 = v5
          v7: unit = runtime log(v3)
          v10: bool = runtime hex_is_unique(v3)
          if v10 {
            dec v3.1
            free v3
          } else {
            inc v4
            dec v3
          }
          v8: unit = runtime log(v1, v4, v6)
          dec v1
          dec v4
          dec v6
          return v8
        }
        ");
    }
}
