//! The LLVM backend of `hex build --release` (D60, T92): the same IR as
//! [`crate::backend`], through LLVM 19 (`inkwell`), optimized with LLVM's
//! `default<O2>` pipeline, for the machine the compiler runs on.
//!
//! It keeps what the runtime expects of compiled code:
//!
//! - Hex functions use LLVM's `tailcc`, and `let r = call f(..); return r`
//!   between them is a `musttail` call, which never grows the stack (§5);
//!   `hex_main`, the drop functions and the runtime use the C convention.
//!   `unit` values take no register and are left out of signatures.
//! - Every function starts by checking its task's stack (D46) and, if it
//!   is a Hex function, counting down its budget (D30), as every loop round
//!   does; the task's header is found from the frame address, as its stack
//!   sits in an aligned region (T63).
//! - A panic or a cancellation goes through the system's unwinder (D68,
//!   T93): the function releases what it holds and calls `hex_raise`, which
//!   unwinds to the task's innermost `enter`. A call to Hex code while the
//!   function holds objects is an `invoke`, whose `cleanup` landing pad
//!   releases them and resumes the unwind (`__gcc_personality_v0`); every
//!   function has unwind tables.
//! - Every function keeps its frame pointer, and all of them sit in one
//!   section, whose ends the linker gives: `hex_code_table` is that one
//!   range (D22).
//!
//! Each IR variable is a stack slot, which LLVM's `mem2reg` turns into
//! registers; a `bool` is an `i8`, as in the Cranelift backend.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use hex_runtime::object::{HEADER_SIZE, SHARED, STATIC_RC};
use hex_runtime::task;
use sha2::{Digest, Sha256};

/// The alignment of every compiled function: a cache line of 64 bytes
/// (T201). With the default of 4, where a function's loops fall in a
/// cache line depends on the size of the functions before it, and the
/// same code ran up to 7% slower or faster from one build to the next
/// (binary trees); at 16 bytes it still did, at 32 and 64 no more.
const FUNCTION_ALIGN: u32 = 64;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::intrinsics::Intrinsic;
use inkwell::module::{Linkage, Module};
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, FunctionType};
use inkwell::values::CallSiteValue;
use inkwell::values::{
    AsValueRef, BasicMetadataValueEnum, BasicValue, BasicValueEnum, FunctionValue, GlobalValue,
    InstructionOpcode, InstructionValue, IntValue, LLVMTailCallKind, PointerValue, ValueKind,
};
use inkwell::{
    AddressSpace, AtomicOrdering, AtomicRMWBinOp, FloatPredicate, GlobalVisibility, IntPredicate,
    OptimizationLevel,
};

use crate::backend::{element_size, table_bytes};
use crate::cache::{Cache, Taken};
use crate::ir::{
    Alloc, ArithOp, Charge, CmpOp, Const, Conv, FuncId, GlobalId, Location, Program, Stmt, StrId,
    TableId, Ty, Value, VarId,
};
use crate::room::{places, Room};
use crate::target::{Arch, Os, Target as HexTarget};
use crate::units::{plain_name, Limits, Units};

/// Where the tag and the fields of a variant object are.
const TAG_OFFSET: u64 = HEADER_SIZE as u64;
const FIELDS_OFFSET: u64 = TAG_OFFSET + 8;

/// Where an object's size and drop function are.
const SIZE_OFFSET: u64 = std::mem::offset_of!(hex_runtime::object::Header, size) as u64;
const DROP_OFFSET: u64 = std::mem::offset_of!(hex_runtime::object::Header, drop) as u64;

/// Where an array's length and the address of its elements are.
const ARRAY_LEN: u64 = hex_runtime::array::LEN as u64;
const ARRAY_DATA: u64 = hex_runtime::array::DATA as u64;
const ARRAY_CAP: u64 = hex_runtime::array::CAP as u64;
const ARRAY_OWNER: u64 = hex_runtime::array::OWNER as u64;
const U64: Ty = Ty::Int {
    bits: 64,
    signed: false,
};

/// LLVM's `tailcc` calling convention, and C's.
const TAILCC: u32 = 18;
const CCC: u32 = 0;

/// What a browser must know of WebAssembly beyond its first version: all
/// of it is in every browser since the end of 2024.
const WASM_FEATURES: &str =
    "+tail-call,+bulk-memory,+sign-ext,+nontrapping-fptoint,+mutable-globals";

/// LLVM's `x86_64_sysvcc` calling convention.
const X86_64_SYSV: u32 = 78;

/// The section of the Hex code, and the symbols the linker gives for its
/// ends: `section$start$..` on macOS and iOS, `__start_..` on Linux. `\x01`
/// keeps LLVM from adding the `_` of those two to a name. On Windows the linker sorts what
/// comes after `$`, and the ends are symbols of the main unit
/// ([`Gen::code_ends`]). A browser has no unwinder that asks where the Hex
/// code is.
fn section(os: Os) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match os {
        Os::Macos | Os::Ios | Os::IosSimulator | Os::IosCatalyst => (
            "__TEXT,__hexcode,regular,pure_instructions",
            "\x01section$start$__TEXT$__hexcode",
            "\x01section$end$__TEXT$__hexcode",
        ),
        Os::Linux | Os::Android => ("hex_code", "__start_hex_code", "__stop_hex_code"),
        Os::Windows => (".hexcode$m", "hx_code_start", "hx_code_end"),
        Os::Browser => return None,
    })
}

/// The object file for `program`, for the machine the compiler runs on.
pub fn object(program: &Program, name: &str) -> Result<Vec<u8>> {
    object_for(program, name, HexTarget::host())
}

/// The object file for `program`, for `goal`: the host's own processor,
/// or the baseline of another (T141).
pub fn object_for(program: &Program, name: &str, goal: HexTarget) -> Result<Vec<u8>> {
    let context = Context::create();
    let cpu = Cpu::of(goal);
    let units = Units::whole(program).with_room(program, goal.os);
    let (gen, machine) = module(&context, program, name, &cpu, &units, 0)?;
    compile(&gen, &machine)
}

