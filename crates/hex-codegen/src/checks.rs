//! Bounds checks that cannot fail (T203), for a `--release` build.
//!
//! `Array.unsafeGet(xs, i)` panics when `i` is no index of `xs` (§7, D7),
//! so lowering tests it each time: it reads the length, and compares. In
//!
//! ```text
//! for i in 0 to Array.length(xs) - 1 { total = total + xs->Array.unsafeGet(i) }
//! ```
//!
//! the test never fails, but LLVM cannot tell: it does not know that the
//! length it reads in each round is the one the loop's end was computed
//! from. Here that is known, so the test is removed, and with it what
//! kept the loop from becoming vector code (T197).
//!
//! The test `i < length a` of a `for` loop's counter `i` is removed when
//!
//! - the counter never goes below a constant that is not negative: where
//!   it starts, counting up, or where it ends, counting down;
//! - it never goes above `length a - k` for a constant `k` of at least 1:
//!   where it ends, counting up, or where it starts, counting down;
//! - `a` there and in the test is one variable set once, or a copy set
//!   once of it, and nothing changes its array in place.
//!
//! An array's length only changes in place, through a variable that is
//! then set to a copy unless it alone holds the array (see
//! `lower::arrays`), which is a second place that sets it. So a variable
//! set once holds an array of one length for as long as it is used, which
//! is also what `for x in xs` relies on.
//!
//! Everything else stays as it was: an index computed from the counter, a
//! `while` loop, a length taken from another array.
//!
//! With `HEX_KEEP_CHECKS=1` as the compiler runs, each check found not to
//! fail stays, as an assertion: if it does fail, the program says that the
//! compiler was wrong and stops at once, where it would have read or
//! written outside the array. A panic would not do, as it only stops its
//! task and the program may go on. This is for trying the compiler, on the
//! random programs for one; such a build is slower, and is never the
//! default, not in a debug build of the compiler either: its tests look at
//! what a release build makes.

use std::collections::{HashMap, HashSet};

use crate::ir::{
    ArithOp, Charge, CmpOp, Const, FuncId, Function, Location, Program, Stmt, StrId, Ty, Value,
    VarId,
};

/// Whether the checks that cannot fail stay as assertions:
/// `HEX_KEEP_CHECKS=1`.
pub fn kept() -> bool {
    std::env::var_os("HEX_KEEP_CHECKS").is_some_and(|value| value != "0")
}

/// Removes the bounds checks that cannot fail from every function but the
/// uncounted ones, in a program that counts nothing yet. With `keep` they
/// become assertions.
pub fn remove(program: &mut Program, uncounted: &HashSet<FuncId>, keep: bool) {
    let mut kept = keep.then_some(Assertions {
        strings: &mut program.strings,
        locations: &program.locations,
        vars: Vec::new(),
    });
    for (i, function) in program.functions.iter_mut().enumerate() {
        if !uncounted.contains(&FuncId(i as u32)) {
            function_checks(function, kept.as_mut());
        }
    }
}

/// What makes an assertion of a check.
struct Assertions<'a> {
    strings: &'a mut Vec<Vec<u8>>,
    locations: &'a [Location],
    /// The variables of the function at hand.
    vars: Vec<Ty>,
}

impl Assertions<'_> {
    fn let_(&mut self, ty: Ty, value: Value, out: &mut Vec<Stmt>) -> VarId {
        let v = VarId(self.vars.len() as u32);
        self.vars.push(ty);
        out.push(Stmt::Let(v, value));
        v
    }

    /// `else_`, which makes a message and panics with it, as what says that
    /// the compiler was wrong and stops the program.
    fn stop(&mut self, mut else_: Vec<Stmt>) -> Vec<Stmt> {
        let Some(Stmt::Panic(message, at)) = else_.pop() else {
            unreachable!("in_bounds looked");
        };
        let at = &self.locations[at.0 as usize];
        let text = format!(
            "internal error: the check of the index at {}:{}:{} was left out as one that cannot \
             fail, and it fails; this is a bug in Hex, please report it: ",
            at.file, at.line, at.col
        );
        let id = StrId(self.strings.len() as u32);
        self.strings.push(text.into_bytes());
        let out = &mut else_;
        let text = self.let_(Ty::Obj, Value::Const(Const::Str(id)), out);
        let both = Value::Runtime("hex_string_concat", vec![text, message]);
        let both = self.let_(Ty::Obj, both, out);
        let say = Value::Runtime("hex_console_error_string", vec![both]);
        self.let_(Ty::Unit, say, out);
        // A trap, in both backends.
        out.push(Stmt::Unreachable);
        else_
    }
}

