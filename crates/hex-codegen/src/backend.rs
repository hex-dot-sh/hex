//! The Cranelift backend (T36): an object file for the host, x86-64 Linux
//! or arm64 macOS, which `hex build` links with `libhex_runtime.a` (T37).
//!
//! Hex functions use Cranelift's `tail` calling convention, so tail calls
//! never grow the stack (§5, T39); `hex_main`, the drop functions and the
//! runtime use the platform's C convention. `unit` values take no register
//! and are left out of signatures.
//!
//! Objects follow the layout of `hex-runtime`: a variant is the header,
//! its tag as a `u64`, then one 8-byte slot per field (16 bytes for 128-bit
//! integers). String literals are static objects in read-only data.

use std::collections::HashMap;

use cranelift_codegen::ir::{
    types, AbiParam, InstBuilder, MemFlagsData, Signature, Type as ClifType, UserFuncName,
};
use cranelift_codegen::isa::{CallConv, OwnedTargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::Context;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, DataId, FuncId as ClifFunc, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};
use hex_runtime::object::{HEADER_SIZE, STATIC_RC};

use crate::ir::{Const, Conv, Program, Stmt, Ty, Value, VarId};

/// Where the tag of a variant object is.
const TAG_OFFSET: i32 = HEADER_SIZE as i32;

/// Where the fields of a variant object start.
const FIELDS_OFFSET: i32 = TAG_OFFSET + 8;

/// How much to optimize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    /// Quick to compile, for `hex build` and `hex dev`.
    None,
    /// `--release` in M1 (D19).
    Speed,
}

/// The object file for `program`, for the machine the compiler runs on.
pub fn object(program: &Program, name: &str, opt: Opt) -> Result<Vec<u8>, String> {
    let isa = host_isa(opt)?;
    let builder = ObjectBuilder::new(isa, name, cranelift_module::default_libcall_names())
        .map_err(|e| e.to_string())?;
    let mut backend = Backend {
        module: ObjectModule::new(builder),
        functions: Vec::new(),
        strings: Vec::new(),
        runtime: HashMap::new(),
    };
    backend.declare(program)?;
    for (index, function) in program.functions.iter().enumerate() {
        backend
            .define(program, index)
            .map_err(|e| format!("cannot compile `{}`: {e}", function.name))?;
    }
    if let Some(entry) = program
        .functions
        .iter()
        .position(|f| f.export == Some("hex_main"))
    {
        backend.c_main(entry)?;
    }
    let product = backend.module.finish();
    product.emit().map_err(|e| e.to_string())
}

fn host_isa(opt: Opt) -> Result<OwnedTargetIsa, String> {
    let mut flags = settings::builder();
    let level = match opt {
        Opt::None => "none",
        Opt::Speed => "speed",
    };
    flags.set("opt_level", level).map_err(|e| e.to_string())?;
    // Position-independent code, which macOS requires and Linux prefers.
    flags.set("is_pic", "true").map_err(|e| e.to_string())?;
    flags
        .set("preserve_frame_pointers", "true")
        .map_err(|e| e.to_string())?;
    let isa = cranelift_native::builder().map_err(|e| e.to_string())?;
    isa.finish(settings::Flags::new(flags))
        .map_err(|e| e.to_string())
}

struct Backend {
    module: ObjectModule,
    /// The Cranelift function of each IR function.
    functions: Vec<ClifFunc>,
    /// The data object of each string literal.
    strings: Vec<DataId>,
    /// The runtime functions declared so far, by symbol.
    runtime: HashMap<&'static str, ClifFunc>,
}

/// The Cranelift type of a value, or `None` for `unit`.
fn clif_type(ty: Ty, pointer: ClifType) -> Option<ClifType> {
    Some(match ty {
        Ty::Int { bits: 8, .. } | Ty::Bool => types::I8,
        Ty::Int { bits: 16, .. } => types::I16,
        Ty::Int { bits: 32, .. } | Ty::Char => types::I32,
        Ty::Int { bits: 128, .. } => types::I128,
        Ty::Int { .. } => types::I64,
        Ty::F32 => types::F32,
        Ty::F64 => types::F64,
        Ty::Unit => return None,
        Ty::Obj => pointer,
    })
}