/// The object files that `program` is compiled in, one for each of its
/// [`crate::units`] (D383), on as many as `threads` threads, or as the
/// machine has when that is 0. A unit whose module is as it was in the
/// last build comes from `cache`. The objects do not depend on the number
/// of threads, and are in the order of the units.
pub fn objects_for(
    program: &Program,
    name: &str,
    goal: HexTarget,
    cache: &mut Cache,
    threads: usize,
    limits: Limits,
) -> Result<Vec<Vec<u8>>> {
    let units = Units::of(program, limits).with_room(program, goal.os);
    // Here, before the threads: LLVM's list of targets has no lock.
    let cpu = Cpu::of(goal);
    let count = units.units.len();
    let threads = match threads {
        0 => crate::threads::count(),
        n => n,
    };
    let next = AtomicUsize::new(0);
    let old = cache.old();
    let work = || {
        let mut done = Vec::new();
        loop {
            let unit = next.fetch_add(1, Ordering::Relaxed);
            if unit >= count {
                return done;
            }
            done.push((unit, unit_object(program, name, &cpu, &units, unit, old)));
        }
    };
    let mut results: Vec<Option<_>> = Vec::new();
    results.resize_with(count, || None);
    std::thread::scope(|scope| -> Result<()> {
        if threads.min(count) == 1 {
            // This thread has the stack that `hex` gave it.
            for (unit, result) in work() {
                results[unit] = Some(result);
            }
            return Ok(());
        }
        let start = |stack: usize| {
            std::thread::Builder::new()
                .name("hex-release".to_string())
                .stack_size(stack)
                .spawn_scoped(scope, work)
        };
        let workers: Vec<_> = (0..threads.min(count))
            .map(|_| {
                start(WORKER_STACK)
                    .or_else(|_| start(WORKER_STACK / 4))
                    .or_else(|_| start(WORKER_STACK / 16))
                    .map_err(|e| format!("cannot start a thread to compile on: {e}"))
            })
            .collect::<Result<_>>()?;
        for worker in workers {
            match worker.join() {
                Ok(done) => {
                    for (unit, result) in done {
                        results[unit] = Some(result);
                    }
                }
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        Ok(())
    })?;
    let mut objects = Vec::with_capacity(count);
    for result in results {
        let (object, taken) = result.expect("a thread took every unit")?;
        cache.record(taken);
        objects.push(object);
    }
    Ok(objects)
}

/// The stack of a thread that compiles units: this backend and LLVM's
/// passes recurse as deep as the code they work on, and a chain of 10,000
/// `else if` is that deep (B4, D240).
const WORKER_STACK: usize = crate::threads::DEEP_STACK;

/// What the key of a unit in the cache starts with. A change to how a
/// module is compiled, which its text does not show, needs a new number.
const COMPILED_AS: &str = "release 5 default<O2>";

/// The object of one unit, from the cache when it has it. The key is the
/// hash of all that the object is made from: the module as this backend
/// writes it, before LLVM optimizes it, the processor, and LLVM's version.
fn unit_object(
    program: &Program,
    name: &str,
    cpu: &Cpu,
    units: &Units,
    unit: usize,
    old: &HashMap<[u8; 32], Vec<u8>>,
) -> Result<(Vec<u8>, Taken)> {
    let context = Context::create();
    let (gen, machine) = module(&context, program, name, cpu, units, unit)?;
    let mut hash = Sha256::new();
    let llvm = format!("{:?}", inkwell::support::get_llvm_version());
    for part in [COMPILED_AS, &llvm, &cpu.name, &cpu.features] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    // The target's triple is in the module.
    hash.update(gen.module.write_bitcode_to_memory().as_slice());
    let key: [u8; 32] = hash.finalize().into();
    if let Some(object) = old.get(&key) {
        let taken = Taken {
            hit: Some(key),
            new: None,
        };
        return Ok((object.clone(), taken));
    }
    let object = compile(&gen, &machine)?;
    let taken = Taken {
        hit: None,
        new: Some((key, object.clone())),
    };
    Ok((object, taken))
}

/// Optimizes the module and compiles it to an object file.
fn compile(gen: &Gen, machine: &TargetMachine) -> Result<Vec<u8>> {
    optimize(gen, machine)?;
    if gen.os == Os::Windows {
        gen.undo_large_tails();
    }
    if gen.arch == Arch::Aarch64 {
        gen.fill_stack()?;
    }
    let buffer = machine
        .write_to_memory_buffer(&gen.module, FileType::Object)
        .map_err(|e| e.to_string())?;
    Ok(buffer.as_slice().to_vec())
}

/// The LLVM IR of `program` for the host, as the backend writes it and
/// before LLVM optimizes it: for tests of what is written.
pub fn ir(program: &Program, name: &str) -> Result<String> {
    ir_for(program, name, HexTarget::host())
}

/// The LLVM IR of `program` for `goal`, as [`ir`] gives it for the host.
pub fn ir_for(program: &Program, name: &str, goal: HexTarget) -> Result<String> {
    let context = Context::create();
    let (gen, _) = module(
        &context,
        program,
        name,
        &Cpu::of(goal),
        &Units::whole(program),
        0,
    )?;
    Ok(gen.module.print_to_string().to_string())
}

/// The LLVM IR of `program` for the host after LLVM has optimized it as
/// `--release` does: for tests of what LLVM makes of what is written.
pub fn optimized_ir(program: &Program, name: &str) -> Result<String> {
    let context = Context::create();
    let (gen, machine) = module(
        &context,
        program,
        name,
        &Cpu::of(HexTarget::host()),
        &Units::whole(program),
        0,
    )?;
    optimize(&gen, &machine)?;
    Ok(gen.module.print_to_string().to_string())
}

/// Runs the passes of `--release` over the module.
fn optimize(gen: &Gen, machine: &TargetMachine) -> Result<()> {
    gen.module
        .run_passes("default<O2>", machine, PassBuilderOptions::create())
        .map_err(|e| e.to_string())?;
    if gen.arch == Arch::Wasm32 {
        without_tailcc(gen)?;
    }
    Ok(())
}

/// Gives the Hex functions of an optimized module C's convention: LLVM has
/// no `tailcc` for WebAssembly. The passes before this need it, since a
/// `musttail` call between functions of different types is one in `tailcc`
/// only, and a mere `tail` call is no promise: the passes put other code
/// between it and its return. For WebAssembly itself either convention is
/// the same, and `musttail` is `return_call`.
fn without_tailcc(gen: &Gen) -> Result<()> {
    for function in gen.module.get_functions() {
        if function.get_call_conventions() == TAILCC {
            function.set_call_conventions(CCC);
        }
        for block in function.get_basic_block_iter() {
            for instruction in block.get_instructions() {
                if instruction.get_opcode() != InstructionOpcode::Call {
                    continue;
                }
                let call = CallSiteValue::try_from(instruction)
                    .map_err(|()| "a call that is none".to_string())?;
                if call.get_call_convention() == TAILCC {
                    call.set_call_convention(CCC);
                }
            }
        }
    }
    Ok(())
}

/// The processor a program is compiled for, as LLVM names it.
struct Cpu {
    goal: HexTarget,
    triple: String,
    name: String,
    features: String,
}

impl Cpu {
    fn of(goal: HexTarget) -> Cpu {
        if goal.native {
            // It fails only in an LLVM without this machine's processor,
            // which `Target::from_triple` then says.
            let _ = Target::initialize_native(&InitializationConfig::default());
            let text = |s: &std::ffi::CStr, or: &str| s.to_str().unwrap_or(or).to_string();
            Cpu {
                goal,
                triple: text(TargetMachine::get_default_triple().as_str(), ""),
                name: text(&TargetMachine::get_host_cpu_name(), "generic"),
                features: text(&TargetMachine::get_host_cpu_features(), ""),
            }
        } else {
            Target::initialize_all(&InitializationConfig::default());
            Cpu {
                goal,
                triple: goal.llvm_triple().to_string(),
                name: "generic".to_string(),
                features: match goal.arch {
                    Arch::X86_64 | Arch::Aarch64 => String::new(),
                    Arch::Wasm32 => WASM_FEATURES.to_string(),
                },
            }
        }
    }
}

/// The module of unit `unit` of `program` for `cpu`, verified, and the
/// machine to compile it for.
fn module<'ctx>(
    context: &'ctx Context,
    program: &Program,
    name: &str,
    cpu: &Cpu,
    units: &Units,
    unit: usize,
) -> Result<(Gen<'ctx>, TargetMachine)> {
    let goal = cpu.goal;
    if program.width != goal.width() {
        return Err(format!(
            "the program is not lowered for the addresses of {}",
            goal.name()
        ));
    }
    let triple = TargetTriple::create(&cpu.triple);
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let machine = target
        .create_target_machine(
            &triple,
            &cpu.name,
            &cpu.features,
            OptimizationLevel::Aggressive,
            match goal.arch {
                Arch::X86_64 | Arch::Aarch64 => RelocMode::PIC,
                Arch::Wasm32 => RelocMode::Static,
            },
            CodeModel::Default,
        )
        .ok_or_else(|| format!("LLVM has no target machine for {}", goal.name()))?;
    let module = context.create_module(name);
    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    let mut gen = Gen {
        context,
        module,
        functions: vec![None; program.functions.len()],
        strings: HashMap::new(),
        globals: Vec::new(),
        runtime: HashMap::new(),
        bytes: HashMap::new(),
        no_reuse: None,
        personality: None,
        stats: None,
        cover: None,
        tables: HashMap::new(),
        section: section(goal.os),
        os: goal.os,
        arch: goal.arch,
    };
    gen.declare(program, units, unit);
    let part = &units.units[unit];
    // In the order of the program, whichever are copies.
    let mut defined: Vec<usize> = part.owned.iter().chain(&part.copies).copied().collect();
    defined.sort_unstable();
    for index in defined {
        gen.define(program, units, index)
            .map_err(|e| format!("cannot compile `{}`: {e}", program.functions[index].name))?;
    }
    // In a browser the runtime's own `hex_start` calls the program.
    if let (Some((_, start, end)), true) = (gen.section, unit == units.main) {
        if goal.os == Os::Windows {
            gen.code_ends(start, end);
        }
        let table = gen.code_table(start, end);
        let exported = |symbol| {
            (program.functions.iter())
                .position(|f| f.export == Some(symbol))
                .map(|index| FuncId(index as u32))
        };
        if let (Some(entry), Some(release)) =
            (exported("hex_main"), exported("hex_release_globals"))
        {
            let entry = gen.function(program, units, entry);
            let release = gen.function(program, units, release);
            gen.c_main(entry, release, table)?;
        }
    }
    if goal.arch != Arch::Wasm32 {
        // There such a function returns nothing (`Gen::in_memory`).
        gen.keep_tail_returns(program, units, unit);
    }
    gen.module.verify().map_err(|e| e.to_string())?;
    Ok((gen, machine))
}

struct Gen<'ctx> {
    context: &'ctx Context,
    module: Module<'ctx>,
    /// The LLVM function of each IR function the unit has or refers to.
    functions: Vec<Option<FunctionValue<'ctx>>>,
    /// The static object of each string literal used so far.
    strings: HashMap<StrId, GlobalValue<'ctx>>,
    /// The storage of each top-level value; `None` for a `unit`.
    globals: Vec<Option<GlobalValue<'ctx>>>,
    /// The runtime functions declared so far, by symbol.
    runtime: HashMap<&'static str, FunctionValue<'ctx>>,
    /// Read-only bytes for panic messages and file names.
    bytes: HashMap<String, GlobalValue<'ctx>>,
    /// The static object a token with no memory is (T84), once used.
    no_reuse: Option<GlobalValue<'ctx>>,
    /// The personality of landing pads (D68), once used.
    personality: Option<FunctionValue<'ctx>>,
    /// The runtime's flag for `HEX_STATS` (T196), once used.
    stats: Option<GlobalValue<'ctx>>,
    /// The coverage counters of `hex test -cover` (T164), if any.
    cover: Option<GlobalValue<'ctx>>,
    /// The read-only data of each table of constants (T256) used so far.
    tables: HashMap<TableId, GlobalValue<'ctx>>,
    /// The section of the Hex code and its ends, for the target's OS;
    /// `None` in a browser.
    section: Option<(&'static str, &'static str, &'static str)>,
    os: Os,
    arch: Arch,
}

impl<'ctx> Gen<'ctx> {
    /// LLVM 19's dead argument pass changes what an internal function
    /// returns when no caller reads part of it, even when the function
    /// ends in a `musttail` call that returns the whole struct, and the
    /// call then no longer matches (D309). A function with parts and a
    /// tail call is listed in `llvm.compiler.used`, a use that is not a
    /// call, so the pass leaves it as it is; it stays internal.
    /// One that other units call keeps its type anyway.
    ///
    /// The same pass takes the parameters away that a function does not
    /// read, and with them the room for its tail calls ([`crate::room`]).
    fn keep_tail_returns(&mut self, program: &Program, units: &Units, unit: usize) {
        let ptr = self.context.ptr_type(AddressSpace::default());
        let kept: Vec<_> = (units.units[unit].owned.iter())
            .filter(|&&i| {
                let f = &program.functions[i];
                if f.conv != Conv::Hex || units.shared[i] {
                    return false;
                }
                let split = !f.parts.is_empty() && tail_calls(&f.body, false);
                let has_room = (units.room.as_ref())
                    .is_some_and(|room| Room::is_on_stack(room.for_function(i)));
                split || has_room && tail_calls(&f.body, true)
            })
            .filter_map(|&i| self.functions[i])
            .map(|f| f.as_global_value().as_pointer_value())
            .collect();
        if kept.is_empty() {
            return;
        }
        let used = (self.module).add_global(
            ptr.array_type(kept.len() as u32),
            None,
            "llvm.compiler.used",
        );
        used.set_linkage(Linkage::Appending);
        used.set_section(Some("llvm.metadata"));
        used.set_initializer(&ptr.const_array(&kept));
    }

    /// Of the calls that LLVM itself found at the end of a function on
    /// Windows, those of one that takes more on the stack than the function
    /// does are calls like any other again: there is no room for them
    /// ([`crate::room`]). Those that must be tail calls have it.
    fn undo_large_tails(&self) {
        let places_of = |types: &mut dyn Iterator<Item = BasicTypeEnum>| -> usize {
            types.map(|t| if is_128_bits(t) { 2 } else { 1 }).sum()
        };
        let functions = self.module.get_functions();
        for function in functions.filter(|f| f.get_call_conventions() == TAILCC) {
            let room = places_of(&mut function.get_param_iter().map(|p| p.get_type()));
            for block in function.get_basic_blocks() {
                for instruction in block.get_instructions() {
                    let Ok(call) = CallSiteValue::try_from(instruction) else {
                        continue;
                    };
                    if call.get_tail_call_kind() != LLVMTailCallKind::LLVMTailCallKindTail {
                        continue;
                    }
                    let mut types = (0..call.count_arguments())
                        .filter_map(|i| instruction.get_operand(i)?.value())
                        .map(|value| value.get_type());
                    let need = places_of(&mut types);
                    if Room::is_on_stack(need) && need > room {
                        call.set_tail_call_kind(LLVMTailCallKind::LLVMTailCallKindNone);
                    }
                }
            }
        }
    }

    /// On arm64 what a function takes on the stack is given back in whole
    /// pairs of 8 bytes, and what the function calls last may write all of
    /// it. For its caller LLVM counts only the bytes of the arguments, and
    /// keeps something of its own right above them, which was lost then. So
    /// a call gives as much as the function takes back: what is added is
    /// never set or read. LLVM drops such a parameter of a function, so it
    /// comes after the passes, and only to the calls.
    fn fill_stack(&self) -> Result<()> {
        let is_apple = self.os.is_apple();
        let builder = self.context.create_builder();
        for function in self.module.get_functions() {
            for block in function.get_basic_blocks() {
                for instruction in block.get_instructions() {
                    let is_invoke = instruction.get_opcode() == InstructionOpcode::Invoke;
                    if !is_invoke && instruction.get_opcode() != InstructionOpcode::Call {
                        continue;
                    }
                    // SAFETY: it is one of the two that call.
                    let call = unsafe { CallSiteValue::new(instruction.as_value_ref()) };
                    // What LLVM must make a tail call it rounds itself.
                    let is_tail = !is_invoke
                        && call.get_tail_call_kind() == LLVMTailCallKind::LLVMTailCallKindMustTail;
                    if call.get_call_convention() != TAILCC || is_tail {
                        continue;
                    }
                    let types = call.get_called_fn_type().get_param_types();
                    let fill = filling(self.context, &types, is_apple);
                    if !fill.is_empty() {
                        self.with_more(&builder, instruction, call, &fill)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Makes `call` anew with more arguments, of the types `more`, that have
    /// no value.
    fn with_more(
        &self,
        builder: &Builder<'ctx>,
        instruction: InstructionValue<'ctx>,
        call: CallSiteValue<'ctx>,
        more: &[BasicTypeEnum<'ctx>],
    ) -> Result<()> {
        let missing = || "a call without one of its parts".to_string();
        let old = call.get_called_fn_type();
        let mut types = old.get_param_types();
        types.extend(more.iter().map(|ty| BasicMetadataTypeEnum::from(*ty)));
        let fn_type = match old.get_return_type() {
            Some(ret) => ret.fn_type(&types, false),
            None => self.context.void_type().fn_type(&types, false),
        };
        let count = call.count_arguments();
        let operand = |i: u32| instruction.get_operand(i).ok_or_else(missing);
        let mut args = (0..count)
            .map(|i| operand(i)?.value().ok_or_else(missing))
            .collect::<Result<Vec<BasicValueEnum>>>()?;
        for ty in more {
            args.push(match ty {
                BasicTypeEnum::FloatType(float) => float.get_undef().into(),
                other => other.into_int_type().get_undef().into(),
            });
        }
        let last = instruction.get_num_operands() - 1;
        let callee = operand(last)?.value().ok_or_else(missing)?;
        let callee = callee.into_pointer_value();
        builder.position_before(&instruction);
        let new = if instruction.get_opcode() == InstructionOpcode::Invoke {
            let block = |i: u32| operand(i)?.block().ok_or_else(missing);
            let (then, pad) = (block(last - 2)?, block(last - 1)?);
            builder.build_indirect_invoke(fn_type, callee, &args, then, pad, "")
        } else {
            let args: Vec<BasicMetadataValueEnum> = args.iter().map(|a| (*a).into()).collect();
            builder.build_indirect_call(fn_type, callee, &args, "")
        };
        let new = new.map_err(err)?;
        new.set_call_convention(TAILCC);
        if instruction.get_opcode() == InstructionOpcode::Call {
            new.set_tail_call_kind(call.get_tail_call_kind());
        }
        let places = [AttributeLoc::Return, AttributeLoc::Function];
        for place in places
            .into_iter()
            .chain((0..count).map(AttributeLoc::Param))
        {
            for attribute in call.attributes(place) {
                new.add_attribute(place, attribute);
            }
        }
        let made = match new.try_as_basic_value() {
            ValueKind::Basic(value) => value.as_instruction_value().ok_or_else(missing)?,
            ValueKind::Instruction(made) => made,
        };
        made.set_debug_location(instruction.get_debug_location());
        instruction.replace_all_uses_with(&made);
        instruction.erase_from_basic_block();
        Ok(())
    }

    fn ptr(&self) -> inkwell::types::PointerType<'ctx> {
        self.context.ptr_type(AddressSpace::default())
    }

    fn i64(&self) -> inkwell::types::IntType<'ctx> {
        self.context.i64_type()
    }

    /// The LLVM type of a value, or `None` for `unit`.
    fn ty(&self, ty: Ty) -> Option<BasicTypeEnum<'ctx>> {
        let c = self.context;
        Some(match ty {
            Ty::Int { bits: 8, .. } | Ty::Bool => c.i8_type().into(),
            Ty::Int { bits: 16, .. } => c.i16_type().into(),
            Ty::Int { bits: 32, .. } | Ty::Char => c.i32_type().into(),
            Ty::Int { bits: 128, .. } => c.i128_type().into(),
            Ty::Int { .. } => c.i64_type().into(),
            Ty::F32 => c.f32_type().into(),
            Ty::F64 => c.f64_type().into(),
            Ty::Unit => return None,
            Ty::Obj => self.ptr().into(),
        })
    }

    /// The types that carry the `types` a function returns together. On
    /// x86-64 only three registers for integers and addresses return
    /// values; with more, LLVM returns all of them in memory, and then
    /// refuses a `musttail` call (D376). What the three do not hold goes in
    /// XMM registers, of which there are four, as many as there are slots
    /// ([`crate::parts::SLOTS`]).
    fn carried(&self, types: &[BasicTypeEnum<'ctx>]) -> Vec<BasicTypeEnum<'ctx>> {
        if self.arch != Arch::X86_64 {
            return types.to_vec();
        }
        let mut free = 3;
        let mut carry = |t: &BasicTypeEnum<'ctx>| {
            let wide = match t {
                BasicTypeEnum::IntType(int) => int.get_bit_width() > 64,
                BasicTypeEnum::PointerType(_) => false,
                _ => return *t,
            };
            let registers = if wide { 2 } else { 1 };
            if registers <= free {
                free -= registers;
                *t
            } else if wide {
                self.context.i64_type().vec_type(2).into()
            } else {
                self.context.f64_type().into()
            }
        };
        types.iter().map(&mut carry).collect()
    }

    /// What a Hex function takes for `params`. On x86-64 a 128-bit integer
    /// is two of 64: on the stack LLVM aligns a whole one to 16 bytes, and
    /// where that leaves a gap, a caller and a function of `tailcc` differ
    /// in how much the function gives back when it returns.
    fn taken(&self, params: &[Ty]) -> Vec<Ty> {
        let half = Ty::Int {
            bits: 64,
            signed: false,
        };
        (params.iter())
            .flat_map(|ty| match self.halves(*ty) {
                true => vec![half; 2],
                false => vec![*ty],
            })
            .collect()
    }

    /// Whether [`Gen::taken`] makes two of a parameter of type `ty`.
    fn halves(&self, ty: Ty) -> bool {
        self.arch == Arch::X86_64 && matches!(ty, Ty::Int { bits: 128, .. })
    }

    /// The type of a function with C's convention.
    fn fn_type(&self, params: &[Ty], ret: Ty) -> FunctionType<'ctx> {
        let params: Vec<BasicMetadataTypeEnum> = params
            .iter()
            .filter_map(|t| self.ty(*t))
            .map(Into::into)
            .collect();
        match self.ty(ret) {
            Some(t) => t.fn_type(&params, false),
            None => self.context.void_type().fn_type(&params, false),
        }
    }

    /// The type of a Hex function that gives `result` (see
    /// [`Gen::result`]).
    fn hex_type(&self, params: &[Ty], result: Option<BasicTypeEnum<'ctx>>) -> FunctionType<'ctx> {
        let mut params: Vec<BasicMetadataTypeEnum> = params
            .iter()
            .filter_map(|t| self.ty(*t))
            .map(Into::into)
            .collect();
        if self.in_memory(result) {
            params.insert(0, self.ptr().into());
            return self.context.void_type().fn_type(&params, false);
        }
        match result {
            Some(t) => t.fn_type(&params, false),
            None => self.context.void_type().fn_type(&params, false),
        }
    }

    /// What a Hex function gives that returns `ret` and then `parts`: one
    /// struct when there are parts (D309).
    fn result(&self, ret: Ty, parts: &[Ty]) -> Option<BasicTypeEnum<'ctx>> {
        if parts.is_empty() {
            return self.ty(ret);
        }
        let fields: Vec<BasicTypeEnum> = (std::iter::once(&ret).chain(parts))
            .filter_map(|t| self.ty(*t))
            .collect();
        let fields = self.carried(&fields);
        Some(self.context.struct_type(&fields, false).into())
    }

    /// Whether a Hex function writes its `result` where its first
    /// parameter says, and returns nothing: in WebAssembly, for more than
    /// one value of it, which 128 bits are too. LLVM would do the same
    /// there, with a call that is then no tail call, as the memory would be
    /// the caller's own; this way a tail call passes on its own place.
    fn in_memory(&self, result: Option<BasicTypeEnum<'ctx>>) -> bool {
        self.arch == Arch::Wasm32
            && match result {
                Some(BasicTypeEnum::StructType(_)) => true,
                Some(BasicTypeEnum::IntType(t)) => t.get_bit_width() > 64,
                _ => false,
            }
    }

    fn string_attribute(&self, key: &str, value: &str) -> Attribute {
        self.context.create_string_attribute(key, value)
    }

    fn enum_attribute(&self, name: &str) -> Attribute {
        self.int_attribute(name, 0)
    }

    fn int_attribute(&self, name: &str, value: u64) -> Attribute {
        let kind = Attribute::get_named_enum_kind_id(name);
        self.context.create_enum_attribute(kind, value)
    }

    /// Says of an object a Hex function takes or gives that it is one
    /// (T198): never null. A slot of an object may hold null for a while
    /// (while a place in it changes), but no variable does. It is not
    /// said to have a header to read at an aligned address: a short
    /// string is no object, and its value no address (D131).
    fn object_attributes(&self, f: FunctionValue<'ctx>, at: AttributeLoc) {
        f.add_attribute(at, self.enum_attribute("nonnull"));
        f.add_attribute(at, self.enum_attribute("noundef"));
    }

    /// Declares the functions that unit `unit` has, in their order, and the
    /// top-level values. What else it refers to is declared where it is
    /// first used, so that the module holds nothing of the rest.
    fn declare(&mut self, program: &Program, units: &Units, unit: usize) {
        for &index in &units.units[unit].owned {
            let linkage = match program.functions[index].export {
                Some(_) => Linkage::External,
                None if units.shared[index] => Linkage::External,
                None => Linkage::Internal,
            };
            self.declare_function(program, units, index, linkage);
        }
        for &index in &units.units[unit].copies {
            self.declare_function(program, units, index, Linkage::AvailableExternally);
        }
        self.declare_globals(program, units, unit);
    }

    /// The LLVM function of `id`, declared the first time when another
    /// unit has it.
    fn function(&mut self, program: &Program, units: &Units, id: FuncId) -> FunctionValue<'ctx> {
        let index = id.0 as usize;
        match self.functions[index] {
            Some(f) => f,
            None => self.declare_function(program, units, index, Linkage::External),
        }
    }

    fn declare_function(
        &mut self,
        program: &Program,
        units: &Units,
        index: usize,
        linkage: Linkage,
    ) -> FunctionValue<'ctx> {
        let function = &program.functions[index];
        let mut taken: Vec<Ty> = function
            .params
            .iter()
            .map(|p| function.vars[p.0 as usize])
            .collect();
        if let Some(room) = units.room.as_ref().filter(|_| function.conv == Conv::Hex) {
            fill(&mut taken, room.for_function(index));
        }
        let result = self.result(function.ret, &function.parts);
        let placed = function.conv == Conv::Hex && self.in_memory(result);
        let fn_type = match function.conv {
            Conv::Hex => {
                taken = self.taken(&taken);
                self.hex_type(&taken, result)
            }
            Conv::C => self.fn_type(&taken, function.ret),
        };
        let name = &units.symbols[index];
        let value = self.module.add_function(name, fn_type, Some(linkage));
        value.as_global_value().set_alignment(FUNCTION_ALIGN);
        if function.export.is_none() && linkage != Linkage::Internal {
            // Only the program's own units see it.
            value
                .as_global_value()
                .set_visibility(GlobalVisibility::Hidden);
        }
        if function.conv == Conv::Hex {
            value.set_call_conventions(TAILCC);
            // Only these: what the runtime calls takes what the
            // runtime gives it.
            let objects = (taken.iter())
                .filter(|ty| self.ty(**ty).is_some())
                .enumerate()
                .filter(|(_, ty)| **ty == Ty::Obj);
            for (index, _) in objects {
                let index = index as u32 + u32::from(placed);
                self.object_attributes(value, AttributeLoc::Param(index));
            }
            if placed {
                // Memory of the caller's that nothing else points to.
                let at = AttributeLoc::Param(0);
                for name in ["noalias", "nocapture", "nonnull", "noundef"] {
                    value.add_attribute(at, self.enum_attribute(name));
                }
            }
            if function.ret == Ty::Obj {
                self.object_attributes(value, AttributeLoc::Return);
            }
        }
        self.functions[index] = Some(value);
        let Some((section, ..)) = self.section else {
            // In a browser, whose every byte is downloaded: code no larger
            // than it must be, short of `minsize`, which saves another 1 %
            // and takes the speed of loops for it.
            value.add_attribute(AttributeLoc::Function, self.enum_attribute("optsize"));
            // Nothing walks the stack or unwinds it.
            return value;
        };
        value.add_attribute(
            AttributeLoc::Function,
            self.string_attribute("frame-pointer", "all"),
        );
        // Unwind tables, which the system's unwinder reads (D68).
        let uwtable = Attribute::get_named_enum_kind_id("uwtable");
        value.add_attribute(
            AttributeLoc::Function,
            self.context.create_enum_attribute(uwtable, 2),
        );
        // Through LLVM itself: inkwell, on a macOS host, would write an
        // ELF section name as a Mach-O one (`,hex_code`; T141).
        let name = std::ffi::CString::new(section).expect("no NUL");
        // SAFETY: a function of this module, and a C string that lives
        // through the call, which LLVM copies.
        unsafe {
            inkwell::llvm_sys::core::LLVMSetSection(
                inkwell::values::AsValueRef::as_value_ref(&value),
                name.as_ptr(),
            )
        };
        value
    }

    /// The static object of string literal `id`, defined the first time.
    fn string(&mut self, program: &Program, id: StrId) -> PointerValue<'ctx> {
        if let Some(global) = self.strings.get(&id) {
            return global.as_pointer_value();
        }
        let text = &program.strings[id.0 as usize];
        let mut bytes = Vec::with_capacity(HEADER_SIZE + 8 + text.len());
        bytes.extend_from_slice(&STATIC_RC.to_le_bytes());
        // A static object is never freed, so its size and drop function
        // are never read.
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
        bytes.extend_from_slice(text);
        let name = format!("hx_str{}", self.strings.len());
        let global = self.constant_bytes(&name, &bytes, 8);
        self.strings.insert(id, global);
        global.as_pointer_value()
    }

    /// The read-only data of table `id`, defined the first time.
    fn table(&mut self, program: &Program, id: TableId) -> PointerValue<'ctx> {
        if let Some(global) = self.tables.get(&id) {
            return global.as_pointer_value();
        }
        let name = format!("hx_table{}", self.tables.len());
        let (bytes, strings) = table_bytes(program, &program.tables[id.0 as usize]);
        let global = if strings.is_empty() {
            self.constant_bytes(&name, &bytes, 8)
        } else {
            // Objects, some of them strings of their own: an array of
            // pointers, the other ones values (D131, D132).
            let ptr = self.context.ptr_type(AddressSpace::default());
            let mut strings = strings.into_iter().peekable();
            let size = program.width.bytes() as usize;
            let words: Vec<_> = (bytes.chunks_exact(size))
                .enumerate()
                .map(
                    |(i, bytes)| match strings.next_if(|(at, _)| *at == size * i) {
                        Some((_, id)) => self.string(program, id),
                        None => {
                            let mut word = [0; 8];
                            word[..size].copy_from_slice(bytes);
                            let word = u64::from_le_bytes(word);
                            self.i64().const_int(word, false).const_to_pointer(ptr)
                        }
                    },
                )
                .collect();
            let value = ptr.const_array(&words);
            let global = self.module.add_global(value.get_type(), None, &name);
            global.set_initializer(&value);
            global.set_constant(true);
            global.set_linkage(Linkage::Private);
            global.set_alignment(8);
            global
        };
        self.tables.insert(id, global);
        global.as_pointer_value()
    }

    /// Declares the storage of the top-level values and of the coverage
    /// counters: the main unit has it, and the others refer to it.
    fn declare_globals(&mut self, program: &Program, units: &Units, unit: usize) {
        let alone = units.units.len() == 1;
        let place = |global: GlobalValue<'ctx>, zero: inkwell::values::ArrayValue<'ctx>| {
            if unit == units.main {
                global.set_initializer(&zero);
            }
            if alone {
                global.set_linkage(Linkage::Internal);
            } else {
                global.set_linkage(Linkage::External);
                global.set_visibility(GlobalVisibility::Hidden);
            }
        };
        let mut seen: HashMap<String, usize> = HashMap::new();
        for (name, ty) in &program.globals {
            if *ty == Ty::Unit {
                self.globals.push(None);
                continue;
            }
            // Numbered among those of its name, as a function's symbol is.
            let clean = plain_name(name);
            let n = seen.entry(clean.clone()).or_default();
            let symbol = format!("hg{n}_{clean}");
            *n += 1;
            let storage = self.context.i8_type().array_type(16);
            let global = self.module.add_global(storage, None, &symbol);
            place(global, storage.const_zero());
            global.set_alignment(16);
            self.globals.push(Some(global));
        }
        if let Some(cover) = program.cover {
            let storage = self.context.i32_type().array_type(cover.counters.max(1));
            let global = self.module.add_global(storage, None, "hx_cover");
            place(global, storage.const_zero());
            global.set_alignment(8);
            self.cover = Some(global);
        }
    }

    /// Read-only bytes as a private constant.
    fn constant_bytes(&self, name: &str, bytes: &[u8], align: u32) -> GlobalValue<'ctx> {
        let value = self.context.const_string(bytes, false);
        let global = self.module.add_global(value.get_type(), None, name);
        global.set_initializer(&value);
        global.set_constant(true);
        global.set_linkage(Linkage::Private);
        global.set_alignment(align);
        global
    }

    /// The text `text` as read-only bytes, defined the first time.
    fn bytes(&mut self, text: &str) -> PointerValue<'ctx> {
        if let Some(global) = self.bytes.get(text) {
            return global.as_pointer_value();
        }
        let name = format!("hx_bytes{}", self.bytes.len());
        let global = self.constant_bytes(&name, text.as_bytes(), 1);
        self.bytes.insert(text.to_string(), global);
        global.as_pointer_value()
    }

    /// The static object a token with no memory is (T84).
    fn no_reuse(&mut self) -> PointerValue<'ctx> {
        if let Some(global) = self.no_reuse {
            return global.as_pointer_value();
        }
        let mut bytes = STATIC_RC.to_le_bytes().to_vec();
        bytes.resize(HEADER_SIZE, 0);
        let global = self.constant_bytes("hx_no_reuse", &bytes, 8);
        self.no_reuse = Some(global);
        global.as_pointer_value()
    }

    /// `__gcc_personality_v0`, the personality of landing pads that only
    /// clean up (D68), declared the first time. Windows has one for its own
    /// unwind tables.
    fn personality(&mut self) -> FunctionValue<'ctx> {
        if let Some(f) = self.personality {
            return f;
        }
        let fn_type = self.context.i32_type().fn_type(&[], true);
        let name = match self.os {
            Os::Windows => "__gcc_personality_seh0",
            _ => "__gcc_personality_v0",
        };
        let f = (self.module).add_function(name, fn_type, Some(Linkage::External));
        self.personality = Some(f);
        f
    }

    /// The runtime function `symbol`, declared the first time with the C
    /// convention. A narrow integer or `bool` is extended by the caller, as
    /// the C convention of arm64 macOS asks.
    fn runtime(&mut self, symbol: &'static str, params: &[Ty], ret: Ty) -> FunctionValue<'ctx> {
        if let Some(f) = self.runtime.get(symbol) {
            return *f;
        }
        let fn_type = self.fn_type(params, ret);
        let f = self
            .module
            .add_function(symbol, fn_type, Some(Linkage::External));
        // The runtime's functions with 128-bit numbers (`wide_abi` in
        // `hex-ffi`).
        let wide = |ty: &Ty| matches!(ty, Ty::Int { bits: 128, .. });
        if self.os == Os::Windows && (wide(&ret) || params.iter().any(wide)) {
            f.set_call_conventions(X86_64_SYSV);
        }
        let extend = |ty: Ty| match ty {
            Ty::Bool
            | Ty::Int {
                bits: 8 | 16,
                signed: false,
            } => Some("zeroext"),
            Ty::Int {
                bits: 8 | 16,
                signed: true,
            } => Some("signext"),
            _ => None,
        };
        let mut index = 0;
        for ty in params {
            if self.ty(*ty).is_none() {
                continue;
            }
            if let Some(name) = extend(*ty) {
                f.add_attribute(AttributeLoc::Param(index), self.enum_attribute(name));
            }
            index += 1;
        }
        if let Some(name) = extend(ret) {
            f.add_attribute(AttributeLoc::Return, self.enum_attribute(name));
        }
        if symbol == "hex_raise" {
            f.add_attribute(AttributeLoc::Function, self.enum_attribute("noreturn"));
        } else {
            // Every other function of the runtime, and of a native
            // package, is `extern "C"`, which a panic never leaves (T198).
            f.add_attribute(AttributeLoc::Function, self.enum_attribute("nounwind"));
        }
        if let "hex_alloc_fields" | "hex_alloc_heap_fields" = symbol {
            // New memory, which nothing else points to yet.
            f.add_attribute(AttributeLoc::Return, self.enum_attribute("noalias"));
            f.add_attribute(AttributeLoc::Return, self.enum_attribute("nonnull"));
        }
        self.runtime.insert(symbol, f);
        f
    }

    /// `HEX_STATS_ON` of `hex_runtime::stats`: one byte, not zero while
    /// the program counts what reference counting costs it.
    fn stats_flag(&mut self) -> GlobalValue<'ctx> {
        if let Some(flag) = self.stats {
            return flag;
        }
        let flag = self
            .module
            .add_global(self.context.i8_type(), None, "HEX_STATS_ON");
        flag.set_linkage(Linkage::External);
        self.stats = Some(flag);
        flag
    }

    /// The symbols at the ends of the Hex code on Windows, in sections that
    /// the linker puts before and after it.
    fn code_ends(&mut self, start: &str, end: &str) {
        let ends = [(start, ".hexcode$a"), (end, ".hexcode$z")];
        let text: String = (ends.iter())
            .map(|(symbol, section)| {
                format!(".section {section},\"xr\"\n.globl {symbol}\n{symbol}:\n.byte 0xcc\n")
            })
            .collect();
        self.module.set_inline_assembly(&text);
    }

    /// `hex_code_table`: one range, the section of the Hex code (see
    /// `hex_runtime::unwind`), with no landing pads.
    fn code_table(&mut self, start: &str, end: &str) -> GlobalValue<'ctx> {
        let i8 = self.context.i8_type();
        let bound = |name: &str| {
            let global = self.module.add_global(i8, None, name);
            global.set_linkage(Linkage::External);
            global.as_pointer_value().const_to_int(self.i64())
        };
        let (start, end) = (bound(start), bound(end));
        let ranges = hex_runtime::unwind::RANGES as u64;
        let words = [
            self.i64().const_int(ranges | 1, false),
            start,
            end,
            self.i64().const_zero(),
            self.i64().const_zero(),
        ];
        let value = self.i64().const_array(&words);
        let table = self
            .module
            .add_global(value.get_type(), None, "hex_code_table");
        table.set_initializer(&value);
        table.set_constant(true);
        table.set_linkage(Linkage::Private);
        table.set_alignment(8);
        table
    }

    /// The C `main`: `hex_start(argc, argv, hex_main, hex_release_globals,
    /// hex_code_table)`, which runs the program (see `hex-runtime`).
    fn c_main(
        &mut self,
        entry: FunctionValue<'ctx>,
        release: FunctionValue<'ctx>,
        table: GlobalValue<'ctx>,
    ) -> Result<()> {
        let i32_ = self.context.i32_type();
        let ptr = self.ptr();
        let main = self.module.add_function(
            "main",
            i32_.fn_type(&[i32_.into(), ptr.into()], false),
            Some(Linkage::External),
        );
        let start = self.module.add_function(
            "hex_start",
            i32_.fn_type(
                &[i32_.into(), ptr.into(), ptr.into(), ptr.into(), ptr.into()],
                false,
            ),
            Some(Linkage::External),
        );
        let builder = self.context.create_builder();
        builder.position_at_end(self.context.append_basic_block(main, "entry"));
        let argc = main.get_nth_param(0).expect("argc");
        let argv = main.get_nth_param(1).expect("argv");
        let hex_main = entry.as_global_value().as_pointer_value();
        let release = release.as_global_value().as_pointer_value();
        let status = builder
            .build_call(
                start,
                &[
                    argc.into(),
                    argv.into(),
                    hex_main.into(),
                    release.into(),
                    table.as_pointer_value().into(),
                ],
                "status",
            )
            .map_err(|e| e.to_string())?;
        let status = basic(status.try_as_basic_value()).expect("a status");
        builder
            .build_return(Some(&status))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn define(&mut self, program: &Program, units: &Units, index: usize) -> Result<()> {
        // Each `for` loop as its two loops (T197).
        let split = crate::chunks::split(&program.functions[index]);
        let function = split.as_ref().unwrap_or(&program.functions[index]);
        let value = self.functions[index].expect("a function of the unit");
        let builder = self.context.create_builder();
        let entry = self.context.append_basic_block(value, "entry");
        builder.position_at_end(entry);
        // A slot for each variable, at the start: LLVM keeps them in
        // registers.
        let mut vars = Vec::new();
        for ty in &function.vars {
            vars.push(match self.ty(*ty) {
                Some(t) => Some((builder.build_alloca(t, "v").map_err(|e| e.to_string())?, t)),
                None => None,
            });
        }
        let mut params = value.get_param_iter();
        let result = self.result(function.ret, &function.parts);
        let place = (function.conv == Conv::Hex && self.in_memory(result))
            .then(|| params.next().expect("a place").into_pointer_value());
        for p in &function.params {
            let Some((slot, whole)) = vars[p.0 as usize] else {
                continue;
            };
            let mut next = || params.next().expect("a parameter per value");
            let mut param = next();
            if function.conv == Conv::Hex && self.halves(function.vars[p.0 as usize]) {
                param = joined(&builder, whole.into_int_type(), param, next())?.into();
            }
            builder
                .build_store(slot, param)
                .map_err(|e| e.to_string())?;
        }
        let mut emit = Emit {
            gen: self,
            builder,
            program,
            units,
            function,
            value,
            vars,
            loops: Vec::new(),
            exits: Vec::new(),
            done: false,
            pending: None,
            held: Vec::new(),
            parts: HashMap::new(),
            last_parts: Vec::new(),
            results: Vec::new(),
            place,
        };
        // Drop functions run inside `hex_dec`, which never nests them
        // deeply, and must not panic while a panic unwinds; the functions
        // through which the runtime calls closures start a task's stack.
        let runtime_called = function.conv == Conv::C && function.export.is_none();
        if !runtime_called && function.checks_stack() {
            emit.stack_check()?;
        }
        if function.conv == Conv::Hex {
            // The function owns the objects passed to it.
            let held = function.entry_cleanup.clone();
            emit.budget_check(&held, None)?;
        }
        emit.block(&function.body)?;
        if !emit.done {
            // Only unreachable code ends without a terminator.
            emit.trap()?;
        }
        Ok(())
    }
}

