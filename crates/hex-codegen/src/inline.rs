//! Inlining in the IR (T200), for a `--release` build.
//!
//! LLVM inlines small functions by itself, but only after the references
//! are counted, and it does not see through a closure: `Array.map(xs, x =>
//! x + k)` builds a closure object, and `map` calls its code through an
//! address read from it, once for each element. So this pass runs first,
//! on functions that count nothing yet, and [`crate::rc`] and
//! [`crate::escape`] then see one function where there were three: the
//! closure is never built, what it captured is read where it is, and an
//! object that only went from one of the functions to another stays in
//! the frame.
//!
//! Three things are put in place of a call:
//!
//! - a small function ([`SMALL`]);
//! - a function that calls one of its parameters, when the argument is a
//!   closure built in the caller ([`TAKES_CLOSURE`]): `Array.map`,
//!   `filter`, `reduce`, `forEach` and the like, and what passes its
//!   parameter on to one of them;
//! - the code of a closure built in the caller, where it is called
//!   ([`CODE`]). Code too large for that is called by name, not through
//!   its address.
//!
//! A function too large for that, which calls one of its parameters, and
//! is given a closure built in the caller, is called in a copy of its own
//! for that closure's code ([`Specs`], T258, D308): there the closure is
//! called by name, through a copy of its code that nothing calls through
//! an address, so [`crate::rc`] infers its parameters as any other's. An
//! element it only reads, such as the two a comparison of `toSorted`
//! gets, is then lent to it, not counted for it.
//!
//! A closure built in the caller is known by its variable, set once by a
//! constructor whose first field is the address of the code, and by the
//! variables set once to a copy of it. A read of what it captured is left
//! out, and what used it uses the variable that was captured. That
//! variable is set once too (one set more often is copied first), and it
//! was set before the closure was built, so wherever the closure is used
//! it still holds what the closure holds. Nothing stores into a closure. Once its code is in
//! place of a call, a closure nothing reads any more is not built at all
//! ([`sweep`]). And an object that then only this function reads and writes,
//! field by field, is not built either: its fields are variables
//! ([`unbox`]).
//!
//! # What stays as it was
//!
//! - **Tail calls** (§5): a call in tail position, `let r = call f(..);
//!   return r`, is replaced by the function's body with its `return`s as
//!   they are, so a tail call in it is still one. Anywhere else a `return`
//!   becomes `r = ..` and a jump out of the block the body is in.
//! - **Budget points and stack checks** (D30, D46): a function is never
//!   put inside itself, however many functions lie between, so every
//!   cycle of calls still enters a function, which is where the budget is
//!   counted and the stack checked. Loops keep their own budget points.
//! - **Who owns what**: a parameter its function only reads (T82) stands
//!   for the caller's variable itself. Any other becomes a variable of its
//!   own that takes the argument over, as the parameter did, so that
//!   copy-on-write in the body still sees a second reference where the
//!   caller keeps one.
//! - **When a value is released** (D31): never before the call it was
//!   given to, which is a use of it, as a channel's sender shows by
//!   closing its channel. So a parameter the body never reads is still
//!   bound to its argument, and a closure is only left out when its code
//!   is in place of a call, where what it captured is read.
//! - **A frame of its own** ([`OWN_FRAME`]): `Arena.scope` holds the
//!   guard of its arena while the closure it was given runs. On a panic
//!   the closure's frame releases what it allocated before the guard ends
//!   the arena; in one frame nothing orders the two.
//! - The functions that count nothing (the derived ones), those the
//!   runtime calls, and a debug build, which is for compiling fast.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::ir::{Alloc, Charge, Conv, FuncId, Function, Program, Stmt, Ty, Value, VarId};
use crate::rc::Modes;

/// The most statements of a function put in place of any call to it.
pub const SMALL: usize = 12;

/// The most statements of a function put in place of a call that gives it
/// a closure built in the caller, for a parameter it calls.
pub const TAKES_CLOSURE: usize = 64;

/// The most statements of a closure's code put in place of a call to the
/// closure.
pub const CODE: usize = 64;

/// The most statements one function grows by, on top of as many as it
/// has: a long function is given as much again.
pub const GROWTH: usize = 256;

/// How deep one call is replaced: a function in a function in a function.
/// A chain of `Iter` goes two deep for each stage, its function and the
/// closure it gives the stage before, so sixteen is a source, five
/// stages and what runs the chain (T156).
const DEPTH: usize = 16;

/// The runtime functions whose callers stay functions (see the module).
const OWN_FRAME: &[&str] = &["hex_arena_enter"];

/// The most statements of a function copied for the code of a closure it
/// is given ([`Specs`]).
pub const SPECIAL: usize = 1024;

/// The copies made of functions for the closures they are given (see the
/// module), each with a new id, after those of the program.
struct Specs {
    /// The id the next copy gets.
    next: u32,
    /// The copy of each function for a parameter it calls and the code of
    /// the closure given for it.
    callers: HashMap<(FuncId, usize, FuncId), FuncId>,
    /// The copy of each closure's code called by name.
    codes: HashMap<FuncId, FuncId>,
    /// What each copy is, by id.
    made: Vec<Spec>,
}

enum Spec {
    /// The code of a closure, called only by name.
    Code(FuncId),
    /// A function whose parameter `index` calls `code` by name.
    Caller {
        function: FuncId,
        index: usize,
        code: FuncId,
    },
}

impl Specs {
    fn id(&mut self, spec: Spec) -> FuncId {
        let id = FuncId(self.next);
        self.next += 1;
        self.made.push(spec);
        id
    }

    /// The copy of `function` whose parameter `index` is the closure of
    /// `code`.
    fn caller(&mut self, function: FuncId, index: usize, code: FuncId) -> FuncId {
        if let Some(id) = self.callers.get(&(function, index, code)) {
            return *id;
        }
        let copy = match self.codes.get(&code) {
            Some(copy) => *copy,
            None => {
                let copy = self.id(Spec::Code(code));
                self.codes.insert(code, copy);
                copy
            }
        };
        let id = self.id(Spec::Caller {
            function,
            index,
            code: copy,
        });
        self.callers.insert((function, index, code), id);
        id
    }

