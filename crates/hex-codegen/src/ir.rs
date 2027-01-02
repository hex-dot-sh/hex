//! The IR: monomorphic functions over machine-level values, as nested
//! lists of statements where every intermediate value has a name (T35).
//! Control flow is structured: `if`, loops with `break` and `continue`,
//! `return` (T39), and blocks that can be left early, which `switch` uses
//! (T42). A variable may be assigned again, which `let mut`
//! needs; every path assigns it before it is used.
//!
//! Values of type [`Ty::Obj`] are pointers to reference-counted objects
//! (see `hex-runtime`). After [`crate::rc::insert`], every reference is
//! counted explicitly with `inc` and `dec`: each variable of type `obj`
//! owns one reference, which a statement either consumes or borrows. A
//! parameter the function only reads is borrowed instead (T82): it owns
//! nothing, and the caller keeps the reference.

use std::collections::HashSet;
use std::fmt::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FuncId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VarId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StrId(pub u32);

/// An index into [`Program::tables`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TableId(pub u32);

/// An index into [`Program::globals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlobalId(pub u32);

/// An index into [`Program::locations`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LocId(pub u32);

/// Where in the source a panic happens (D7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub line: u32,
    pub col: u32,
}

/// How a value is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    /// An integer of `bits` bits; `signed` tells how operations treat it.
    Int {
        bits: u8,
        signed: bool,
    },
    F32,
    F64,
    Bool,
    /// A Unicode scalar value, in 32 bits.
    Char,
    /// No value at all: `()`.
    Unit,
    /// A reference-counted object: strings, arrays, records, tuples,
    /// variants with a payload, closures.
    Obj,
}

#[derive(Debug, Default)]
pub struct Program {
    pub functions: Vec<Function>,
    /// The string literals, stored as static objects, and the contents of
    /// the files read when building (`Fs.embedBytes`, T447), which have the
    /// same layout and need not be UTF-8.
    pub strings: Vec<Vec<u8>>,
    /// The places that can panic.
    pub locations: Vec<Location>,
    /// The top-level values (T51, D15): their names and how they are
    /// stored. Each starts as zero; the program's start sets it.
    pub globals: Vec<(String, Ty)>,
    /// The coverage counters of `hex test -cover` (T164, D167); `None` in
    /// every other build, which then has no [`Stmt::Cover`].
    pub cover: Option<Cover>,
    /// The elements of long array literals of constants, as read-only
    /// data that a new array copies (T256, D241).
    pub tables: Vec<Table>,
    /// The functions that count references themselves, which
    /// [`crate::rc`] leaves as they are: the drop functions, and the
    /// derived ones, which borrow every parameter.
    pub uncounted: HashSet<FuncId>,
}

/// The elements of an array literal of constants (T256): each stored as
/// `ty`, the way an array stores it. An object is a string literal, whose
/// static object or short value (D131) is stored, or a `Const::Int` that
/// is the value itself: a constructor without fields or a `None` (D132).
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub ty: Ty,
    pub elements: Vec<Const>,
}

impl Program {
    /// Makes the program carry the copy of the zone database in the
    /// runtime (`[build] tzdata = true`, T165, D107): `hex_main` calls
    /// `hex_tzdata_install` before anything else. A program that does not
    /// call it does not hold the data, which the linker leaves out.
    pub fn embed_tzdata(&mut self) {
        let Some(main) = (self.functions.iter_mut()).find(|f| f.export == Some("hex_main")) else {
            return;
        };
        let var = VarId(main.vars.len() as u32);
        main.vars.push(Ty::Unit);
        let install = Stmt::Let(var, Value::Runtime("hex_tzdata_install", Vec::new()));
        main.body.insert(0, install);
    }
}

/// The coverage counters of a program (T164): an array of `counters`
/// 32-bit integers, zero at the start, that [`Stmt::Cover`] marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cover {
    pub counters: u32,
    /// Whether each counter counts the times it is reached, with an atomic
    /// add (`-covermode count` and `atomic`), or is set to 1 the first
    /// time (`set`).
    pub counting: bool,
}