/// What a call to Hex code calls.
#[derive(Clone, Copy)]
enum Callee<'ctx> {
    Direct(FunctionValue<'ctx>),
    /// Code of this type at this address: a closure's.
    Indirect(FunctionType<'ctx>, PointerValue<'ctx>),
}

/// The value a call gives, if any.
fn basic(kind: ValueKind) -> Option<BasicValueEnum> {
    match kind {
        ValueKind::Basic(value) => Some(value),
        ValueKind::Instruction(_) => None,
    }
}

/// Emits the statements of one function.
struct Emit<'a, 'ctx> {
    gen: &'a mut Gen<'ctx>,
    builder: Builder<'ctx>,
    program: &'a Program,
    units: &'a Units,
    function: &'a crate::ir::Function,
    value: FunctionValue<'ctx>,
    /// The slot of each IR variable, with its type; `None` for `unit`.
    vars: Vec<Option<(PointerValue<'ctx>, BasicTypeEnum<'ctx>)>>,
    /// For each loop around the current statement: where `break` and
    /// `continue` go.
    loops: Vec<(BasicBlock<'ctx>, BasicBlock<'ctx>)>,
    /// Where `exit` goes for each block around the current statement.
    exits: Vec<(u32, BasicBlock<'ctx>)>,
    /// Whether the current block has its terminator.
    done: bool,
    /// The objects to release if the next statement panics (`on panic`).
    pending: Option<Vec<VarId>>,
    /// The same for the statement being emitted.
    held: Vec<VarId>,
    /// The values a call returned after its first, by the variable it set,
    /// for [`Value::Part`] (D309), and those of the last call emitted.
    parts: HashMap<VarId, Vec<BasicValueEnum<'ctx>>>,
    last_parts: Vec<BasicValueEnum<'ctx>>,
    /// What the next `return` gives after its own ([`Stmt::Results`]).
    results: Vec<BasicValueEnum<'ctx>>,
    /// Where the function writes what it gives (see [`Gen::in_memory`]).
    place: Option<PointerValue<'ctx>>,
}

type Result<T> = std::result::Result<T, String>;

fn err(e: inkwell::builder::BuilderError) -> String {
    e.to_string()
}

impl<'ctx> Emit<'_, 'ctx> {
    fn block_named(&self, name: &str) -> BasicBlock<'ctx> {
        self.gen.context.append_basic_block(self.value, name)
    }

    fn i64(&self, n: u64) -> IntValue<'ctx> {
        self.gen.i64().const_int(n, false)
    }

    fn get(&self, var: VarId) -> Result<Option<BasicValueEnum<'ctx>>> {
        match self.vars[var.0 as usize] {
            Some((slot, ty)) => Ok(Some(self.builder.build_load(ty, slot, "").map_err(err)?)),
            None => Ok(None),
        }
    }

    fn get_ptr(&self, var: VarId) -> Result<PointerValue<'ctx>> {
        Ok(self.get(var)?.expect("an object").into_pointer_value())
    }

    fn get_int(&self, var: VarId) -> Result<IntValue<'ctx>> {
        Ok(self.get(var)?.expect("an integer").into_int_value())
    }

    fn set(&self, var: VarId, value: Option<BasicValueEnum<'ctx>>) -> Result<()> {
        if let (Some((slot, _)), Some(value)) = (self.vars[var.0 as usize], value) {
            self.builder.build_store(slot, value).map_err(err)?;
        }
        Ok(())
    }

    /// The address `offset` bytes into `base`. WebAssembly has the offset in
    /// the load or store itself, which LLVM uses only when it is told that
    /// the sum stays inside the object: else it adds, 17,000 times in a page
    /// of `Ui` (D413).
    fn at(&self, base: PointerValue<'ctx>, offset: u64) -> Result<PointerValue<'ctx>> {
        let i8 = self.gen.context.i8_type();
        let offset = [self.i64(offset)];
        // SAFETY: an offset into an object of the runtime's layout.
        let at = unsafe {
            if self.browser() {
                self.builder.build_in_bounds_gep(i8, base, &offset, "")
            } else {
                self.builder.build_gep(i8, base, &offset, "")
            }
        };
        at.map_err(err)
    }

    /// The address of the coverage counters (T164).
    fn cover_counters(&self) -> PointerValue<'ctx> {
        let cover = self.gen.cover.expect("a program with `cover` counters");
        cover.as_pointer_value()
    }

    /// Marks coverage counter `index` (T164): an atomic add of 1, or a
    /// store of 1 when it is 0, so that tasks on other threads running the
    /// same code do not write its cache line again and again. Both are
    /// `monotonic`: the runtime reads the counters once every task is done.
    fn cover(&mut self, index: u32) -> Result<()> {
        let counting = self.program.cover.is_some_and(|c| c.counting);
        let i32 = self.gen.context.i32_type();
        let at = self.at(self.cover_counters(), 4 * u64::from(index))?;
        let one = i32.const_int(1, false);
        if counting {
            self.builder
                .build_atomicrmw(AtomicRMWBinOp::Add, at, one, AtomicOrdering::Monotonic)
                .map_err(err)?;
            return Ok(());
        }
        let now = self.builder.build_load(i32, at, "").map_err(err)?;
        if let Some(load) = now.as_instruction_value() {
            load.set_alignment(4).map_err(|e| e.to_string())?;
            load.set_atomic_ordering(AtomicOrdering::Monotonic)
                .map_err(|e| e.to_string())?;
        }
        let unset = self
            .builder
            .build_int_compare(IntPredicate::EQ, now.into_int_value(), i32.const_zero(), "")
            .map_err(err)?;
        let (set, next) = (self.block_named("cover"), self.block_named("covered"));
        self.builder
            .build_conditional_branch(unset, set, next)
            .map_err(err)?;
        self.builder.position_at_end(set);
        let store = self.builder.build_store(at, one).map_err(err)?;
        store.set_alignment(4).map_err(|e| e.to_string())?;
        store
            .set_atomic_ordering(AtomicOrdering::Monotonic)
            .map_err(|e| e.to_string())?;
        self.builder.build_unconditional_branch(next).map_err(err)?;
        self.builder.position_at_end(next);
        Ok(())
    }

    fn load(
        &self,
        ty: BasicTypeEnum<'ctx>,
        base: PointerValue<'ctx>,
        offset: u64,
    ) -> Result<BasicValueEnum<'ctx>> {
        let at = self.at(base, offset)?;
        self.load_at(ty, at)
    }

    /// Loads a value of an object or an array from `at`, which is aligned
    /// to 8 bytes even for a 128-bit integer: an object's fields start 24
    /// bytes after its start. LLVM takes 16 for one that says nothing, and
    /// then loads it on x86-64 with instructions that crash (`movaps`).
    fn load_at(
        &self,
        ty: BasicTypeEnum<'ctx>,
        at: PointerValue<'ctx>,
    ) -> Result<BasicValueEnum<'ctx>> {
        let loaded = self.builder.build_load(ty, at, "").map_err(err)?;
        if is_128_bits(ty) {
            let load = loaded
                .as_instruction_value()
                .expect("a load is an instruction");
            load.set_alignment(8).map_err(|e| e.to_string())?;
        }
        Ok(loaded)
    }

    /// Stores `value` in an object or an array, aligned as for `load_at`.
    fn store_at(&self, at: PointerValue<'ctx>, value: BasicValueEnum<'ctx>) -> Result<()> {
        let store = self.builder.build_store(at, value).map_err(err)?;
        if is_128_bits(value.get_type()) {
            store.set_alignment(8).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Says of the integer `loaded` just now that it is from 0 to below
    /// `end` (`!range`, T198).
    fn in_range(&self, loaded: BasicValueEnum<'ctx>, end: IntValue<'ctx>) -> Result<()> {
        let c = self.gen.context;
        let zero = end.get_type().const_zero();
        let range = c.metadata_node(&[zero.into(), end.into()]);
        let load = loaded
            .as_instruction_value()
            .expect("a load is an instruction");
        load.set_metadata(range, c.get_kind_id("range"))
            .map_err(|e| e.to_string())
    }

    fn store(
        &self,
        value: BasicValueEnum<'ctx>,
        base: PointerValue<'ctx>,
        offset: u64,
    ) -> Result<()> {
        let at = self.at(base, offset)?;
        self.store_at(at, value)
    }

    /// The header of the running task, at the end of its region, which
    /// is aligned to `STACK_ALIGN` (T63): back from the region's last byte,
    /// so a load of a field takes one instruction.
    fn header(&self) -> Result<PointerValue<'ctx>> {
        let address = self.frame_address()?;
        let last = self
            .builder
            .build_or(address, self.i64(task::STACK_ALIGN as u64 - 1), "")
            .map_err(err)?;
        let last = self
            .builder
            .build_int_to_ptr(last, self.gen.ptr(), "")
            .map_err(err)?;
        let back = self.i64(task::header_field(0) as i64 as u64);
        // SAFETY: the header lies inside the region, below its last byte.
        unsafe {
            self.builder
                .build_gep(self.gen.context.i8_type(), last, &[back], "header")
                .map_err(err)
        }
    }

    fn frame_address(&self) -> Result<IntValue<'ctx>> {
        let intrinsic = Intrinsic::find("llvm.frameaddress").expect("llvm.frameaddress");
        let f = intrinsic
            .get_declaration(&self.gen.module, &[self.gen.ptr().into()])
            .expect("its declaration");
        let zero = self.gen.context.i32_type().const_zero();
        let call = self
            .builder
            .build_call(f, &[zero.into()], "")
            .map_err(err)?;
        let fp = basic(call.try_as_basic_value()).expect("an address");
        self.builder
            .build_ptr_to_int(fp.into_pointer_value(), self.gen.i64(), "")
            .map_err(err)
    }

    /// A call to the runtime, with the types of `args` and `ret`.
    fn call_runtime(
        &mut self,
        symbol: &'static str,
        args: &[(BasicValueEnum<'ctx>, Ty)],
        ret: Ty,
    ) -> Result<Option<BasicValueEnum<'ctx>>> {
        let tys: Vec<Ty> = args.iter().map(|(_, t)| *t).collect();
        let f = self.gen.runtime(symbol, &tys, ret);
        let values: Vec<BasicMetadataValueEnum> = args.iter().map(|(v, _)| (*v).into()).collect();
        let call = self.builder.build_call(f, &values, "").map_err(err)?;
        call.set_call_convention(f.get_call_conventions());
        Ok(basic(call.try_as_basic_value()))
    }

    /// Whether the program counts nothing (`HEX_STATS`), so compiled code
    /// may change a count itself: the runtime's flag, read each time. In a
    /// browser nothing ever counts.
    fn quiet(&mut self) -> Result<IntValue<'ctx>> {
        if self.browser() {
            return Ok(self.gen.context.bool_type().const_int(1, false));
        }
        let flag = self.gen.stats_flag().as_pointer_value();
        let i8 = self.gen.context.i8_type();
        let on = self
            .builder
            .build_load(i8, flag, "")
            .map_err(err)?
            .into_int_value();
        self.builder
            .build_int_compare(IntPredicate::EQ, on, i8.const_zero(), "")
            .map_err(err)
    }

    /// Whether `object` is no object but a short string, held in the
    /// value itself (D131): its lowest bit is set, which no address of an
    /// object has. Such a value is not counted.
    fn is_inline(&mut self, object: PointerValue<'ctx>) -> Result<IntValue<'ctx>> {
        let i64 = self.gen.i64();
        let word = self
            .builder
            .build_ptr_to_int(object, i64, "")
            .map_err(err)?;
        let bit = self.builder.build_and(word, self.i64(1), "").map_err(err)?;
        self.builder
            .build_int_compare(IntPredicate::NE, bit, self.i64(0), "")
            .map_err(err)
    }

    /// Adds a reference to `object`, as `hex_inc` does. The usual case is
    /// written here, because LLVM cannot inline the runtime (T196): an
    /// object that is neither shared nor static has its count read, and
    /// written one higher. A static object is left alone; a shared one,
    /// and any while `HEX_STATS` counts, goes to the runtime. In a browser
    /// all of it does: here it is 50 bytes, thousands of times, which was
    /// a third of a program.
    fn inc(&mut self, object: PointerValue<'ctx>) -> Result<()> {
        if self.browser() {
            self.call_runtime("hex_inc", &[(object.into(), Ty::Obj)], Ty::Unit)?;
            return Ok(());
        }
        let (some, plain, other, runtime, done) = (
            self.block_named("inc.some"),
            self.block_named("inc"),
            self.block_named("inc.other"),
            self.block_named("inc.runtime"),
            self.block_named("inc.done"),
        );
        let inline = self.is_inline(object)?;
        self.builder
            .build_conditional_branch(inline, done, some)
            .map_err(err)?;
        self.builder.position_at_end(some);
        let i64 = self.gen.i64();
        let count = self.load(i64.into(), object, 0)?.into_int_value();
        // A shared count has `SHARED` set, and the static count is the
        // largest there is: both are at least `SHARED`.
        let own = self
            .builder
            .build_int_compare(IntPredicate::ULT, count, self.i64(SHARED), "")
            .map_err(err)?;
        let quiet = self.quiet()?;
        let here = self.builder.build_and(own, quiet, "").map_err(err)?;
        self.builder
            .build_conditional_branch(here, plain, other)
            .map_err(err)?;
        self.builder.position_at_end(plain);
        let more = self
            .builder
            .build_int_add(count, self.i64(1), "")
            .map_err(err)?;
        self.store(more.into(), object, 0)?;
        self.builder.build_unconditional_branch(done).map_err(err)?;
        self.builder.position_at_end(other);
        let fixed = self
            .builder
            .build_int_compare(IntPredicate::EQ, count, self.i64(STATIC_RC), "")
            .map_err(err)?;
        self.builder
            .build_conditional_branch(fixed, done, runtime)
            .map_err(err)?;
        self.builder.position_at_end(runtime);
        self.call_runtime("hex_inc", &[(object.into(), Ty::Obj)], Ty::Unit)?;
        self.builder.build_unconditional_branch(done).map_err(err)?;
        self.builder.position_at_end(done);
        Ok(())
    }

    /// Removes a reference to `object`, as `hex_dec` does. Written here
    /// (T196): a short string is skipped, and an object that is neither shared nor
    /// static, and has another reference left, has its count written one
    /// lower. A static object is left alone. The last reference, a shared
    /// object, and any while `HEX_STATS` counts, go to the runtime, and in
    /// a browser every one, as in [`Self::inc`].
    fn dec(&mut self, object: PointerValue<'ctx>) -> Result<()> {
        if self.browser() {
            self.call_runtime("hex_dec", &[(object.into(), Ty::Obj)], Ty::Unit)?;
            return Ok(());
        }
        let (some, plain, other, runtime, done) = (
            self.block_named("dec"),
            self.block_named("dec.plain"),
            self.block_named("dec.other"),
            self.block_named("dec.runtime"),
            self.block_named("dec.done"),
        );
        // The one test: no variable or slot holds null, as a slot whose
        // object is taken out holds an empty short string (R6, D131).
        let inline = self.is_inline(object)?;
        self.builder
            .build_conditional_branch(inline, done, some)
            .map_err(err)?;
        self.builder.position_at_end(some);
        let i64 = self.gen.i64();
        let count = self.load(i64.into(), object, 0)?.into_int_value();
        // From 2 up to `SHARED`: one comparison, of the count less 2.
        let less = self
            .builder
            .build_int_sub(count, self.i64(2), "")
            .map_err(err)?;
        let own = self
            .builder
            .build_int_compare(IntPredicate::ULT, less, self.i64(SHARED - 2), "")
            .map_err(err)?;
        let quiet = self.quiet()?;
        let here = self.builder.build_and(own, quiet, "").map_err(err)?;
        self.builder
            .build_conditional_branch(here, plain, other)
            .map_err(err)?;
        self.builder.position_at_end(plain);
        let fewer = self
            .builder
            .build_int_sub(count, self.i64(1), "")
            .map_err(err)?;
        self.store(fewer.into(), object, 0)?;
        self.builder.build_unconditional_branch(done).map_err(err)?;
        self.builder.position_at_end(other);
        let fixed = self
            .builder
            .build_int_compare(IntPredicate::EQ, count, self.i64(STATIC_RC), "")
            .map_err(err)?;
        self.builder
            .build_conditional_branch(fixed, done, runtime)
            .map_err(err)?;
        self.builder.position_at_end(runtime);
        self.call_runtime("hex_dec", &[(object.into(), Ty::Obj)], Ty::Unit)?;
        self.builder.build_unconditional_branch(done).map_err(err)?;
        self.builder.position_at_end(done);
        Ok(())
    }

    fn trap(&mut self) -> Result<()> {
        let intrinsic = Intrinsic::find("llvm.trap").expect("llvm.trap");
        let f = intrinsic
            .get_declaration(&self.gen.module, &[])
            .expect("its declaration");
        self.builder.build_call(f, &[], "").map_err(err)?;
        self.builder.build_unreachable().map_err(err)?;
        Ok(())
    }

    /// Whether the program runs in a browser, on its one thread and one
    /// stack: a panic there stops the program at once (D390), no task has
    /// an arena, and none is preempted.
    fn browser(&self) -> bool {
        self.gen.arch == Arch::Wasm32
    }

    /// After a panic is recorded: releases `held` and unwinds through the
    /// system's unwinder (D68), which never returns. In a browser the
    /// runtime has stopped the program already.
    fn unwind(&mut self, held: &[VarId]) -> Result<()> {
        if self.browser() {
            self.builder.build_unreachable().map_err(err)?;
            return Ok(());
        }
        self.release(held)?;
        let f = self.gen.runtime("hex_raise", &[], Ty::Unit);
        // A plain call: this function released what it holds already.
        let call = self.builder.build_call(f, &[], "").map_err(err)?;
        call.set_tail_call_kind(LLVMTailCallKind::LLVMTailCallKindNoTail);
        self.builder.build_unreachable().map_err(err)?;
        Ok(())
    }

    fn release(&mut self, held: &[VarId]) -> Result<()> {
        for var in held {
            if let Some(object) = self.get(*var)? {
                self.dec(object.into_pointer_value())?;
            }
        }
        Ok(())
    }

    /// `args` as [`Gen::taken`] has their types on x86-64.
    fn in_halves(&self, args: &[BasicValueEnum<'ctx>]) -> Result<Vec<BasicValueEnum<'ctx>>> {
        let half = self.gen.i64();
        let mut all = Vec::with_capacity(args.len());
        for arg in args {
            if !is_128_bits(arg.get_type()) {
                all.push(*arg);
                continue;
            }
            let whole = arg.into_int_value();
            let by = whole.get_type().const_int(64, false);
            let high = (self.builder)
                .build_right_shift(whole, by, false, "")
                .map_err(err)?;
            for part in [whole, high] {
                let part = self.builder.build_int_truncate(part, half, "");
                all.push(part.map_err(err)?.into());
            }
        }
        Ok(all)
    }

    /// A call to Hex code that may panic, and its `result`: while the
    /// statement holds objects, an `invoke` whose landing pad releases them
    /// and resumes the unwind (D68); else, and always in a browser, a plain
    /// call. Hex callees take `tailcc`.
    fn call_hex(
        &mut self,
        callee: Callee<'ctx>,
        args: &[BasicValueEnum<'ctx>],
        result: Option<BasicTypeEnum<'ctx>>,
    ) -> Result<Option<BasicValueEnum<'ctx>>> {
        if !self.gen.in_memory(result) {
            let call = self.emit_call(callee, args)?;
            return Ok(basic(call.try_as_basic_value()));
        }
        let result = result.expect("a result");
        let place = self.at_start(result, "place")?;
        let mut all = vec![place.into()];
        all.extend(args);
        self.emit_call(callee, &all)?;
        Ok(Some(
            self.builder.build_load(result, place, "").map_err(err)?,
        ))
    }

    /// The same as the last thing the function does: a call that never
    /// grows the stack (§5). Nothing is held, so it is never an `invoke`.
    fn tail_call(&mut self, callee: Callee<'ctx>, args: &[BasicValueEnum<'ctx>]) -> Result<()> {
        // What it gives goes where this function's caller wants it.
        let mut all: Vec<BasicValueEnum> = self.place.into_iter().map(Into::into).collect();
        all.extend(args);
        self.held.clear();
        let call = self.emit_call(callee, &all)?;
        call.set_tail_call_kind(LLVMTailCallKind::LLVMTailCallKindMustTail);
        match basic(call.try_as_basic_value()) {
            Some(result) => self.builder.build_return(Some(&result)),
            None => self.builder.build_return(None),
        }
        .map_err(err)?;
        self.done = true;
        Ok(())
    }

    /// The last statement of a function that gives `value`.
    fn give(&mut self, value: Option<BasicValueEnum<'ctx>>) -> Result<()> {
        match (self.place, value) {
            (Some(place), Some(value)) => {
                self.builder.build_store(place, value).map_err(err)?;
                self.builder.build_return(None)
            }
            (_, Some(value)) => self.builder.build_return(Some(&value)),
            (_, None) => self.builder.build_return(None),
        }
        .map_err(err)?;
        self.done = true;
        Ok(())
    }

    /// Memory for a `ty` in the frame, given at the function's start, so
    /// that a loop uses it again.
    fn at_start(&self, ty: BasicTypeEnum<'ctx>, name: &str) -> Result<PointerValue<'ctx>> {
        let entry = self.value.get_first_basic_block().expect("an entry block");
        let at_start = self.gen.context.create_builder();
        match entry.get_first_instruction() {
            Some(first) => at_start.position_before(&first),
            None => at_start.position_at_end(entry),
        }
        at_start.build_alloca(ty, name).map_err(err)
    }

    fn emit_call(
        &mut self,
        callee: Callee<'ctx>,
        args: &[BasicValueEnum<'ctx>],
    ) -> Result<CallSiteValue<'ctx>> {
        // What only makes room is not set ([`crate::room`]).
        let takes = match &callee {
            Callee::Direct(f) => f.get_type().count_param_types(),
            Callee::Indirect(t, _) => t.count_param_types(),
        };
        let mut args = match self.gen.arch {
            Arch::X86_64 => self.in_halves(args)?,
            _ => args.to_vec(),
        };
        args.resize(takes as usize, self.gen.i64().get_undef().into());
        let args = &args[..];
        if self.held.is_empty() || self.browser() {
            let args: Vec<BasicMetadataValueEnum> = args.iter().map(|v| (*v).into()).collect();
            let call = match callee {
                Callee::Direct(f) => self.builder.build_call(f, &args, ""),
                Callee::Indirect(t, code) => self.builder.build_indirect_call(t, code, &args, ""),
            }
            .map_err(err)?;
            call.set_call_convention(TAILCC);
            return Ok(call);
        }
        let (normal, pad) = (self.block_named("normal"), self.block_named("pad"));
        let call = match callee {
            Callee::Direct(f) => self.builder.build_invoke(f, args, normal, pad, ""),
            Callee::Indirect(t, code) => self
                .builder
                .build_indirect_invoke(t, code, args, normal, pad, ""),
        }
        .map_err(err)?;
        call.set_call_convention(TAILCC);
        let personality = self.gen.personality();
        self.value.set_personality_function(personality);
        self.builder.position_at_end(pad);
        let c = self.gen.context;
        let exception = c.struct_type(&[self.gen.ptr().into(), c.i32_type().into()], false);
        let caught = self
            .builder
            .build_landing_pad(exception, personality, &[], true, "")
            .map_err(err)?;
        let held = self.held.clone();
        self.release(&held)?;
        self.builder.build_resume(caught).map_err(err)?;
        self.builder.position_at_end(normal);
        Ok(call)
    }

    /// Goes on in `then` when `cond` (an `i1`) holds, else in a new block.
    fn branch_out(
        &mut self,
        cond: IntValue<'ctx>,
        name: &str,
    ) -> Result<(BasicBlock<'ctx>, BasicBlock<'ctx>)> {
        let (out, next) = (self.block_named(name), self.block_named("next"));
        self.builder
            .build_conditional_branch(cond, out, next)
            .map_err(err)?;
        Ok((out, next))
    }

    /// At the start of a function: panics with `stack overflow` when less
    /// than `RED_ZONE` bytes of the task's stack are left (D46). The
    /// browser checks its own stack.
    fn stack_check(&mut self) -> Result<()> {
        if self.browser() {
            return Ok(());
        }
        let address = self.frame_address()?;
        let offset = self
            .builder
            .build_and(address, self.i64(task::STACK_ALIGN as u64 - 1), "")
            .map_err(err)?;
        let low = self
            .builder
            .build_int_compare(
                IntPredicate::ULT,
                offset,
                self.i64(task::STACK_CHECK as u64),
                "",
            )
            .map_err(err)?;
        let (overflow, next) = self.branch_out(low, "overflow")?;
        self.builder.position_at_end(overflow);
        self.call_runtime("hex_stack_overflow", &[], Ty::Unit)?;
        let held = self.function.entry_cleanup.clone();
        self.unwind(&held)?;
        self.builder.position_at_end(next);
        Ok(())
    }

    /// At the start of a function and of every loop round: counts down the
    /// task's budget, and lets other tasks run when it is spent (D30). A
    /// task cancelled meanwhile releases `held` and unwinds (T69). It
    /// counts one, or the `rounds` of the chunk a `for` loop is about to
    /// run (T197). A browser has no other task to let run.
    fn budget_check(&mut self, held: &[VarId], rounds: Option<IntValue<'ctx>>) -> Result<()> {
        if self.browser() {
            return Ok(());
        }
        let header = self.header()?;
        let i64 = self.gen.i64();
        let budget = self
            .builder
            .build_load(i64, header, "budget")
            .map_err(err)?
            .into_int_value();
        let left = self
            .builder
            .build_int_sub(budget, rounds.unwrap_or(self.i64(1)), "")
            .map_err(err)?;
        self.builder.build_store(header, left).map_err(err)?;
        let spent = self
            .builder
            .build_int_compare(IntPredicate::SLT, left, i64.const_zero(), "")
            .map_err(err)?;
        let (preempt, next) = self.branch_out(spent, "preempt")?;
        self.builder.position_at_end(preempt);
        let cancelled = self
            .call_runtime("hex_preempt", &[], Ty::Bool)?
            .expect("a bool")
            .into_int_value();
        let cancelled = self.truth(cancelled)?;
        let stop = self.block_named("stop");
        self.builder
            .build_conditional_branch(cancelled, stop, next)
            .map_err(err)?;
        self.builder.position_at_end(stop);
        self.unwind(held)?;
        self.builder.position_at_end(next);
        Ok(())
    }

    /// An `i8` `bool` as an `i1`.
    fn truth(&self, value: IntValue<'ctx>) -> Result<IntValue<'ctx>> {
        let zero = value.get_type().const_zero();
        self.builder
            .build_int_compare(IntPredicate::NE, value, zero, "")
            .map_err(err)
    }

    /// An `i1` as an `i8` `bool`.
    fn boolean(&self, value: IntValue<'ctx>) -> Result<BasicValueEnum<'ctx>> {
        Ok(self
            .builder
            .build_int_z_extend(value, self.gen.context.i8_type(), "")
            .map_err(err)?
            .into())
    }

    /// The bits of `value` as a `to`, into or out of the register that
    /// carries it ([`Gen::carried`]).
    fn carry(
        &self,
        value: BasicValueEnum<'ctx>,
        to: BasicTypeEnum<'ctx>,
    ) -> Result<BasicValueEnum<'ctx>> {
        if value.get_type() == to {
            return Ok(value);
        }
        let (b, i64) = (&self.builder, self.gen.i64());
        let bits = match value {
            BasicValueEnum::PointerValue(p) => b.build_ptr_to_int(p, i64, "").map_err(err)?.into(),
            BasicValueEnum::IntValue(n) if n.get_type().get_bit_width() < 64 => {
                b.build_int_z_extend(n, i64, "").map_err(err)?.into()
            }
            other => other,
        };
        let cast = |t: BasicTypeEnum<'ctx>| b.build_bit_cast(bits, t, "").map_err(err);
        Ok(match to {
            BasicTypeEnum::PointerType(t) => b
                .build_int_to_ptr(cast(i64.into())?.into_int_value(), t, "")
                .map_err(err)?
                .into(),
            BasicTypeEnum::IntType(t) if t.get_bit_width() < 64 => b
                .build_int_truncate(cast(i64.into())?.into_int_value(), t, "")
                .map_err(err)?
                .into(),
            _ => cast(to)?,
        })
    }

    fn block(&mut self, stmts: &[Stmt]) -> Result<()> {
        let mut index = 0;
        while index < stmts.len() && !self.done {
            // `let r = call f(..); return r` between Hex functions is a
            // tail call, which never grows the stack (§5).
            if let (Stmt::Let(r, value), Some(_)) =
                (&stmts[index], crate::ir::tail_return(stmts, index))
            {
                if self.function.conv == Conv::Hex && self.pending.is_none() {
                    match value {
                        Value::Call(callee, args) | Value::Borrow(callee, args)
                            if self.program.functions[callee.0 as usize].conv == Conv::Hex =>
                        {
                            let f = self.gen.function(self.program, self.units, *callee);
                            let args = self.values(args)?;
                            return self.tail_call(Callee::Direct(f), &args);
                        }
                        Value::CallClosure(closure, args) => {
                            let ty = self.function.vars[r.0 as usize];
                            let (code, args, _) = self.closure(*closure, args, ty)?;
                            return self.tail_call(code, &args);
                        }
                        _ => {}
                    }
                }
            }
            self.stmt(&stmts[index])?;
            index += 1;
        }
        Ok(())
    }

    /// The values of `vars`, without those that have none.
    fn values(&self, vars: &[VarId]) -> Result<Vec<BasicValueEnum<'ctx>>> {
        let mut values = Vec::new();
        for var in vars {
            values.extend(self.get(*var)?);
        }
        Ok(values)
    }

    /// A call to the IR function `callee` with `args`, in its convention,
    /// and what it gives.
    fn direct_call(
        &mut self,
        callee: crate::ir::FuncId,
        args: &[VarId],
    ) -> Result<Option<BasicValueEnum<'ctx>>> {
        let f = self.gen.function(self.program, self.units, callee);
        let values = self.values(args)?;
        let callee = &self.program.functions[callee.0 as usize];
        if callee.conv == Conv::Hex {
            let result = self.gen.result(callee.ret, &callee.parts);
            return self.call_hex(Callee::Direct(f), &values, result);
        }
        // The others, such as `hex_release_globals`, never panic.
        let values: Vec<BasicMetadataValueEnum> = values.iter().map(|v| (*v).into()).collect();
        let call = self.builder.build_call(f, &values, "").map_err(err)?;
        Ok(basic(call.try_as_basic_value()))
    }

    /// What a call to the closure in `closure` with `args`, giving a `ret`,
    /// calls, with what, and what it gives: its code's address is its first
    /// field, and it takes the closure first.
    #[allow(clippy::type_complexity)]
    fn closure(
        &mut self,
        closure: VarId,
        args: &[VarId],
        ret: Ty,
    ) -> Result<(
        Callee<'ctx>,
        Vec<BasicValueEnum<'ctx>>,
        Option<BasicTypeEnum<'ctx>>,
    )> {
        let mut params = vec![Ty::Obj];
        params.extend(args.iter().map(|a| self.function.vars[a.0 as usize]));
        if let Some(room) = &self.units.room {
            let taken = places(params.iter().copied());
            fill(&mut params, room.for_value(taken));
        }
        let result = self.gen.result(ret, &[]);
        let fn_type = self.gen.hex_type(&self.gen.taken(&params), result);
        let closure = self.get_ptr(closure)?;
        let code = self
            .load(self.gen.ptr().into(), closure, FIELDS_OFFSET)?
            .into_pointer_value();
        let mut values: Vec<BasicValueEnum> = vec![closure.into()];
        values.extend(self.values(args)?);
        Ok((Callee::Indirect(fn_type, code), values, result))
    }

    /// The address of element `index` of `array`, stored as `ty`.
    fn element(&mut self, array: VarId, index: VarId, ty: Ty) -> Result<PointerValue<'ctx>> {
        let array = self.get_ptr(array)?;
        let index = self.get_int(index)?;
        let data = self
            .load(self.gen.ptr().into(), array, ARRAY_DATA)?
            .into_pointer_value();
        // The index is in bounds, so nothing here wraps (T198).
        let offset = self
            .builder
            .build_int_nuw_mul(
                index,
                self.i64(u64::from(element_size(ty, self.program.width))),
                "",
            )
            .map_err(err)?;
        if let Some(mul) = offset.as_instruction() {
            mul.set_no_signed_wrap_flag(true)
                .map_err(|e| e.to_string())?;
        }
        let i8 = self.gen.context.i8_type();
        // SAFETY: an element of the array, in bounds.
        unsafe {
            self.builder
                .build_in_bounds_gep(i8, data, &[offset], "")
                .map_err(err)
        }
    }

    /// A new object of `size` bytes with `drop`: on the heap, straight
    /// away, while the task has no arena; else through `hex_alloc_fields`
    /// (T87). Its bytes after the header are not zeroed: the caller writes
    /// them all (T452).
    fn allocate(
        &mut self,
        size: IntValue<'ctx>,
        drop: PointerValue<'ctx>,
    ) -> Result<PointerValue<'ctx>> {
        let u64_ = Ty::Int {
            bits: 64,
            signed: false,
        };
        let args = [(size.into(), u64_), (drop.into(), Ty::Obj)];
        if self.browser() {
            let object = self.call_runtime("hex_alloc_heap_fields", &args, Ty::Obj)?;
            return Ok(object.expect("an object").into_pointer_value());
        }
        let header = self.header()?;
        let tag = self
            .load(self.gen.i64().into(), header, task::ARENA_TAG as u64)?
            .into_int_value();
        let none = self
            .builder
            .build_int_compare(IntPredicate::EQ, tag, self.i64(0), "")
            .map_err(err)?;
        let (heap, arena, join) = (
            self.block_named("heap"),
            self.block_named("arena"),
            self.block_named("allocated"),
        );
        self.builder
            .build_conditional_branch(none, heap, arena)
            .map_err(err)?;
        let mut incoming = Vec::new();
        for (block, symbol) in [(heap, "hex_alloc_heap_fields"), (arena, "hex_alloc_fields")] {
            self.builder.position_at_end(block);
            let object = self
                .call_runtime(symbol, &args, Ty::Obj)?
                .expect("an object");
            self.builder.build_unconditional_branch(join).map_err(err)?;
            incoming.push((object, self.builder.get_insert_block().expect("a block")));
        }
        self.builder.position_at_end(join);
        let phi = self
            .builder
            .build_phi(self.gen.ptr(), "object")
            .map_err(err)?;
        for (value, block) in &incoming {
            phi.add_incoming(&[(value as &dyn BasicValue, *block)]);
        }
        Ok(phi.as_basic_value().into_pointer_value())
    }

    fn stmt(&mut self, stmt: &Stmt) -> Result<()> {
        if let Stmt::OnPanic(vars) = stmt {
            self.pending = Some(vars.clone());
            return Ok(());
        }
        self.held = self.pending.take().unwrap_or_default();
        match stmt {
            Stmt::OnPanic(_) => unreachable!("handled above"),
            Stmt::Let(var, value) => {
                let ty = self.function.vars[var.0 as usize];
                let result = self.value(value, ty)?;
                self.set(*var, result)?;
                if !self.last_parts.is_empty() {
                    let parts = std::mem::take(&mut self.last_parts);
                    self.parts.insert(*var, parts);
                }
            }
            Stmt::Assign(var, value) => {
                let value = self.get(*value)?;
                self.set(*var, value)?;
            }
            Stmt::Inc(var) => {
                let object = self.get_ptr(*var)?;
                self.inc(object)?;
            }
            Stmt::Dec(var) => {
                let object = self.get_ptr(*var)?;
                self.dec(object)?;
            }
            Stmt::Shape(..) => {}
            Stmt::Cover(index) => self.cover(*index)?,
            Stmt::Free(var) => {
                let object = self.get_ptr(*var)?;
                self.call_runtime("hex_free", &[(object.into(), Ty::Obj)], Ty::Unit)?;
            }
            Stmt::DecField(var, index) => {
                let object = self.get_ptr(*var)?;
                let field = self.load(
                    self.gen.ptr().into(),
                    object,
                    FIELDS_OFFSET + 8 * u64::from(*index),
                )?;
                self.dec(field.into_pointer_value())?;
            }
            Stmt::Store(object, index, value) => {
                let object = self.get_ptr(*object)?;
                if let Some(value) = self.get(*value)? {
                    self.store(value, object, FIELDS_OFFSET + 8 * u64::from(*index))?;
                }
            }
            Stmt::DecElement(array, index) => {
                let at = self.element(*array, *index, Ty::Obj)?;
                let element = self
                    .builder
                    .build_load(self.gen.ptr(), at, "")
                    .map_err(err)?;
                self.dec(element.into_pointer_value())?;
            }
            Stmt::StoreElement(array, index, value) => {
                let ty = self.function.vars[value.0 as usize];
                if let Some(value) = self.get(*value)? {
                    let at = self.element(*array, *index, ty)?;
                    self.store_at(at, value)?;
                }
            }
            Stmt::SetGlobal(g, var) => {
                if let (Some(at), Some(value)) = (self.global(*g), self.get(*var)?) {
                    self.builder.build_store(at, value).map_err(err)?;
                }
            }
            Stmt::Return(var) if !self.function.parts.is_empty() => {
                // The first value and the parts, as one struct (D309).
                let mut values: Vec<BasicValueEnum> = self.get(*var)?.into_iter().collect();
                values.append(&mut self.results);
                let types: Vec<BasicTypeEnum> = values.iter().map(|v| v.get_type()).collect();
                let types = self.gen.carried(&types);
                let mut aggregate = self.gen.context.struct_type(&types, false).get_undef();
                for (i, value) in values.into_iter().enumerate() {
                    let value = self.carry(value, types[i])?;
                    aggregate = self
                        .builder
                        .build_insert_value(aggregate, value, i as u32, "")
                        .map_err(err)?
                        .into_struct_value();
                }
                self.give(Some(aggregate.into()))?;
            }
            Stmt::Return(var) => {
                let value = self.get(*var)?;
                self.give(value)?;
            }
            Stmt::Results(vars) => {
                let mut values = Vec::new();
                for v in vars {
                    values.extend(self.get(*v)?);
                }
                self.results = values;
            }
            Stmt::Panic(message, at) => {
                let at = self.program.locations[at.0 as usize].clone();
                let message = self.get_ptr(*message)?;
                let file = self.gen.bytes(&at.file);
                let (u64_, i32_) = (
                    Ty::Int {
                        bits: 64,
                        signed: false,
                    },
                    Ty::Int {
                        bits: 32,
                        signed: true,
                    },
                );
                let i32t = self.gen.context.i32_type();
                self.call_runtime(
                    "hex_panic_string",
                    &[
                        (message.into(), Ty::Obj),
                        (file.into(), Ty::Obj),
                        (self.i64(at.file.len() as u64).into(), u64_),
                        (i32t.const_int(u64::from(at.line), false).into(), i32_),
                        (i32t.const_int(u64::from(at.col), false).into(), i32_),
                    ],
                    Ty::Unit,
                )?;
                let held = self.held.clone();
                self.unwind(&held)?;
                self.done = true;
            }
            Stmt::If { cond, then, else_ } => {
                let cond = self.get_int(*cond)?;
                let cond = self.truth(cond)?;
                let (then_block, else_block) = (self.block_named("then"), self.block_named("else"));
                self.builder
                    .build_conditional_branch(cond, then_block, else_block)
                    .map_err(err)?;
                let mut merge = None;
                for (block, stmts) in [(then_block, then), (else_block, else_)] {
                    self.builder.position_at_end(block);
                    self.done = false;
                    self.block(stmts)?;
                    if !self.done {
                        let target = *merge.get_or_insert_with(|| self.block_named("merge"));
                        self.builder
                            .build_unconditional_branch(target)
                            .map_err(err)?;
                    }
                }
                match merge {
                    Some(merge) => {
                        self.builder.position_at_end(merge);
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
                let (head, next, exit) = (
                    self.block_named("loop"),
                    self.block_named("step"),
                    self.block_named("exit"),
                );
                self.builder.build_unconditional_branch(head).map_err(err)?;
                self.builder.position_at_end(head);
                if self.function.conv == Conv::Hex && *charge != Charge::Free {
                    let rounds = match charge {
                        Charge::Rounds(n) => Some(self.get_int(*n)?),
                        _ => None,
                    };
                    self.budget_check(held, rounds)?;
                }
                self.loops.push((exit, next));
                self.done = false;
                self.block(body)?;
                if !self.done {
                    self.builder.build_unconditional_branch(next).map_err(err)?;
                }
                self.builder.position_at_end(next);
                self.done = false;
                self.block(step)?;
                if !self.done {
                    self.builder.build_unconditional_branch(head).map_err(err)?;
                }
                self.loops.pop();
                self.builder.position_at_end(exit);
                self.done = false;
            }
            Stmt::Block { label, body } => {
                let after = self.block_named("after");
                self.exits.push((*label, after));
                self.block(body)?;
                if !self.done {
                    self.builder
                        .build_unconditional_branch(after)
                        .map_err(err)?;
                }
                self.exits.pop();
                self.builder.position_at_end(after);
                self.done = false;
            }
            Stmt::Exit(label) => {
                let (_, target) = *self
                    .exits
                    .iter()
                    .rev()
                    .find(|(l, _)| l == label)
                    .expect("inside the block");
                self.builder
                    .build_unconditional_branch(target)
                    .map_err(err)?;
                self.done = true;
            }
            Stmt::Unreachable => {
                self.trap()?;
                self.done = true;
            }
            Stmt::Unwind => {
                let held = self.held.clone();
                self.unwind(&held)?;
                self.done = true;
            }
            Stmt::Break | Stmt::Continue => {
                let (exit, next) = *self.loops.last().expect("in a loop");
                let target = if matches!(stmt, Stmt::Break) {
                    exit
                } else {
                    next
                };
                self.builder
                    .build_unconditional_branch(target)
                    .map_err(err)?;
                self.done = true;
            }
        }
        Ok(())
    }

    /// The address of the top-level value `g`, or `None` for a `unit`.
    fn global(&self, g: GlobalId) -> Option<PointerValue<'ctx>> {
        self.gen.globals[g.0 as usize].map(|g| g.as_pointer_value())
    }

    /// Panics with `message` at `at` when `condition` (an `i1`) holds,
    /// releasing what the statement holds.
    fn panic_if(&mut self, condition: IntValue<'ctx>, message: &str, at: &Location) -> Result<()> {
        let (panic, next) = self.branch_out(condition, "panic")?;
        self.builder.position_at_end(panic);
        let u64_ = Ty::Int {
            bits: 64,
            signed: false,
        };
        let i32_ = Ty::Int {
            bits: 32,
            signed: true,
        };
        let mut args = Vec::new();
        for text in [message, at.file.as_str()] {
            let bytes = self.gen.bytes(text);
            args.push((bytes.into(), Ty::Obj));
            args.push((self.i64(text.len() as u64).into(), u64_));
        }
        let i32t = self.gen.context.i32_type();
        args.push((i32t.const_int(u64::from(at.line), false).into(), i32_));
        args.push((i32t.const_int(u64::from(at.col), false).into(), i32_));
        self.call_runtime("hex_panic", &args, Ty::Unit)?;
        let held = self.held.clone();
        self.unwind(&held)?;
        self.builder.position_at_end(next);
        Ok(())
    }

    /// `x op y` with the overflow check of `llvm.<name>.with.overflow`.
    fn checked(
        &mut self,
        name: &str,
        x: IntValue<'ctx>,
        y: IntValue<'ctx>,
        at: &Location,
    ) -> Result<IntValue<'ctx>> {
        let intrinsic =
            Intrinsic::find(&format!("llvm.{name}.with.overflow")).expect("an intrinsic");
        let f = intrinsic
            .get_declaration(&self.gen.module, &[x.get_type().into()])
            .expect("its declaration");
        let call = self
            .builder
            .build_call(f, &[x.into(), y.into()], "")
            .map_err(err)?;
        let pair = basic(call.try_as_basic_value())
            .expect("a pair")
            .into_struct_value();
        let result = self
            .builder
            .build_extract_value(pair, 0, "")
            .map_err(err)?
            .into_int_value();
        let overflow = self
            .builder
            .build_extract_value(pair, 1, "")
            .map_err(err)?
            .into_int_value();
        self.panic_if(overflow, "integer overflow", at)?;
        Ok(result)
    }

    /// `x op y` on numbers of type `ty`; integer operations panic at `at`
    /// on overflow and division by zero (§2, D17).
    fn arith(
        &mut self,
        op: ArithOp,
        ty: Ty,
        x: BasicValueEnum<'ctx>,
        y: BasicValueEnum<'ctx>,
        at: &Location,
    ) -> Result<BasicValueEnum<'ctx>> {
        let b = &self.builder;
        if let Ty::F32 | Ty::F64 = ty {
            let (x, y) = (x.into_float_value(), y.into_float_value());
            return Ok(match op {
                ArithOp::Add | ArithOp::WrappingAdd => {
                    b.build_float_add(x, y, "").map_err(err)?.into()
                }
                ArithOp::Sub | ArithOp::WrappingSub => {
                    b.build_float_sub(x, y, "").map_err(err)?.into()
                }
                ArithOp::Mul | ArithOp::WrappingMul => {
                    b.build_float_mul(x, y, "").map_err(err)?.into()
                }
                ArithOp::Div => b.build_float_div(x, y, "").map_err(err)?.into(),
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
                    self.call_runtime(symbol, &[(x.into(), ty), (y.into(), ty)], ty)?
                        .expect("a float")
                }
            });
        }
        let signed = matches!(ty, Ty::Int { signed: true, .. });
        let (x, y) = (x.into_int_value(), y.into_int_value());
        let wide = x.get_type().get_bit_width() == 128;
        Ok(match op {
            ArithOp::WrappingAdd => b.build_int_add(x, y, "").map_err(err)?.into(),
            ArithOp::WrappingSub => b.build_int_sub(x, y, "").map_err(err)?.into(),
            ArithOp::WrappingMul => b.build_int_mul(x, y, "").map_err(err)?.into(),
            ArithOp::BitAnd => b.build_and(x, y, "").map_err(err)?.into(),
            ArithOp::BitOr => b.build_or(x, y, "").map_err(err)?.into(),
            ArithOp::BitXor => b.build_xor(x, y, "").map_err(err)?.into(),
            ArithOp::ShiftLeft => b.build_left_shift(x, y, "").map_err(err)?.into(),
            ArithOp::ShiftRight => b.build_right_shift(x, y, signed, "").map_err(err)?.into(),
            ArithOp::Mul if wide => {
                // As the Cranelift backend: the runtime checks 128 bits.
                let symbol = if signed {
                    "hex_i128_mul_overflows"
                } else {
                    "hex_u128_mul_overflows"
                };
                let of = self
                    .call_runtime(symbol, &[(x.into(), ty), (y.into(), ty)], Ty::Bool)?
                    .expect("a bool")
                    .into_int_value();
                let of = self.truth(of)?;
                self.panic_if(of, "integer overflow", at)?;
                self.builder.build_int_mul(x, y, "").map_err(err)?.into()
            }
            ArithOp::Add | ArithOp::Sub | ArithOp::Mul => {
                let name = match (op, signed) {
                    (ArithOp::Add, true) => "sadd",
                    (ArithOp::Add, false) => "uadd",
                    (ArithOp::Sub, true) => "ssub",
                    (ArithOp::Sub, false) => "usub",
                    (_, true) => "smul",
                    (_, false) => "umul",
                };
                self.checked(name, x, y, at)?.into()
            }
            ArithOp::Div | ArithOp::Rem => {
                let t = x.get_type();
                let zero = b
                    .build_int_compare(IntPredicate::EQ, y, t.const_zero(), "")
                    .map_err(err)?;
                self.panic_if(zero, "division by zero", at)?;
                let b = &self.builder;
                let minus_one = b
                    .build_int_compare(IntPredicate::EQ, y, t.const_all_ones(), "")
                    .map_err(err)?;
                if signed && op == ArithOp::Div {
                    // `MIN / -1` does not fit (D17).
                    let bits = t.get_bit_width();
                    let min = t.const_int_arbitrary_precision(&min_words(bits));
                    let is_min = b
                        .build_int_compare(IntPredicate::EQ, x, min, "")
                        .map_err(err)?;
                    let both = b.build_and(is_min, minus_one, "").map_err(err)?;
                    self.panic_if(both, "integer overflow", at)?;
                }
                if wide {
                    let symbol = match (op, signed) {
                        (ArithOp::Div, true) => "hex_i128_div",
                        (ArithOp::Div, false) => "hex_u128_div",
                        (_, true) => "hex_i128_rem",
                        (_, false) => "hex_u128_rem",
                    };
                    return Ok(self
                        .call_runtime(symbol, &[(x.into(), ty), (y.into(), ty)], ty)?
                        .expect("an integer"));
                }
                let b = &self.builder;
                match (op, signed) {
                    (ArithOp::Div, true) => b.build_int_signed_div(x, y, "").map_err(err)?.into(),
                    (ArithOp::Div, false) => {
                        b.build_int_unsigned_div(x, y, "").map_err(err)?.into()
                    }
                    (_, false) => b.build_int_unsigned_rem(x, y, "").map_err(err)?.into(),
                    (_, true) => {
                        // `x % -1` is 0, and must not trap for `MIN`.
                        let one = t.const_int(1, false);
                        let y = b
                            .build_select(minus_one, one, y, "")
                            .map_err(err)?
                            .into_int_value();
                        b.build_int_signed_rem(x, y, "").map_err(err)?.into()
                    }
                }
            }
        })
    }

    fn value(&mut self, value: &Value, ty: Ty) -> Result<Option<BasicValueEnum<'ctx>>> {
        let ptr = self.gen.ptr();
        Ok(match value {
            Value::Const(c) => match (c, self.gen.ty(ty)) {
                (Const::Unit, _) | (_, None) => None,
                // A value that is no object, in a variable of objects:
                // the `None` of an `option` (D132).
                (Const::Int(n), Some(t)) if ty == Ty::Obj => {
                    let word = self.gen.i64().const_int(*n as u64, false);
                    Some(word.const_to_pointer(t.into_pointer_type()).into())
                }
                (Const::Int(n), Some(t)) => {
                    let t = t.into_int_type();
                    Some(if t.get_bit_width() == 128 {
                        t.const_int_arbitrary_precision(&[*n as u64, (*n >> 64) as u64])
                            .into()
                    } else {
                        t.const_int(*n as u64, true).into()
                    })
                }
                (Const::Float(x), Some(t)) => Some(t.into_float_type().const_float(*x).into()),
                (Const::Bool(v), Some(t)) => {
                    Some(t.into_int_type().const_int(u64::from(*v), false).into())
                }
                (Const::Char(c), Some(t)) => {
                    Some(t.into_int_type().const_int(*c as u64, false).into())
                }
                (Const::Str(id), Some(t)) => {
                    let text = self.program.strings[id.0 as usize].as_slice();
                    match self.program.width.inline_word(text) {
                        // A short string is its value (D131).
                        Some(word) => {
                            let word = self.gen.i64().const_int(word, false);
                            Some(word.const_to_pointer(t.into_pointer_type()).into())
                        }
                        None => Some(self.gen.string(self.program, *id).into()),
                    }
                }
            },
            Value::CallClosure(closure, args) => {
                let (code, args, result) = self.closure(*closure, args, ty)?;
                self.call_hex(code, &args, result)?
            }
            Value::Table(id) => {
                let table = self.gen.table(self.program, *id);
                Some(
                    self.builder
                        .build_ptr_to_int(table, self.gen.i64(), "")
                        .map_err(err)?
                        .into(),
                )
            }
            Value::CoverCounters => Some(
                self.builder
                    .build_ptr_to_int(self.cover_counters(), self.gen.i64(), "")
                    .map_err(err)?
                    .into(),
            ),
            Value::Global(g) => {
                let (Some(at), Some(t)) = (self.global(*g), self.gen.ty(ty)) else {
                    return Ok(None);
                };
                // An object is immortal, never counted (T88).
                Some(self.builder.build_load(t, at, "").map_err(err)?)
            }
            Value::FuncAddr(id) => {
                let f = self
                    .gen
                    .function(self.program, self.units, *id)
                    .as_global_value()
                    .as_pointer_value();
                Some(
                    self.builder
                        .build_ptr_to_int(f, self.gen.i64(), "")
                        .map_err(err)?
                        .into(),
                )
            }
            Value::Call(callee, args) | Value::Borrow(callee, args) => {
                let result = self.direct_call(*callee, args)?;
                if self.program.functions[callee.0 as usize].parts.is_empty() {
                    return Ok(result);
                }
                // A struct of the first value and the parts (D309).
                let whole = result.expect("a struct").into_struct_value();
                let callee = &self.program.functions[callee.0 as usize];
                let types: Vec<BasicTypeEnum> = (std::iter::once(&callee.ret).chain(&callee.parts))
                    .filter_map(|t| self.gen.ty(*t))
                    .collect();
                let mut values = Vec::new();
                for (i, t) in types.into_iter().enumerate() {
                    let value = self
                        .builder
                        .build_extract_value(whole, i as u32, "")
                        .map_err(err)?;
                    values.push(self.carry(value, t)?);
                }
                let first = values.remove(0);
                self.last_parts = values;
                Some(first)
            }
            Value::Part(call, index) => Some(self.parts[call][*index as usize - 1]),
            Value::Runtime("hex_is_unique", args) => Some(self.is_unique(args[0], false)?),
            Value::Runtime("hex_array_is_unique", args) => Some(self.is_unique(args[0], true)?),
            Value::Runtime("hex_array_push_slot", args) => Some(self.push_slot(args[0])?),
            Value::Runtime(symbol, args) => {
                let mut values = Vec::new();
                for a in args {
                    if let Some(v) = self.get(*a)? {
                        values.push((v, self.function.vars[a.0 as usize]));
                    }
                }
                self.call_runtime(symbol, &values, ty)?
            }
            Value::Construct {
                tag,
                fields,
                drop,
                alloc,
            } => Some(self.construct(*tag, fields, *drop, *alloc)?.into()),
            Value::Reset(_) => unreachable!("expanded by rc"),
            Value::Emptied(object) => {
                let object = self.get_ptr(*object)?;
                self.store(ptr.const_null().into(), object, DROP_OFFSET)?;
                Some(object.into())
            }
            Value::NoReuse => Some(self.gen.no_reuse().into()),
            Value::Tag(object) => {
                let object = self.get_ptr(*object)?;
                let i32 = self.gen.context.i32_type();
                // A constructor without fields has its tag in the value,
                // above the lowest byte (D132); any other in its object.
                let (held, loaded, done) = (
                    self.block_named("tag.value"),
                    self.block_named("tag.object"),
                    self.block_named("tag.done"),
                );
                let inline = self.is_inline(object)?;
                self.builder
                    .build_conditional_branch(inline, held, loaded)
                    .map_err(err)?;
                self.builder.position_at_end(held);
                let word = self
                    .builder
                    .build_ptr_to_int(object, self.gen.i64(), "")
                    .map_err(err)?;
                let above = self
                    .builder
                    .build_right_shift(word, self.i64(8), false, "")
                    .map_err(err)?;
                let in_value = self
                    .builder
                    .build_int_truncate(above, i32, "")
                    .map_err(err)?;
                self.builder.build_unconditional_branch(done).map_err(err)?;
                self.builder.position_at_end(loaded);
                let in_object = self.load(i32.into(), object, TAG_OFFSET)?;
                // A constructor's number.
                self.in_range(in_object, i32.const_int(1 << 31, false))?;
                self.builder.build_unconditional_branch(done).map_err(err)?;
                self.builder.position_at_end(done);
                let tag = self.builder.build_phi(i32, "").map_err(err)?;
                tag.add_incoming(&[
                    (&in_value as &dyn BasicValue, held),
                    (&in_object as &dyn BasicValue, loaded),
                ]);
                Some(tag.as_basic_value())
            }
            Value::Bare(option, none) => {
                // `None` is one value; anything else is a `Some` (D132).
                let option = self.get_ptr(*option)?;
                let word = self
                    .builder
                    .build_ptr_to_int(option, self.gen.i64(), "")
                    .map_err(err)?;
                let some = self
                    .builder
                    .build_int_compare(IntPredicate::NE, word, self.i64(*none), "")
                    .map_err(err)?;
                let tag = self
                    .builder
                    .build_int_z_extend(some, self.gen.context.i32_type(), "")
                    .map_err(err)?;
                Some(tag.into())
            }
            Value::Length(array) => {
                let array = self.get_ptr(*array)?;
                let length = self.load(self.gen.i64().into(), array, ARRAY_LEN)?;
                // An `int` that is not negative.
                self.in_range(length, self.i64(1 << 63))?;
                Some(length)
            }
            Value::Element(array, index) | Value::PeekElement(array, index) => {
                let Some(t) = self.gen.ty(ty) else {
                    return Ok(None);
                };
                let at = self.element(*array, *index, ty)?;
                let element = self.load_at(t, at)?;
                if ty == Ty::Obj && matches!(value, Value::Element(..)) {
                    // The variable owns a new reference.
                    self.inc(element.into_pointer_value())?;
                }
                Some(element)
            }
            Value::Field(object, slot) | Value::Peek(object, slot) => {
                let Some(t) = self.gen.ty(ty) else {
                    return Ok(None);
                };
                let object = self.get_ptr(*object)?;
                let field = self.load(t, object, FIELDS_OFFSET + 8 * u64::from(*slot))?;
                if ty == Ty::Obj && matches!(value, Value::Field(..)) {
                    // The variable owns a new reference.
                    self.inc(field.into_pointer_value())?;
                }
                Some(field)
            }
            Value::Arith(op, x, y, at) => {
                let (x, y) = (
                    self.get(*x)?.expect("a number"),
                    self.get(*y)?.expect("a number"),
                );
                let at = self.program.locations[at.0 as usize].clone();
                Some(self.arith(*op, ty, x, y, &at)?)
            }
            Value::Neg(x, at) => {
                let x = self.get(*x)?.expect("a number");
                let at = self.program.locations[at.0 as usize].clone();
                Some(match ty {
                    Ty::F32 | Ty::F64 => self
                        .builder
                        .build_float_neg(x.into_float_value(), "")
                        .map_err(err)?
                        .into(),
                    _ => {
                        let zero = x.into_int_value().get_type().const_zero();
                        self.arith(ArithOp::Sub, ty, zero.into(), x, &at)?
                    }
                })
            }
            Value::Not(x) => {
                let x = self.get_int(*x)?;
                let zero = x.get_type().const_zero();
                let not = self
                    .builder
                    .build_int_compare(IntPredicate::EQ, x, zero, "")
                    .map_err(err)?;
                Some(self.boolean(not)?)
            }
            Value::Compare(op, x, y) => {
                let operand = self.function.vars[x.0 as usize];
                let (x, y) = (self.get(*x)?, self.get(*y)?);
                let result = self.compare(*op, operand, x, y)?;
                Some(self.boolean(result)?)
            }
            Value::IntToInt(x) => {
                let from = self.function.vars[x.0 as usize];
                let x = self.get_int(*x)?;
                let to = self.gen.ty(ty).expect("an integer").into_int_type();
                let (a, b) = (x.get_type().get_bit_width(), to.get_bit_width());
                Some(match a.cmp(&b) {
                    std::cmp::Ordering::Equal => x.into(),
                    std::cmp::Ordering::Greater => self
                        .builder
                        .build_int_truncate(x, to, "")
                        .map_err(err)?
                        .into(),
                    std::cmp::Ordering::Less if matches!(from, Ty::Int { signed: true, .. }) => {
                        self.builder
                            .build_int_s_extend(x, to, "")
                            .map_err(err)?
                            .into()
                    }
                    std::cmp::Ordering::Less => self
                        .builder
                        .build_int_z_extend(x, to, "")
                        .map_err(err)?
                        .into(),
                })
            }
            Value::IntToFloat(x) => {
                let signed = matches!(
                    self.function.vars[x.0 as usize],
                    Ty::Int { signed: true, .. }
                );
                let x = self.get_int(*x)?;
                let t = self.gen.ty(ty).expect("a float").into_float_type();
                Some(if signed {
                    self.builder
                        .build_signed_int_to_float(x, t, "")
                        .map_err(err)?
                        .into()
                } else {
                    self.builder
                        .build_unsigned_int_to_float(x, t, "")
                        .map_err(err)?
                        .into()
                })
            }
        })
    }

    /// Whether the object in `var` is unique (see the Cranelift backend):
    /// a count of 1, and, while the task has an arena, its tag (T87); a
    /// shared one with a count of 1 through the runtime (T85). An `array`
    /// must also own its buffer (T248). In a browser the runtime tells, as
    /// in [`Self::inc`].
    fn is_unique(&mut self, var: VarId, array: bool) -> Result<BasicValueEnum<'ctx>> {
        let object = self.get_ptr(var)?;
        let symbol = if array {
            "hex_array_is_unique"
        } else {
            "hex_is_unique"
        };
        if self.browser() {
            let unique = self.call_runtime(symbol, &[(object.into(), Ty::Obj)], Ty::Bool)?;
            return Ok(unique.expect("a bool"));
        }
        let i64 = self.gen.i64();
        let (alone, tagged, other, slow, join) = (
            self.block_named("alone"),
            self.block_named("tagged"),
            self.block_named("other"),
            self.block_named("slow"),
            self.block_named("unique"),
        );
        let mut incoming: Vec<(IntValue<'ctx>, BasicBlock<'ctx>)> = Vec::new();
        if array {
            // A slice is never unique; its owner is the array whose buffer
            // it shares.
            let owner = self.load(i64.into(), object, ARRAY_OWNER)?.into_int_value();
            let sliced = self
                .builder
                .build_int_compare(IntPredicate::NE, owner, self.i64(0), "")
                .map_err(err)?;
            let owns = self.block_named("owns");
            let no = self.gen.context.bool_type().const_zero();
            let here = self.builder.get_insert_block().expect("a block");
            incoming.push((no, here));
            self.builder
                .build_conditional_branch(sliced, join, owns)
                .map_err(err)?;
            self.builder.position_at_end(owns);
        }
        let count = self.load(i64.into(), object, 0)?.into_int_value();
        let one = self
            .builder
            .build_int_compare(IntPredicate::EQ, count, self.i64(1), "")
            .map_err(err)?;
        self.builder
            .build_conditional_branch(one, alone, other)
            .map_err(err)?;
        // A count of 1: unique without an arena, else by its tag.
        self.builder.position_at_end(alone);
        let yes = self.gen.context.bool_type().const_int(1, false);
        incoming.push((yes, alone));
        let header = self.header()?;
        let current = self
            .load(i64.into(), header, task::ARENA_TAG as u64)?
            .into_int_value();
        let no_arena = self
            .builder
            .build_int_compare(IntPredicate::EQ, current, self.i64(0), "")
            .map_err(err)?;
        self.builder
            .build_conditional_branch(no_arena, join, tagged)
            .map_err(err)?;
        self.builder.position_at_end(tagged);
        let size = self.load(i64.into(), object, SIZE_OFFSET)?.into_int_value();
        let tag = self
            .builder
            .build_right_shift(size, self.i64(32), false, "")
            .map_err(err)?;
        let same = self
            .builder
            .build_int_compare(IntPredicate::EQ, tag, current, "")
            .map_err(err)?;
        incoming.push((same, tagged));
        self.builder.build_unconditional_branch(join).map_err(err)?;
        // Shared with a count of 1: the runtime decides, and unshares it.
        self.builder.position_at_end(other);
        let shared_one = self
            .builder
            .build_int_compare(IntPredicate::EQ, count, self.i64(SHARED + 1), "")
            .map_err(err)?;
        let no = self.gen.context.bool_type().const_zero();
        incoming.push((no, other));
        self.builder
            .build_conditional_branch(shared_one, slow, join)
            .map_err(err)?;
        self.builder.position_at_end(slow);
        let unique = self
            .call_runtime(symbol, &[(object.into(), Ty::Obj)], Ty::Bool)?
            .expect("a bool")
            .into_int_value();
        let unique = self.truth(unique)?;
        incoming.push((unique, slow));
        self.builder.build_unconditional_branch(join).map_err(err)?;
        self.builder.position_at_end(join);
        let phi = self
            .builder
            .build_phi(self.gen.context.bool_type(), "")
            .map_err(err)?;
        for (value, block) in &incoming {
            phi.add_incoming(&[(value as &dyn BasicValue, *block)]);
        }
        self.boolean(phi.as_basic_value().into_int_value())
    }

    /// Room for one more element at the end of the unique array in `var`,
    /// and its index: inline while the array has room (T248), else the
    /// runtime grows it. In a browser the runtime does both.
    fn push_slot(&mut self, var: VarId) -> Result<BasicValueEnum<'ctx>> {
        let array = self.get_ptr(var)?;
        if self.browser() {
            let index =
                self.call_runtime("hex_array_push_slot", &[(array.into(), Ty::Obj)], U64)?;
            return Ok(index.expect("an index"));
        }
        let i64 = self.gen.i64();
        let len = self.load(i64.into(), array, ARRAY_LEN)?.into_int_value();
        let cap = self.load(i64.into(), array, ARRAY_CAP)?.into_int_value();
        let room = self
            .builder
            .build_int_compare(IntPredicate::ULT, len, cap, "")
            .map_err(err)?;
        let (fast, slow, join) = (
            self.block_named("room"),
            self.block_named("grow"),
            self.block_named("pushed"),
        );
        self.builder
            .build_conditional_branch(room, fast, slow)
            .map_err(err)?;
        self.builder.position_at_end(fast);
        let more = self
            .builder
            .build_int_add(len, self.i64(1), "")
            .map_err(err)?;
        self.store(more.into(), array, ARRAY_LEN)?;
        self.builder.build_unconditional_branch(join).map_err(err)?;
        self.builder.position_at_end(slow);
        let index = self
            .call_runtime("hex_array_push_slot", &[(array.into(), Ty::Obj)], U64)?
            .expect("an index")
            .into_int_value();
        let grown = self.builder.get_insert_block().expect("a block");
        self.builder.build_unconditional_branch(join).map_err(err)?;
        self.builder.position_at_end(join);
        let phi = self.builder.build_phi(i64, "").map_err(err)?;
        phi.add_incoming(&[(&len, fast), (&index, grown)]);
        Ok(phi.as_basic_value())
    }

    /// A new object for constructor `tag` holding `fields`, where `alloc`
    /// says (see the Cranelift backend).
    fn construct(
        &mut self,
        tag: u32,
        fields: &[VarId],
        drop: Option<crate::ir::FuncId>,
        alloc: Alloc,
    ) -> Result<PointerValue<'ctx>> {
        if fields.is_empty() {
            // A constructor without fields is its value, and no object
            // (D132).
            let value = self.i64(hex_runtime::object::no_fields(u64::from(tag)));
            return Ok(value.const_to_pointer(self.gen.ptr()));
        }
        let tys: Vec<Ty> = fields
            .iter()
            .map(|f| self.function.vars[f.0 as usize])
            .collect();
        let slot = |t: Ty| -> u64 {
            match t {
                Ty::Int { bits: 128, .. } => 16,
                _ => 8,
            }
        };
        let bytes = FIELDS_OFFSET + tys.iter().map(|t| slot(*t)).sum::<u64>();
        let size = self.i64(bytes);
        let drop = match drop {
            Some(id) => self
                .gen
                .function(self.program, self.units, id)
                .as_global_value()
                .as_pointer_value(),
            None => self.gen.ptr().const_null(),
        };
        // A field narrower than its slot leaves the rest of it zero, in an
        // object of any of the three kinds below: a new one is not zeroed
        // (T452), and one on the stack or reused holds what was there.
        let zero_narrow = |emit: &Self, object: PointerValue<'ctx>| -> Result<()> {
            let mut offset = FIELDS_OFFSET;
            for ty in &tys {
                if !matches!(ty, Ty::Obj | Ty::F64 | Ty::Int { bits: 64 | 128, .. }) {
                    emit.store(emit.i64(0).into(), object, offset)?;
                }
                offset += slot(*ty);
            }
            Ok(())
        };
        let object = match alloc {
            Alloc::Heap => self.allocate(size, drop)?,
            Alloc::Stack => {
                // A slot of the frame, at its start, so a loop uses it again
                // (T86): a count of 1, a size of 0.
                let storage = self.gen.context.i8_type().array_type(bytes as u32);
                let object = self.at_start(storage.into(), "stack")?;
                if let Some(instruction) = object.as_instruction() {
                    let _ = instruction.set_alignment(8);
                }
                self.store(self.i64(1).into(), object, 0)?;
                self.store(self.i64(0).into(), object, SIZE_OFFSET)?;
                self.store(drop.into(), object, DROP_OFFSET)?;
                object
            }
            Alloc::Reuse(token) => {
                // A token with memory is an emptied object, unique: the
                // static one with no memory never is (T84).
                let token = self.get_ptr(token)?;
                let count = self.load(self.gen.i64().into(), token, 0)?.into_int_value();
                let has_memory = self
                    .builder
                    .build_int_compare(IntPredicate::EQ, count, self.i64(1), "")
                    .map_err(err)?;
                let (reused, fresh, join) = (
                    self.block_named("reused"),
                    self.block_named("fresh"),
                    self.block_named("built"),
                );
                self.builder
                    .build_conditional_branch(has_memory, reused, fresh)
                    .map_err(err)?;
                self.builder.position_at_end(fresh);
                let new = self.allocate(size, drop)?;
                let fresh_end = self.builder.get_insert_block().expect("a block");
                self.builder.build_unconditional_branch(join).map_err(err)?;
                self.builder.position_at_end(reused);
                self.store(drop.into(), token, DROP_OFFSET)?;
                let reused_end = self.builder.get_insert_block().expect("a block");
                self.builder.build_unconditional_branch(join).map_err(err)?;
                self.builder.position_at_end(join);
                let phi = self.builder.build_phi(self.gen.ptr(), "").map_err(err)?;
                phi.add_incoming(&[
                    (&new as &dyn BasicValue, fresh_end),
                    (&token as &dyn BasicValue, reused_end),
                ]);
                phi.as_basic_value().into_pointer_value()
            }
        };
        zero_narrow(self, object)?;
        self.store(self.i64(u64::from(tag)).into(), object, TAG_OFFSET)?;
        let mut offset = FIELDS_OFFSET;
        for (field, ty) in fields.iter().zip(&tys) {
            if let Some(v) = self.get(*field)? {
                self.store(v, object, offset)?;
            }
            offset += slot(*ty);
        }
        Ok(object)
    }

    /// `x op y`, as an `i1`, for operands of type `ty`; `unit` operands
    /// have no value.
    fn compare(
        &mut self,
        op: CmpOp,
        ty: Ty,
        x: Option<BasicValueEnum<'ctx>>,
        y: Option<BasicValueEnum<'ctx>>,
    ) -> Result<IntValue<'ctx>> {
        let (Some(x), Some(y)) = (x, y) else {
            // `()` equals `()`.
            let equal = matches!(op, CmpOp::Eq | CmpOp::Le | CmpOp::Ge);
            return Ok(self
                .gen
                .context
                .bool_type()
                .const_int(u64::from(equal), false));
        };
        let b = &self.builder;
        if let Ty::F32 | Ty::F64 = ty {
            return self.float_compare(op, x.into_float_value(), y.into_float_value());
        }
        let signed = matches!(ty, Ty::Int { signed: true, .. });
        let predicate = match (op, signed) {
            (CmpOp::Eq, _) => IntPredicate::EQ,
            (CmpOp::Ne, _) => IntPredicate::NE,
            (CmpOp::Lt, true) => IntPredicate::SLT,
            (CmpOp::Le, true) => IntPredicate::SLE,
            (CmpOp::Gt, true) => IntPredicate::SGT,
            (CmpOp::Ge, true) => IntPredicate::SGE,
            (CmpOp::Lt, false) => IntPredicate::ULT,
            (CmpOp::Le, false) => IntPredicate::ULE,
            (CmpOp::Gt, false) => IntPredicate::UGT,
            (CmpOp::Ge, false) => IntPredicate::UGE,
        };
        if x.is_pointer_value() {
            let i64 = self.gen.i64();
            let x = b
                .build_ptr_to_int(x.into_pointer_value(), i64, "")
                .map_err(err)?;
            let y = b
                .build_ptr_to_int(y.into_pointer_value(), i64, "")
                .map_err(err)?;
            return b.build_int_compare(predicate, x, y, "").map_err(err);
        }
        b.build_int_compare(predicate, x.into_int_value(), y.into_int_value(), "")
            .map_err(err)
    }

    /// Floats compare as `==` and ordering do in Hex (§2): NaN equals NaN
    /// and is greater than everything else, and `0.0` equals `-0.0`.
    fn float_compare(
        &mut self,
        op: CmpOp,
        x: inkwell::values::FloatValue<'ctx>,
        y: inkwell::values::FloatValue<'ctx>,
    ) -> Result<IntValue<'ctx>> {
        let b = &self.builder;
        let nan_x = b
            .build_float_compare(FloatPredicate::UNO, x, x, "")
            .map_err(err)?;
        let nan_y = b
            .build_float_compare(FloatPredicate::UNO, y, y, "")
            .map_err(err)?;
        let equal = {
            let ieee = b
                .build_float_compare(FloatPredicate::OEQ, x, y, "")
                .map_err(err)?;
            let both = b.build_and(nan_x, nan_y, "").map_err(err)?;
            b.build_or(ieee, both, "").map_err(err)?
        };
        // `a < c` with NaN last.
        let less = |a, c, nan_a: IntValue<'ctx>, nan_c| -> Result<IntValue<'ctx>> {
            let ieee = b
                .build_float_compare(FloatPredicate::OLT, a, c, "")
                .map_err(err)?;
            let not_nan_a = b.build_not(nan_a, "").map_err(err)?;
            let only_c = b.build_and(nan_c, not_nan_a, "").map_err(err)?;
            b.build_or(ieee, only_c, "").map_err(err)
        };
        Ok(match op {
            CmpOp::Eq => equal,
            CmpOp::Ne => b.build_not(equal, "").map_err(err)?,
            CmpOp::Lt => less(x, y, nan_x, nan_y)?,
            CmpOp::Gt => less(y, x, nan_y, nan_x)?,
            CmpOp::Le => {
                let lt = less(x, y, nan_x, nan_y)?;
                b.build_or(lt, equal, "").map_err(err)?
            }
            CmpOp::Ge => {
                let gt = less(y, x, nan_y, nan_x)?;
                b.build_or(gt, equal, "").map_err(err)?
            }
        })
    }
}

