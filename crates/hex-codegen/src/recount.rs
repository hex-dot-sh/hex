//! A second look at the reference counts of a program (D423).
//!
//! [`crate::rc`] decides where a reference is taken and released, which
//! reads take none, and which parameters are borrowed. This module reads
//! the program it leaves, the one both backends compile, and shows for
//! each function, on each path, that every object is alive where it is
//! used and released exactly once. It decides nothing, and shares no code
//! with `rc`: the rules below come from what the IR says ([`crate::ir`])
//! and from what the backends make of it, so a wrong idea there shows here.
//!
//! What fails is a bug of the compiler, never of the program. It runs where
//! the second type checker does ([`hex_types::recheck`]): in a debug build
//! of the compiler, and in any build with `HEX_RECHECK=1`.
//!
//! # What is followed
//!
//! Not variables but the objects they name: `y = x` gives an object a
//! second name and moves nothing at run time. Of each object is known:
//!
//! - how many references this function **owns**;
//! - what it is **lent** from: the object and the place in it that it was
//!   read from. It is alive while that object is and that place is
//!   unchanged. A borrowed parameter is lent by the caller, for the whole
//!   call;
//! - whether it is **immortal** (a literal, a constructor without fields, a
//!   top-level value): its count is never looked at, so counting it wrongly
//!   changes nothing;
//! - whether it is **unique**: no one but this function has a reference;
//! - its **holes**: the places whose reference was released or moved out.
//!
//! An object the function neither owns nor is lent is gone, and so are its
//! names: reading one is the error a use after free starts with. An object
//! owned where the function ends, or where its last name is set to
//! something else, is a leak.
//!
//! # What each value does
//!
//! | value | needs | gives |
//! |---|---|---|
//! | `call f(..)`, `borrow call f(..)` | the parameters `f` borrows alive until it returns; one reference for each other object | one reference |
//! | `call closure f(..)` | one reference for `f` and each argument | one reference |
//! | `runtime f(..)` | the arguments alive until it returns; one reference for those in [`TAKES_OVER`] and its kin | one reference |
//! | `construct (..)` | one reference for each field | one reference, unique; none and immortal without fields |
//! | `field`, `element`, `unbox` | the object alive, the place full | one reference, and lent from the place |
//! | `peek` | the same | lent from the place |
//! | `emptied x` | `x` unique, each object in it released or moved out | its memory, owned |
//! | `no memory` | | an immortal token |
//! | `part i of r` | right after the call that set `r`, once each | one reference |
//! | `global g`, a constant | | immortal |
//!
//! A function in the uncounted set (the derived `Eq`, `Ord`, `Hash` and
//! `Show`) borrows every parameter. What is read from an immortal object is
//! immortal, but not what a box holds.
//!
//! # What each statement does
//!
//! - `inc x` and `dec x` add and take away one owned reference. A `dec` of
//!   an object only lent is an error, also where another holder would hide
//!   it.
//! - `dec x.i` releases what the place holds, which is then a hole. `store
//!   x.i = v` takes over `v`, and does not release what was there: the place
//!   must be a hole, or a number, or what it held must have been read, which
//!   then owns the reference (moved out).
//! - `store x.i = n` with a number where an object was leaves a place that
//!   releasing skips (`HOLE` in `lower`). Such an object may be released,
//!   but not read there, nor given away.
//! - `free x` needs what `emptied x` does, and `x` is gone.
//! - `return v` and `results ..` give references away; nothing may be owned
//!   after.
//! - `on panic` must list what is owned while the next statement runs, once
//!   for each reference, when that statement can unwind: a call of a Hex
//!   function or a closure, arithmetic on integers that checks, `panic` and
//!   `unwind`. So must a loop's `on cancel`, at each round, and
//!   [`Function::entry_cleanup`], the parameters the function owns.
//!   Immortal objects may be listed or not.
//!
//! # In place
//!
//! `store`, `dec x.i`, `free`, `emptied` and the runtime functions that
//! change their argument ([`CHANGES`]) need `x` unique, and owned once: just
//! built, or after a test (`hex_is_unique`, and for an array
//! `hex_array_is_unique`) said so, and since then not given to something
//! that may keep it ([`Context::keeps`]). An object on the stack is never
//! lent to such either, and never given away. A test's answer may be kept
//! in a `bool` and asked again ([`crate::unique`]), so what a `bool` being true
//! says is followed too.
//!
//! A change of one place ends what was lent from it. Other names of the
//! object end as well: Hex values never change under a name.
//!
//! The box of a `let mut` that a closure changes ([`Function::boxes`]) is
//! the exception: it changes in place whoever holds it. So what was lent
//! from a box ends at anything that may run code of the program: a call,
//! or a runtime function not known to run none ([`QUIET`]). An argument
//! lent from the box ends too soon then, as it must live until the call
//! returns.
//!
//! A box has a hole while what it held is changed: `xs->Array.sort(f)`
//! takes the array out, calls the library, and puts the new one back. Code
//! that is given the box meanwhile, by itself or in a closure that captured
//! it, is an error. Other code may run, `f` for one: the type checker
//! refuses an `f` that changes `xs`, directly or through a closure it was
//! given, and one that only reads `xs` captures its value and not the box.
//!
//! # How it is stored
//!
//! `free x`, `emptied x` and `dec x.i` name fields that `x` must have. Each
//! constructor stores its own, so what is known of an object is which it may
//! have, narrowed by the tests of its tag, and the fields of each. They come
//! from the `construct` that built it, or from a [`Stmt::Shape`], which the
//! lowering puts where it takes a value apart and [`crate::rc`] leaves in for
//! this look. Freeing an object as fields that nothing says it has, on some
//! path, is an error: `x` may have been set since.
//!
//! # Paths
//!
//! Where paths meet they must agree on what is owned: an object owned on
//! one and not on the other is an error. What is lent, unique or empty after
//! is what holds on both. A loop is gone over until what holds at its start
//! no longer changes.
//!
//! # What is taken on trust
//!
//! - What runtime functions do with their arguments: [`TAKES_OVER`],
//!   [`TAKES_OVER_FIRST`], [`TAKES_OVER_LAST`] (compared with the runtime's
//!   signatures in `hex-runtime`'s `tests/signatures.rs`), [`CHANGES`] and
//!   [`QUIET`] (compared with them by tests here), and [`MAKES_NEW`] and
//!   [`KEEPS_NONE`], which no signature tells.
//! - That lowering says which variables hold a box, and in a
//!   [`Stmt::Shape`] how the object is stored that the variable has there.
//! - That what it reads or releases of an object it does not free is there,
//!   where nothing says how that is stored.
//! - That no other task holds a box, and that no value a function is given
//!   or gives back does, but the closure that captured it: the type checker
//!   refuses to keep a closure that changes a variable.
//! - Index `i` of an array is only known to be the same place while the
//!   variable `i` is not set again, or by its constant.
//! - An array of `()` stores nothing, so an array whose elements are never
//!   stored at all is not reported.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::ir::{
    show_function, show_stmt, Alloc, Charge, CmpOp, Const, Conv, FuncId, Function, Program, Stmt,
    Ty, Value, VarId, TAKES_OVER, TAKES_OVER_FIRST, TAKES_OVER_LAST,
};

/// Runtime functions that change their first argument in place, which must
/// be unique, and own its buffer.
const CHANGES: &[&str] = &[
    "hex_array_push_slot",
    "hex_array_unshift_slot",
    "hex_array_remove",
    "hex_bytes_push",
    "hex_bytes_append",
    "hex_bytes_write",
];

/// Those of [`CHANGES`] that make room for an element, and give its index.
const MAKES_ROOM: &[&str] = &["hex_array_push_slot", "hex_array_unshift_slot"];

/// The tests of whether an object is unique, with what a `true` says.
const TESTS: &[(&str, Unique)] = &[
    ("hex_is_unique", Unique::Object),
    ("hex_array_is_unique", Unique::Buffer),
    ("hex_bytes_is_unique", Unique::Buffer),
];

/// Runtime functions that give an object nothing else holds.
const MAKES_NEW: &[&str] = &[
    "hex_array_new",
    "hex_array_from",
    "hex_array_with_capacity",
    "hex_array_copy",
    "hex_array_copy_range",
    "hex_array_concat",
    "hex_bytes_copy",
];

/// Runtime functions that keep no reference to an argument they borrow, so
/// a unique one stays so. The tests and [`CHANGES`] are the same.
const KEEPS_NONE: &[&str] = &["hex_array_copy", "hex_index_message"];

/// Whether a runtime function may keep a reference to what it borrows.
fn may_keep(symbol: &str) -> bool {
    !KEEPS_NONE.contains(&symbol)
        && !CHANGES.contains(&symbol)
        && !TESTS.iter().any(|(test, _)| *test == symbol)
}

/// How the names of the runtime functions start that run no code of the
/// program.
const QUIET: &[&str] = &[
    "hex_arena_keep",
    "hex_array_",
    "hex_buf_",
    "hex_bytes_",
    "hex_byte_",
    "hex_console_",
    "hex_hash_",
    "hex_index_",
    "hex_int_",
    "hex_is_unique",
    "hex_show_",
    "hex_string_",
];

/// Whether what a runtime function does may run code of the program.
fn may_run_code(symbol: &str) -> bool {
    !QUIET.iter().any(|start| symbol.starts_with(start))
}

/// A mistake in the counts of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The name of the function.
    pub function: String,
    /// What is wrong, with the variable.
    pub message: String,
    /// The statement it is wrong at.
    pub at: String,
    /// The function as text.
    pub ir: String,
}

/// Checks the counts of every function of `program`, as `rc::insert_all`
/// left it. Gives the first mistake of each function that has one, in the
/// order of the functions.
pub fn recount(program: &Program) -> Vec<Problem> {
    let context = Context::new(program);
    let mut all: Vec<usize> = (0..program.functions.len()).collect();
    let found = std::sync::Mutex::new(BTreeMap::new());
    crate::threads::each_on(crate::threads::count(), &mut all, |_, index| {
        if let Some(problem) = context.function(FuncId(*index as u32), &program.functions[*index]) {
            let mut found = (found.lock()).unwrap_or_else(std::sync::PoisonError::into_inner);
            found.insert(*index, problem);
        }
    });
    (found.into_inner())
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .into_values()
        .collect()
}

/// What a problem says of a read that finds another type.
const OTHER_TYPE: &str = "is of another type than what is read";

/// Whether the function `name` computes a kept constant ([`crate::once`]).
/// The test that decides whether the constant is needed, as that of the
/// `Error` in `try x`, is where the constant is used, not in the function:
/// alone it may read an `Error` as if it were the `Ok`, but then nothing
/// calls it.
fn computes_once(name: &str) -> bool {
    (name.rsplit_once(".once"))
        .is_some_and(|(_, slot)| !slot.is_empty() && slot.bytes().all(|b| b.is_ascii_digit()))
}

/// Calls `f` with each statement, nested ones too.
fn each<'a>(stmts: &'a [Stmt], f: &mut impl FnMut(&'a Stmt)) {
    for stmt in stmts {
        f(stmt);
        match stmt {
            Stmt::If { then, else_, .. } => {
                each(then, f);
                each(else_, f);
            }
            Stmt::Loop { body, step, .. } => {
                each(body, f);
                each(step, f);
            }
            Stmt::Block { body, .. } => each(body, f),
            _ => {}
        }
    }
}

/// The fields stored as `tys` that are objects, by 8-byte slot. Not
/// `ir::object_slots`, which `rc` uses.
fn objects_at(tys: &[Ty]) -> BTreeSet<u32> {
    let mut slot = 0;
    let mut found = BTreeSet::new();
    for ty in tys {
        match ty {
            Ty::Unit => {}
            Ty::Int { bits: 128, .. } => slot += 2,
            Ty::Obj => {
                found.insert(slot);
                slot += 1;
            }
            _ => slot += 1,
        }
    }
    found
}

/// The type of the field that starts at the slot `at`, of fields stored as
/// `tys`.
fn ty_at(tys: &[Ty], at: u32) -> Option<Ty> {
    let mut slot = 0;
    for ty in tys.iter().filter(|ty| **ty != Ty::Unit) {
        if slot == at {
            return Some(*ty);
        }
        slot += match ty {
            Ty::Int { bits: 128, .. } => 2,
            _ => 1,
        };
    }
    None
}

/// Which object a variable names, in one state.
type Id = u32;

/// An element's index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Index {
    Const(i128),
    /// The value of a variable that was not set since.
    Var(VarId),
    Unknown,
}

/// A place in an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    Slot(u32),
    Element(Index),
    /// The object itself: where two paths meet, one object can be another
    /// name of a second one on one of them.
    Whole,
}

impl At {
    /// Whether a change at `self` may change what is at `other`.
    fn meets(self, other: At) -> bool {
        match (self, other) {
            (At::Slot(a), At::Slot(b)) => a == b,
            (At::Element(Index::Const(a)), At::Element(Index::Const(b))) => a == b,
            (At::Slot(_), At::Element(_)) | (At::Element(_), At::Slot(_)) => false,
            _ => true,
        }
    }

    /// Whether the two are known to be one place.
    fn is(self, other: At) -> bool {
        self == other && !matches!(self, At::Whole | At::Element(Index::Unknown))
    }
}

/// What an object is lent from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Origin {
    from: Id,
    at: At,
    /// Whether it was read from something read from there, and not from
    /// there itself.
    deep: bool,
}

/// What is known of there being no other reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Unique {
    No,
    /// The function has the only references.
    Object,
    /// And, of an array, its buffer is its own.
    Buffer,
}

/// Why a place holds no reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hole {
    /// What it held was released, and it still points there.
    Released,
    /// It was made by `hex_array_push_slot`, and holds nothing yet. An
    /// array of `()` never stores anything there, so this one may stay.
    New,
    /// It holds a number that releasing skips.
    Filled,
}

/// What the paths to a statement say of an object it names, for
/// [`Context::looked_at`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// On some path the function's one reference is all that keeps it.
    pub last: bool,
    /// On some path others may hold it too.
    pub shared: bool,
}

/// What a variable may be: a few numbers.
type Numbers = BTreeSet<i128>;

/// The most numbers a variable is known to be one of.
const FEW: usize = 64;

/// Which constructor an object may have: one of these, or any but these.
#[derive(Clone, Debug, PartialEq)]
struct Tags {
    but: bool,
    set: Numbers,
}

impl Tags {
    fn any() -> Tags {
        Tags {
            but: true,
            set: Numbers::new(),
        }
    }

    fn one(tag: i128) -> Tags {
        Tags {
            but: false,
            set: BTreeSet::from([tag]),
        }
    }

    /// The constructors, where they are known.
    fn few(&self) -> Option<&Numbers> {
        (!self.but).then_some(&self.set)
    }

    /// Whether one constructor is in both.
    fn meets(&self, other: &Tags) -> bool {
        match (self.but, other.but) {
            (false, false) => !self.set.is_disjoint(&other.set),
            (false, true) => !self.set.is_subset(&other.set),
            (true, false) => !other.set.is_subset(&self.set),
            (true, true) => true,
        }
    }

    /// Whether each of these constructors is one of `other`.
    fn within(&self, other: &Tags) -> bool {
        match (self.but, other.but) {
            (false, false) => self.set.is_subset(&other.set),
            (false, true) => self.set.is_disjoint(&other.set),
            (true, false) => false,
            (true, true) => other.set.is_subset(&self.set),
        }
    }

    /// The constructors in both.
    fn and(&self, other: &Tags) -> Tags {
        let (but, set) = match (self.but, other.but) {
            (false, false) => (false, &self.set & &other.set),
            (false, true) => (false, &self.set - &other.set),
            (true, false) => (false, &other.set - &self.set),
            (true, true) => (true, &self.set | &other.set),
        };
        Tags { but, set }
    }

    /// The constructors of the one or the other.
    fn or(&self, other: &Tags) -> Tags {
        let (but, set) = match (self.but, other.but) {
            (false, false) => (false, &self.set | &other.set),
            (false, true) => (true, &other.set - &self.set),
            (true, false) => (true, &self.set - &other.set),
            (true, true) => (true, &self.set & &other.set),
        };
        if set.len() > FEW {
            return Tags::any();
        }
        Tags { but, set }
    }

    /// Only `tag` from here on, or, where `is` is false, any but it.
    fn tested(&mut self, tag: i128, is: bool) {
        match (is, self.but == self.set.contains(&tag)) {
            // It can not be that one.
            (true, true) => {
                *self = Tags {
                    but: false,
                    set: Numbers::new(),
                }
            }
            (true, false) => *self = Tags::one(tag),
            (false, _) if self.but => {
                self.set.insert(tag);
            }
            (false, _) => {
                self.set.remove(&tag);
            }
        }
    }
}

/// How the fields of an object are stored, units left out, by the
/// constructor it has: no two of them are for one constructor.
type Layouts = Vec<(Tags, Vec<Ty>)>;

/// What `a` and `b` say of objects of one type; `None` if they do not agree,
/// as where one of them was told before anything was known of the
/// constructor.
fn both_layouts(a: &Layouts, b: &Layouts) -> Option<Layouts> {
    let mut all = a.clone();
    for (tags, tys) in b {
        match all.iter_mut().find(|(_, known)| known == tys) {
            Some((known, _)) => *known = known.or(tags),
            None => all.push((tags.clone(), tys.clone())),
        }
    }
    let agree = (all.iter().enumerate())
        .all(|(i, (tags, _))| all[..i].iter().all(|(other, _)| !other.meets(tags)));
    (agree && all.len() <= FEW).then_some(all)
}