/// The size of a field slot in an object.
fn slot_size(ty: Ty) -> i32 {
    match ty {
        Ty::Int { bits: 128, .. } => 16,
        _ => 8,
    }
}

impl Backend {
    fn pointer(&self) -> ClifType {
        self.module.target_config().pointer_type()
    }

    fn call_conv(&self, conv: Conv) -> CallConv {
        match conv {
            Conv::Hex => CallConv::Tail,
            Conv::C => self.module.isa().default_call_conv(),
        }
    }

    fn signature(&self, params: &[Ty], ret: Ty, conv: Conv) -> Signature {
        let pointer = self.pointer();
        let mut signature = Signature::new(self.call_conv(conv));
        for ty in params {
            if let Some(t) = clif_type(*ty, pointer) {
                signature.params.push(AbiParam::new(t));
            }
        }
        if let Some(t) = clif_type(ret, pointer) {
            signature.returns.push(AbiParam::new(t));
        }
        signature
    }

    /// Declares every function and string literal, so any of them can be
    /// referred to.
    fn declare(&mut self, program: &Program) -> Result<(), String> {
        for (index, function) in program.functions.iter().enumerate() {
            let params: Vec<Ty> = function
                .params
                .iter()
                .map(|p| function.vars[p.0 as usize])
                .collect();
            let signature = self.signature(&params, function.ret, function.conv);
            let (name, linkage) = match function.export {
                Some(symbol) => (symbol.to_string(), Linkage::Export),
                None => (symbol_name(index, &function.name), Linkage::Local),
            };
            let id = self
                .module
                .declare_function(&name, linkage, &signature)
                .map_err(|e| e.to_string())?;
            self.functions.push(id);
        }
        for (index, text) in program.strings.iter().enumerate() {
            let id = self
                .module
                .declare_data(&format!("hx_str{index}"), Linkage::Local, false, false)
                .map_err(|e| e.to_string())?;
            let mut bytes = Vec::with_capacity(HEADER_SIZE + 8 + text.len());
            bytes.extend_from_slice(&STATIC_RC.to_le_bytes());
            // A static object is never freed, so its size and drop function
            // are never read.
            bytes.extend_from_slice(&0u64.to_le_bytes());
            bytes.extend_from_slice(&0u64.to_le_bytes());
            bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
            bytes.extend_from_slice(text.as_bytes());
            let mut data = DataDescription::new();
            data.define(bytes.into_boxed_slice());
            data.set_align(8);
            self.module
                .define_data(id, &data)
                .map_err(|e| e.to_string())?;
            self.strings.push(id);
        }
        Ok(())
    }

    /// The runtime function `symbol`, declared the first time.
    fn runtime(
        &mut self,
        symbol: &'static str,
        params: &[Ty],
        ret: Ty,
    ) -> Result<ClifFunc, String> {
        if let Some(id) = self.runtime.get(symbol) {
            return Ok(*id);
        }
        let signature = self.signature(params, ret, Conv::C);
        let id = self
            .module
            .declare_function(symbol, Linkage::Import, &signature)
            .map_err(|e| e.to_string())?;
        self.runtime.insert(symbol, id);
        Ok(id)
    }