#[derive(Clone, Debug)]
pub struct Function {
    /// The source name, with the type arguments of a generic instance:
    /// `Main.main`, `Main.id<int>`.
    pub name: String,
    /// The C symbol of a function the runtime calls, such as `hex_main`.
    pub export: Option<&'static str>,
    pub conv: Conv,
    pub params: Vec<VarId>,
    pub ret: Ty,
    /// The type of each variable, by index.
    pub vars: Vec<Ty>,
    pub body: Vec<Stmt>,
    /// The parameters to release when the function panics as it starts,
    /// with `stack overflow` (D22, D46): the objects it takes over. Set by
    /// [`crate::rc::insert`].
    pub entry_cleanup: Vec<VarId>,
    /// The parameters the function borrows (T82): the caller keeps its
    /// reference, and the function neither releases them nor lists them
    /// to release on a panic. Set by [`crate::rc::insert_all`].
    pub borrowed: Vec<VarId>,
    /// The variables that hold the box of a `let mut` a closure changes,
    /// whose one field is changed in place whoever else holds the box
    /// ([`Value::Unbox`]). Only [`crate::recount`] reads it: no code
    /// depends on it.
    pub boxes: Vec<VarId>,
    /// The types of the values the function returns after its first, of
    /// type `ret` (D309): empty but for the copies [`crate::parts`] makes,
    /// which return a constructor's tag and then its fields. A `return`
    /// gives them as the [`Stmt::Results`] before it says, and a call
    /// reads them with [`Value::Part`].
    pub parts: Vec<Ty>,
}

/// The most variables a function that calls nothing may have and still
/// start without a check of its stack ([`Function::checks_stack`]): its
/// frame then stays under a kilobyte or so, a small part of the room a
/// check leaves (`hex_runtime::task::RED_ZONE`).
pub const LEAF_VARS: usize = 64;

impl Function {
    /// Whether the function checks, as it starts, that its task's stack
    /// has room left (D46).
    ///
    /// A function that calls nothing and has a small frame does not
    /// (T197): the room its caller's check found holds its frame as well.
    /// It calls nothing when it calls no Hex function, no closure, and no
    /// function of the runtime, which might call a closure in turn: so it
    /// is never part of a recursion, and whatever calls it has checked.
    /// What it still reaches without a call written here (allocating,
    /// releasing an object, a panic) is the runtime's own, which the room
    /// a check leaves is for. Its frame is small when it has at most
    /// [`LEAF_VARS`] variables and keeps no object in it (T86).
    ///
    /// Such a function does not count against the task's budget as it
    /// starts either.
    pub fn checks_stack(&self) -> bool {
        if self.conv != Conv::Hex || self.vars.len() > LEAF_VARS {
            return true;
        }
        fn calls(stmts: &[Stmt]) -> bool {
            stmts.iter().any(|stmt| match stmt {
                Stmt::Let(_, value) => matches!(
                    value,
                    Value::Call(..)
                        | Value::Borrow(..)
                        | Value::CallClosure(..)
                        | Value::Runtime(..)
                        | Value::Construct {
                            alloc: Alloc::Stack,
                            ..
                        }
                ),
                Stmt::If { then, else_, .. } => calls(then) || calls(else_),
                Stmt::Loop { body, step, .. } => calls(body) || calls(step),
                Stmt::Block { body, .. } => calls(body),
                _ => false,
            })
        }
        calls(&self.body)
    }
}