    /// Adds the copies to the program, in the order of their ids.
    fn add(self, program: &mut Program) -> Vec<Spec> {
        for spec in &self.made {
            let function = match *spec {
                Spec::Code(code) => {
                    let mut copy = program.functions[code.0 as usize].clone();
                    copy.name = format!("{} (called by name)", copy.name);
                    copy
                }
                Spec::Caller {
                    function,
                    index,
                    code,
                } => {
                    let mut copy = program.functions[function.0 as usize].clone();
                    let closure = copy.params[index];
                    let named = &program.functions[code.0 as usize].name;
                    let named = named.trim_end_matches(" (called by name)");
                    copy.name = format!("{} (for {named})", copy.name);
                    call_by_name(&mut copy.body, closure, code);
                    copy
                }
            };
            program.functions.push(function);
        }
        self.made
    }
}

/// Calls the closure in `closure` by the name of its code, `code`.
fn call_by_name(stmts: &mut [Stmt], closure: VarId, code: FuncId) {
    for stmt in stmts {
        match stmt {
            Stmt::Let(_, value @ Value::CallClosure(..)) => {
                let Value::CallClosure(c, args) = value else {
                    unreachable!("matched above")
                };
                if *c == closure {
                    let mut all = vec![closure];
                    all.append(args);
                    *value = Value::Call(code, all);
                }
            }
            Stmt::If { then, else_, .. } => {
                call_by_name(then, closure, code);
                call_by_name(else_, closure, code);
            }
            Stmt::Loop { body, step, .. } => {
                call_by_name(body, closure, code);
                call_by_name(step, closure, code);
            }
            Stmt::Block { body, .. } => call_by_name(body, closure, code),
            _ => {}
        }
    }
}

/// Whether `stmts` call the closure in `closure` through its address.
fn calls_closure(stmts: &[Stmt], closure: VarId) -> bool {
    let mut found = false;
    each_stmt(stmts, &mut |stmt| {
        found |= matches!(stmt, Stmt::Let(_, Value::CallClosure(c, _)) if *c == closure);
    });
    found
}

/// Replaces calls in every function of a program that counts nothing yet
/// (see the module). `uncounted` are the functions that never will.
pub fn inline(program: &mut Program, uncounted: &HashSet<FuncId>) {
    // The code of a closure is looked at as if called by name: put in
    // place of a call, a parameter it only reads is what it was given.
    let modes = Modes::infer_as_called(program, uncounted);
    let functions = &program.functions;
    let mut facts: Vec<Facts> = (functions.iter().enumerate())
        .map(|(i, function)| Facts::of(FuncId(i as u32), function))
        .collect();
    called_parameters(program, &mut facts);
    // What each function calls, and the closures it builds, whose code it
    // may come to call.
    let mut reached = vec![Vec::new(); functions.len()];
    for (i, function) in functions.iter().enumerate() {
        each_stmt(&function.body, &mut |stmt| {
            if let Stmt::Let(_, Value::Call(to, _) | Value::Borrow(to, _) | Value::FuncAddr(to)) =
                stmt
            {
                reached[i].push(*to);
            }
        });
    }
    let recursive = recursive(&reached);
    let mut specs = Specs {
        next: program.functions.len() as u32,
        callers: HashMap::new(),
        codes: HashMap::new(),
        made: Vec::new(),
    };
    // What a function reaches comes before it, so that it is put in place
    // as it will be.
    for id in order(&reached) {
        let function = &program.functions[id.0 as usize];
        if function.conv != Conv::Hex || uncounted.contains(&id) {
            continue;
        }
        inline_in(
            program,
            &mut facts,
            &modes,
            uncounted,
            &recursive,
            Some(&mut specs),
            id,
            None,
        );
    }
    // The code of a closure is put in the copies made for it too, when it
    // is small: a comparison of `toSorted` is most of what it does.
    let mut recursive = recursive;
    let first = program.functions.len();
    let made = specs.add(program);
    let mut modes = modes;
    for (i, spec) in made.iter().enumerate() {
        let of = match spec {
            Spec::Code(of) | Spec::Caller { function: of, .. } => *of,
        };
        let id = FuncId((first + i) as u32);
        facts.push(Facts::of(id, &program.functions[id.0 as usize]));
        recursive.push(recursive[of.0 as usize]);
        modes.copy(of);
    }
    for (i, spec) in made.iter().enumerate() {
        if let Spec::Caller { code, .. } = spec {
            let id = FuncId((first + i) as u32);
            if facts[id.0 as usize].own_frame {
                continue;
            }
            inline_in(
                program,
                &mut facts,
                &modes,
                uncounted,
                &recursive,
                None,
                id,
                Some(*code),
            );
        }
    }
}