#[derive(Clone, Debug, PartialEq)]
struct Object {
    own: u32,
    /// Alive while all of these are as they were; `None` when it is alive
    /// only by a reference the function owns.
    lent: Option<BTreeSet<Origin>>,
    immortal: bool,
    unique: Unique,
    /// Whether it is the box of a `let mut` a closure changes.
    boxed: bool,
    /// Whether it is memory to build in, and no object.
    token: bool,
    /// The constructors it may have.
    tag: Tags,
    /// How its fields are stored, where known.
    layouts: Option<Layouts>,
    /// The places of the frame it may be in, by the constructor that builds
    /// there; none if it is not on the stack.
    stack: BTreeSet<usize>,
    /// It is on the stack only while each of these variables is one of
    /// these numbers: paths met, and the tag of a variant says which.
    only_if: BTreeMap<VarId, Numbers>,
    holes: BTreeMap<At, Hole>,
    /// The boxes it holds, itself or through what it holds, as far as they
    /// were put there in this function: those of the variables a closure
    /// captured.
    holds: BTreeSet<Id>,
    /// Of a new array, how many elements it has and which were stored.
    unfilled: Option<(i128, BTreeSet<i128>)>,
}

impl Object {
    fn owned() -> Object {
        Object {
            own: 1,
            lent: None,
            immortal: false,
            unique: Unique::No,
            boxed: false,
            token: false,
            tag: Tags::any(),
            layouts: None,
            stack: BTreeSet::new(),
            only_if: BTreeMap::new(),
            holes: BTreeMap::new(),
            holds: BTreeSet::new(),
            unfilled: None,
        }
    }

    /// Each way its fields may be stored, where that is known.
    fn stored(&self) -> impl Iterator<Item = &[Ty]> {
        (self.layouts.iter().flatten())
            .filter(|(tags, _)| tags.meets(&self.tag))
            .map(|(_, tys)| tys.as_slice())
    }

    /// Whether [`Object::stored`] has the way it is stored for sure.
    fn is_told(&self) -> bool {
        let none = Tags {
            but: false,
            set: Numbers::new(),
        };
        let told = (self.layouts.iter().flatten()).fold(none, |all, (tags, _)| all.or(tags));
        self.tag.within(&told)
    }

    /// Whether the slot `slot` holds an object, where that is known.
    fn holds_object(&self, slot: u32) -> Option<bool> {
        let mut all = self.stored().map(|tys| objects_at(tys).contains(&slot));
        let first = all.next()?;
        // With both, whichever is asked for is wrong for one of them.
        all.all(|is| is == first).then_some(first)
    }

    /// Whether a place in it holds no object, but for one never filled.
    fn has_hole(&self) -> bool {
        self.holes.values().any(|h| *h != Hole::New)
    }

    /// Whether the place `at` may be a hole.
    fn is_hole(&self, at: At) -> bool {
        (self.holes.iter()).any(|(place, hole)| *hole != Hole::New && place.meets(at))
    }

    /// Whether a place in it points to an object that was released.
    fn has_released(&self) -> bool {
        self.holes.values().any(|h| *h == Hole::Released)
    }

    fn lent(from: BTreeSet<Origin>) -> Object {
        Object {
            own: 0,
            lent: Some(from),
            ..Object::owned()
        }
    }

    fn immortal() -> Object {
        Object {
            immortal: true,
            ..Object::lent(BTreeSet::new())
        }
    }
}

/// What holds at one point of a function.
#[derive(Clone, Debug, PartialEq)]
struct State {
    names: BTreeMap<VarId, Id>,
    objects: BTreeMap<Id, Object>,
    /// The `bool` variables whose value is known.
    bools: BTreeMap<VarId, bool>,
    /// The tags of constructors, where known, and the constants assigned: the
    /// cases of a `switch` on what the function built itself never run.
    numbers: BTreeMap<VarId, Numbers>,
    /// The `bool` variables that say whether a variable is a number.
    tests: BTreeMap<VarId, (VarId, i128)>,
    /// The variables that hold the number of the constructor of an object.
    tags: BTreeSet<(VarId, Id)>,
    /// While the `bool` is true, the object is unique.
    facts: BTreeSet<(VarId, Id, Unique)>,
    /// The objects a call returned after its first value that are not read
    /// yet, by the variable it set: owned, and with no name.
    parts: BTreeSet<(VarId, u32)>,
    /// The variables set on every path, one bit each.
    set: Vec<u64>,
    next: Id,
}

impl State {
    fn is_set(&self, v: VarId) -> bool {
        self.set[v.0 as usize / 64] & (1 << (v.0 % 64)) != 0
    }

    /// A name of the object `id`.
    fn name(&self, id: Id) -> Option<VarId> {
        (self.names.iter())
            .find(|(_, i)| **i == id)
            .map(|(v, _)| *v)
    }

    /// Whether the object `id` may be on the stack.
    fn on_stack(&self, id: Id) -> bool {
        let object = &self.objects[&id];
        !object.stack.is_empty()
            && (object.only_if.iter())
                .all(|(v, few)| self.numbers.get(v).is_none_or(|n| !n.is_disjoint(few)))
    }

    /// What `flag` says of the number it tested, when it is `value`.
    fn tested(&mut self, flag: VarId, value: bool) {
        let Some((v, n)) = self.tests.get(&flag) else {
            return;
        };
        for (_, id) in self.tags.range((*v, 0)..=(*v, Id::MAX)) {
            if let Some(object) = self.objects.get_mut(id) {
                object.tag.tested(*n, value);
            }
        }
        if value {
            self.numbers.insert(*v, BTreeSet::from([*n]));
        } else if let Some(few) = self.numbers.get_mut(v) {
            few.remove(n);
        }
    }

    /// What `fact` says holds when `flag` is true.
    fn when(&self, flag: VarId, id: Id, unique: Unique) -> bool {
        self.bools.get(&flag) == Some(&false)
            || self.objects.get(&id).is_some_and(|o| o.unique >= unique)
            || (self.facts.iter()).any(|(f, i, u)| *f == flag && *i == id && *u >= unique)
    }
}

/// What is wrong; the statement is the one at hand.
type Wrong = String;

/// What the check of one function knows of the program.
pub struct Context<'a> {
    program: &'a Program,
    /// The parameters a function may leave a reference to
    /// somewhere: the argument is not unique after, and not on the stack.
    keeps: HashSet<(FuncId, usize)>,
}

/// Finds [`Context::keeps`]: a parameter, borrowed or owned, that some
/// statement, on any path, puts in an object, returns, gives to a closure or
/// to a runtime function that may keep it, or passes on to a parameter that
/// is kept. A reference taken and released again in the
/// function keeps nothing, and one never released is a leak there.
fn keeps(program: &Program) -> HashSet<(FuncId, usize)> {
    let mut kept = HashSet::new();
    // Where each parameter is passed on to.
    let mut passed: HashMap<(FuncId, usize), Vec<(FuncId, usize)>> = HashMap::new();
    for (i, function) in program.functions.iter().enumerate() {
        let id = FuncId(i as u32);
        let objects: Vec<(usize, VarId)> = (function.params.iter().copied().enumerate())
            .filter(|(_, p)| function.vars[p.0 as usize] == Ty::Obj)
            .collect();
        if objects.is_empty() {
            continue;
        }
        // The parameters each variable may be a name of.
        let mut names: HashMap<VarId, BTreeSet<usize>> = (objects.iter())
            .map(|(index, p)| (*p, BTreeSet::from([*index])))
            .collect();
        let mut copies = Vec::new();
        each(&function.body, &mut |stmt| {
            if let Stmt::Assign(v, other) = stmt {
                copies.push((*v, *other));
            }
        });
        loop {
            let mut grew = false;
            for (v, other) in &copies {
                for index in names.get(other).cloned().unwrap_or_default() {
                    grew |= names.entry(*v).or_default().insert(index);
                }
            }
            if !grew {
                break;
            }
        }
        each(&function.body, &mut |stmt| {
            let named = |v: &VarId| names.get(v).into_iter().flatten().copied();
            let mut keep = |vars: &[VarId]| {
                kept.extend(vars.iter().flat_map(named).map(|p| (id, p)));
            };
            match stmt {
                Stmt::Return(v) | Stmt::Store(_, _, v) | Stmt::StoreElement(_, _, v) => keep(&[*v]),
                Stmt::Results(vars) => keep(vars),
                Stmt::Let(_, Value::Construct { fields, .. }) => keep(fields),
                Stmt::Let(_, Value::CallClosure(closure, args)) => {
                    keep(&[*closure]);
                    keep(args);
                }
                Stmt::Let(_, Value::Runtime(symbol, args)) if may_keep(symbol) => keep(args),
                Stmt::Let(_, Value::Call(callee, args) | Value::Borrow(callee, args)) => {
                    for (at, v) in args.iter().enumerate() {
                        for p in named(v) {
                            passed.entry((id, p)).or_default().push((*callee, at));
                        }
                    }
                }
                _ => {}
            }
        });
    }
    loop {
        let before = kept.len();
        for (from, to) in &passed {
            if to.iter().any(|to| kept.contains(to)) {
                kept.insert(*from);
            }
        }
        if kept.len() == before {
            return kept;
        }
    }
}

impl<'a> Context<'a> {
    pub fn new(program: &'a Program) -> Context<'a> {
        Context {
            program,
            keeps: keeps(program),
        }
    }

    /// The first mistake in `function`, which the program has as `id`, or
    /// would have: the tests damage one at a time.
    pub fn function(&self, id: FuncId, function: &Function) -> Option<Problem> {
        self.check(id, function, None)
    }

    /// Where the count of an object is looked at when `function` runs: the
    /// number of each statement some path reaches, nested ones in their
    /// order, with each variable in it that may hold an object that is not
    /// immortal. For the tests: a wrong count anywhere else does nothing.
    pub fn looked_at(&self, id: FuncId, function: &Function) -> HashMap<(usize, VarId), Seen> {
        let mut numbers = HashMap::new();
        each(&function.body, &mut |stmt| {
            numbers.insert(std::ptr::from_ref(stmt) as usize, numbers.len());
        });
        let mut seen = HashMap::new();
        self.check(id, function, Some(&mut seen));
        (seen.into_iter())
            .map(|((at, v), what)| ((numbers[&at], v), what))
            .collect()
    }

    fn check(
        &self,
        id: FuncId,
        function: &Function,
        seen: Option<&mut HashMap<(usize, VarId), Seen>>,
    ) -> Option<Problem> {
        let mut check = Check {
            cx: self,
            function,
            constants: HashMap::new(),
            flags: BTreeSet::new(),
            why: HashMap::new(),
            targets: Vec::new(),
            live: Live::of(self, function),
            at: None,
            seen,
        };
        // Of the uncounted functions, the drop functions are the ones the
        // runtime calls.
        let uncounted = self.program.uncounted.contains(&id);
        let result = if uncounted && function.conv == Conv::C {
            drops(function, None)
        } else {
            check.whole(uncounted)
        };
        let message = result.err()?;
        if message.ends_with(OTHER_TYPE) && computes_once(&function.name) {
            return None;
        }
        let at = match check.at {
            Some(stmt) => show_stmt(self.program, function, stmt),
            None => "the start".to_string(),
        };
        Some(Problem {
            function: function.name.clone(),
            message,
            at,
            ir: show_function(self.program, function),
        })
    }

    /// Whether `callee` takes over argument `index`.
    fn takes(&self, callee: FuncId, index: usize) -> bool {
        let function = &self.program.functions[callee.0 as usize];
        !self.program.uncounted.contains(&callee)
            && !function.borrowed.contains(&function.params[index])
    }
}

/// Checks a drop function, of an object whose fields are stored as `tys`
/// where told: called with 0 it releases each object in it once, with 1 it
/// shares each once, and with 2 it puts a promoted copy in the place of
/// each. It is called with an object no one else reads.
fn drops(function: &Function, tys: Option<&[Ty]>) -> Result<(), Wrong> {
    let [object, mode] = function.params[..] else {
        return Err("a drop function has two parameters".to_string());
    };
    let mut seen: Vec<Vec<u32>> = Vec::new();
    for given in 0..3 {
        let mut run = DropRun {
            object,
            numbers: HashMap::from([(mode, given)]),
            peeked: HashMap::new(),
            made: HashMap::new(),
            done: Vec::new(),
            ended: false,
        };
        run.block(&function.body, given)?;
        run.done.sort_unstable();
        seen.push(run.done);
    }
    let once = seen[0].windows(2).all(|w| w[0] != w[1]);
    if !once || seen[0] != seen[1] || seen[0] != seen[2] {
        return Err(format!(
            "the drop function releases slots {:?}, shares {:?} and promotes {:?}",
            seen[0], seen[1], seen[2]
        ));
    }
    if let Some(tys) = tys {
        let objects: Vec<u32> = objects_at(tys).into_iter().collect();
        if seen[0] != objects {
            return Err(format!(
                "{} releases slots {:?}, and the objects are at {objects:?}",
                function.name, seen[0]
            ));
        }
    }
    Ok(())
}

/// One run of a drop function, whose tests are on constants.
struct DropRun {
    object: VarId,
    numbers: HashMap<VarId, i128>,
    /// The slot each variable was read from.
    peeked: HashMap<VarId, u32>,
    /// The slot each promoted copy is for.
    made: HashMap<VarId, u32>,
    done: Vec<u32>,
    ended: bool,
}

impl DropRun {
    fn block(&mut self, stmts: &[Stmt], mode: i128) -> Result<(), Wrong> {
        for stmt in stmts {
            if self.ended {
                break;
            }
            match stmt {
                Stmt::Let(v, Value::Const(Const::Int(n))) => {
                    self.numbers.insert(*v, *n);
                }
                Stmt::Let(_, Value::Const(_)) => {}
                Stmt::Let(v, Value::Compare(CmpOp::Eq, a, b)) => {
                    let (Some(a), Some(b)) = (self.numbers.get(a), self.numbers.get(b)) else {
                        return Err("a drop function compares what is not known".to_string());
                    };
                    let equal = i128::from(a == b);
                    self.numbers.insert(*v, equal);
                }
                Stmt::If { cond, then, else_ } => {
                    let Some(cond) = self.numbers.get(cond) else {
                        return Err("a drop function tests what is not known".to_string());
                    };
                    let branch = if *cond != 0 { then } else { else_ };
                    self.block(branch, mode)?;
                }
                Stmt::DecField(v, slot) if *v == self.object && mode == 0 => self.done.push(*slot),
                Stmt::Let(v, Value::Peek(x, slot)) if *x == self.object => {
                    self.peeked.insert(*v, *slot);
                }
                Stmt::Let(_, Value::Runtime("hex_share", args)) if mode == 1 => {
                    let slot = self.peeked.get(&args[0]);
                    self.done
                        .push(*slot.ok_or("it shares what is not a field")?);
                }
                Stmt::Let(v, Value::Runtime("hex_promote_field", args)) if mode == 2 => {
                    let slot = self.peeked.get(&args[0]);
                    self.made
                        .insert(*v, *slot.ok_or("it promotes what is not a field")?);
                }
                Stmt::Store(x, slot, v) if *x == self.object && mode == 2 => {
                    if self.made.remove(v) != Some(*slot) {
                        return Err(format!("it stores another field in slot {slot}"));
                    }
                    self.done.push(*slot);
                }
                Stmt::Return(_) => self.ended = true,
                _ => return Err("a drop function does something else".to_string()),
            }
        }
        Ok(())
    }
}

/// Where a jump goes, with what holds there on the paths seen so far.
#[allow(clippy::large_enum_variant)]
enum Target {
    Loop {
        exit: Option<State>,
        next: Option<State>,
    },
    Block {
        label: u32,
        exit: Option<State>,
    },
}

struct Check<'a, 'b> {
    cx: &'b Context<'a>,
    function: &'a Function,
    /// The numbers of the variables set once, to a constant.
    constants: HashMap<VarId, i128>,
    /// The `bool` variables an assignment sets: those that may keep the
    /// answer of a test.
    flags: BTreeSet<VarId>,
    /// Where a name of each variable last ended, and what ended it.
    why: HashMap<VarId, (Option<&'a Stmt>, &'static str)>,
    targets: Vec<Target>,
    live: Live<'a, 'b>,
    /// The statement at hand.
    at: Option<&'a Stmt>,
    /// The answer of [`Context::looked_at`], by the address of the
    /// statements, when that asks.
    seen: Option<&'b mut HashMap<(usize, VarId), Seen>>,
}

/// Where paths meet at a statement.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Meet {
    /// After it; after a jump, that is where it goes.
    After,
    /// Where a round of a loop starts.
    Round,
    /// Where the `step` of a loop starts.
    Step,
}

/// Which variables with objects may still be read, before they are set
/// again, where the paths of a function meet, and which of them give up a
/// reference then that they have there already.
struct Live<'a, 'b> {
    cx: &'b Context<'a>,
    /// The bit of each variable in the sets that says it is read; the next
    /// one says that it gives up a reference.
    bits: HashMap<VarId, usize>,
    /// By the address of the statement.
    at: HashMap<(usize, Meet), Bits>,
}

type Bits = Vec<u64>;

/// Where the jumps in a list of statements go, and what is read there.
enum Jumps {
    Loop { exit: Bits, step: Bits },
    Block { label: u32, exit: Bits },
}

impl<'a, 'b> Live<'a, 'b> {
    fn of(cx: &'b Context<'a>, function: &Function) -> Live<'a, 'b> {
        let objects = (0..).zip(&function.vars).filter(|(_, ty)| **ty == Ty::Obj);
        let mut live = Live {
            cx,
            bits: (objects.map(|(v, _)| VarId(v)))
                .zip((0..).step_by(2))
                .collect(),
            at: HashMap::new(),
        };
        let none = vec![0; live.bits.len() * 2 / 64 + 1];
        live.before(&function.body, none, &mut Vec::new());
        live
    }

    /// Whether `v` may be read where paths meet at `stmt`.
    fn read(&self, stmt: &Stmt, meet: Meet, v: VarId) -> bool {
        has(&self.at[&(address(stmt), meet)], self.bits[&v])
    }

    /// Whether `v` may give up a reference that it has where paths meet at
    /// `stmt`.
    fn gives_up(&self, stmt: &Stmt, meet: Meet, v: VarId) -> bool {
        has(&self.at[&(address(stmt), meet)], self.bits[&v] + 1)
    }

    /// Each of `vars` is read, and may give up a reference.
    fn add(&self, to: &mut Bits, vars: &[VarId], gives_up: bool) {
        for bit in vars.iter().filter_map(|v| self.bits.get(v)) {
            to[bit / 64] |= 1 << (bit % 64) | u64::from(gives_up) << (bit % 64 + 1);
        }
    }