    /// The C `main`: `hex_start(argc, argv, hex_main)`, which runs the
    /// program (see `hex-runtime`).
    fn c_main(&mut self, entry: usize) -> Result<(), String> {
        let pointer = self.pointer();
        let call_conv = self.module.isa().default_call_conv();
        let mut signature = Signature::new(call_conv);
        signature.params.push(AbiParam::new(types::I32));
        signature.params.push(AbiParam::new(pointer));
        signature.returns.push(AbiParam::new(types::I32));
        let main = self
            .module
            .declare_function("main", Linkage::Export, &signature)
            .map_err(|e| e.to_string())?;
        let mut start = signature.clone();
        start.params.push(AbiParam::new(pointer));
        let start = self
            .module
            .declare_function("hex_start", Linkage::Import, &start)
            .map_err(|e| e.to_string())?;

        let mut context = Context::new();
        context.func.signature = signature;
        let mut builder_context = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let block = b.create_block();
        b.append_block_params_for_function_params(block);
        b.switch_to_block(block);
        b.seal_block(block);
        let (argc, argv) = (b.block_params(block)[0], b.block_params(block)[1]);
        let hex_main = self
            .module
            .declare_func_in_func(self.functions[entry], b.func);
        let hex_main = b.ins().func_addr(pointer, hex_main);
        let start = self.module.declare_func_in_func(start, b.func);
        let call = b.ins().call(start, &[argc, argv, hex_main]);
        let status = b.inst_results(call)[0];
        b.ins().return_(&[status]);
        b.finalize(self.module.target_config());
        self.module
            .define_function(main, &mut context)
            .map_err(|e| format!("{e:?}"))
    }