/// Replaces calls in the function `id` (see [`inline`]): with `named`, only
/// those of that function, the code of a closure.
#[allow(clippy::too_many_arguments)]
fn inline_in(
    program: &mut Program,
    facts: &mut [Facts],
    modes: &Modes,
    uncounted: &HashSet<FuncId>,
    recursive: &[bool],
    specs: Option<&mut Specs>,
    id: FuncId,
    named: Option<FuncId>,
) {
    let function = &program.functions[id.0 as usize];
    let mut cx = Cx {
        program: &*program,
        facts: &*facts,
        modes,
        uncounted,
        recursive,
        vars: function.vars.clone(),
        boxes: function.boxes.clone(),
        labels: facts[id.0 as usize].labels,
        sets: Vec::new(),
        addrs: HashMap::new(),
        known: HashMap::new(),
        log: Vec::new(),
        copied: HashMap::new(),
        gone: HashSet::new(),
        captured: HashMap::new(),
        chain: vec![id],
        room: GROWTH + facts[id.0 as usize].size,
        grown: 0,
        changed: false,
        specs,
        named,
    };
    cx.sets = vec![0; cx.vars.len()];
    for param in &function.params {
        cx.sets[param.0 as usize] += 1;
    }
    each_stmt(&function.body, &mut |stmt| {
        if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
            cx.sets[v.0 as usize] += 1;
        }
    });
    let mut body = cx.block(function.body.clone());
    if !cx.changed {
        return;
    }
    let (mut vars, gone, boxes) = (cx.vars, cx.gone, cx.boxes);
    sweep(&mut body, &function.params, vars.len(), &gone);
    unbox(&mut body, &function.params, &mut vars);
    let function = &mut program.functions[id.0 as usize];
    function.vars = vars;
    function.boxes = boxes;
    function.body = body;
    let called = std::mem::take(&mut facts[id.0 as usize].called);
    facts[id.0 as usize] = Facts::of(id, function);
    facts[id.0 as usize].called = called;
}

/// What the pass knows of a function before it looks at a call to it.
struct Facts {
    /// How many statements it has, nested ones too.
    size: usize,
    /// For each parameter, whether the body sets it again.
    assigned: Vec<bool>,
    /// For each parameter, whether the body reads it.
    read: Vec<bool>,
    /// For each parameter, whether the function calls it as a closure,
    /// itself or by giving it to a function that does.
    called: Vec<bool>,
    /// How many block labels it uses: one more than its largest.
    labels: u32,
    /// Whether its body calls it by name.
    calls_itself: bool,
    /// Whether it calls one of [`OWN_FRAME`].
    own_frame: bool,
}

impl Facts {
    fn of(id: FuncId, function: &Function) -> Facts {
        let mut size = 0;
        let mut labels = 0;
        let mut calls_itself = false;
        let mut own_frame = false;
        let mut assigned = vec![false; function.params.len()];
        let mut read = vec![false; function.params.len()];
        each_stmt(&function.body, &mut |stmt| {
            size += 1;
            reads(stmt, &mut |v| {
                if let Some(i) = function.params.iter().position(|p| *p == v) {
                    read[i] = true;
                }
            });
            match stmt {
                Stmt::Let(v, value) => {
                    if let Some(i) = function.params.iter().position(|p| p == v) {
                        assigned[i] = true;
                    }
                    match value {
                        Value::Call(to, _) | Value::Borrow(to, _) => calls_itself |= *to == id,
                        Value::Runtime(symbol, _) => own_frame |= OWN_FRAME.contains(symbol),
                        _ => {}
                    }
                }
                Stmt::Assign(v, _) => {
                    if let Some(i) = function.params.iter().position(|p| p == v) {
                        assigned[i] = true;
                    }
                }
                Stmt::Block { label, .. } => labels = labels.max(label + 1),
                Stmt::Loop {
                    charge: Charge::Chunks(chunks),
                    ..
                } => labels = labels.max(chunks.label + 1),
                _ => {}
            }
        });
        Facts {
            size,
            assigned,
            read,
            called: vec![false; function.params.len()],
            labels,
            calls_itself,
            own_frame,
        }
    }
}

/// Sets [`Facts::called`] for every function: round the whole program
/// until nothing changes, as a parameter may be passed on.
fn called_parameters(program: &Program, facts: &mut [Facts]) {
    loop {
        let mut found = Vec::new();
        for (i, function) in program.functions.iter().enumerate() {
            let index = |v: &VarId| {
                (function.params.iter().position(|p| p == v))
                    .filter(|k| !facts[i].assigned[*k] && !facts[i].called[*k])
            };
            each_stmt(&function.body, &mut |stmt| match stmt {
                Stmt::Let(_, Value::CallClosure(closure, _)) => {
                    found.extend(index(closure).map(|k| (i, k)));
                }
                Stmt::Let(_, Value::Call(to, args)) => {
                    let passed = args.iter().zip(&facts[to.0 as usize].called);
                    for (arg, _) in passed.filter(|(_, called)| **called) {
                        found.extend(index(arg).map(|k| (i, k)));
                    }
                }
                _ => {}
            });
        }
        if found.is_empty() {
            return;
        }
        for (i, k) in found {
            facts[i].called[k] = true;
        }
    }
}

/// The functions, each after those `to` leads it to, as far as cycles
/// allow.
fn order(to: &[Vec<FuncId>]) -> Vec<FuncId> {
    let mut seen = vec![false; to.len()];
    let mut out = Vec::with_capacity(to.len());
    for root in 0..to.len() {
        if seen[root] {
            continue;
        }
        seen[root] = true;
        let mut stack = vec![(root, 0)];
        while let Some((node, next)) = stack.last_mut() {
            match to[*node].get(*next) {
                Some(found) => {
                    *next += 1;
                    let found = found.0 as usize;
                    if !seen[found] {
                        seen[found] = true;
                        stack.push((found, 0));
                    }
                }
                None => {
                    out.push(FuncId(*node as u32));
                    stack.pop();
                }
            }
        }
    }
    out
}

/// For each function, whether `calls` leads from it back to it: it calls
/// itself, through other functions or not, or through a closure it builds.
/// Such a function stays a function wherever it is called by name. The
/// code of a closure may still be put where the closure is called, as in
/// a function that walks a tree with `Array.forEach`, which then calls
/// itself by name.
fn recursive(calls: &[Vec<FuncId>]) -> Vec<bool> {
    let mut callers = vec![Vec::new(); calls.len()];
    for (from, tos) in calls.iter().enumerate() {
        for to in tos {
            callers[to.0 as usize].push(from);
        }
    }
    // The functions that reach each other are found together, going back
    // from the one that was left last (Kosaraju).
    const NONE: usize = usize::MAX;
    let mut group = vec![NONE; calls.len()];
    let mut sizes = Vec::new();
    for root in order(calls).into_iter().rev() {
        let root = root.0 as usize;
        if group[root] != NONE {
            continue;
        }
        group[root] = sizes.len();
        let mut size = 0;
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            size += 1;
            for from in &callers[node] {
                if group[*from] == NONE {
                    group[*from] = sizes.len();
                    stack.push(*from);
                }
            }
        }
        sizes.push(size);
    }
    (0..calls.len())
        .map(|i| sizes[group[i]] > 1 || calls[i].contains(&FuncId(i as u32)))
        .collect()
}