/// How a function is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv {
    /// Hex code, which allows tail calls (§5).
    Hex,
    /// The platform's C convention, for functions the runtime calls:
    /// `hex_main` and drop functions.
    C,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    /// `var = value`. The variable owns the result, if it is an object.
    Let(VarId, Value),
    /// Adds a reference to the object in the variable.
    Inc(VarId),
    /// Removes the variable's reference.
    Dec(VarId),
    /// Removes the reference held by the field of an object that starts at
    /// 8-byte slot `index` of its fields: in a drop function, or before the
    /// field is replaced with [`Stmt::Store`]. Borrows the object.
    DecField(VarId, u32),
    /// Removes the reference held by element `index` (an `i64`) of an
    /// array of objects, before it is replaced with
    /// [`Stmt::StoreElement`]. Borrows the array.
    DecElement(VarId, VarId),
    /// Writes a value into element `index` of an array, which borrows the
    /// array and takes over the value. What the element held is not
    /// released: a [`Stmt::DecElement`] comes first. The index is in
    /// bounds.
    StoreElement(VarId, VarId, VarId),
    /// Writes a value into the field at 8-byte slot `index` of an object,
    /// which borrows the object and takes over the value. What the field
    /// held is not released: a [`Stmt::DecField`] comes first.
    Store(VarId, u32, VarId),
    /// `var = other`: the variable takes over `other`'s reference.
    Assign(VarId, VarId),
    /// Runs `then` if the `bool` is true, else `else_`.
    If {
        cond: VarId,
        then: Vec<Stmt>,
        else_: Vec<Stmt>,
    },
    /// Runs `body` then `step` again and again, until a `break`.
    /// `continue` in `body` goes on with `step`, which is how a `for` loop
    /// still counts. Each round starts at a budget point (D30), unless
    /// `charge` says the loop has none; there a cancelled task unwinds
    /// (T69), releasing `held`: the objects the function holds there,
    /// added by [`crate::rc::insert`].
    Loop {
        body: Vec<Stmt>,
        step: Vec<Stmt>,
        held: Vec<VarId>,
        charge: Charge,
    },
    /// Runs `body`; an [`Stmt::Exit`] with the same label leaves it early.
    /// Labels are unique in a function.
    Block { label: u32, body: Vec<Stmt> },
    /// Leaves the enclosing block with this label.
    Exit(u32),
    /// A place no run of the program reaches, such as a `switch` matching
    /// no case after type checking said one always matches.
    Unreachable,
    /// Leaves the innermost loop.
    Break,
    /// Goes on with the `step` of the innermost loop.
    Continue,
    /// Returns the variable, which the caller then owns.
    Return(VarId),
    /// The values the next [`Stmt::Return`] gives after its own, in a
    /// function with [`Function::parts`] (D309): it takes them over, and
    /// the caller then owns them. Nothing that can panic comes between.
    Results(Vec<VarId>),
    /// `panic(message)` at a location (D7): never returns.
    Panic(VarId, LocId),
    /// Unwinds with the panic the runtime has just recorded, as a task of
    /// a `Task.scope` passes its panic on (T68): never returns.
    Unwind,
    /// If the next statement panics, the objects to release before the
    /// panic leaves the function (D22): those the function still holds.
    /// Added by [`crate::rc::insert`]; it uses none of them.
    OnPanic(Vec<VarId>),
    /// What lowering knows of the object in the variable from here on: it
    /// was built by a constructor whose fields are stored as these types,
    /// `unit` left out (T83). [`crate::rc`] uses it to release the object
    /// without its drop function, and to build an object stored the same
    /// way in its memory (T84), then drops it; it does nothing. The number
    /// is the tag of that constructor, `None` where it may be more than
    /// one; only [`crate::recount`] reads it.
    Shape(VarId, Option<u32>, Vec<Ty>),
    /// Frees the object in the variable without running its drop
    /// function: the variable held its only reference, and its fields
    /// were released or taken over already (T83). The types are how its
    /// fields are stored, as [`Stmt::Shape`] told them. Added by
    /// [`crate::rc::insert`].
    Free(VarId, Vec<Ty>),
    /// Sets a top-level value, which takes over the variable.
    SetGlobal(GlobalId, VarId),
    /// Marks coverage counter `index` ([`Program::cover`]): adds 1 to it
    /// atomically, or sets it to 1 if it is 0. Safe from any thread; uses
    /// no variable and never panics.
    Cover(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Const(Const),
    /// A call to a Hex function, which takes over every argument except
    /// those its parameters borrow (T82, [`Function::borrowed`]).
    Call(FuncId, Vec<VarId>),
    /// A call to a derived Eq, Ord or Show function (T43), which borrows
    /// every argument.
    Borrow(FuncId, Vec<VarId>),
    /// A call to the closure in the first variable (T45): its code, the
    /// address at field slot 0, gets the closure and then the arguments.
    /// Takes over the closure and every argument.
    CallClosure(VarId, Vec<VarId>),
    /// The address of a Hex function, as a `u64`: the code of a closure.
    FuncAddr(FuncId),
    /// A call to a runtime function, which borrows every argument, except
    /// those in [`TAKES_OVER`], [`TAKES_OVER_FIRST`] and
    /// [`TAKES_OVER_LAST`]; an object it returns is new.
    Runtime(&'static str, Vec<VarId>),
    /// A new object for constructor `tag` of a variant, taking over the
    /// fields. `drop` releases the fields that are objects.
    /// `alloc` tells where its memory is (see [`Alloc`]).
    Construct {
        tag: u32,
        fields: Vec<VarId>,
        drop: Option<FuncId>,
        alloc: Alloc,
    },
    /// Takes over the object in the variable, whose shape is known
    /// ([`Stmt::Shape`]), and gives a token for a constructor of fields
    /// stored the same way to build in (Perceus' reuse, T84): if the object is unique, its
    /// memory, its fields released ([`Value::Emptied`]); else the object
    /// is released and the token has no memory ([`Value::NoReuse`]).
    /// Added by [`crate::rc`], which expands it as it counts.
    Reset(VarId),
    /// The memory of the unique object in the variable, whose fields were
    /// released or taken over: its drop function is cleared, so that
    /// releasing it only frees it. Takes over the variable. The types are
    /// how the fields were stored.
    Emptied(VarId, Vec<Ty>),
    /// A token with no memory: a static object, which counting ignores and
    /// a constructor does not build in.
    NoReuse,
    /// The constructor tag of a variant object, as an `i32`; borrows it.
    Tag(VarId),
    /// The tag of an `option` whose `Some(x)` is `x` itself (D132), as an
    /// `i32`: 0 when the variable holds this value, the type's `None`,
    /// else 1. Borrows it, and reads nothing of it.
    Bare(VarId, u64),
    /// Arithmetic on two numbers of the same type. Integer `+`, `-`, `*`
    /// panic at `at` on overflow, `/` and `%` also when dividing by zero
    /// (D17); the wrapping forms never panic.
    Arith(ArithOp, VarId, VarId, LocId),
    /// `-x`; for integers it panics at `at` on overflow, as `-MIN` does.
    Neg(VarId, LocId),
    /// `!x` on a `bool`.
    Not(VarId),
    /// A comparison of two numbers, `bool`s, `char`s or units, giving a
    /// `bool`. Floats compare with NaN equal to NaN and greater than every
    /// other value, and `0.0` equal to `-0.0` (§2).
    Compare(CmpOp, VarId, VarId),
    /// A top-level value; an object is immortal (T88), and is not counted.
    Global(GlobalId),
    /// An integer converted to the float type of the variable.
    IntToFloat(VarId),
    /// An integer converted to the integer type of the variable: extended
    /// by the source's sign, or cut down.
    IntToInt(VarId),
    /// The field that starts at 8-byte slot `slot` of a variant object's
    /// fields, borrowing the object; an object field gets a new reference.
    Field(VarId, u32),
    /// The same field without a new reference, for a function that counts
    /// none, as the derived ones do: valid while the object is.
    Peek(VarId, u32),
    /// What the box of a `let mut` that a closure changes holds now, its
    /// only field, with a new reference if it is an object. Not a
    /// [`Value::Field`]: any other object stays as it is while someone else
    /// holds it, but a closure called meanwhile may put another value in
    /// the box and release this one (D421).
    Unbox(VarId),
    /// The length of an array, borrowing it.
    Length(VarId),
    /// Element `index` (an `i64` in bounds) of an array, borrowing it; an
    /// object gets a new reference.
    Element(VarId, VarId),
    /// The same element without a new reference, as [`Value::Peek`].
    PeekElement(VarId, VarId),
    /// The address of the coverage counters ([`Program::cover`]), as a
    /// `u64`, for the runtime to read them at the end (T164).
    CoverCounters,
    /// The address of a table of constants ([`Program::tables`]), as a
    /// `u64`, for `hex_array_from` to copy (T256).
    Table(TableId),
    /// Value `index` (from 1) that the call setting the variable returned
    /// after its first, from a function with [`Function::parts`] (D309).
    /// An object is the variable's own, as the result of a call is. It
    /// comes after that call, in the same list of statements.
    Part(VarId, u32),
}

/// Where a constructor builds its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alloc {
    /// New memory from the heap.
    Heap,
    /// The memory of a token from [`Value::Reset`] when it has some, else
    /// the heap (T84); the constructor takes over the token.
    Reuse(VarId),
    /// The function's stack frame (T86): the object never leaves the
    /// function, so the frame outlives it. It is counted as any other,
    /// with a size of 0, so releasing it only releases its fields.
    Stack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    WrappingAdd,
    WrappingSub,
    WrappingMul,
    /// Bit operations on integers (T149); none of them panics. A shift's
    /// amount is in `0..width`, which the stdlib checks first, and a right
    /// shift keeps the sign of a signed type.
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
}

