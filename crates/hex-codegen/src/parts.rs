//! Small values without an object (T249, D309), in every build, before
//! [`crate::rc`] counts anything.
//!
//! A tuple, a record, `Some(1)`, `Ok(x)` or `Error(e)` is an object, which
//! costs an allocation and its release, some 170 instructions, or, put on
//! the stack by [`crate::escape`], still a release through the runtime.
//! Two things make it plain variables instead:
//!
//! - **In one function**, the objects of a family of variables, joined by
//!   copies (`y = x`), that constructors and calls of the copies below set
//!   and that only `tag`, `field`, copies and (in such a copy) `return`
//!   read: each variable of the family becomes a tag and one variable for
//!   each field the family has ([`Layout`]). A field is known by its slot
//!   and its type, so `Ok(int)` and `Error(e)` have two: `slot0: i64` and
//!   `slot0: obj`. A constructor sets the fields it does not have to a
//!   value of no constructor's ([`dummy`]): zero, or for an object one
//!   that `dec` leaves alone (D132). An object field stays one reference,
//!   owned by its variable rather than by the object.
//! - **Across a call**, a Hex function that only its name calls, and that
//!   returns such a family, has a copy that returns the tag and the fields
//!   as values of their own ([`Function::parts`]): a caller whose family
//!   only reads what it gets calls the copy. Every other caller calls the
//!   function as it was, which builds the object as before, in the memory
//!   of one that died if it can (T84), so no caller gets slower. A copy
//!   is made only for the callers that call it.
//!
//! The functions in a chain of tail calls return the same fields (the
//! union of what each returns), so `let r = call g(..); return r` is still
//! a tail call (§5); one that tail-calls a function without a copy gets no
//! copy. A function whose address is taken (the code of a closure called
//! through it, as the runtime does for `Task`, `Shared` and `Http`), one
//! the runtime calls, and the derived ones keep their single object. So
//! do families of more than [`SLOTS`] slots of fields.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use crate::inline::{each_stmt, reads};
use crate::ir::{Alloc, Const, Conv, FuncId, Function, Program, Stmt, Ty, Value, VarId};

/// The most 8-byte slots of fields a family may have (an `i128` takes
/// two), its tag aside (D309).
pub const SLOTS: u32 = 4;

/// The type of a tag, as [`Value::Tag`] gives it.
const TAG: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

/// A field, by the 8-byte slot it starts at and how it is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    slot: u32,
    ty: Ty,
}

impl Key {
    fn rank(&self) -> (u32, u8, u8, bool) {
        let (kind, bits, signed) = match self.ty {
            Ty::Int { bits, signed } => (0, bits, signed),
            Ty::F32 => (1, 0, false),
            Ty::F64 => (2, 0, false),
            Ty::Bool => (3, 0, false),
            Ty::Char => (4, 0, false),
            Ty::Unit => (5, 0, false),
            Ty::Obj => (6, 0, false),
        };
        (self.slot, kind, bits, signed)
    }

    fn width(&self) -> u32 {
        match self.ty {
            Ty::Int { bits: 128, .. } => 2,
            _ => 1,
        }
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Key) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Key {
    fn cmp(&self, other: &Key) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

/// The tags a family may hold, and its fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Layout {
    tags: BTreeSet<u32>,
    keys: BTreeSet<Key>,
}

impl Layout {
    fn add(&mut self, other: &Layout) -> bool {
        let before = (self.tags.len(), self.keys.len());
        self.tags.extend(other.tags.iter().copied());
        self.keys.extend(other.keys.iter().copied());
        before != (self.tags.len(), self.keys.len())
    }

    fn fits(&self) -> bool {
        self.keys.iter().map(Key::width).sum::<u32>() <= SLOTS
    }