/// What is known of the variables of one function.
struct Facts {
    /// How many statements set each variable; a parameter is set once as
    /// the function starts.
    sets: Vec<u32>,
    /// The value of each variable a `let` sets.
    values: HashMap<VarId, Value>,
    /// For each variable an assignment sets, what it copies.
    copies: HashMap<VarId, Vec<VarId>>,
    /// The variables whose object something changes in place, or may.
    changed: HashSet<VarId>,
}

impl Facts {
    fn of(function: &Function) -> Facts {
        let mut facts = Facts {
            sets: vec![0; function.vars.len()],
            values: HashMap::new(),
            copies: HashMap::new(),
            changed: HashSet::new(),
        };
        for param in &function.params {
            facts.sets[param.0 as usize] += 1;
        }
        each_stmt(&function.body, &mut |stmt| match stmt {
            Stmt::Let(v, value) => {
                facts.sets[v.0 as usize] += 1;
                facts.values.insert(*v, value.clone());
                match value {
                    Value::Runtime(symbol, args) if symbol.ends_with("_is_unique") => {
                        facts.changed.extend(args.iter().copied());
                    }
                    Value::Reset(x) | Value::Emptied(x, _) => {
                        facts.changed.insert(*x);
                    }
                    _ => {}
                }
            }
            Stmt::Assign(y, x) => {
                facts.sets[y.0 as usize] += 1;
                facts.copies.entry(*y).or_default().push(*x);
            }
            Stmt::Store(x, ..)
            | Stmt::StoreElement(x, ..)
            | Stmt::DecField(x, _)
            | Stmt::DecElement(x, _) => {
                facts.changed.insert(*x);
            }
            _ => {}
        });
        facts
    }

    fn once(&self, v: VarId) -> bool {
        self.sets[v.0 as usize] == 1
    }

    /// The variable `v` is a copy of, through variables set once: itself
    /// when it is none.
    fn root(&self, mut v: VarId) -> VarId {
        while self.once(v) {
            match self.copies.get(&v).map(Vec::as_slice) {
                Some([from]) => v = *from,
                _ => break,
            }
        }
        v
    }

    /// The value of `v`, set once by a `let`, through copies set once.
    fn value(&self, v: VarId) -> Option<&Value> {
        let v = self.root(v);
        self.values.get(&v).filter(|_| self.once(v))
    }

    fn constant(&self, v: VarId) -> Option<i128> {
        match self.value(v)? {
            Value::Const(Const::Int(n)) => Some(*n),
            _ => None,
        }
    }

    /// The array `a` when `v` is `length a - k` for a constant `k` of at
    /// least 1, and `a` holds one array of one length (see the module).
    fn below_length_of(&self, v: VarId) -> Option<VarId> {
        let Value::Arith(ArithOp::Sub | ArithOp::WrappingSub, length, k, _) = self.value(v)? else {
            return None;
        };
        if self.constant(*k)? < 1 {
            return None;
        }
        let Value::Length(array) = self.value(*length)? else {
            return None;
        };
        self.steady(*array)
    }

    /// The variable `array` is a copy of, when that one and the copies on
    /// the way are set once and never changed in place.
    fn steady(&self, array: VarId) -> Option<VarId> {
        let mut v = array;
        loop {
            if !self.once(v) || self.changed.contains(&v) {
                return None;
            }
            match self.copies.get(&v).map(Vec::as_slice) {
                Some([from]) => v = *from,
                Some(_) => return None,
                None => return Some(v),
            }
        }
    }

