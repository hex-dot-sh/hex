//! A second look at which closures change a `let mut` (reference, sections
//! 4 and 5, D10).
//!
//! A `let mut` variable that a closure changes lives in a box, an object
//! that the function and the closure share ([`crate::lower`], module
//! `closures`). `hex_types::escape` refuses a closure that may run later, or
//! on another task, from the syntax: it knows each way to keep a value, and
//! a way it does not know is a hole. This module asks the same of the IR,
//! where every way to use a value is one of a few statements, and from the
//! other side: it follows each box from where it is made, through every
//! variable, closure and call that gets it, and refuses whatever is not
//! known to be a use on the spot.
//!
//! What may be done with a box, or with a closure that holds one:
//!
//! - it is copied to another variable;
//! - a closure captures it, which is then followed too, and so is what its
//!   code does with what it captured;
//! - it is an argument of a call to a function whose code is known, which
//!   is followed there;
//! - the closure is called, and the box is read and written;
//! - it is given to one of the runtime's functions in [`ON_THE_SPOT`].
//!
//! Everything else keeps it: a `return`, a record, variant or tuple, an
//! array, a top-level value, an argument of a closure (whose code is not
//! known), and any other function of the runtime.
//!
//! A closure that changes a variable without a box changes a copy of its
//! own, and the program computes something else than it says. So what a
//! closure captured is never assigned either.
//!
//! One type of the stdlib is a promise too: an `Iter.t<'a>` is a function
//! that runs the closure it gets on the spot, which is how `Iter.take`
//! counts in a `let mut`. It is `opaque`, so only `Iter` makes one. In that
//! file a closure may be given to a function that is not known, and each
//! iterator made there ([`Iterators`]) is followed as if a box came in.
//!
//! What this finds is a bug of the compiler, so it runs when types are
//! checked again ([`hex_types::recheck::enabled`]).

use std::collections::{HashMap, HashSet};

use crate::ir::{FuncId, Function, Program, Stmt, Ty, Value, VarId};
use crate::rc::each_block;

/// The tag that lowering gives the box of the variable `n`, as `BOX + n`,
/// until [`unmark`] makes it 0. No code reads the tag of a box.
pub const BOX: u32 = 1 << 31;

/// The functions of the runtime that may get a closure which changes a
/// `let mut`, with the position of the closure: each calls it before it
/// returns, on the task that calls, and keeps nothing of it. This list is
/// the one thing taken on trust here; the comments say what each promise
/// rests on, and `runtime_functions_run_a_closure_on_the_spot` of the
/// end-to-end tests runs them all.
pub const ON_THE_SPOT: &[(&str, usize)] = &[
    // These three take the closure over and call it with `unwind::enter`, on
    // this task's stack; `enter` comes back when it returned or unwound, and
    // the caller the compiler made has released it by then. Only then does
    // `scope` wait for the tasks of the scope, which got closures of their
    // own from `hex_task_spawn` and `hex_task_start`.
    ("hex_task_scope", 0),
    ("hex_task_isolate", 0),
    ("hex_task_steady", 0),
    // These borrow the closure and call it once with `Call::run_in`, the same
    // `enter`; what they put in the scope is the mock, clock or collector.
    ("hex_fs_memory_run", 1),
    ("hex_process_mock_run", 1),
    ("hex_time_fixed_run", 1),
    ("hex_env_vars_run", 1),
    ("hex_log_collect_run", 1),
    ("hex_http_mock_run", 1),
    ("hex_crypto_seeded_run", 1),
    // Takes it over and calls it with `Call::run_once` in `run_case`, or
    // releases it when `-run` leaves the test out. What the test's record
    // keeps is its name and output.
    ("hex_test_run", 1),
    // Not a closure but the box itself: it says in which arena the box is.
    ("hex_arena_keep", 0),
];

/// The functions made of the file of `Iter`.
#[derive(Debug, Default)]
pub struct Iterators {
    /// Every one: there a function that gets a closure is an iterator.
    pub inside: HashSet<FuncId>,
    /// The code of the iterators, which get the closure after themselves.
    pub made: Vec<FuncId>,
}

/// Something kept that may not be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The number of the variable; `None` when a closure changes a copy, or
    /// an iterator keeps what it gets.
    pub variable: Option<u32>,
    /// What keeps it: "`Main.keep` returns it".
    pub how: String,
}