    /// The types of the values a copy returns after the tag.
    fn types(&self) -> Vec<Ty> {
        self.keys.iter().map(|k| k.ty).collect()
    }
}

/// The fields of a constructor of `fields`, in order.
fn keys_of(fields: &[VarId], vars: &[Ty]) -> Vec<Key> {
    let mut slot = 0;
    let mut keys = Vec::new();
    for f in fields {
        let key = Key {
            slot,
            ty: vars[f.0 as usize],
        };
        slot += key.width();
        keys.push(key);
    }
    keys
}

/// Makes the copies and turns the families into variables in every
/// counted function (see the module).
pub fn split(program: &mut Program, uncounted: &HashSet<FuncId>) {
    let candidates = candidates(program, uncounted);
    let originals: HashMap<FuncId, Function> = (candidates.keys())
        .map(|id| (*id, program.functions[id.0 as usize].clone()))
        .collect();
    let mut copies = Copies {
        next: program.functions.len() as u32,
        made: HashMap::new(),
        queue: VecDeque::new(),
    };
    for (i, function) in program.functions.iter_mut().enumerate() {
        if !uncounted.contains(&FuncId(i as u32)) {
            rewrite(function, None, &candidates, &mut copies);
        }
    }
    while let Some((id, of)) = copies.queue.pop_front() {
        debug_assert_eq!(id.0 as usize, program.functions.len());
        let mut copy = originals[&of].clone();
        copy.name = format!("{} (parts)", copy.name);
        rewrite(&mut copy, Some(of), &candidates, &mut copies);
        program.functions.push(copy);
    }
    // A function that every caller now calls the copy of is never called
    // (but by itself, or by others like it): it keeps its id, with
    // nothing left to compile.
    let refs = |function: &Function| {
        let mut ids = Vec::new();
        each_stmt(&function.body, &mut |stmt| {
            if let Stmt::Let(_, Value::Call(id, _) | Value::Borrow(id, _) | Value::FuncAddr(id)) =
                stmt
            {
                ids.push(*id);
            }
        });
        ids
    };
    let mut live: HashSet<FuncId> = (0..program.functions.len() as u32)
        .map(FuncId)
        .filter(|id| !copies.made.contains_key(id))
        .collect();
    let mut work: Vec<FuncId> = live.iter().copied().collect();
    while let Some(id) = work.pop() {
        for to in refs(&program.functions[id.0 as usize]) {
            if live.insert(to) {
                work.push(to);
            }
        }
    }
    for of in copies.made.keys() {
        if !live.contains(of) {
            let function = &mut program.functions[of.0 as usize];
            function.body = vec![Stmt::Unreachable];
            let params = function.params.iter().map(|p| p.0 as usize + 1).max();
            function.vars.truncate(params.unwrap_or(0));
        }
    }
}

/// The copies asked for so far, each with a new id after the program's.
struct Copies {
    next: u32,
    made: HashMap<FuncId, FuncId>,
    queue: VecDeque<(FuncId, FuncId)>,
}

impl Copies {
    fn of(&mut self, function: FuncId) -> FuncId {
        if let Some(id) = self.made.get(&function) {
            return *id;
        }
        let id = FuncId(self.next);
        self.next += 1;
        self.made.insert(function, id);
        self.queue.push_back((id, function));
        id
    }
}

/// The functions that may have a copy, with what each returns.
fn candidates(program: &Program, uncounted: &HashSet<FuncId>) -> HashMap<FuncId, Layout> {
    // A function whose address is taken stays as it is, as does one
    // called only from an exported function (`main` from `hex_main`):
    // that runs once per call from outside, with nothing to gain.
    let mut addressed = HashSet::new();
    let mut called = HashSet::new();
    for function in &program.functions {
        each_stmt(&function.body, &mut |stmt| match stmt {
            Stmt::Let(_, Value::FuncAddr(id)) => {
                addressed.insert(*id);
            }
            Stmt::Let(_, Value::Call(id, _)) if function.export.is_none() => {
                called.insert(*id);
            }
            _ => {}
        });
    }
    let mut candidates: HashMap<FuncId, Layout> = (program.functions.iter().enumerate())
        .map(|(i, function)| (FuncId(i as u32), function))
        .filter(|(id, function)| {
            function.conv == Conv::Hex
                && function.export.is_none()
                && function.ret == Ty::Obj
                && function.parts.is_empty()
                && !uncounted.contains(id)
                && !addressed.contains(id)
                && called.contains(id)
        })
        .map(|(id, _)| (id, Layout::default()))
        .collect();
    // Round the program until nothing changes: a function stops being one
    // when what it returns is not a family, and what it returns grows
    // with what the functions it calls return.
    loop {
        loop {
            let mut ids: Vec<FuncId> = candidates.keys().copied().collect();
            ids.sort();
            let mut changed = false;
            let mut gone = Vec::new();
            let mut tails = Vec::new();
            for id in &ids {
                let function = &program.functions[id.0 as usize];
                let families = Families::of(function, true, &candidates);
                match families.returned() {
                    Some(layout) => {
                        let layout = layout.clone();
                        changed |= candidates.get_mut(id).expect("a candidate").add(&layout);
                        tails.extend(families.tails.iter().map(|to| (*id, *to)));
                    }
                    None => gone.push(*id),
                }
            }
            for (from, to) in tails {
                if let (Some(a), Some(b)) = (candidates.get(&from), candidates.get(&to)) {
                    let (a, b) = (a.clone(), b.clone());
                    changed |= candidates.get_mut(&from).expect("a candidate").add(&b);
                    changed |= candidates.get_mut(&to).expect("a candidate").add(&a);
                }
            }
            gone.extend(
                (candidates.iter())
                    .filter(|(_, l)| !l.fits())
                    .map(|(id, _)| *id),
            );
            changed |= !gone.is_empty();
            for id in gone {
                candidates.remove(&id);
            }
            if !changed {
                break;
            }
        }
        // One that never returns a constructor (it only panics, or only
        // calls another that never does) is left out, and the rest looked
        // at again without it.
        let empty: Vec<FuncId> = (candidates.iter())
            .filter(|(_, l)| l.tags.is_empty())
            .map(|(id, _)| *id)
            .collect();
        if empty.is_empty() {
            return candidates;
        }
        for id in empty {
            candidates.remove(&id);
        }
        for layout in candidates.values_mut() {
            *layout = Layout::default();
        }
    }
}

/// The families of a function's objects (see the module).
struct Families {
    /// The family of each variable, by index; the last stands for what the
    /// function returns, when it is a copy.
    parent: Vec<usize>,
    /// The families that are not plain variables, by their root.
    kept: HashSet<usize>,
    /// The layout of each family, by its root.
    layouts: HashMap<usize, Layout>,
    /// The functions with a copy that the function tail-calls.
    tails: Vec<FuncId>,
}

impl Families {
    /// The families of `function`, as itself or, with `copy`, as its copy
    /// that returns its parts, given the candidates.
    fn of(function: &Function, copy: bool, candidates: &HashMap<FuncId, Layout>) -> Families {
        let vars = &function.vars;
        let ret = vars.len();
        let mut families = Families {
            parent: (0..=ret).collect(),
            kept: HashSet::new(),
            layouts: HashMap::new(),
            tails: Vec::new(),
        };
        let is_obj = |v: &VarId| vars[v.0 as usize] == Ty::Obj;
        let mut kept = vec![false; ret + 1];
        let mut layouts: Vec<Layout> = vec![Layout::default(); ret + 1];
        // Variables of no family: the parameters, and those set otherwise.
        for p in &function.params {
            kept[p.0 as usize] = true;
        }
        if !copy {
            kept[ret] = true;
        }
        let mut joins = Vec::new();
        visit(&function.body, &mut |stmts, i| {
            let stmt = &stmts[i];
            match stmt {
                Stmt::Let(
                    v,
                    Value::Construct {
                        tag,
                        fields,
                        alloc: Alloc::Heap,
                        ..
                    },
                ) if is_obj(v) => {
                    let layout = &mut layouts[v.0 as usize];
                    layout.tags.insert(*tag);
                    layout.keys.extend(keys_of(fields, vars));
                    fields.iter().filter(|f| is_obj(f)).for_each(|f| {
                        kept[f.0 as usize] = true;
                    });
                    // A `unit` field has a slot, but no value to return.
                    if fields.iter().any(|f| vars[f.0 as usize] == Ty::Unit) {
                        kept[v.0 as usize] = true;
                    }
                }
                Stmt::Let(v, Value::Call(callee, args))
                    if is_obj(v) && candidates.contains_key(callee) =>
                {
                    layouts[v.0 as usize].add(&candidates[callee]);
                    args.iter().filter(|a| is_obj(a)).for_each(|a| {
                        kept[a.0 as usize] = true;
                    });
                    if copy && stmts.get(i + 1) == Some(&Stmt::Return(*v)) {
                        families.tails.push(*callee);
                    }
                }
                Stmt::Let(x, Value::Tag(v)) if is_obj(v) => {
                    kept[x.0 as usize] |= is_obj(x);
                }
                Stmt::Let(x, Value::Field(v, slot) | Value::BoxField(v, slot)) if is_obj(v) => {
                    let key = Key {
                        slot: *slot,
                        ty: vars[x.0 as usize],
                    };
                    layouts[v.0 as usize].keys.insert(key);
                    kept[x.0 as usize] |= is_obj(x);
                    kept[v.0 as usize] |= key.ty == Ty::Unit;
                }
                Stmt::Let(v, value) => {
                    kept[v.0 as usize] |= is_obj(v);
                    for (u, _) in value.uses() {
                        kept[u.0 as usize] |= is_obj(&u);
                    }
                }
                Stmt::Assign(y, x) if is_obj(y) => joins.push((y.0 as usize, x.0 as usize)),
                Stmt::Return(v) if is_obj(v) => joins.push((v.0 as usize, ret)),
                Stmt::Shape(..) => {}
                stmt => reads(stmt, &mut |v| kept[v.0 as usize] |= is_obj(&v)),
            }
        });
        for (a, b) in joins {
            families.join(a, b);
        }
        for v in 0..=ret {
            let root = families.root(v);
            if kept[v] {
                families.kept.insert(root);
            }
            let layout = std::mem::take(&mut layouts[v]);
            families.layouts.entry(root).or_default().add(&layout);
        }
        let roots: Vec<usize> = families.layouts.keys().copied().collect();
        for root in roots {
            if !families.layouts[&root].fits() {
                families.kept.insert(root);
            }
        }
        families
    }

