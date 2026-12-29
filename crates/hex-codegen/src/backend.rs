//! The Cranelift backend (T36): an object file for the host, x86-64 Linux
//! or arm64 macOS, which `hex build` links with `libhex_runtime.a` (T37).
//!
//! Every function starts by checking its task's stack and budget, and every
//! loop round by counting down the budget (D30, D46, T63). Drop functions
//! and `hex_main`, the C-convention ones, never switch tasks: the runtime
//! runs drop functions inside `hex_dec`, whose queue of objects to free is
//! per thread.
//!
//! Hex functions use Cranelift's `tail` calling convention, so tail calls
//! never grow the stack (§5, T39); `hex_main`, the drop functions and the
//! runtime use the platform's C convention. `unit` values take no register
//! and are left out of signatures.
//!
//! A panic records its message with the runtime, releases what the
//! function holds and calls `hex_unwind` (D22). Calls that may panic while
//! the function holds objects are `try_call`s, whose landing pads release
//! those objects and go on unwinding. `hex_code_table` lists every
//! function and landing pad for the runtime's unwinder.
//!
//! Objects follow the layout of `hex-runtime`: a variant is the header,
//! its tag as a `u64`, then one 8-byte slot per field (16 bytes for 128-bit
//! integers). String literals are static objects in read-only data.
//!
//! With a [`Cache`], a function compiled by an earlier build is taken from
//! it instead of compiled again (T95); the object file is the same.
//!
//! Functions are compiled on as many threads as the machine has (T451),
//! and the object file is the same on any number of them. Cranelift's
//! verifier runs in a debug `hex`, which the compiler's tests use, and
//! not in the release `hex` that users build with.

use crate::target::{Os, Target};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Mutex};

use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    types, AbiParam, AtomicRmwOp, BlockArg, ExceptionTableData, ExceptionTableItem, InstBuilder,
    MemFlagsData, SigRef, Signature, TrapCode, Type as ClifType, UserFuncName, Value as ClifValue,
};
use cranelift_codegen::ir::{Block, FuncRef, StackSlotData, StackSlotKind};
use cranelift_codegen::isa::{CallConv, OwnedTargetIsa, TargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::Context;
use cranelift_codegen::MachExceptionHandler;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{
    DataDescription, DataId, FuncId as ClifFunc, Linkage, Module, ModuleError, ModuleReloc,
    ModuleRelocTarget,
};
use cranelift_object::{ObjectBuilder, ObjectModule};
use hex_runtime::object::{HEADER_SIZE, SHARED, STATIC_RC};
use hex_runtime::task;

use crate::cache::{Cache, Taken};
use crate::ir::{
    Alloc, ArithOp, Charge, CmpOp, Const, Conv, FuncId, GlobalId, Location, Program, Stmt, StrId,
    Table, TableId, Ty, Value, VarId,
};
use crate::key::{self, Keyed, Ref};
use stored::{Name, Stored};

/// Where the tag of a variant object is.
const TAG_OFFSET: i32 = HEADER_SIZE as i32;

/// Where the fields of a variant object start.
const FIELDS_OFFSET: i32 = TAG_OFFSET + 8;

/// Where an object's size and drop function are.
const SIZE_OFFSET: i32 = std::mem::offset_of!(hex_runtime::object::Header, size) as i32;
const DROP_OFFSET: i32 = std::mem::offset_of!(hex_runtime::object::Header, drop) as i32;

/// Where an array's length and the address of its elements are.
const ARRAY_LEN: i32 = hex_runtime::array::LEN as i32;
const ARRAY_DATA: i32 = hex_runtime::array::DATA as i32;
const ARRAY_CAP: i32 = hex_runtime::array::CAP as i32;
const ARRAY_OWNER: i32 = hex_runtime::array::OWNER as i32;

/// How much to optimize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    /// Quick to compile, for `hex build` and `hex dev`.
    None,
    /// `--release` in M1 (D19).
    Speed,
}

mod stored;

/// The object file for `program`, for the machine the compiler runs on.
pub fn object(program: &Program, name: &str, opt: Opt) -> Result<Vec<u8>, String> {
    build(program, name, opt, None, Target::host())
}

/// The object file for `program` without optimizing, as [`object`] makes
/// it, taking from `cache` the functions it holds and adding the others.
pub fn object_cached(program: &Program, name: &str, cache: &mut Cache) -> Result<Vec<u8>, String> {
    build(program, name, Opt::None, Some(cache), Target::host())
}

/// [`object_cached`] for `target` (T141).
pub fn object_cached_for(
    program: &Program,
    name: &str,
    cache: &mut Cache,
    target: Target,
) -> Result<Vec<u8>, String> {
    build(program, name, Opt::None, Some(cache), target)
}

/// [`object_cached_for`] on `threads` threads, or as many as the machine
/// has when it is 0 (T451). The object is the same however many there are.
pub fn object_cached_on(
    program: &Program,
    name: &str,
    cache: &mut Cache,
    target: Target,
    threads: usize,
) -> Result<Vec<u8>, String> {
    let threads = match threads {
        0 => crate::threads::count(),
        n => n,
    };
    build_on(program, name, Opt::None, Some(cache), target, threads)
}

/// [`object`] on `threads` threads (T451).
pub fn object_on(
    program: &Program,
    name: &str,
    opt: Opt,
    threads: usize,
) -> Result<Vec<u8>, String> {
    build_on(program, name, opt, None, Target::host(), threads.max(1))
}

/// The stack of a thread that compiles functions: Cranelift's passes keep
/// their own work lists, so this is room to spare. It is only reserved.
const WORKER_STACK: usize = 32 << 20;

fn build(
    program: &Program,
    name: &str,
    opt: Opt,
    cache: Option<&mut Cache>,
    target: Target,
) -> Result<Vec<u8>, String> {
    build_on(program, name, opt, cache, target, crate::threads::count())
}

/// Builds the object, compiling functions on up to `threads` threads
/// (T451). Each function's key is looked up in the cache first (D406).
/// This thread then goes through the functions in order: one that the
/// cache has declares what it uses, and another is translated to CLIF,
/// which declares runtime functions and data in the module as it goes.
/// The other threads compile what it translated, and this thread defines
/// the compiled functions in their order. So symbols, code and the cache
/// do not depend on which thread compiled what, nor on what was in the
/// cache, and the first function that fails is the one reported, as on
/// one thread.
fn build_on(
    program: &Program,
    name: &str,
    opt: Opt,
    cache: Option<&mut Cache>,
    target: Target,
    threads: usize,
) -> Result<Vec<u8>, String> {
    let isa = isa_for(opt, target)?;
    let builder = ObjectBuilder::new(isa.clone(), name, cranelift_module::default_libcall_names())
        .map_err(|e| e.to_string())?;
    let mut backend = Backend {
        module: ObjectModule::new(builder),
        functions: Vec::new(),
        strings: Vec::new(),
        globals: Vec::new(),
        tables: Vec::new(),
        runtime: HashMap::new(),
        wide_orders: HashMap::new(),
        bytes: HashMap::new(),
        no_reuse: None,
        uses: Vec::new(),
        code: Vec::new(),
        cover: None,
    };
    backend.declare(program)?;
    backend.declare_common()?;
    let isa = &*isa;
    let count = program.functions.len();
    let mut slots: Vec<Slot> = Vec::with_capacity(count);
    slots.resize_with(count, Slot::default);
    let base = cache.as_ref().and_then(|_| key::base(isa));
    if let (Some(cache), Some(base)) = (&cache, &base) {
        let old = cache.old();
        crate::threads::each_on(threads, &mut slots, |index, slot| {
            let keyed = key::of(base, program, &program.functions[index]);
            slot.stored = (old.get(&keyed.key)).and_then(|blob| stored::read(blob, &keyed.refs));
            slot.keyed = Some(keyed);
        });
    }
    let missing = slots.iter().filter(|slot| slot.stored.is_none()).count();
    let threads = threads.clamp(1, missing.max(1));
    // The first function that could not be translated, if any.
    let mut failed = None;
    let mut each = |slots: &mut [Slot], work: &mut dyn FnMut(usize, ClifFunc, Context) -> bool| {
        for (index, slot) in slots.iter_mut().enumerate() {
            let id = backend.functions[index];
            let result = match slot.stored.take() {
                Some(stored) => backend.take(isa, program, index, stored).map(|code| {
                    slot.code = Some(Ok(code));
                    slot.hit = true;
                    true
                }),
                None => backend.translate(program, index).map(|context| {
                    slot.uses = std::mem::take(&mut backend.uses);
                    work(index, id, context)
                }),
            };
            match result {
                Ok(true) => {}
                Ok(false) => break,
                Err(e) => {
                    failed = Some((index, e));
                    break;
                }
            }
        }
    };
    let mut compiled = Vec::with_capacity(missing);
    if threads == 1 {
        each(&mut slots, &mut |index, id, context| {
            compiled.push((index, compile(isa, id, context)));
            true
        });
    } else {
        // A few functions wait for each thread, so none waits for this
        // one, and few are translated before they are compiled.
        let (work, jobs) = mpsc::sync_channel::<(usize, ClifFunc, Context)>(2 * threads);
        let jobs = Mutex::new(jobs);
        let (done, results) = mpsc::channel();
        std::thread::scope(|scope| -> Result<(), String> {
            for _ in 0..threads {
                let (jobs, done) = (&jobs, done.clone());
                std::thread::Builder::new()
                    .name("hex-compile".to_string())
                    .stack_size(WORKER_STACK)
                    .spawn_scoped(scope, move || loop {
                        let job = jobs.lock().map(|jobs| jobs.recv());
                        let Ok(Ok((index, id, context))) = job else {
                            break;
                        };
                        if done.send((index, compile(isa, id, context))).is_err() {
                            break;
                        }
                    })
                    .map_err(|e| format!("cannot start a thread to compile on: {e}"))?;
            }
            drop(done);
            // Sending fails when every thread stopped: one panicked, which
            // the scope passes on.
            each(&mut slots, &mut |index, id, context| {
                work.send((index, id, context)).is_ok()
            });
            // Taken by value, so it is dropped on every way out of here
            // and the threads stop asking for more.
            drop(work);
            compiled.extend(results);
            Ok(())
        })?;
    }
    for (index, code) in compiled {
        slots[index].code = Some(code);
    }
    if base.is_some() {
        let names = backend.names();
        crate::threads::each_on(threads, &mut slots, |_, slot| {
            if let (false, Some(keyed), Some(Ok(code))) = (slot.hit, &slot.keyed, &slot.code) {
                slot.blob = stored::write(code, &slot.uses, &keyed.refs, &names);
            }
        });
    }
    let mut taken = Vec::new();
    for (index, slot) in slots.into_iter().enumerate() {
        let defined = match (slot.code, &failed) {
            (Some(code), _) => code.and_then(|code| backend.define(index, code)),
            (None, Some((at, e))) if *at == index => Err(e.clone()),
            (None, _) => unreachable!("every function before the one that failed is compiled"),
        };
        defined.map_err(|e| format!("cannot compile `{}`: {e}", program.functions[index].name))?;
        if let Some(Keyed { key, .. }) = slot.keyed {
            taken.push(Taken {
                hit: slot.hit.then_some(key),
                new: slot.blob.map(|blob| (key, blob)),
            });
        }
    }
    if let Some(cache) = cache {
        for taken in taken {
            cache.record(taken);
        }
    }
    let table = backend.code_table()?;
    let exported = |symbol| {
        program
            .functions
            .iter()
            .position(|f| f.export == Some(symbol))
    };
    if let (Some(entry), Some(release)) = (exported("hex_main"), exported("hex_release_globals")) {
        backend.c_main(entry, release, table)?;
    }
    let product = backend.module.finish();
    product.emit().map_err(|e| e.to_string())
}

