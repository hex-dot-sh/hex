//! Escape analysis (T86; overview, Memory model 5): an object a
//! constructor builds that never leaves its function goes in the
//! function's stack frame instead of the heap.
//!
//! A stack object looks like any other: a header with a count of 1 and its
//! drop function, so `inc`, `dec`, copy-on-write, `on panic` and
//! cancellation count it as they count the rest. Its size is 0, so the
//! release that brings its count to zero runs its drop function, releasing
//! its fields, and frees nothing ([`hex_runtime::object::Header::size`]).
//! What makes this safe is that nothing outside the frame ever holds it,
//! so its last release happens before the function returns or unwinds.
//!
//! The object of a constructor, and of every variable an assignment joins
//! to the constructor's (`y = x`, its family), stays in the function when
//! the family is only read (`field`, `tag`, the derived Eq, Ord and Show),
//! changed in place (`store` after copy-on-write found it unique), and
//! passed to parameters that stay. It leaves when the family gives it to
//! anything that takes it over (a call that owns the parameter, `return`,
//! a constructor, a store, a closure call, `reset`), to a runtime function
//! (which may keep it: `Array.push` adds a reference and stores it), or to
//! a borrowed parameter that does not stay.
//!
//! A borrowed parameter (T82) stays when, in its function, its family only
//! does the same; [`Stays::infer`] starts with every borrowed parameter
//! staying and drops those that do not, round the whole program until
//! nothing changes, as [`Modes::infer`] does.
//!
//! The objects that stay whatever the functions called do with their
//! arguments are found first, before [`crate::rc::reuse`] (T200,
//! [`place_local`]): reuse leaves them alone, so an object built and read
//! in one function is in the frame, not in the memory of one that died
//! before it. The others are found once the parameters each function
//! borrows are known.
//!
//! Each constructor has one slot in the frame, which a loop uses again in
//! each round, so one in a loop goes on the stack only when no variable of
//! its family is live where it runs: the object of the round before is
//! released by then. A closure is never on the stack: each call takes it
//! over (D64). Objects are at most [`MAX_OBJECT`] bytes and a function's at
//! most [`MAX_FRAME`] in all, well inside the room a function may use when
//! it starts (`RED_ZONE`, D46), so the 1 MB stack of a task stays safe.

use std::collections::HashSet;

use hex_runtime::object::HEADER_SIZE;

use crate::ir::{Alloc, FuncId, Function, Program, Stmt, Ty, Value, VarId};
use crate::rc::{each_block, live_before, loop_head, uses, Live, Modes, Target};

/// The largest object put on the stack, header included, in bytes.
pub const MAX_OBJECT: u32 = 256;

/// The most a function puts on the stack, in bytes.
pub const MAX_FRAME: u32 = 1024;

/// Puts on the stack the objects that never leave their function, in all
/// but the uncounted functions, given the parameters each borrows.
pub fn place_on_stack(program: &mut Program, modes: &Modes, uncounted: &HashSet<FuncId>) {
    let stays = Stays::infer(program, modes, uncounted);
    for (i, function) in program.functions.iter_mut().enumerate() {
        if !uncounted.contains(&FuncId(i as u32)) {
            place(function, modes, &stays);
        }
    }
}

/// Which borrowed parameters never let their argument out of the call.
#[derive(Debug, Default)]
pub struct Stays {
    /// By function, then by parameter.
    stays: Vec<Vec<bool>>,
    /// The uncounted functions that call a counted one through a borrow,
    /// themselves or through others: the derived functions that reach an
    /// `impl`'s operation (T101), which may let an argument out.
    reaching: HashSet<FuncId>,
    /// Nothing is known of any function yet ([`place_local`]): every
    /// uncounted one may let an argument out.
    unknown: bool,
}

impl Stays {
    /// Whether parameter `index` of `function` keeps its argument in the
    /// call.
    pub fn stays(&self, function: FuncId, index: usize) -> bool {
        (self.stays.get(function.0 as usize))
            .and_then(|params| params.get(index))
            .copied()
            .unwrap_or(false)
    }