    fn remove(&self, from: &mut Bits, v: VarId) {
        if let Some(bit) = self.bits.get(&v) {
            from[bit / 64] &= !(0b11 << (bit % 64));
        }
    }

    /// The variables `value` uses, each with whether it gives up a
    /// reference.
    fn uses(&self, value: &Value) -> Vec<(VarId, bool)> {
        let (Value::Call(callee, args) | Value::Borrow(callee, args)) = value else {
            return value.uses();
        };
        (args.iter().enumerate())
            .map(|(i, v)| (*v, self.cx.takes(*callee, i)))
            .collect()
    }

    /// What may be read from the start of `stmts` on, if that is `after`
    /// from their end on.
    fn before(&mut self, stmts: &[Stmt], after: Bits, jumps: &mut Vec<Jumps>) -> Bits {
        let mut live = after;
        for stmt in stmts.iter().rev() {
            let here = address(stmt);
            match stmt {
                Stmt::Let(v, value) => {
                    self.remove(&mut live, *v);
                    for (v, gives_up) in self.uses(value) {
                        self.add(&mut live, &[v], gives_up);
                    }
                }
                // What `v` gives up later is what `other` has here.
                Stmt::Assign(v, other) => {
                    let gives_up = self.bits.get(v).is_some_and(|bit| has(&live, bit + 1));
                    self.remove(&mut live, *v);
                    self.add(&mut live, &[*other], gives_up);
                }
                // What it gives up later is what it gets here.
                Stmt::Inc(v) => {
                    self.remove(&mut live, *v);
                    self.add(&mut live, &[*v], false);
                }
                Stmt::Dec(v) | Stmt::Free(v, _) => self.add(&mut live, &[*v], true),
                Stmt::DecField(v, _) | Stmt::DecElement(v, _) | Stmt::SetGlobal(_, v) => {
                    self.add(&mut live, &[*v], false)
                }
                Stmt::Store(v, _, w) | Stmt::StoreElement(v, _, w) => {
                    self.add(&mut live, &[*v], false);
                    self.add(&mut live, &[*w], true);
                }
                Stmt::Results(vars) | Stmt::OnPanic(vars) => self.add(&mut live, vars, true),
                Stmt::Shape(..) | Stmt::Cover(_) => {}
                Stmt::Return(v) | Stmt::Panic(v, _) => {
                    live.fill(0);
                    self.add(&mut live, &[*v], matches!(stmt, Stmt::Return(_)));
                }
                Stmt::Unreachable | Stmt::Unwind => live.fill(0),
                Stmt::Break | Stmt::Continue | Stmt::Exit(_) => {
                    let to = jumps.iter().rev().find_map(|to| match (stmt, to) {
                        (Stmt::Break, Jumps::Loop { exit, .. }) => Some(exit),
                        (Stmt::Continue, Jumps::Loop { step, .. }) => Some(step),
                        (Stmt::Exit(to), Jumps::Block { label, exit }) if to == label => Some(exit),
                        _ => None,
                    });
                    match to {
                        Some(to) => live.clone_from(to),
                        // An error, found where the jump is checked.
                        None => live.fill(0),
                    }
                    self.at.insert((here, Meet::After), live.clone());
                }
                Stmt::If { then, else_, .. } => {
                    self.at.insert((here, Meet::After), live.clone());
                    let then = self.before(then, live.clone(), jumps);
                    live = self.before(else_, live, jumps);
                    live.iter_mut().zip(then).for_each(|(to, more)| *to |= more);
                }
                Stmt::Block { label, body } => {
                    self.at.insert((here, Meet::After), live.clone());
                    jumps.push(Jumps::Block {
                        label: *label,
                        exit: live.clone(),
                    });
                    live = self.before(body, live, jumps);
                    jumps.pop();
                }
                Stmt::Loop {
                    body, step, held, ..
                } => {
                    let exit = live;
                    // What an earlier look at it from a loop around found
                    // is read still.
                    live = (self.at.get(&(here, Meet::Round)).cloned())
                        .unwrap_or_else(|| vec![0; exit.len()]);
                    loop {
                        let to = |step| Jumps::Loop {
                            exit: exit.clone(),
                            step,
                        };
                        jumps.push(to(Vec::new()));
                        let next = self.before(step, live.clone(), jumps);
                        jumps.pop();
                        jumps.push(to(next.clone()));
                        let mut round = self.before(body, next.clone(), jumps);
                        jumps.pop();
                        self.add(&mut round, held, true);
                        self.at.insert((here, Meet::Round), round.clone());
                        self.at.insert((here, Meet::Step), next);
                        if round == live {
                            break;
                        }
                        live = round;
                    }
                }
            }
        }
        live
    }
}

fn address(stmt: &Stmt) -> usize {
    std::ptr::from_ref(stmt) as usize
}

fn has(bits: &Bits, bit: usize) -> bool {
    bits[bit / 64] & (1 << (bit % 64)) != 0
}

/// Takes one reference to `id` out of `left`; whether there was one.
fn take(left: &mut BTreeMap<Id, u32>, id: Id) -> bool {
    let Some(n) = left.get_mut(&id) else {
        return false;
    };
    *n -= 1;
    if *n == 0 {
        left.remove(&id);
    }
    true
}

/// Finds a place for one more reference to `x`, an object of one of two
/// paths that meet (the `first`), among the pairs of objects `given` counts
/// the references of: with one of the other path's that is in `left`, or
/// with one that another object then finds a new place for. `states` has the
/// path of `x` first. Gives whether there is one.
fn place(
    x: Id,
    first: bool,
    states: (&State, &State),
    given: &mut BTreeMap<(Id, Id), u32>,
    left: &mut BTreeMap<Id, u32>,
    seen: &mut BTreeSet<Id>,
) -> bool {
    let sides = |pair: (Id, Id)| if first { pair } else { (pair.1, pair.0) };
    let pairs: Vec<(Id, Id)> = given.keys().copied().collect();
    for &pair in pairs.iter().filter(|pair| sides(**pair).0 == x) {
        let y = sides(pair).1;
        if !seen.insert(y) {
            continue;
        }
        // Counting an immortal object does nothing: it can have any number.
        let mut found = take(left, y) || states.1.objects[&y].immortal;
        for &held in &pairs {
            let (z, of) = sides(held);
            if found || of != y || z == x || given[&held] == 0 {
                continue;
            }
            if states.0.objects[&z].immortal || place(z, first, states, given, left, seen) {
                *given.entry(held).or_default() -= 1;
                found = true;
            }
        }
        if found {
            *given.entry(pair).or_default() += 1;
            return true;
        }
    }
    false
}

/// What a value gives its variable. There is one at a time.
#[allow(clippy::large_enum_variant)]
enum Gives {
    Number,
    /// One of these numbers.
    Known(Numbers),
    Bool(bool),
    New(Object),
    /// The object with this id, and one reference to it if `true`.
    Named(Id, bool),
}

