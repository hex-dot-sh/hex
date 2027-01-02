//! JSON written straight into the text around it, for a `--release` build.
//!
//! A derived `Json.Codec.toJson` writes an object as text and gives it in
//! a `Written` (`lib/core/Json.hex`); the writer of the value around it
//! then copies that text into its own. Most objects in a JSON value are
//! inside another, so this pass makes a second form of such a function,
//! which takes the text written so far and goes on in it:
//!
//! ```text
//! toJson(x)        t = append_open '{' .. u = append_close t; return Written(u)
//! toJson.into(s,x) t = append_begin s '{' .. u = append_close t; return u
//! ```
//!
//! and where a value given by the first form is only put in a text, the
//! second is called in its place. It runs before anything is inlined,
//! while each function still has the shape its source gives it.
//!
//! - **Which functions**: one parameter or more, one `append_open`, and
//!   each `return` gives a `Written` of a closed text; or each `return`
//!   gives the result of such a function, as the writer of `array` does.
//! - **Which calls**: the result is used once, by `append_value`, and only
//!   the writing of a key may come between the two, so that what happens
//!   happens in the same order.

use std::collections::{HashMap, HashSet};

use hex_runtime::json::WRITTEN_TAG;

use crate::inline::{each_stmt, reads};
use crate::ir::{Conv, FuncId, Function, Program, Stmt, Ty, Value, VarId};

const OPEN: &str = "hex_json_append_open";
const BEGIN: &str = "hex_json_append_begin";
const CLOSE: &str = "hex_json_append_close";
const KEY: &str = "hex_json_append_key";
const VALUE: &str = "hex_json_append_value";

/// How often each variable of a function is set and read, and by what it
/// is set.
#[derive(Default)]
struct Uses {
    sets: HashMap<VarId, u32>,
    reads: HashMap<VarId, u32>,
    def: HashMap<VarId, Value>,
}

impl Uses {
    fn of(f: &Function) -> Uses {
        let mut uses = Uses::default();
        for p in &f.params {
            uses.sets.insert(*p, 1);
        }
        each_stmt(&f.body, &mut |stmt| {
            reads(stmt, &mut |v| *uses.reads.entry(v).or_default() += 1);
            match stmt {
                Stmt::Let(v, value) => {
                    *uses.sets.entry(*v).or_default() += 1;
                    uses.def.insert(*v, value.clone());
                }
                Stmt::Assign(v, _) => *uses.sets.entry(*v).or_default() += 1,
                _ => {}
            }
        });
        uses
    }

    /// Whether `v` is set once and read once.
    fn passes(&self, v: VarId) -> bool {
        self.sets.get(&v) == Some(&1) && self.reads.get(&v) == Some(&1)
    }
}

/// How a function gives its text.
enum Shape {
    /// In a `Written`: the text of each.
    Writes,
    /// As another function gives it.
    Calls(HashSet<FuncId>),
}

fn shape(f: &Function) -> Option<Shape> {
    if f.export.is_some() || f.conv != Conv::Hex || f.ret != Ty::Obj || f.params.is_empty() {
        return None;
    }
    let (mut opens, mut returned) = (0, Vec::new());
    each_stmt(&f.body, &mut |stmt| match stmt {
        Stmt::Let(_, Value::Runtime(OPEN, _)) => opens += 1,
        Stmt::Return(v) => returned.push(*v),
        _ => {}
    });
    if returned.is_empty() || opens > 1 {
        return None;
    }
    let uses = Uses::of(f);
    let mut calls = HashSet::new();
    for v in returned {
        match uses.def.get(&v).filter(|_| uses.passes(v))? {
            Value::Construct {
                tag: WRITTEN_TAG,
                fields,
                ..
            } if opens == 1 && fields.len() == 1 && uses.passes(fields[0]) => {
                let Some(Value::Runtime(CLOSE, _)) = uses.def.get(&fields[0]) else {
                    return None;
                };
            }
            Value::Call(g, _) if opens == 0 => {
                calls.insert(*g);
            }
            _ => return None,
        }
    }
    Some(if opens == 1 {
        Shape::Writes
    } else {
        Shape::Calls(calls)
    })
}

/// Makes the second forms and calls them (see the module).
pub fn write_through(program: &mut Program, uncounted: &HashSet<FuncId>) {
    let writes = |f: &Function| {
        let mut any = false;
        each_stmt(&f.body, &mut |stmt| {
            any |= matches!(stmt, Stmt::Let(_, Value::Runtime(VALUE, _)));
        });
        any
    };
    if !program.functions.iter().any(writes) {
        return;
    }
    let mut shapes: HashMap<FuncId, Shape> = HashMap::new();
    for (i, f) in program.functions.iter().enumerate() {
        let id = FuncId(i as u32);
        if !uncounted.contains(&id) {
            if let Some(shape) = shape(f) {
                shapes.insert(id, shape);
            }
        }
    }
    // A function that gives what another does, which is none of them.
    while let Some(id) = shapes.iter().find_map(|(id, shape)| match shape {
        Shape::Calls(calls) if calls.iter().any(|g| !shapes.contains_key(g)) => Some(*id),
        _ => None,
    }) {
        shapes.remove(&id);
    }

    let mut forms = Forms {
        shapes,
        next: program.functions.len() as u32,
        made: HashMap::new(),
        queue: Vec::new(),
    };
    for (i, f) in program.functions.iter_mut().enumerate() {
        if !uncounted.contains(&FuncId(i as u32)) && writes(f) {
            let uses = Uses::of(f);
            forms.calls(&mut f.body, &uses);
        }
    }
    while let Some(id) = forms.queue.pop() {
        let form = forms.form(program.functions[id.0 as usize].clone());
        // In the order the ids were given.
        let at = forms.made[&id].0 as usize;
        while program.functions.len() <= at {
            program.functions.push(form.clone());
        }
        program.functions[at] = form;
    }
}