/// The words of the least integer of `bits` bits, as LLVM takes them.
fn min_words(bits: u32) -> [u64; 2] {
    let min = i128::MIN >> (128 - bits);
    [min as u64, (min >> 64) as u64]
}

/// Whether `ty` is a 128-bit integer.
fn is_128_bits(ty: BasicTypeEnum) -> bool {
    matches!(ty, BasicTypeEnum::IntType(int) if int.get_bit_width() == 128)
}

/// The integer of type `whole` whose halves are `low` and `high`.
fn joined<'ctx>(
    builder: &Builder<'ctx>,
    whole: inkwell::types::IntType<'ctx>,
    low: BasicValueEnum<'ctx>,
    high: BasicValueEnum<'ctx>,
) -> Result<IntValue<'ctx>> {
    let wide = |half: BasicValueEnum<'ctx>| {
        (builder.build_int_z_extend(half.into_int_value(), whole, "")).map_err(|e| e.to_string())
    };
    let (low, high) = (wide(low)?, wide(high)?);
    let high = (builder.build_left_shift(high, whole.const_int(64, false), ""))
        .map_err(|e| e.to_string())?;
    builder.build_or(low, high, "").map_err(|e| e.to_string())
}

/// Whether `stmts` hold a call that [`crate::ir::tail_return`] makes a
/// tail call: of a function, or with `of_values` of a closure too.
fn tail_calls(stmts: &[Stmt], of_values: bool) -> bool {
    let mut found = false;
    crate::rc::each_block(stmts, &mut |block| {
        found |= (0..block.len()).any(|i| {
            let is_call = match block[i] {
                Stmt::Let(_, Value::Call(..) | Value::Borrow(..)) => true,
                Stmt::Let(_, Value::CallClosure(..)) => of_values,
                _ => false,
            };
            is_call && crate::ir::tail_return(block, i).is_some()
        });
    });
    found
}