/// A closure built in the function: its code, and the variables its
/// constructor was given, the address first.
struct Known {
    code: FuncId,
    fields: Vec<VarId>,
}

/// The kind of call a body is put in place of.
#[derive(Clone, Copy, PartialEq)]
enum Call {
    /// A call of a function by its name.
    Named,
    /// A call of a closure built here, whose code is the function: its
    /// first argument is the closure.
    Closure,
}

/// A statement still to look at, or the end of a function's body that was
/// put in place of a call.
enum Item {
    Stmt(Stmt),
    Leave,
}

/// The work on one function.
struct Cx<'a> {
    program: &'a Program,
    facts: &'a [Facts],
    /// The parameters each function only reads, before anything changed.
    modes: &'a Modes,
    uncounted: &'a HashSet<FuncId>,
    recursive: &'a [bool],
    /// The function's variables, and those of what was put in it.
    vars: Vec<Ty>,
    /// Those that hold a box ([`crate::ir::Function::boxes`]).
    boxes: Vec<VarId>,
    /// How many block labels are taken.
    labels: u32,
    /// How many statements set each variable; a parameter is set once as
    /// the function starts.
    sets: Vec<u32>,
    /// The variables set once to the address of a function.
    addrs: HashMap<VarId, FuncId>,
    /// The variables that hold a closure built here, where the statement
    /// looked at is.
    known: HashMap<VarId, Rc<Known>>,
    /// The variables added to `known`, to forget them where their list of
    /// statements ends.
    log: Vec<VarId>,
    /// For each variable set once to a copy of a closure built here, the
    /// variable it was copied from.
    copied: HashMap<VarId, VarId>,
    /// The variables a closure went through to a call that its code is
    /// now in place of: what [`sweep`] may remove once nothing reads it.
    gone: HashSet<VarId>,
    /// For each variable that was read from a closure built here, the
    /// variable the closure captured, which the statements still to look
    /// at use for it.
    captured: HashMap<VarId, VarId>,
    /// The function, and those the statement looked at came from.
    chain: Vec<FuncId>,
    /// How many statements may be put in.
    room: usize,
    /// How many statements were put in.
    grown: usize,
    changed: bool,
    /// The copies of functions made for the closures given to them.
    /// `None` in one of them, where nothing but `named` is looked at.
    specs: Option<&'a mut Specs>,
    /// The only function whose calls are replaced, if any.
    named: Option<FuncId>,
}

