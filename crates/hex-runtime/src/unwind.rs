//! Unwinding a panicking task (D22, T67a).
//!
//! A panic stops only its task (reference §11). The compiled code records
//! the message ([`crate::panic::record`]), releases what its own frame
//! holds, and calls [`hex_unwind`]. That walks the frame pointers up the
//! task's stack: a call site with a landing pad resumes there, the pad
//! releases what that frame still holds and calls `hex_unwind` again, and
//! frames with nothing to release are passed over. Only reference counts
//! change on the way; Hex has no destructors, `defer` or `finally`. The
//! walk ends at [`enter`], which returns `None` to the Rust code that
//! started the Hex code.
//!
//! Landing pads come from Cranelift's `try_call`. Its callees use the
//! `tail` convention, after which every register counts as clobbered, so
//! resuming at a pad only sets the stack pointer, the frame pointer and
//! the program counter. The compiler writes a table of every Hex function
//! and its landing pads (`hex_code_table`), which the C `main` hands to
//! [`crate::entry::hex_start`].
//!
//! Hex code called from the runtime, rather than through [`enter`], cannot
//! be unwound into: a panic there ends the program, as a panic during
//! unwinding does.

use std::collections::HashMap;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::OnceLock;

use crate::panic::{Failure, PANIC_STATUS};
use crate::task::{self, TaskHeader};

/// Set in the number of entries of a table whose entries give end
/// addresses (see [`Code::read`]).
pub const RANGES: usize = 1 << 63;

/// The table the compiler writes; see [`Code::read`].
static TABLE: AtomicPtr<u64> = AtomicPtr::new(std::ptr::null_mut());

static CODE: OnceLock<Code> = OnceLock::new();

/// Hands the runtime the program's table of code and landing pads.
///
/// # Safety
///
/// `table` must be a `hex_code_table` the compiler wrote, alive for the
/// rest of the program.
pub unsafe fn register(table: *const u64) {
    TABLE.store(table.cast_mut(), Ordering::Release);
}

/// Where the Hex code is, and its landing pads.
#[derive(Default)]
struct Code {
    /// The start and end of each Hex function, by start.
    functions: Vec<(usize, usize)>,
    /// For each call site with a landing pad, by return address: the pad's
    /// address and the distance from the frame pointer down to the stack
    /// pointer at the call.
    pads: HashMap<usize, (usize, usize)>,
}

impl Code {
    /// The table: the number of functions, then four words for each (its
    /// address, its size, its first landing pad and how many it has), then
    /// three words for each landing pad (the offsets in its function of
    /// the return address and the pad, and the frame offset).
    ///
    /// With [`RANGES`] set in the number, the second word of each is the
    /// end address instead of the size: LLVM's code (T92) is one range, a
    /// section whose ends the linker gives.
    unsafe fn read(table: *const u64) -> Code {
        let mut code = Code::default();
        if table.is_null() {
            return code;
        }
        let word = |i: usize| unsafe { *table.add(i) } as usize;
        let ranges = word(0) & RANGES != 0;
        let count = word(0) & !RANGES;
        let pads = 1 + 4 * count;
        for f in 0..count {
            let at = 1 + 4 * f;
            let (start, second, first, sites) =
                (word(at), word(at + 1), word(at + 2), word(at + 3));
            let end = if ranges { second } else { start + second };
            code.functions.push((start, end));
            for site in first..first + sites {
                let at = pads + 3 * site;
                let (ret, pad, frame) = (word(at), word(at + 1), word(at + 2));
                code.pads.insert(start + ret, (start + pad, frame));
            }
        }
        code.functions.sort_unstable();
        code
    }

    fn contains(&self, address: usize) -> bool {
        let index = self
            .functions
            .partition_point(|(start, _)| *start <= address);
        index > 0 && address < self.functions[index - 1].1
    }
}

fn code() -> &'static Code {
    // SAFETY: the table is the one the compiler wrote, if any.
    CODE.get_or_init(|| unsafe { Code::read(TABLE.load(Ordering::Acquire)) })
}

/// The header of the running task's stack; `None` outside a task.
pub fn current_header() -> Option<*mut TaskHeader> {
    task::running()?;
    let marker = 0u8;
    Some(task::header_of(&marker as *const u8 as usize))
}

/// A Hex function of the C convention that [`enter`] runs: two pointers or
/// integers in, one out. One that takes fewer ignores the rest.
pub type Entry = unsafe extern "C" fn(usize, usize) -> u64;