/// What is known of one function as an object is built.
#[derive(Default)]
struct Slot<'a> {
    /// Its key, when the build has a cache.
    keyed: Option<Keyed>,
    /// What the cache has of it, until it is turned into `code`.
    stored: Option<Stored<'a>>,
    /// Whether `code` is from the cache.
    hit: bool,
    code: Option<Result<Code<'a>, String>>,
    /// What it uses, when it was translated.
    uses: Vec<Use>,
    /// What the cache will keep of it, when it was compiled.
    blob: Option<Vec<u8>>,
}

/// Cranelift's ISA for `target`: the host's own processor, or the
/// baseline of the target's (T141).
fn isa_for(opt: Opt, target: Target) -> Result<OwnedTargetIsa, String> {
    let mut flags = settings::builder();
    let level = match opt {
        Opt::None => "none",
        Opt::Speed => "speed",
    };
    flags.set("opt_level", level).map_err(|e| e.to_string())?;
    // Position-independent code, which macOS requires and Linux prefers.
    flags.set("is_pic", "true").map_err(|e| e.to_string())?;
    // The verifier checks what this crate translates; the compiler's own
    // tests run it, on a debug `hex`, and a user's build skips it (T451).
    let verify = if cfg!(debug_assertions) {
        "true"
    } else {
        "false"
    };
    flags
        .set("enable_verifier", verify)
        .map_err(|e| e.to_string())?;
    flags
        .set("preserve_frame_pointers", "true")
        .map_err(|e| e.to_string())?;
    // Rust's `extern "C"` passes `i128` the way LLVM does. On x86-64,
    // Cranelift panics on an `i128` argument or return unless this is set
    // (T56a). Calls between Hex functions use the `tail` convention and
    // are unaffected.
    flags
        .set("enable_llvm_abi_extensions", "true")
        .map_err(|e| e.to_string())?;
    // A large frame touches the stack at each step of this many bytes, so
    // none passes the guard below the stack untouched (D428). A stack on
    // Windows grows page by page as it is touched, so there it is each of
    // the frame's pages (D398).
    let step = match target.os {
        Os::Windows => 4 << 10,
        _ => task::PROBE_STEP,
    };
    flags
        .set("enable_probestack", "true")
        .and_then(|()| flags.set("probestack_strategy", "inline"))
        .and_then(|()| flags.set("probestack_size_log2", &step.ilog2().to_string()))
        .map_err(|e| e.to_string())?;
    let isa = if target.native {
        cranelift_native::builder().map_err(|e| e.to_string())?
    } else {
        cranelift_codegen::isa::lookup_by_name(target.rust_triple()).map_err(|e| e.to_string())?
    };
    isa.finish(settings::Flags::new(flags))
        .map_err(|e| e.to_string())
}

struct Backend {
    module: ObjectModule,
    /// The Cranelift function of each IR function.
    functions: Vec<ClifFunc>,
    /// The data object of each string literal.
    strings: Vec<DataId>,
    /// The storage of each top-level value; `None` for a `unit`.
    globals: Vec<Option<DataId>>,
    /// The data object of each table of constants (T256).
    tables: Vec<DataId>,
    /// The coverage counters of `hex test -cover` (T164), if any.
    cover: Option<DataId>,
    /// The runtime functions declared so far, by symbol.
    runtime: HashMap<&'static str, ClifFunc>,
    /// Those whose parameters go in another order ([`Backend::wide_order`]).
    wide_orders: HashMap<&'static str, Vec<Option<usize>>>,
    /// Read-only bytes for panic messages and file names.
    bytes: HashMap<String, DataId>,
    /// The static object a token with no memory is (T84), once used.
    no_reuse: Option<DataId>,
    /// What the function translated last uses, in order.
    uses: Vec<Use>,
    /// Each function defined so far, with its size and its landing pads:
    /// the offsets of the return address and the pad, and the distance
    /// from the frame pointer down to the stack pointer at the call.
    code: Vec<(ClifFunc, u32, Vec<[u32; 3]>)>,
}

/// Data that is defined when a function first uses it, and so numbered in
/// that order: a function taken from the cache defines it as well.
#[derive(Clone, Debug, PartialEq)]
enum Use {
    /// [`Backend::bytes`].
    Bytes(String),
    /// [`Backend::no_reuse`].
    NoReuse,
}

/// A function's machine code, compiled on any thread or from the cache,
/// for [`Backend::define`].
struct Code<'a> {
    bytes: Cow<'a, [u8]>,
    alignment: u64,
    relocs: Vec<ModuleReloc>,
    /// Its size, and its landing pads as [`Backend::code`] lists them.
    size: u32,
    pads: Vec<[u32; 3]>,
}

impl Code<'_> {
    /// All of it, to compare two.
    fn described(&self) -> impl PartialEq + std::fmt::Debug + '_ {
        let relocs: Vec<_> = (self.relocs.iter())
            .map(|r| (r.offset, r.kind, format!("{:?}", r.name), r.addend))
            .collect();
        (&self.bytes, self.alignment, relocs, self.size, &self.pads)
    }
}

/// Compiles the function translated in `context` as `id`, on whichever
/// thread calls it.
fn compile(
    isa: &dyn TargetIsa,
    id: ClifFunc,
    mut context: Context,
) -> Result<Code<'static>, String> {
    // What `define_function` reports.
    context
        .compile(isa, &mut ControlPlane::default())
        .map_err(|e| format!("{:?}", ModuleError::from(e)))?;
    let compiled = context.compiled_code().expect("compiled just now");
    let mut pads = Vec::new();
    for site in compiled.buffer.call_sites() {
        for handler in site.exception_handlers {
            if let MachExceptionHandler::Default(pad) = handler {
                let frame = site
                    .frame_offset
                    .ok_or("a landing pad without a frame offset")?;
                pads.push([site.ret_addr, pad.as_offset(), frame]);
            }
        }
    }
    Ok(Code {
        bytes: Cow::Owned(compiled.buffer.data().to_vec()),
        alignment: compiled.buffer.min_alignment as u64,
        relocs: compiled
            .buffer
            .relocs()
            .iter()
            .map(|reloc| ModuleReloc::from_mach_reloc(reloc, &context.func, id))
            .collect(),
        size: compiled.code_info().total_size,
        pads,
    })
}

/// Where a call goes: a function, or the code address of a closure.
enum Callee {
    Direct(FuncRef),
    Indirect(SigRef, ClifValue),
}

/// The Cranelift type of a value, or `None` for `unit`.
fn is_wide(param: &AbiParam) -> bool {
    param.value_type == types::I128
}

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

/// The size of an array element stored as `ty`: its natural size (§7).
pub(crate) fn element_size(ty: Ty) -> u32 {
    match ty {
        Ty::Int { bits, .. } => u32::from(bits) / 8,
        Ty::Bool => 1,
        Ty::Char | Ty::F32 => 4,
        Ty::F64 | Ty::Obj => 8,
        Ty::Unit => 0,
    }
}

/// The bytes of a table of constants (T256), each element stored as an
/// array stores it, and where a string literal's static object goes: an
/// address the linker writes, at that offset, of the string's object.
pub(crate) fn table_bytes(program: &Program, table: &Table) -> (Vec<u8>, Vec<(usize, StrId)>) {
    let size = element_size(table.ty) as usize;
    let mut bytes = Vec::with_capacity(size * table.elements.len());
    let mut strings = Vec::new();
    for element in &table.elements {
        let at = bytes.len();
        match (element, table.ty) {
            (Const::Str(id), _) => {
                let text = program.strings[id.0 as usize].as_slice();
                match hex_runtime::string::inline_word(text) {
                    // A short string is its value (D131).
                    Some(word) => bytes.extend_from_slice(&word.to_le_bytes()),
                    None => {
                        strings.push((at, *id));
                        bytes.extend_from_slice(&0u64.to_le_bytes());
                    }
                }
            }
            (Const::Float(x), Ty::F32) => bytes.extend_from_slice(&(*x as f32).to_le_bytes()),
            (Const::Float(x), _) => bytes.extend_from_slice(&x.to_le_bytes()),
            (Const::Int(n), _) => bytes.extend_from_slice(&n.to_le_bytes()[..size]),
            (Const::Bool(b), _) => bytes.push(u8::from(*b)),
            (Const::Char(c), _) => bytes.extend_from_slice(&u32::from(*c).to_le_bytes()),
            (Const::Unit, _) => {}
        }
        debug_assert_eq!(bytes.len(), at + size, "an element of its type's size");
    }
    (bytes, strings)
}

/// The size of a field slot in an object.
fn slot_size(ty: Ty) -> i32 {
    match ty {
        Ty::Int { bits: 128, .. } => 16,
        _ => 8,
    }
}

impl Backend {
    /// The static object a token with no memory is (T84): never freed,
    /// never counted, and never unique.
    fn no_reuse(&mut self) -> DataId {
        self.used(|used| matches!(used, Use::NoReuse), || Use::NoReuse);
        if let Some(id) = self.no_reuse {
            return id;
        }
        let id = self
            .module
            .declare_data("hx_no_reuse", Linkage::Local, false, false)
            .expect("a new symbol");
        let mut bytes = Vec::with_capacity(HEADER_SIZE);
        bytes.extend_from_slice(&STATIC_RC.to_le_bytes());
        bytes.resize(HEADER_SIZE, 0);
        let mut data = DataDescription::new();
        data.define(bytes.into_boxed_slice());
        data.set_align(8);
        self.module.define_data(id, &data).expect("defined once");
        self.no_reuse = Some(id);
        id
    }

    fn pointer(&self) -> ClifType {
        self.module.target_config().pointer_type()
    }

    fn call_conv(&self, conv: Conv) -> CallConv {
        match conv {
            Conv::Hex => CallConv::Tail,
            Conv::C => self.module.isa().default_call_conv(),
        }
    }