impl ArithOp {
    /// Whether the operation never panics: the wrapping and bit ones.
    pub fn total(self) -> bool {
        matches!(
            self,
            ArithOp::WrappingAdd
                | ArithOp::WrappingSub
                | ArithOp::WrappingMul
                | ArithOp::BitAnd
                | ArithOp::BitOr
                | ArithOp::BitXor
                | ArithOp::ShiftLeft
                | ArithOp::ShiftRight
        )
    }
}

/// What a round of a loop counts against its task's budget (D30).
///
/// A `for` loop runs in chunks (T197): the loop over the chunks counts a
/// whole chunk at once, and the loop over the rounds of one chunk counts
/// nothing. Unless its rounds call the runtime it holds no budget point
/// either: nothing in it writes the budget, and LLVM may turn it into
/// vector code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    /// One, at the budget point each round starts with.
    One,
    /// As many as this `u64` variable holds, at the budget point each
    /// round starts with.
    Rounds(VarId),
    /// Nothing: the loop has no budget point.
    Free,
    /// Nothing, but the budget point each round starts with sees whether
    /// the monitor of the scheduler took the budget (D480): for the rounds
    /// of a chunk that call the runtime, as such a call may take long.
    Look,
    /// A `for` loop as lowering writes it, one loop still. For the LLVM
    /// backend [`crate::chunks::split`] makes the loop over the chunks
    /// and the loop over a chunk's rounds of it. Left as it is, as in a
    /// debug build, it counts one each round.
    Chunks(Chunks),
}