    /// Whether a borrowing call of `function` may let its arguments out.
    fn reaches(&self, function: FuncId) -> bool {
        self.unknown || self.reaching.contains(&function)
    }

    /// The parameters that stay (see the module).
    pub fn infer(program: &Program, modes: &Modes, uncounted: &HashSet<FuncId>) -> Stays {
        let functions = &program.functions;
        let mut reaching = HashSet::new();
        loop {
            let before = reaching.len();
            for &id in uncounted {
                each_block(&functions[id.0 as usize].body, &mut |stmts| {
                    for stmt in stmts {
                        if let Stmt::Let(_, Value::Borrow(callee, _)) = stmt {
                            if !uncounted.contains(callee) || reaching.contains(callee) {
                                reaching.insert(id);
                            }
                        }
                    }
                });
            }
            if reaching.len() == before {
                break;
            }
        }
        let mut stays = Stays {
            reaching,
            unknown: false,
            stays: (functions.iter().enumerate())
                .map(|(i, function)| {
                    let id = FuncId(i as u32);
                    (function.params.iter().enumerate())
                        .map(|(k, p)| {
                            !uncounted.contains(&id)
                                && !modes.owns(id, k)
                                && function.vars[p.0 as usize] == Ty::Obj
                        })
                        .collect()
                })
                .collect(),
        };
        loop {
            let mut leave = Vec::new();
            for (i, function) in functions.iter().enumerate() {
                let id = FuncId(i as u32);
                if !stays.stays[i].contains(&true) {
                    continue;
                }
                let family = Families::of(function);
                let out = family.let_out(function, modes, &stays);
                for (k, p) in function.params.iter().enumerate() {
                    if stays.stays(id, k) && out.contains(&family.root(*p)) {
                        leave.push((i, k));
                    }
                }
            }
            if leave.is_empty() {
                return stays;
            }
            for (i, k) in leave {
                stays.stays[i][k] = false;
            }
        }
    }
}

/// The variables of a function grouped by the assignments between them:
/// each family may hold the same object.
struct Families {
    parent: Vec<usize>,
}

impl Families {
    fn of(function: &Function) -> Families {
        let mut families = Families {
            parent: (0..function.vars.len()).collect(),
        };
        each_block(&function.body, &mut |stmts| {
            for stmt in stmts {
                if let Stmt::Assign(y, x) = stmt {
                    if function.vars[x.0 as usize] == Ty::Obj {
                        families.join(*x, *y);
                    }
                }
            }
        });
        families
    }

    fn find(&mut self, v: usize) -> usize {
        let mut v = v;
        while self.parent[v] != v {
            self.parent[v] = self.parent[self.parent[v]];
            v = self.parent[v];
        }
        v
    }

    fn join(&mut self, a: VarId, b: VarId) {
        let (a, b) = (self.find(a.0 as usize), self.find(b.0 as usize));
        self.parent[a] = b;
    }

    /// The family of `v`, by one of its variables.
    fn root(&self, v: VarId) -> usize {
        let mut v = v.0 as usize;
        while self.parent[v] != v {
            v = self.parent[v];
        }
        v
    }

    /// The families whose objects `function` lets out: those of its
    /// parameters, which come from outside, and of every variable a
    /// statement lets out ([`let_out`]).
    fn let_out(&self, function: &Function, modes: &Modes, stays: &Stays) -> HashSet<usize> {
        let mut out = HashSet::new();
        each_block(&function.body, &mut |stmts| {
            for stmt in stmts {
                for v in let_out(stmt, modes, stays) {
                    if function.vars[v.0 as usize] == Ty::Obj {
                        out.insert(self.root(v));
                    }
                }
            }
        });
        out
    }
}