/// Runs the Hex function `f` with `a` and `b` on the running task. `None`
/// when it panicked and unwound; [`take_failure`] then gives the panic's
/// text. Hex code may call the runtime, which may enter Hex code again.
///
/// # Safety
///
/// `f` must be a Hex function of the C convention that takes at most two
/// pointers or integers, and it must run on a task's stack.
pub unsafe fn enter(f: Entry, a: usize, b: usize) -> Option<u64> {
    let header = current_header().expect("Hex code runs on a task");
    let mut result = 0u64;
    // SAFETY: `header` is this task's; `hex_enter` keeps the entry chain
    // in it.
    let unwound =
        unsafe { arch::hex_enter(f as usize, a, b, &mut result, &raw mut (*header).entry) };
    (unwound == 0).then_some(result)
}

/// The panic the running task unwound for, once; `None` also when it
/// unwound because it was cancelled (T69).
pub fn take_failure() -> Option<Failure> {
    let header = current_header()?;
    // SAFETY: the running task's header; the failure was boxed by `record`.
    unsafe {
        let failure = std::mem::replace(&mut (*header).failure, std::ptr::null_mut());
        (!failure.is_null()).then(|| *Box::from_raw(failure))
    }
}

/// Where [`arch::hex_unwind`] goes, with the frame pointer of the Hex
/// function that called it and the address it would return to.
extern "C" fn unwind_from(mut fp: usize, mut ret: usize) -> ! {
    let code = code();
    let Some(header) = current_header() else {
        fail("a panic outside a task")
    };
    loop {
        if let Some(&(pad, frame)) = code.pads.get(&ret) {
            // SAFETY: the pad expects this frame, with the stack pointer of
            // its call.
            unsafe { arch::resume(pad, fp - frame, fp) }
        }
        if !code.contains(ret) {
            break;
        }
        // A Hex frame with nothing to release: on to its caller. Every Hex
        // function keeps its frame pointer, and the saved frame pointer
        // and return address are its first two words.
        // SAFETY: `fp` is the frame of a Hex function on this stack.
        unsafe {
            ret = *((fp + 8) as *const usize);
            fp = *(fp as *const usize);
        }
    }
    // SAFETY: the running task's header.
    let entry = unsafe { (*header).entry };
    if entry == 0 || fp != entry {
        fail("a panic in Hex code that the runtime called")
    }
    // SAFETY: `entry` is the frame of `hex_enter`, which saved where an
    // unwind goes on.
    unsafe {
        let pc = *((entry - arch::ENTER_PC) as *const usize);
        arch::resume(pc, entry - arch::ENTER_SP, entry)
    }
}

/// Ends the program with the panic being unwound, which cannot go on.
fn fail(why: &str) -> ! {
    let text = take_failure().map_or_else(|| "panic\n".to_string(), |f| f.text);
    crate::io::write_stderr(format!("{text}  (cannot unwind: {why})\n").as_bytes());
    std::process::exit(PANIC_STATUS)
}

#[cfg(target_arch = "x86_64")]
mod arch {
    use std::arch::{asm, naked_asm};

    /// Where `hex_enter` saves the address an unwind resumes at, below its
    /// frame pointer, and its stack pointer then.
    pub const ENTER_PC: usize = 72;
    pub const ENTER_SP: usize = 80;

    /// Starts unwinding from the Hex function that calls it (see
    /// [`super::unwind_from`]). Compiled code calls it with the `tail`
    /// convention and no arguments; it never returns.
    #[unsafe(no_mangle)]
    #[unsafe(naked)]
    pub unsafe extern "C" fn hex_unwind() {
        naked_asm!(
            "mov rdi, rbp",
            "mov rsi, [rsp]",
            "jmp {from}",
            from = sym super::unwind_from,
        )
    }

    /// Calls `f(a, b)`, stores its result in `result` and returns 0; or
    /// returns 1 when the call unwound. `entry` is the task's chain of
    /// entries, which holds this frame meanwhile.
    #[unsafe(naked)]
    pub unsafe extern "C" fn hex_enter(
        f: usize,
        a: usize,
        b: usize,
        result: *mut u64,
        entry: *mut usize,
    ) -> u8 {
        naked_asm!(
            "push rbp",
            "mov rbp, rsp",
            "push rbx",
            "push r12",
            "push r13",
            "push r14",
            "push r15",
            "push rcx",            // rbp - 48: result
            "push r8",             // rbp - 56: entry
            "push qword ptr [r8]", // rbp - 64: the entry before
            "lea rax, [rip + 2f]",
            "push rax",   // rbp - 72: where an unwind goes on
            "sub rsp, 8", // rbp - 80, aligned for the call
            "mov [r8], rbp",
            "mov rax, rdi",
            "mov rdi, rsi",
            "mov rsi, rdx",
            "call rax",
            "mov rdx, [rbp - 48]",
            "mov [rdx], rax",
            "xor eax, eax",
            "jmp 3f",
            "2:",
            "mov eax, 1",
            "3:",
            "mov rcx, [rbp - 56]",
            "mov rdx, [rbp - 64]",
            "mov [rcx], rdx",
            "lea rsp, [rbp - 40]",
            "pop r15",
            "pop r14",
            "pop r13",
            "pop r12",
            "pop rbx",
            "pop rbp",
            "ret",
        )
    }