/// What must follow arguments of `types` for those on the stack to take
/// whole pairs of 8 bytes there, after the rules of arm64: eight go in
/// registers for integers and addresses, and eight in those for floats. On
/// the stack each takes 8 bytes, but for Apple only its own size.
fn filling<'ctx>(
    context: &'ctx Context,
    types: &[BasicMetadataTypeEnum<'ctx>],
    is_apple: bool,
) -> Vec<BasicTypeEnum<'ctx>> {
    const REGISTERS: u32 = 8;
    let (mut integers, mut floats, mut bytes) = (0u32, 0, 0u32);
    let mut put = |size: u32| {
        let size = if is_apple { size } else { size.max(8) };
        bytes = bytes.next_multiple_of(size) + size;
    };
    for ty in types {
        let (taken, size) = match ty {
            BasicMetadataTypeEnum::FloatType(float) => (&mut floats, float.get_bit_width() / 8),
            BasicMetadataTypeEnum::VectorType(_) => (&mut floats, 16),
            BasicMetadataTypeEnum::IntType(int) => (
                &mut integers,
                int.get_bit_width().div_ceil(8).next_power_of_two(),
            ),
            _ => (&mut integers, 8),
        };
        // A wide integer goes in two registers in a row, of which the first
        // has an even number but for Apple, or not in one at all.
        let is_wide = matches!(ty, BasicMetadataTypeEnum::IntType(_)) && size > 8;
        if is_wide && !is_apple {
            *taken = taken.next_multiple_of(2);
        }
        *taken += if is_wide { 2 } else { 1 };
        if *taken > REGISTERS {
            put(size);
        }
    }
    let mut fill: Vec<BasicTypeEnum> = Vec::new();
    while !bytes.is_multiple_of(16) {
        // The largest that leaves no gap.
        let size = 1 << bytes.trailing_zeros().min(3);
        fill.push(match (size, integers >= REGISTERS) {
            (8, true) => context.i64_type().into(),
            (4, true) => context.i32_type().into(),
            (2, true) => context.i16_type().into(),
            (_, true) => context.i8_type().into(),
            (8, false) => context.f64_type().into(),
            (_, false) => context.f32_type().into(),
        });
        bytes += size;
    }
    fill
}