/// A `for` loop to run in chunks ([`Charge::Chunks`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunks {
    /// The 64-bit integer that counts the rounds, one up each round, or
    /// one down.
    pub counter: VarId,
    /// The counter's value in the last round.
    pub end: VarId,
    pub down: bool,
    /// A label of the function no block has yet, for the block a `break`
    /// leaves.
    pub label: u32,
    /// For the arithmetic on the counter, which never overflows.
    pub at: LocId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Unit,
    /// A string literal: a static object.
    Str(StrId),
}

/// Where the call that sets `r` in `stmts[i]` is in tail position: the
/// index of the `return r` it is followed by, straight away or, for a
/// callee with [`Function::parts`], after the reads of its parts in order
/// and the [`Stmt::Results`] that gives them as they are (D309).
pub fn tail_return(stmts: &[Stmt], i: usize) -> Option<usize> {
    let Stmt::Let(r, _) = stmts.get(i)? else {
        return None;
    };
    // A shape is told to the compiler alone.
    let next = |mut j: usize| {
        while matches!(stmts.get(j), Some(Stmt::Shape(..))) {
            j += 1;
        }
        j
    };
    let mut parts = Vec::new();
    let mut j = next(i + 1);
    while let Some(Stmt::Let(p, Value::Part(of, index))) = stmts.get(j) {
        if of != r || *index as usize != parts.len() + 1 {
            return None;
        }
        parts.push(*p);
        j = next(j + 1);
    }
    if !parts.is_empty() {
        match stmts.get(j) {
            Some(Stmt::Results(given)) if *given == parts => j = next(j + 1),
            _ => return None,
        }
    }
    match stmts.get(j) {
        Some(Stmt::Return(ret)) if ret == r => Some(j),
        _ => None,
    }
}

/// The 8-byte slots of the objects among fields stored as `fields`, units
/// left out: an `i128` takes two slots, any other one.
pub fn object_slots(fields: &[Ty]) -> Vec<u32> {
    let mut next = 0;
    let mut objects = Vec::new();
    for ty in fields {
        if *ty == Ty::Obj {
            objects.push(next);
        }
        next += match ty {
            Ty::Int { bits: 128, .. } => 2,
            _ => 1,
        };
    }
    objects
}

/// Runtime functions that take over their object arguments, such as
/// `Task.scope`, which releases its closure before it waits (D31).
pub const TAKES_OVER: &[&str] = &[
    "hex_task_scope",
    "hex_task_spawn",
    "hex_task_start",
    "hex_task_timeout",
    "hex_task_isolate",
    "hex_task_steady",
    "hex_http_serve",
    "hex_net_serve",
    "hex_tls_serve",
    "hex_http_serve_tls",
    "hex_http_serve_local",
    "hex_test_add",
    "hex_test_add_example",
    "hex_test_add_bench",
    "hex_test_add_fuzz",
    "hex_test_run",
    "hex_arena_leave",
];

/// Runtime functions that take over their last argument and borrow the
/// others: `Channel.send` hands its value to the channel, so the sender
/// holds no reference once the receiver may have it, and a receiver that
/// nothing else holds changes it in place (T85, T96). `Channel.trySend`
/// does the same, and the runtime releases a value it refuses (T193).
pub const TAKES_OVER_LAST: &[&str] = &[
    "hex_channel_send_object",
    "hex_channel_try_send_object",
    // As a channel lends a value and takes it back.
    "hex_channel_lend_object",
    "hex_channel_give_object",
    // A value computed once, kept in its slot (T261).
    "hex_once_put",
];

/// Runtime functions that take over their first argument and borrow the
/// others: the string a template is written into, which grows in place
/// when nothing else holds it (R17).
pub const TAKES_OVER_FIRST: &[&str] = &[
    "hex_string_append",
    "hex_string_append3",
    "hex_string_append4",
    "hex_string_reserve",
    "hex_string_append_i64",
    "hex_string_append_u64",
    "hex_string_append_f64",
    "hex_string_append_f32",
    "hex_string_append_bool",
    "hex_string_append_char",
    "hex_json_append_key",
    "hex_json_append_value",
    "hex_json_append_int",
    "hex_json_append_float",
    "hex_json_append_bool",
    "hex_json_append_string",
    "hex_json_append_begin",
    "hex_json_append_close",
];