    fn signature(&self, params: &[Ty], ret: Ty, parts: &[Ty], conv: Conv) -> Signature {
        let pointer = self.pointer();
        let mut signature = Signature::new(self.call_conv(conv));
        // The runtime's functions with 128-bit numbers (`wide_abi` in
        // `hex-ffi`).
        let wide = |ty: &Ty| matches!(ty, Ty::Int { bits: 128, .. });
        if signature.call_conv == CallConv::WindowsFastcall
            && (wide(&ret) || params.iter().any(wide))
        {
            signature.call_conv = CallConv::SystemV;
        }
        // Across the C convention a narrow integer or `bool` is extended by
        // the caller, as arm64 macOS asks and as rustc assumes for an
        // exported Rust function (T108); the LLVM backend does the same.
        let param = |ty: Ty, t: types::Type| {
            let param = AbiParam::new(t);
            match (conv, ty) {
                (
                    Conv::C,
                    Ty::Bool
                    | Ty::Int {
                        bits: 8 | 16,
                        signed: false,
                    },
                ) => param.uext(),
                (
                    Conv::C,
                    Ty::Int {
                        bits: 8 | 16,
                        signed: true,
                    },
                ) => param.sext(),
                _ => param,
            }
        };
        for ty in params {
            if let Some(t) = clif_type(*ty, pointer) {
                signature.params.push(param(*ty, t));
            }
        }
        for ty in std::iter::once(&ret).chain(parts) {
            if let Some(t) = clif_type(*ty, pointer) {
                signature.returns.push(param(*ty, t));
            }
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
            let signature = self.signature(&params, function.ret, &function.parts, function.conv);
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
            bytes.extend_from_slice(text);
            let mut data = DataDescription::new();
            data.define(bytes.into_boxed_slice());
            data.set_align(8);
            self.module
                .define_data(id, &data)
                .map_err(|e| e.to_string())?;
            self.strings.push(id);
        }
        for (index, table) in program.tables.iter().enumerate() {
            let id = self
                .module
                .declare_data(&format!("hx_table{index}"), Linkage::Local, false, false)
                .map_err(|e| e.to_string())?;
            let (bytes, strings) = table_bytes(program, table);
            let mut data = DataDescription::new();
            data.define(bytes.into_boxed_slice());
            data.set_align(8);
            for (at, string) in strings {
                let object = self.strings[string.0 as usize];
                let object = self.module.declare_data_in_data(object, &mut data);
                data.write_data_addr(at as u32, object, 0);
            }
            self.module
                .define_data(id, &data)
                .map_err(|e| e.to_string())?;
            self.tables.push(id);
        }
        for (index, (name, ty)) in program.globals.iter().enumerate() {
            if *ty == Ty::Unit {
                self.globals.push(None);
                continue;
            }
            let clean: String = name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let id = self
                .module
                .declare_data(&format!("hg{index}_{clean}"), Linkage::Local, true, false)
                .map_err(|e| e.to_string())?;
            let mut data = DataDescription::new();
            data.define_zeroinit(slot_size(*ty) as usize);
            data.set_align(16);
            self.module
                .define_data(id, &data)
                .map_err(|e| e.to_string())?;
            self.globals.push(Some(id));
        }
        if let Some(cover) = program.cover {
            let id = self
                .module
                .declare_data("hx_cover", Linkage::Local, true, false)
                .map_err(|e| e.to_string())?;
            let mut data = DataDescription::new();
            data.define_zeroinit(4 * cover.counters.max(1) as usize);
            data.set_align(8);
            self.module
                .define_data(id, &data)
                .map_err(|e| e.to_string())?;
            self.cover = Some(id);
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
        // `hex_unwind` takes the `tail` convention, so a call to it clobbers
        // every register, as the unwinder expects (see `hex_runtime::unwind`).
        let conv = if symbol == "hex_unwind" {
            Conv::Hex
        } else {
            Conv::C
        };
        let mut signature = self.signature(params, ret, &[], conv);
        if conv == Conv::C {
            if let Some(order) = self.wide_order(&signature) {
                let given = std::mem::take(&mut signature.params);
                (signature.params).extend(order.iter().map(|at| match at {
                    Some(at) => given[*at],
                    None => AbiParam::new(types::I64),
                }));
                self.wide_orders.insert(symbol, order);
            }
        }
        let id = self
            .module
            .declare_function(symbol, Linkage::Import, &signature)
            .map_err(|e| e.to_string())?;
        self.runtime.insert(symbol, id);
        Ok(id)
    }

    /// The order to give Cranelift the parameters of the C function
    /// `signature` in, `None` for one that is only there to fill a register;
    /// or `None` when it is their own.
    ///
    /// A 128-bit integer that finds one integer register left goes on the
    /// stack whole, and what the next parameter gets is then not what the
    /// platform says: on arm64 the last register stays empty, and Cranelift
    /// uses it; on x86-64 it is used, and Cranelift leaves it empty.
    fn wide_order(&self, signature: &Signature) -> Option<Vec<Option<usize>>> {
        let arm64 = self.module.isa().name() == "aarch64";
        let registers = if arm64 { 8 } else { 6 };
        // On Apple's a pair may start at an odd register.
        let even = arm64 && signature.call_conv != CallConv::AppleAarch64;
        let params = &signature.params;
        if !params.iter().any(is_wide) {
            return None;
        }
        let mut order = Vec::new();
        let mut taken = HashSet::new();
        let mut used = 0;
        for (at, param) in params.iter().enumerate() {
            if !taken.insert(at) {
                continue;
            }
            if is_wide(param) {
                if used + 1 == registers {
                    if arm64 {
                        order.push(None);
                    } else {
                        let next = (at + 1..params.len())
                            .find(|i| params[*i].value_type.is_int() && !is_wide(&params[*i]));
                        order.extend(next.filter(|i| taken.insert(*i)).map(Some));
                    }
                    used = registers;
                } else if used < registers {
                    used += if even { used % 2 } else { 0 } + 2;
                }
            } else if param.value_type.is_int() {
                used = registers.min(used + 1);
            }
            order.push(Some(at));
        }
        let own = order.iter().copied().eq((0..params.len()).map(Some));
        (!own).then_some(order)
    }

    /// `x op y` on numbers of type `ty`; integer operations panic at `at`
    /// on overflow and division by zero (§2, D17).
    #[allow(clippy::too_many_arguments)]
    fn arith(
        &mut self,
        b: &mut FunctionBuilder,
        op: ArithOp,
        ty: Ty,
        x: ClifValue,
        y: ClifValue,
        at: &Location,
        held: &[ClifValue],
    ) -> ClifValue {
        let signed = match ty {
            Ty::F32 | Ty::F64 => return self.float_arith(b, op, ty, x, y),
            Ty::Int { signed, .. } => signed,
            _ => false,
        };
        let t = b.func.dfg.value_type(x);
        let overflow = "integer overflow";
        match op {
            ArithOp::WrappingAdd => b.ins().iadd(x, y),
            ArithOp::WrappingSub => b.ins().isub(x, y),
            ArithOp::WrappingMul => b.ins().imul(x, y),
            ArithOp::BitAnd => b.ins().band(x, y),
            ArithOp::BitOr => b.ins().bor(x, y),
            ArithOp::BitXor => b.ins().bxor(x, y),
            ArithOp::ShiftLeft => b.ins().ishl(x, y),
            ArithOp::ShiftRight if signed => b.ins().sshr(x, y),
            ArithOp::ShiftRight => b.ins().ushr(x, y),
            ArithOp::Mul if t == types::I128 => {
                // Cranelift checks multiplication only up to 64 bits.
                let symbol = if signed {
                    "hex_i128_mul_overflows"
                } else {
                    "hex_u128_mul_overflows"
                };
                let f = self
                    .module
                    .declare_func_in_func(self.runtime[symbol], b.func);
                let call = b.ins().call(f, &[x, y]);
                let of = b.inst_results(call)[0];
                self.panic_if(b, of, overflow, at, held);
                b.ins().imul(x, y)
            }
            ArithOp::Add | ArithOp::Sub | ArithOp::Mul => {
                let (result, of) = match (op, signed) {
                    (ArithOp::Add, true) => b.ins().sadd_overflow(x, y),
                    (ArithOp::Add, false) => b.ins().uadd_overflow(x, y),
                    (ArithOp::Sub, true) => b.ins().ssub_overflow(x, y),
                    (ArithOp::Sub, false) => b.ins().usub_overflow(x, y),
                    (_, true) => b.ins().smul_overflow(x, y),
                    (_, false) => b.ins().umul_overflow(x, y),
                };
                self.panic_if(b, of, overflow, at, held);
                result
            }
            ArithOp::Div | ArithOp::Rem => {
                let zero = b.ins().icmp_imm_s(IntCC::Equal, y, 0);
                self.panic_if(b, zero, "division by zero", at, held);
                if t == types::I128 {
                    return self.wide_divide(b, op, signed, x, y, at, held);
                }
                if !signed {
                    return match op {
                        ArithOp::Div => b.ins().udiv(x, y),
                        _ => b.ins().urem(x, y),
                    };
                }
                let minus_one = b.ins().icmp_imm_s(IntCC::Equal, y, -1);
                if op == ArithOp::Div {
                    // `MIN / -1` does not fit (D17).
                    let bits = t.bits();
                    let min = int_const(b, t, i128::MIN >> (128 - bits));
                    let is_min = b.ins().icmp(IntCC::Equal, x, min);
                    let both = b.ins().band(is_min, minus_one);
                    self.panic_if(b, both, overflow, at, held);
                    b.ins().sdiv(x, y)
                } else {
                    // `x % -1` is 0, and must not trap for `MIN`.
                    let one = int_const(b, t, 1);
                    let y = b.ins().select(minus_one, one, y);
                    b.ins().srem(x, y)
                }
            }
        }
    }

    /// `/` and `%` on 128-bit integers, through the runtime, after the
    /// check for zero.
    #[allow(clippy::too_many_arguments)]
    fn wide_divide(
        &mut self,
        b: &mut FunctionBuilder,
        op: ArithOp,
        signed: bool,
        x: ClifValue,
        y: ClifValue,
        at: &Location,
        held: &[ClifValue],
    ) -> ClifValue {
        if signed && op == ArithOp::Div {
            let min = int_const(b, types::I128, i128::MIN);
            let is_min = b.ins().icmp(IntCC::Equal, x, min);
            let minus_one = b.ins().icmp_imm_s(IntCC::Equal, y, -1);
            let both = b.ins().band(is_min, minus_one);
            self.panic_if(b, both, "integer overflow", at, held);
        }
        let symbol = match (op, signed) {
            (ArithOp::Div, true) => "hex_i128_div",
            (ArithOp::Div, false) => "hex_u128_div",
            (_, true) => "hex_i128_rem",
            (_, false) => "hex_u128_rem",
        };
        let f = self
            .module
            .declare_func_in_func(self.runtime[symbol], b.func);
        let call = b.ins().call(f, &[x, y]);
        b.inst_results(call)[0]
    }

    fn float_arith(
        &mut self,
        b: &mut FunctionBuilder,
        op: ArithOp,
        ty: Ty,
        x: ClifValue,
        y: ClifValue,
    ) -> ClifValue {
        match op {
            ArithOp::Add | ArithOp::WrappingAdd => b.ins().fadd(x, y),
            ArithOp::Sub | ArithOp::WrappingSub => b.ins().fsub(x, y),
            ArithOp::Mul | ArithOp::WrappingMul => b.ins().fmul(x, y),
            ArithOp::Div => b.ins().fdiv(x, y),
            ArithOp::BitAnd
            | ArithOp::BitOr
            | ArithOp::BitXor
            | ArithOp::ShiftLeft
            | ArithOp::ShiftRight => unreachable!("bit operations are on integers"),
            ArithOp::Rem => {
                let symbol = if ty == Ty::F32 {
                    "hex_f32_rem"
                } else {
                    "hex_float_rem"
                };
                let f = self
                    .module
                    .declare_func_in_func(self.runtime[symbol], b.func);
                let call = b.ins().call(f, &[x, y]);
                b.inst_results(call)[0]
            }
        }
    }

    /// Panics with `message` at `at` when `condition` is true, releasing
    /// the objects in `held`.
    #[allow(clippy::too_many_arguments)]
    fn panic_if(
        &mut self,
        b: &mut FunctionBuilder,
        condition: ClifValue,
        message: &str,
        at: &Location,
        held: &[ClifValue],
    ) {
        let pointer = self.pointer();
        let panic = b.create_block();
        let next = b.create_block();
        b.ins().brif(condition, panic, &[], next, &[]);
        b.switch_to_block(panic);
        b.set_cold_block(panic);
        b.seal_block(panic);
        let mut args = Vec::new();
        for text in [message, at.file.as_str()] {
            let data = self.bytes(text);
            let gv = self.module.declare_data_in_func(data, b.func);
            args.push(b.ins().symbol_value(pointer, gv));
            args.push(b.ins().iconst(types::I64, text.len() as i64));
        }
        args.push(b.ins().iconst(types::I32, i64::from(at.line)));
        args.push(b.ins().iconst(types::I32, i64::from(at.col)));
        let f = self
            .module
            .declare_func_in_func(self.runtime["hex_panic"], b.func);
        b.ins().call(f, &args);
        self.unwind(b, held);
        b.switch_to_block(next);
        b.seal_block(next);
    }

    /// After a panic is recorded: releases `held` and unwinds, which never
    /// returns.
    fn unwind(&mut self, b: &mut FunctionBuilder, held: &[ClifValue]) {
        let dec = self
            .module
            .declare_func_in_func(self.runtime["hex_dec"], b.func);
        for object in held {
            b.ins().call(dec, &[*object]);
        }
        let unwind = self
            .module
            .declare_func_in_func(self.runtime["hex_unwind"], b.func);
        b.ins().call(unwind, &[]);
        b.ins().trap(TrapCode::INTEGER_OVERFLOW);
    }

    /// `hex_code_table`, for the runtime's unwinder: the number of
    /// functions, four words for each (its address, its size, its first
    /// landing pad and how many it has), then three words for each landing
    /// pad (see `hex_runtime::unwind`).
    fn code_table(&mut self) -> Result<DataId, String> {
        let id = self
            .module
            .declare_data("hex_code_table", Linkage::Local, false, false)
            .map_err(|e| e.to_string())?;
        let code = std::mem::take(&mut self.code);
        let mut words: Vec<u64> = vec![code.len() as u64];
        let mut first = 0u64;
        for (_, size, pads) in &code {
            words.extend([0, u64::from(*size), first, pads.len() as u64]);
            first += pads.len() as u64;
        }
        for (_, _, pads) in &code {
            for pad in pads {
                words.extend(pad.iter().map(|w| u64::from(*w)));
            }
        }
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let mut data = DataDescription::new();
        data.define(bytes.into_boxed_slice());
        data.set_align(8);
        for (index, (func, _, _)) in code.iter().enumerate() {
            let f = self.module.declare_func_in_data(*func, &mut data);
            data.write_function_addr((8 + 32 * index) as u32, f);
        }
        self.module
            .define_data(id, &data)
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Notes something the function being translated uses, once.
    fn used(&mut self, is: impl Fn(&Use) -> bool, make: impl FnOnce() -> Use) {
        if !self.uses.iter().any(is) {
            self.uses.push(make());
        }
    }

    /// Read-only bytes of `text`, defined the first time.
    fn bytes(&mut self, text: &str) -> DataId {
        self.used(
            |used| matches!(used, Use::Bytes(t) if t == text),
            || Use::Bytes(text.to_string()),
        );
        if let Some(id) = self.bytes.get(text) {
            return *id;
        }
        let name = format!("hx_bytes{}", self.bytes.len());
        let id = self
            .module
            .declare_data(&name, Linkage::Local, false, false)
            .expect("names are unique");
        let mut data = DataDescription::new();
        data.define(text.as_bytes().to_vec().into_boxed_slice());
        self.module.define_data(id, &data).expect("defined once");
        self.bytes.insert(text.to_string(), id);
        id
    }

    /// The C `main`: `hex_start(argc, argv, hex_main, hex_release_globals,
    /// hex_code_table)`, which runs the program (see `hex-runtime`).
    fn c_main(&mut self, entry: usize, release: usize, table: DataId) -> Result<(), String> {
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
        start.params.extend([AbiParam::new(pointer); 3]);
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
        let release = self
            .module
            .declare_func_in_func(self.functions[release], b.func);
        let release = b.ins().func_addr(pointer, release);
        let table = self.module.declare_data_in_func(table, b.func);
        let table = b.ins().symbol_value(pointer, table);
        let start = self.module.declare_func_in_func(start, b.func);
        let call = b.ins().call(start, &[argc, argv, hex_main, release, table]);
        let status = b.inst_results(call)[0];
        b.ins().return_(&[status]);
        b.finalize(self.module.target_config());
        self.module
            .define_function(main, &mut context)
            .map_err(|e| format!("{e:?}"))
    }

    /// The code of function `index` that the cache has, after declaring
    /// what translating the function would have declared.
    fn take<'a>(
        &mut self,
        isa: &dyn TargetIsa,
        program: &Program,
        index: usize,
        stored: Stored<'a>,
    ) -> Result<Code<'a>, String> {
        let function = &program.functions[index];
        self.declare_called(function, &function.body)?;
        let uses: Vec<DataId> = (stored.uses.iter())
            .map(|used| match used {
                Use::Bytes(text) => self.bytes(text),
                Use::NoReuse => self.no_reuse(),
            })
            .collect();
        let relocs = (stored.relocs.iter())
            .map(|reloc| {
                let data = |id: DataId| ModuleRelocTarget::user(1, id.as_u32());
                let code = |id: ClifFunc| ModuleRelocTarget::user(0, id.as_u32());
                let name = match &reloc.target {
                    stored::Target::Ref(Ref::Function(id)) => code(self.functions[id.0 as usize]),
                    stored::Target::Ref(Ref::String(id)) => data(self.strings[id.0 as usize]),
                    stored::Target::Ref(Ref::Table(id)) => data(self.tables[id.0 as usize]),
                    stored::Target::Ref(Ref::Global(id)) => {
                        data(self.globals[id.0 as usize].expect("a `unit` has no address"))
                    }
                    stored::Target::Use(n) => data(uses[*n]),
                    stored::Target::Runtime(symbol) => code(self.runtime[symbol]),
                    stored::Target::Cover => data(self.cover.expect("a program with counters")),
                };
                ModuleReloc {
                    offset: reloc.offset,
                    kind: reloc.kind,
                    name,
                    addend: reloc.addend,
                }
            })
            .collect();
        let taken = Code {
            bytes: Cow::Borrowed(stored.bytes),
            alignment: stored.alignment,
            relocs,
            size: stored.size,
            pads: stored.pads,
        };
        // The key must cover all that the code is made from: the tests,
        // which run a debug `hex`, find what it does not.
        if cfg!(debug_assertions) {
            let declared = |b: &Backend| (b.runtime.len(), b.bytes.len(), b.no_reuse);
            let before = declared(self);
            let context = self.translate(program, index)?;
            assert_eq!(before, declared(self), "{}: declarations", function.name);
            assert_eq!(self.uses, stored.uses, "{}", function.name);
            let compiled = compile(isa, self.functions[index], context)?;
            assert_eq!(
                taken.described(),
                compiled.described(),
                "{} from the cache",
                function.name
            );
        }
        Ok(taken)
    }

