//! Constant values computed once (T261, D295), for a `--release` build.
//!
//! A call to a pure function whose arguments are constants gives the same
//! value each time, so the program computes it the first time it is
//! reached and keeps it: `Html.css({padding: Px(8)})` in a loop over rows
//! builds its record and writes its text once, not once per row. Each such
//! call gets a slot of the runtime (`hex_once_*`) and a function of its own
//! that computes it; where the call was, the program reads the slot, and
//! fills it when it is empty:
//!
//! ```text
//! id = <slot>
//! ready = hex_once_ready(id)
//! if ready { v = hex_once_get(id) } else { v = hex_once_put(id, once()) }
//! ```
//!
//! The value is immortal, as a top-level value is (T88): never counted,
//! never freed before the program ends, and copied before a change. A
//! panic is the same panic as before, where it was: the value is computed
//! where the call is, the first time, and a call that panicked fills no
//! slot. Nothing else can tell the difference, as a pure function reads
//! nothing that changes and changes nothing it did not make.
//!
//! - **Constant:** a literal, a function's address, a constructor of
//!   constants, an array literal of constants, a pure call with constant
//!   arguments, and arithmetic, comparisons and reads of constants. Its
//!   variable is set once and nothing changes its object in place.
//! - **Pure:** a function whose statements, and the functions it calls,
//!   call no closure, read no top-level value and no variable a closure
//!   changes, set no top-level value, and call only the
//!   runtime functions of [`pure_runtime`]: strings, numbers, arrays and
//!   bytes the function holds. IO, time, randomness, tasks, `Shared` and
//!   channels are not pure.
//! - **Kept:** a pure call with constant arguments that gives an object
//!   and makes one (its function allocates or calls something). A kept
//!   call inside another is kept on its own as well, where it is, so a
//!   panic in it still comes first.
//!
//! The runtime keeps no value that reaches more than
//! `hex_runtime::once::LIMIT` objects: such a call is computed each time
//! it is reached, as before.
//!
//! This comes before [`crate::inline`], which calls closures by name: only
//! a closure can change a variable of the function it is in, and one is
//! still called through its address here, which is not pure.
//!
//! `main`, and the other functions the runtime starts, run once: what
//! they compute is left as it is, as keeping it would only cost.
//!
//! Constants that only a kept call used are then dropped from the
//! function. What the pass changes is speed and memory: a kept value stays
//! until the program ends, as a top-level `let` does.

use std::collections::{HashMap, HashSet};

use crate::inline::{reads, rename_value};
use crate::ir::{Alloc, Const, Conv, FuncId, Function, Program, Stmt, Ty, Value, VarId};

const I64: Ty = Ty::Int {
    bits: 64,
    signed: true,
};

/// The slots of the runtime's table (`hex_runtime::once`); a call past
/// them is left as it is.
const SLOTS: i64 = 1 << 20;

/// Whether a runtime function is pure: it reads only its arguments and
/// changes only the objects it makes, or one it is given that nothing else
/// holds.
fn pure_runtime(symbol: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "hex_string_",
        "hex_array_",
        "hex_bytes_",
        "hex_byte_",
        "hex_char_",
        "hex_chars_",
        "hex_show_",
        "hex_int_",
        "hex_float_",
        "hex_f32_",
        "hex_f64_",
        "hex_i128_",
        "hex_u128_",
        "hex_math_",
        "hex_hash_",
        "hex_buf_",
        "hex_json_",
    ];
    const NAMES: &[&str] = &[
        "hex_alloc_fields",
        "hex_alloc_heap_fields",
        "hex_inc",
        "hex_dec",
        "hex_free",
        "hex_is_unique",
        "hex_index_message",
        "hex_preempt",
        "hex_stack_overflow",
    ];
    // The text a JSON object or array is written in, made to be written
    // after: kept, it would be copied for each value instead.
    symbol != "hex_json_append_open"
        && (PREFIXES.iter().any(|p| symbol.starts_with(p)) || NAMES.contains(&symbol))
}

/// Whether a pure runtime function may change an argument in place, so
/// that what it gives is no constant.
fn changes(symbol: &str) -> bool {
    [
        "append", "push", "reserve", "unshift", "remove", "write", "unique", "_buf_",
    ]
    .iter()
    .any(|part| symbol.contains(part))
        || matches!(
            symbol,
            "hex_alloc_fields" | "hex_alloc_heap_fields" | "hex_inc" | "hex_dec" | "hex_free"
        )
}