impl Cx<'_> {
    /// `stmts` with the calls replaced.
    fn block(&mut self, stmts: Vec<Stmt>) -> Vec<Stmt> {
        let mark = self.log.len();
        let mut out = Vec::with_capacity(stmts.len());
        let mut work: Vec<Item> = stmts.into_iter().rev().map(Item::Stmt).collect();
        while let Some(item) = work.pop() {
            let mut stmt = match item {
                Item::Stmt(stmt) => stmt,
                Item::Leave => {
                    self.chain.pop();
                    continue;
                }
            };
            if !self.captured.is_empty() {
                let captured = &self.captured;
                rename_own(&mut stmt, &|v| captured.get(&v).copied().unwrap_or(v), 0);
            }
            match stmt {
                Stmt::Let(result, Value::Call(callee, args)) if self.wanted(callee, &args) => {
                    self.put(callee, &args, result, Call::Named, &mut work);
                }
                Stmt::Let(result, Value::Call(callee, args)) => {
                    let callee = self.special(callee, &args).unwrap_or(callee);
                    out.push(Stmt::Let(result, Value::Call(callee, args)));
                }
                Stmt::Let(result, Value::CallClosure(closure, args))
                    if self.known.contains_key(&closure) =>
                {
                    let code = self.known[&closure].code;
                    let mut all = vec![closure];
                    all.extend(args);
                    if self.plain(code) && self.fits(code, CODE) {
                        self.put(code, &all, result, Call::Closure, &mut work);
                        // What it captured is read there, so the closure
                        // itself is no longer needed for this call.
                        let mut through = Some(closure);
                        while let Some(v) = through {
                            self.gone.insert(v);
                            through = self.copied.get(&v).copied();
                        }
                    } else {
                        self.changed = true;
                        out.push(Stmt::Let(result, Value::Call(code, all)));
                    }
                }
                Stmt::Let(x, Value::Field(object, slot)) if self.known.contains_key(&object) => {
                    let ty = self.vars[x.0 as usize];
                    match self.field(object, slot) {
                        Some(field)
                            if self.vars[field.0 as usize] == ty
                                && self.sets[x.0 as usize] == 1 =>
                        {
                            self.changed = true;
                            if self.boxes.contains(&x) {
                                self.boxes.push(field);
                            }
                            self.captured.insert(x, field);
                        }
                        _ => out.push(Stmt::Let(x, Value::Field(object, slot))),
                    }
                }
                Stmt::Let(x, Value::FuncAddr(code)) => {
                    if self.sets[x.0 as usize] == 1 {
                        self.addrs.insert(x, code);
                    }
                    out.push(Stmt::Let(x, Value::FuncAddr(code)));
                }
                Stmt::Let(
                    object,
                    Value::Construct {
                        tag: 0,
                        mut fields,
                        drop,
                        alloc: Alloc::Heap,
                    },
                ) => {
                    let code = fields
                        .first()
                        .and_then(|addr| self.addrs.get(addr))
                        .copied();
                    if let Some(code) = code.filter(|_| self.sets[object.0 as usize] == 1) {
                        // What a closure captured is read where the closure
                        // is called, so it is a variable set once.
                        for field in fields.iter_mut().skip(1) {
                            if self.sets[field.0 as usize] != 1 {
                                let copy = VarId(self.vars.len() as u32);
                                self.vars.push(self.vars[field.0 as usize]);
                                self.sets.push(1);
                                if self.boxes.contains(field) {
                                    self.boxes.push(copy);
                                }
                                out.push(Stmt::Assign(copy, *field));
                                *field = copy;
                                self.changed = true;
                            }
                        }
                        let fields = fields.clone();
                        self.know(object, Rc::new(Known { code, fields }));
                    }
                    out.push(Stmt::Let(
                        object,
                        Value::Construct {
                            tag: 0,
                            fields,
                            drop,
                            alloc: Alloc::Heap,
                        },
                    ));
                }
                Stmt::Assign(y, x) => {
                    if self.sets[y.0 as usize] == 1 {
                        if let Some(known) = self.known.get(&x).cloned() {
                            self.know(y, known);
                            self.copied.insert(y, x);
                        }
                    }
                    out.push(Stmt::Assign(y, x));
                }
                Stmt::If { cond, then, else_ } => {
                    let then = self.block(then);
                    let else_ = self.block(else_);
                    out.push(Stmt::If { cond, then, else_ });
                }
                Stmt::Loop {
                    body,
                    step,
                    held,
                    charge,
                } => {
                    let body = self.block(body);
                    let step = self.block(step);
                    out.push(Stmt::Loop {
                        body,
                        step,
                        held,
                        charge,
                    });
                }
                Stmt::Block { label, body } => {
                    let body = self.block(body);
                    out.push(Stmt::Block { label, body });
                }
                stmt => out.push(stmt),
            }
        }
        for v in self.log.drain(mark..) {
            self.known.remove(&v);
        }
        out
    }

    fn know(&mut self, v: VarId, known: Rc<Known>) {
        self.known.insert(v, known);
        self.log.push(v);
    }

    /// The variable the closure in `object` captured for the field that
    /// starts at 8-byte slot `slot`.
    fn field(&self, object: VarId, slot: u32) -> Option<VarId> {
        let mut next = 0;
        for field in &self.known[&object].fields {
            if next == slot {
                return Some(*field);
            }
            next += match self.vars[field.0 as usize] {
                Ty::Int { bits: 128, .. } => 2,
                _ => 1,
            };
        }
        None
    }

    /// Whether `id` is a function of Hex code that counts its references,
    /// and that only Hex code calls.
    fn plain(&self, id: FuncId) -> bool {
        // A copy made by this pass ([`Specs`]) is not in the program yet,
        // and is not looked at again.
        let Some(function) = self.program.functions.get(id.0 as usize) else {
            return false;
        };
        function.conv == Conv::Hex && function.export.is_none() && !self.uncounted.contains(&id)
    }

    /// Whether `id`, of at most `most` statements, may be put where the
    /// statement looked at is.
    fn fits(&self, id: FuncId, most: usize) -> bool {
        let size = self.facts[id.0 as usize].size;
        size <= most
            && self.grown + size <= self.room
            && self.chain.len() < DEPTH
            && !self.chain.contains(&id)
    }

    /// The copy of `callee` to call with `args` (see [`Specs`]): when one
    /// of them is a closure built here that `callee` calls, and its code
    /// is not put in place of the call.
    fn special(&mut self, callee: FuncId, args: &[VarId]) -> Option<FuncId> {
        if !self.plain(callee) {
            return None;
        }
        let facts = &self.facts[callee.0 as usize];
        if facts.size > SPECIAL {
            return None;
        }
        let function = &self.program.functions[callee.0 as usize];
        let (index, code) = (args.iter().enumerate()).find_map(|(i, arg)| {
            let known = self.known.get(arg)?;
            let wanted = facts.called[i]
                && !facts.assigned[i]
                && self.plain(known.code)
                && calls_closure(&function.body, function.params[i]);
            wanted.then_some((i, known.code))
        })?;
        let specs = self.specs.as_mut()?;
        self.changed = true;
        Some(specs.caller(callee, index, code))
    }

    /// Whether a call to `callee` with `args` is to be replaced.
    fn wanted(&self, callee: FuncId, args: &[VarId]) -> bool {
        if !self.plain(callee) {
            return false;
        }
        let facts = &self.facts[callee.0 as usize];
        if self.recursive[callee.0 as usize] || facts.calls_itself || facts.own_frame {
            return false;
        }
        if let Some(named) = self.named {
            return callee == named && self.fits(callee, CODE);
        }
        let given = (args.iter().zip(&facts.called))
            .any(|(arg, called)| *called && self.known.contains_key(arg));
        self.fits(callee, if given { TAKES_CLOSURE } else { SMALL })
    }

    /// Puts the body of `callee` in place of `result = call callee(args)`,
    /// the statement before those in `work`, as statements to look at.
    fn put(
        &mut self,
        callee: FuncId,
        args: &[VarId],
        result: VarId,
        call: Call,
        work: &mut Vec<Item>,
    ) {
        let function = &self.program.functions[callee.0 as usize];
        let facts = &self.facts[callee.0 as usize];
        debug_assert_eq!(function.params.len(), args.len());
        // `let r = call f(..); return r`: the body's `return`s stay.
        let tail = matches!(work.last(), Some(Item::Stmt(Stmt::Return(v))) if *v == result);
        if tail {
            work.pop();
        }
        let base = self.vars.len() as u32;
        self.vars.extend(&function.vars);
        self.sets.resize(self.vars.len(), 0);
        let labels = self.labels;
        self.labels += facts.labels;
        let mut map: Vec<VarId> = (0..function.vars.len() as u32)
            .map(|i| VarId(base + i))
            .collect();
        let mut stmts = Vec::new();
        for (i, (param, arg)) in function.params.iter().zip(args).enumerate() {
            let is_obj = function.vars[param.0 as usize] == Ty::Obj;
            // An object the body never reads is bound all the same: the
            // call was a use of it, and it is released here, not before.
            // The closure of a copy made for it, which the copy itself was
            // given, is there for as long as the copy runs.
            let closure = i == 0 && self.named == Some(callee);
            let lent = !is_obj || closure || (facts.read[i] && !self.modes.owns(callee, i));
            if lent && !facts.assigned[i] {
                // Only read: the caller's variable itself.
                map[param.0 as usize] = *arg;
            } else {
                stmts.push(Stmt::Assign(map[param.0 as usize], *arg));
            }
        }
        if call == Call::Closure {
            self.gone.insert(map[function.params[0].0 as usize]);
        }
        let boxes = function.boxes.iter().map(|v| map[v.0 as usize]);
        self.boxes.extend(boxes);
        let mut body = function.body.clone();
        rename(&mut body, &|v| map[v.0 as usize], labels);
        if tail {
            stmts.extend(body);
        } else if matches!(body.last(), Some(Stmt::Return(_))) && returns(&body) == 1 {
            let Some(Stmt::Return(value)) = body.pop() else {
                unreachable!("checked above");
            };
            stmts.extend(body);
            stmts.push(Stmt::Assign(result, value));
        } else {
            let label = self.labels;
            self.labels += 1;
            leave(&mut body, result, label);
            stmts.push(Stmt::Block { label, body });
        }
        // The call set `result`; now these statements set what they set.
        self.sets[result.0 as usize] -= 1;
        let sets = &mut self.sets;
        each_stmt(&stmts, &mut |stmt| {
            if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
                sets[v.0 as usize] += 1;
            }
        });
        self.grown += facts.size;
        self.changed = true;
        self.chain.push(callee);
        work.push(Item::Leave);
        work.extend(stmts.into_iter().rev().map(Item::Stmt));
    }
}