/// For a runtime function that borrows a string and gives a new one that
/// starts with it, the one that does the same but takes the string over,
/// to write in it if nothing else holds it (R17). [`crate::rc`] calls
/// that one where the string is used for the last time.
pub fn in_place(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "hex_string_concat" => "hex_string_append",
        "hex_string_concat3" => "hex_string_append3",
        "hex_string_concat4" => "hex_string_append4",
        "hex_string_start" => "hex_string_reserve",
        _ => return None,
    })
}

impl Value {
    /// The variables the value uses, each with whether it takes over the
    /// reference (`true`) or borrows it. A call to a Hex function takes
    /// over every argument here; [`crate::rc`] knows which parameters
    /// borrow (T82).
    pub fn uses(&self) -> Vec<(VarId, bool)> {
        match self {
            Value::Runtime(symbol, args) if TAKES_OVER.contains(symbol) => {
                args.iter().map(|v| (*v, true)).collect()
            }
            Value::Runtime(symbol, args) if TAKES_OVER_FIRST.contains(symbol) => {
                args.iter().enumerate().map(|(i, v)| (*v, i == 0)).collect()
            }
            Value::Runtime(symbol, args) if TAKES_OVER_LAST.contains(symbol) => {
                let last = args.len().saturating_sub(1);
                args.iter()
                    .enumerate()
                    .map(|(i, v)| (*v, i == last))
                    .collect()
            }
            Value::Const(_)
            | Value::FuncAddr(_)
            | Value::Global(_)
            | Value::NoReuse
            | Value::CoverCounters
            | Value::Table(_) => Vec::new(),
            Value::CallClosure(f, args) => {
                std::iter::once(f).chain(args).map(|v| (*v, true)).collect()
            }
            Value::Call(_, args) => args.iter().map(|v| (*v, true)).collect(),
            Value::Runtime(_, args) | Value::Borrow(_, args) => {
                args.iter().map(|v| (*v, false)).collect()
            }
            Value::Construct { fields, alloc, .. } => {
                let token = match alloc {
                    Alloc::Reuse(token) => Some(token),
                    Alloc::Heap | Alloc::Stack => None,
                };
                fields.iter().chain(token).map(|v| (*v, true)).collect()
            }
            Value::Reset(v) | Value::Emptied(v, _) => vec![(*v, true)],
            Value::Tag(var) | Value::Bare(var, _) | Value::Part(var, _) => vec![(*var, false)],
            Value::Arith(_, a, b, _) | Value::Compare(_, a, b) => vec![(*a, false), (*b, false)],
            Value::Neg(v, _)
            | Value::Not(v)
            | Value::IntToFloat(v)
            | Value::IntToInt(v)
            | Value::Field(v, _)
            | Value::Peek(v, _)
            | Value::Unbox(v)
            | Value::Length(v) => {
                vec![(*v, false)]
            }
            Value::Element(a, i) | Value::PeekElement(a, i) => vec![(*a, false), (*i, false)],
        }
    }
}

impl fmt::Display for Const {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Const::Str(s) => write!(f, "str{}", s.0),
            Const::Char(c) => write!(f, "{c:?}"),
            Const::Unit => write!(f, "()"),
            Const::Int(n) => write!(f, "{n}"),
            Const::Float(x) => write!(f, "{x:?}"),
            Const::Bool(b) => write!(f, "{b}"),
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Int { bits, signed } => write!(f, "{}{bits}", if *signed { 'i' } else { 'u' }),
            Ty::F32 => write!(f, "f32"),
            Ty::F64 => write!(f, "f64"),
            Ty::Bool => write!(f, "bool"),
            Ty::Char => write!(f, "char"),
            Ty::Unit => write!(f, "unit"),
            Ty::Obj => write!(f, "obj"),
        }
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, s) in self.strings.iter().enumerate() {
            writeln!(f, "str{i} = {:?}", String::from_utf8_lossy(s))?;
        }
        for (i, (name, ty)) in self.globals.iter().enumerate() {
            writeln!(f, "g{i}: {ty} = {name}")?;
        }
        for (i, table) in self.tables.iter().enumerate() {
            let elements: Vec<String> = table.elements.iter().map(Const::to_string).collect();
            writeln!(f, "table{i}: {} = [{}]", table.ty, elements.join(", "))?;
        }
        let header =
            !self.strings.is_empty() || !self.globals.is_empty() || !self.tables.is_empty();
        for (i, function) in self.functions.iter().enumerate() {
            if i > 0 || header {
                writeln!(f)?;
            }
            write!(f, "{}", Show(self, function))?;
        }
        Ok(())
    }
}