/// Which functions are pure: those that are not lose it, and so do the
/// functions that call them, until nothing changes.
fn pure_functions(program: &Program) -> Vec<bool> {
    let mut calls: Vec<Vec<FuncId>> = vec![Vec::new(); program.functions.len()];
    let mut pure: Vec<bool> = program
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut ok = f.export.is_none() && f.conv == Conv::Hex;
            each(&f.body, &mut |stmt| match stmt {
                Stmt::Let(_, value) => match value {
                    Value::Call(g, _) | Value::Borrow(g, _) => calls[i].push(*g),
                    Value::Runtime(symbol, _) if !pure_runtime(symbol) => ok = false,
                    Value::CallClosure(..)
                    | Value::Global(_)
                    | Value::Unbox(_)
                    | Value::CoverCounters => {
                        ok = false;
                    }
                    _ => {}
                },
                Stmt::SetGlobal(..) | Stmt::Unwind | Stmt::Cover(_) => ok = false,
                _ => {}
            });
            ok
        })
        .collect();
    loop {
        let mut changed = false;
        for i in 0..pure.len() {
            if pure[i] && calls[i].iter().any(|g| !pure[g.0 as usize]) {
                pure[i] = false;
                changed = true;
            }
        }
        if !changed {
            return pure;
        }
    }
}

/// Calls `f` with each statement of `stmts`, and those in them.
fn each(stmts: &[Stmt], f: &mut impl FnMut(&Stmt)) {
    crate::inline::each_stmt(stmts, f);
}

/// Whether a function makes something when called: it allocates, or calls
/// a function or the runtime. Keeping what a call of one that does not
/// gives would cost more than the call.
fn makes(function: &Function) -> bool {
    let mut makes = false;
    each(&function.body, &mut |stmt| {
        if let Stmt::Let(_, value) = stmt {
            makes |= matches!(
                value,
                Value::Construct { .. } | Value::Call(..) | Value::Borrow(..) | Value::Runtime(..)
            );
        }
    });
    makes
}

/// Puts the constant pure calls of every function but the program's own
/// (`init`, the entry points, drop and derived functions) in slots. For a
/// program that does not measure coverage.
pub fn hoist(program: &mut Program, uncounted: &HashSet<FuncId>) {
    let pure = pure_functions(program);
    let makes: Vec<bool> = program.functions.iter().map(makes).collect();
    let rets: Vec<Ty> = program.functions.iter().map(|f| f.ret).collect();
    // `main` and what else the runtime starts with runs once: a value it
    // computes would be kept for nothing.
    let mut entries = HashSet::new();
    for f in program.functions.iter().filter(|f| f.export.is_some()) {
        each(&f.body, &mut |stmt| {
            if let Stmt::Let(_, Value::Call(g, _)) = stmt {
                entries.insert(*g);
            }
        });
    }
    let mut next_slot = 0;
    let count = program.functions.len();
    for index in 0..count {
        let f = &program.functions[index];
        let id = FuncId(index as u32);
        if f.export.is_some()
            || f.conv != Conv::Hex
            || f.name == "init"
            || uncounted.contains(&id)
            || entries.contains(&id)
        {
            continue;
        }
        let mut pass = Pass::new(f, &pure, &makes, &rets);
        pass.base = program.functions.len() as u32;
        pass.next_slot = next_slot;
        let mut body = f.body.clone();
        let mut vars = f.vars.clone();
        pass.replace(&mut body, &mut vars);
        if pass.made.is_empty() {
            continue;
        }
        sweep(&mut body, &f.params);
        next_slot = pass.next_slot;
        let made = std::mem::take(&mut pass.functions);
        let target = &mut program.functions[index];
        target.body = body;
        target.vars = vars;
        program
            .functions
            .extend(made.into_iter().map(|f| f.expect("made")));
    }
}