/// Where a box or its closure arrives in a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// Its parameter with this index.
    Param(FuncId, usize),
    /// What the closure whose code this is captured in this slot.
    Captured(FuncId, u32),
}

/// Makes the tag of every box 0, as that of any other object of one shape.
pub fn unmark(program: &mut Program) {
    fn stmts(list: &mut [Stmt]) {
        for stmt in list {
            match stmt {
                Stmt::Let(_, Value::Construct { tag, .. }) if *tag >= BOX => *tag = 0,
                Stmt::If { then, else_, .. } => {
                    stmts(then);
                    stmts(else_);
                }
                Stmt::Loop { body, step, .. } => {
                    stmts(body);
                    stmts(step);
                }
                Stmt::Block { body, .. } => stmts(body),
                _ => {}
            }
        }
    }
    for function in &mut program.functions {
        stmts(&mut function.body);
    }
}

/// The boxes, and closures that hold them, that something may keep, and the
/// closures that change a copy.
pub fn check(program: &Program, iterators: &Iterators) -> Vec<Problem> {
    let codes: Vec<HashMap<VarId, FuncId>> = program.functions.iter().map(addresses).collect();
    let mut look = Look {
        program,
        iterators,
        codes: &codes,
        made: makers(program, &codes),
        problems: Vec::new(),
    };
    for (i, function) in program.functions.iter().enumerate() {
        let mut boxes = Vec::new();
        each_block(&function.body, &mut |stmts| {
            for stmt in stmts {
                if let Stmt::Let(var, Value::Construct { tag, .. }) = stmt {
                    if *tag >= BOX {
                        boxes.push((*var, *tag - BOX));
                    }
                }
            }
        });
        for (var, variable) in boxes {
            look.follow(FuncId(i as u32), var, Some(variable));
        }
    }
    for code in &iterators.made {
        if let Some(closure) = program.functions[code.0 as usize].params.get(1) {
            look.follow(*code, *closure, None);
        }
    }
    look.copies();
    look.problems
}

/// The variables of `function` that hold the address of a function.
fn addresses(function: &Function) -> HashMap<VarId, FuncId> {
    let mut found = HashMap::new();
    each_block(&function.body, &mut |stmts| {
        for stmt in stmts {
            if let Stmt::Let(var, Value::FuncAddr(code)) = stmt {
                found.insert(*var, *code);
            }
        }
    });
    found
}

/// Of the code of a closure, each place that makes one of it: the function
/// there, and the fields.
type Makers<'a> = HashMap<FuncId, Vec<(FuncId, &'a [VarId])>>;

fn makers<'a>(program: &'a Program, codes: &[HashMap<VarId, FuncId>]) -> Makers<'a> {
    fn walk<'a>(stmts: &'a [Stmt], f: &mut impl FnMut(&'a [VarId])) {
        for stmt in stmts {
            match stmt {
                Stmt::Let(_, Value::Construct { fields, .. }) => f(fields),
                Stmt::If { then, else_, .. } => {
                    walk(then, f);
                    walk(else_, f);
                }
                Stmt::Loop { body, step, .. } => {
                    walk(body, f);
                    walk(step, f);
                }
                Stmt::Block { body, .. } => walk(body, f),
                _ => {}
            }
        }
    }
    let mut made = Makers::new();
    for (i, function) in program.functions.iter().enumerate() {
        walk(&function.body, &mut |fields| {
            if let Some(code) = fields.first().and_then(|first| codes[i].get(first)) {
                let maker = (FuncId(i as u32), fields);
                made.entry(*code).or_default().push(maker);
            }
        });
    }
    made
}

struct Look<'a> {
    program: &'a Program,
    iterators: &'a Iterators,
    /// [`addresses`] of each function.
    codes: &'a [HashMap<VarId, FuncId>],
    made: Makers<'a>,
    problems: Vec<Problem>,
}