    fn root(&mut self, mut v: usize) -> usize {
        while self.parent[v] != v {
            self.parent[v] = self.parent[self.parent[v]];
            v = self.parent[v];
        }
        v
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.parent[a] = b;
        }
    }

    /// What a copy returns: the layout of the family of its `return`s,
    /// when that family can be plain variables.
    fn returned(&self) -> Option<&Layout> {
        let ret = self.parent.len() - 1;
        let mut v = ret;
        while self.parent[v] != v {
            v = self.parent[v];
        }
        (!self.kept.contains(&v)).then(|| &self.layouts[&v])
    }
}

/// Calls `f` with every list of statements and the index of each of its
/// statements, nested ones too.
fn visit(stmts: &[Stmt], f: &mut impl FnMut(&[Stmt], usize)) {
    for (i, stmt) in stmts.iter().enumerate() {
        f(stmts, i);
        match stmt {
            Stmt::If { then, else_, .. } => {
                visit(then, f);
                visit(else_, f);
            }
            Stmt::Loop { body, step, .. } => {
                visit(body, f);
                visit(step, f);
            }
            Stmt::Block { body, .. } => visit(body, f),
            _ => {}
        }
    }
}

/// A value of `ty` that no constructor sets a field to: what a field
/// another constructor has holds. An object is a constructor without
/// fields, which counting leaves alone (D132).
fn dummy(ty: Ty) -> Const {
    match ty {
        Ty::Obj => Const::Int(i128::from(hex_runtime::object::no_fields(0))),
        Ty::Int { .. } => Const::Int(0),
        Ty::F32 | Ty::F64 => Const::Float(0.0),
        Ty::Bool => Const::Bool(false),
        Ty::Char => Const::Char('\0'),
        Ty::Unit => Const::Unit,
    }
}