/// What a function's variables are set to.
struct Pass<'a> {
    function: &'a Function,
    pure: &'a [bool],
    makes: &'a [bool],
    rets: &'a [Ty],
    /// The value of each variable set once, by a `let`.
    def: HashMap<VarId, Value>,
    /// How many times each variable is set: parameters, `let` and `=`.
    sets: HashMap<VarId, u32>,
    /// The elements an array literal stores, in order: (index, value).
    literal: HashMap<VarId, Vec<(VarId, VarId)>>,
    /// The variables whose object a statement changes in place, other
    /// than an array literal its elements fill.
    changed: HashSet<VarId>,
    constant: HashMap<VarId, bool>,
    /// The slot and the function of each call kept.
    made: HashMap<VarId, (i64, FuncId)>,
    /// The functions made, by index from `base`.
    functions: Vec<Option<Function>>,
    base: u32,
    next_slot: i64,
}

/// A function being made: the variables it has, from the original's.
struct Made {
    map: HashMap<VarId, VarId>,
    vars: Vec<Ty>,
    body: Vec<Stmt>,
}

impl Made {
    fn var(&mut self, ty: Ty) -> VarId {
        self.vars.push(ty);
        VarId(self.vars.len() as u32 - 1)
    }
}

impl<'a> Pass<'a> {
    fn new(function: &'a Function, pure: &'a [bool], makes: &'a [bool], rets: &'a [Ty]) -> Self {
        let mut pass = Pass {
            function,
            pure,
            makes,
            rets,
            def: HashMap::new(),
            sets: HashMap::new(),
            literal: HashMap::new(),
            changed: HashSet::new(),
            constant: HashMap::new(),
            made: HashMap::new(),
            functions: Vec::new(),
            base: 0,
            next_slot: 0,
        };
        for p in &function.params {
            *pass.sets.entry(*p).or_default() += 1;
        }
        pass.read(&function.body);
        // A store into an array other than its literal's changes it.
        let mut stored: HashMap<VarId, usize> = HashMap::new();
        each(&function.body, &mut |stmt| {
            if let Stmt::StoreElement(a, ..) = stmt {
                *stored.entry(*a).or_default() += 1;
            }
        });
        for (a, n) in stored {
            if pass.literal.get(&a).map_or(0, Vec::len) != n {
                pass.changed.insert(a);
            }
        }
        pass
    }

    /// Reads what `stmts`, and the statements in them, set and change.
    fn read(&mut self, stmts: &[Stmt]) {
        for (at, stmt) in stmts.iter().enumerate() {
            match stmt {
                Stmt::Let(v, value) => {
                    *self.sets.entry(*v).or_default() += 1;
                    self.def.insert(*v, value.clone());
                    if matches!(value, Value::Runtime("hex_array_new", _)) {
                        // The elements of a literal follow it, each stored
                        // after the constant of its index.
                        let mut stores = Vec::new();
                        for next in &stmts[at + 1..] {
                            match next {
                                Stmt::StoreElement(a, i, x) if a == v => stores.push((*i, *x)),
                                Stmt::Let(_, Value::Const(_)) => {}
                                _ => break,
                            }
                        }
                        self.literal.insert(*v, stores);
                    }
                }
                Stmt::Assign(v, _) => *self.sets.entry(*v).or_default() += 1,
                Stmt::Store(v, ..) | Stmt::DecField(v, _) | Stmt::DecElement(v, _) => {
                    self.changed.insert(*v);
                }
                Stmt::If { then, else_, .. } => {
                    self.read(then);
                    self.read(else_);
                }
                Stmt::Loop { body, step, .. } => {
                    self.read(body);
                    self.read(step);
                }
                Stmt::Block { body, .. } => self.read(body),
                _ => {}
            }
        }
    }

    /// Whether `v` is a constant (see the module's text).
    fn constant(&mut self, v: VarId) -> bool {
        if let Some(&known) = self.constant.get(&v) {
            return known;
        }
        // A cycle cannot happen: a variable set once is set before it is
        // read. Say no while looking, to be safe.
        self.constant.insert(v, false);
        let known = self.sets.get(&v) == Some(&1)
            && !self.changed.contains(&v)
            && match self.def.get(&v).cloned() {
                Some(value) => self.constant_value(v, &value),
                None => false,
            };
        self.constant.insert(v, known);
        known
    }