impl Look<'_> {
    fn function(&self, id: FuncId) -> &Function {
        &self.program.functions[id.0 as usize]
    }

    /// Follows `var` of `function`, the box of `variable` or what an iterator
    /// gets, until the first thing that keeps it.
    fn follow(&mut self, function: FuncId, var: VarId, variable: Option<u32>) {
        let mut next = Vec::new();
        let mut kept = self.uses(function, HashSet::from([var]), &mut next);
        let mut seen = HashSet::new();
        while let (None, Some(place)) = (&kept, next.pop()) {
            if !seen.insert(place) {
                continue;
            }
            let (id, vars) = match place {
                Place::Param(id, index) => match self.function(id).params.get(index) {
                    Some(param) => (id, HashSet::from([*param])),
                    None => {
                        kept = Some("a call of it gives more than it takes".to_string());
                        continue;
                    }
                },
                Place::Captured(id, slot) => (id, captured(self.function(id), Some(slot))),
            };
            kept = self.uses(id, vars, &mut next);
        }
        if let Some(how) = kept {
            self.problems.push(Problem { variable, how });
        }
    }

    /// What `function` does with the variables `held` and all that get
    /// their value: the places it goes to in other functions are added to
    /// `next`, and what keeps it is the result.
    fn uses(&self, id: FuncId, mut held: HashSet<VarId>, next: &mut Vec<Place>) -> Option<String> {
        let function = self.function(id);
        // The variables that get the value, whatever the order of the
        // statements: one in a loop may come before.
        loop {
            let before = held.len();
            each_block(&function.body, &mut |stmts| {
                for stmt in stmts {
                    match stmt {
                        Stmt::Assign(to, from) if held.contains(from) => {
                            held.insert(*to);
                        }
                        Stmt::Let(to, Value::Construct { fields, .. })
                            if self.code_of(id, fields).is_some()
                                && fields.iter().any(|v| held.contains(v)) =>
                        {
                            held.insert(*to);
                        }
                        _ => {}
                    }
                }
            });
            if held.len() == before {
                break;
            }
        }
        let mut kept = None;
        let mut keep = |how: String| {
            if kept.is_none() {
                kept = Some(format!("`{}` {how}", function.name));
            }
        };
        each_block(&function.body, &mut |stmts| {
            for stmt in stmts {
                match stmt {
                    Stmt::Return(v) if held.contains(v) => keep("returns it".to_string()),
                    Stmt::Results(vs) if vs.iter().any(|v| held.contains(v)) => {
                        keep("returns it".to_string())
                    }
                    Stmt::SetGlobal(_, v) if held.contains(v) => {
                        keep("puts it in a top-level value".to_string())
                    }
                    Stmt::Store(_, _, v) | Stmt::StoreElement(_, _, v) if held.contains(v) => {
                        keep("puts it in another value".to_string())
                    }
                    Stmt::Let(_, value) => {
                        if let Some(how) = self.value(id, value, &held, next) {
                            keep(how);
                        }
                    }
                    _ => {}
                }
            }
        });
        kept
    }

    /// What `value`, computed in the function `id`, does with `held`.
    fn value(
        &self,
        id: FuncId,
        value: &Value,
        held: &HashSet<VarId>,
        next: &mut Vec<Place>,
    ) -> Option<String> {
        let at = |vars: &[VarId]| -> Vec<usize> {
            (vars.iter().enumerate())
                .filter(|(_, v)| held.contains(v))
                .map(|(i, _)| i)
                .collect()
        };
        match value {
            Value::Call(callee, args) | Value::Borrow(callee, args) => {
                next.extend(at(args).into_iter().map(|i| Place::Param(*callee, i)));
                None
            }
            Value::CallClosure(closure, args) => {
                let inside = at(args);
                if inside.is_empty() || self.iterators.inside.contains(&id) {
                    return None;
                }
                let Some(codes) = self.codes_of(id, *closure) else {
                    return Some("gives it to a function that is not known there".to_string());
                };
                // The closure itself is the first parameter.
                for code in codes {
                    next.extend(inside.iter().map(|i| Place::Param(code, i + 1)));
                }
                None
            }
            Value::Runtime(symbol, args) => (at(args).into_iter())
                .find(|i| !ON_THE_SPOT.contains(&(*symbol, *i)))
                .map(|_| format!("gives it to `{symbol}`")),
            Value::Construct { fields, .. } => {
                let inside = at(fields);
                if inside.is_empty() {
                    return None;
                }
                let Some(code) = self.code_of(id, fields) else {
                    return Some("puts it in another value".to_string());
                };
                let slots = slots(self.function(id), fields);
                next.extend(inside.iter().map(|i| Place::Captured(code, slots[*i])));
                // The closure has itself as its first parameter.
                next.push(Place::Param(code, 0));
                None
            }
            Value::Reset(v) | Value::Emptied(v, _) => held
                .contains(v)
                .then(|| "builds another value in it".to_string()),
            // These read the box, or say something of it.
            Value::Const(_)
            | Value::FuncAddr(_)
            | Value::NoReuse
            | Value::Tag(_)
            | Value::Bare(..)
            | Value::Arith(..)
            | Value::Neg(..)
            | Value::Not(_)
            | Value::Compare(..)
            | Value::Global(_)
            | Value::IntToFloat(_)
            | Value::IntToInt(_)
            | Value::Field(..)
            | Value::Peek(..)
            | Value::Unbox(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::PeekElement(..)
            | Value::CoverCounters
            | Value::Table(_)
            | Value::Part(..) => None,
        }
    }

    /// The code of the closure made of `fields` in the function `id`, or
    /// `None` when they make another object: only a closure starts with the
    /// address of a function.
    fn code_of(&self, id: FuncId, fields: &[VarId]) -> Option<FuncId> {
        self.codes[id.0 as usize].get(fields.first()?).copied()
    }

    /// The codes that the closure in `var` of the function `id` may have:
    /// that of a local function, which is made there or was captured. `None`
    /// when it may come from anywhere else.
    fn codes_of(&self, id: FuncId, var: VarId) -> Option<HashSet<FuncId>> {
        let mut codes = HashSet::new();
        let mut seen = HashSet::new();
        let mut next = vec![(id, var)];
        while let Some((id, var)) = next.pop() {
            if !seen.insert((id, var)) {
                continue;
            }
            let function = self.function(id);
            // A closure is its own first parameter; any other is given.
            let itself = function
                .params
                .first()
                .filter(|_| self.made.contains_key(&id));
            let mut known = 0;
            let mut unknown = false;
            if itself == Some(&var) {
                codes.insert(id);
                known += 1;
            } else if function.params.contains(&var) {
                return None;
            }
            each_block(&function.body, &mut |stmts| {
                for stmt in stmts {
                    match stmt {
                        Stmt::Assign(to, from) if *to == var => {
                            next.push((id, *from));
                            known += 1;
                        }
                        Stmt::Let(to, value) if *to == var => {
                            known += 1;
                            unknown |= !match value {
                                Value::Construct { fields, .. } => {
                                    let code = self.code_of(id, fields);
                                    codes.extend(code);
                                    code.is_some()
                                }
                                Value::Field(object, slot) | Value::Peek(object, slot)
                                    if itself == Some(object) =>
                                {
                                    self.captured_from(id, *slot, &mut next)
                                }
                                _ => false,
                            };
                        }
                        _ => {}
                    }
                }
            });
            if unknown || known == 0 {
                return None;
            }
        }
        Some(codes)
    }

    /// Adds to `next` what is put in the `slot` of each closure with the
    /// code `id`, where it is made; whether something is each time.
    fn captured_from(&self, id: FuncId, slot: u32, next: &mut Vec<(FuncId, VarId)>) -> bool {
        self.made[&id].iter().all(|(maker, fields)| {
            let function = self.function(*maker);
            let found = (slots(function, fields).into_iter().zip(*fields))
                .find(|(at, v)| *at == slot && function.vars[v.0 as usize] != Ty::Unit);
            next.extend(found.map(|(_, v)| (*maker, *v)));
            found.is_some()
        })
    }

    /// Finds the closures that assign what they captured.
    fn copies(&mut self) {
        let mut found: Vec<FuncId> = self.made.keys().copied().collect();
        found.sort();
        for id in found {
            let function = self.function(id);
            let own = captured(function, None);
            let mut assigned = false;
            each_block(&function.body, &mut |stmts| {
                for stmt in stmts {
                    assigned |= matches!(stmt, Stmt::Assign(to, _) if own.contains(to));
                }
            });
            if assigned {
                let how = format!("`{}` changes a copy of what it captured", function.name);
                self.problems.push(Problem {
                    variable: None,
                    how,
                });
            }
        }
    }
}