    fn define(&mut self, program: &Program, index: usize) -> Result<(), String> {
        let function = &program.functions[index];
        let pointer = self.pointer();
        let params: Vec<Ty> = function
            .params
            .iter()
            .map(|p| function.vars[p.0 as usize])
            .collect();
        let mut context = Context::new();
        context.func.signature = self.signature(&params, function.ret, function.conv);
        context.func.name = UserFuncName::user(0, index as u32);

        // Runtime functions this body calls, declared before building.
        let obj = [Ty::Obj];
        let mut needed: Vec<(&'static str, Vec<Ty>, Ty)> = vec![
            ("hex_inc", obj.to_vec(), Ty::Unit),
            ("hex_dec", obj.to_vec(), Ty::Unit),
            (
                "hex_alloc",
                vec![
                    Ty::Int {
                        bits: 64,
                        signed: false,
                    },
                    Ty::Obj,
                ],
                Ty::Obj,
            ),
        ];
        for stmt in &function.body {
            if let Stmt::Let(var, Value::Runtime(symbol, args)) = stmt {
                let tys = args.iter().map(|a| function.vars[a.0 as usize]).collect();
                needed.push((symbol, tys, function.vars[var.0 as usize]));
            }
        }
        let mut runtime = HashMap::new();
        for (symbol, params, ret) in needed {
            runtime.insert(symbol, self.runtime(symbol, &params, ret)?);
        }

        let mut builder_context = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        b.seal_block(entry);

        let mut values: HashMap<VarId, cranelift_codegen::ir::Value> = HashMap::new();
        let block_params = b.block_params(entry).to_vec();
        let mut next = block_params.into_iter();
        for p in &function.params {
            if clif_type(function.vars[p.0 as usize], pointer).is_some() {
                values.insert(*p, next.next().expect("a parameter per value"));
            }
        }
        let get = |values: &HashMap<VarId, cranelift_codegen::ir::Value>, var: &VarId| {
            values.get(var).copied()
        };
        let func_ref = |b: &mut FunctionBuilder, module: &mut ObjectModule, id: ClifFunc| {
            module.declare_func_in_func(id, b.func)
        };
        let flags = MemFlagsData::trusted();

        for stmt in &function.body {
            match stmt {
                Stmt::Let(var, value) => {
                    let ty = function.vars[var.0 as usize];
                    let result = match value {
                        Value::Const(c) => match (c, clif_type(ty, pointer)) {
                            (Const::Unit, _) | (_, None) => None,
                            (Const::Int(n), Some(t)) if t == types::I128 => {
                                let low = b.ins().iconst(types::I64, *n as i64);
                                let high = b.ins().iconst(types::I64, (*n >> 64) as i64);
                                Some(b.ins().iconcat(low, high))
                            }
                            (Const::Int(n), Some(t)) => Some(b.ins().iconst(t, *n as i64)),
                            (Const::Float(x), Some(types::F32)) => {
                                Some(b.ins().f32const(*x as f32))
                            }
                            (Const::Float(x), Some(_)) => Some(b.ins().f64const(*x)),
                            (Const::Bool(v), Some(t)) => Some(b.ins().iconst(t, i64::from(*v))),
                            (Const::Char(c), Some(t)) => Some(b.ins().iconst(t, *c as i64)),
                            (Const::Str(id), Some(t)) => {
                                let data = self.strings[id.0 as usize];
                                let gv = self.module.declare_data_in_func(data, b.func);
                                Some(b.ins().symbol_value(t, gv))
                            }
                        },
                        Value::Call(callee, args) => {
                            let callee = self.functions[callee.0 as usize];
                            let f = func_ref(&mut b, &mut self.module, callee);
                            let args: Vec<_> =
                                args.iter().filter_map(|a| get(&values, a)).collect();
                            let call = b.ins().call(f, &args);
                            b.inst_results(call).first().copied()
                        }
                        Value::Runtime(symbol, args) => {
                            let f = func_ref(&mut b, &mut self.module, runtime[symbol]);
                            let args: Vec<_> =
                                args.iter().filter_map(|a| get(&values, a)).collect();
                            let call = b.ins().call(f, &args);
                            b.inst_results(call).first().copied()
                        }
                        Value::Construct { tag, fields, drop } => {
                            let tys: Vec<Ty> =
                                fields.iter().map(|f| function.vars[f.0 as usize]).collect();
                            let size =
                                FIELDS_OFFSET + tys.iter().map(|t| slot_size(*t)).sum::<i32>();
                            let size = b.ins().iconst(types::I64, i64::from(size));
                            let drop = match drop {
                                Some(id) => {
                                    let f = func_ref(
                                        &mut b,
                                        &mut self.module,
                                        self.functions[id.0 as usize],
                                    );
                                    b.ins().func_addr(pointer, f)
                                }
                                None => b.ins().iconst(pointer, 0),
                            };
                            let alloc = func_ref(&mut b, &mut self.module, runtime["hex_alloc"]);
                            let call = b.ins().call(alloc, &[size, drop]);
                            let object = b.inst_results(call)[0];
                            let tag = b.ins().iconst(types::I64, i64::from(*tag));
                            b.ins().store(flags, tag, object, TAG_OFFSET);
                            let mut offset = FIELDS_OFFSET;
                            for (field, ty) in fields.iter().zip(&tys) {
                                if let Some(v) = get(&values, field) {
                                    b.ins().store(flags, v, object, offset);
                                }
                                offset += slot_size(*ty);
                            }
                            Some(object)
                        }
                        Value::Tag(object) => {
                            let object = get(&values, object).expect("an object");
                            Some(b.ins().load(types::I32, flags, object, TAG_OFFSET))
                        }
                    };
                    if let Some(v) = result {
                        values.insert(*var, v);
                    }
                }
                Stmt::Inc(var) | Stmt::Dec(var) => {
                    let symbol = if matches!(stmt, Stmt::Inc(_)) {
                        "hex_inc"
                    } else {
                        "hex_dec"
                    };
                    let f = func_ref(&mut b, &mut self.module, runtime[symbol]);
                    let object = get(&values, var).expect("an object");
                    b.ins().call(f, &[object]);
                }
                Stmt::DecField(var, index) => {
                    let object = get(&values, var).expect("an object");
                    let offset = FIELDS_OFFSET + 8 * *index as i32;
                    // `index` counts 8-byte slots (see `Stmt::DecField`).
                    let field = b.ins().load(pointer, flags, object, offset);
                    let f = func_ref(&mut b, &mut self.module, runtime["hex_dec"]);
                    b.ins().call(f, &[field]);
                }
                Stmt::Return(var) => {
                    let result: Vec<_> = get(&values, var).into_iter().collect();
                    b.ins().return_(&result);
                }
            }
        }
        b.finalize(self.module.target_config());
        self.module
            .define_function(self.functions[index], &mut context)
            .map_err(|e| format!("{e:?}"))
    }
}

/// A local symbol for the IR function `index`: letters, digits and `_`.
fn symbol_name(index: usize, name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("hx{index}_{clean}")
}