/// The variables whose object `stmt` lets out of its function (see the
/// module). An assignment lets out nothing: it joins two families.
fn let_out(stmt: &Stmt, modes: &Modes, stays: &Stays) -> Vec<VarId> {
    match stmt {
        Stmt::Assign(..) => Vec::new(),
        Stmt::Let(_, Value::Call(callee, args)) => (args.iter().enumerate())
            .filter(|(i, _)| modes.owns(*callee, *i) || !stays.stays(*callee, *i))
            .map(|(_, v)| *v)
            .collect(),
        // Copy-on-write's check reads the count only.
        Stmt::Let(_, Value::Runtime("hex_is_unique", _)) => Vec::new(),
        Stmt::Let(_, Value::Runtime(_, args)) => args.clone(),
        // The derived Eq, Ord and Show only read, unless they reach the
        // operation of an `impl` (T101).
        Stmt::Let(_, Value::Borrow(callee, args)) if stays.reaches(*callee) => args.clone(),
        Stmt::Let(_, Value::Borrow(..)) => Vec::new(),
        _ => (uses(stmt, modes).into_iter())
            .filter(|(_, consumed)| *consumed)
            .map(|(v, _)| v)
            .collect(),
    }
}

/// The size of the object of a constructor of `fields`, header included.
fn object_size(fields: &[VarId], vars: &[Ty]) -> u32 {
    let slots: u32 = (fields.iter())
        .map(|f| match vars[f.0 as usize] {
            Ty::Int { bits: 128, .. } => 2,
            _ => 1,
        })
        .sum();
    HEADER_SIZE as u32 + 8 + 8 * slots
}

/// Puts on the stack the constructors of `function` whose objects stay in
/// it whatever the functions it calls do with their arguments: the
/// objects it only reads and changes itself. Gives the variables that may
/// hold one of them.
///
/// This comes before [`crate::rc::reuse`] (T200), which leaves those
/// variables alone: an object in the frame costs nothing, so its memory is
/// not worth keeping for the next constructor, and that constructor, if
/// its object stays too, is better off in the frame than in the memory of
/// another. Before a function's calls were replaced by what they call,
/// hardly an object was built and read in one function.
pub(crate) fn place_local(function: &mut Function) -> Live {
    let unknown = Stays {
        unknown: true,
        ..Stays::default()
    };
    place(function, &Modes::default(), &unknown)
}

/// Puts on the stack the constructors of `function` whose objects stay in
/// it, as long as there is room, and gives the variables that may hold
/// one of them.
fn place(function: &mut Function, modes: &Modes, stays: &Stays) -> Live {
    let mut sites: Vec<(VarId, u32)> = Vec::new();
    let mut room = MAX_FRAME;
    each_block(&function.body, &mut |stmts| {
        for stmt in stmts {
            if let Stmt::Let(x, Value::Construct { fields, alloc, .. }) = stmt {
                let size = object_size(fields, &function.vars);
                match alloc {
                    Alloc::Heap if size <= MAX_OBJECT => sites.push((*x, size)),
                    // What [`place_local`] put there.
                    Alloc::Stack => room = room.saturating_sub(size),
                    _ => {}
                }
            }
        }
    });
    if sites.is_empty() {
        return Live::new();
    }
    let families = Families::of(function);
    let mut out = families.let_out(function, modes, stays);
    out.extend(function.params.iter().map(|p| families.root(*p)));
    let candidates: HashSet<VarId> = (sites.iter())
        .filter(|(x, _)| !out.contains(&families.root(*x)))
        .map(|(x, _)| *x)
        .collect();
    if candidates.is_empty() {
        return Live::new();
    }
    let mut reused = HashSet::new();
    in_loops(
        &function.body,
        &Live::new(),
        &[],
        false,
        &families,
        &candidates,
        &mut reused,
    );
    let mut stack = HashSet::new();
    for (x, size) in sites {
        if candidates.contains(&x) && !reused.contains(&x) && size <= room {
            room -= size;
            stack.insert(x);
        }
    }
    mark(&mut function.body, &stack);
    let placed: HashSet<usize> = stack.iter().map(|x| families.root(*x)).collect();
    (0..function.vars.len() as u32)
        .map(VarId)
        .filter(|v| placed.contains(&families.root(*v)))
        .collect()
}