/// The statements of a block, indented `depth` levels.
fn block(
    f: &mut fmt::Formatter<'_>,
    program: &Program,
    function: &Function,
    stmts: &[Stmt],
    depth: usize,
) -> fmt::Result {
    let pad = "  ".repeat(depth);
    let var = |v: &VarId| format!("v{}", v.0);
    let name = |id: &FuncId| program.functions[id.0 as usize].name.clone();
    let list = |vars: &[VarId]| vars.iter().map(var).collect::<Vec<_>>().join(", ");
    for stmt in stmts {
        let mut line = String::new();
        match stmt {
            Stmt::Let(v, value) => {
                let _ = write!(line, "{}: {} = ", var(v), function.vars[v.0 as usize]);
                let _ = match value {
                    Value::Const(c) => write!(line, "{c}"),
                    Value::Call(id, args) => write!(line, "call {}({})", name(id), list(args)),
                    Value::CallClosure(f, args) => {
                        write!(line, "call closure {}({})", var(f), list(args))
                    }
                    Value::FuncAddr(id) => write!(line, "addr {}", name(id)),
                    Value::Global(g) => write!(line, "global g{}", g.0),
                    Value::Borrow(id, args) => {
                        write!(line, "borrow call {}({})", name(id), list(args))
                    }
                    Value::Runtime(symbol, args) => {
                        write!(line, "runtime {symbol}({})", list(args))
                    }
                    Value::Construct {
                        tag,
                        fields,
                        drop,
                        alloc,
                    } => {
                        let _ = write!(line, "construct #{tag}({})", list(fields));
                        if let Some(id) = drop {
                            let _ = write!(line, " drop {}", name(id));
                        }
                        match alloc {
                            Alloc::Reuse(token) => write!(line, " in {}", var(token)),
                            Alloc::Stack => write!(line, " on stack"),
                            Alloc::Heap => Ok(()),
                        }
                    }
                    Value::Reset(v) => write!(line, "reset {}", var(v)),
                    Value::Emptied(v, _) => write!(line, "emptied {}", var(v)),
                    Value::NoReuse => write!(line, "no memory"),
                    Value::Tag(v) => write!(line, "tag {}", var(v)),
                    Value::Bare(v, none) => write!(line, "bare tag {}, none {none:#x}", var(v)),
                    Value::Arith(op, a, b, at) => write!(
                        line,
                        "{} {}, {}{}",
                        format!("{op:?}").to_lowercase(),
                        var(a),
                        var(b),
                        location(program, *at, *op)
                    ),
                    Value::Neg(v, at) => {
                        let at = &program.locations[at.0 as usize];
                        write!(line, "neg {} at {}:{}", var(v), at.line, at.col)
                    }
                    Value::Not(v) => write!(line, "not {}", var(v)),
                    Value::Compare(op, a, b) => write!(
                        line,
                        "{} {}, {}",
                        format!("{op:?}").to_lowercase(),
                        var(a),
                        var(b)
                    ),
                    Value::IntToFloat(v) => write!(line, "int_to_float {}", var(v)),
                    Value::IntToInt(v) => write!(line, "int_to_int {}", var(v)),
                    Value::Field(v, slot) => write!(line, "field {}.{slot}", var(v)),
                    Value::Peek(v, slot) => write!(line, "peek {}.{slot}", var(v)),
                    Value::Unbox(v) => write!(line, "unbox {}", var(v)),
                    Value::Length(v) => write!(line, "length {}", var(v)),
                    Value::Element(a, i) => write!(line, "element {}[{}]", var(a), var(i)),
                    Value::PeekElement(a, i) => write!(line, "peek {}[{}]", var(a), var(i)),
                    Value::CoverCounters => write!(line, "cover counters"),
                    Value::Table(t) => write!(line, "table{}", t.0),
                    Value::Part(v, index) => write!(line, "part {index} of {}", var(v)),
                };
            }
            Stmt::Assign(v, value) => line = format!("{} = {}", var(v), var(value)),
            Stmt::Inc(v) => line = format!("inc {}", var(v)),
            Stmt::Dec(v) => line = format!("dec {}", var(v)),
            Stmt::DecField(v, i) => line = format!("dec {}.{i}", var(v)),
            Stmt::Store(v, i, value) => line = format!("store {}.{i} = {}", var(v), var(value)),
            Stmt::DecElement(a, i) => line = format!("dec {}[{}]", var(a), var(i)),
            Stmt::StoreElement(a, i, value) => {
                line = format!("store {}[{}] = {}", var(a), var(i), var(value))
            }
            Stmt::Return(v) => line = format!("return {}", var(v)),
            Stmt::Results(vars) => line = format!("results {}", list(vars)),
            Stmt::SetGlobal(g, v) => line = format!("set g{} = {}", g.0, var(v)),
            Stmt::Shape(v, tag, fields) => {
                let fields: Vec<String> = fields.iter().map(|t| t.to_string()).collect();
                let tag = tag.map_or(String::new(), |tag| format!(" #{tag}"));
                line = format!("shape {}{tag}: {}", var(v), fields.join(", "))
            }
            Stmt::Free(v, _) => line = format!("free {}", var(v)),
            Stmt::Cover(index) => line = format!("cover {index}"),
            Stmt::OnPanic(vars) => line = format!("on panic dec {}", list(vars)),
            Stmt::Break => line = "break".to_string(),
            Stmt::Exit(label) => line = format!("exit b{label}"),
            Stmt::Unreachable => line = "unreachable".to_string(),
            Stmt::Block { label, body } => {
                writeln!(f, "{pad}b{label}: {{")?;
                block(f, program, function, body, depth + 1)?;
                writeln!(f, "{pad}}}")?;
                continue;
            }
            Stmt::Continue => line = "continue".to_string(),
            Stmt::Unwind => line = "unwind".to_string(),
            Stmt::Panic(v, at) => {
                let at = &program.locations[at.0 as usize];
                line = format!("panic {} at {}:{}", var(v), at.line, at.col);
            }
            Stmt::If { cond, then, else_ } => {
                writeln!(f, "{pad}if {} {{", var(cond))?;
                block(f, program, function, then, depth + 1)?;
                if !else_.is_empty() {
                    writeln!(f, "{pad}}} else {{")?;
                    block(f, program, function, else_, depth + 1)?;
                }
                writeln!(f, "{pad}}}")?;
                continue;
            }
            Stmt::Loop {
                body,
                step,
                held,
                charge,
            } => {
                // A loop with no budget point is never left there.
                let free = *charge == Charge::Free;
                let charge = match charge {
                    Charge::One => String::new(),
                    Charge::Rounds(n) => format!(" counting {}", var(n)),
                    Charge::Free => " uncounted".to_string(),
                    Charge::Look => " looking".to_string(),
                    Charge::Chunks(_) => " in chunks".to_string(),
                };
                if held.is_empty() || free {
                    writeln!(f, "{pad}loop{charge} {{")?;
                } else {
                    let held: Vec<String> = held.iter().map(var).collect();
                    writeln!(f, "{pad}loop{charge}, on cancel dec {} {{", held.join(", "))?;
                }
                block(f, program, function, body, depth + 1)?;
                if !step.is_empty() {
                    writeln!(f, "{pad}}} step {{")?;
                    block(f, program, function, step, depth + 1)?;
                }
                writeln!(f, "{pad}}}")?;
                continue;
            }
        }
        writeln!(f, "{pad}{line}")?;
    }
    Ok(())
}

