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
//! read with `peek`: it stays valid while the parameter does. Not what is
//! read from a box ([`Value::Unbox`]), where a closure called meanwhile may
//! put another value: [`lend_reads`] lends that only while nothing runs
//! that could.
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
//! Runtime functions borrow, except [`crate::ir::TAKES_OVER`] (D31), the
//! first argument of [`crate::ir::TAKES_OVER_FIRST`] (R17) and the last
//! of [`crate::ir::TAKES_OVER_LAST`] (T96). A string that starts a new
//! one where it is used for the last time is handed over
//! ([`crate::ir::in_place`]), so that it grows in place when nothing else
//! holds it.
//!
//! A top-level value is immortal (T88), and so is everything it holds: a
//! variable that reads one, or reads from one, owns nothing, as a borrowed
//! parameter does, and a use that consumes it needs no `inc` either.
//!
//! # Releases of a known shape (T83)
//!
//! Where lowering tells the shape of an object (`shape`: after a `switch`
//! tested its constructor, for a record, a `try`, a closure's environment),
//! its `dec` checks whether it is unique and, if so, releases its fields
//! and frees it itself, without the drop function. A field read just
//! before is moved out instead, so the read's `inc` and the release's
//! `dec` cancel (Perceus' drop specialization; see [`specialize`]).
//!
//! # Reuse (T84)
//!
//! Before counting, [`reuse`] looks for an object of known shape that
//! dies where a constructor of fields stored the same way (so of the same
//! size, and in practice of the same type) comes after it, in the same
//! list or in the branches that follow, and adds `w = reset x` where it
//! dies; the constructor then builds in `w` (overview, Memory model 3).
//! `reset` takes over `x`, so counting needs nothing new: the token `w` is
//! an object the constructor takes over, released where it is not used,
//! and listed for a panic like any other. Drop specialization then expands
//! the `reset` as it does a `dec`: when `x` is unique, its fields are
//! released (or moved out) and `w` is its memory, `emptied` so that
//! releasing it only frees it; else `x` is released and `w` is a static
//! object with no memory, which counting ignores and a constructor does
//! not build in. A `reset` takes over its object, so a parameter reset is
//! owned (T82); one of a value read from a borrowed parameter is left out,
//! as such a value is never unique. So is one of a value read from a field
//! or an element of an object still live where it dies, or read from
//! one, such as `xs[i]` in `xs[i].y + 1` or `s.items[k]` (T258): the
//! object holds it too, and resetting it would only keep it from being
//! lent ([`lend_reads`]).
//!
//! # Parts taken out (T258)
//!
//! Copy-on-write takes a part out of its parent before it changes it:
//! `p = element xs[i]` then `dec xs[i]`, and the parent's slot holds
//! nothing until the part is put back. The read's `inc` and the `dec`
//! cancel, so once counting is done the pair becomes a `peek`, which
//! takes the slot's reference over ([`take_over_parts`]).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::ir::{object_slots, Alloc, Conv, FuncId, Function, Program, Stmt, Ty, Value, VarId};

pub(crate) type Live = BTreeSet<VarId>;