struct Forms {
    shapes: HashMap<FuncId, Shape>,
    next: u32,
    /// The second form of each function that has one.
    made: HashMap<FuncId, FuncId>,
    /// The functions whose second form is still to be made.
    queue: Vec<FuncId>,
}

impl Forms {
    fn into(&mut self, id: FuncId) -> FuncId {
        *self.made.entry(id).or_insert_with(|| {
            self.queue.push(id);
            self.next += 1;
            FuncId(self.next - 1)
        })
    }

    /// Calls the second form where `stmts` put what the first gives in a
    /// text.
    fn calls(&mut self, stmts: &mut Vec<Stmt>, uses: &Uses) {
        let mut i = 0;
        while i < stmts.len() {
            match &mut stmts[i] {
                Stmt::If { then, else_, .. } => {
                    self.calls(then, uses);
                    self.calls(else_, uses);
                }
                Stmt::Loop { body, step, .. } => {
                    self.calls(body, uses);
                    self.calls(step, uses);
                }
                Stmt::Block { body, .. } => self.calls(body, uses),
                _ => {}
            }
            if let Some((first, text, id, args)) = self.call(stmts, i, uses) {
                let Stmt::Let(result, _) = stmts[i] else {
                    unreachable!("an append");
                };
                let args = std::iter::once(text).chain(args).collect();
                stmts[i] = Stmt::Let(result, Value::Call(self.into(id), args));
                // The call, and the copies of what it gave.
                let gone = first.len();
                for at in first.into_iter().rev() {
                    stmts.remove(at);
                }
                i -= gone;
            }
            i += 1;
        }
    }

    /// The call of a first form whose result the statement at `i` puts in
    /// a text: the statements that are not needed then, in order, the
    /// text, the function and its arguments.
    fn call(
        &self,
        stmts: &[Stmt],
        i: usize,
        uses: &Uses,
    ) -> Option<(Vec<usize>, VarId, FuncId, Vec<VarId>)> {
        let Stmt::Let(_, Value::Runtime(VALUE, args)) = &stmts[i] else {
            return None;
        };
        let (text, mut value) = (args[0], args[1]);
        let mut gone = Vec::new();
        for at in (0..i).rev() {
            if !uses.passes(value) {
                return None;
            }
            match &stmts[at] {
                Stmt::Let(v, Value::Call(id, args)) if *v == value => {
                    if !self.shapes.contains_key(id)
                        || args.iter().any(|a| uses.sets.get(a) != Some(&1))
                    {
                        return None;
                    }
                    gone.push(at);
                    gone.reverse();
                    return Some((gone, text, *id, args.clone()));
                }
                Stmt::Assign(v, from) if *v == value => {
                    gone.push(at);
                    value = *from;
                }
                Stmt::Let(_, Value::Const(_) | Value::Runtime(KEY, _)) | Stmt::Assign(..) => {}
                _ => return None,
            }
        }
        None
    }

    /// The second form of `f`.
    fn form(&mut self, mut f: Function) -> Function {
        let uses = Uses::of(&f);
        self.calls(&mut f.body, &uses);
        let text = VarId(f.vars.len() as u32);
        f.vars.push(Ty::Obj);
        f.params.insert(0, text);
        f.name.push_str(".into");
        self.rewrite(&mut f.body, text, &uses);
        f
    }

    fn rewrite(&mut self, stmts: &mut Vec<Stmt>, text: VarId, uses: &Uses) {
        for stmt in stmts.iter_mut() {
            match stmt {
                Stmt::If { then, else_, .. } => {
                    self.rewrite(then, text, uses);
                    self.rewrite(else_, text, uses);
                }
                Stmt::Loop { body, step, .. } => {
                    self.rewrite(body, text, uses);
                    self.rewrite(step, text, uses);
                }
                Stmt::Block { body, .. } => self.rewrite(body, text, uses),
                Stmt::Let(_, Value::Runtime(symbol @ OPEN, args)) => {
                    *symbol = BEGIN;
                    args.insert(0, text);
                }
                _ => {}
            }
        }
        let returned: Vec<VarId> = stmts
            .iter()
            .filter_map(|stmt| match stmt {
                Stmt::Return(v) => Some(*v),
                _ => None,
            })
            .collect();
        for v in returned {
            match uses.def.get(&v) {
                Some(Value::Construct { fields, .. }) => {
                    let closed = fields[0];
                    stmts.retain(|stmt| !matches!(stmt, Stmt::Let(u, _) if *u == v));
                    for stmt in stmts.iter_mut() {
                        if matches!(stmt, Stmt::Return(u) if *u == v) {
                            *stmt = Stmt::Return(closed);
                        }
                    }
                }
                Some(Value::Call(id, args)) => {
                    let args = std::iter::once(text).chain(args.iter().copied()).collect();
                    let call = Value::Call(self.into(*id), args);
                    for stmt in stmts.iter_mut() {
                        if matches!(stmt, Stmt::Let(u, _) if *u == v) {
                            *stmt = Stmt::Let(v, call.clone());
                        }
                    }
                }
                _ => unreachable!("a function with a second form"),
            }
        }
    }
}
