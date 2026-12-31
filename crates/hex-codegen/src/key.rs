//! The key of a function in the cache of a Cranelift build (D406): a hash
//! of all that its machine code is made from, taken from the IR, so that a
//! function the cache has is not even translated.
//!
//! The key holds no number of the program: a function, a long string, a
//! top-level value and a table are written as the how-manieth of them the
//! body names ([`Ref`]), with what the code depends on of each. So a
//! change elsewhere in the program leaves a key as it was, and what the
//! code refers to is found through [`Keyed::refs`].
//!
//! [`crate::backend`] must read nothing of the [`Program`] that is not
//! written here. The matches below have no `_`, so that a new kind of
//! statement or value does not compile before it is; and a debug `hex`,
//! which the tests run, compiles each function it takes from the cache
//! again and compares.

use std::collections::HashMap;
use std::sync::OnceLock;

use cranelift_codegen::isa::TargetIsa;
use sha2::{Digest, Sha256};

use crate::ir::{
    Alloc, ArithOp, Charge, Chunks, CmpOp, Const, Conv, FuncId, Function, GlobalId, LocId, Program,
    Stmt, StrId, TableId, Ty, Value, VarId,
};

/// Something of the program that a function's code refers to by address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Ref {
    Function(FuncId),
    String(StrId),
    Global(GlobalId),
    Table(TableId),
}

/// The key of a function, and what its code may refer to, in the order
/// the body names it.
pub(crate) struct Keyed {
    pub key: [u8; 32],
    pub refs: Vec<Ref>,
}

/// What every key of a build starts with: this very `hex`, as a change to
/// how it translates a function shows in no IR, and the processor and
/// flags compiled for. `None` when the file of `hex` cannot be looked at;
/// nothing is taken from a cache then, nor kept.
pub(crate) fn base(isa: &dyn TargetIsa) -> Option<String> {
    // Looked at once, early: a `hex dev` runs on after its file changes.
    static HEX: OnceLock<Option<String>> = OnceLock::new();
    let hex = HEX.get_or_init(|| {
        let path = std::env::current_exe().ok()?;
        let file = std::fs::metadata(&path).ok()?;
        Some(format!(
            "{path:?} {} {:?}",
            file.len(),
            file.modified().ok()?
        ))
    });
    Some(format!(
        "{} cranelift {} {} {} {} {:?}",
        hex.as_ref()?,
        cranelift_codegen::VERSION,
        isa.name(),
        isa.triple(),
        isa.flags(),
        isa.isa_flags()
            .iter()
            .map(|flag| flag.to_string())
            .collect::<Vec<_>>(),
    ))
}

/// The key of `function`, of `program`.
pub(crate) fn of(base: &str, program: &Program, function: &Function) -> Keyed {
    let mut w = Writer {
        program,
        out: Vec::with_capacity(1024),
        refs: Vec::new(),
        numbers: HashMap::new(),
    };
    w.function(function);
    let mut hash = Sha256::new();
    hash.update((base.len() as u64).to_le_bytes());
    hash.update(base);
    hash.update(&w.out);
    Keyed {
        key: hash.finalize().into(),
        refs: w.refs,
    }
}

/// Writes a function so that two of them written the same are the same:
/// each list after its length, each choice after its number.
struct Writer<'a> {
    program: &'a Program,
    out: Vec<u8>,
    refs: Vec<Ref>,
    numbers: HashMap<Ref, u32>,
}