#[cfg(test)]
thread_local! {
    /// How many statements [`live_before`] has looked at, to test that the
    /// passes do not look at a statement again for each level it is in.
    static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where a jump goes, with the variables live there: `break` and
/// `continue` in a loop, `exit` from a block.
#[derive(Clone)]
pub(crate) enum Target {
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
    /// Adds a function that is a copy of `function`.
    pub fn copy(&mut self, function: FuncId) {
        let owned = self.owned[function.0 as usize].clone();
        self.owned.push(owned);
    }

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
        Modes::infer_as(program, uncounted, false)
    }

    /// [`Modes::infer`] as if the code of every closure were called by
    /// name too: whether its body only reads a parameter. Inlining
    /// (T258) uses it where it puts the code of a closure in place of a
    /// call, where what it was given is then read where it is.
    pub fn infer_as_called(program: &Program, uncounted: &HashSet<FuncId>) -> Modes {
        Modes::infer_as(program, uncounted, true)
    }

    fn infer_as(program: &Program, uncounted: &HashSet<FuncId>, closures: bool) -> Modes {
        let functions = &program.functions;
        let mut addressed = HashSet::new();
        for function in functions.iter().filter(|_| !closures) {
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
                if let (Stmt::Let(_, Value::Call(callee, args)), Some(_)) =
                    (stmt, crate::ir::tail_return(stmts, i))
                {
                    let tail = function.conv == Conv::Hex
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
pub(crate) fn each_block(stmts: &[Stmt], f: &mut impl FnMut(&[Stmt])) {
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

/// How many statements set each of `vars` variables, before any is looked
/// at: a parameter is set once as its function starts. Left out, a `mut`
/// parameter the body sets once would pass for a copy of what it is set
/// to: the value it came with was never released, and in `p = p`, or in a
/// loop with `p = next`, `p` was lent by itself, which the search for its
/// owner never got out of.
fn sets_at_start(params: &[VarId], vars: usize) -> Vec<u32> {
    let mut sets = vec![0; vars];
    for param in params {
        sets[param.0 as usize] += 1;
    }
    sets
}

/// The variables of `function` that own nothing, when `params` are its
/// borrowed parameters: those, and the objects read from a field or an
/// element of one of them (a borrowed variable), or copied from one, as
/// `switch` binds them.
/// Such an object stays valid while the parameter does, as the caller
/// holds it and nothing changes it in place, so long as the variable is
/// set only there and is not itself changed in place. Not what a box holds
/// ([`Value::Unbox`]), which a closure called meanwhile may change:
/// [`lend_reads`] looks at those.
///
/// A parameter is set as the function starts ([`sets_at_start`]).
fn borrowed(function: &Function, params: impl Iterator<Item = VarId>) -> Live {
    let mut set: Live = params.collect();
    let mut sets = sets_at_start(&function.params, function.vars.len());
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

/// Lends what a function only reads from an object it owns (R17): a
/// variable read from a field or an element of an owned variable, such as
/// the `x` of `for x in xs`, needs no reference of its own while the
/// owner holds its object and nothing changes it. Such a variable is
/// added to `borrowed`, so that it is read with `peek` and never counted:
/// a loop that only reads a thousand elements counts none of them.
///
/// A variable `y` read from `x` qualifies when it is set once, never
/// changed in place, and used only by statements that borrow it (or copy
/// it into a variable that qualifies too) and after which `x` is still
/// live; and when, wherever `y` is live or used, `x` is neither set
/// again, taken over, nor changed in place. So `x` holds its object for
/// as long as `y` is used, and is released where it was before: nothing
/// lives longer for it. `x` may itself be lent: the owner is then the
/// one it was read from.
///
/// What a box holds ([`Value::Unbox`]) can change through another name of
/// the box: the closure that has it, which any call may run, or a second
/// variable for it here. So a variable read from a box, or from what one
/// holds, qualifies only while nothing runs other code or stores in an
/// object (D421). Its owner may then be borrowed itself: a borrowed box
/// stays for the whole function.
fn lend_reads(body: &[Stmt], params: &[VarId], vars: &[Ty], modes: &Modes, borrowed: &mut Live) {
    let is_obj = |v: &VarId| vars[v.0 as usize] == Ty::Obj;
    let mut sets = sets_at_start(params, vars.len());
    let mut changed = Live::new();
    // Each variable read or copied from another, with that one, and those
    // of them that are copies.
    let mut reads: BTreeMap<VarId, VarId> = BTreeMap::new();
    let mut copies = Live::new();
    // Those read from a box, and the addresses of functions.
    let mut unboxed = Live::new();
    let mut code = Live::new();
    each_block(body, &mut |stmts| {
        for stmt in stmts {
            match stmt {
                Stmt::Let(y, value) => {
                    sets[y.0 as usize] += 1;
                    match value {
                        Value::Field(x, _) | Value::Element(x, _) => {
                            reads.insert(*y, *x);
                        }
                        Value::Unbox(x) => {
                            reads.insert(*y, *x);
                            unboxed.insert(*y);
                        }
                        Value::FuncAddr(_) => {
                            code.insert(*y);
                        }
                        _ => {}
                    }
                }
                Stmt::Assign(y, x) => {
                    sets[y.0 as usize] += 1;
                    reads.insert(*y, *x);
                    copies.insert(*y);
                    if code.contains(x) {
                        code.insert(*y);
                    }
                }
                _ => {}
            }
            changed.extend(changes(stmt));
        }
    });
    let flow = Flow::of(body, &Live::new(), &[]);
    let mut lent: BTreeMap<VarId, VarId> = (reads.iter())
        .filter(|(y, x)| {
            is_obj(y)
                && is_obj(x)
                && sets[y.0 as usize] == 1
                && !changed.contains(y)
                && !borrowed.contains(y)
        })
        .map(|(y, x)| (*y, *x))
        .collect();
    loop {
        // First what does not depend on who the owner is: a copy takes
        // over what it copies, unless that is lent, and a lent variable is
        // only ever borrowed, by a plain statement.
        let mut refused: Live = (lent.keys())
            .filter(|y| copies.contains(y) && !lent.contains_key(&lent[y]))
            .copied()
            .collect();
        each_block(body, &mut |stmts| {
            for stmt in stmts {
                let plain = matches!(stmt, Stmt::Let(..) | Stmt::Assign(..));
                for (v, consumed) in uses_lent(stmt, modes, &lent) {
                    if lent.contains_key(&v) && (consumed || !plain) {
                        refused.insert(v);
                    }
                }
            }
        });
        if !refused.is_empty() {
            lent.retain(|y, _| !refused.contains(y));
            continue;
        }
        // Then the owner of each: the variable that is not lent itself at
        // the end of what it was read from. It is one the function owns,
        // live after each use of what it lends, and left as it is
        // meanwhile.
        let owner = |y: &VarId| {
            let mut x = lent[y];
            while let Some(next) = lent.get(&x) {
                x = *next;
            }
            x
        };
        // Whether it is, or was read from, what a box holds.
        let from_box = |y: &VarId| {
            let mut y = *y;
            loop {
                if unboxed.contains(&y) {
                    return true;
                }
                match lent.get(&y) {
                    Some(x) => y = *x,
                    None => return false,
                }
            }
        };
        let mut refused: Live = (lent.keys())
            .filter(|y| borrowed.contains(&owner(y)) && !from_box(y))
            .copied()
            .collect();
        each_after(body, &flow, &mut |stmt, after| {
            let used = uses_lent(stmt, modes, &lent);
            let set = match stmt {
                Stmt::Let(x, _) | Stmt::Assign(x, _) => Some(*x),
                _ => None,
            };
            let changed = changes(stmt);
            let may_change_a_box = may_change_a_box(stmt, &code);
            for y in lent.keys() {
                let uses_it = used.iter().any(|(v, _)| v == y);
                if !after.contains(y) && !uses_it {
                    continue;
                }
                let x = owner(y);
                if (uses_it && !after.contains(&x) && !borrowed.contains(&x))
                    || (may_change_a_box && from_box(y))
                    || set == Some(x)
                    || changed.contains(&x)
                    || used.iter().any(|(v, consumed)| *v == x && *consumed)
                {
                    refused.insert(*y);
                }
            }
        });
        if refused.is_empty() {
            break;
        }
        // One read from another that is refused has a new owner, and is
        // looked at again with it.
        let top: Live = (refused.iter())
            .filter(|y| {
                let mut x = lent[*y];
                loop {
                    if refused.contains(&x) {
                        return false;
                    }
                    match lent.get(&x) {
                        Some(next) => x = *next,
                        None => return true,
                    }
                }
            })
            .copied()
            .collect();
        lent.retain(|y, _| !top.contains(y));
    }
    borrowed.extend(lent.keys().copied());
}

/// How the names of the runtime functions start that run no code of the
/// program: they read and write text, arrays and numbers. The others may
/// be given a closure in any argument; a test compares this list with what
/// the runtime's functions take.
const RUNS_NO_CODE: &[&str] = &[
    "hex_array_",
    "hex_buf_",
    "hex_bytes_",
    "hex_console_",
    "hex_hash_",
    "hex_int_",
    "hex_string_",
];

/// Whether `stmt` may put another value in a box, whose variable it need
/// not name, or change what one holds in place: it runs other code of the
/// program, a closure that has the box among it, or changes an object. A
/// runtime function counts unless it is one of [`RUNS_NO_CODE`] and is not
/// given the address of a function either, one of those in `code`.
fn may_change_a_box(stmt: &Stmt, code: &Live) -> bool {
    match stmt {
        Stmt::Let(_, Value::Call(..) | Value::CallClosure(..) | Value::Borrow(..)) => true,
        Stmt::Let(_, Value::Runtime(symbol, args)) => {
            !RUNS_NO_CODE.iter().any(|start| symbol.starts_with(start))
                || args.iter().any(|v| code.contains(v))
                || !changes(stmt).is_empty()
        }
        _ => !changes(stmt).is_empty(),
    }
}

/// The variables whose object `stmt` changes in place, or may: it stores
/// in it, releases one of its fields, or asks whether it is unique, as
/// copy-on-write does before it changes it.
fn changes(stmt: &Stmt) -> Vec<VarId> {
    match stmt {
        Stmt::Store(x, ..)
        | Stmt::StoreElement(x, ..)
        | Stmt::DecField(x, _)
        | Stmt::DecElement(x, _) => vec![*x],
        Stmt::Let(_, Value::Runtime(symbol, args)) if symbol.ends_with("_is_unique") => {
            args.clone()
        }
        Stmt::Let(_, Value::Reset(x) | Value::Emptied(x, _)) => vec![*x],
        _ => Vec::new(),
    }
}

/// [`uses`] when the variables in `lent` own nothing: a copy into one of
/// them takes over nothing.
fn uses_lent(stmt: &Stmt, modes: &Modes, lent: &BTreeMap<VarId, VarId>) -> Vec<(VarId, bool)> {
    match stmt {
        Stmt::Assign(y, x) if lent.contains_key(y) => vec![(*x, false)],
        _ => uses(stmt, modes),
    }
}

/// Calls `f` with each statement of `stmts`, in every block, and what is
/// live after it, as `flow` has it: for a jump, what is live where it
/// goes.
fn each_after(stmts: &[Stmt], flow: &Flow, f: &mut impl FnMut(&Stmt, &Live)) {
    for (i, stmt) in stmts.iter().enumerate() {
        f(stmt, &flow.after[i]);
        match (stmt, &flow.inside[i]) {
            (Stmt::If { then, else_, .. }, Inside::If { then: t, else_: e }) => {
                each_after(then, t, f);
                each_after(else_, e, f);
            }
            (
                Stmt::Loop { body, step, .. },
                Inside::Loop {
                    body: b, step: s, ..
                },
            ) => {
                each_after(body, b, f);
                each_after(step, s, f);
            }
            (Stmt::Block { body, .. }, Inside::Block(b)) => each_after(body, b, f),
            _ => {}
        }
    }
}

/// Adds `reset` for reuse (T84), infers the borrowed parameters of every
/// function, puts the objects that stay in their function on the stack
/// (T86, [`crate::escape`]), then adds `inc` and `dec` to all but the
/// uncounted functions.
///
/// `told` leaves each [`Stmt::Shape`] where it was, for [`crate::recount`]
/// to hold what is released against; [`untell`] takes them away again.
pub fn insert_all(program: &mut Program, uncounted: &HashSet<FuncId>, told: bool) {
    crate::threads::each(&mut program.functions, |id, function| {
        if !uncounted.contains(&id) {
            drop_self_copies(&mut function.body);
            reuse(function);
        }
    });
    let modes = Modes::infer(program, uncounted);
    crate::escape::place_on_stack(program, &modes, uncounted);
    crate::threads::each(&mut program.functions, |id, function| {
        function.borrowed = (function.params.iter().enumerate())
            .filter(|(index, _)| !modes.owns(id, *index))
            .map(|(_, p)| *p)
            .collect();
        if !uncounted.contains(&id) {
            count(function, &modes, told);
        }
        lend(&mut function.body, &function.vars, &modes, uncounted);
    });
}

/// Takes away the shapes that [`insert_all`] left.
pub fn untell(program: &mut Program, uncounted: &HashSet<FuncId>) {
    fn block(stmts: &mut Vec<Stmt>) {
        stmts.retain(|stmt| !matches!(stmt, Stmt::Shape(..)));
        for stmt in stmts {
            match stmt {
                Stmt::If { then, else_, .. } => {
                    block(then);
                    block(else_);
                }
                Stmt::Loop { body, step, .. } => {
                    block(body);
                    block(step);
                }
                Stmt::Block { body, .. } => block(body),
                _ => {}
            }
        }
    }
    crate::threads::each(&mut program.functions, |id, function| {
        if !uncounted.contains(&id) {
            block(&mut function.body);
        }
    });
}

/// Removes each `x = x`, which does nothing. Counted as any other copy, it
/// would take a reference for the new `x` and leave the one of the old `x`
/// to no one, as `x` is live after it.
fn drop_self_copies(stmts: &mut Vec<Stmt>) {
    stmts.retain(|stmt| !matches!(stmt, Stmt::Assign(y, x) if y == x));
    for stmt in stmts {
        match stmt {
            Stmt::If { then, else_, .. } => {
                drop_self_copies(then);
                drop_self_copies(else_);
            }
            Stmt::Loop { body, step, .. } => {
                drop_self_copies(body);
                drop_self_copies(step);
            }
            Stmt::Block { body, .. } => drop_self_copies(body),
            _ => {}
        }
    }
}

/// Gives a reference to each object a borrowing call passes to a counted
/// function's owned parameter: a derived function calls an `impl`'s
/// operation so (T101), with the modes inferred for it, which it could
/// not know as it was written.
fn lend(stmts: &mut Vec<Stmt>, vars: &[Ty], modes: &Modes, uncounted: &HashSet<FuncId>) {
    let mut i = 0;
    while i < stmts.len() {
        match &mut stmts[i] {
            Stmt::If { then, else_, .. } => {
                lend(then, vars, modes, uncounted);
                lend(else_, vars, modes, uncounted);
            }
            Stmt::Loop { body, step, .. } => {
                lend(body, vars, modes, uncounted);
                lend(step, vars, modes, uncounted);
            }
            Stmt::Block { body, .. } => lend(body, vars, modes, uncounted),
            Stmt::Let(_, Value::Borrow(callee, args)) if !uncounted.contains(callee) => {
                let incs: Vec<Stmt> = (args.iter().enumerate())
                    .filter(|(k, v)| modes.owns(*callee, *k) && vars[v.0 as usize] == Ty::Obj)
                    .map(|(_, v)| Stmt::Inc(*v))
                    .collect();
                let n = incs.len();
                stmts.splice(i..i, incs);
                i += n;
            }
            _ => {}
        }
        i += 1;
    }
}

/// What the counting of one function knows.
struct Cx<'a> {
    vars: &'a [Ty],
    modes: &'a Modes,
    /// The variables that own nothing: the borrowed parameters, and what
    /// is read from them.
    borrowed: &'a Live,
    /// Those of them that hold immortal objects (T88): top-level values,
    /// and what is read from them, never counted at all.
    immortal: &'a Live,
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
    count(function, modes, false);
}

fn count(function: &mut Function, modes: &Modes, told: bool) {
    let mut globals = Vec::new();
    each_block(&function.body, &mut |stmts| {
        for stmt in stmts {
            if let Stmt::Let(v, Value::Global(_)) = stmt {
                if function.vars[v.0 as usize] == Ty::Obj {
                    globals.push(*v);
                }
            }
        }
    });
    let immortal = borrowed(function, globals.into_iter());
    let mut borrowed = borrowed(function, function.borrowed.iter().copied());
    borrowed.extend(immortal.iter().copied());
    let mut body = std::mem::take(&mut function.body);
    let mut tokens = Live::new();
    unlink(&mut body, &borrowed, &mut tokens);
    if !tokens.is_empty() {
        build_anew(&mut body, &tokens);
    }
    lend_reads(
        &body,
        &function.params,
        &function.vars,
        modes,
        &mut borrowed,
    );
    let cx = Cx {
        vars: &function.vars,
        modes,
        borrowed: &borrowed,
        immortal: &immortal,
    };
    let flow = Flow::of(&body, &Live::new(), &[]);
    let live = &flow.before[0];
    let mut out: Vec<Stmt> = function
        .params
        .iter()
        .filter(|p| cx.owns(p) && !live.contains(p))
        .map(|p| Stmt::Dec(*p))
        .collect();
    out.extend(insert_block(&body, &flow, &cx));
    let owned: Vec<VarId> = function
        .params
        .iter()
        .copied()
        .filter(|p| cx.owns(p))
        .collect();
    function.body = specialize(
        out,
        &Shapes::new(),
        &mut function.vars,
        &mut Sets {
            told,
            ..Sets::default()
        },
    );
    take_over_parts(&mut function.body, &function.vars);
    function.entry_cleanup = owned;
}

/// Turns a read of an object field or element followed at once by the
/// release of that same slot, `p = element xs[i]; dec xs[i]`, into a read
/// that takes over the slot's reference, `p = peek xs[i]` (see the
/// module): the slot then owns nothing, as after the `dec`.
fn take_over_parts(stmts: &mut Vec<Stmt>, vars: &[Ty]) {
    let mut i = 0;
    while i < stmts.len() {
        match &mut stmts[i] {
            Stmt::If { then, else_, .. } => {
                take_over_parts(then, vars);
                take_over_parts(else_, vars);
            }
            Stmt::Loop { body, step, .. } => {
                take_over_parts(body, vars);
                take_over_parts(step, vars);
            }
            Stmt::Block { body, .. } => take_over_parts(body, vars),
            _ => {}
        }
        // A shape that is told in between changes nothing.
        let told = |stmt: &&Stmt| matches!(stmt, Stmt::Shape(..));
        let next = i + 1 + stmts[i + 1..].iter().take_while(told).count();
        let taken = match (&stmts[i], stmts.get(next)) {
            (Stmt::Let(p, Value::Element(a, k)), Some(Stmt::DecElement(b, l)))
                if a == b && k == l && p != a && vars[p.0 as usize] == Ty::Obj =>
            {
                Some(Stmt::Let(*p, Value::PeekElement(*a, *k)))
            }
            (Stmt::Let(p, Value::Field(a, k)), Some(Stmt::DecField(b, l)))
                if a == b && k == l && p != a && vars[p.0 as usize] == Ty::Obj =>
            {
                Some(Stmt::Let(*p, Value::Peek(*a, *k)))
            }
            _ => None,
        };
        if let Some(stmt) = taken {
            stmts[i] = stmt;
            stmts.remove(next);
        }
        i += 1;
    }
}

/// The variables whose shape is known (T83): how their fields are stored.
type Shapes = BTreeMap<VarId, Vec<Ty>>;

/// When each variable was last set, as a pass goes through a function: after
/// a branch or a block that sets `x`, `x` may hold an object of another
/// constructor than the one a `switch` or a `try` found before it.
#[derive(Default)]
struct Sets {
    now: usize,
    last: BTreeMap<VarId, usize>,
    /// Whether each [`Stmt::Shape`] stays, for [`insert_all`].
    told: bool,
}

impl Sets {
    fn set(&mut self, x: VarId) {
        self.now += 1;
        self.last.insert(x, self.now);
    }

    /// Forgets the shapes of the variables set after `start`. It looks at the
    /// shapes only, not at what is in the branch: an `else if` chain would be
    /// looked at once for each of its levels.
    fn forget_since(&self, start: usize, shapes: &mut Shapes) {
        shapes.retain(|x, _| self.last.get(x).is_none_or(|at| *at <= start));
    }
}

/// Adds `reset` for each object of known shape where it dies, when a
/// constructor of fields stored the same way comes after it, and has that constructor
/// build in its token (see the module). For a function that counts
/// nothing yet.
///
/// First the objects that stay in the function whatever it calls go on
/// the stack ([`crate::escape::place_local`]); those are left as they
/// are, neither reset nor built in the memory of another.
pub fn reuse(function: &mut Function) {
    let kept = crate::escape::place_local(function);
    let body = std::mem::take(&mut function.body);
    let flow = Flow::of(&body, &Live::new(), &[]);
    // Each variable set once, by a read of a field or an element, with the
    // object it was read from.
    let mut sets = vec![0u32; function.vars.len()];
    let mut parents = BTreeMap::new();
    each_block(&body, &mut |stmts| {
        for stmt in stmts {
            match stmt {
                Stmt::Let(x, value) => {
                    sets[x.0 as usize] += 1;
                    if let Value::Field(y, _) | Value::Unbox(y) | Value::Element(y, _) = value {
                        parents.insert(*x, *y);
                    }
                }
                Stmt::Assign(x, _) => sets[x.0 as usize] += 1,
                _ => {}
            }
        }
    });
    parents.retain(|x, _| sets[x.0 as usize] == 1);
    let cx = Reuse {
        kept: &kept,
        parents: &parents,
    };
    function.body = reuse_block(
        body,
        &flow,
        &Shapes::new(),
        None,
        &cx,
        &mut function.vars,
        &mut Sets::default(),
    );
}

/// What [`reuse_block`] knows of the whole function.
struct Reuse<'a> {
    /// The objects that stay on the stack, never reset.
    kept: &'a Live,
    /// The variables set once by a read of a field or an element, with the
    /// object read from.
    parents: &'a BTreeMap<VarId, VarId>,
}

impl Reuse<'_> {
    /// Whether an object `x` was read from, or one that object was read
    /// from, and so on, is in `live`: it holds `x`, as in `s.items[k]`.
    fn held(&self, x: &VarId, live: &Live) -> bool {
        let mut x = *x;
        // A variable is set once, so the chain has no cycle; the bound is
        // only a guard.
        for _ in 0..self.parents.len() {
            match self.parents.get(&x) {
                Some(y) if live.contains(y) => return true,
                Some(y) => x = *y,
                None => return false,
            }
        }
        false
    }
}

/// [`reuse`] in `stmts`, whose liveness is `flow`, worked out before any
/// of them changed; `inside` is, in a loop, the variables it sets, the
/// only ones it may reset: one set before the loop would be reset again in
/// each round.
fn reuse_block(
    mut stmts: Vec<Stmt>,
    flow: &Flow,
    shapes: &Shapes,
    inside: Option<&Live>,
    cx: &Reuse,
    vars: &mut Vec<Ty>,
    sets: &mut Sets,
) -> Vec<Stmt> {
    let before = &flow.before;
    let mut shapes = shapes.clone();
    let mut result = Vec::new();
    for i in 0..stmts.len() {
        let dead: Vec<VarId> = (shapes.keys())
            .filter(|x| !before[i].contains(x) && inside.is_none_or(|set| set.contains(x)))
            // One its parent still holds is not unique (see the module).
            .filter(|x| !cx.held(x, &before[i]))
            .copied()
            .collect();
        for x in dead {
            let fields = shapes[&x].clone();
            let token = VarId(vars.len() as u32);
            if !fields.is_empty() && place(&mut stmts[i..], token, &fields, vars) {
                vars.push(Ty::Obj);
                result.push(Stmt::Let(token, Value::Reset(x)));
            }
            shapes.remove(&x);
        }
        let stmt = std::mem::replace(&mut stmts[i], Stmt::Unreachable);
        result.push(match stmt {
            Stmt::Shape(x, tag, fields) => {
                if vars[x.0 as usize] == Ty::Obj && !cx.kept.contains(&x) {
                    shapes.insert(x, fields.clone());
                }
                Stmt::Shape(x, tag, fields)
            }
            Stmt::If { cond, then, else_ } => {
                // Where copy-on-write found an object shared, it is not
                // worth resetting.
                let mut shared = shapes.clone();
                for stmt in &result {
                    if let Stmt::Let(c, Value::Runtime("hex_is_unique", args)) = stmt {
                        if *c == cond {
                            args.iter().for_each(|x| {
                                shared.remove(x);
                            });
                        }
                    }
                }
                let Inside::If { then: t, else_: e } = &flow.inside[i] else {
                    unreachable!("the flow of an `if` has its branches")
                };
                let start = sets.now;
                let then = reuse_block(then, t, &shapes, inside, cx, vars, sets);
                let else_ = reuse_block(else_, e, &shared, inside, cx, vars, sets);
                sets.forget_since(start, &mut shapes);
                Stmt::If { cond, then, else_ }
            }
            Stmt::Block { label, body } => {
                let Inside::Block(b) = &flow.inside[i] else {
                    unreachable!("the flow of a block has its body")
                };
                let start = sets.now;
                let body = reuse_block(body, b, &shapes, inside, cx, vars, sets);
                sets.forget_since(start, &mut shapes);
                Stmt::Block { label, body }
            }
            Stmt::Loop {
                body,
                step,
                held,
                charge,
            } => {
                let Inside::Loop {
                    body: b, step: st, ..
                } = &flow.inside[i]
                else {
                    unreachable!("the flow of a loop has its parts")
                };
                let mut set = Live::new();
                let mut collect = |stmts: &[Stmt]| {
                    for stmt in stmts {
                        if let Stmt::Let(x, _) | Stmt::Assign(x, _) = stmt {
                            set.insert(*x);
                        }
                    }
                };
                each_block(&body, &mut collect);
                each_block(&step, &mut collect);
                // Only what the loop sets may be reset in it, and that has
                // no shape yet at its start.
                let none = Shapes::new();
                let body = reuse_block(body, b, &none, Some(&set), cx, vars, sets);
                let step = reuse_block(step, st, &none, Some(&set), cx, vars, sets);
                shapes.retain(|x, _| !set.contains(x));
                Stmt::Loop {
                    body,
                    step,
                    held,
                    charge,
                }
            }
            stmt => {
                if let Stmt::Let(x, _) | Stmt::Assign(x, _) = &stmt {
                    shapes.remove(x);
                    sets.set(*x);
                }
                stmt
            }
        });
    }
    result
}

/// Has the first constructor in `stmts` of fields stored as `fields` build
/// in `token`, so that it takes the memory of an object of the same type,
/// not one that only has the same size: a parameter reset becomes owned,
/// which only rebuilding a value of its own type is worth (T84):
/// in this list, or in each branch of the first `if` or block that has
/// one, but never in a loop, which would use it again. Whether there was
/// one.
fn place(stmts: &mut [Stmt], token: VarId, fields: &[Ty], vars: &[Ty]) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Let(
                _,
                Value::Construct {
                    fields: parts,
                    alloc: alloc @ Alloc::Heap,
                    ..
                },
            ) if parts
                .iter()
                .map(|p| vars[p.0 as usize])
                .eq(fields.iter().copied()) =>
            {
                *alloc = Alloc::Reuse(token);
                return true;
            }
            Stmt::If { then, else_, .. } => {
                let then = place(then, token, fields, vars);
                let else_ = place(else_, token, fields, vars);
                if then || else_ {
                    return true;
                }
            }
            Stmt::Block { body, .. } => {
                if place(body, token, fields, vars) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Removes the `reset` of each variable in `borrowed`, which is never
/// unique, adding its token to `tokens`.
fn unlink(stmts: &mut Vec<Stmt>, borrowed: &Live, tokens: &mut Live) {
    stmts.retain(|stmt| match stmt {
        Stmt::Let(token, Value::Reset(x)) if borrowed.contains(x) => {
            tokens.insert(*token);
            false
        }
        _ => true,
    });
    for stmt in stmts {
        match stmt {
            Stmt::If { then, else_, .. } => {
                unlink(then, borrowed, tokens);
                unlink(else_, borrowed, tokens);
            }
            Stmt::Loop { body, step, .. } => {
                unlink(body, borrowed, tokens);
                unlink(step, borrowed, tokens);
            }
            Stmt::Block { body, .. } => unlink(body, borrowed, tokens),
            _ => {}
        }
    }
}

/// Has the constructors that build in one of `tokens` build anew.
fn build_anew(stmts: &mut [Stmt], tokens: &Live) {
    for stmt in stmts {
        match stmt {
            Stmt::Let(_, Value::Construct { alloc, .. }) => {
                if matches!(alloc, Alloc::Reuse(t) if tokens.contains(t)) {
                    *alloc = Alloc::Heap;
                }
            }
            Stmt::If { then, else_, .. } => {
                build_anew(then, tokens);
                build_anew(else_, tokens);
            }
            Stmt::Loop { body, step, .. } => {
                build_anew(body, tokens);
                build_anew(step, tokens);
            }
            Stmt::Block { body, .. } => build_anew(body, tokens),
            _ => {}
        }
    }
}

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
/// `shape` statements are removed, but where [`Sets::told`] says otherwise.
///
/// A `w = reset x` (T84) becomes the same, with `w = emptied x` in place
/// of `free x`, and `w = no memory` after `dec x`.
fn specialize(stmts: Vec<Stmt>, shapes: &Shapes, vars: &mut Vec<Ty>, sets: &mut Sets) -> Vec<Stmt> {
    let mut shapes = shapes.clone();
    let mut out: Vec<Stmt> = Vec::new();
    for stmt in stmts {
        match stmt {
            Stmt::Shape(x, tag, fields) => {
                if sets.told {
                    out.push(Stmt::Shape(x, tag, fields.clone()));
                }
                shapes.insert(x, fields);
            }
            // A constructor without fields is no object (D132): there is
            // nothing to free, and its `dec` is skipped as it is.
            Stmt::Dec(x) if shapes.get(&x).is_some_and(|fields| !fields.is_empty()) => {
                let objects = object_slots(&shapes[&x]);
                release(
                    &mut out,
                    x,
                    &objects,
                    vars,
                    Stmt::Free(x, shapes[&x].clone()),
                    vec![Stmt::Dec(x)],
                );
            }
            Stmt::Let(token, Value::Reset(x)) => {
                let fields = shapes.remove(&x).expect("a reset of a known shape");
                let objects = object_slots(&fields);
                let unique = Stmt::Let(token, Value::Emptied(x, fields));
                let shared = vec![Stmt::Dec(x), Stmt::Let(token, Value::NoReuse)];
                release(&mut out, x, &objects, vars, unique, shared);
            }
            Stmt::If { cond, then, else_ } => {
                let start = sets.now;
                let then = specialize(then, &shapes, vars, sets);
                let else_ = specialize(else_, &shapes, vars, sets);
                sets.forget_since(start, &mut shapes);
                out.push(Stmt::If { cond, then, else_ });
            }
            Stmt::Loop {
                body,
                step,
                held,
                charge,
            } => {
                // A variable set in the loop may hold another object in a
                // later round.
                let mut inner = shapes.clone();
                each_block(&body, &mut |stmts| forget_set(stmts, &mut inner));
                each_block(&step, &mut |stmts| forget_set(stmts, &mut inner));
                out.push(Stmt::Loop {
                    body: specialize(body, &inner, vars, sets),
                    step: specialize(step, &inner, vars, sets),
                    held,
                    charge,
                });
                shapes = inner;
            }
            Stmt::Block { label, body } => {
                let start = sets.now;
                let body = specialize(body, &shapes, vars, sets);
                sets.forget_since(start, &mut shapes);
                out.push(Stmt::Block { label, body });
            }
            stmt => {
                if let Stmt::Let(x, _) | Stmt::Assign(x, _) = &stmt {
                    shapes.remove(x);
                    sets.set(*x);
                }
                out.push(stmt);
            }
        }
    }
    out
}

/// Releases `x`, whose object fields are at `objects`, after `out`: if it
/// is unique, its fields one by one, moving out those read just before,
/// then `unique`; else `shared`, after a new reference for each field
/// moved out (see [`specialize`]).
fn release(
    out: &mut Vec<Stmt>,
    x: VarId,
    objects: &[u32],
    vars: &mut Vec<Ty>,
    unique: Stmt,
    shared: Vec<Stmt>,
) {
    let taken = taken_fields(out, x, objects, vars);
    for (at, y, slot) in &taken {
        out[*at] = Stmt::Let(*y, Value::Peek(x, *slot));
    }
    let is_unique = VarId(vars.len() as u32);
    vars.push(Ty::Bool);
    out.push(Stmt::Let(
        is_unique,
        Value::Runtime("hex_is_unique", vec![x]),
    ));
    let mut then: Vec<Stmt> = (objects.iter())
        .filter(|slot| !taken.iter().any(|(_, _, s)| s == *slot))
        .map(|slot| Stmt::DecField(x, *slot))
        .collect();
    then.push(unique);
    let mut else_: Vec<Stmt> = taken.iter().map(|(_, y, _)| Stmt::Inc(*y)).collect();
    else_.extend(shared);
    out.push(Stmt::If {
        cond: is_unique,
        then,
        else_,
    });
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
            | Stmt::Free(..) => break,
            Stmt::Let(_, Value::Runtime("hex_is_unique" | "hex_array_is_unique", _)) => break,
            Stmt::Let(y, Value::Unbox(object))
                if *object == x
                    && objects.contains(&0)
                    && !taken.iter().any(|(_, _, s)| *s == 0)
                    && !after.iter().any(|(v, more)| v == y && *more) =>
            {
                taken.push((at, *y, 0));
            }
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
pub(crate) fn may_panic(stmt: &Stmt, vars: &[Ty]) -> bool {
    let is_int = |v: &VarId| matches!(vars[v.0 as usize], Ty::Int { .. });
    match stmt {
        Stmt::Panic(..) | Stmt::Unwind => true,
        Stmt::Let(_, value) => match value {
            Value::Call(..) | Value::CallClosure(..) | Value::Borrow(..) => true,
            Value::Arith(op, a, _, _) => is_int(a) && !op.total(),
            Value::Neg(v, _) => is_int(v),
            _ => false,
        },
        _ => false,
    }
}

/// The variables a statement uses, each with whether it takes over the
/// reference: a call to a Hex function takes over what its parameters
/// own.
pub(crate) fn uses(stmt: &Stmt, modes: &Modes) -> Vec<(VarId, bool)> {
    match stmt {
        Stmt::Let(_, Value::Call(callee, args)) => (args.iter().enumerate())
            .map(|(i, v)| (*v, modes.owns(*callee, i)))
            .collect(),
        Stmt::Let(_, value) => value.uses(),
        Stmt::Assign(_, v) | Stmt::Return(v) | Stmt::SetGlobal(_, v) | Stmt::Free(v, _) => {
            vec![(*v, true)]
        }
        Stmt::Results(vars) => vars.iter().map(|v| (*v, true)).collect(),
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

/// What is live around each statement of a list, and of every list inside
/// them, worked out once: the passes that walk the statements ask it
/// instead of working out what is live below each statement again, which
/// took as long as the statements it holds, once for each level of an
/// `else if` chain.
pub(crate) struct Flow {
    /// What is live before each statement, and after the last.
    pub(crate) before: Vec<Live>,
    /// What is live after each statement: for a jump, where it goes, and
    /// for what never goes on, nothing.
    pub(crate) after: Vec<Live>,
    /// The flow of what is inside each statement.
    pub(crate) inside: Vec<Inside>,
}

/// The flow of the lists inside one statement.
pub(crate) enum Inside {
    Plain,
    If {
        then: Flow,
        else_: Flow,
    },
    /// `head` is live at the start of the loop.
    Loop {
        head: Live,
        body: Flow,
        step: Flow,
    },
    Block(Flow),
}

impl Flow {
    /// The flow of `stmts`, when `out` is live after them; `loops` is
    /// where the jumps in them go.
    pub(crate) fn of(stmts: &[Stmt], out: &Live, loops: &[Target]) -> Flow {
        let mut before = vec![Live::new(); stmts.len() + 1];
        before[stmts.len()] = out.clone();
        let mut after = vec![Live::new(); stmts.len()];
        let mut inside = Vec::new();
        inside.resize_with(stmts.len(), || Inside::Plain);
        for (i, stmt) in stmts.iter().enumerate().rev() {
            after[i] = match stmt {
                Stmt::Return(_) | Stmt::Panic(..) | Stmt::Unwind | Stmt::Unreachable => Live::new(),
                Stmt::Break | Stmt::Continue | Stmt::Exit(_) => target(stmt, loops),
                _ => before[i + 1].clone(),
            };
            let (live, parts) = match stmt {
                Stmt::If { then, else_, .. } => {
                    let t = Flow::of(then, &after[i], loops);
                    let e = Flow::of(else_, &after[i], loops);
                    let mut live = t.before[0].clone();
                    live.extend(e.before[0].iter().copied());
                    (live, Inside::If { then: t, else_: e })
                }
                Stmt::Loop { body, step, .. } => {
                    let (head, next) = loop_head(body, step, &after[i], loops);
                    let mut nested = loops.to_vec();
                    nested.push(Target::Loop {
                        exit: after[i].clone(),
                        next: next.clone(),
                    });
                    let b = Flow::of(body, &next, &nested);
                    let s = Flow::of(step, &head, &nested);
                    (
                        head.clone(),
                        Inside::Loop {
                            head,
                            body: b,
                            step: s,
                        },
                    )
                }
                Stmt::Block { label, body } => {
                    let mut nested = loops.to_vec();
                    nested.push(Target::Block {
                        label: *label,
                        exit: after[i].clone(),
                    });
                    let b = Flow::of(body, &after[i], &nested);
                    (b.before[0].clone(), Inside::Block(b))
                }
                _ => {
                    before[i] = live_before(stmt, &after[i], loops);
                    continue;
                }
            };
            let mut live = live;
            live.extend(uses(stmt, &Modes::default()).into_iter().map(|(v, _)| v));
            before[i] = live;
            inside[i] = parts;
        }
        Flow {
            before,
            after,
            inside,
        }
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

pub(crate) fn live_before(stmt: &Stmt, after: &Live, loops: &[Target]) -> Live {
    #[cfg(test)]
    VISITS.with(|visits| visits.set(visits.get() + 1));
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
        | Stmt::Shape(..)
        | Stmt::Free(..)
        | Stmt::OnPanic(_)
        | Stmt::Results(_)
        | Stmt::Cover(_) => {}
    }
    live.extend(uses(stmt, &Modes::default()).into_iter().map(|(v, _)| v));
    live
}

/// The variables live at the start of a loop, and before its `step`.
pub(crate) fn loop_head(
    body: &[Stmt],
    step: &[Stmt],
    exit: &Live,
    loops: &[Target],
) -> (Live, Live) {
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

fn insert_block(stmts: &[Stmt], flow: &Flow, cx: &Cx) -> Vec<Stmt> {
    let mut body = Vec::new();
    for (i, stmt) in stmts.iter().enumerate() {
        // What is live after the statement: for a jump, what is live where
        // it goes, not after it in this block.
        let after = &flow.after[i];
        match (stmt, &flow.inside[i]) {
            (Stmt::If { cond, then, else_ }, Inside::If { then: t, else_: e }) => {
                let before = &flow.before[i];
                let branch = |stmts: &[Stmt], flow: &Flow| {
                    let start = &flow.before[0];
                    let mut out: Vec<Stmt> = before
                        .iter()
                        .filter(|v| cx.owns(v) && !start.contains(v) && *v != cond)
                        .map(|v| Stmt::Dec(*v))
                        .collect();
                    out.extend(insert_block(stmts, flow, cx));
                    out
                };
                body.push(Stmt::If {
                    cond: *cond,
                    then: branch(then, t),
                    else_: branch(else_, e),
                });
                continue;
            }
            (
                Stmt::Loop {
                    body: inner,
                    step,
                    charge,
                    ..
                },
                Inside::Loop {
                    head,
                    body: b,
                    step: s,
                    ..
                },
            ) => {
                body.push(Stmt::Loop {
                    body: insert_block(inner, b, cx),
                    step: insert_block(step, s, cx),
                    // What each round starts with, released if the task is
                    // cancelled at its budget point.
                    held: head.iter().filter(|v| cx.owns(v)).copied().collect(),
                    charge: *charge,
                });
                continue;
            }
            (Stmt::Block { label, body: inner }, Inside::Block(b)) => {
                body.push(Stmt::Block {
                    label: *label,
                    body: insert_block(inner, b, cx),
                });
                continue;
            }
            _ => {}
        }
        // A string used for the last time as the start of a new one is
        // handed over, to grow in place if nothing else holds it (R17).
        let in_place = match stmt {
            Stmt::Let(y, Value::Runtime(symbol, args)) => {
                match (crate::ir::in_place(symbol), &args[..]) {
                    (Some(taking), [first, rest @ ..])
                        if cx.owns(first)
                            && !cx.immortal.contains(first)
                            && !after.contains(first)
                            && !rest.contains(first) =>
                    {
                        Some(Stmt::Let(*y, Value::Runtime(taking, args.clone())))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let stmt = in_place.as_ref().unwrap_or(stmt);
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
            if cx.immortal.contains(v) {
                // Immortal: a use that consumes it takes over nothing.
                continue;
            }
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
            Stmt::Let(y, Value::Unbox(x)) if cx.borrowed.contains(y) => {
                Stmt::Let(*y, Value::Peek(*x, 0))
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
    use crate::ir::{ArithOp, Charge, Const, FuncId, LocId, Location, Program, StrId, Value};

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
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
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
    fn a_parameter_set_once_is_not_a_copy() {
        // `p = p.next`, with `p` a parameter the function owns: `p` came
        // with a value, which is released once its field is read, and it is
        // not lent by itself, which `lend_reads` looped on for ever.
        let v = VarId;
        let body = vec![
            Stmt::Let(v(1), Value::Field(v(0), 0)),
            Stmt::Assign(v(0), v(1)),
            Stmt::Let(v(2), Value::Runtime("log", vec![v(0)])),
            Stmt::Return(v(2)),
        ];
        let vars = vec![Ty::Obj, Ty::Obj, Ty::Unit];
        insta::assert_snapshot!(show(function(vec![v(0)], vars, body)), @r"
        fn f(v0: obj) -> unit {
          v1: obj = field v0.0
          dec v0
          v0 = v1
          v2: unit = runtime log(v0)
          dec v0
          return v2
        }
        ");
    }

    #[test]
    fn a_variable_set_to_itself_is_left_alone() {
        let v = VarId;
        let mut body = vec![
            Stmt::Assign(v(0), v(0)),
            Stmt::If {
                cond: v(1),
                then: vec![Stmt::Assign(v(0), v(0)), Stmt::Assign(v(0), v(2))],
                else_: Vec::new(),
            },
        ];
        drop_self_copies(&mut body);
        assert!(matches!(
            body.as_slice(),
            [Stmt::If { then, .. }] if matches!(then.as_slice(), [Stmt::Assign(_, VarId(2))])
        ));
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
            strings: vec![b"s".to_vec()],
            ..Program::default()
        };
        insert_all(&mut program, &HashSet::new(), false);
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
                            alloc: Alloc::Heap,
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
    fn what_a_box_holds_is_lent_while_nothing_changes_it() {
        // `text` prints an element of what the box in its parameter holds,
        // which the runtime does without other code of the program.
        // `call` calls a closure meanwhile, `give` a function, and `run`
        // has the runtime call one: those may put another value in the
        // box, so what was read gets a reference.
        let (v, o, i, u) = (
            VarId,
            Ty::Obj,
            Ty::Int {
                bits: 64,
                signed: true,
            },
            Ty::Unit,
        );
        let read = || {
            vec![
                Stmt::Let(v(2), Value::Unbox(v(0))),
                Stmt::Let(v(3), Value::Const(Const::Int(0))),
                Stmt::Let(v(4), Value::Element(v(2), v(3))),
            ]
        };
        let body = |middle: Value| {
            let mut body = read();
            body.push(Stmt::Let(v(5), middle));
            body.push(Stmt::Let(
                v(6),
                Value::Runtime("hex_console_log_string", vec![v(4)]),
            ));
            body.push(Stmt::Return(v(6)));
            body
        };
        let functions = vec![
            named(
                "both",
                &[o, o],
                &[i],
                vec![Stmt::Let(v(2), Value::Length(v(0))), Stmt::Return(v(2))],
            ),
            named("text", &[o, o], &[o, i, o, i, u], body(Value::Length(v(2)))),
            named(
                "call",
                &[o, o],
                &[o, i, o, i, u],
                body(Value::CallClosure(v(1), vec![])),
            ),
            named(
                "give",
                &[o, o],
                &[o, i, o, i, u],
                body(Value::Call(FuncId(0), vec![v(1), v(2)])),
            ),
            named(
                "run",
                &[o, o],
                &[o, i, o, i, u],
                body(Value::Runtime("hex_task_isolate", vec![v(1), v(3)])),
            ),
        ];
        insta::assert_snapshot!(counted(functions), @r#"
        str0 = "s"

        fn both(v0: borrowed obj, v1: borrowed obj) -> unit {
          v2: i64 = length v0
          return v2
        }

        fn text(v0: borrowed obj, v1: borrowed obj) -> unit {
          v2: obj = peek v0.0
          v3: i64 = 0
          v4: obj = peek v2[v3]
          v5: i64 = length v2
          v6: unit = runtime hex_console_log_string(v4)
          return v6
        }

        fn call(v0: borrowed obj, v1: obj) -> unit {
          v2: obj = peek v0.0
          v3: i64 = 0
          v4: obj = element v2[v3]
          on panic dec v4
          v5: i64 = call closure v1()
          v6: unit = runtime hex_console_log_string(v4)
          dec v4
          return v6
        }

        fn give(v0: borrowed obj, v1: borrowed obj) -> unit {
          v2: obj = unbox v0
          v3: i64 = 0
          v4: obj = element v2[v3]
          on panic dec v2, v4
          v5: i64 = call both(v1, v2)
          dec v2
          v6: unit = runtime hex_console_log_string(v4)
          dec v4
          return v6
        }

        fn run(v0: borrowed obj, v1: obj) -> unit {
          v2: obj = peek v0.0
          v3: i64 = 0
          v4: obj = element v2[v3]
          v5: i64 = runtime hex_task_isolate(v1, v3)
          v6: unit = runtime hex_console_log_string(v4)
          dec v4
          return v6
        }
        "#);
    }

    #[test]
    fn what_the_runtime_runs_is_not_in_the_list_of_what_runs_no_code() {
        // Every function of the runtime whose name starts as one in the
        // list: none takes a closure or the address of a function.
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../hex-runtime/src");
        let mut texts = Vec::new();
        walk(std::path::Path::new(root), &mut texts);
        let (mut quiet, mut run) = (0, Vec::new());
        for text in &texts {
            for (at, _) in text.match_indices("fn hex_") {
                let rest = &text[at + 3..];
                let name = rest.split(['(', '<']).next().unwrap();
                let Some(end) = rest.find('{') else { continue };
                // For the bridge to Rust alone: what it takes frees the
                // buffer of a `Vec<u8>`, and is no code of a program.
                if name == "hex_bytes_take" {
                    continue;
                }
                let takes = &rest[name.len()..end];
                let runs = ["Func", "Call", "DropFn", "Opaque", "Main", "Release", "fn("]
                    .iter()
                    .any(|ty| takes.contains(ty))
                    || ["code:", "call:", "run:"]
                        .iter()
                        .any(|arg| takes.contains(arg));
                if runs {
                    run.push(name);
                }
                if RUNS_NO_CODE.iter().any(|start| name.starts_with(start)) {
                    quiet += 1;
                    assert!(!runs, "{name} takes code to run, and is in RUNS_NO_CODE");
                }
            }
        }
        // The patterns find what they are for.
        assert!(quiet > 50, "{quiet}");
        for name in ["hex_task_isolate", "hex_fs_memory_run", "hex_test_add"] {
            assert!(run.contains(&name), "{name} is not among {run:?}");
        }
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
                            alloc: Alloc::Heap,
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
    fn dead_objects_are_rebuilt_in_their_memory() {
        // T84: `rebuild` reads its node and rebuilds it in one branch,
        // after a call that may panic, so the token is listed then; the
        // other branch releases it. Resetting `t` makes it owned. `peeked`
        // reads a node from a borrowed parameter, never unique, so its
        // reset is left out. `looped` resets what each round makes.
        let (v, o, i, b, u) = (
            VarId,
            Ty::Obj,
            Ty::Int {
                bits: 64,
                signed: true,
            },
            Ty::Bool,
            Ty::Unit,
        );
        let construct = |fields: Vec<VarId>| Value::Construct {
            tag: 1,
            fields,
            drop: None,
            alloc: Alloc::Heap,
        };
        let rebuild = named(
            "rebuild",
            &[o, b],
            &[o, i, o, o],
            vec![
                Stmt::Shape(v(0), None, vec![o, i]),
                Stmt::Let(v(2), Value::Field(v(0), 0)),
                Stmt::Let(v(3), Value::Field(v(0), 1)),
                Stmt::If {
                    cond: v(1),
                    then: vec![
                        Stmt::Let(v(4), Value::Call(FuncId(0), vec![v(2), v(1)])),
                        Stmt::Let(v(5), construct(vec![v(4), v(3)])),
                        Stmt::Return(v(5)),
                    ],
                    else_: vec![Stmt::Return(v(2))],
                },
            ],
        );
        let peeked = named(
            "peeked",
            &[o],
            &[o, o, o],
            vec![
                Stmt::Let(v(1), Value::Field(v(0), 0)),
                Stmt::Shape(v(1), None, vec![o]),
                Stmt::Let(v(2), Value::Field(v(1), 0)),
                Stmt::Let(v(3), construct(vec![v(2)])),
                Stmt::Return(v(3)),
            ],
        );
        let looped = named(
            "looped",
            &[],
            &[o, i, o, u, u],
            vec![
                Stmt::Loop {
                    body: vec![
                        Stmt::Let(v(0), Value::Call(FuncId(3), Vec::new())),
                        Stmt::Shape(v(0), None, vec![i]),
                        Stmt::Let(v(1), Value::Field(v(0), 0)),
                        Stmt::Let(v(2), construct(vec![v(1)])),
                        Stmt::Let(v(3), Value::Runtime("log", vec![v(2)])),
                        Stmt::Break,
                    ],
                    step: Vec::new(),
                    held: Vec::new(),
                    charge: Charge::One,
                },
                Stmt::Let(v(4), Value::Const(Const::Unit)),
                Stmt::Return(v(4)),
            ],
        );
        let make = named(
            "make",
            &[],
            &[o],
            vec![
                Stmt::Let(v(0), Value::Const(Const::Str(StrId(0)))),
                Stmt::Return(v(0)),
            ],
        );
        insta::assert_snapshot!(counted(vec![rebuild, peeked, looped, make]), @r#"
        str0 = "s"

        fn rebuild(v0: obj, v1: bool) -> unit {
          v2: obj = peek v0.0
          v3: i64 = field v0.1
          v7: bool = runtime hex_is_unique(v0)
          if v7 {
            v6: obj = emptied v0
          } else {
            inc v2
            dec v0
            v6: obj = no memory
          }
          if v1 {
            on panic dec v6
            v4: obj = call rebuild(v2, v1)
            v5: obj = construct #1(v4, v3) in v6
            return v5
          } else {
            dec v6
            return v2
          }
        }

        fn peeked(v0: borrowed obj) -> unit {
          v1: obj = peek v0.0
          v2: obj = peek v1.0
          inc v2
          v3: obj = construct #1(v2)
          return v3
        }

        fn looped() -> unit {
          loop {
            v0: obj = call make()
            v1: i64 = field v0.0
            v6: bool = runtime hex_is_unique(v0)
            if v6 {
              v5: obj = emptied v0
            } else {
              dec v0
              v5: obj = no memory
            }
            v2: obj = construct #1(v1) in v5
            v3: unit = runtime log(v2)
            dec v2
            break
          }
          v4: unit = ()
          return v4
        }

        fn make() -> unit {
          v0: obj = str0
          return v0
        }
        "#);
    }

    #[test]
    fn a_shape_is_forgotten_after_a_branch_that_sets_the_variable() {
        // Each of the three is set again where it may not be the last thing
        // that happens to it: none is released, nor its memory used again, as
        // the object it was before.
        let (v, o) = (VarId, Ty::Obj);
        let build = |x: u32| {
            let value = Value::Construct {
                tag: 0,
                fields: vec![v(3)],
                drop: None,
                alloc: Alloc::Heap,
            };
            Stmt::Let(v(x), value)
        };
        let another = |x: u32| vec![Stmt::Assign(v(x), v(4))];
        let body = vec![
            Stmt::Shape(v(0), None, vec![o]),
            Stmt::Shape(v(1), None, vec![o]),
            Stmt::Shape(v(2), None, vec![o]),
            Stmt::If {
                cond: v(5),
                then: another(0),
                else_: Vec::new(),
            },
            Stmt::Block {
                label: 0,
                body: vec![Stmt::If {
                    cond: v(5),
                    then: vec![Stmt::Exit(0)],
                    else_: another(1),
                }],
            },
            Stmt::Let(v(6), Value::Runtime("log", vec![v(0)])),
            Stmt::Let(v(7), Value::Runtime("log", vec![v(1)])),
            Stmt::Let(v(8), Value::Runtime("log", vec![v(2)])),
            build(9),
            build(10),
            Stmt::Let(v(11), Value::Runtime("log", vec![v(10)])),
            Stmt::Return(v(9)),
        ];
        let u = Ty::Unit;
        let vars = vec![o, o, o, o, o, Ty::Bool, u, u, u, o, o, u];
        let mut f = function((0..6).map(v).collect(), vars, body);
        reuse(&mut f);
        insert(&mut f, &Modes::default());
        let program = Program {
            functions: vec![f],
            ..Program::default()
        };
        insta::assert_snapshot!(program.to_string(), @r#"
fn f(v0: obj, v1: obj, v2: obj, v3: obj, v4: obj, v5: bool) -> unit {
  if v5 {
    v13: bool = runtime hex_is_unique(v0)
    if v13 {
      dec v0.0
      free v0
    } else {
      dec v0
    }
    inc v4
    v0 = v4
  }
  b0: {
    if v5 {
      dec v4
      exit b0
    } else {
      v14: bool = runtime hex_is_unique(v1)
      if v14 {
        dec v1.0
        free v1
      } else {
        dec v1
      }
      v1 = v4
    }
  }
  v6: unit = runtime log(v0)
  dec v0
  v7: unit = runtime log(v1)
  dec v1
  v8: unit = runtime log(v2)
  v15: bool = runtime hex_is_unique(v2)
  if v15 {
    dec v2.0
    v12: obj = emptied v2
  } else {
    dec v2
    v12: obj = no memory
  }
  inc v3
  v9: obj = construct #0(v3) in v12
  v10: obj = construct #0(v3)
  v11: unit = runtime log(v10)
  dec v10
  return v9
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
        let pair = || Stmt::Shape(v(0), None, vec![o, o]);
        let body = vec![
            pair(),
            Stmt::Let(v(1), Value::Field(v(0), 0)),
            Stmt::Let(v(2), Value::Runtime("log", vec![v(1)])),
            Stmt::Shape(v(3), None, vec![o]),
            Stmt::Let(v(4), Value::Field(v(3), 0)),
            Stmt::Let(
                v(5),
                Value::Construct {
                    tag: 0,
                    fields: vec![v(4)],
                    drop: None,
                    alloc: Alloc::Heap,
                },
            ),
            Stmt::Let(v(6), Value::Runtime("log", vec![v(3)])),
            Stmt::Shape(v(7), None, Vec::new()),
            Stmt::Loop {
                body: vec![
                    Stmt::Let(v(8), Value::Runtime("log", vec![v(7)])),
                    Stmt::Let(v(7), Value::Const(Const::Str(StrId(0)))),
                    Stmt::Break,
                ],
                step: Vec::new(),
                held: Vec::new(),
                charge: Charge::One,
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
            strings: vec![b"s".to_vec()],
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
            Stmt::Shape(v(0), None, vec![o]),
            Stmt::Let(v(1), Value::Field(v(0), 0)),
            Stmt::Let(v(2), Value::Borrow(FuncId(0), vec![v(0)])),
            Stmt::Shape(v(3), None, vec![o, o]),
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

    /// B5 (D241): what is live was worked out below each statement again
    /// for every level of an `else if` chain, so a chain of N levels took
    /// N² steps: a `switch` of 1,000 arms more than a minute.
    #[test]
    fn an_else_if_chain_is_looked_at_a_few_times_not_once_per_level() {
        let v = VarId;
        let levels: usize = 400;
        let mut body = vec![Stmt::Return(v(1))];
        for _ in 0..levels {
            body = vec![Stmt::If {
                cond: v(0),
                then: vec![
                    Stmt::Let(v(1), Value::Const(Const::Bool(true))),
                    Stmt::Return(v(1)),
                ],
                else_: body,
            }];
        }
        let mut f = function(vec![v(0)], vec![Ty::Bool, Ty::Bool], body);
        VISITS.with(|visits| visits.set(0));
        insert(&mut f, &Modes::default());
        let visits = VISITS.with(|visits| visits.get());
        // Each statement a few times, for the passes that work out what is
        // live: far under the 80,000 and more of one look per level.
        let statements = 3 * levels;
        assert!(
            visits < 8 * statements,
            "{visits} looks at {statements} statements"
        );
    }
}