/// Calls `f` with every statement in `stmts`, nested ones too.
pub(crate) fn each_stmt(stmts: &[Stmt], f: &mut impl FnMut(&Stmt)) {
    for stmt in stmts {
        f(stmt);
        match stmt {
            Stmt::If { then, else_, .. } => {
                each_stmt(then, f);
                each_stmt(else_, f);
            }
            Stmt::Loop { body, step, .. } => {
                each_stmt(body, f);
                each_stmt(step, f);
            }
            Stmt::Block { body, .. } => each_stmt(body, f),
            _ => {}
        }
    }
}

/// How many `return`s `stmts` has.
fn returns(stmts: &[Stmt]) -> usize {
    let mut count = 0;
    each_stmt(stmts, &mut |stmt| {
        count += usize::from(matches!(stmt, Stmt::Return(_)));
    });
    count
}

/// Turns each `return v` in `stmts` into `result = v` and a jump out of
/// the block `label`.
fn leave(stmts: &mut Vec<Stmt>, result: VarId, label: u32) {
    let mut i = 0;
    while i < stmts.len() {
        match &mut stmts[i] {
            Stmt::Return(value) => {
                stmts[i] = Stmt::Assign(result, *value);
                i += 1;
                stmts.insert(i, Stmt::Exit(label));
            }
            Stmt::If { then, else_, .. } => {
                leave(then, result, label);
                leave(else_, result, label);
            }
            Stmt::Loop { body, step, .. } => {
                leave(body, result, label);
                leave(step, result, label);
            }
            Stmt::Block { body, .. } => leave(body, result, label),
            _ => {}
        }
        i += 1;
    }
}

/// Gives every variable in `stmts` the name `var` has for it, and adds
/// `labels` to every block label.
pub(crate) fn rename(stmts: &mut [Stmt], var: &impl Fn(VarId) -> VarId, labels: u32) {
    for stmt in stmts {
        rename_own(stmt, var, labels);
        match stmt {
            Stmt::If { then, else_, .. } => {
                rename(then, var, labels);
                rename(else_, var, labels);
            }
            Stmt::Loop { body, step, .. } => {
                rename(body, var, labels);
                rename(step, var, labels);
            }
            Stmt::Block { body, .. } => rename(body, var, labels),
            _ => {}
        }
    }
}

/// [`rename`] for `stmt` itself, not the statements in it.
fn rename_own(stmt: &mut Stmt, var: &impl Fn(VarId) -> VarId, labels: u32) {
    let set = |v: &mut VarId| *v = var(*v);
    match stmt {
        Stmt::Let(v, value) => {
            set(v);
            rename_value(value, var);
        }
        Stmt::Inc(v)
        | Stmt::Dec(v)
        | Stmt::DecField(v, _)
        | Stmt::Return(v)
        | Stmt::Panic(v, _)
        | Stmt::Shape(v, ..)
        | Stmt::Free(v, _)
        | Stmt::SetGlobal(_, v)
        | Stmt::If { cond: v, .. } => set(v),
        Stmt::DecElement(a, b) | Stmt::Store(a, _, b) | Stmt::Assign(a, b) => {
            set(a);
            set(b);
        }
        Stmt::StoreElement(a, b, c) => {
            set(a);
            set(b);
            set(c);
        }
        Stmt::Loop { held, charge, .. } => {
            held.iter_mut().for_each(set);
            match charge {
                Charge::Rounds(v) => set(v),
                Charge::Chunks(chunks) => {
                    set(&mut chunks.counter);
                    set(&mut chunks.end);
                    chunks.label += labels;
                }
                Charge::One | Charge::Free | Charge::Look => {}
            }
        }
        Stmt::Block { label, .. } | Stmt::Exit(label) => *label += labels,
        Stmt::OnPanic(held) | Stmt::Results(held) => held.iter_mut().for_each(set),
        Stmt::Unreachable | Stmt::Break | Stmt::Continue | Stmt::Unwind | Stmt::Cover(_) => {}
    }
}