/// The variables that the code of a closure reads from what it captured, in
/// `slot` or in any.
fn captured(function: &Function, slot: Option<u32>) -> HashSet<VarId> {
    let mut found = HashSet::new();
    each_block(&function.body, &mut |stmts| {
        for stmt in stmts {
            if let Stmt::Let(var, Value::Field(object, at) | Value::Peek(object, at)) = stmt {
                if function.params.first() == Some(object) && slot.is_none_or(|slot| slot == *at) {
                    found.insert(*var);
                }
            }
        }
    });
    found
}

/// The slot of each of `fields` in the object they make.
fn slots(function: &Function, fields: &[VarId]) -> Vec<u32> {
    let mut next = 0;
    (fields.iter())
        .map(|field| {
            let at = next;
            next += match function.vars[field.0 as usize] {
                Ty::Int { bits: 128, .. } => 2,
                Ty::Unit => 0,
                _ => 1,
            };
            at
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Alloc, Conv};

    /// A function whose variables are all objects.
    fn function(name: &str, params: u32, vars: u32, body: Vec<Stmt>) -> Function {
        Function {
            name: name.to_string(),
            export: None,
            conv: Conv::Hex,
            params: (0..params).map(VarId).collect(),
            ret: Ty::Obj,
            vars: vec![Ty::Obj; vars as usize],
            body,
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
            parts: Vec::new(),
        }
    }

    fn object(tag: u32, fields: &[u32]) -> Value {
        Value::Construct {
            tag,
            fields: fields.iter().map(|v| VarId(*v)).collect(),
            drop: None,
            alloc: Alloc::Heap,
        }
    }

    fn found(functions: Vec<Function>, iterators: Iterators) -> Vec<String> {
        let program = Program {
            functions,
            ..Program::default()
        };
        let problems = check(&program, &iterators);
        problems.into_iter().map(|p| p.how).collect()
    }

    #[test]
    fn an_iterator_that_keeps_what_it_gets() {
        // v0 is the iterator, v1 the closure it gets.
        let calls = Stmt::Let(VarId(2), Value::CallClosure(VarId(0), vec![VarId(1)]));
        let iterators = || Iterators {
            inside: HashSet::from([FuncId(0)]),
            made: vec![FuncId(0)],
        };
        let passes = function("passes", 2, 3, vec![calls, Stmt::Return(VarId(2))]);
        assert!(found(vec![passes], iterators()).is_empty());
        let keeps = function("keeps", 2, 2, vec![Stmt::Return(VarId(1))]);
        assert_eq!(found(vec![keeps], iterators()), ["`keeps` returns it"]);
    }

    #[test]
    fn a_closure_that_changes_a_copy() {
        // Without a box for `v1`, which the closure of the second changes.
        let code = vec![
            Stmt::Let(VarId(1), Value::Field(VarId(0), 1)),
            Stmt::Let(VarId(2), Value::Runtime("hex_array_copy", vec![VarId(1)])),
            Stmt::Assign(VarId(1), VarId(2)),
            Stmt::Return(VarId(2)),
        ];
        let makes = vec![
            Stmt::Let(VarId(1), Value::FuncAddr(FuncId(0))),
            Stmt::Let(VarId(2), object(0, &[1, 0])),
            Stmt::Let(VarId(3), Value::CallClosure(VarId(2), Vec::new())),
            Stmt::Return(VarId(3)),
        ];
        let functions = vec![function("code", 1, 3, code), function("makes", 1, 4, makes)];
        assert_eq!(
            found(functions, Iterators::default()),
            ["`code` changes a copy of what it captured"]
        );
    }

    #[test]
    fn a_box_kept_through_a_second_closure() {
        // The closure that captured the box is captured by another, which
        // gives it back.
        let inner = vec![Stmt::Return(VarId(0))];
        let outer = vec![
            Stmt::Let(VarId(1), Value::Field(VarId(0), 1)),
            Stmt::Return(VarId(1)),
        ];
        let makes = vec![
            Stmt::Let(VarId(1), object(BOX + 7, &[0])),
            Stmt::Let(VarId(2), Value::FuncAddr(FuncId(0))),
            Stmt::Let(VarId(3), object(0, &[2, 1])),
            Stmt::Let(VarId(4), Value::FuncAddr(FuncId(1))),
            Stmt::Let(VarId(5), object(0, &[4, 3])),
            Stmt::Let(VarId(6), Value::CallClosure(VarId(5), Vec::new())),
            Stmt::Return(VarId(6)),
        ];
        let functions = vec![
            function("inner", 1, 1, inner),
            function("outer", 1, 2, outer),
            function("makes", 1, 7, makes),
        ];
        let mut program = Program {
            functions,
            ..Program::default()
        };
        let problems = check(&program, &Iterators::default());
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].variable, Some(7));
        unmark(&mut program);
        assert!(check(&program, &Iterators::default()).is_empty());
    }
}