    /// What the numbers in relocations stand for, for [`stored::write`].
    fn names(&self) -> stored::Names {
        let data = |id: &DataId| (1, id.as_u32());
        let code = |id: &ClifFunc| (0, id.as_u32());
        let mut names = stored::Names::new();
        let numbered = |n: usize| n as u32;
        names.extend(
            (self.functions.iter().enumerate())
                .map(|(n, id)| (code(id), Name::Ref(Ref::Function(FuncId(numbered(n)))))),
        );
        names.extend(
            (self.strings.iter().enumerate())
                .map(|(n, id)| (data(id), Name::Ref(Ref::String(StrId(numbered(n)))))),
        );
        names.extend(
            (self.tables.iter().enumerate())
                .map(|(n, id)| (data(id), Name::Ref(Ref::Table(TableId(numbered(n)))))),
        );
        names.extend((self.globals.iter().enumerate()).filter_map(|(n, id)| {
            Some((
                data(id.as_ref()?),
                Name::Ref(Ref::Global(GlobalId(numbered(n)))),
            ))
        }));
        names.extend((self.runtime.iter()).map(|(symbol, id)| (code(id), Name::Runtime(symbol))));
        names.extend(
            (self.bytes.iter()).map(|(text, id)| (data(id), Name::Use(Use::Bytes(text.clone())))),
        );
        names.extend(
            self.no_reuse
                .iter()
                .map(|id| (data(id), Name::Use(Use::NoReuse))),
        );
        names.extend(self.cover.iter().map(|id| (data(id), Name::Cover)));
        names
    }

    /// Defines function `index` in the module with its compiled `code`.
    fn define(&mut self, index: usize, code: Code<'_>) -> Result<(), String> {
        let id = self.functions[index];
        self.module
            .define_function_bytes(id, code.alignment, &code.bytes, &code.relocs)
            .map_err(|e| format!("{e:?}"))?;
        self.code.push((id, code.size, code.pads));
        Ok(())
    }