    fn constant_value(&mut self, v: VarId, value: &Value) -> bool {
        let all = |pass: &mut Self, vars: &[VarId]| vars.iter().all(|u| pass.constant(*u));
        match value {
            Value::Const(_) | Value::FuncAddr(_) | Value::Table(_) => true,
            Value::Construct {
                fields,
                alloc: Alloc::Heap,
                ..
            } => all(self, fields),
            Value::Call(g, args) | Value::Borrow(g, args) => {
                self.pure[g.0 as usize] && all(self, args)
            }
            Value::Runtime("hex_array_new", args) => {
                let stores = self.literal.get(&v).cloned().unwrap_or_default();
                all(self, args)
                    && stores
                        .iter()
                        .all(|(i, x)| self.constant(*i) && self.constant(*x))
            }
            Value::Runtime(symbol, args) => {
                pure_runtime(symbol) && !changes(symbol) && all(self, args)
            }
            Value::Not(u)
            | Value::Neg(u, _)
            | Value::IntToFloat(u)
            | Value::IntToInt(u)
            | Value::Tag(u)
            | Value::Bare(u, _)
            | Value::Field(u, _)
            | Value::Length(u) => self.constant(*u),
            Value::Arith(_, a, b, _) | Value::Compare(_, a, b) | Value::Element(a, b) => {
                self.constant(*a) && self.constant(*b)
            }
            _ => false,
        }
    }

    /// Whether `v` is a call to keep.
    fn kept(&mut self, v: VarId) -> bool {
        let Some(Value::Call(g, _)) = self.def.get(&v) else {
            return false;
        };
        let g = g.0 as usize;
        self.rets[g] == Ty::Obj
            && self.makes[g]
            && self.function.vars[v.0 as usize] == Ty::Obj
            && self.constant(v)
    }