/// What the rewrite of one function knows.
struct Rewrite<'a> {
    vars: Vec<Ty>,
    /// The tag and the fields of each variable of a family, in the order
    /// of its layout's keys.
    parts: HashMap<VarId, Vec<VarId>>,
    /// The keys of each variable's family.
    keys: HashMap<VarId, Vec<Key>>,
    candidates: &'a HashMap<FuncId, Layout>,
    copies: &'a mut Copies,
}

/// Turns the families of `function` into plain variables; for the copy of
/// `of`, also the one it returns.
fn rewrite(
    function: &mut Function,
    of: Option<FuncId>,
    candidates: &HashMap<FuncId, Layout>,
    copies: &mut Copies,
) {
    let mut families = Families::of(function, of.is_some(), candidates);
    let ret = function.vars.len();
    let ret_root = families.root(ret);
    let mut rw = Rewrite {
        vars: function.vars.clone(),
        parts: HashMap::new(),
        keys: HashMap::new(),
        candidates,
        copies,
    };
    for (v, ty) in function.vars.iter().enumerate() {
        if *ty != Ty::Obj {
            continue;
        }
        let root = families.root(v);
        if families.kept.contains(&root) {
            continue;
        }
        // The family a copy returns has the fields its callers expect.
        let layout = match of {
            Some(id) if root == ret_root => &candidates[&id],
            _ => &families.layouts[&root],
        };
        // A variable nothing sets: no part of any family.
        if layout.tags.is_empty() {
            continue;
        }
        let keys: Vec<Key> = layout.keys.iter().copied().collect();
        let mut parts = vec![rw.var(TAG)];
        parts.extend(keys.iter().map(|k| rw.var(k.ty)));
        rw.parts.insert(VarId(v as u32), parts);
        rw.keys.insert(VarId(v as u32), keys);
    }
    if let Some(id) = of {
        function.ret = TAG;
        function.parts = candidates[&id].types();
    }
    if rw.parts.is_empty() {
        return;
    }
    let body = std::mem::take(&mut function.body);
    function.body = rw.block(body);
    function.vars = rw.vars;
}