    /// Declares the runtime functions that code calls without a
    /// [`Value::Runtime`], before any function.
    fn declare_common(&mut self) -> Result<(), String> {
        const I32: Ty = Ty::Int {
            bits: 32,
            signed: true,
        };
        const U64: Ty = Ty::Int {
            bits: 64,
            signed: false,
        };
        const OBJ: Ty = Ty::Obj;
        // The pointers to bytes are passed as `obj`, which has the
        // pointer's size.
        let common: [(&'static str, &[Ty], Ty); 18] = [
            ("hex_inc", &[OBJ], Ty::Unit),
            ("hex_dec", &[OBJ], Ty::Unit),
            ("hex_free", &[OBJ], Ty::Unit),
            ("hex_panic", &[OBJ, U64, OBJ, U64, I32, I32], Ty::Unit),
            ("hex_panic_string", &[OBJ, OBJ, U64, I32, I32], Ty::Unit),
            ("hex_float_rem", &[Ty::F64; 2], Ty::F64),
            ("hex_i128_div", &[I128; 2], I128),
            ("hex_i128_rem", &[I128; 2], I128),
            ("hex_u128_div", &[U128; 2], U128),
            ("hex_u128_rem", &[U128; 2], U128),
            ("hex_i128_mul_overflows", &[I128; 2], Ty::Bool),
            ("hex_u128_mul_overflows", &[U128; 2], Ty::Bool),
            ("hex_f32_rem", &[Ty::F32; 2], Ty::F32),
            ("hex_alloc_fields", &[U64, OBJ], OBJ),
            ("hex_alloc_heap_fields", &[U64, OBJ], OBJ),
            ("hex_preempt", &[], Ty::Bool),
            ("hex_stack_overflow", &[], Ty::Unit),
            ("hex_unwind", &[], Ty::Unit),
        ];
        for (symbol, params, ret) in common {
            self.runtime(symbol, params, ret)?;
        }
        Ok(())
    }

    /// Declares the runtime functions that `stmts`, of `function`, call.
    fn declare_called(
        &mut self,
        function: &crate::ir::Function,
        stmts: &[Stmt],
    ) -> Result<(), String> {
        for stmt in stmts {
            match stmt {
                Stmt::Let(var, Value::Runtime(symbol, args)) => {
                    if !self.runtime.contains_key(symbol) {
                        let params: Vec<Ty> =
                            args.iter().map(|a| function.vars[a.0 as usize]).collect();
                        self.runtime(symbol, &params, function.vars[var.0 as usize])?;
                    }
                }
                Stmt::If { then, else_, .. } => {
                    self.declare_called(function, then)?;
                    self.declare_called(function, else_)?;
                }
                Stmt::Loop { body, step, .. } => {
                    self.declare_called(function, body)?;
                    self.declare_called(function, step)?;
                }
                Stmt::Block { body, .. } => self.declare_called(function, body)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Function `index` translated to CLIF, ready to compile. What it
    /// used of [`Use`] is then in `uses`.
    fn translate(&mut self, program: &Program, index: usize) -> Result<Context, String> {
        let function = &program.functions[index];
        let pointer = self.pointer();
        let params: Vec<Ty> = function
            .params
            .iter()
            .map(|p| function.vars[p.0 as usize])
            .collect();
        let mut context = Context::new();
        context.func.signature =
            self.signature(&params, function.ret, &function.parts, function.conv);
        context.func.name = UserFuncName::user(0, index as u32);

        self.declare_called(function, &function.body)?;
        self.uses.clear();

        let mut builder_context = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let vars: Vec<Option<Variable>> = function
            .vars
            .iter()
            .map(|ty| clif_type(*ty, pointer).map(|t| b.declare_var(t)))
            .collect();
        let block_params = b.block_params(entry).to_vec();
        let mut next = block_params.into_iter();
        for p in &function.params {
            if let Some(var) = vars[p.0 as usize] {
                b.def_var(var, next.next().expect("a parameter per value"));
            }
        }
        let mut emit = Emit {
            backend: self,
            program,
            function,
            vars,
            loops: Vec::new(),
            exits: Vec::new(),
            done: false,
            pending: None,
            held: Vec::new(),
            parts: HashMap::new(),
            last_parts: Vec::new(),
            results: Vec::new(),
        };
        // Drop functions run inside `hex_dec`, which never nests them
        // deeply, and must not panic while a panic unwinds; the functions
        // through which the runtime calls closures start a task's stack.
        let runtime_called = function.conv == Conv::C && function.export.is_none();
        if !runtime_called && function.checks_stack() {
            emit.stack_check(&mut b);
        }
        if function.conv == Conv::Hex {
            // The function owns the objects passed to it.
            let held: Vec<ClifValue> = function
                .entry_cleanup
                .iter()
                .filter_map(|p| emit.get(&mut b, *p))
                .collect();
            emit.budget_check(&mut b, &held, None);
        }
        emit.block(&mut b, &function.body);
        if !emit.done {
            // Only unreachable code ends without a terminator.
            b.ins().trap(TrapCode::INTEGER_OVERFLOW);
        }
        b.seal_all_blocks();
        b.finalize(self.module.target_config());
        Ok(context)
    }
}

/// Emits the statements of one function.
struct Emit<'a> {
    backend: &'a mut Backend,
    program: &'a Program,
    function: &'a crate::ir::Function,
    /// The Cranelift variable of each IR variable; `None` for `unit`.
    vars: Vec<Option<Variable>>,
    /// For each loop around the current statement: where `break` and
    /// `continue` go.
    loops: Vec<(Block, Block)>,
    /// Where `exit` goes for each block around the current statement.
    exits: Vec<(u32, Block)>,
    /// Whether the current block has its terminator, so the code after it
    /// cannot run.
    done: bool,
    /// The objects to release if the next statement panics (`on panic`).
    pending: Option<Vec<VarId>>,
    /// The same for the statement being emitted.
    held: Vec<VarId>,
    /// The values a call returned after its first, by the variable it set,
    /// for [`Value::Part`] (D309), and those of the last call emitted.
    parts: HashMap<VarId, Vec<ClifValue>>,
    last_parts: Vec<ClifValue>,
    /// What the next `return` gives after its own ([`Stmt::Results`]).
    results: Vec<ClifValue>,
}

impl Emit<'_> {
    /// At the start of a function: panics with `stack overflow` when less
    /// than `RED_ZONE` bytes of the task's stack are left (D46, T63). The
    /// stack's region is aligned, so the offset of the stack pointer in it
    /// tells how much is left.
    fn stack_check(&mut self, b: &mut FunctionBuilder) {
        let pointer = self.backend.pointer();
        let sp = b.ins().get_stack_pointer(pointer);
        let offset = b.ins().band_imm_u(sp, (task::STACK_ALIGN - 1) as i64);
        let low = b
            .ins()
            .icmp_imm_u(IntCC::UnsignedLessThan, offset, task::STACK_CHECK as i64);
        let (overflow, next) = (b.create_block(), b.create_block());
        b.ins().brif(low, overflow, &[], next, &[]);
        b.switch_to_block(overflow);
        b.set_cold_block(overflow);
        self.call_runtime(b, "hex_stack_overflow", &[]);
        // The function owns the objects passed to it.
        let held: Vec<ClifValue> = self
            .function
            .entry_cleanup
            .iter()
            .filter_map(|p| self.get(b, *p))
            .collect();
        self.backend.unwind(b, &held);
        b.switch_to_block(next);
    }

    /// A new object of `size` bytes with `drop`: on the heap, straight
    /// away, while the task has no arena, as the tag in its header tells;
    /// else through `hex_alloc_fields`, which takes it from the arena
    /// (T87). Its bytes after the header are not zeroed: the caller writes
    /// them all (T452).
    fn allocate(&mut self, b: &mut FunctionBuilder, size: ClifValue, drop: ClifValue) -> ClifValue {
        let pointer = self.backend.pointer();
        let flags = MemFlagsData::trusted();
        let sp = b.ins().get_stack_pointer(pointer);
        let last = b.ins().bor_imm_u(sp, (task::STACK_ALIGN - 1) as i64);
        let tag = b
            .ins()
            .load(types::I64, flags, last, task::header_field(task::ARENA_TAG));
        let (heap, arena, join) = (b.create_block(), b.create_block(), b.create_block());
        b.append_block_param(join, pointer);
        b.ins().brif(tag, arena, &[], heap, &[]);
        for (block, symbol) in [(heap, "hex_alloc_heap_fields"), (arena, "hex_alloc_fields")] {
            b.switch_to_block(block);
            let object = self
                .call_runtime(b, symbol, &[size, drop])
                .expect("an object");
            b.ins().jump(join, &[BlockArg::Value(object)]);
        }
        b.switch_to_block(join);
        b.block_params(join)[0]
    }

    /// The first of the values a call returned; the others are kept for
    /// [`Value::Part`].
    fn first_of(&mut self, mut results: Vec<ClifValue>) -> Option<ClifValue> {
        if results.len() > 1 {
            self.last_parts = results.split_off(1);
        }
        results.first().copied()
    }

    /// The objects the current statement's function holds, to release if
    /// it panics.
    fn held(&self, b: &mut FunctionBuilder) -> Vec<ClifValue> {
        self.held.iter().filter_map(|v| self.get(b, *v)).collect()
    }

    /// A call that may panic: a `try_call` with a landing pad when the
    /// function holds objects (see the module's comment), else a plain
    /// call. Gives the result, if any.
    fn call(
        &mut self,
        b: &mut FunctionBuilder,
        callee: Callee,
        args: &[ClifValue],
    ) -> Option<ClifValue> {
        if self.held.is_empty() {
            let call = match callee {
                Callee::Direct(f) => b.ins().call(f, args),
                Callee::Indirect(sig, code) => b.ins().call_indirect(sig, code, args),
            };
            let results = b.inst_results(call).to_vec();
            return self.first_of(results);
        }
        let held = self.held(b);
        let sig = match callee {
            Callee::Direct(f) => b.func.dfg.ext_funcs[f].signature,
            Callee::Indirect(sig, _) => sig,
        };
        let returns: Vec<ClifType> = b.func.dfg.signatures[sig]
            .returns
            .iter()
            .map(|p| p.value_type)
            .collect();
        let (normal, pad) = (b.create_block(), b.create_block());
        for t in &returns {
            b.append_block_param(normal, *t);
        }
        let results: Vec<BlockArg> = (0..returns.len() as u32)
            .map(BlockArg::TryCallRet)
            .collect();
        let normal_call = b.func.dfg.block_call(normal, &results);
        let pad_call = b.func.dfg.block_call(pad, &[]);
        let table = b.func.dfg.exception_tables.push(ExceptionTableData::new(
            sig,
            normal_call,
            [ExceptionTableItem::Default(pad_call)],
        ));
        match callee {
            Callee::Direct(f) => b.ins().try_call(f, args, table),
            Callee::Indirect(_, code) => b.ins().try_call_indirect(code, args, table),
        };
        b.switch_to_block(pad);
        b.set_cold_block(pad);
        self.backend.unwind(b, &held);
        b.switch_to_block(normal);
        let results = b.block_params(normal).to_vec();
        self.first_of(results)
    }

    /// At the start of a function and of every loop round: counts down the
    /// task's budget in the header at the start of its region, and lets
    /// other tasks run when it is spent (D30, T63). A task that was
    /// cancelled meanwhile releases `held` and unwinds (T69). It counts
    /// one, or the `rounds` of the chunk a `for` loop is about to run
    /// (T197).
    fn budget_check(
        &mut self,
        b: &mut FunctionBuilder,
        held: &[ClifValue],
        rounds: Option<ClifValue>,
    ) {
        let pointer = self.backend.pointer();
        let flags = MemFlagsData::trusted();
        let sp = b.ins().get_stack_pointer(pointer);
        let last = b.ins().bor_imm_u(sp, (task::STACK_ALIGN - 1) as i64);
        let at = task::header_field(task::BUDGET_AT);
        let budget = b.ins().load(types::I64, flags, last, at);
        let left = match rounds {
            Some(rounds) => b.ins().isub(budget, rounds),
            None => b.ins().iadd_imm_s(budget, -1),
        };
        b.ins().store(flags, left, last, at);
        let spent = b.ins().icmp_imm_s(IntCC::SignedLessThan, left, 0);
        let (preempt, next) = (b.create_block(), b.create_block());
        b.ins().brif(spent, preempt, &[], next, &[]);
        b.switch_to_block(preempt);
        b.set_cold_block(preempt);
        let cancelled = self
            .call_runtime(b, "hex_preempt", &[])
            .expect("hex_preempt gives a bool");
        let stop = b.create_block();
        b.ins().brif(cancelled, stop, &[], next, &[]);
        b.switch_to_block(stop);
        b.set_cold_block(stop);
        self.backend.unwind(b, held);
        b.switch_to_block(next);
    }

    fn get(&self, b: &mut FunctionBuilder, var: VarId) -> Option<ClifValue> {
        self.vars[var.0 as usize].map(|v| b.use_var(v))
    }

    fn set(&self, b: &mut FunctionBuilder, var: VarId, value: Option<ClifValue>) {
        if let (Some(v), Some(value)) = (self.vars[var.0 as usize], value) {
            b.def_var(v, value);
        }
    }

    /// The address of the coverage counters (T164).
    fn cover_counters(&mut self, b: &mut FunctionBuilder) -> ClifValue {
        let data = self.backend.cover.expect("a program with `cover` counters");
        let gv = self.backend.module.declare_data_in_func(data, b.func);
        b.ins().symbol_value(self.backend.pointer(), gv)
    }

    /// Marks coverage counter `index` (T164): an atomic add of 1, or a
    /// store of 1 when it is 0, so that tasks on other threads running the
    /// same code do not write its cache line again and again.
    fn cover(&mut self, b: &mut FunctionBuilder, index: u32) {
        let counting = self.program.cover.is_some_and(|c| c.counting);
        let base = self.cover_counters(b);
        let flags = MemFlagsData::trusted();
        let offset = 4 * index as i32;
        let one = b.ins().iconst(types::I32, 1);
        if counting {
            let at = b.ins().iadd_imm_s(base, i64::from(offset));
            b.ins()
                .atomic_rmw(types::I32, flags, AtomicRmwOp::Add, at, one);
            return;
        }
        let now = b.ins().load(types::I32, flags, base, offset);
        let (set, next) = (b.create_block(), b.create_block());
        b.ins().brif(now, next, &[], set, &[]);
        b.switch_to_block(set);
        b.seal_block(set);
        b.ins().store(flags, one, base, offset);
        b.ins().jump(next, &[]);
        b.switch_to_block(next);
        b.seal_block(next);
    }

    /// The address of the top-level value `g`, or `None` for a `unit`.
    fn global(&mut self, b: &mut FunctionBuilder, g: GlobalId) -> Option<ClifValue> {
        let data = self.backend.globals[g.0 as usize]?;
        let gv = self.backend.module.declare_data_in_func(data, b.func);
        Some(b.ins().symbol_value(self.backend.pointer(), gv))
    }

    /// What calling the closure in `closure` with `args`, giving a `ret`,
    /// needs: the code's address, its signature, and the arguments with
    /// the closure first.
    fn closure_call(
        &mut self,
        b: &mut FunctionBuilder,
        closure: VarId,
        args: &[VarId],
        ret: Ty,
    ) -> (ClifValue, SigRef, Vec<ClifValue>) {
        let pointer = self.backend.pointer();
        let mut params = vec![Ty::Obj];
        params.extend(args.iter().map(|a| self.function.vars[a.0 as usize]));
        let signature = self.backend.signature(&params, ret, &[], Conv::Hex);
        let signature = b.import_signature(signature);
        let closure = self.get(b, closure).expect("a closure");
        let code = b
            .ins()
            .load(pointer, MemFlagsData::trusted(), closure, FIELDS_OFFSET);
        let mut values = vec![closure];
        values.extend(args.iter().filter_map(|a| self.get(b, *a)));
        (code, signature, values)
    }

    /// The address of element `index` of `array`, whose elements are
    /// stored as `ty`.
    fn element(&self, b: &mut FunctionBuilder, array: VarId, index: VarId, ty: Ty) -> ClifValue {
        let pointer = self.backend.pointer();
        let array = self.get(b, array).expect("an array");
        let index = self.get(b, index).expect("an index");
        let data = b
            .ins()
            .load(pointer, MemFlagsData::trusted(), array, ARRAY_DATA);
        let offset = b.ins().imul_imm_s(index, i64::from(element_size(ty)));
        b.ins().iadd(data, offset)
    }

    /// Whether `object` is unique (T83): a count of 1, and, while the task
    /// has an arena, its tag (T87, D65); a shared one with a count of 1
    /// through the runtime, which unshares it (T85). An array must also
    /// own its buffer (`array`, T248): a slice of another array's never
    /// changes in place.
    fn unique(&mut self, b: &mut FunctionBuilder, object: ClifValue, array: bool) -> ClifValue {
        let pointer = self.backend.pointer();
        let flags = MemFlagsData::trusted();
        let symbol = if array {
            "hex_array_is_unique"
        } else {
            "hex_is_unique"
        };
        let join = b.create_block();
        b.append_block_param(join, types::I8);
        if array {
            // A slice is never unique; its owner is the array whose buffer
            // it shares.
            let owner = b.ins().load(pointer, flags, object, ARRAY_OWNER);
            let owns = b.create_block();
            let no = b.ins().iconst(types::I8, 0);
            b.ins().brif(owner, join, &[BlockArg::Value(no)], owns, &[]);
            b.switch_to_block(owns);
        }
        let count = b.ins().load(types::I64, flags, object, 0);
        // A `bool` is an `i8`, as `icmp` gives.
        let one = b.ins().icmp_imm_u(IntCC::Equal, count, 1);
        let (alone, other, slow) = (b.create_block(), b.create_block(), b.create_block());
        b.ins().brif(one, alone, &[], other, &[]);
        // Only an object of the task's innermost arena, if it has
        // one, is unique (T87, D65): its tag, the top half of its
        // size, against the one in the task's header.
        // Without an arena, a count of 1 is enough.
        b.switch_to_block(alone);
        let sp = b.ins().get_stack_pointer(pointer);
        let last = b.ins().bor_imm_u(sp, (task::STACK_ALIGN - 1) as i64);
        let current = b
            .ins()
            .load(types::I64, flags, last, task::header_field(task::ARENA_TAG));
        let tagged = b.create_block();
        b.ins()
            .brif(current, tagged, &[], join, &[BlockArg::Value(one)]);
        b.switch_to_block(tagged);
        let size = b.ins().load(types::I64, flags, object, SIZE_OFFSET);
        let tag = b.ins().ushr_imm_u(size, 32);
        let same = b.ins().icmp(IntCC::Equal, tag, current);
        b.ins().jump(join, &[BlockArg::Value(same)]);
        b.switch_to_block(other);
        let shared_one = SHARED as i64 + 1;
        let alone = b.ins().icmp_imm_u(IntCC::Equal, count, shared_one);
        b.ins()
            .brif(alone, slow, &[], join, &[BlockArg::Value(alone)]);
        b.switch_to_block(slow);
        b.set_cold_block(slow);
        let unique = self
            .call_runtime(b, symbol, &[object])
            .expect("a uniqueness check gives a bool");
        b.ins().jump(join, &[BlockArg::Value(unique)]);
        b.switch_to_block(join);
        b.block_params(join)[0]
    }

    fn call_runtime(
        &mut self,
        b: &mut FunctionBuilder,
        symbol: &str,
        args: &[ClifValue],
    ) -> Option<ClifValue> {
        debug_assert!(!self.backend.wide_orders.contains_key(symbol));
        let f = self
            .backend
            .module
            .declare_func_in_func(self.backend.runtime[symbol], b.func);
        let call = b.ins().call(f, args);
        b.inst_results(call).first().copied()
    }

    fn block(&mut self, b: &mut FunctionBuilder, stmts: &[Stmt]) {
        let mut index = 0;
        while index < stmts.len() && !self.done {
            // `let r = call f(..); return r` between Hex functions is a
            // tail call, which never grows the stack (§5).
            if let (
                Stmt::Let(_, Value::Call(callee, args) | Value::Borrow(callee, args)),
                Some(_),
            ) = (&stmts[index], crate::ir::tail_return(stmts, index))
            {
                let callee_conv = self.program.functions[callee.0 as usize].conv;
                if self.function.conv == Conv::Hex
                    && callee_conv == Conv::Hex
                    && self.pending.is_none()
                {
                    let f = self
                        .backend
                        .module
                        .declare_func_in_func(self.backend.functions[callee.0 as usize], b.func);
                    let args: Vec<_> = args.iter().filter_map(|a| self.get(b, *a)).collect();
                    b.ins().return_call(f, &args);
                    self.done = true;
                    return;
                }
            }
            if let (Stmt::Let(r, Value::CallClosure(closure, args)), Some(Stmt::Return(ret))) =
                (&stmts[index], stmts.get(index + 1))
            {
                if r == ret && self.function.conv == Conv::Hex && self.pending.is_none() {
                    let ty = self.function.vars[r.0 as usize];
                    let (code, signature, args) = self.closure_call(b, *closure, args, ty);
                    b.ins().return_call_indirect(signature, code, &args);
                    self.done = true;
                    return;
                }
            }
            self.stmt(b, &stmts[index]);
            index += 1;
        }
    }

    fn stmt(&mut self, b: &mut FunctionBuilder, stmt: &Stmt) {
        let pointer = self.backend.pointer();
        let flags = MemFlagsData::trusted();
        if let Stmt::OnPanic(vars) = stmt {
            self.pending = Some(vars.clone());
            return;
        }
        self.held = self.pending.take().unwrap_or_default();
        match stmt {
            Stmt::OnPanic(_) => unreachable!("handled above"),
            Stmt::Let(var, value) => {
                let ty = self.function.vars[var.0 as usize];
                let result = self.value(b, value, ty);
                self.set(b, *var, result);
                if !self.last_parts.is_empty() {
                    let parts = std::mem::take(&mut self.last_parts);
                    self.parts.insert(*var, parts);
                }
            }
            Stmt::Assign(var, value) => {
                let value = self.get(b, *value);
                self.set(b, *var, value);
            }
            Stmt::Inc(var) | Stmt::Dec(var) => {
                let symbol = if matches!(stmt, Stmt::Inc(_)) {
                    "hex_inc"
                } else {
                    "hex_dec"
                };
                let object = self.get(b, *var).expect("an object");
                self.call_runtime(b, symbol, &[object]);
            }
            Stmt::Shape(..) => {}
            Stmt::Cover(index) => self.cover(b, *index),
            Stmt::Free(var, _) => {
                let object = self.get(b, *var).expect("an object");
                self.call_runtime(b, "hex_free", &[object]);
            }
            Stmt::DecField(var, index) => {
                let object = self.get(b, *var).expect("an object");
                // `index` counts 8-byte slots (see `Stmt::DecField`).
                let offset = FIELDS_OFFSET + 8 * *index as i32;
                let field = b.ins().load(pointer, flags, object, offset);
                self.call_runtime(b, "hex_dec", &[field]);
            }
            Stmt::Store(object, index, value) => {
                let object = self.get(b, *object).expect("an object");
                if let Some(value) = self.get(b, *value) {
                    let offset = FIELDS_OFFSET + 8 * *index as i32;
                    b.ins().store(flags, value, object, offset);
                }
            }
            Stmt::DecElement(array, index) => {
                let at = self.element(b, *array, *index, Ty::Obj);
                let element = b.ins().load(pointer, flags, at, 0);
                self.call_runtime(b, "hex_dec", &[element]);
            }
            Stmt::StoreElement(array, index, value) => {
                let ty = self.function.vars[value.0 as usize];
                if let Some(value) = self.get(b, *value) {
                    let at = self.element(b, *array, *index, ty);
                    b.ins().store(flags, value, at, 0);
                }
            }
            Stmt::SetGlobal(g, var) => {
                if let (Some(at), Some(value)) = (self.global(b, *g), self.get(b, *var)) {
                    b.ins().store(flags, value, at, 0);
                }
            }
            Stmt::Return(var) => {
                let mut result: Vec<_> = self.get(b, *var).into_iter().collect();
                result.append(&mut self.results);
                b.ins().return_(&result);
                self.done = true;
            }
            Stmt::Results(vars) => {
                self.results = vars.iter().filter_map(|v| self.get(b, *v)).collect();
            }
            Stmt::Panic(message, at) => {
                let at = self.program.locations[at.0 as usize].clone();
                let message = self.get(b, *message).expect("a string");
                let file = self.backend.bytes(&at.file);
                let gv = self.backend.module.declare_data_in_func(file, b.func);
                let file = b.ins().symbol_value(pointer, gv);
                let len = b.ins().iconst(types::I64, at.file.len() as i64);
                let line = b.ins().iconst(types::I32, i64::from(at.line));
                let col = b.ins().iconst(types::I32, i64::from(at.col));
                self.call_runtime(b, "hex_panic_string", &[message, file, len, line, col]);
                let held = self.held(b);
                self.backend.unwind(b, &held);
                self.done = true;
            }
            Stmt::If { cond, then, else_ } => {
                let cond = self.get(b, *cond).expect("a bool");
                let (then_block, else_block) = (b.create_block(), b.create_block());
                b.ins().brif(cond, then_block, &[], else_block, &[]);
                // Made only if a branch gets to the end.
                let mut merge = None;
                for (block, stmts) in [(then_block, then), (else_block, else_)] {
                    b.switch_to_block(block);
                    self.done = false;
                    self.block(b, stmts);
                    if !self.done {
                        let target = *merge.get_or_insert_with(|| b.create_block());
                        b.ins().jump(target, &[]);
                    }
                }
                match merge {
                    Some(merge) => {
                        b.switch_to_block(merge);
                        self.done = false;
                    }
                    None => self.done = true,
                }
            }
            Stmt::Loop {
                body,
                step,
                held,
                charge,
            } => {
                let (head, next, exit) = (b.create_block(), b.create_block(), b.create_block());
                b.ins().jump(head, &[]);
                b.switch_to_block(head);
                if self.function.conv == Conv::Hex && *charge != Charge::Free {
                    let held: Vec<ClifValue> =
                        held.iter().filter_map(|v| self.get(b, *v)).collect();
                    let rounds = match charge {
                        Charge::Rounds(n) => self.get(b, *n),
                        _ => None,
                    };
                    self.budget_check(b, &held, rounds);
                }
                self.loops.push((exit, next));
                self.done = false;
                self.block(b, body);
                if !self.done {
                    b.ins().jump(next, &[]);
                }
                b.switch_to_block(next);
                self.done = false;
                self.block(b, step);
                if !self.done {
                    b.ins().jump(head, &[]);
                }
                self.loops.pop();
                b.switch_to_block(exit);
                self.done = false;
            }
            Stmt::Block { label, body } => {
                let after = b.create_block();
                self.exits.push((*label, after));
                self.block(b, body);
                if !self.done {
                    b.ins().jump(after, &[]);
                }
                self.exits.pop();
                b.switch_to_block(after);
                self.done = false;
            }
            Stmt::Exit(label) => {
                let (_, target) = *self
                    .exits
                    .iter()
                    .rev()
                    .find(|(l, _)| l == label)
                    .expect("inside the block");
                b.ins().jump(target, &[]);
                self.done = true;
            }
            Stmt::Unreachable => {
                b.ins().trap(TrapCode::INTEGER_OVERFLOW);
                self.done = true;
            }
            Stmt::Unwind => {
                let held = self.held(b);
                self.backend.unwind(b, &held);
                self.done = true;
            }
            Stmt::Break | Stmt::Continue => {
                let (exit, next) = *self.loops.last().expect("in a loop");
                let target = if matches!(stmt, Stmt::Break) {
                    exit
                } else {
                    next
                };
                b.ins().jump(target, &[]);
                self.done = true;
            }
        }
    }

    fn value(&mut self, b: &mut FunctionBuilder, value: &Value, ty: Ty) -> Option<ClifValue> {
        let pointer = self.backend.pointer();
        let flags = MemFlagsData::trusted();
        match value {
            Value::Const(c) => match (c, clif_type(ty, pointer)) {
                (Const::Unit, _) | (_, None) => None,
                (Const::Int(n), Some(t)) => Some(int_const(b, t, *n)),
                (Const::Float(x), Some(types::F32)) => Some(b.ins().f32const(*x as f32)),
                (Const::Float(x), Some(_)) => Some(b.ins().f64const(*x)),
                (Const::Bool(v), Some(t)) => Some(b.ins().iconst(t, i64::from(*v))),
                (Const::Char(c), Some(t)) => Some(b.ins().iconst(t, *c as i64)),
                (Const::Str(id), Some(t)) => {
                    let text = self.program.strings[id.0 as usize].as_slice();
                    match hex_runtime::string::inline_word(text) {
                        // A short string is its value (D131).
                        Some(word) => Some(b.ins().iconst(t, word as i64)),
                        None => {
                            let data = self.backend.strings[id.0 as usize];
                            let gv = self.backend.module.declare_data_in_func(data, b.func);
                            Some(b.ins().symbol_value(t, gv))
                        }
                    }
                }
            },
            Value::CallClosure(closure, args) => {
                let (code, signature, values) = self.closure_call(b, *closure, args, ty);
                self.call(b, Callee::Indirect(signature, code), &values)
            }
            Value::CoverCounters => Some(self.cover_counters(b)),
            Value::Table(id) => {
                let data = self.backend.tables[id.0 as usize];
                let gv = self.backend.module.declare_data_in_func(data, b.func);
                Some(b.ins().symbol_value(pointer, gv))
            }
            Value::Global(g) => {
                let at = self.global(b, *g)?;
                let t = clif_type(ty, pointer)?;
                // An object is immortal, never counted (T88).
                Some(b.ins().load(t, flags, at, 0))
            }
            Value::Part(call, index) => Some(self.parts[call][*index as usize - 1]),
            Value::FuncAddr(id) => {
                let f = self
                    .backend
                    .module
                    .declare_func_in_func(self.backend.functions[id.0 as usize], b.func);
                Some(b.ins().func_addr(pointer, f))
            }
            Value::Call(callee, args) | Value::Borrow(callee, args) => {
                let f = self
                    .backend
                    .module
                    .declare_func_in_func(self.backend.functions[callee.0 as usize], b.func);
                let args: Vec<_> = args.iter().filter_map(|a| self.get(b, *a)).collect();
                // Only `tail` callees can be unwound out of (see `call`); the
                // others, such as `hex_release_globals`, never panic.
                if self.program.functions[callee.0 as usize].conv != Conv::Hex {
                    let call = b.ins().call(f, &args);
                    let results = b.inst_results(call).to_vec();
                    return self.first_of(results);
                }
                self.call(b, Callee::Direct(f), &args)
            }
            // Inline, as it is checked before every release of a known
            // shape (T83) and every change of an array (T248).
            Value::Runtime(symbol @ ("hex_is_unique" | "hex_array_is_unique"), args) => {
                let object = self.get(b, args[0]).expect("an object");
                Some(self.unique(b, object, *symbol == "hex_array_is_unique"))
            }
            // Inline while the array has room (T248); the runtime grows it.
            Value::Runtime("hex_array_push_slot", args) => {
                let array = self.get(b, args[0]).expect("an array");
                let len = b.ins().load(types::I64, flags, array, ARRAY_LEN);
                let cap = b.ins().load(types::I64, flags, array, ARRAY_CAP);
                let room = b.ins().icmp(IntCC::UnsignedLessThan, len, cap);
                let (fast, slow, join) = (b.create_block(), b.create_block(), b.create_block());
                b.append_block_param(join, types::I64);
                b.ins().brif(room, fast, &[], slow, &[]);
                b.switch_to_block(fast);
                let more = b.ins().iadd_imm_u(len, 1);
                b.ins().store(flags, more, array, ARRAY_LEN);
                b.ins().jump(join, &[BlockArg::Value(len)]);
                b.switch_to_block(slow);
                b.set_cold_block(slow);
                let index = self
                    .call_runtime(b, "hex_array_push_slot", &[array])
                    .expect("hex_array_push_slot gives an index");
                b.ins().jump(join, &[BlockArg::Value(index)]);
                b.switch_to_block(join);
                Some(b.block_params(join)[0])
            }
            Value::Runtime(symbol, args) => {
                let f = self
                    .backend
                    .module
                    .declare_func_in_func(self.backend.runtime[symbol], b.func);
                let mut args: Vec<_> = args.iter().filter_map(|a| self.get(b, *a)).collect();
                if let Some(order) = self.backend.wide_orders.get(symbol) {
                    let given = std::mem::take(&mut args);
                    args.extend(order.iter().map(|at| match at {
                        Some(at) => given[*at],
                        None => b.ins().iconst(types::I64, 0),
                    }));
                }
                let call = b.ins().call(f, &args);
                b.inst_results(call).first().copied()
            }
            Value::Construct {
                tag,
                fields,
                drop,
                alloc,
            } => {
                if fields.is_empty() {
                    // A constructor without fields is its value, and no
                    // object (D132).
                    let value = hex_runtime::object::no_fields(u64::from(*tag));
                    return Some(b.ins().iconst(pointer, value as i64));
                }
                let tys: Vec<Ty> = fields
                    .iter()
                    .map(|f| self.function.vars[f.0 as usize])
                    .collect();
                let bytes = FIELDS_OFFSET + tys.iter().map(|t| slot_size(*t)).sum::<i32>();
                let size = b.ins().iconst(types::I64, i64::from(bytes));
                let drop = match drop {
                    Some(id) => {
                        let f = self
                            .backend
                            .module
                            .declare_func_in_func(self.backend.functions[id.0 as usize], b.func);
                        b.ins().func_addr(pointer, f)
                    }
                    None => b.ins().iconst(pointer, 0),
                };
                // A field narrower than its slot leaves the rest of it
                // zero, in an object of any of the three kinds below: a
                // new one is not zeroed (T452), and one on the stack or
                // reused holds what was there.
                let zero_narrow = |b: &mut FunctionBuilder, object: ClifValue| {
                    let zero = b.ins().iconst(types::I64, 0);
                    let mut offset = FIELDS_OFFSET;
                    for ty in &tys {
                        if !matches!(ty, Ty::Obj | Ty::F64 | Ty::Int { bits: 64 | 128, .. }) {
                            b.ins().store(flags, zero, object, offset);
                        }
                        offset += slot_size(*ty);
                    }
                };
                let object = match alloc {
                    Alloc::Heap => self.allocate(b, size, drop),
                    Alloc::Stack => {
                        // A slot of the frame for this constructor, which
                        // escape analysis let use it again in each round of
                        // a loop (T86): a count of 1, a size of 0.
                        let slot = b.create_sized_stack_slot(StackSlotData::new(
                            StackSlotKind::ExplicitSlot,
                            bytes as u32,
                            3,
                        ));
                        let object = b.ins().stack_addr(pointer, slot, 0);
                        let one = b.ins().iconst(types::I64, 1);
                        b.ins().store(flags, one, object, 0);
                        let none = b.ins().iconst(types::I64, 0);
                        b.ins().store(flags, none, object, SIZE_OFFSET);
                        b.ins().store(flags, drop, object, DROP_OFFSET);
                        object
                    }
                    Alloc::Reuse(token) => {
                        // A token with memory is an emptied object, unique:
                        // the static one with no memory never is (T84).
                        let token = self.get(b, *token).expect("a token");
                        let count = b.ins().load(types::I64, flags, token, 0);
                        let has_memory = b.ins().icmp_imm_u(IntCC::Equal, count, 1);
                        let (reused, fresh, join) =
                            (b.create_block(), b.create_block(), b.create_block());
                        b.append_block_param(join, pointer);
                        b.ins().brif(has_memory, reused, &[], fresh, &[]);
                        b.switch_to_block(fresh);
                        let fresh = self.allocate(b, size, drop);
                        b.ins().jump(join, &[BlockArg::Value(fresh)]);
                        b.switch_to_block(reused);
                        b.ins().store(flags, drop, token, DROP_OFFSET);
                        b.ins().jump(join, &[BlockArg::Value(token)]);
                        b.switch_to_block(join);
                        b.block_params(join)[0]
                    }
                };
                zero_narrow(b, object);
                let tag = b.ins().iconst(types::I64, i64::from(*tag));
                b.ins().store(flags, tag, object, TAG_OFFSET);
                let mut offset = FIELDS_OFFSET;
                for (field, ty) in fields.iter().zip(&tys) {
                    if let Some(v) = self.get(b, *field) {
                        b.ins().store(flags, v, object, offset);
                    }
                    offset += slot_size(*ty);
                }
                Some(object)
            }
            Value::Reset(_) => unreachable!("expanded by rc"),
            Value::Emptied(object, _) => {
                let object = self.get(b, *object).expect("an object");
                let none = b.ins().iconst(pointer, 0);
                b.ins().store(flags, none, object, DROP_OFFSET);
                Some(object)
            }
            Value::NoReuse => {
                let data = self.backend.no_reuse();
                let gv = self.backend.module.declare_data_in_func(data, b.func);
                Some(b.ins().symbol_value(pointer, gv))
            }
            Value::Tag(object) => {
                let object = self.get(b, *object).expect("an object");
                // A constructor without fields has its tag in the value,
                // above the lowest byte (D132); any other in its object.
                let (held, loaded, done) = (b.create_block(), b.create_block(), b.create_block());
                b.append_block_param(done, types::I32);
                let inline = b.ins().band_imm_s(object, 1);
                b.ins().brif(inline, held, &[], loaded, &[]);
                b.switch_to_block(held);
                let above = b.ins().ushr_imm_u(object, 8);
                let in_value = b.ins().ireduce(types::I32, above);
                b.ins().jump(done, &[BlockArg::Value(in_value)]);
                b.switch_to_block(loaded);
                let in_object = b.ins().load(types::I32, flags, object, TAG_OFFSET);
                b.ins().jump(done, &[BlockArg::Value(in_object)]);
                b.switch_to_block(done);
                Some(b.block_params(done)[0])
            }
            Value::Bare(option, none) => {
                // `None` is one value; anything else is a `Some` (D132).
                let option = self.get(b, *option).expect("an option");
                let some = b.ins().icmp_imm_u(IntCC::NotEqual, option, *none as i64);
                Some(b.ins().uextend(types::I32, some))
            }
            Value::Length(array) => {
                let array = self.get(b, *array).expect("an array");
                Some(b.ins().load(types::I64, flags, array, ARRAY_LEN))
            }
            Value::Element(array, index) | Value::PeekElement(array, index) => {
                let t = clif_type(ty, pointer)?;
                let at = self.element(b, *array, *index, ty);
                let element = b.ins().load(t, flags, at, 0);
                if ty == Ty::Obj && matches!(value, Value::Element(..)) {
                    // The variable owns a new reference (see `Value::Element`).
                    self.call_runtime(b, "hex_inc", &[element]);
                }
                Some(element)
            }
            Value::Field(object, _) | Value::Peek(object, _) | Value::Unbox(object) => {
                let slot = match value {
                    Value::Field(_, slot) | Value::Peek(_, slot) => *slot,
                    _ => 0,
                };
                let object = self.get(b, *object).expect("an object");
                let t = clif_type(ty, pointer)?;
                let offset = FIELDS_OFFSET + 8 * slot as i32;
                let field = b.ins().load(t, flags, object, offset);
                if ty == Ty::Obj && !matches!(value, Value::Peek(..)) {
                    // The variable owns a new reference (see `Value::Field`).
                    self.call_runtime(b, "hex_inc", &[field]);
                }
                Some(field)
            }
            Value::Arith(op, x, y, at) => {
                let x = self.get(b, *x).expect("a number");
                let y = self.get(b, *y).expect("a number");
                let at = self.program.locations[at.0 as usize].clone();
                let held = self.held(b);
                Some(self.backend.arith(b, *op, ty, x, y, &at, &held))
            }
            Value::Neg(x, at) => {
                let x = self.get(b, *x).expect("a number");
                let at = self.program.locations[at.0 as usize].clone();
                Some(match ty {
                    Ty::F32 | Ty::F64 => b.ins().fneg(x),
                    _ => {
                        let t = clif_type(ty, pointer).expect("a number");
                        let zero = int_const(b, t, 0);
                        let held = self.held(b);
                        self.backend.arith(b, ArithOp::Sub, ty, zero, x, &at, &held)
                    }
                })
            }
            Value::Not(x) => {
                let x = self.get(b, *x).expect("a bool");
                Some(b.ins().icmp_imm_s(IntCC::Equal, x, 0))
            }
            Value::Compare(op, x, y) => {
                let operand = self.function.vars[x.0 as usize];
                let (x, y) = (self.get(b, *x), self.get(b, *y));
                Some(compare(b, *op, operand, x, y))
            }
            Value::IntToInt(x) => {
                let from = self.function.vars[x.0 as usize];
                let x = self.get(b, *x).expect("an integer");
                let (from_t, to_t) = (b.func.dfg.value_type(x), clif_type(ty, pointer)?);
                Some(match from_t.bits().cmp(&to_t.bits()) {
                    std::cmp::Ordering::Equal => x,
                    std::cmp::Ordering::Greater => b.ins().ireduce(to_t, x),
                    std::cmp::Ordering::Less if matches!(from, Ty::Int { signed: true, .. }) => {
                        b.ins().sextend(to_t, x)
                    }
                    std::cmp::Ordering::Less => b.ins().uextend(to_t, x),
                })
            }
            Value::IntToFloat(x) => {
                let signed = matches!(
                    self.function.vars[x.0 as usize],
                    Ty::Int { signed: true, .. }
                );
                let x = self.get(b, *x).expect("an integer");
                let t = clif_type(ty, pointer).expect("a float");
                Some(if signed {
                    b.ins().fcvt_from_sint(t, x)
                } else {
                    b.ins().fcvt_from_uint(t, x)
                })
            }
        }
    }
}

const I128: Ty = Ty::Int {
    bits: 128,
    signed: true,
};
const U128: Ty = Ty::Int {
    bits: 128,
    signed: false,
};

/// An integer constant of type `t`, including 128-bit ones.
fn int_const(b: &mut FunctionBuilder, t: ClifType, value: i128) -> ClifValue {
    if t == types::I128 {
        let low = b.ins().iconst(types::I64, value as i64);
        let high = b.ins().iconst(types::I64, (value >> 64) as i64);
        b.ins().iconcat(low, high)
    } else {
        b.ins().iconst(t, value as i64)
    }
}

/// `x op y`, as a `bool`, for operands of type `ty`; `unit` operands have
/// no value.
fn compare(
    b: &mut FunctionBuilder,
    op: CmpOp,
    ty: Ty,
    x: Option<ClifValue>,
    y: Option<ClifValue>,
) -> ClifValue {
    let (Some(x), Some(y)) = (x, y) else {
        // `()` equals `()`.
        let equal = matches!(op, CmpOp::Eq | CmpOp::Le | CmpOp::Ge);
        return b.ins().iconst(types::I8, i64::from(equal));
    };
    if matches!(ty, Ty::F32 | Ty::F64) {
        return float_compare(b, op, x, y);
    }
    let signed = matches!(ty, Ty::Int { signed: true, .. });
    let cc = match (op, signed) {
        (CmpOp::Eq, _) => IntCC::Equal,
        (CmpOp::Ne, _) => IntCC::NotEqual,
        (CmpOp::Lt, true) => IntCC::SignedLessThan,
        (CmpOp::Le, true) => IntCC::SignedLessThanOrEqual,
        (CmpOp::Gt, true) => IntCC::SignedGreaterThan,
        (CmpOp::Ge, true) => IntCC::SignedGreaterThanOrEqual,
        (CmpOp::Lt, false) => IntCC::UnsignedLessThan,
        (CmpOp::Le, false) => IntCC::UnsignedLessThanOrEqual,
        (CmpOp::Gt, false) => IntCC::UnsignedGreaterThan,
        (CmpOp::Ge, false) => IntCC::UnsignedGreaterThanOrEqual,
    };
    b.ins().icmp(cc, x, y)
}

/// Floats compare as `==` and ordering do in Hex (§2): NaN equals NaN and
/// is greater than everything else, and `0.0` equals `-0.0`.
fn float_compare(b: &mut FunctionBuilder, op: CmpOp, x: ClifValue, y: ClifValue) -> ClifValue {
    let nan_x = b.ins().fcmp(FloatCC::Unordered, x, x);
    let nan_y = b.ins().fcmp(FloatCC::Unordered, y, y);
    let equal = {
        let ieee = b.ins().fcmp(FloatCC::Equal, x, y);
        let both = b.ins().band(nan_x, nan_y);
        b.ins().bor(ieee, both)
    };
    // `a < b` with NaN last.
    let less = |b: &mut FunctionBuilder, a, c, nan_a, nan_c| {
        let ieee = b.ins().fcmp(FloatCC::LessThan, a, c);
        let not_nan_a = b.ins().icmp_imm_s(IntCC::Equal, nan_a, 0);
        let only_c = b.ins().band(nan_c, not_nan_a);
        b.ins().bor(ieee, only_c)
    };
    match op {
        CmpOp::Eq => equal,
        CmpOp::Ne => b.ins().icmp_imm_s(IntCC::Equal, equal, 0),
        CmpOp::Lt => less(b, x, y, nan_x, nan_y),
        CmpOp::Gt => less(b, y, x, nan_y, nan_x),
        CmpOp::Le => {
            let lt = less(b, x, y, nan_x, nan_y);
            b.ins().bor(lt, equal)
        }
        CmpOp::Ge => {
            let gt = less(b, y, x, nan_y, nan_x);
            b.ins().bor(gt, equal)
        }
    }
}

/// A local symbol for the IR function `index`: letters, digits and `_`.
fn symbol_name(index: usize, name: &str) -> String {
    format!("hx{index}_{}", crate::units::plain_name(name))
}

/// The symbol of each function of `program` in a Cranelift build.
pub fn symbols(program: &Program) -> Vec<String> {
    (program.functions.iter().enumerate())
        .map(|(index, function)| match function.export {
            Some(symbol) => symbol.to_string(),
            None => symbol_name(index, &function.name),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_frame_touches_the_guard_below_the_stack() {
        // D428: a frame larger than the guard would pass it untouched and
        // write over the stack of another task.
        for name in ["aarch64-macos", "x86_64-linux"] {
            let target = Target::parse(name).expect(name);
            let isa = isa_for(Opt::None, target).unwrap();
            let flags = isa.flags();
            assert!(flags.enable_probestack(), "{name}");
            assert_eq!(1 << flags.probestack_size_log2(), task::PROBE_STEP);
        }
    }
}
