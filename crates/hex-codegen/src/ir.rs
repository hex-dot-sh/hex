//! The IR: monomorphic functions over machine-level values, as a list of
//! statements where every intermediate value has a name (T35).
//!
//! Values of type [`Ty::Obj`] are pointers to reference-counted objects
//! (see `hex-runtime`). After [`crate::rc::insert`], every reference is
//! counted explicitly with `inc` and `dec`: each variable of type `obj`
//! owns one reference, which a statement either consumes or borrows.

use std::fmt::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FuncId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VarId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StrId(pub u32);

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
    /// The string literals, stored as static objects.
    pub strings: Vec<String>,
}

#[derive(Debug)]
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
    /// 8-byte slot `index` of its fields, in a drop function.
    DecField(VarId, u32),
    /// Returns the variable, which the caller then owns.
    Return(VarId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Const(Const),
    /// A call to a Hex function, which takes over every argument.
    Call(FuncId, Vec<VarId>),
    /// A call to a runtime function, which borrows every argument; an
    /// object it returns is new.
    Runtime(&'static str, Vec<VarId>),
    /// A new object for constructor `tag` of a variant, taking over the
    /// fields. `drop` releases the fields that are objects.
    Construct {
        tag: u32,
        fields: Vec<VarId>,
        drop: Option<FuncId>,
    },
    /// The constructor tag of a variant object, as an `i32`; borrows it.
    Tag(VarId),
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

impl Value {
    /// The variables the value uses, each with whether it takes over the
    /// reference (`true`) or borrows it.
    pub fn uses(&self) -> Vec<(VarId, bool)> {
        match self {
            Value::Const(_) => Vec::new(),
            Value::Call(_, args) => args.iter().map(|v| (*v, true)).collect(),
            Value::Runtime(_, args) => args.iter().map(|v| (*v, false)).collect(),
            Value::Construct { fields, .. } => fields.iter().map(|v| (*v, true)).collect(),
            Value::Tag(var) => vec![(*var, false)],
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
            writeln!(f, "str{i} = {s:?}")?;
        }
        for (i, function) in self.functions.iter().enumerate() {
            if i > 0 || !self.strings.is_empty() {
                writeln!(f)?;
            }
            write!(f, "{}", Show(self, function))?;
        }
        Ok(())
    }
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
            .map(|p| format!("{}: {}", var(p), function.vars[p.0 as usize]))
            .collect();
        match function.export {
            Some(symbol) if symbol == function.name => write!(f, "export ")?,
            Some(symbol) => write!(f, "export {symbol:?} ")?,
            None if function.conv == Conv::C => write!(f, "extern ")?,
            None => {}
        }
        writeln!(
            f,
            "fn {}({}) -> {} {{",
            function.name,
            params.join(", "),
            function.ret
        )?;
        let name = |id: &FuncId| program.functions[id.0 as usize].name.clone();
        let list = |vars: &[VarId]| vars.iter().map(var).collect::<Vec<_>>().join(", ");
        for stmt in &function.body {
            let mut line = String::new();
            match stmt {
                Stmt::Let(v, value) => {
                    let _ = write!(line, "{}: {} = ", var(v), function.vars[v.0 as usize]);
                    let _ = match value {
                        Value::Const(Const::Str(s)) => write!(line, "str{}", s.0),
                        Value::Const(Const::Char(c)) => write!(line, "{c:?}"),
                        Value::Const(Const::Unit) => write!(line, "()"),
                        Value::Const(Const::Int(n)) => write!(line, "{n}"),
                        Value::Const(Const::Float(x)) => write!(line, "{x:?}"),
                        Value::Const(Const::Bool(b)) => write!(line, "{b}"),
                        Value::Call(id, args) => write!(line, "call {}({})", name(id), list(args)),
                        Value::Runtime(symbol, args) => {
                            write!(line, "runtime {symbol}({})", list(args))
                        }
                        Value::Construct { tag, fields, drop } => {
                            let _ = write!(line, "construct #{tag}({})", list(fields));
                            match drop {
                                Some(id) => write!(line, " drop {}", name(id)),
                                None => Ok(()),
                            }
                        }
                        Value::Tag(v) => write!(line, "tag {}", var(v)),
                    };
                }
                Stmt::Inc(v) => line = format!("inc {}", var(v)),
                Stmt::Dec(v) => line = format!("dec {}", var(v)),
                Stmt::DecField(v, i) => line = format!("dec {}.{i}", var(v)),
                Stmt::Return(v) => line = format!("return {}", var(v)),
            }
            writeln!(f, "  {line}")?;
        }
        writeln!(f, "}}")
    }
}