    /// Where the counter of a `for` loop starts: what it is set to
    /// outside the loop's own step, which sets it to itself and one.
    fn start_of(&self, counter: VarId) -> Option<VarId> {
        let sources = self.copies.get(&counter)?;
        let mut starts = sources.iter().filter(|source| {
            !matches!(
                self.values.get(source),
                Some(Value::Arith(ArithOp::WrappingAdd | ArithOp::WrappingSub, c, _, _)) if *c == counter
            )
        });
        let start = *starts.next()?;
        starts.next().is_none().then_some(start)
    }
}

/// A `for` loop being looked at: its counter, and the array whose
/// indexes the counter stays in.
#[derive(Clone, Copy)]
struct Indexes {
    counter: VarId,
    array: VarId,
}

fn function_checks(function: &mut Function, mut kept: Option<&mut Assertions>) {
    let mut any = false;
    each_stmt(&function.body, &mut |stmt| {
        any |= matches!(
            stmt,
            Stmt::Loop {
                charge: Charge::Chunks(_),
                ..
            }
        );
    });
    if !any {
        return;
    }
    let facts = Facts::of(function);
    let body = std::mem::take(&mut function.body);
    if let Some(kept) = &mut kept {
        kept.vars = std::mem::take(&mut function.vars);
    }
    function.body = block(body, &facts, &mut Vec::new(), &mut kept);
    if let Some(kept) = kept {
        function.vars = std::mem::take(&mut kept.vars);
    }
}

fn block(
    stmts: Vec<Stmt>,
    facts: &Facts,
    known: &mut Vec<Indexes>,
    kept: &mut Option<&mut Assertions>,
) -> Vec<Stmt> {
    let mut out = Vec::with_capacity(stmts.len());
    for stmt in stmts {
        match stmt {
            Stmt::If { cond, then, else_ } => {
                if then.is_empty() && in_bounds(cond, &else_, facts, known) {
                    // The index is one: nothing to test.
                    if let Some(kept) = kept {
                        out.push(Stmt::If {
                            cond,
                            then,
                            else_: kept.stop(else_),
                        });
                    }
                    continue;
                }
                out.push(Stmt::If {
                    cond,
                    then: block(then, facts, known, kept),
                    else_: block(else_, facts, known, kept),
                });
            }
            Stmt::Block { label, body } => out.push(Stmt::Block {
                label,
                body: block(body, facts, known, kept),
            }),
            Stmt::Loop {
                body,
                step,
                held,
                charge,
            } => {
                let indexes = match charge {
                    Charge::Chunks(chunks) => indexes_of(&chunks, &body, facts),
                    _ => None,
                };
                known.extend(indexes);
                let body = block(body, facts, known, kept);
                if indexes.is_some() {
                    known.pop();
                }
                let step = block(step, facts, known, kept);
                out.push(Stmt::Loop {
                    body,
                    step,
                    held,
                    charge,
                });
            }
            stmt => out.push(stmt),
        }
    }
    out
}

/// The array whose indexes the counter of a `for` loop stays in, when
/// there is one (see the module).
fn indexes_of(chunks: &crate::ir::Chunks, body: &[Stmt], facts: &Facts) -> Option<Indexes> {
    let counter = chunks.counter;
    // The body leaves the counter as it is; the step counts.
    let mut set = false;
    each_stmt(body, &mut |stmt| {
        if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
            set |= *v == counter;
        }
    });
    if set {
        return None;
    }
    let start = facts.start_of(counter)?;
    let (lowest, highest) = if chunks.down {
        (chunks.end, start)
    } else {
        (start, chunks.end)
    };
    if facts.constant(lowest)? < 0 {
        return None;
    }
    let array = facts.below_length_of(highest)?;
    Some(Indexes { counter, array })
}

/// Whether `cond` is the test of an index that `known` says is one, with
/// `else_` the panic for an index that is none.
fn in_bounds(cond: VarId, else_: &[Stmt], facts: &Facts, known: &[Indexes]) -> bool {
    if !matches!(else_.last(), Some(Stmt::Panic(..))) {
        return false;
    }
    let Some(Value::Compare(CmpOp::Lt, index, length)) = facts.value(cond) else {
        return false;
    };
    let Some(Value::IntToInt(index)) = facts.value(*index) else {
        return false;
    };
    let Some(Value::Length(array)) = facts.value(*length) else {
        return false;
    };
    let index = facts.root(*index);
    let Some(array) = facts.steady(*array) else {
        return false;
    };
    known.iter().any(|k| k.counter == index && k.array == array)
}