/// Adds parameters to `params` that only make room, up to `room` places
/// ([`crate::room`]).
fn fill(params: &mut Vec<Ty>, room: usize) {
    let taken = places(params.iter().copied());
    let word = Ty::Int {
        bits: 64,
        signed: false,
    };
    params.extend((taken..room).map(|_| word));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many bytes of the stack a function of `types` gives back, as
    /// LLVM compiles it for `machine`.
    fn given_back<'ctx>(
        context: &'ctx Context,
        machine: &TargetMachine,
        types: &[BasicMetadataTypeEnum<'ctx>],
    ) -> u32 {
        let module = context.create_module("m");
        module.set_triple(&machine.get_triple());
        module.set_data_layout(&machine.get_target_data().get_data_layout());
        let fn_type = context.void_type().fn_type(types, false);
        let function = module.add_function("f", fn_type, None);
        function.set_call_conventions(TAILCC);
        let builder = context.create_builder();
        builder.position_at_end(context.append_basic_block(function, ""));
        builder.build_return(None).unwrap();
        let text = machine
            .write_to_memory_buffer(&module, FileType::Assembly)
            .unwrap();
        let text = String::from_utf8_lossy(text.as_slice()).to_string();
        let back = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("add\tsp, sp, #"));
        back.map_or(0, |bytes| bytes.parse().unwrap())
    }

    /// D494: with what is added the stack is full to the last byte: LLVM
    /// gives back as much as without it, and 16 bytes more with one more.
    #[test]
    fn filling_makes_whole_pairs_as_llvm_counts_them() {
        Target::initialize_all(&InitializationConfig::default());
        let context = &Context::create();
        let int = |bits| {
            let ty = std::num::NonZeroU32::new(bits).unwrap();
            BasicMetadataTypeEnum::IntType(context.custom_width_int_type(ty).unwrap())
        };
        let (double, single) = (context.f64_type().into(), context.f32_type().into());
        let address = context.ptr_type(AddressSpace::default()).into();
        let all = [
            address,
            int(64),
            int(128),
            int(1),
            int(8),
            int(16),
            int(32),
            double,
            single,
        ];
        let kinds: [&[BasicMetadataTypeEnum]; 6] = [
            &all,
            &all[..3],
            &all[3..7],
            &[int(64), int(8)],
            &[double, single],
            &[single, address],
        ];
        let mut seed = 1u32;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };
        for triple in [
            "arm64-apple-macosx",
            "aarch64-unknown-linux-gnu",
            "aarch64-linux-android",
        ] {
            let is_apple = triple.contains("apple");
            let triple = TargetTriple::create(triple);
            let machine = Target::from_triple(&triple)
                .unwrap()
                .create_target_machine(
                    &triple,
                    "generic",
                    "",
                    OptimizationLevel::Aggressive,
                    RelocMode::PIC,
                    CodeModel::Default,
                )
                .unwrap();
            let mut filled = 0;
            for _ in 0..400 {
                let kind = kinds[random(kinds.len())];
                let mut types: Vec<_> = (0..random(24)).map(|_| kind[random(kind.len())]).collect();
                let back = given_back(context, &machine, &types);
                let fill = filling(context, &types, is_apple);
                filled += usize::from(!fill.is_empty());
                types.extend(fill.iter().map(|ty| BasicMetadataTypeEnum::from(*ty)));
                let said = format!("{triple}: {types:?}");
                assert_eq!(given_back(context, &machine, &types), back, "{said}");
                // Of integers or of floats no register is left, if there is
                // something on the stack.
                let mut more = [int(64), double].map(|one| {
                    types.push(one);
                    let more = given_back(context, &machine, &types);
                    types.pop();
                    more
                });
                more.sort_unstable();
                if back > 0 {
                    assert_eq!(more[1], back + 16, "{said}");
                }
            }
            assert!(filled > 50, "{triple}: {filled}");
        }
    }
}
