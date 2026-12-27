//! Windows x64: arguments in rcx, rdx, r8 and r9 above 32 bytes the callee
//! may use; rbx, rbp, rdi, rsi, r12–r15 and xmm6–xmm15 kept by a callee.

use std::arch::global_asm;

extern "C" {
    /// Saves this stack in `from` and goes on at `to`.
    pub fn probe_switch(from: *mut *mut u8, to: *mut u8);
    fn probe_trampoline();
    fn probe_resume(pc: usize, sp: usize, fp: usize) -> !;
}

extern "C-unwind" {
    /// Calls `f(a, b)`, stores its result and returns 0; or returns 1 when
    /// the call unwound. `entry` holds this frame meanwhile.
    pub fn probe_enter(f: *const (), a: u64, b: u64, result: *mut u64, entry: *mut usize) -> u8;
    /// Calls `f` with values made from `seed` in every register a callee
    /// must keep; 1 when they are all still there.
    pub fn probe_keeps(seed: u64, f: extern "C-unwind" fn()) -> u8;
}

// The limits of the stack are in the thread's block (gs:[0x8], gs:[0x10],
// and gs:[0x1478] for its lowest address). Windows' unwinder refuses frames
// outside them, so they move with the stack.
global_asm!(
    ".text",
    ".p2align 4",
    ".globl probe_switch",
    "probe_switch:",
    "push rbp",
    "push rbx",
    "push rdi",
    "push rsi",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "push qword ptr gs:[0x8]",
    "push qword ptr gs:[0x10]",
    "push qword ptr gs:[0x1478]",
    "sub rsp, 176",
    "stmxcsr [rsp]",
    "fnstcw [rsp + 4]",
    "movaps [rsp + 16], xmm6",
    "movaps [rsp + 32], xmm7",
    "movaps [rsp + 48], xmm8",
    "movaps [rsp + 64], xmm9",
    "movaps [rsp + 80], xmm10",
    "movaps [rsp + 96], xmm11",
    "movaps [rsp + 112], xmm12",
    "movaps [rsp + 128], xmm13",
    "movaps [rsp + 144], xmm14",
    "movaps [rsp + 160], xmm15",
    "mov [rcx], rsp",
    "mov rsp, rdx",
    "ldmxcsr [rsp]",
    "fldcw [rsp + 4]",
    "movaps xmm6, [rsp + 16]",
    "movaps xmm7, [rsp + 32]",
    "movaps xmm8, [rsp + 48]",
    "movaps xmm9, [rsp + 64]",
    "movaps xmm10, [rsp + 80]",
    "movaps xmm11, [rsp + 96]",
    "movaps xmm12, [rsp + 112]",
    "movaps xmm13, [rsp + 128]",
    "movaps xmm14, [rsp + 144]",
    "movaps xmm15, [rsp + 160]",
    "add rsp, 176",
    "pop qword ptr gs:[0x1478]",
    "pop qword ptr gs:[0x10]",
    "pop qword ptr gs:[0x8]",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rsi",
    "pop rdi",
    "pop rbx",
    "pop rbp",
    "ret",
    // Where a new task's first switch returns, with its entry in r12 and
    // the argument in r13.
    "probe_trampoline:",
    "sub rsp, 32",
    "mov rcx, r13",
    "call r12",
    "ud2",
    "probe_resume:",
    "mov rsp, rdx",
    "mov rbp, r8",
    "jmp rcx",
);