/// Calls `f` with every statement in `stmts`, nested ones too.
fn each_stmt(stmts: &[Stmt], f: &mut impl FnMut(&Stmt)) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Chunks, Conv, LocId};

    #[test]
    fn a_check_left_out_can_stay_as_an_assertion() {
        // `for i in 0 to length xs - 1 { xs[i] }`.
        let v = VarId;
        let int = |signed| Ty::Int { bits: 64, signed };
        let (i, u) = (int(true), int(false));
        let set = |x: u32, value| Stmt::Let(v(x), value);
        let at = LocId(0);
        let sub = Value::Arith(ArithOp::WrappingSub, v(2), v(3), at);
        let add = Value::Arith(ArithOp::WrappingAdd, v(5), v(3), at);
        let index = vec![
            set(6, Value::Length(v(0))),
            set(7, Value::IntToInt(v(5))),
            set(8, Value::Compare(CmpOp::Lt, v(7), v(6))),
            Stmt::If {
                cond: v(8),
                then: Vec::new(),
                else_: vec![
                    set(9, Value::Runtime("hex_index_message", vec![v(5), v(6)])),
                    Stmt::Panic(v(9), at),
                ],
            },
            set(10, Value::Element(v(0), v(5))),
        ];
        let function = Function {
            name: "f".to_string(),
            export: None,
            conv: Conv::Hex,
            params: vec![v(0)],
            ret: Ty::Unit,
            vars: vec![
                Ty::Obj,
                i,
                i,
                i,
                i,
                i,
                u,
                u,
                Ty::Bool,
                Ty::Obj,
                i,
                i,
                Ty::Unit,
            ],
            body: vec![
                set(1, Value::Const(Const::Int(0))),
                set(2, Value::Length(v(0))),
                set(3, Value::Const(Const::Int(1))),
                set(4, sub),
                Stmt::Assign(v(5), v(1)),
                Stmt::Loop {
                    body: index,
                    step: vec![set(11, add), Stmt::Assign(v(5), v(11))],
                    held: Vec::new(),
                    charge: Charge::Chunks(Chunks {
                        counter: v(5),
                        end: v(4),
                        down: false,
                        label: 0,
                        at,
                    }),
                },
                set(12, Value::Const(Const::Unit)),
                Stmt::Return(v(12)),
            ],
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
            parts: Vec::new(),
        };
        let shown = |keep: bool| {
            let mut program = Program {
                functions: vec![function.clone()],
                locations: vec![Location {
                    file: "main.hex".to_string(),
                    line: 3,
                    col: 5,
                }],
                ..Program::default()
            };
            remove(&mut program, &HashSet::new(), keep);
            let text = program.to_string();
            let from = text.find("  loop").unwrap();
            (program.strings, text[from..].to_string())
        };
        let (strings, left_out) = shown(false);
        assert!(
            strings.is_empty() && !left_out.contains("if "),
            "{left_out}"
        );
        let (strings, kept) = shown(true);
        insta::assert_snapshot!(String::from_utf8(strings.concat()).unwrap(), @"internal error: the check of the index at main.hex:3:5 was left out as one that cannot fail, and it fails; this is a bug in Hex, please report it:");
        insta::assert_snapshot!(kept, @"
          loop in chunks {
            v6: u64 = length v0
            v7: u64 = int_to_int v5
            v8: bool = lt v7, v6
            if v8 {
            } else {
              v9: obj = runtime hex_index_message(v5, v6)
              v13: obj = str0
              v14: obj = runtime hex_string_concat(v13, v9)
              v15: unit = runtime hex_console_error_string(v14)
              unreachable
            }
            v10: i64 = element v0[v5]
          } step {
            v11: i64 = wrappingadd v5, v3
            v5 = v11
          }
          v12: unit = ()
          return v12
        }
        ");
    }
}