    /// The slot and function of kept call `v`, made the first time; `None`
    /// when the slots ran out.
    fn slot(&mut self, v: VarId) -> Option<(i64, FuncId)> {
        if let Some(&known) = self.made.get(&v) {
            return Some(known);
        }
        if self.next_slot >= SLOTS {
            return None;
        }
        let slot = self.next_slot;
        self.next_slot += 1;
        let func = FuncId(self.base + self.functions.len() as u32);
        self.made.insert(v, (slot, func));
        let index = self.functions.len();
        self.functions.push(None);
        let mut made = Made {
            map: HashMap::new(),
            vars: Vec::new(),
            body: Vec::new(),
        };
        let result = self.compute(v, &mut made);
        made.body.push(Stmt::Return(result));
        self.functions[index] = Some(Function {
            name: format!("{}.once{slot}", self.function.name),
            export: None,
            conv: Conv::Hex,
            params: Vec::new(),
            ret: Ty::Obj,
            vars: made.vars,
            body: made.body,
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        Some((slot, func))
    }

    /// The value of constant `v` in `made`: its slot read if it is a call
    /// kept, else computed there.
    fn value(&mut self, v: VarId, made: &mut Made) -> VarId {
        if let Some(&known) = made.map.get(&v) {
            return known;
        }
        let var = if self.kept(v) {
            match self.slot(v) {
                Some((slot, func)) => {
                    let var = made.var(Ty::Obj);
                    let stmts = read_slot(slot, func, var, &mut made.vars);
                    made.body.extend(stmts);
                    var
                }
                None => self.compute(v, made),
            }
        } else {
            self.compute(v, made)
        };
        made.map.insert(v, var);
        var
    }

    /// Constant `v` computed in `made`, with what it is made of first.
    fn compute(&mut self, v: VarId, made: &mut Made) -> VarId {
        let mut value = self.def[&v].clone();
        let mut map = HashMap::new();
        for (u, _) in value.uses() {
            let var = self.value(u, made);
            map.insert(u, var);
        }
        rename_value(&mut value, &|u| map[&u]);
        let var = made.var(self.function.vars[v.0 as usize]);
        made.body.push(Stmt::Let(var, value));
        made.map.insert(v, var);
        for (i, x) in self.literal.get(&v).cloned().unwrap_or_default() {
            let i = self.value(i, made);
            let x = self.value(x, made);
            made.body.push(Stmt::StoreElement(var, i, x));
        }
        var
    }

    /// Puts a slot read in place of each call kept in `stmts`.
    fn replace(&mut self, stmts: &mut Vec<Stmt>, vars: &mut Vec<Ty>) {
        let mut out = Vec::with_capacity(stmts.len());
        for mut stmt in std::mem::take(stmts) {
            match &mut stmt {
                Stmt::Let(v, _) if self.kept(*v) => {
                    if let Some((slot, func)) = self.slot(*v) {
                        out.extend(read_slot(slot, func, *v, vars));
                        continue;
                    }
                }
                Stmt::If { then, else_, .. } => {
                    self.replace(then, vars);
                    self.replace(else_, vars);
                }
                Stmt::Loop { body, step, .. } => {
                    self.replace(body, vars);
                    self.replace(step, vars);
                }
                Stmt::Block { body, .. } => self.replace(body, vars),
                _ => {}
            }
            out.push(stmt);
        }
        *stmts = out;
    }
}

/// `target` set to what slot `slot` holds, after `func` filled it if it
/// was empty.
fn read_slot(slot: i64, func: FuncId, target: VarId, vars: &mut Vec<Ty>) -> Vec<Stmt> {
    let mut var = |ty: Ty| {
        vars.push(ty);
        VarId(vars.len() as u32 - 1)
    };
    let id = var(I64);
    let ready = var(Ty::Bool);
    let got = var(Ty::Obj);
    let new = var(Ty::Obj);
    let kept = var(Ty::Obj);
    vec![
        Stmt::Let(id, Value::Const(Const::Int(slot.into()))),
        Stmt::Let(ready, Value::Runtime("hex_once_ready", vec![id])),
        Stmt::If {
            cond: ready,
            then: vec![
                Stmt::Let(got, Value::Runtime("hex_once_get", vec![id])),
                Stmt::Assign(target, got),
            ],
            else_: vec![
                Stmt::Let(new, Value::Call(func, Vec::new())),
                Stmt::Let(kept, Value::Runtime("hex_once_put", vec![id, new])),
                Stmt::Assign(target, kept),
            ],
        },
    ]
}

/// Drops the constants nothing reads any more: a `let` of a value that
/// cannot panic, with the stores of an array literal and what lowering
/// knew of its shape.
fn sweep(body: &mut Vec<Stmt>, params: &[VarId]) {
    loop {
        let mut read: HashMap<VarId, u32> = HashMap::new();
        let mut sets: HashMap<VarId, u32> = HashMap::new();
        for p in params {
            sets.insert(*p, 1);
        }
        each(body, &mut |stmt| {
            match stmt {
                // Filling an array is not reading it.
                Stmt::StoreElement(_, i, x) => {
                    *read.entry(*i).or_default() += 1;
                    *read.entry(*x).or_default() += 1;
                }
                _ => reads(stmt, &mut |v| *read.entry(v).or_default() += 1),
            }
            if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
                *sets.entry(*v).or_default() += 1;
            }
        });
        let mut gone = HashSet::new();
        each(body, &mut |stmt| {
            if let Stmt::Let(v, value) = stmt {
                if !read.contains_key(v) && sets.get(v) == Some(&1) && quiet(value) {
                    gone.insert(*v);
                }
            }
        });
        if gone.is_empty() {
            return;
        }
        drop_gone(body, &gone);
    }
}

/// Whether making `value` can be left out when nothing reads it: it
/// cannot panic and changes nothing.
fn quiet(value: &Value) -> bool {
    match value {
        Value::Const(_)
        | Value::FuncAddr(_)
        | Value::Not(_)
        | Value::IntToFloat(_)
        | Value::IntToInt(_)
        | Value::Tag(_)
        | Value::Bare(..)
        | Value::Field(..)
        | Value::Unbox(_)
        | Value::Length(_)
        | Value::Compare(..)
        | Value::Table(_)
        | Value::Runtime("hex_array_new" | "hex_array_from", _) => true,
        Value::Construct { alloc, .. } => *alloc == Alloc::Heap,
        _ => false,
    }
}

fn drop_gone(stmts: &mut Vec<Stmt>, gone: &HashSet<VarId>) {
    stmts.retain(|stmt| match stmt {
        Stmt::Let(v, _) | Stmt::StoreElement(v, ..) | Stmt::Shape(v, ..) => !gone.contains(v),
        _ => true,
    });
    for stmt in stmts {
        match stmt {
            Stmt::If { then, else_, .. } => {
                drop_gone(then, gone);
                drop_gone(else_, gone);
            }
            Stmt::Loop { body, step, .. } => {
                drop_gone(body, gone);
                drop_gone(step, gone);
            }
            Stmt::Block { body, .. } => drop_gone(body, gone),
            _ => {}
        }
    }
}