/// ` at line:col` for an operation that can panic.
fn location(program: &Program, at: LocId, op: ArithOp) -> String {
    match op {
        ArithOp::WrappingAdd | ArithOp::WrappingSub | ArithOp::WrappingMul => String::new(),
        _ => {
            let at = &program.locations[at.0 as usize];
            format!(" at {}:{}", at.line, at.col)
        }
    }
}

/// A function of `program` as text.
pub fn show_function(program: &Program, function: &Function) -> String {
    Show(program, function).to_string()
}

/// A statement of `function` as text: its first line, for one that holds
/// others.
pub fn show_stmt(program: &Program, function: &Function, stmt: &Stmt) -> String {
    struct One<'a>(&'a Program, &'a Function, &'a Stmt);
    impl fmt::Display for One<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            block(f, self.0, self.1, std::slice::from_ref(self.2), 0)
        }
    }
    let text = One(program, function, stmt).to_string();
    let line = text.lines().next().unwrap_or_default();
    line.trim_end_matches(" {").to_string()
}

/// A function, with the names of the functions it calls.
struct Show<'a>(&'a Program, &'a Function);

impl fmt::Display for Show<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Show(program, function) = self;
        let var = |v: &VarId| format!("v{}", v.0);
        let params: Vec<String> = function
            .params
            .iter()
            .map(|p| {
                let borrowed = if function.borrowed.contains(p) {
                    "borrowed "
                } else {
                    ""
                };
                format!("{}: {borrowed}{}", var(p), function.vars[p.0 as usize])
            })
            .collect();
        match function.export {
            Some(symbol) if symbol == function.name => write!(f, "export ")?,
            Some(symbol) => write!(f, "export {symbol:?} ")?,
            None if function.conv == Conv::C => write!(f, "extern ")?,
            None => {}
        }
        let mut ret = function.ret.to_string();
        for part in &function.parts {
            let _ = write!(ret, ", {part}");
        }
        writeln!(f, "fn {}({}) -> {ret} {{", function.name, params.join(", "))?;
        block(f, program, function, &function.body, 1)?;
        writeln!(f, "}}")
    }
}