impl Writer<'_> {
    fn byte(&mut self, n: u8) {
        self.out.push(n);
    }

    fn number(&mut self, n: u32) {
        self.out.extend_from_slice(&n.to_le_bytes());
    }

    fn text(&mut self, text: &[u8]) {
        self.number(text.len() as u32);
        self.out.extend_from_slice(text);
    }

    fn var(&mut self, var: VarId) {
        self.number(var.0);
    }

    fn vars(&mut self, vars: &[VarId]) {
        self.number(vars.len() as u32);
        for var in vars {
            self.var(*var);
        }
    }

    fn ty(&mut self, ty: Ty) {
        let n = match ty {
            Ty::Int { bits, signed } => {
                self.byte(if signed { 1 } else { 0 });
                bits
            }
            // An integer starts with 0 or 1.
            Ty::F32 => 2,
            Ty::F64 => 3,
            Ty::Bool => 4,
            Ty::Char => 5,
            Ty::Unit => 6,
            Ty::Obj => 7,
        };
        self.byte(n);
    }

    fn tys(&mut self, tys: &[Ty]) {
        self.number(tys.len() as u32);
        for ty in tys {
            self.ty(*ty);
        }
    }

    fn conv(&mut self, conv: Conv) {
        self.byte(match conv {
            Conv::Hex => 0,
            Conv::C => 1,
        });
    }

    /// The number of `r` in this function; whether it is new.
    fn refer(&mut self, r: Ref) -> bool {
        let next = self.refs.len() as u32;
        let number = *self.numbers.entry(r).or_insert(next);
        self.number(number);
        if number == next {
            self.refs.push(r);
        }
        number == next
    }

    /// A function this one calls or takes the address of: how it is
    /// called, the first time.
    fn callee(&mut self, id: FuncId) {
        if self.refer(Ref::Function(id)) {
            let callee = &self.program.functions[id.0 as usize];
            self.conv(callee.conv);
            self.byte(u8::from(callee.export.is_some()));
            self.number(callee.params.len() as u32);
            for param in &callee.params {
                self.ty(callee.vars[param.0 as usize]);
            }
            self.ty(callee.ret);
            self.tys(&callee.parts);
        }
    }

    fn global(&mut self, id: GlobalId) {
        if self.refer(Ref::Global(id)) {
            self.ty(self.program.globals[id.0 as usize].1);
        }
    }

    fn at(&mut self, at: LocId) {
        let at = &self.program.locations[at.0 as usize];
        self.text(at.file.as_bytes());
        self.number(at.line);
        self.number(at.col);
    }

    fn function(&mut self, function: &Function) {
        let Function {
            // Only a symbol and in messages.
            name: _,
            export,
            conv,
            params,
            ret,
            vars,
            body,
            entry_cleanup,
            // What is borrowed shows in the counts of the body.
            borrowed: _,
            // For the check of the counts alone.
            boxes: _,
            parts,
        } = function;
        self.byte(u8::from(export.is_some()));
        self.conv(*conv);
        self.vars(params);
        self.ty(*ret);
        self.tys(vars);
        self.vars(entry_cleanup);
        self.tys(parts);
        // `Stmt::Cover` counts or sets.
        self.byte(match self.program.cover {
            None => 0,
            Some(cover) => 1 + u8::from(cover.counting),
        });
        self.block(body);
    }

    fn block(&mut self, stmts: &[Stmt]) {
        self.number(stmts.len() as u32);
        for stmt in stmts {
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(var, value) => {
                self.byte(0);
                self.var(*var);
                self.value(value);
            }
            Stmt::Inc(var) => {
                self.byte(1);
                self.var(*var);
            }
            Stmt::Dec(var) => {
                self.byte(2);
                self.var(*var);
            }
            Stmt::DecField(var, slot) => {
                self.byte(3);
                self.var(*var);
                self.number(*slot);
            }
            Stmt::DecElement(array, index) => {
                self.byte(4);
                self.var(*array);
                self.var(*index);
            }
            Stmt::StoreElement(array, index, value) => {
                self.byte(5);
                self.var(*array);
                self.var(*index);
                self.var(*value);
            }
            Stmt::Store(var, slot, value) => {
                self.byte(6);
                self.var(*var);
                self.number(*slot);
                self.var(*value);
            }
            Stmt::Assign(var, other) => {
                self.byte(7);
                self.var(*var);
                self.var(*other);
            }
            Stmt::If { cond, then, else_ } => {
                self.byte(8);
                self.var(*cond);
                self.block(then);
                self.block(else_);
            }
            Stmt::Loop {
                body,
                step,
                held,
                charge,
            } => {
                self.byte(9);
                self.block(body);
                self.block(step);
                self.vars(held);
                self.charge(*charge);
            }
            Stmt::Block { label, body } => {
                self.byte(10);
                self.number(*label);
                self.block(body);
            }
            Stmt::Exit(label) => {
                self.byte(11);
                self.number(*label);
            }
            Stmt::Unreachable => self.byte(12),
            Stmt::Break => self.byte(13),
            Stmt::Continue => self.byte(14),
            Stmt::Return(var) => {
                self.byte(15);
                self.var(*var);
            }
            Stmt::Results(vars) => {
                self.byte(16);
                self.vars(vars);
            }
            Stmt::Panic(var, at) => {
                self.byte(17);
                self.var(*var);
                self.at(*at);
            }
            Stmt::Unwind => self.byte(18),
            Stmt::OnPanic(vars) => {
                self.byte(19);
                self.vars(vars);
            }
            Stmt::Shape(var, _, tys) => {
                self.byte(20);
                self.var(*var);
                self.tys(tys);
            }
            Stmt::Free(var, _) => {
                self.byte(21);
                self.var(*var);
            }
            Stmt::SetGlobal(global, var) => {
                self.byte(22);
                self.global(*global);
                self.var(*var);
            }
            Stmt::Cover(index) => {
                self.byte(23);
                self.number(*index);
            }
        }
    }

    fn charge(&mut self, charge: Charge) {
        match charge {
            Charge::One => self.byte(0),
            Charge::Rounds(var) => {
                self.byte(1);
                self.var(var);
            }
            Charge::Free => self.byte(2),
            Charge::Look => self.byte(4),
            Charge::Chunks(Chunks {
                counter,
                end,
                down,
                label,
                at,
            }) => {
                self.byte(3);
                self.var(counter);
                self.var(end);
                self.byte(u8::from(down));
                self.number(label);
                self.at(at);
            }
        }
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Const(c) => {
                self.byte(0);
                self.constant(c);
            }
            Value::Call(callee, args) => {
                self.byte(1);
                self.callee(*callee);
                self.vars(args);
            }
            Value::Borrow(callee, args) => {
                self.byte(2);
                self.callee(*callee);
                self.vars(args);
            }
            Value::CallClosure(closure, args) => {
                self.byte(3);
                self.var(*closure);
                self.vars(args);
            }
            Value::FuncAddr(id) => {
                self.byte(4);
                self.callee(*id);
            }
            Value::Runtime(symbol, args) => {
                self.byte(5);
                self.text(symbol.as_bytes());
                self.vars(args);
            }
            Value::Construct {
                tag,
                fields,
                drop,
                alloc,
            } => {
                self.byte(6);
                self.number(*tag);
                self.vars(fields);
                match drop {
                    None => self.byte(0),
                    Some(id) => {
                        self.byte(1);
                        self.callee(*id);
                    }
                }
                match alloc {
                    Alloc::Heap => self.byte(0),
                    Alloc::Reuse(token) => {
                        self.byte(1);
                        self.var(*token);
                    }
                    Alloc::Stack => self.byte(2),
                }
            }
            Value::Reset(var) => {
                self.byte(7);
                self.var(*var);
            }
            Value::Emptied(var, _) => {
                self.byte(8);
                self.var(*var);
            }
            Value::NoReuse => self.byte(9),
            Value::Tag(var) => {
                self.byte(10);
                self.var(*var);
            }
            Value::Bare(var, none) => {
                self.byte(11);
                self.var(*var);
                self.out.extend_from_slice(&none.to_le_bytes());
            }
            Value::Arith(op, x, y, at) => {
                self.byte(12);
                self.byte(match op {
                    ArithOp::Add => 0,
                    ArithOp::Sub => 1,
                    ArithOp::Mul => 2,
                    ArithOp::Div => 3,
                    ArithOp::Rem => 4,
                    ArithOp::WrappingAdd => 5,
                    ArithOp::WrappingSub => 6,
                    ArithOp::WrappingMul => 7,
                    ArithOp::BitAnd => 8,
                    ArithOp::BitOr => 9,
                    ArithOp::BitXor => 10,
                    ArithOp::ShiftLeft => 11,
                    ArithOp::ShiftRight => 12,
                });
                self.var(*x);
                self.var(*y);
                self.at(*at);
            }
            Value::Neg(var, at) => {
                self.byte(13);
                self.var(*var);
                self.at(*at);
            }
            Value::Not(var) => {
                self.byte(14);
                self.var(*var);
            }
            Value::Compare(op, x, y) => {
                self.byte(15);
                self.byte(match op {
                    CmpOp::Eq => 0,
                    CmpOp::Ne => 1,
                    CmpOp::Lt => 2,
                    CmpOp::Le => 3,
                    CmpOp::Gt => 4,
                    CmpOp::Ge => 5,
                });
                self.var(*x);
                self.var(*y);
            }
            Value::Global(id) => {
                self.byte(16);
                self.global(*id);
            }
            Value::IntToFloat(var) => {
                self.byte(17);
                self.var(*var);
            }
            Value::IntToInt(var) => {
                self.byte(18);
                self.var(*var);
            }
            Value::Field(var, slot) => {
                self.byte(19);
                self.var(*var);
                self.number(*slot);
            }
            Value::Peek(var, slot) => {
                self.byte(20);
                self.var(*var);
                self.number(*slot);
            }
            Value::Unbox(var) => {
                self.byte(27);
                self.var(*var);
            }
            Value::Length(var) => {
                self.byte(21);
                self.var(*var);
            }
            Value::Element(array, index) => {
                self.byte(22);
                self.var(*array);
                self.var(*index);
            }
            Value::PeekElement(array, index) => {
                self.byte(23);
                self.var(*array);
                self.var(*index);
            }
            Value::CoverCounters => self.byte(24),
            Value::Table(id) => {
                self.byte(25);
                self.refer(Ref::Table(*id));
            }
            Value::Part(var, index) => {
                self.byte(26);
                self.var(*var);
                self.number(*index);
            }
        }
    }

    fn constant(&mut self, c: &Const) {
        match c {
            Const::Int(n) => {
                self.byte(0);
                self.out.extend_from_slice(&n.to_le_bytes());
            }
            Const::Float(x) => {
                self.byte(1);
                self.out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
            Const::Bool(v) => {
                self.byte(2);
                self.byte(u8::from(*v));
            }
            Const::Char(c) => {
                self.byte(3);
                self.number(*c as u32);
            }
            Const::Unit => self.byte(4),
            Const::Str(id) => {
                // A short string is in the code itself (D131); of another
                // the code holds the address only.
                let text = &self.program.strings[id.0 as usize];
                match hex_runtime::string::inline_word(text) {
                    Some(_) => {
                        self.byte(5);
                        self.text(text);
                    }
                    None => {
                        self.byte(6);
                        self.refer(Ref::String(*id));
                    }
                }
            }
        }
    }
}