pub(crate) fn rename_value(value: &mut Value, var: &impl Fn(VarId) -> VarId) {
    let set = |v: &mut VarId| *v = var(*v);
    match value {
        Value::Const(_)
        | Value::FuncAddr(_)
        | Value::Global(_)
        | Value::NoReuse
        | Value::CoverCounters
        | Value::Table(_) => {}
        Value::Call(_, args) | Value::Borrow(_, args) | Value::Runtime(_, args) => {
            args.iter_mut().for_each(set);
        }
        Value::CallClosure(closure, args) => {
            set(closure);
            args.iter_mut().for_each(set);
        }
        Value::Construct { fields, alloc, .. } => {
            fields.iter_mut().for_each(set);
            if let Alloc::Reuse(token) = alloc {
                set(token);
            }
        }
        Value::Reset(v)
        | Value::Emptied(v, _)
        | Value::Tag(v)
        | Value::Bare(v, _)
        | Value::Neg(v, _)
        | Value::Not(v)
        | Value::IntToFloat(v)
        | Value::IntToInt(v)
        | Value::Field(v, _)
        | Value::Peek(v, _)
        | Value::Unbox(v)
        | Value::Part(v, _)
        | Value::Length(v) => set(v),
        Value::Arith(_, a, b, _)
        | Value::Compare(_, a, b)
        | Value::Element(a, b)
        | Value::PeekElement(a, b) => {
            set(a);
            set(b);
        }
    }
}

/// Calls `f` with each variable `stmt` reads, itself, not the statements
/// in it.
pub(crate) fn reads(stmt: &Stmt, f: &mut impl FnMut(VarId)) {
    match stmt {
        Stmt::Let(_, value) => value.uses().into_iter().for_each(|(v, _)| f(v)),
        Stmt::Inc(v)
        | Stmt::Dec(v)
        | Stmt::DecField(v, _)
        | Stmt::Assign(_, v)
        | Stmt::Return(v)
        | Stmt::Panic(v, _)
        | Stmt::Free(v, _)
        | Stmt::SetGlobal(_, v)
        | Stmt::If { cond: v, .. } => f(*v),
        Stmt::DecElement(a, b) | Stmt::Store(a, _, b) => {
            f(*a);
            f(*b);
        }
        Stmt::StoreElement(a, b, c) => {
            f(*a);
            f(*b);
            f(*c);
        }
        Stmt::Loop { held, charge, .. } => {
            held.iter().copied().for_each(&mut *f);
            match charge {
                Charge::Rounds(v) => f(*v),
                Charge::Chunks(chunks) => {
                    f(chunks.counter);
                    f(chunks.end);
                }
                Charge::One | Charge::Free | Charge::Look => {}
            }
        }
        Stmt::OnPanic(held) | Stmt::Results(held) => held.iter().copied().for_each(f),
        Stmt::Block { .. }
        | Stmt::Exit(_)
        | Stmt::Unreachable
        | Stmt::Break
        | Stmt::Continue
        | Stmt::Unwind
        | Stmt::Shape(..)
        | Stmt::Cover(_) => {}
    }
}