impl<'a> Check<'a, '_> {
    fn ty(&self, v: VarId) -> Ty {
        self.function.vars[v.0 as usize]
    }

    fn is_obj(&self, v: VarId) -> bool {
        self.ty(v) == Ty::Obj
    }

    /// Checks the whole function; `lends` when it borrows every parameter.
    fn whole(&mut self, lends: bool) -> Result<(), Wrong> {
        let function = self.function;
        let mut sets: HashMap<VarId, u32> = function.params.iter().map(|p| (*p, 1)).collect();
        each(&function.body, &mut |stmt| match stmt {
            Stmt::Let(v, value) => {
                *sets.entry(*v).or_default() += 1;
                if let Value::Const(Const::Int(n)) = value {
                    self.constants.insert(*v, *n);
                }
            }
            Stmt::Assign(v, _) => {
                *sets.entry(*v).or_default() += 1;
                if function.vars[v.0 as usize] == Ty::Bool {
                    self.flags.insert(*v);
                }
            }
            _ => {}
        });
        self.constants.retain(|v, _| sets[v] == 1);
        let mut state = State {
            names: BTreeMap::new(),
            objects: BTreeMap::new(),
            bools: BTreeMap::new(),
            numbers: BTreeMap::new(),
            tests: BTreeMap::new(),
            tags: BTreeSet::new(),
            facts: BTreeSet::new(),
            parts: BTreeSet::new(),
            set: vec![0; function.vars.len() / 64 + 1],
            next: function.vars.len() as Id,
        };
        let mut owned = Vec::new();
        for param in &function.params {
            let gives = if !self.is_obj(*param) {
                Gives::Number
            } else if lends || function.borrowed.contains(param) {
                Gives::New(Object::lent(BTreeSet::new()))
            } else {
                owned.push(*param);
                Gives::New(Object::owned())
            };
            self.bind(&mut state, *param, gives)?;
        }
        let mut cleanup = function.entry_cleanup.clone();
        cleanup.sort_unstable();
        owned.sort_unstable();
        if !lends && cleanup != owned {
            return Err(format!(
                "a stack overflow releases {}, and the function owns {}",
                show(&cleanup),
                show(&owned)
            ));
        }
        if self.block(&function.body, state)?.is_some() {
            return Err("the function ends without a `return`".to_string());
        }
        Ok(())
    }

    /// Goes through `stmts`; gives what holds after them, if anything runs
    /// there.
    fn block(&mut self, stmts: &'a [Stmt], state: State) -> Result<Option<State>, Wrong> {
        let mut state = state;
        // The list of the `on panic` just before.
        let mut list: Option<&'a [VarId]> = None;
        // Whether `results` were given for the `return` to come.
        let mut results = false;
        for (i, stmt) in stmts.iter().enumerate() {
            self.at = Some(stmt);
            self.see(&state, stmt);
            if let Stmt::OnPanic(vars) = stmt {
                list = Some(vars);
                continue;
            }
            if let Stmt::Shape(v, tag, tys) = stmt {
                self.told(&mut state, *v, *tag, tys)?;
                continue;
            }
            let list = list.take().unwrap_or_default();
            if results && !matches!(stmt, Stmt::Return(_)) {
                return Err("`results` without a `return` after".to_string());
            }
            match stmt {
                Stmt::Let(v, value) => {
                    self.constructs_once(&state, stmt, value)?;
                    let gives = self.value(&mut state, *v, value, stmt, list)?;
                    self.bind(&mut state, *v, gives)?;
                    if let Value::Compare(CmpOp::Eq, a, b) = value {
                        if let Some(n) = self.constants.get(b).filter(|_| a != v) {
                            state.tests.insert(*v, (*a, *n));
                        }
                    }
                    if let Value::Tag(x) = value {
                        let id = state.names[x];
                        state.tags.insert((*v, id));
                    }
                    self.see(&state, stmt);
                    if let Value::Runtime(symbol, args) = value {
                        self.after_runtime(&mut state, *v, symbol, args);
                    }
                    if let Value::Call(callee, _) | Value::Borrow(callee, _) = value {
                        if state.parts.iter().any(|(call, _)| call == v) {
                            return Err(format!("a result of {} was never read", name(*v)));
                        }
                        let given = &self.cx.program.functions[callee.0 as usize].parts;
                        let given = (1..).zip(given);
                        let objects = given.filter(|(_, ty)| **ty == Ty::Obj);
                        state.parts.extend(objects.map(|(index, _)| (*v, index)));
                    }
                }
                Stmt::Assign(v, other) => self.assign(&mut state, *v, *other)?,
                Stmt::Inc(v) => {
                    let id = self.object(&state, *v)?;
                    let object = state.objects.get_mut(&id).expect("named");
                    if !object.immortal {
                        object.own += 1;
                    }
                }
                Stmt::Dec(v) => {
                    let id = self.named(&state, *v)?;
                    let object = &state.objects[&id];
                    if object.has_released() || (object.boxed && object.has_hole()) {
                        return Err(format!("{} is released with a place empty", name(*v)));
                    }
                    self.take(&mut state, *v, "released here")?;
                }
                Stmt::DecField(v, slot) => {
                    self.release_at(&mut state, *v, At::Slot(*slot))?;
                }
                Stmt::DecElement(v, index) => {
                    let at = At::Element(self.index(&state, *index)?);
                    self.release_at(&mut state, *v, at)?;
                }
                Stmt::Store(v, slot, value) => {
                    self.store(&mut state, *v, At::Slot(*slot), *value)?;
                }
                Stmt::StoreElement(v, index, value) => {
                    let at = At::Element(self.index(&state, *index)?);
                    self.store(&mut state, *v, at, *value)?;
                }
                Stmt::If { cond, then, else_ } => {
                    self.read(&state, *cond)?;
                    let known = state.bools.get(cond).copied();
                    let mut ends = Vec::new();
                    for (branch, value) in [(then, true), (else_, false)] {
                        if known == Some(!value) {
                            continue;
                        }
                        let mut state = state.clone();
                        state.bools.insert(*cond, value);
                        state.tested(*cond, value);
                        if value {
                            let facts = state.facts.clone();
                            for (_, id, unique) in facts.iter().filter(|(f, ..)| f == cond) {
                                if let Some(object) = state.objects.get_mut(id) {
                                    object.unique = object.unique.max(*unique);
                                }
                            }
                        }
                        ends.extend(self.block(branch, state)?);
                    }
                    self.at = Some(stmt);
                    state = match (ends.pop(), ends.pop()) {
                        (Some(b), Some(a)) => self.merge(&a, &b, (stmt, Meet::After))?,
                        (Some(a), None) => a,
                        _ => return Ok(None),
                    };
                }
                Stmt::Loop {
                    body,
                    step,
                    held,
                    charge,
                } => {
                    let exit = self.loop_(stmt, body, step, held, *charge, state)?;
                    match exit {
                        Some(exit) => state = exit,
                        None => return Ok(None),
                    }
                }
                Stmt::Block { label, body } => {
                    self.targets.push(Target::Block {
                        label: *label,
                        exit: None,
                    });
                    let end = self.block(body, state)?;
                    let Some(Target::Block { exit, .. }) = self.targets.pop() else {
                        unreachable!("pushed above");
                    };
                    self.at = Some(stmt);
                    match self.join(exit, end, (stmt, Meet::After))? {
                        Some(end) => state = end,
                        None => return Ok(None),
                    }
                }
                Stmt::Break | Stmt::Continue | Stmt::Exit(_) => {
                    self.jump(stmt, state)?;
                    return Ok(None);
                }
                Stmt::Unreachable => return Ok(None),
                Stmt::Results(vars) => {
                    let tys: Vec<Ty> = vars.iter().map(|v| self.ty(*v)).collect();
                    if tys != self.function.parts {
                        return Err("the function gives other results".to_string());
                    }
                    for v in vars {
                        self.consume(&mut state, *v, "returned here")?;
                    }
                    results = true;
                }
                Stmt::Return(v) => {
                    if results == self.function.parts.is_empty() {
                        return Err("the function gives other results".to_string());
                    }
                    if self.ty(*v) != self.function.ret {
                        return Err(format!("{} is not of the type returned", name(*v)));
                    }
                    self.consume(&mut state, *v, "returned here")?;
                    self.nothing_left(&state)?;
                    return Ok(None);
                }
                Stmt::Panic(message, _) => {
                    self.object(&state, *message)?;
                    self.on_panic(&state, list, "a panic")?;
                    return Ok(None);
                }
                Stmt::Unwind => {
                    self.on_panic(&state, list, "a panic")?;
                    return Ok(None);
                }
                Stmt::Free(v, tys) => self.empty(&mut state, *v, tys)?,
                Stmt::SetGlobal(_, v) => {
                    self.read(&state, *v)?;
                    if self.is_obj(*v) {
                        let id = self.object(&state, *v)?;
                        if !state.objects[&id].immortal {
                            return Err(format!(
                                "{} is made a top-level value, and is not immortal",
                                name(*v)
                            ));
                        }
                    }
                }
                Stmt::Cover(_) => {}
                Stmt::OnPanic(_) | Stmt::Shape(..) => unreachable!("handled above"),
            }
            // A tail call is a jump: what the caller's frame holds is gone
            // as the callee starts. Whatever is borrowed for the call is
            // then the caller's caller's, as nothing may be owned at the
            // `return`; but an object in the frame has to be looked at.
            if matches!(stmt, Stmt::Let(..)) && crate::ir::tail_return(stmts, i).is_some() {
                if let Stmt::Let(_, Value::Call(_, args) | Value::Borrow(_, args)) = stmt {
                    for v in args {
                        if state.names.get(v).is_some_and(|id| state.on_stack(*id)) {
                            return Err(format!("{} is in the frame a tail call ends", name(*v)));
                        }
                    }
                }
            }
        }
        if results {
            return Err("`results` without a `return` after".to_string());
        }
        Ok(Some(state))
    }

    /// Notes the mortal objects `stmt` names, for [`Context::looked_at`].
    fn see(&mut self, state: &State, stmt: &Stmt) {
        let Some(seen) = &mut self.seen else {
            return;
        };
        let mut vars = Vec::new();
        match stmt {
            Stmt::Let(v, value) => {
                vars.push(*v);
                vars.extend(value.uses().iter().map(|(v, _)| *v));
            }
            Stmt::Inc(v)
            | Stmt::Dec(v)
            | Stmt::DecField(v, _)
            | Stmt::DecElement(v, _)
            | Stmt::Free(v, _) => vars.push(*v),
            Stmt::OnPanic(list) | Stmt::Loop { held: list, .. } => vars.extend(list),
            _ => {}
        }
        let at = std::ptr::from_ref(stmt) as usize;
        for v in vars {
            let object = state.names.get(&v).map(|id| &state.objects[id]);
            if let Some(object) = object.filter(|o| !o.immortal) {
                let what = seen.entry((at, v)).or_default();
                what.last |= object.own <= 1 && object.lent.is_none();
                what.shared |= object.unique == Unique::No || object.own > 1;
            }
        }
    }

    fn loop_(
        &mut self,
        stmt: &'a Stmt,
        body: &'a [Stmt],
        step: &'a [Stmt],
        held: &'a [VarId],
        charge: Charge,
        state: State,
    ) -> Result<Option<State>, Wrong> {
        let mut head = self.merge(&state, &state, (stmt, Meet::Round))?;
        loop {
            self.see(&head, stmt);
            match charge {
                Charge::Rounds(v) => self.read(&head, v)?,
                Charge::Chunks(chunks) => {
                    self.read(&head, chunks.counter)?;
                    self.read(&head, chunks.end)?;
                }
                Charge::One | Charge::Free | Charge::Look => {}
            }
            if charge != Charge::Free && self.function.conv == Conv::Hex {
                self.on_panic(&head, held, "a task cancelled here")?;
            }
            self.targets.push(Target::Loop {
                exit: None,
                next: None,
            });
            let end = self.block(body, head.clone())?;
            self.at = Some(stmt);
            let next = match self.targets.last_mut() {
                Some(Target::Loop { next, .. }) => next.take(),
                _ => unreachable!("pushed above"),
            };
            let back = match self.join(next, end, (stmt, Meet::Step))? {
                Some(next) => self.block(step, next)?,
                None => None,
            };
            self.at = Some(stmt);
            let Some(Target::Loop { exit, .. }) = self.targets.pop() else {
                unreachable!("pushed above");
            };
            let Some(back) = back else {
                return Ok(exit);
            };
            let merged = self.merge(&head, &back, (stmt, Meet::Round))?;
            if merged == head {
                return Ok(exit);
            }
            head = merged;
        }
    }

    /// Goes where `stmt` jumps with `state`.
    fn jump(&mut self, stmt: &'a Stmt, state: State) -> Result<(), Wrong> {
        let found = self.targets.iter().rposition(|t| match (stmt, t) {
            (Stmt::Break | Stmt::Continue, Target::Loop { .. }) => true,
            (Stmt::Exit(to), Target::Block { label, .. }) => to == label,
            _ => false,
        });
        let Some(found) = found else {
            return Err("a jump to nowhere".to_string());
        };
        fn slot<'t>(target: &'t mut Target, stmt: &Stmt) -> &'t mut Option<State> {
            match target {
                Target::Loop { next, .. } if *stmt == Stmt::Continue => next,
                Target::Loop { exit, .. } | Target::Block { exit, .. } => exit,
            }
        }
        let before = slot(&mut self.targets[found], stmt).take();
        let joined = self.join(before, Some(state), (stmt, Meet::After))?;
        *slot(&mut self.targets[found], stmt) = joined;
        Ok(())
    }

    fn join(
        &mut self,
        a: Option<State>,
        b: Option<State>,
        at: (&Stmt, Meet),
    ) -> Result<Option<State>, Wrong> {
        match (a, b) {
            (Some(a), Some(b)) => self.merge(&a, &b, at).map(Some),
            (a, b) => Ok(a.or(b)),
        }
    }

    // Reading.

    /// Checks that `v` can be read: set on every path, and an object still
    /// there.
    fn read(&self, state: &State, v: VarId) -> Result<(), Wrong> {
        if self.is_obj(v) {
            return self.object(state, v).map(|_| ());
        }
        if !state.is_set(v) {
            return Err(format!("{} is read, and not set on every path", name(v)));
        }
        Ok(())
    }

    /// The object or token `v` names.
    fn named(&self, state: &State, v: VarId) -> Result<Id, Wrong> {
        if !self.is_obj(v) {
            return Err(format!("{} is no object", name(v)));
        }
        if let Some(id) = state.names.get(&v) {
            return Ok(*id);
        }
        Err(match self.why.get(&v) {
            Some((at, what)) => {
                let at = match at {
                    Some(stmt) => show_stmt(self.cx.program, self.function, stmt),
                    None => "the start".to_string(),
                };
                format!(
                    "{} is used after its object may be gone: {what}, at `{at}`",
                    name(v)
                )
            }
            None => format!("{} is used, and not set on every path", name(v)),
        })
    }

    /// The object `v` names, which is no token.
    fn object(&self, state: &State, v: VarId) -> Result<Id, Wrong> {
        let id = self.named(state, v)?;
        if state.objects[&id].token {
            return Err(format!("{} is memory, and no object", name(v)));
        }
        Ok(id)
    }

    fn index(&self, state: &State, v: VarId) -> Result<Index, Wrong> {
        self.read(state, v)?;
        Ok(match self.constants.get(&v) {
            Some(n) => Index::Const(*n),
            None => Index::Var(v),
        })
    }

    // Owning.

    /// Takes one owned reference of what `v` names away.
    fn take(&mut self, state: &mut State, v: VarId, what: &'static str) -> Result<(), Wrong> {
        let id = self.named(state, v)?;
        let object = state.objects.get_mut(&id).expect("named");
        if object.immortal {
            return Ok(());
        }
        if object.own == 0 {
            return Err(format!(
                "{} is {what}, and the function owns no reference to it",
                name(v)
            ));
        }
        object.own -= 1;
        if object.own == 0 && object.lent.is_none() {
            self.gone(state, id, what);
        }
        Ok(())
    }

    /// Gives the reference in `v` to something else that holds it from now
    /// on, if `v` is an object: a whole one, not on the stack.
    fn consume(&mut self, state: &mut State, v: VarId, what: &'static str) -> Result<(), Wrong> {
        self.hand_over(state, v, what)?;
        if let Some(id) = state.names.get(&v).copied() {
            not_unique(state, id);
        }
        Ok(())
    }

    /// The same, to something that may only release it.
    fn hand_over(&mut self, state: &mut State, v: VarId, what: &'static str) -> Result<(), Wrong> {
        self.read(state, v)?;
        if !self.is_obj(v) {
            return Ok(());
        }
        let id = state.names[&v];
        let object = &state.objects[&id];
        if object.has_hole() {
            return Err(format!("{} is {what} with a place empty", name(v)));
        }
        if state.on_stack(id) {
            return Err(format!("{} is {what}, and is on the stack", name(v)));
        }
        self.filled(object, v)?;
        self.take(state, v, what)
    }

    /// Checks that a new array has all its elements.
    fn filled(&self, object: &Object, v: VarId) -> Result<(), Wrong> {
        match &object.unfilled {
            Some((len, stored)) if !stored.is_empty() && stored.len() as i128 != *len => {
                Err(format!(
                    "{} is used with {} of its {len} elements stored",
                    name(v),
                    stored.len()
                ))
            }
            _ => Ok(()),
        }
    }

    /// Ends the object `id`, and what was lent from it alone.
    fn gone(&mut self, state: &mut State, id: Id, what: &'static str) {
        let mut ended = vec![(id, what)];
        while let Some((id, what)) = ended.pop() {
            if state.objects.remove(&id).is_none() {
                continue;
            }
            let at = self.at;
            state.names.retain(|v, i| {
                if *i == id {
                    self.why.insert(*v, (at, what));
                }
                *i != id
            });
            state.facts.retain(|(_, i, _)| *i != id);
            state.tags.retain(|(_, i)| *i != id);
            for (other, object) in &mut state.objects {
                let from = |o: &Origin| o.from == id;
                if (object.lent.as_ref()).is_some_and(|lent| lent.iter().any(from)) {
                    object.lent = None;
                    if object.own == 0 {
                        ended.push((*other, "what it was read from is gone"));
                    }
                }
            }
        }
    }

    /// Ends the lending of the objects that `ends` says, and the objects
    /// alive by it alone.
    fn unlend(
        &mut self,
        state: &mut State,
        what: &'static str,
        ends: impl Fn(&State, &Origin) -> bool,
    ) {
        let found: Vec<Id> = (state.objects.iter())
            .filter(|(_, object)| {
                (object.lent.as_ref()).is_some_and(|lent| lent.iter().any(|o| ends(state, o)))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in found {
            if let Some(object) = state.objects.get_mut(&id) {
                object.lent = None;
                if object.own == 0 {
                    self.gone(state, id, what);
                }
            }
        }
    }

    /// The boxes that code given `vars` can reach.
    fn boxes_in(&self, state: &State, vars: &[VarId]) -> BTreeSet<Id> {
        let mut found = BTreeSet::new();
        for id in vars.iter().filter_map(|v| state.names.get(v)) {
            let object = &state.objects[id];
            found.extend(&object.holds);
            if object.boxed {
                found.insert(*id);
            }
        }
        found
    }

    /// Other code of the program may run here, which can reach the boxes
    /// `given`.
    fn other_code(&mut self, state: &mut State, given: &BTreeSet<Id>) -> Result<(), Wrong> {
        let open =
            (state.objects.iter()).find(|(id, o)| o.boxed && o.has_hole() && given.contains(id));
        if let Some((id, _)) = open {
            return Err(format!(
                "{} is a box with nothing in it while other code may read it",
                state.name(*id).map_or("a value".to_string(), name)
            ));
        }
        self.unlend(
            state,
            "a closure may have changed the variable it was read from",
            |state, o| state.objects.get(&o.from).is_some_and(|from| from.boxed),
        );
        Ok(())
    }

    /// Checks that no result of a call waits to be read.
    fn parts_read(&self, state: &State) -> Result<(), Wrong> {
        match state.parts.first() {
            Some((call, index)) => Err(format!(
                "the result {index} of {} is never read, and never released",
                name(*call)
            )),
            None => Ok(()),
        }
    }

    /// Checks that `list` releases exactly what the function owns.
    fn on_panic(&self, state: &State, list: &[VarId], what: &str) -> Result<(), Wrong> {
        self.parts_read(state)?;
        let mut own: BTreeMap<Id, u32> = (state.objects.iter())
            .filter(|(_, o)| o.own > 0)
            .map(|(id, o)| (*id, o.own))
            .collect();
        for v in list {
            let id = self.named(state, *v)?;
            let object = &state.objects[&id];
            if object.immortal {
                continue;
            }
            if object.has_released() {
                return Err(format!(
                    "{what} releases {}, which has a place empty",
                    name(*v)
                ));
            }
            match own.get_mut(&id) {
                Some(n) if *n > 0 => *n -= 1,
                _ => {
                    return Err(format!(
                        "{what} releases {}, and the function owns no reference to it",
                        name(*v)
                    ))
                }
            }
        }
        match own.iter().find(|(_, n)| **n > 0) {
            Some((id, _)) => Err(format!(
                "{what} never releases {}",
                state.name(*id).map_or("a value".to_string(), name)
            )),
            None => Ok(()),
        }
    }

    /// Checks that the function owns nothing where it returns, and leaves
    /// nothing it was lent with a place empty.
    fn nothing_left(&self, state: &State) -> Result<(), Wrong> {
        self.parts_read(state)?;
        for (id, object) in &state.objects {
            let v = state.name(*id).map_or("a value".to_string(), name);
            if object.own > 0 {
                return Err(format!("{v} is never released"));
            }
            if object.has_hole() {
                return Err(format!("{v} is left with a place empty"));
            }
        }
        Ok(())
    }

    // Setting variables.

    /// Sets `v` to what a value gave.
    fn bind(&mut self, state: &mut State, v: VarId, gives: Gives) -> Result<(), Wrong> {
        let old = state.names.remove(&v);
        if old.is_none() && !self.is_obj(v) {
            // An index, or an answer, that is another one from now on.
            for object in state.objects.values_mut() {
                let is = |at: &At| *at == At::Element(Index::Var(v));
                if object.holes.keys().any(is) {
                    let holes = std::mem::take(&mut object.holes);
                    object.holes = (holes.into_iter())
                        .map(|(at, hole)| match is(&at) {
                            true => (At::Element(Index::Unknown), hole),
                            false => (at, hole),
                        })
                        .collect();
                }
                if let Some(lent) = &mut object.lent {
                    if lent.iter().any(|o| is(&o.at)) {
                        *lent = (lent.iter())
                            .map(|o| Origin {
                                at: if is(&o.at) {
                                    At::Element(Index::Unknown)
                                } else {
                                    o.at
                                },
                                ..*o
                            })
                            .collect();
                    }
                }
            }
            state.bools.remove(&v);
            state.numbers.remove(&v);
            state.tests.retain(|flag, (of, _)| *flag != v && *of != v);
            state.tags.retain(|(tag, _)| *tag != v);
            for object in state.objects.values_mut() {
                object.only_if.remove(&v);
            }
            state.facts.retain(|(f, ..)| *f != v);
        }
        if let Some(old) = old {
            let object = &state.objects[&old];
            if object.own > 0 && state.name(old).is_none() {
                return Err(format!(
                    "{} is set again, and what it held is never released",
                    name(v)
                ));
            }
        }
        state.set[v.0 as usize / 64] |= 1 << (v.0 % 64);
        self.why.remove(&v);
        let id = match gives {
            Gives::Number => return Ok(()),
            Gives::Known(few) => {
                state.numbers.insert(v, few);
                return Ok(());
            }
            Gives::Bool(value) => {
                state.bools.insert(v, value);
                return Ok(());
            }
            Gives::New(object) => {
                let id = state.next;
                state.next += 1;
                state.objects.insert(id, object);
                id
            }
            Gives::Named(id, owned) => {
                if owned {
                    state.objects.get_mut(&id).expect("alive").own += 1;
                    not_unique(state, id);
                }
                id
            }
        };
        if self.function.boxes.contains(&v) {
            state.objects.get_mut(&id).expect("alive").boxed = true;
        }
        state.names.insert(v, id);
        Ok(())
    }

    /// `v = other`: a second name, or a copy of a number.
    fn assign(&mut self, state: &mut State, v: VarId, other: VarId) -> Result<(), Wrong> {
        if self.ty(v) != self.ty(other) {
            return Err(format!("{} and {} are of two types", name(v), name(other)));
        }
        if v == other {
            return self.read(state, v);
        }
        if self.is_obj(v) {
            let id = self.named(state, other)?;
            if state.names.get(&v) == Some(&id) {
                return Ok(());
            }
            return self.bind(state, v, Gives::Named(id, false));
        }
        self.read(state, other)?;
        let known = (state.bools.get(&other)).map_or(Gives::Number, |b| Gives::Bool(*b));
        // A constant too: `crate::parts` turns a variant that the function
        // builds itself into its tag and its fields.
        let constant = self.constants.get(&other).map(|n| BTreeSet::from([*n]));
        let few = state.numbers.get(&other).cloned().or(constant);
        let test = state.tests.get(&other).copied();
        let of = state.tags.range((other, 0)..=(other, Id::MAX));
        let tagged: Vec<Id> = of.map(|(_, id)| *id).collect();
        let facts: Vec<(Id, Unique)> = (state.facts.iter())
            .filter(|(f, ..)| *f == other)
            .map(|(_, id, unique)| (*id, *unique))
            .collect();
        self.bind(state, v, known)?;
        state
            .facts
            .extend(facts.into_iter().map(|(id, unique)| (v, id, unique)));
        if let Some(few) = few {
            state.numbers.insert(v, few);
        }
        if let Some(test) = test.filter(|(of, _)| *of != v) {
            state.tests.insert(v, test);
        }
        state.tags.extend(tagged.into_iter().map(|id| (v, id)));
        for object in state.objects.values_mut() {
            if let Some(few) = object.only_if.get(&other).cloned() {
                object.only_if.insert(v, few);
            }
        }
        Ok(())
    }

    /// `shape v #tag: tys`: how the lowering says the object is stored,
    /// which it read off its type and its constructor.
    fn told(
        &mut self,
        state: &mut State,
        v: VarId,
        tag: Option<u32>,
        tys: &[Ty],
    ) -> Result<(), Wrong> {
        let Some(object) = (state.names.get(&v)).and_then(|id| state.objects.get_mut(id)) else {
            // It was released before anything asked.
            return Ok(());
        };
        if let Some(tag) = tag {
            let one = Tags::one(i128::from(tag));
            let few = object.tag.few().is_some_and(|few| !few.is_empty());
            if few && !object.tag.meets(&one) {
                return Err(format!("{} is not built as #{tag} here", name(v)));
            }
            // The last constructor of a `switch` has no test, and this says
            // which it is. If a `switch` around this one asked for it
            // already, no value comes here: then none is left.
            object.tag = object.tag.and(&one);
        }
        // Of two constructors stored alike, one that was seen before.
        let seen = (object.layouts.iter().flatten())
            .find(|(tags, known)| known == tys && tags.meets(&object.tag));
        if let Some((tags, _)) = seen.filter(|_| object.tag.but) {
            object.tag = object.tag.and(tags);
        }
        if object.stored().any(|known| known != tys) {
            return Err(format!("{} is stored in another way", name(v)));
        }
        if !object.is_told() {
            let new = vec![(object.tag.clone(), tys.to_vec())];
            let known = object.layouts.take().unwrap_or_default();
            object.layouts = both_layouts(&known, &new).or(Some(new));
        }
        Ok(())
    }

    // Places.

    /// Checks that the object of `v` may change in place.
    fn in_place(&self, state: &State, v: VarId, needed: Unique) -> Result<Id, Wrong> {
        let id = self.object(state, v)?;
        let object = &state.objects[&id];
        if object.boxed {
            return Ok(id);
        }
        if object.unique < needed || object.own != 1 {
            return Err(format!(
                "{} changes in place, and may be held elsewhere",
                name(v)
            ));
        }
        Ok(id)
    }

    /// What changing the place `at` of what `v` names ends: what was lent
    /// from it, and the other names.
    fn changed(&mut self, state: &mut State, v: VarId, id: Id, at: Option<At>) {
        if !state.objects[&id].boxed {
            let stmt = self.at;
            state.names.retain(|other, i| {
                let ends = *i == id && *other != v;
                if ends {
                    let what = "it was changed in place under another name";
                    self.why.insert(*other, (stmt, what));
                }
                !ends
            });
        }
        if let Some(at) = at {
            self.unlend(
                state,
                "the place it was read from was changed",
                move |_, o| o.from == id && at.meets(o.at),
            );
        }
    }

    /// `dec x.i`.
    fn release_at(&mut self, state: &mut State, v: VarId, at: At) -> Result<(), Wrong> {
        let needed = match at {
            At::Element(_) => Unique::Buffer,
            _ => Unique::Object,
        };
        let id = self.in_place(state, v, needed)?;
        let object = &state.objects[&id];
        if at == At::Element(Index::Unknown) || object.is_hole(at) {
            return Err(format!("what {} holds there is released twice", name(v)));
        }
        self.filled(object, v)?;
        if let At::Slot(slot) = at {
            if object.stored().any(|tys| !objects_at(tys).contains(&slot)) {
                return Err(format!("{} holds no object there", name(v)));
            }
        }
        self.changed(state, v, id, Some(at));
        let object = state.objects.get_mut(&id).expect("changed in place");
        object.holes.insert(at, Hole::Released);
        Ok(())
    }

    /// The object read from the place `at` of `id`, if one is known and
    /// was read from there on every path.
    fn read_from(state: &State, id: Id, at: At) -> Option<Id> {
        let is = |o: &Origin| o.from == id && !o.deep && o.at.is(at);
        (state.objects.iter())
            .find(|(_, object)| {
                (object.lent.as_ref()).is_some_and(|lent| lent.len() == 1 && lent.iter().all(is))
            })
            .map(|(id, _)| *id)
    }

    /// Moves the reference in the place `at` of `id` to the object read
    /// from it; whether there is one.
    fn move_out(&mut self, state: &mut State, id: Id, at: At) -> bool {
        let Some(moved) = Self::read_from(state, id, at) else {
            return false;
        };
        for (other, object) in &mut state.objects {
            let Some(lent) = &mut object.lent else {
                continue;
            };
            if *other == moved {
                object.lent = None;
                object.own += 1;
            } else if lent.iter().any(|o| o.from == id && o.at.is(at)) {
                // Read from what was read there: now from what moved.
                *lent = (lent.iter())
                    .map(|o| match o.from == id && o.at.is(at) {
                        true => Origin {
                            from: moved,
                            at: At::Whole,
                            deep: true,
                        },
                        false => *o,
                    })
                    .collect();
            }
        }
        true
    }

    /// `store x.i = value`.
    fn store(&mut self, state: &mut State, v: VarId, at: At, value: VarId) -> Result<(), Wrong> {
        let needed = match at {
            At::Element(_) => Unique::Buffer,
            _ => Unique::Object,
        };
        self.read(state, value)?;
        let id = self.in_place(state, v, needed)?;
        let is_obj = self.is_obj(value);
        if is_obj && state.names.get(&value) == Some(&id) {
            return Err(format!("{} is stored in itself", name(v)));
        }
        let object = &state.objects[&id];
        let held = match at {
            At::Slot(slot) => object.holds_object(slot),
            _ => None,
        };
        // An element of a new array, stored for the first time.
        let first = match (&object.unfilled, at) {
            (Some((_, stored)), At::Element(Index::Const(i))) => !stored.contains(&i),
            (Some((_, stored)), At::Element(Index::Var(_))) => stored.is_empty(),
            _ => false,
        };
        let hole = (object.holes.iter())
            .find(|(place, _)| place.is(at))
            .map(|(place, hole)| (*place, *hole));
        let mut now = None;
        if first {
            let object = state.objects.get_mut(&id).expect("alive");
            match (&mut object.unfilled, at) {
                (Some((_, stored)), At::Element(Index::Const(i))) => {
                    stored.insert(i);
                }
                // A loop stores the elements, each once.
                _ => object.unfilled = None,
            }
        } else if let Some((place, hole)) = hole {
            state
                .objects
                .get_mut(&id)
                .expect("alive")
                .holes
                .remove(&place);
            if !is_obj && hole != Hole::New {
                now = Some(Hole::Filled);
            }
        } else if self.move_out(state, id, at) {
            if !is_obj {
                now = Some(Hole::Filled);
            }
        } else if held.unwrap_or(is_obj) {
            return Err(format!("what {} holds there is never released", name(v)));
        }
        let holds = self.boxes_in(state, &[value]);
        self.consume(state, value, "stored here")?;
        (state.objects.get_mut(&id).expect("changed in place").holds).extend(holds);
        self.changed(state, v, id, Some(at));
        if let Some(hole) = now {
            let object = state.objects.get_mut(&id).expect("changed in place");
            object.holes.insert(at, hole);
        }
        Ok(())
    }

    /// Ends the unique object of `v` without releasing what it holds, its
    /// fields stored as `tys`: each object in it was released or read,
    /// which then owns it.
    fn empty(&mut self, state: &mut State, v: VarId, tys: &[Ty]) -> Result<(), Wrong> {
        let id = self.object(state, v)?;
        let object = &state.objects[&id];
        if object.unique < Unique::Object || object.own != 1 {
            return Err(format!("{} is freed, and may be held elsewhere", name(v)));
        }
        if object.stored().any(|known| known != tys) {
            return Err(format!("{} is stored in another way", name(v)));
        }
        if !object.is_told() {
            return Err(format!("nothing says how {} is stored", name(v)));
        }
        let objects = objects_at(tys);
        if let Some(at) =
            (object.holes.keys()).find(|at| !matches!(at, At::Slot(slot) if objects.contains(slot)))
        {
            return Err(format!("{} holds no object at {at:?}", name(v)));
        }
        for slot in objects {
            let at = At::Slot(slot);
            if !state.objects[&id].holes.contains_key(&at) && !self.move_out(state, id, at) {
                return Err(format!(
                    "{} is freed, and what it holds at {slot} is never released",
                    name(v)
                ));
            }
        }
        self.gone(state, id, "its memory was freed");
        Ok(())
    }

    // Values.

    /// Checks that an object on the stack is gone where its constructor
    /// runs again, as it has one place in the frame.
    fn constructs_once(&self, state: &State, stmt: &Stmt, value: &Value) -> Result<(), Wrong> {
        let Value::Construct {
            alloc: Alloc::Stack,
            ..
        } = value
        else {
            return Ok(());
        };
        let site = std::ptr::from_ref(stmt) as usize;
        match (state.objects.iter()).find(|(_, o)| o.stack.contains(&site)) {
            Some((id, _)) => Err(format!(
                "{} is still in the place of the frame this is built in",
                state.name(*id).map_or("a value".to_string(), name)
            )),
            None => Ok(()),
        }
    }

    /// Checks what a value needs, and does what it does; `v` is the
    /// variable it sets, and `list` what a panic in it releases.
    fn value(
        &mut self,
        state: &mut State,
        v: VarId,
        value: &'a Value,
        stmt: &'a Stmt,
        list: &[VarId],
    ) -> Result<Gives, Wrong> {
        let new = |check: &Self| {
            if check.is_obj(v) {
                Gives::New(Object::owned())
            } else {
                Gives::Number
            }
        };
        let is_int = |v: &VarId| matches!(self.ty(*v), Ty::Int { .. });
        Ok(match value {
            Value::Const(Const::Bool(value)) => Gives::Bool(*value),
            Value::Const(_) | Value::Global(_) if self.is_obj(v) => Gives::New(Object::immortal()),
            Value::NoReuse => Gives::New(Object {
                token: true,
                ..Object::immortal()
            }),
            Value::Const(_) | Value::Global(_) | Value::CoverCounters | Value::Table(_) => {
                Gives::Number
            }
            Value::FuncAddr(id) => {
                let code = &self.cx.program.functions[id.0 as usize];
                if !code.borrowed.is_empty() {
                    return Err(format!(
                        "{} borrows a parameter, and is called through its address",
                        code.name
                    ));
                }
                Gives::Number
            }
            Value::Call(callee, args) | Value::Borrow(callee, args) => {
                let code = &self.cx.program.functions[callee.0 as usize];
                let types = |vars: &[VarId], tys: &[Ty]| {
                    vars.iter().map(|v| tys[v.0 as usize]).collect::<Vec<_>>()
                };
                if types(args, &self.function.vars) != types(&code.params, &code.vars)
                    || self.ty(v) != code.ret
                {
                    return Err(format!("{} has other types", code.name));
                }
                let taken: Vec<bool> = (0..args.len()).map(|i| self.cx.takes(*callee, i)).collect();
                let given = self.boxes_in(state, args);
                let kept: Vec<bool> = (0..args.len())
                    .map(|i| self.cx.keeps.contains(&(*callee, i)))
                    .collect();
                self.arguments(state, args, &taken, &kept, false)?;
                self.other_code(state, &given)?;
                if code.conv == Conv::Hex {
                    self.on_panic(state, list, "a panic")?;
                }
                self.borrowed(state, args, &taken, &kept)?;
                new(self)
            }
            Value::CallClosure(closure, args) => {
                let all: Vec<VarId> = std::iter::once(closure).chain(args).copied().collect();
                let given = self.boxes_in(state, &all);
                let every = vec![true; all.len()];
                self.arguments(state, &all, &every, &every, false)?;
                self.other_code(state, &given)?;
                self.on_panic(state, list, "a panic")?;
                new(self)
            }
            Value::Runtime(symbol, args) => self.runtime(state, v, symbol, args)?,
            Value::Construct {
                tag,
                fields,
                drop,
                alloc,
            } => {
                let tys: Vec<Ty> = (fields.iter().map(|f| self.ty(*f)))
                    .filter(|ty| *ty != Ty::Unit)
                    .collect();
                let holds = self.boxes_in(state, fields);
                for field in fields {
                    self.consume(state, *field, "taken over here")?;
                }
                match drop {
                    Some(drop) => {
                        drops(&self.cx.program.functions[drop.0 as usize], Some(&tys))?;
                    }
                    None if tys.contains(&Ty::Obj) => {
                        return Err(format!("{} never releases what it holds", name(v)));
                    }
                    None => {}
                }
                if let Alloc::Reuse(token) = alloc {
                    self.build_in(state, *token, &tys)?;
                }
                if fields.is_empty() {
                    return Ok(Gives::New(Object {
                        tag: Tags::one(i128::from(*tag)),
                        layouts: Some(vec![(Tags::one(i128::from(*tag)), Vec::new())]),
                        ..Object::immortal()
                    }));
                }
                let site = std::ptr::from_ref(stmt) as usize;
                Gives::New(Object {
                    tag: Tags::one(i128::from(*tag)),
                    unique: Unique::Object,
                    layouts: Some(vec![(Tags::one(i128::from(*tag)), tys)]),
                    stack: (*alloc == Alloc::Stack)
                        .then_some(site)
                        .into_iter()
                        .collect(),
                    holds,
                    ..Object::owned()
                })
            }
            Value::Reset(_) => return Err("a `reset` is still there".to_string()),
            Value::Emptied(x, tys) => {
                self.empty(state, *x, tys)?;
                Gives::New(Object {
                    token: true,
                    layouts: Some(vec![(Tags::any(), tys.clone())]),
                    ..Object::owned()
                })
            }
            Value::Tag(x) | Value::Bare(x, _) | Value::Length(x) => {
                let id = self.object(state, *x)?;
                self.filled(&state.objects[&id], *x)?;
                match (value, state.objects[&id].tag.few()) {
                    (Value::Tag(_), Some(tags)) => Gives::Known(tags.clone()),
                    _ => Gives::Number,
                }
            }
            Value::Arith(op, a, b, _) => {
                self.read(state, *a)?;
                self.read(state, *b)?;
                if is_int(a) && !op.total() {
                    self.on_panic(state, list, "a panic")?;
                }
                Gives::Number
            }
            Value::Neg(a, _) => {
                self.read(state, *a)?;
                if is_int(a) {
                    self.on_panic(state, list, "a panic")?;
                }
                Gives::Number
            }
            Value::Compare(op, a, b) => {
                self.read(state, *a)?;
                self.read(state, *b)?;
                let few = |v: &VarId| {
                    let constant = || self.constants.get(v).map(|n| BTreeSet::from([*n]));
                    state.numbers.get(v).cloned().or_else(constant)
                };
                match (op, few(a), few(b)) {
                    (CmpOp::Eq, Some(a), Some(b)) if a.is_disjoint(&b) => Gives::Bool(false),
                    (CmpOp::Eq, Some(a), Some(b)) if a == b && a.len() == 1 => Gives::Bool(true),
                    _ => Gives::Number,
                }
            }
            Value::Not(a) | Value::IntToFloat(a) | Value::IntToInt(a) => {
                self.read(state, *a)?;
                Gives::Number
            }
            Value::Field(x, slot) => self.place(state, v, *x, At::Slot(*slot), true)?,
            Value::Unbox(x) => self.place(state, v, *x, At::Slot(0), true)?,
            Value::Peek(x, slot) => self.place(state, v, *x, At::Slot(*slot), false)?,
            Value::Element(x, i) | Value::PeekElement(x, i) => {
                let at = At::Element(self.index(state, *i)?);
                let counted = matches!(value, Value::Element(..));
                self.place(state, v, *x, at, counted)?
            }
            Value::Part(call, index) => {
                if self.is_obj(v) && !state.parts.remove(&(*call, *index)) {
                    return Err(format!(
                        "the result {index} of {} is read twice or never given",
                        name(*call)
                    ));
                }
                new(self)
            }
        })
    }

    /// Gives the arguments in `taken` away, for good those in `kept`. The others must be whole, but
    /// where the function called reads nothing in them (`asks_where`).
    fn arguments(
        &mut self,
        state: &mut State,
        args: &[VarId],
        taken: &[bool],
        kept: &[bool],
        asks_where: bool,
    ) -> Result<(), Wrong> {
        for (v, taken) in args.iter().zip(taken) {
            self.read(state, *v)?;
            if !taken && self.is_obj(*v) {
                let object = &state.objects[&state.names[v]];
                if object.has_hole() && !asks_where {
                    return Err(format!("{} is lent with a place empty", name(*v)));
                }
                self.filled(object, *v)?;
            }
        }
        for (i, v) in args.iter().enumerate().filter(|(i, _)| taken[*i]) {
            let what = "taken over by the call";
            if kept[i] {
                self.consume(state, *v, what)?;
            } else {
                self.hand_over(state, *v, what)?;
            }
        }
        Ok(())
    }

    /// The arguments not in `taken` are used until the call returns, and
    /// those in `kept` may be held by something else after.
    fn borrowed(
        &mut self,
        state: &mut State,
        args: &[VarId],
        taken: &[bool],
        kept: &[bool],
    ) -> Result<(), Wrong> {
        for (i, v) in args.iter().enumerate().filter(|(i, _)| !taken[*i]) {
            self.read(state, *v)?;
            if self.is_obj(*v) && kept[i] {
                let id = state.names[v];
                if state.on_stack(id) {
                    return Err(format!(
                        "{} is on the stack, and may be kept after the call",
                        name(*v)
                    ));
                }
                not_unique(state, id);
            }
        }
        Ok(())
    }

    /// Builds in the memory of `token`, fields stored as `tys`.
    fn build_in(&mut self, state: &mut State, token: VarId, tys: &[Ty]) -> Result<(), Wrong> {
        let id = self.named(state, token)?;
        let object = &state.objects[&id];
        if !object.token {
            return Err(format!("{} is built over, and is an object", name(token)));
        }
        let size = |tys: &[Ty]| -> usize {
            tys.iter()
                .map(|ty| match ty {
                    Ty::Int { bits: 128, .. } => 2,
                    _ => 1,
                })
                .sum()
        };
        if object.stored().any(|held| size(held) != size(tys)) {
            return Err(format!("{} is of another size", name(token)));
        }
        self.take(state, token, "built in here")
    }

    /// Reads the place `at` of `x` into `v`, with a reference if `counted`.
    fn place(
        &mut self,
        state: &mut State,
        v: VarId,
        x: VarId,
        at: At,
        counted: bool,
    ) -> Result<Gives, Wrong> {
        let id = self.object(state, x)?;
        let object = &state.objects[&id];
        if object.is_hole(at) {
            return Err(format!("{} is read where nothing is", name(x)));
        }
        self.filled(object, x)?;
        if let At::Slot(slot) = at {
            let ty = self.ty(v);
            if ty != Ty::Unit && object.stored().any(|tys| ty_at(tys, slot) != Some(ty)) {
                return Err(format!("{} {OTHER_TYPE}", name(v)));
            }
        }
        if !self.is_obj(v) {
            return Ok(Gives::Number);
        }
        if object.immortal && !object.boxed {
            return Ok(Gives::New(Object::immortal()));
        }
        if let Some(read) = Self::read_from(state, id, at) {
            return Ok(Gives::Named(read, counted));
        }
        let origin = Origin {
            from: id,
            at,
            deep: false,
        };
        let holds = object.holds.clone();
        Ok(Gives::New(Object {
            own: u32::from(counted),
            holds,
            ..Object::lent(BTreeSet::from([origin]))
        }))
    }

    /// A call of a function of the runtime, which never unwinds: one that
    /// panics records it, for the `unwind` after.
    fn runtime(
        &mut self,
        state: &mut State,
        v: VarId,
        symbol: &'static str,
        args: &[VarId],
    ) -> Result<Gives, Wrong> {
        let taken: Vec<bool> = (0..args.len())
            .map(|i| {
                TAKES_OVER.contains(&symbol)
                    || (i == 0 && TAKES_OVER_FIRST.contains(&symbol))
                    || (i + 1 == args.len() && TAKES_OVER_LAST.contains(&symbol))
            })
            .collect();
        if symbol == "hex_immortal" {
            let id = self.object(state, args[0])?;
            let object = state.objects.get_mut(&id).expect("alive");
            if object.own != 1 && !object.immortal {
                return Err(format!("{} is not the function's", name(args[0])));
            }
            *object = Object {
                boxed: object.boxed,
                ..Object::immortal()
            };
            return Ok(Gives::Number);
        }
        // What has no fields is no object in memory, with no count to look
        // at, and the backends do not ask first.
        if symbol == "hex_is_unique" {
            let id = self.object(state, args[0])?;
            let object = &state.objects[&id];
            if object.stored().any(|tys| tys.is_empty()) {
                return Err(format!("{} may be without fields", name(args[0])));
            }
        }
        // It asks the box only whether it is in an arena.
        let asks_where = symbol == "hex_arena_keep";
        let given = self.boxes_in(state, args);
        let kept = vec![may_keep(symbol); args.len()];
        self.arguments(state, args, &taken, &kept, asks_where)?;
        if may_run_code(symbol) {
            self.other_code(state, &given)?;
        }
        if CHANGES.contains(&symbol) {
            let id = self.in_place(state, args[0], Unique::Buffer)?;
            let at = match symbol {
                "hex_array_unshift_slot" | "hex_array_remove" => Some(At::Element(Index::Unknown)),
                // What the others change or add, no object was read from.
                _ => None,
            };
            self.changed(state, args[0], id, at);
            state.objects.get_mut(&id).expect("alive").unfilled = None;
            for v in args {
                self.read(state, *v)?;
            }
        } else {
            self.borrowed(state, args, &taken, &kept)?;
        }
        if !self.is_obj(v) {
            return Ok(Gives::Number);
        }
        let mut object = Object::owned();
        if MAKES_NEW.contains(&symbol) {
            object.unique = Unique::Buffer;
        }
        if symbol == "hex_array_new" {
            if let Some(len) = self.constants.get(&args[0]) {
                object.unfilled = Some((*len, BTreeSet::new()));
            } else {
                object.unfilled = Some((i128::MAX, BTreeSet::new()));
            }
        }
        Ok(Gives::New(object))
    }

    /// What the variable a runtime function set says of its arguments.
    fn after_runtime(&mut self, state: &mut State, v: VarId, symbol: &str, args: &[VarId]) {
        let Some(id) = args.first().and_then(|x| state.names.get(x)).copied() else {
            return;
        };
        if let Some((_, unique)) = TESTS.iter().find(|(test, _)| *test == symbol) {
            let object = &state.objects[&id];
            if object.own > 1 || object.immortal || (object.own == 1 && object.lent.is_some()) {
                // Another reference is the function's as well, or is in the
                // place it is lent from. So the branch for a unique object
                // never runs, and is not followed.
                state.bools.insert(v, false);
            } else if object.own == 1 {
                state.facts.insert((v, id, *unique));
            }
        }
        if MAKES_ROOM.contains(&symbol) {
            let object = state.objects.get_mut(&id).expect("alive");
            (object.holes).insert(At::Element(Index::Var(v)), Hole::New);
        }
    }

    // Paths that meet.

    /// What holds on both `a` and `b`, which must own the same, where they
    /// meet.
    fn merge(&mut self, a: &State, b: &State, at: (&Stmt, Meet)) -> Result<State, Wrong> {
        if a.parts != b.parts {
            self.parts_read(a)?;
            self.parts_read(b)?;
        }
        // Each object after is one of `a` and one of `b` at once, and has
        // the number of its first name: so what holds at the start of a
        // loop can be compared.
        // A name that nothing reads any more, or not before it is set
        // again, says nothing of which of two objects has a reference. That
        // of a box stays: what is read from the box is alive only until a
        // closure sets it.
        let mut pairs: BTreeMap<(Id, Id), Id> = BTreeMap::new();
        // How many names of each give up a reference after.
        let mut wanted: BTreeMap<(Id, Id), u32> = BTreeMap::new();
        let mut names = BTreeMap::new();
        for (v, ia) in &a.names {
            let Some(ib) = b.names.get(v) else {
                continue;
            };
            let boxed = a.objects[ia].boxed || b.objects[ib].boxed;
            if boxed || self.live.read(at.0, at.1, *v) {
                let id = *pairs.entry((*ia, *ib)).or_insert(v.0);
                names.insert(*v, id);
                let gives_up = self.live.gives_up(at.0, at.1, *v);
                *wanted.entry((*ia, *ib)).or_default() += u32::from(gives_up);
            }
        }
        let owns = |state: &State| -> BTreeMap<Id, u32> {
            let owned = state.objects.iter().filter(|(_, o)| o.own > 0);
            owned.map(|(id, o)| (*id, o.own)).collect()
        };
        let (mut left_a, mut left_b) = (owns(a), owns(b));
        let mut given: BTreeMap<(Id, Id), u32> = pairs.keys().map(|pair| (*pair, 0)).collect();
        // Each reference of a path goes to one object after, which on that
        // path is the object it is of; one left over is an error. So all
        // ways to share them out are true of both paths, and this only
        // chooses what can be shown from here on. First to each object what
        // its names give up later, then the others: with `z = x; x = y;
        // y = z` in a loop, `x` and `y` have a reference each, and one of
        // the two objects may have a third name that has none, as a
        // borrowed parameter.
        for all in [false, true] {
            for (ia, ib) in pairs.keys() {
                let most = if all { u32::MAX } else { wanted[&(*ia, *ib)] };
                let (oa, ob) = (&a.objects[ia], &b.objects[ib]);
                let has = |left: &BTreeMap<Id, u32>, id: &Id| left.get(id).copied().unwrap_or(0);
                let (na, nb) = (has(&left_a, ia), has(&left_b, ib));
                let n = match (oa.immortal, ob.immortal) {
                    (true, true) => 0,
                    // Counting an immortal object does nothing, so it can
                    // have the references the other path has.
                    (true, false) => nb,
                    (false, true) => na,
                    (false, false) => na.min(nb),
                }
                .min(most);
                for (left, id, has) in [(&mut left_a, ia, na), (&mut left_b, ib, nb)] {
                    if has > n {
                        left.insert(*id, has - n);
                    } else {
                        left.remove(id);
                    }
                }
                *given.entry((*ia, *ib)).or_default() += n;
            }
        }
        // One that came first may have what only another can have: `x = y`
        // in a loop over `x` leaves `x` with the name of both objects.
        for (first, x) in (left_a
            .iter()
            .flat_map(|(id, n)| vec![(true, *id); *n as usize]))
        .chain(
            left_b
                .iter()
                .flat_map(|(id, n)| vec![(false, *id); *n as usize]),
        )
        .collect::<Vec<_>>()
        {
            let (this, other) = if first { (a, b) } else { (b, a) };
            let (mine, theirs) = if first {
                (&mut left_a, &mut left_b)
            } else {
                (&mut left_b, &mut left_a)
            };
            if mine.contains_key(&x)
                && place(
                    x,
                    first,
                    (this, other),
                    &mut given,
                    theirs,
                    &mut BTreeSet::new(),
                )
            {
                take(mine, x);
            }
        }
        let mut own: BTreeMap<Id, u32> = BTreeMap::new();
        for (pair, id) in &pairs {
            *own.entry(*id).or_default() += given[pair];
        }
        for (state, left) in [(a, &left_a), (b, &left_b)] {
            if let Some(id) = left.keys().next() {
                return Err(format!(
                    "{} is owned on one of the paths that meet here, and not on the other",
                    state.name(*id).map_or("a value".to_string(), name)
                ));
            }
        }
        // Where an object of one path is found after.
        let after = |first: bool, id: Id| -> Option<Id> {
            let of = |(ia, ib): &(Id, Id)| if first { *ia == id } else { *ib == id };
            let found = || pairs.iter().filter(|(pair, _)| of(pair)).map(|(_, id)| *id);
            found().find(|id| own[id] > 0).or_else(|| found().next())
        };
        let mut objects = BTreeMap::new();
        let mut tags = BTreeSet::new();
        for ((ia, ib), id) in &pairs {
            let (oa, ob) = (&a.objects[ia], &b.objects[ib]);
            // Lent from one place of one object on both paths: that object
            // is where it is lent from after, too, if it is alive there by
            // itself. Another name of it may have a reference, and giving
            // that up ends nothing here.
            let mut same: Vec<((Id, Id), Id)> = Vec::new();
            for x in oa.lent.iter().flatten() {
                for y in ob.lent.iter().flatten().filter(|y| y.at == x.at) {
                    let Some(id) = pairs.get(&(x.from, y.from)) else {
                        continue;
                    };
                    let is_lent = |state: &State, id: &Id| {
                        (state.objects.get(id)).is_some_and(|o| o.lent.is_some())
                    };
                    if own[id] > 0 || (is_lent(a, &x.from) && is_lent(b, &y.from)) {
                        same.push(((x.from, y.from), *id));
                    }
                }
            }
            let after_here = |first: bool, id: Id| {
                let of =
                    |((ia, ib), _): &&((Id, Id), Id)| if first { *ia == id } else { *ib == id };
                (same.iter().find(of).map(|(_, id)| *id)).or_else(|| after(first, id))
            };
            let direct = |first: bool, state: &State, object: &Object| {
                origins(state, object.lent.as_ref()?, &|id| after_here(first, id), 0)
            };
            let (from_a, from_b) = (direct(true, a, oa), direct(false, b, ob));
            // What only one path says it is lent from may be another object
            // on the other: that of a `v` which the loop sets, and of which
            // this was read before. If that object was itself read from
            // somewhere, it is alive while that is, and does not change, as
            // two hold it: so this is lent from there.
            let both: BTreeSet<Id> = {
                let from = |lent: &Option<BTreeSet<Origin>>| -> BTreeSet<Id> {
                    lent.iter().flatten().map(|o| o.from).collect()
                };
                &from(&from_a) & &from(&from_b)
            };
            let lent = |first: bool, state: &State, of: Id, object: &Object, direct| {
                if let Some(lent) = &object.lent {
                    let up = |id: Id| {
                        let held =
                            (state.objects.get(&id)).is_some_and(|o| o.lent.is_some() && !o.boxed);
                        after_here(first, id).filter(|id| !held || both.contains(id))
                    };
                    return origins(state, lent, &up, 0).or(direct);
                }
                // Another object after has the reference: this one is alive
                // while that is.
                let holder = after(first, of)?;
                (holder != *id && own[&holder] > 0).then(|| {
                    BTreeSet::from([Origin {
                        from: holder,
                        at: At::Whole,
                        deep: false,
                    }])
                })
            };
            let lent = match (
                lent(true, a, *ia, oa, from_a),
                lent(false, b, *ib, ob, from_b),
            ) {
                (Some(mut from_a), Some(from_b)) => {
                    from_a.extend(from_b);
                    Some(from_a)
                }
                _ => None,
            };
            let mut holes = BTreeMap::new();
            for (at, hole) in oa.holes.iter().chain(&ob.holes) {
                match (oa.holes.get(at), ob.holes.get(at)) {
                    (Some(x), Some(y)) if x == y => {
                        holes.insert(*at, *x);
                    }
                    // Taken as full: an object stored there is an error,
                    // as what one of the paths left there would be lost.
                    _ if *hole != Hole::Released => {}
                    _ => {
                        return Err(format!(
                            "{} has a place empty on one of the paths that meet here",
                            name(VarId(*id))
                        ));
                    }
                }
            }
            let alone = |first: bool, of: Id| {
                let same = |(ia, ib): &&(Id, Id)| if first { *ia == of } else { *ib == of };
                pairs.keys().filter(same).count() == 1
            };
            // A second name on one of the paths is another object after. It
            // is lent from this one if this one has all the references, and
            // so ends when this one changes.
            let has_all = own[id] > 0
                && [oa, ob]
                    .iter()
                    .all(|o| o.own == own[id] && o.lent.is_none());
            let unique = if has_all || (alone(true, *ia) && alone(false, *ib)) {
                oa.unique.min(ob.unique)
            } else {
                Unique::No
            };
            if oa.token != ob.token {
                return Err(format!(
                    "{} is an object on one of the paths that meet here, and memory on the other",
                    name(VarId(*id))
                ));
            }
            let layouts = match (&oa.layouts, &ob.layouts) {
                // Each is of its own size, and none is of any other.
                (Some(x), Some(y)) if oa.token => {
                    let more = y.iter().filter(|y| !x.contains(y));
                    Some(x.iter().chain(more).cloned().collect())
                }
                (Some(x), Some(y)) => both_layouts(x, y),
                // A token without memory is of any size.
                (Some(x), None) | (None, Some(x)) if oa.token => Some(x.clone()),
                _ => None,
            };
            let tag = oa.tag.or(&ob.tag);
            // What says the constructor on both paths does after.
            let says = |state: &State, v: VarId, of: Id| {
                state.tags.contains(&(v, of))
                    || (state.numbers.get(&v).zip(state.objects[&of].tag.few()))
                        .is_some_and(|(n, tag)| n.len() == 1 && n == tag)
            };
            let mut of: BTreeSet<VarId> = (a.tags.iter().filter(|(_, i)| i == ia))
                .chain(b.tags.iter().filter(|(_, i)| i == ib))
                .map(|(v, _)| *v)
                .collect();
            if oa.tag != ob.tag && oa.tag.few().is_some() && ob.tag.few().is_some() {
                of.extend(a.numbers.keys().filter(|v| says(a, **v, *ia)));
            }
            let of = of
                .into_iter()
                .filter(|v| says(a, *v, *ia) && says(b, *v, *ib));
            tags.extend(of.map(|v| (v, *id)));
            let (stack, only_if) = on_stack(a, *ia, b, *ib);
            objects.insert(
                *id,
                Object {
                    tag,
                    own: own[id],
                    lent,
                    immortal: oa.immortal && ob.immortal,
                    unique,
                    boxed: oa.boxed || ob.boxed,
                    token: oa.token,
                    layouts,
                    stack,
                    only_if,
                    holds: (oa.holds.iter().filter_map(|id| after(true, *id)))
                        .chain(ob.holds.iter().filter_map(|id| after(false, *id)))
                        .collect(),
                    holes,
                    unfilled: if oa.unfilled == ob.unfilled {
                        oa.unfilled.clone()
                    } else {
                        None
                    },
                },
            );
        }
        let mut facts = BTreeSet::new();
        let known = (a.facts.iter().chain(&b.facts)).map(|(flag, ..)| *flag);
        let flags: BTreeSet<VarId> = known.chain(self.flags.iter().copied()).collect();
        for flag in flags {
            if !a.is_set(flag) || !b.is_set(flag) {
                continue;
            }
            for ((ia, ib), id) in &pairs {
                for unique in [Unique::Buffer, Unique::Object] {
                    if a.when(flag, *ia, unique) && b.when(flag, *ib, unique) {
                        facts.insert((flag, *id, unique));
                        break;
                    }
                }
            }
        }
        let mut state = State {
            names,
            objects,
            bools: (a.bools.iter())
                .filter(|(v, value)| b.bools.get(v) == Some(value))
                .map(|(v, value)| (*v, *value))
                .collect(),
            numbers: (a.numbers.iter())
                .filter_map(|(v, few)| Some((*v, few | b.numbers.get(v)?)))
                .filter(|(_, few)| few.len() <= FEW)
                .collect(),
            tests: (a.tests.iter())
                .filter(|(v, test)| b.tests.get(v) == Some(test))
                .map(|(v, test)| (*v, *test))
                .collect(),
            tags,
            facts,
            parts: a.parts.clone(),
            set: a.set.iter().zip(&b.set).map(|(x, y)| x & y).collect(),
            next: self.function.vars.len() as Id,
        };
        let dead: Vec<Id> = (state.objects.iter())
            .filter(|(_, o)| o.own == 0 && o.lent.is_none())
            .map(|(id, _)| *id)
            .collect();
        for id in dead {
            self.gone(&mut state, id, "one of the paths before holds it no more");
        }
        Ok(state)
    }
}

/// The [`Object::stack`] and [`Object::only_if`] of the object that is `ia`
/// on one of the paths that meet, and `ib` on the other: which numbers a
/// variable is where it is on the stack, if it is none of them where it is
/// not.
fn on_stack(a: &State, ia: Id, b: &State, ib: Id) -> (BTreeSet<usize>, BTreeMap<VarId, Numbers>) {
    let (oa, ob) = (&a.objects[&ia], &b.objects[&ib]);
    let (in_a, in_b) = (a.on_stack(ia), b.on_stack(ib));
    let places = |on: bool, o: &Object| if on { o.stack.clone() } else { BTreeSet::new() };
    let stack = &places(in_a, oa) | &places(in_b, ob);
    let always = |on: bool, o: &Object| on && o.only_if.is_empty();
    if stack.is_empty() || (always(in_a, oa) && always(in_b, ob)) {
        return (stack, BTreeMap::new());
    }
    let few = |state: &State, on: bool, o: &Object, v: &VarId| match on {
        false => Some(Numbers::new()),
        true => o.only_if.get(v).or(state.numbers.get(v)).cloned(),
    };
    let only_if = (a.numbers.iter())
        .filter_map(|(v, numbers)| {
            let all = numbers | b.numbers.get(v)?;
            let few = &few(a, in_a, oa, v)? | &few(b, in_b, ob, v)?;
            (few.len() < all.len()).then_some((*v, few))
        })
        .collect();
    (stack, only_if)
}

/// `lent` with the numbers objects have after paths meet: one with no name
/// after stands for what it was lent from itself. `None` when what it was
/// lent from is gone.
fn origins(
    state: &State,
    lent: &BTreeSet<Origin>,
    after: &impl Fn(Id) -> Option<Id>,
    depth: u32,
) -> Option<BTreeSet<Origin>> {
    let mut out = BTreeSet::new();
    for origin in lent {
        if let Some(from) = after(origin.from) {
            out.insert(Origin { from, ..*origin });
            continue;
        }
        let from = state.objects.get(&origin.from)?;
        if from.boxed || depth > 64 {
            return None;
        }
        let up = origins(state, from.lent.as_ref()?, after, depth + 1)?;
        out.extend(up.into_iter().map(|o| Origin { deep: true, ..o }));
    }
    Some(out)
}

/// Something else may hold the object `id` from now on.
fn not_unique(state: &mut State, id: Id) {
    if let Some(object) = state.objects.get_mut(&id) {
        object.unique = Unique::No;
    }
    state.facts.retain(|(_, i, _)| *i != id);
}

fn name(v: VarId) -> String {
    format!("v{}", v.0)
}

fn show(vars: &[VarId]) -> String {
    if vars.is_empty() {
        return "nothing".to_string();
    }
    let names: Vec<String> = vars.iter().map(|v| name(*v)).collect();
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::StrId;

    /// Each function of the runtime the compiler may call: its name and its
    /// parameters as they are written.
    fn runtime_functions() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for (at, _) in text.match_indices("fn hex_") {
                        let rest = &text[at + 3..];
                        let name = rest.split(['(', '<']).next().unwrap();
                        let Some(end) = rest.find('{') else { continue };
                        let head = &rest[name.len()..end];
                        let params = head.rsplit_once("->").map_or(head, |(params, _)| params);
                        out.push((name.to_string(), params.to_string()));
                    }
                }
            }
        }
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../hex-runtime/src");
        let mut out = Vec::new();
        walk(std::path::Path::new(root), &mut out);
        assert!(out.len() > 300, "{}", out.len());
        out
    }

    #[test]
    fn what_changes_its_argument_is_in_the_list_of_what_does() {
        // Such a function takes a pointer or a slice it may write by. The
        // others that do are no change of a value the program sees:
        let explained = [
            // counting itself, and moving to the heap or off it,
            "hex_inc",
            "hex_dec",
            "hex_release",
            "hex_share",
            "hex_immortal",
            "hex_free",
            "hex_promote_field",
            "hex_arena_",
            "hex_drop_",
            // `Channel` and `Shared`, which change for all who hold them,
            "hex_channel_",
            "hex_shared_",
            // what takes its argument over, and finds out for itself
            // whether others hold it,
            "hex_task_",
            "hex_once_put",
            "hex_string_append",
            "hex_string_reserve",
            // and the buffer a value is written to as text, no object.
            "hex_buf_",
        ];
        let mut found: Vec<String> = (runtime_functions().into_iter())
            .filter(|(_, params)| params.contains("*mut Header") || params.contains("&mut "))
            .map(|(name, _)| name)
            .filter(|name| !explained.iter().any(|start| name.starts_with(start)))
            .collect();
        found.sort();
        let mut listed = CHANGES.to_vec();
        listed.sort_unstable();
        assert_eq!(found, listed);
    }

    const V: fn(u32) -> VarId = VarId;
    const O: Ty = Ty::Obj;
    const U: Ty = Ty::Unit;
    const I: Ty = Ty::Int {
        bits: 64,
        signed: true,
    };

    /// `v = value`.
    fn set(v: u32, value: Value) -> Stmt {
        Stmt::Let(V(v), value)
    }

    fn log(v: u32) -> Value {
        Value::Runtime("hex_console_log_string", vec![V(v)])
    }

    fn call(f: u32, args: &[u32]) -> Value {
        Value::Call(FuncId(f), args.iter().map(|v| V(*v)).collect())
    }

    fn run(closure: u32) -> Value {
        Value::CallClosure(V(closure), Vec::new())
    }

    fn list(vars: &[u32]) -> Stmt {
        Stmt::OnPanic(vars.iter().map(|v| V(*v)).collect())
    }

    /// What [`recount`] says of a function whose first variables are its
    /// `params`, of them `borrowed`, and the others `vars`, and which ends
    /// giving back `()`, its last variable. It may call `look`, function 1,
    /// which borrows its parameter, and `keep`, function 2, which owns it
    /// and only releases it.
    fn said(params: &[Ty], borrowed: &[u32], vars: &[Ty], mut body: Vec<Stmt>) -> String {
        let function = |name: &str, params: &[Ty], borrowed: &[u32], vars: &[Ty], body| {
            let is_owned = |v: &VarId| params[v.0 as usize] == O && !borrowed.contains(&v.0);
            let all: Vec<VarId> = (0..params.len() as u32).map(VarId).collect();
            Function {
                name: name.to_string(),
                export: None,
                conv: Conv::Hex,
                params: all.clone(),
                ret: U,
                vars: [params, vars].concat(),
                body,
                entry_cleanup: all.into_iter().filter(is_owned).collect(),
                borrowed: borrowed.iter().map(|v| V(*v)).collect(),
                // The tests have the box, if any, in the first variable.
                boxes: Vec::new(),
                parts: Vec::new(),
            }
        };
        let unit = (params.len() + vars.len()) as u32;
        body.push(set(unit, Value::Const(Const::Unit)));
        body.push(Stmt::Return(V(unit)));
        let mut main = function("f", params, borrowed, &[vars, &[U]].concat(), body);
        if format!("{:?}", main.body).contains("Unbox") {
            main.boxes.push(V(0));
        }
        let reads = vec![set(1, log(0)), Stmt::Return(V(1))];
        let takes = vec![
            Stmt::Dec(V(0)),
            set(1, Value::Const(Const::Unit)),
            Stmt::Return(V(1)),
        ];
        // Releases, shares or promotes the one field of an object.
        let mode = |given: i128| Value::Compare(CmpOp::Eq, V(1), V(2 + given as u32));
        let shared = |symbol, to: u32| {
            vec![
                set(6, Value::Peek(V(0), 0)),
                set(to, Value::Runtime(symbol, vec![V(6)])),
            ]
        };
        let drop_one = Function {
            conv: Conv::C,
            ..function(
                "drop(obj)",
                &[O, I],
                &[0],
                &[I, I, Ty::Bool, Ty::Bool, O, U, O],
                vec![
                    set(2, Value::Const(Const::Int(0))),
                    set(3, Value::Const(Const::Int(1))),
                    set(4, mode(0)),
                    set(5, mode(1)),
                    Stmt::If {
                        cond: V(4),
                        then: vec![Stmt::DecField(V(0), 0)],
                        else_: vec![Stmt::If {
                            cond: V(5),
                            then: shared("hex_share", 7),
                            else_: [
                                shared("hex_promote_field", 8),
                                vec![Stmt::Store(V(0), 0, V(8))],
                            ]
                            .concat(),
                        }],
                    },
                    set(7, Value::Const(Const::Unit)),
                    Stmt::Return(V(7)),
                ],
            )
        };
        let program = Program {
            strings: vec![b"s".to_vec()],
            uncounted: HashSet::from([FuncId(3)]),
            functions: vec![
                main,
                function("look", &[O], &[0], &[U], reads),
                function("keep", &[O], &[], &[U], takes),
                drop_one,
            ],
            ..Program::default()
        };
        let found = recount(&program);
        assert!(found.len() <= 1, "{found:#?}");
        found.first().map_or("fine".to_string(), |p| {
            assert_eq!(p.function, "f");
            format!("{}: {}", p.at, p.message)
        })
    }

    // The mistakes made in counting so far, each in its smallest form, and
    // beside it what was done instead.

    #[test]
    fn what_a_box_holds_is_not_used_after_a_closure_ran() {
        // Fixed by "A loop over a captured variable goes on when a closure
        // changes it" and "What a closure may change is held while a call
        // reads it".
        let lent = |middle: Vec<Stmt>| {
            let mut body = vec![set(2, Value::Peek(V(0), 0)), set(6, Value::Unbox(V(0)))];
            body.push(Stmt::Dec(V(6)));
            body.extend(middle);
            said(&[O, O], &[0, 1], &[O, U, U, U, O], body)
        };
        let ran = vec![Stmt::Inc(V(1)), list(&[]), set(3, run(1)), set(4, log(2))];
        insta::assert_snapshot!(lent(ran), @"v4: unit = runtime hex_console_log_string(v2): v2 is used after its object may be gone: a closure may have changed the variable it was read from, at `v3: unit = call closure v1()`");
        // Nothing runs in between.
        insta::assert_snapshot!(lent(vec![set(4, log(2))]), @"fine");
        // A call reads it until it returns.
        insta::assert_snapshot!(lent(vec![list(&[]), set(3, call(1, &[2]))]), @"v3: unit = call look(v2): v2 is used after its object may be gone: a closure may have changed the variable it was read from, at `v3: unit = call look(v2)`");
        // With a reference of its own.
        let held = vec![
            set(2, Value::Unbox(V(0))),
            Stmt::Inc(V(1)),
            list(&[2]),
            set(3, run(1)),
            list(&[2]),
            set(4, call(1, &[2])),
            Stmt::Dec(V(2)),
        ];
        insta::assert_snapshot!(said(&[O, O], &[0, 1], &[O, U, U], held), @"fine");
    }

    #[test]
    fn what_is_freed_is_stored_as_its_constructor_says() {
        // Fixed by "A variable set to another constructor in a branch is
        // released as what it is". `v2` holds a number as constructor 0, and
        // where `v0` is true a string as constructor 1.
        let free = |v: u32, unique: u32, fields: &[Ty]| {
            let mut then: Vec<Stmt> = (fields.contains(&O))
                .then(|| Stmt::DecField(V(v), 0))
                .into_iter()
                .collect();
            then.push(Stmt::Free(V(v), fields.to_vec()));
            vec![
                set(unique, Value::Runtime("hex_is_unique", vec![V(v)])),
                Stmt::If {
                    cond: V(unique),
                    then,
                    else_: vec![Stmt::Dec(V(v))],
                },
            ]
        };
        let build = |tag: u32, field: u32, drop: Option<FuncId>| Value::Construct {
            tag,
            fields: vec![V(field)],
            drop,
            alloc: Alloc::Heap,
        };
        let one_of_two = |then: Vec<Stmt>| {
            let mut body = vec![
                set(1, Value::Const(Const::Int(7))),
                set(2, build(0, 1, None)),
                Stmt::If {
                    cond: V(0),
                    then: vec![
                        Stmt::Dec(V(2)),
                        set(3, Value::Const(Const::Str(StrId(0)))),
                        set(2, build(1, 3, Some(FuncId(3)))),
                    ],
                    else_: Vec::new(),
                },
            ];
            body.extend(then);
            let vars = [I, O, O, Ty::Bool, I, I, Ty::Bool, Ty::Bool];
            said(&[Ty::Bool], &[], &vars, body)
        };
        insta::assert_snapshot!(one_of_two(free(2, 4, &[I])), @"free v2: v2 is stored in another way");
        insta::assert_snapshot!(one_of_two(free(2, 4, &[O])), @"dec v2.0: v2 holds no object there");
        // Its tag says which.
        let asked = |first: &[Ty], other: &[Ty]| {
            one_of_two(vec![
                set(5, Value::Tag(V(2))),
                set(6, Value::Const(Const::Int(0))),
                set(7, Value::Compare(CmpOp::Eq, V(5), V(6))),
                Stmt::If {
                    cond: V(7),
                    then: free(2, 4, first),
                    else_: free(2, 8, other),
                },
            ])
        };
        insta::assert_snapshot!(asked(&[I], &[O]), @"fine");
        insta::assert_snapshot!(asked(&[O], &[I]), @"dec v2.0: v2 holds no object there");
        // Of what comes from elsewhere, only the lowering can say.
        let given = |mut told: Vec<Stmt>| {
            told.extend(free(0, 1, &[I]));
            said(&[O], &[], &[Ty::Bool], told)
        };
        insta::assert_snapshot!(given(Vec::new()), @"free v0: nothing says how v0 is stored");
        insta::assert_snapshot!(given(vec![Stmt::Shape(V(0), None, vec![O])]), @"free v0: v0 is stored in another way");
        insta::assert_snapshot!(given(vec![Stmt::Shape(V(0), None, vec![I])]), @"fine");
        // A `switch` inside another on the same value: `v0` is not #0 any
        // more, and then not #1. The `then` of the inner one says `inner`,
        // and its last arm, which no value reaches, is of #0 again.
        let twice = |inner: u32| {
            let is = |tag: u32, at: u32| {
                vec![
                    set(at, Value::Tag(V(0))),
                    set(at + 1, Value::Const(Const::Int(i128::from(tag)))),
                    set(at + 2, Value::Compare(CmpOp::Eq, V(at), V(at + 1))),
                ]
            };
            let told = |tag: u32, fields: &[Ty], unique: u32| {
                let mut out = vec![Stmt::Shape(V(0), Some(tag), fields.to_vec())];
                out.extend(free(0, unique, fields));
                out
            };
            let mut second = vec![Stmt::Shape(V(0), Some(1), vec![O])];
            second.extend(is(1, 4));
            second.push(Stmt::If {
                cond: V(6),
                then: told(inner, if inner == 1 { &[O] } else { &[I] }, 7),
                else_: told(0, &[I], 8),
            });
            let mut body = is(0, 1);
            body.push(Stmt::If {
                cond: V(3),
                then: told(0, &[I], 9),
                else_: second,
            });
            let vars = [I, I, Ty::Bool, I, I, Ty::Bool, Ty::Bool, Ty::Bool, Ty::Bool];
            said(&[O], &[], &vars, body)
        };
        insta::assert_snapshot!(twice(1), @"fine");
        insta::assert_snapshot!(twice(0), @"shape v0 #0: i64: v0 is not built as #0 here");
        // Without fields it is no object in memory.
        let none = Value::Construct {
            tag: 2,
            fields: Vec::new(),
            drop: None,
            alloc: Alloc::Heap,
        };
        let body = vec![
            set(0, none),
            set(1, Value::Runtime("hex_is_unique", vec![V(0)])),
        ];
        insta::assert_snapshot!(said(&[], &[], &[O, Ty::Bool], body), @"v1: bool = runtime hex_is_unique(v0): v0 may be without fields");
    }

    #[test]
    fn an_empty_box_is_not_in_reach_of_a_closure() {
        // What the box `v0` held is out while the closure `v2` runs, which
        // captured the box, or `v4`, which did not.
        let body = |captured: Vec<Stmt>| {
            [
                vec![Stmt::Inc(V(0)), set(5, Value::Unbox(V(0))), Stmt::Dec(V(5))],
                captured,
                vec![
                    set(1, Value::Const(Const::Int(0))),
                    set(3, Value::Peek(V(0), 0)),
                    Stmt::Store(V(0), 0, V(1)),
                    list(&[0, 3]),
                    set(4, run(2)),
                    Stmt::Store(V(0), 0, V(3)),
                    Stmt::Dec(V(0)),
                ],
            ]
            .concat()
        };
        let holds = |v: u32| Value::Construct {
            tag: 0,
            fields: vec![V(v)],
            drop: Some(FuncId(3)),
            alloc: Alloc::Heap,
        };
        let vars = [I, O, O, U, O, O];
        let given = body(vec![set(2, holds(0))]);
        insta::assert_snapshot!(said(&[O], &[0], &vars, given), @"v4: unit = call closure v2(): v0 is a box with nothing in it while other code may read it");
        let other = vec![set(6, Value::Const(Const::Str(StrId(0)))), set(2, holds(6))];
        insta::assert_snapshot!(said(&[O], &[0], &vars, body(other)), @"fine");
    }

    #[test]
    fn a_parameter_set_again_gives_up_what_it_came_with() {
        // Fixed by "A `mut` parameter set once is not a copy of what it is
        // set to": `p = p.next`, and `p = p` counted as a copy.
        let next = |release: bool| {
            let mut body = vec![set(1, Value::Field(V(0), 0))];
            body.extend(release.then_some(Stmt::Dec(V(0))));
            body.extend([Stmt::Assign(V(0), V(1)), set(2, log(0)), Stmt::Dec(V(0))]);
            said(&[O], &[], &[O, U], body)
        };
        insta::assert_snapshot!(next(false), @"v0 = v1: v0 is set again, and what it held is never released");
        insta::assert_snapshot!(next(true), @"fine");
        let same = vec![Stmt::Inc(V(0)), Stmt::Assign(V(0), V(0)), Stmt::Dec(V(0))];
        insta::assert_snapshot!(said(&[O], &[], &[], same), @"return v1: v0 is never released");
    }

    #[test]
    fn a_part_taken_out_is_not_released_with_its_parent() {
        // Fixed by "a panic while a part of a place is out no longer
        // releases it twice": the hole has to hold what releasing skips.
        let change = |null: bool| {
            let mut body = vec![
                set(1, Value::Runtime("hex_is_unique", vec![V(0)])),
                Stmt::If {
                    cond: V(1),
                    then: Vec::new(),
                    else_: vec![Stmt::Dec(V(0)), Stmt::Unreachable],
                },
                set(2, Value::Field(V(0), 0)),
                Stmt::DecField(V(0), 0),
                set(3, Value::Const(Const::Int(0))),
            ];
            body.extend(null.then_some(Stmt::Store(V(0), 0, V(3))));
            body.extend([
                list(&[0, 2]),
                set(4, call(1, &[2])),
                Stmt::Store(V(0), 0, V(2)),
                Stmt::Dec(V(0)),
            ]);
            said(&[O], &[], &[Ty::Bool, O, I, U], body)
        };
        insta::assert_snapshot!(change(false), @"v4: unit = call look(v2): a panic releases v0, which has a place empty");
        insta::assert_snapshot!(change(true), @"fine");
    }

    // What else can go wrong, once each.

    #[test]
    fn each_reference_is_given_up_once() {
        let one = |body: Vec<Stmt>| said(&[O], &[], &[U, U], body);
        insta::assert_snapshot!(one(vec![set(1, log(0)), Stmt::Dec(V(0))]), @"fine");
        insta::assert_snapshot!(one(vec![set(1, log(0))]), @"return v3: v0 is never released");
        insta::assert_snapshot!(one(vec![Stmt::Dec(V(0)), Stmt::Dec(V(0))]), @"dec v0: v0 is used after its object may be gone: released here, at `dec v0`");
        insta::assert_snapshot!(one(vec![Stmt::Dec(V(0)), set(1, log(0))]), @"v1: unit = runtime hex_console_log_string(v0): v0 is used after its object may be gone: released here, at `dec v0`");
        // One the caller only lends.
        let body = vec![set(1, log(0)), Stmt::Dec(V(0))];
        insta::assert_snapshot!(said(&[O], &[0], &[U], body), @"dec v0: v0 is released here, and the function owns no reference to it");
    }

    #[test]
    fn a_call_takes_what_the_function_owns() {
        let give = |borrowed: &[u32], mut body: Vec<Stmt>| {
            body.extend([list(&[]), set(1, call(2, &[0]))]);
            said(&[O], borrowed, &[U, U], body)
        };
        insta::assert_snapshot!(give(&[], vec![]), @"fine");
        insta::assert_snapshot!(give(&[0], vec![]), @"v1: unit = call keep(v0): v0 is taken over by the call, and the function owns no reference to it");
        insta::assert_snapshot!(give(&[0], vec![Stmt::Inc(V(0))]), @"fine");
        // `look` borrows: the caller has to give it up, and on a panic too.
        let lend = |held: &[u32], after: Vec<Stmt>| {
            let body = [vec![list(held), set(1, call(1, &[0]))], after].concat();
            said(&[O], &[], &[U], body)
        };
        insta::assert_snapshot!(lend(&[0], vec![]), @"return v2: v0 is never released");
        insta::assert_snapshot!(lend(&[], vec![Stmt::Dec(V(0))]), @"v1: unit = call look(v0): a panic never releases v0");
        insta::assert_snapshot!(lend(&[0], vec![Stmt::Dec(V(0))]), @"fine");
        insta::assert_snapshot!(lend(&[0, 0], vec![Stmt::Dec(V(0))]), @"v1: unit = call look(v0): a panic releases v0, and the function owns no reference to it");
    }

    #[test]
    fn paths_that_meet_agree() {
        let branch = |then: Vec<Stmt>, else_: Vec<Stmt>| {
            let cond = V(1);
            said(
                &[O, Ty::Bool],
                &[],
                &[],
                vec![Stmt::If { cond, then, else_ }],
            )
        };
        let dec = || vec![Stmt::Dec(V(0))];
        insta::assert_snapshot!(branch(dec(), dec()), @"fine");
        insta::assert_snapshot!(branch(dec(), vec![]), @"if v1: v0 is owned on one of the paths that meet here, and not on the other");
        // A loop that releases in each round what it was given once.
        let round = |body: Vec<Stmt>, held: &[u32], after: Vec<Stmt>| {
            let end = Stmt::If {
                cond: V(1),
                then: vec![Stmt::Break],
                else_: Vec::new(),
            };
            let looped = Stmt::Loop {
                body: [body, vec![end]].concat(),
                step: Vec::new(),
                held: held.iter().map(|v| V(*v)).collect(),
                charge: Charge::One,
            };
            said(&[O, Ty::Bool], &[], &[], [vec![looped], after].concat())
        };
        insta::assert_snapshot!(round(vec![], &[0], dec()), @"fine");
        insta::assert_snapshot!(round(dec(), &[0], vec![]), @"loop, on cancel dec v0: v0 is owned on one of the paths that meet here, and not on the other");
        insta::assert_snapshot!(round(vec![], &[], dec()), @"loop: a task cancelled here never releases v0");
    }

    #[test]
    fn a_tag_says_whether_a_value_is_on_the_stack() {
        // A variant built and matched in one function is its tag and its
        // field: on one path 4 and an object in the frame, on the other 5
        // and a string. What is matched as `tested` is kept by a call.
        let matched = |tested: i128, tags: [i128; 2]| {
            let int = |n| Value::Const(Const::Int(n));
            let in_frame = Value::Construct {
                tag: 0,
                fields: vec![V(1)],
                drop: None,
                alloc: Alloc::Stack,
            };
            let string = Value::Const(Const::Str(StrId(0)));
            let path = |tag: u32, built| vec![set(5, built), Stmt::Assign(V(4), V(tag))];
            let body = vec![
                set(1, int(1)),
                set(2, int(tags[0])),
                set(3, int(tags[1])),
                Stmt::If {
                    cond: V(0),
                    then: path(2, in_frame),
                    else_: path(3, string),
                },
                set(6, int(tested)),
                set(7, Value::Compare(CmpOp::Eq, V(4), V(6))),
                Stmt::If {
                    cond: V(7),
                    then: vec![list(&[]), set(8, call(2, &[5]))],
                    else_: vec![Stmt::Dec(V(5))],
                },
            ];
            said(&[Ty::Bool], &[], &[I, I, I, I, O, I, Ty::Bool, U], body)
        };
        insta::assert_snapshot!(matched(5, [4, 5]), @"fine");
        insta::assert_snapshot!(matched(6, [4, 5]), @"fine");
        insta::assert_snapshot!(matched(4, [4, 5]), @"v8: unit = call keep(v5): v5 is taken over by the call, and is on the stack");
        insta::assert_snapshot!(matched(5, [5, 5]), @"v8: unit = call keep(v5): v5 is taken over by the call, and is on the stack");
    }

    #[test]
    fn a_value_may_be_in_two_places_of_the_frame() {
        // `v2` is built before the loop, and then in each round in the place
        // of `v3`: in the second round it is still there.
        let round = |first: Value| {
            let in_frame = || Value::Construct {
                tag: 0,
                fields: vec![V(1)],
                drop: None,
                alloc: Alloc::Stack,
            };
            let first = match first {
                Value::NoReuse => in_frame(),
                other => other,
            };
            let body = vec![
                set(1, Value::Const(Const::Int(1))),
                set(2, first),
                Stmt::Loop {
                    body: vec![
                        set(3, in_frame()),
                        set(4, Value::Field(V(2), 0)),
                        Stmt::Dec(V(2)),
                        Stmt::Assign(V(2), V(3)),
                        Stmt::If {
                            cond: V(0),
                            then: vec![Stmt::Break],
                            else_: vec![],
                        },
                    ],
                    step: vec![],
                    held: vec![V(2)],
                    charge: Charge::One,
                },
                Stmt::Dec(V(2)),
            ];
            said(&[Ty::Bool], &[], &[I, O, O, I], body)
        };
        insta::assert_snapshot!(round(Value::NoReuse), @"v3: obj = construct #0(v1) on stack: v2 is still in the place of the frame this is built in");
        insta::assert_snapshot!(round(Value::Const(Const::Str(StrId(0)))), @"v3: obj = construct #0(v1) on stack: v2 is still in the place of the frame this is built in");
    }

    #[test]
    fn names_that_change_places_in_a_loop_have_a_reference_each() {
        // `x = a; y = b`, and in each round `z = x; x = y; y = z`: after
        // some rounds `x` is `a` or `b`, and so is `y`. `a` and `b` are
        // read no more, or have a reference of their own.
        let swapped = |kept: bool, released: &[u32]| {
            let mut body = Vec::new();
            if kept {
                body.extend([Stmt::Inc(V(0)), Stmt::Inc(V(1))]);
            }
            body.extend([
                Stmt::Assign(V(3), V(0)),
                Stmt::Assign(V(4), V(1)),
                Stmt::Loop {
                    body: vec![
                        Stmt::Assign(V(5), V(3)),
                        Stmt::Assign(V(3), V(4)),
                        Stmt::Assign(V(4), V(5)),
                        Stmt::If {
                            cond: V(2),
                            then: vec![Stmt::Break],
                            else_: vec![],
                        },
                    ],
                    step: vec![],
                    held: released.iter().map(|v| V(*v)).collect(),
                    charge: Charge::One,
                },
            ]);
            body.extend(released.iter().map(|v| Stmt::Dec(V(*v))));
            said(&[O, O, Ty::Bool], &[], &[O, O, O], body)
        };
        insta::assert_snapshot!(swapped(false, &[3, 4]), @"fine");
        insta::assert_snapshot!(swapped(true, &[0, 1, 3, 4]), @"fine");
        insta::assert_snapshot!(swapped(false, &[3]), @"loop, on cancel dec v3: a task cancelled here never releases v4");
        insta::assert_snapshot!(swapped(false, &[3, 3]), @"loop, on cancel dec v3, v3: a task cancelled here releases v3, and the function owns no reference to it");
        insta::assert_snapshot!(swapped(true, &[0, 0, 3, 4]), @"loop, on cancel dec v0, v0, v3, v4: a task cancelled here releases v3, and the function owns no reference to it");
    }

    #[test]
    fn a_borrowed_parameter_has_no_reference_where_two_names_change_places() {
        // `x = "s"; y = p`, and in each round `z = x; x = y; y = z`, with
        // `p` read after: `x` and `y` have a reference each, to the text or
        // to what the caller lends as `p`, which has none itself.
        let swapped = |taken: bool, released: &[u32]| {
            let mut body = vec![set(2, Value::Const(Const::Str(StrId(0))))];
            body.push(Stmt::Assign(V(3), V(2)));
            body.extend(taken.then_some(Stmt::Inc(V(0))));
            body.extend([
                Stmt::Assign(V(4), V(0)),
                Stmt::Loop {
                    body: vec![
                        Stmt::Assign(V(5), V(3)),
                        Stmt::Assign(V(3), V(4)),
                        Stmt::Assign(V(4), V(5)),
                        Stmt::If {
                            cond: V(1),
                            then: vec![Stmt::Break],
                            else_: vec![],
                        },
                    ],
                    step: vec![],
                    held: released.iter().map(|v| V(*v)).collect(),
                    charge: Charge::One,
                },
            ]);
            body.extend(released.iter().map(|v| Stmt::Dec(V(*v))));
            body.push(set(6, log(0)));
            said(&[O, Ty::Bool], &[0], &[O, O, O, O, U], body)
        };
        insta::assert_snapshot!(swapped(true, &[3, 4]), @"fine");
        // No reference was taken, or one of the two is not released.
        insta::assert_snapshot!(swapped(false, &[3, 4]), @"loop, on cancel dec v3, v4: a task cancelled here releases v4, and the function owns no reference to it");
        insta::assert_snapshot!(swapped(true, &[3]), @"loop, on cancel dec v3: a task cancelled here never releases v0");
        insta::assert_snapshot!(swapped(true, &[]), @"loop: a task cancelled here never releases v0");
        // `p` is released in the place of the one that may have it: right
        // before the first round, and one too many after it.
        insta::assert_snapshot!(swapped(true, &[0, 3]), @"loop, on cancel dec v0, v3: a task cancelled here releases v3, and the function owns no reference to it");
        insta::assert_snapshot!(swapped(true, &[0, 4]), @"loop, on cancel dec v0, v4: a task cancelled here releases v4, and the function owns no reference to it");
        insta::assert_snapshot!(swapped(true, &[0, 3, 4]), @"loop, on cancel dec v0, v3, v4: a task cancelled here releases v4, and the function owns no reference to it");
    }

    #[test]
    fn what_was_read_from_a_box_is_used_in_a_loop_after() {
        // Nothing reads the box `v0` after `v4` is read from it, and `v4`
        // is alive as long as before. Once a closure ran, it is not.
        let read = |mut body: Vec<Stmt>| {
            body.push(set(5, Value::Peek(V(4), 0)));
            body.push(Stmt::If {
                cond: V(1),
                then: vec![Stmt::Break],
                else_: vec![],
            });
            let body = vec![
                set(3, Value::Unbox(V(0))),
                Stmt::Dec(V(3)),
                set(4, Value::Peek(V(0), 0)),
                Stmt::Loop {
                    body,
                    step: vec![],
                    held: vec![V(2)],
                    charge: Charge::One,
                },
                Stmt::Dec(V(2)),
            ];
            said(&[O, Ty::Bool, O], &[0], &[O, O, O, U], body)
        };
        insta::assert_snapshot!(read(vec![]), @"fine");
        insta::assert_snapshot!(read(vec![Stmt::Inc(V(2)), list(&[2]), set(6, run(2))]), @"v5: obj = peek v4.0: v4 is used after its object may be gone: a closure may have changed the variable it was read from, at `v6: unit = call closure v2()`");
    }

    #[test]
    fn what_a_name_set_in_a_loop_held_before_stays_with_its_holder() {
        // `v3` is read from the object of `v0` that `v2` has a reference of
        // its own to. The loop gives `v2` another object, and `v3` stays:
        // `v0` still holds what it was read from. With `v2` the one that
        // held it, it does not.
        let joined = |v: u32| Value::Runtime("hex_string_concat", vec![V(v), V(v)]);
        let round = |first: Vec<Stmt>| {
            let another = vec![set(5, joined(2)), Stmt::Dec(V(2)), Stmt::Assign(V(2), V(5))];
            let body = vec![
                set(4, log(3)),
                Stmt::If {
                    cond: V(1),
                    then: vec![Stmt::Break],
                    else_: another,
                },
            ];
            let rest = vec![
                Stmt::Loop {
                    body,
                    step: vec![],
                    held: vec![V(2)],
                    charge: Charge::One,
                },
                Stmt::Dec(V(2)),
            ];
            let vars = [O, O, U, O, O];
            said(&[O, Ty::Bool], &[0], &vars, [first, rest].concat())
        };
        let held = vec![
            set(2, Value::Field(V(0), 0)),
            set(6, Value::Peek(V(0), 0)),
            set(3, Value::Peek(V(6), 0)),
        ];
        let alone = vec![
            set(6, Value::Peek(V(0), 0)),
            set(2, joined(6)),
            set(3, Value::Peek(V(2), 0)),
        ];
        insta::assert_snapshot!(round(held), @"fine");
        insta::assert_snapshot!(round(alone), @"v4: unit = runtime hex_console_log_string(v3): v3 is used after its object may be gone: what it was read from is gone, at `dec v2`");
    }

    #[test]
    fn what_two_names_were_read_from_is_the_lender_and_not_its_second_name() {
        // `v3` is read from `v2`, which `v0` holds. One path gives `v4` a
        // reference of its own to `v2`, the other to something else.
        let own = |v: u32| vec![Stmt::Inc(V(v)), Stmt::Assign(V(4), V(v))];
        let after = |body: Vec<Stmt>| {
            let start = vec![
                set(2, Value::Peek(V(0), 0)),
                set(3, Value::Peek(V(2), 0)),
                set(5, Value::Peek(V(0), 1)),
                Stmt::If {
                    cond: V(1),
                    then: own(2),
                    else_: own(5),
                },
            ];
            let vars = [O, O, O, O, U];
            said(&[O, Ty::Bool], &[0], &vars, [start, body].concat())
        };
        insta::assert_snapshot!(after(vec![Stmt::Dec(V(4)), set(6, log(3))]), @"fine");
        insta::assert_snapshot!(after(vec![Stmt::Dec(V(4)), Stmt::Dec(V(4))]), @"dec v4: v4 is released here, and the function owns no reference to it");
        // `v2` and `v3` each have a reference to one array, until a path
        // gives `v2` a copy: `v4`, read from `v3`, stays when `v2` goes.
        let copied = |last: u32| {
            let start = vec![
                Stmt::Inc(V(0)),
                Stmt::Assign(V(2), V(0)),
                Stmt::Inc(V(0)),
                Stmt::Assign(V(3), V(0)),
                set(4, Value::Peek(V(3), 0)),
                Stmt::If {
                    cond: V(1),
                    then: vec![
                        set(5, Value::Runtime("hex_array_copy", vec![V(2)])),
                        Stmt::Dec(V(2)),
                        Stmt::Assign(V(2), V(5)),
                    ],
                    else_: Vec::new(),
                },
                Stmt::Dec(V(0)),
                Stmt::Dec(V(last)),
                set(6, log(4)),
                Stmt::Dec(V(5 - last)),
            ];
            said(&[O, Ty::Bool], &[], &[O, O, O, O, U], start)
        };
        insta::assert_snapshot!(copied(2), @"fine");
        insta::assert_snapshot!(copied(3), @"v6: unit = runtime hex_console_log_string(v4): v4 is used after its object may be gone: what it was read from is gone, at `dec v3`");
        // Where nothing but `v0` holds it, it does end.
        let only = |body: Vec<Stmt>| {
            let start = vec![set(2, Value::Peek(V(0), 0))];
            said(&[O, Ty::Bool], &[], &[O, U], [start, body].concat())
        };
        insta::assert_snapshot!(only(vec![Stmt::Dec(V(0)), set(3, log(2))]), @"v3: unit = runtime hex_console_log_string(v2): v2 is used after its object may be gone: what it was read from is gone, at `dec v0`");
    }

    #[test]
    fn only_what_no_one_else_holds_changes_in_place() {
        let store = |test: bool| {
            let change = vec![
                Stmt::DecField(V(0), 0),
                Stmt::Store(V(0), 0, V(1)),
                Stmt::Dec(V(0)),
            ];
            let other = vec![Stmt::Dec(V(0)), Stmt::Dec(V(1))];
            let body = if test {
                vec![
                    set(2, Value::Runtime("hex_is_unique", vec![V(0)])),
                    Stmt::If {
                        cond: V(2),
                        then: change,
                        else_: other,
                    },
                ]
            } else {
                change
            };
            said(&[O, O], &[], &[Ty::Bool], body)
        };
        insta::assert_snapshot!(store(true), @"fine");
        insta::assert_snapshot!(store(false), @"dec v0.0: v0 changes in place, and may be held elsewhere");
    }

    #[test]
    fn an_object_given_to_what_only_releases_it_stays_unique() {
        // Shaped as `Array.pop`, where the call that reads the last element
        // takes the array over: found on the website's program.
        let change = |given: Vec<Stmt>| {
            let then = [
                given,
                vec![
                    Stmt::DecField(V(0), 0),
                    Stmt::Store(V(0), 0, V(1)),
                    Stmt::Dec(V(0)),
                ],
            ]
            .concat();
            let body = vec![
                set(2, Value::Runtime("hex_is_unique", vec![V(0)])),
                Stmt::If {
                    cond: V(2),
                    then,
                    else_: vec![Stmt::Dec(V(0)), Stmt::Dec(V(1))],
                },
            ];
            said(&[O, O], &[], &[Ty::Bool, U, O], body)
        };
        let released = vec![Stmt::Inc(V(0)), list(&[0, 1]), set(3, call(2, &[0]))];
        insta::assert_snapshot!(change(released), @"fine");
        let held = Value::Construct {
            tag: 0,
            fields: vec![V(0)],
            drop: Some(FuncId(3)),
            alloc: Alloc::Heap,
        };
        let kept = vec![Stmt::Inc(V(0)), set(4, held)];
        insta::assert_snapshot!(change(kept), @"dec v0.0: v0 changes in place, and may be held elsewhere");
    }

    #[test]
    fn what_is_quiet_takes_no_code_to_run() {
        let functions = runtime_functions();
        for start in QUIET {
            assert!(
                functions.iter().any(|(name, _)| name.starts_with(start)),
                "{start}"
            );
        }
        let runs = |params: &str| {
            let types = ["Func", "Call", "DropFn", "Opaque", "Main", "Release", "fn("];
            let names = ["code:", "call:", "run:"];
            types.iter().chain(&names).any(|part| params.contains(part))
        };
        for (name, params) in &functions {
            // What `hex_bytes_take` takes, from the bridge to Rust alone,
            // frees the buffer of a `Vec<u8>`.
            let known = name == "hex_bytes_take";
            assert!(
                may_run_code(name) || !runs(params) || known,
                "{name}{params}"
            );
        }
        assert!(functions.iter().filter(|(_, params)| runs(params)).count() > 5);
    }
}