// The `.seh` lines are what the unwinder reads, as `.cfi` elsewhere. From
// rbp: the result, the entry, the entry before, and where an unwind goes on.
global_asm!(
    ".text",
    ".p2align 4",
    ".globl probe_enter",
    ".def probe_enter; .scl 2; .type 32; .endef",
    ".seh_proc probe_enter",
    "probe_enter:",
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
    "lea rbp, [rsp + 192]",
    ".seh_setframe rbp, 192",
    ".seh_endprologue",
    // The fifth argument: above 232 bytes, 8 registers, the return address
    // and the caller's 32 bytes.
    "mov r10, [rsp + 336]",
    "mov [rbp], r9",
    "mov [rbp + 8], r10",
    "mov rax, [r10]",
    "mov [rbp + 16], rax",
    "lea rax, [rip + 2f]",
    "mov [rbp + 24], rax",
    "mov [r10], rbp",
    "mov rax, rcx",
    "mov rcx, rdx",
    "mov rdx, r8",
    "call rax",
    "mov rdx, [rbp]",
    "mov [rdx], rax",
    "xor eax, eax",
    "jmp 3f",
    "2:",
    "mov eax, 1",
    "3:",
    "mov rcx, [rbp + 8]",
    "mov rdx, [rbp + 16]",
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
    "lea rsp, [rbp + 40]",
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

macro_rules! keeps {
    ($(($at:literal, $reg:literal)),*; $(($xat:literal, $xmm:literal)),*) => {
        global_asm!(
            ".text",
            ".p2align 4",
            ".globl probe_keeps",
            "probe_keeps:",
            "push rbp",
            "push rbx",
            "push rdi",
            "push rsi",
            "push r12",
            "push r13",
            "push r14",
            "push r15",
            "sub rsp, 216",
            $(concat!("movaps [rsp + ", $xat, "], ", $xmm),)*
            "mov [rsp + 200], rcx",
            $(concat!("lea ", $reg, ", [rcx + ", $at, "]"),)*
            $(
                concat!("lea rax, [rcx + ", $xat, "]"),
                concat!("movq ", $xmm, ", rax"),
            )*
            "call rdx",
            "mov rcx, [rsp + 200]",
            "xor r8d, r8d",
            $(
                concat!("lea rax, [rcx + ", $at, "]"),
                concat!("xor rax, ", $reg),
                "or r8, rax",
            )*
            $(
                concat!("lea rax, [rcx + ", $xat, "]"),
                concat!("movq r9, ", $xmm),
                "xor rax, r9",
                "or r8, rax",
            )*
            "xor eax, eax",
            "test r8, r8",
            "sete al",
            $(concat!("movaps ", $xmm, ", [rsp + ", $xat, "]"),)*
            "add rsp, 216",
            "pop r15",
            "pop r14",
            "pop r13",
            "pop r12",
            "pop rsi",
            "pop rdi",
            "pop rbx",
            "pop rbp",
            "ret",
        );
    };
}

keeps!(
    ("1", "rbx"), ("2", "rbp"), ("3", "rdi"), ("4", "rsi"),
    ("5", "r12"), ("6", "r13"), ("7", "r14"), ("8", "r15");
    ("32", "xmm6"), ("48", "xmm7"), ("64", "xmm8"), ("80", "xmm9"), ("96", "xmm10"),
    ("112", "xmm11"), ("128", "xmm12"), ("144", "xmm13"), ("160", "xmm14"), ("176", "xmm15")
);

/// The frame `probe_switch` restores on a new stack: `low` is its lowest
/// address, `limit` the lowest that may be used, and `top` its end.
pub unsafe fn prepare(
    low: *mut u8,
    limit: *mut u8,
    top: *mut u8,
    entry: *const u8,
    arg: *mut u8,
) -> *mut u8 {
    let words: [u64; 34] = {
        let mut words = [0; 34];
        words[0] = 0x1f80 | (0x037f << 32);
        // After 176 bytes, in the order `probe_switch` pops them.
        words[22] = low as u64;
        words[23] = limit as u64;
        words[24] = top as u64;
        words[27] = arg as u64;
        words[28] = entry as u64;
        words[33] = probe_trampoline as *const () as u64;
        words
    };
    // SAFETY: the caller's stack is larger than this. 64 bytes of zeros
    // stay above, where a walk of the stack ends.
    unsafe {
        let sp = top.sub(64).cast::<u64>().sub(words.len());
        sp.copy_from_nonoverlapping(words.as_ptr(), words.len());
        sp.cast()
    }
}

/// Goes on in the `probe_enter` whose frame pointer is `entry`, as if its
/// call unwound.
pub unsafe fn back_to_enter(entry: usize) -> ! {
    // SAFETY: as the caller promises.
    unsafe { probe_resume(*((entry + 24) as *const usize), entry - 192, entry) }
}