/// Adds to `reused` the constructors among `sites` that run in a loop
/// while a variable of their family is live: the object of the round
/// before, in the same slot, would still be in use.
fn in_loops(
    stmts: &[Stmt],
    out: &Live,
    loops: &[Target],
    looped: bool,
    families: &Families,
    sites: &HashSet<VarId>,
    reused: &mut HashSet<VarId>,
) {
    let mut before = vec![out.clone(); stmts.len() + 1];
    for i in (0..stmts.len()).rev() {
        before[i] = live_before(&stmts[i], &before[i + 1], loops);
    }
    for (i, stmt) in stmts.iter().enumerate() {
        let after = &before[i + 1];
        match stmt {
            Stmt::Let(x, Value::Construct { .. }) if looped && sites.contains(x) => {
                let family = families.root(*x);
                if before[i].iter().any(|v| families.root(*v) == family) {
                    reused.insert(*x);
                }
            }
            Stmt::If { then, else_, .. } => {
                in_loops(then, after, loops, looped, families, sites, reused);
                in_loops(else_, after, loops, looped, families, sites, reused);
            }
            Stmt::Block { label, body } => {
                let mut nested = loops.to_vec();
                nested.push(Target::Block {
                    label: *label,
                    exit: after.clone(),
                });
                in_loops(body, after, &nested, looped, families, sites, reused);
            }
            Stmt::Loop { body, step, .. } => {
                let (head, next) = loop_head(body, step, after, loops);
                let mut nested = loops.to_vec();
                nested.push(Target::Loop {
                    exit: after.clone(),
                    next: next.clone(),
                });
                in_loops(body, &next, &nested, true, families, sites, reused);
                in_loops(step, &head, &nested, true, families, sites, reused);
            }
            _ => {}
        }
    }
}