impl Rewrite<'_> {
    fn var(&mut self, ty: Ty) -> VarId {
        self.vars.push(ty);
        VarId(self.vars.len() as u32 - 1)
    }

    /// `ty` set to `value` in a new variable.
    fn constant(&mut self, out: &mut Vec<Stmt>, ty: Ty, value: Const) -> VarId {
        let v = self.var(ty);
        out.push(Stmt::Let(v, Value::Const(value)));
        v
    }

    /// Sets the tag and the fields of `v` from `tag` and from `given`, the
    /// fields there are; the others to their [`dummy`].
    fn set(&mut self, out: &mut Vec<Stmt>, v: VarId, tag: VarId, given: &[(Key, VarId)]) {
        let parts = self.parts[&v].clone();
        let keys = self.keys[&v].clone();
        out.push(Stmt::Assign(parts[0], tag));
        for (key, part) in keys.iter().zip(&parts[1..]) {
            let value = match given.iter().find(|(k, _)| k == key) {
                Some((_, value)) => *value,
                None => self.constant(out, key.ty, dummy(key.ty)),
            };
            out.push(Stmt::Assign(*part, value));
        }
    }

    fn block(&mut self, stmts: Vec<Stmt>) -> Vec<Stmt> {
        let mut out = Vec::with_capacity(stmts.len());
        let mut stmts = stmts.into_iter().peekable();
        while let Some(stmt) = stmts.next() {
            match stmt {
                Stmt::Let(v, Value::Construct { tag, fields, .. })
                    if self.parts.contains_key(&v) =>
                {
                    let given: Vec<(Key, VarId)> = keys_of(&fields, &self.vars)
                        .into_iter()
                        .zip(fields.iter().copied())
                        .collect();
                    let tag = self.constant(&mut out, TAG, Const::Int(i128::from(tag)));
                    // Returned at once, the fields go back as they are, so
                    // a parameter among them is still taken over.
                    if stmts.peek() == Some(&Stmt::Return(v)) {
                        stmts.next();
                        let keys = self.keys[&v].clone();
                        let mut results = Vec::with_capacity(keys.len());
                        for key in keys {
                            results.push(match given.iter().find(|(k, _)| *k == key) {
                                Some((_, value)) => *value,
                                None => self.constant(&mut out, key.ty, dummy(key.ty)),
                            });
                        }
                        if !results.is_empty() {
                            out.push(Stmt::Results(results));
                        }
                        out.push(Stmt::Return(tag));
                        continue;
                    }
                    self.set(&mut out, v, tag, &given);
                }
                Stmt::Let(v, Value::Call(callee, args)) if self.parts.contains_key(&v) => {
                    let layout = &self.candidates[&callee];
                    let keys: Vec<Key> = layout.keys.iter().copied().collect();
                    let copy = self.copies.of(callee);
                    let tag = self.var(TAG);
                    out.push(Stmt::Let(tag, Value::Call(copy, args)));
                    let mut given = Vec::new();
                    for (i, key) in keys.iter().enumerate() {
                        let part = self.var(key.ty);
                        out.push(Stmt::Let(part, Value::Part(tag, i as u32 + 1)));
                        given.push((*key, part));
                    }
                    // A tail call stays one: the parts go back as they came,
                    // in a family with the same fields.
                    if stmts.peek() == Some(&Stmt::Return(v)) && self.keys[&v] == keys {
                        stmts.next();
                        if !given.is_empty() {
                            out.push(Stmt::Results(given.iter().map(|(_, p)| *p).collect()));
                        }
                        out.push(Stmt::Return(tag));
                        continue;
                    }
                    self.set(&mut out, v, tag, &given);
                }
                Stmt::Assign(y, x) if self.parts.contains_key(&y) => {
                    let (to, from) = (self.parts[&y].clone(), self.parts[&x].clone());
                    out.extend(to.into_iter().zip(from).map(|(t, f)| Stmt::Assign(t, f)));
                }
                Stmt::Let(x, Value::Tag(v)) if self.parts.contains_key(&v) => {
                    out.push(Stmt::Assign(x, self.parts[&v][0]));
                }
                Stmt::Let(x, Value::Field(v, slot) | Value::BoxField(v, slot))
                    if self.parts.contains_key(&v) =>
                {
                    let key = Key {
                        slot,
                        ty: self.vars[x.0 as usize],
                    };
                    let index = (self.keys[&v].iter())
                        .position(|k| *k == key)
                        .expect("every field read is in the layout");
                    out.push(Stmt::Assign(x, self.parts[&v][index + 1]));
                }
                Stmt::Shape(v, _) if self.parts.contains_key(&v) => {}
                Stmt::Return(v) if self.parts.contains_key(&v) => {
                    let parts = self.parts[&v].clone();
                    if parts.len() > 1 {
                        out.push(Stmt::Results(parts[1..].to_vec()));
                    }
                    out.push(Stmt::Return(parts[0]));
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
        out
    }
}