    /// Goes on at `pc` with these stack and frame pointers. Every other
    /// register is free there.
    pub unsafe fn resume(pc: usize, sp: usize, fp: usize) -> ! {
        // SAFETY: the caller passes a frame that expects exactly this.
        unsafe {
            asm!(
                "mov rsp, rdi",
                "mov rbp, rsi",
                "jmp rdx",
                in("rdi") sp,
                in("rsi") fp,
                in("rdx") pc,
                options(noreturn),
            )
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod arch {
    use std::arch::{asm, naked_asm};

    /// Where `hex_enter` saves the address an unwind resumes at, below its
    /// frame pointer, and its stack pointer then.
    pub const ENTER_PC: usize = 8;
    pub const ENTER_SP: usize = 176;

    /// Starts unwinding from the Hex function that calls it (see
    /// [`super::unwind_from`]). Compiled code calls it with the `tail`
    /// convention and no arguments; it never returns.
    #[unsafe(no_mangle)]
    #[unsafe(naked)]
    pub unsafe extern "C" fn hex_unwind() {
        naked_asm!(
            "mov x0, x29",
            "mov x1, x30",
            "b {from}",
            from = sym super::unwind_from,
        )
    }

    /// Calls `f(a, b)`, stores its result in `result` and returns 0; or
    /// returns 1 when the call unwound. `entry` is the task's chain of
    /// entries, which holds this frame meanwhile.
    #[unsafe(naked)]
    pub unsafe extern "C" fn hex_enter(
        f: usize,
        a: usize,
        b: usize,
        result: *mut u64,
        entry: *mut usize,
    ) -> u8 {
        naked_asm!(
            "stp x29, x30, [sp, #-16]!",
            "mov x29, sp",
            "sub sp, sp, #176",
            "stp x19, x20, [sp, #0]",
            "stp x21, x22, [sp, #16]",
            "stp x23, x24, [sp, #32]",
            "stp x25, x26, [sp, #48]",
            "stp x27, x28, [sp, #64]",
            "stp d8, d9, [sp, #80]",
            "stp d10, d11, [sp, #96]",
            "stp d12, d13, [sp, #112]",
            "stp d14, d15, [sp, #128]",
            "str x3, [sp, #144]", // result
            "str x4, [sp, #152]", // entry
            "ldr x9, [x4]",
            "str x9, [sp, #160]", // the entry before
            "adr x9, 2f",
            "str x9, [sp, #168]", // x29 - 8: where an unwind goes on
            "str x29, [x4]",
            "mov x9, x0",
            "mov x0, x1",
            "mov x1, x2",
            "blr x9",
            "ldr x2, [sp, #144]",
            "str x0, [x2]",
            "mov w0, #0",
            "b 3f",
            "2:",
            "mov w0, #1",
            "3:",
            "ldr x3, [sp, #152]",
            "ldr x9, [sp, #160]",
            "str x9, [x3]",
            "ldp x19, x20, [sp, #0]",
            "ldp x21, x22, [sp, #16]",
            "ldp x23, x24, [sp, #32]",
            "ldp x25, x26, [sp, #48]",
            "ldp x27, x28, [sp, #64]",
            "ldp d8, d9, [sp, #80]",
            "ldp d10, d11, [sp, #96]",
            "ldp d12, d13, [sp, #112]",
            "ldp d14, d15, [sp, #128]",
            "add sp, sp, #176",
            "ldp x29, x30, [sp], #16",
            "ret",
        )
    }

    /// Goes on at `pc` with these stack and frame pointers. Every other
    /// register is free there.
    pub unsafe fn resume(pc: usize, sp: usize, fp: usize) -> ! {
        // SAFETY: the caller passes a frame that expects exactly this.
        unsafe {
            asm!(
                "mov sp, x10",
                "mov x29, x11",
                "br x9",
                in("x9") pc,
                in("x10") sp,
                in("x11") fp,
                options(noreturn),
            )
        }
    }
}
