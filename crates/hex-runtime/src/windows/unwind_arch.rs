//! `unwind::arch` for Windows x86-64.

use std::arch::{asm, global_asm, naked_asm};

/// Where `hex_enter` saves the address an unwind resumes at, below its
/// frame pointer, and its stack pointer then.
pub const ENTER_PC: usize = 8;
pub const ENTER_SP: usize = 224;

/// Starts unwinding from the Hex function that calls it (see
/// [`super::unwind_from`]). Compiled code calls it with the `tail`
/// convention and no arguments, and without the 32 bytes of Windows'
/// convention, so this makes them; it never returns.
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "C" fn hex_unwind() {
    naked_asm!(
        "mov rcx, rbp",
        "mov rdx, [rsp]",
        "sub rsp, 40",
        "call {from}",
        "ud2",
        from = sym super::unwind_from,
    )
}

unsafe extern "C" {
    /// Calls `f(a, b)`, stores its result in `result` and returns 0; or
    /// returns 1 when the call unwound. `entry` is the task's chain of
    /// entries, which holds this frame meanwhile.
    pub fn hex_enter(f: usize, a: usize, b: usize, result: *mut u64, entry: *mut usize) -> u8;
}

// Not a naked function: the `.seh` lines, which the system's unwinder reads
// as `.cfi` elsewhere, need its name. Below rbp: where an unwind goes on
// (8), the entry before (16), the entry (24) and the result (32).
global_asm!(
    ".text",
    ".p2align 4",
    ".globl hex_enter",
    ".def hex_enter; .scl 2; .type 32; .endef",
    ".seh_proc hex_enter",
    "hex_enter:",
    "push rbp",
    ".seh_pushreg rbp",
    "push rbx",
    ".seh_pushreg rbx",
    "push rdi",
    ".seh_pushreg rdi",
    "push rsi",
    ".seh_pushreg rsi",
    "push r12",
    ".seh_pushreg r12",
    "push r13",
    ".seh_pushreg r13",
    "push r14",
    ".seh_pushreg r14",
    "push r15",
    ".seh_pushreg r15",
    "sub rsp, 232",
    ".seh_stackalloc 232",
    "movaps [rsp + 32], xmm6",
    ".seh_savexmm xmm6, 32",
    "movaps [rsp + 48], xmm7",
    ".seh_savexmm xmm7, 48",
    "movaps [rsp + 64], xmm8",
    ".seh_savexmm xmm8, 64",
    "movaps [rsp + 80], xmm9",
    ".seh_savexmm xmm9, 80",
    "movaps [rsp + 96], xmm10",
    ".seh_savexmm xmm10, 96",
    "movaps [rsp + 112], xmm11",
    ".seh_savexmm xmm11, 112",
    "movaps [rsp + 128], xmm12",
    ".seh_savexmm xmm12, 128",
    "movaps [rsp + 144], xmm13",
    ".seh_savexmm xmm13, 144",
    "movaps [rsp + 160], xmm14",
    ".seh_savexmm xmm14, 160",
    "movaps [rsp + 176], xmm15",
    ".seh_savexmm xmm15, 176",
    "lea rbp, [rsp + 224]",
    ".seh_setframe rbp, 224",
    ".seh_endprologue",
    // The fifth argument: above 232 bytes, 8 registers, the return address
    // and the caller's 32 bytes.
    "mov r10, [rsp + 336]",
    "mov [rbp - 32], r9",
    "mov [rbp - 24], r10",
    "mov rax, [r10]",
    "mov [rbp - 16], rax",
    "lea rax, [rip + 2f]",
    "mov [rbp - 8], rax",
    "mov [r10], rbp",
    "mov rax, rcx",
    "mov rcx, rdx",
    "mov rdx, r8",
    "call rax",
    "mov rdx, [rbp - 32]",
    "mov [rdx], rax",
    "xor eax, eax",
    "jmp 3f",
    "2:",
    "mov eax, 1",
    "3:",
    "mov rcx, [rbp - 24]",
    "mov rdx, [rbp - 16]",
    "mov [rcx], rdx",
    "movaps xmm6, [rsp + 32]",
    "movaps xmm7, [rsp + 48]",
    "movaps xmm8, [rsp + 64]",
    "movaps xmm9, [rsp + 80]",
    "movaps xmm10, [rsp + 96]",
    "movaps xmm11, [rsp + 112]",
    "movaps xmm12, [rsp + 128]",
    "movaps xmm13, [rsp + 144]",
    "movaps xmm14, [rsp + 160]",
    "movaps xmm15, [rsp + 176]",
    "lea rsp, [rbp + 8]",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rsi",
    "pop rdi",
    "pop rbx",
    "pop rbp",
    "ret",
    ".seh_endproc",
);

/// Goes on at `pc` with these stack and frame pointers. Every other
/// register is free there.
pub unsafe fn resume(pc: usize, sp: usize, fp: usize) -> ! {
    // SAFETY: the caller passes a frame that expects exactly this.
    unsafe {
        asm!(
            "mov rsp, rcx",
            "mov rbp, rdx",
            "jmp rax",
            in("rcx") sp,
            in("rdx") fp,
            in("rax") pc,
            options(noreturn),
        )
    }
}