/// Has the constructors of the variables in `stack` build on the stack.
fn mark(stmts: &mut [Stmt], stack: &HashSet<VarId>) {
    for stmt in stmts {
        match stmt {
            Stmt::Let(x, Value::Construct { alloc, .. }) if stack.contains(x) => {
                *alloc = Alloc::Stack;
            }
            Stmt::If { then, else_, .. } => {
                mark(then, stack);
                mark(else_, stack);
            }
            Stmt::Loop { body, step, .. } => {
                mark(body, stack);
                mark(step, stack);
            }
            Stmt::Block { body, .. } => mark(body, stack),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Const, Conv};

    fn named(name: &str, params: &[Ty], vars: &[Ty], body: Vec<Stmt>) -> Function {
        let mut all = params.to_vec();
        all.extend_from_slice(vars);
        Function {
            name: name.to_string(),
            export: None,
            conv: Conv::Hex,
            params: (0..params.len() as u32).map(VarId).collect(),
            ret: Ty::Unit,
            vars: all,
            body,
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
        }
    }

    fn construct(fields: Vec<VarId>) -> Value {
        Value::Construct {
            tag: 0,
            fields,
            drop: None,
            alloc: Alloc::Heap,
        }
    }

    /// Where each constructor builds, as `function vN stack|heap`, once
    /// the program is counted.
    fn placed(functions: Vec<Function>) -> Vec<String> {
        let mut program = Program {
            functions,
            ..Program::default()
        };
        crate::rc::insert_all(&mut program, &HashSet::new());
        let mut found = Vec::new();
        for function in &program.functions {
            each_block(&function.body, &mut |stmts| {
                for stmt in stmts {
                    if let Stmt::Let(x, Value::Construct { alloc, .. }) = stmt {
                        let place = if *alloc == Alloc::Stack {
                            "stack"
                        } else {
                            "heap"
                        };
                        found.push(format!("{} v{} {place}", function.name, x.0));
                    }
                }
            });
        }
        found
    }

    #[test]
    fn objects_that_stay_go_on_the_stack() {
        // `read` only reads its parameter, which stays; `push` gives it to
        // a runtime function, which may keep it; `returned` and `logged`
        // let theirs out; `big` is over the size limit; in `looped`, `v3`
        // is built while the object of the round before is still read
        // after it, unlike `v8`, whose previous object is released first.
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
        let int = |x: u32| Stmt::Let(v(x), Value::Const(Const::Int(1)));
        let unit = |x: u32| Stmt::Let(v(x), Value::Const(Const::Unit));
        let read = named(
            "read",
            &[o],
            &[i],
            vec![Stmt::Let(v(1), Value::Field(v(0), 0)), Stmt::Return(v(1))],
        );
        let push = named(
            "push",
            &[o, o],
            &[u, u],
            vec![
                Stmt::Let(v(2), Value::Runtime("hex_array_push", vec![v(1), v(0)])),
                unit(3),
                Stmt::Return(v(3)),
            ],
        );
        let returned = named(
            "returned",
            &[],
            &[i, o],
            vec![
                int(0),
                Stmt::Let(v(1), construct(vec![v(0)])),
                Stmt::Return(v(1)),
            ],
        );
        let logged = named(
            "logged",
            &[],
            &[i, o, u],
            vec![
                int(0),
                Stmt::Let(v(1), construct(vec![v(0)])),
                Stmt::Let(v(2), Value::Runtime("log", vec![v(1)])),
                Stmt::Return(v(2)),
            ],
        );
        let caller = named(
            "caller",
            &[o],
            &[i, o, i, o, u, u],
            vec![
                int(1),
                Stmt::Let(v(2), construct(vec![v(1)])),
                Stmt::Let(v(3), Value::Call(FuncId(0), vec![v(2)])),
                Stmt::Let(v(4), construct(vec![v(1)])),
                Stmt::Let(v(5), Value::Call(FuncId(1), vec![v(4), v(0)])),
                unit(6),
                Stmt::Return(v(6)),
            ],
        );
        let wide: Vec<VarId> = std::iter::repeat_n(v(0), 30).collect();
        let big = named(
            "big",
            &[],
            &[i, o, i],
            vec![
                int(0),
                Stmt::Let(v(1), construct(wide)),
                Stmt::Let(v(2), Value::Field(v(1), 0)),
                Stmt::Return(v(2)),
            ],
        );
        let round = |site: u32, prev: u32, read_after: bool, cond: u32| {
            let use_prev = Stmt::Let(v(site + 1), Value::Call(FuncId(0), vec![v(prev)]));
            let mut body = Vec::new();
            if !read_after {
                body.push(use_prev.clone());
            }
            body.push(Stmt::Let(v(site), construct(vec![v(0)])));
            if read_after {
                body.push(use_prev);
            }
            body.push(Stmt::Assign(v(prev), v(site)));
            body.push(Stmt::If {
                cond: v(cond),
                then: vec![Stmt::Break],
                else_: Vec::new(),
            });
            Stmt::Loop {
                body,
                step: Vec::new(),
                held: Vec::new(),
                charge: crate::ir::Charge::One,
            }
        };
        let looped = named(
            "looped",
            &[b],
            &[i, o, o, o, i, o, o, o, i, i, u],
            vec![
                int(1),
                Stmt::Let(v(2), construct(vec![v(1)])),
                Stmt::Assign(v(3), v(2)),
                round(4, 3, true, 0),
                Stmt::Let(v(6), construct(vec![v(1)])),
                Stmt::Assign(v(7), v(6)),
                round(8, 7, false, 0),
                Stmt::Let(v(10), Value::Call(FuncId(0), vec![v(7)])),
                unit(11),
                Stmt::Return(v(11)),
            ],
        );
        let found = placed(vec![read, push, returned, logged, caller, big, looped]);
        assert_eq!(
            found,
            [
                "returned v1 heap",
                "logged v1 heap",
                "caller v2 stack",
                "caller v4 heap",
                "big v1 heap",
                "looped v2 stack",
                "looped v6 stack",
                "looped v4 heap",
                "looped v8 stack",
            ]
        );
    }
}