/// Turns into plain variables each object that, once the closures are in
/// place, only this function reads and writes field by field (T156): the
/// box of a `let mut` a closure changed, and a tuple or record built by one
/// closure and taken apart by the next, as the pairs of `Iter.enumerate`
/// are. Such an object is set by one constructor, holds no object (so it
/// has no drop function and nothing counts through it), and every other
/// use of its variable, and of the variables set once to a copy of it, is
/// a read or a store of one field. Each field becomes a variable: the
/// constructor sets them, a read copies one and a store sets one. Nothing
/// else saw the object, so nothing else changes.
///
/// A parameter is set once as the function starts, so one the body sets
/// again is not a copy: it may still hold what the caller gave.
fn unbox(body: &mut Vec<Stmt>, params: &[VarId], vars: &mut Vec<Ty>) {
    let scalar = |ty: Ty| !matches!(ty, Ty::Obj | Ty::Int { bits: 128, .. });
    // The fields of each constructor that may go, by its variable.
    let mut boxes: HashMap<VarId, Option<Vec<VarId>>> = HashMap::new();
    let mut sets = vec![0u32; vars.len()];
    for param in params {
        sets[param.0 as usize] += 1;
    }
    each_stmt(body, &mut |stmt| {
        if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
            sets[v.0 as usize] += 1;
        }
        if let Stmt::Let(
            v,
            Value::Construct {
                tag: 0,
                fields,
                drop: None,
                alloc: Alloc::Heap,
            },
        ) = stmt
        {
            let plain = !fields.is_empty() && fields.iter().all(|f| scalar(vars[f.0 as usize]));
            boxes.insert(*v, plain.then(|| fields.clone()));
        }
    });
    boxes.retain(|v, fields| fields.is_some() && sets[v.0 as usize] == 1);
    if boxes.is_empty() {
        return;
    }
    // The variables set once to a copy of such an object, as a parameter
    // of a closure put in place is: each stands for the object.
    let mut same: HashMap<VarId, VarId> = HashMap::new();
    each_stmt(body, &mut |stmt| {
        if let Stmt::Assign(y, x) = stmt {
            let object = same.get(x).copied().unwrap_or(*x);
            if sets[y.0 as usize] == 1 && boxes.contains_key(&object) {
                same.insert(*y, object);
            }
        }
    });
    let object_of = |v: &VarId| {
        let object = same.get(v).copied().unwrap_or(*v);
        boxes.contains_key(&object).then_some(object)
    };
    // Any use but a copy, or a read or a store of a field of the right
    // type, keeps the object.
    let mut kept: HashSet<VarId> = HashSet::new();
    each_stmt(body, &mut |stmt| {
        let field = |object: &VarId, slot: u32, value: VarId| {
            (object_of(object).and_then(|object| boxes[&object].as_ref()))
                .and_then(|fields| fields.get(slot as usize))
                .is_some_and(|f| vars[f.0 as usize] == vars[value.0 as usize])
        };
        match stmt {
            Stmt::Assign(y, _) if same.contains_key(y) => {}
            Stmt::Let(x, Value::Field(object, slot)) if field(object, *slot, *x) => {}
            Stmt::Let(x, Value::Unbox(object)) if field(object, 0, *x) => {}
            Stmt::Store(object, slot, value)
                if field(object, *slot, *value) && object_of(value).is_none() => {}
            stmt => reads(stmt, &mut |v| kept.extend(object_of(&v))),
        }
    });
    boxes.retain(|v, _| !kept.contains(v));
    same.retain(|_, object| boxes.contains_key(object));
    if boxes.is_empty() {
        return;
    }
    // A variable for each field, in the order of the objects' variables,
    // so that a build gives the same code each time.
    let mut objects: Vec<VarId> = boxes.keys().copied().collect();
    objects.sort_by_key(|v| v.0);
    let cells: HashMap<VarId, Vec<VarId>> = objects
        .iter()
        .map(|object| {
            let fields = boxes[object].as_ref().expect("kept only those with fields");
            let cells = (fields.iter())
                .map(|f| {
                    vars.push(vars[f.0 as usize]);
                    VarId(vars.len() as u32 - 1)
                })
                .collect();
            (*object, cells)
        })
        .collect();
    // The copies have the fields of what they are copies of.
    let mut cells = cells;
    for (copy, object) in &same {
        cells.insert(*copy, cells[object].clone());
    }
    fn rewrite(
        stmts: &mut Vec<Stmt>,
        cells: &HashMap<VarId, Vec<VarId>>,
        same: &HashMap<VarId, VarId>,
    ) {
        let mut out = Vec::with_capacity(stmts.len());
        for mut stmt in stmts.drain(..) {
            match &mut stmt {
                Stmt::Let(v, Value::Construct { fields, .. }) if cells.contains_key(v) => {
                    let set = cells[v].iter().zip(fields.iter());
                    out.extend(set.map(|(cell, field)| Stmt::Assign(*cell, *field)));
                    continue;
                }
                Stmt::Assign(y, _) if same.contains_key(y) => continue,
                Stmt::Let(x, Value::Field(object, slot)) if cells.contains_key(object) => {
                    stmt = Stmt::Assign(*x, cells[object][*slot as usize]);
                }
                Stmt::Let(x, Value::Unbox(object)) if cells.contains_key(object) => {
                    stmt = Stmt::Assign(*x, cells[object][0]);
                }
                Stmt::Store(object, slot, value) if cells.contains_key(object) => {
                    stmt = Stmt::Assign(cells[object][*slot as usize], *value);
                }
                Stmt::Shape(v, ..) if cells.contains_key(v) => continue,
                Stmt::If { then, else_, .. } => {
                    rewrite(then, cells, same);
                    rewrite(else_, cells, same);
                }
                Stmt::Loop { body, step, .. } => {
                    rewrite(body, cells, same);
                    rewrite(step, cells, same);
                }
                Stmt::Block { body, .. } => rewrite(body, cells, same),
                _ => {}
            }
            out.push(stmt);
        }
        *stmts = out;
    }
    rewrite(body, &cells, &same);
}

/// Removes what nothing reads any more of the closures in `gone`, whose
/// code is in place of their calls: the copies of the closure, the
/// closure itself, and the address of its code. Each of them only makes
/// a value, and what the closure captured is read where its code is now,
/// so nothing else changes, nor when anything is released.
fn sweep(body: &mut Vec<Stmt>, params: &[VarId], vars: usize, gone: &HashSet<VarId>) {
    let unread = |stmt: &Stmt, read: &[bool]| match stmt {
        Stmt::Assign(v, _) => !read[v.0 as usize] && gone.contains(v),
        Stmt::Let(v, Value::FuncAddr(_)) => !read[v.0 as usize],
        Stmt::Let(
            v,
            Value::Construct {
                alloc: Alloc::Heap, ..
            },
        ) => !read[v.0 as usize] && gone.contains(v),
        _ => false,
    };
    fn remove(
        stmts: &mut Vec<Stmt>,
        read: &[bool],
        set: &[bool],
        unread: &impl Fn(&Stmt, &[bool]) -> bool,
    ) -> bool {
        let before = stmts.len();
        stmts.retain(|stmt| match stmt {
            // What is known of a variable that no longer is one.
            Stmt::Shape(v, ..) => read[v.0 as usize] || set[v.0 as usize],
            stmt => !unread(stmt, read),
        });
        let mut removed = stmts.len() != before;
        for stmt in stmts {
            match stmt {
                Stmt::If { then, else_, .. } => {
                    removed |= remove(then, read, set, unread);
                    removed |= remove(else_, read, set, unread);
                }
                Stmt::Loop { body, step, .. } => {
                    removed |= remove(body, read, set, unread);
                    removed |= remove(step, read, set, unread);
                }
                Stmt::Block { body, .. } => removed |= remove(body, read, set, unread),
                _ => {}
            }
        }
        removed
    }
    if gone.is_empty() {
        return;
    }
    loop {
        let mut read = vec![false; vars];
        each_stmt(body, &mut |stmt| {
            reads(stmt, &mut |v| read[v.0 as usize] = true);
        });
        // The variables a statement that stays still sets.
        let mut set = vec![false; vars];
        for param in params {
            set[param.0 as usize] = true;
        }
        each_stmt(body, &mut |stmt| {
            if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
                set[v.0 as usize] |= !unread(stmt, &read);
            }
        });
        if !remove(body, &read, &set, &unread) {
            return;
        }
    }
}
