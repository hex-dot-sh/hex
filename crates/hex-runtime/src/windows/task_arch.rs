//! `task::arch` for Windows x86-64: arguments in rcx and rdx, above 32
//! bytes the callee may use.

use std::arch::naked_asm;

use crate::task::{header_of, region_of, STACK_ALIGN, STACK_FLOOR};

/// The callee-saved registers of Windows (rbx, rbp, rdi, rsi, r12–r15,
/// xmm6–xmm15), MXCSR and the x87 control word, and the limits of the
/// stack in the thread's block: its end (gs:[0x8]), the lowest committed
/// byte (gs:[0x10]) and its start (gs:[0x1478]). The kernel grows the stack
/// by them, and the unwinder refuses frames outside them.
#[unsafe(naked)]
pub unsafe extern "C" fn hex_switch(from: *mut *mut u8, to: *mut u8) {
    naked_asm!(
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
    )
}

/// Where a new task's first switch returns: `entry` is in r12 and its
/// argument in r13. The stack is 16-byte aligned here, as a call needs.
#[unsafe(naked)]
unsafe extern "C" fn trampoline() {
    naked_asm!("sub rsp, 32", "mov rcx, r13", "call r12", "ud2")
}

/// The frame `hex_switch` restores, below `top` (16-byte aligned), which is
/// where the header of the stack starts.
pub unsafe fn prepare(top: *mut u8, entry: *const u8, arg: *mut u8) -> *mut u8 {
    let base = region_of(top as usize);
    // SAFETY: the header `Stack::new` wrote.
    let limit = unsafe { (*header_of(top as usize)).limit };
    let mut words = [0u64; 34];
    words[0] = 0x1f80 | (0x037f << 32);
    // After 176 bytes, in the order `hex_switch` pops them: the limits,
    // r15, r14, r13, r12, rsi, rdi, rbx, rbp, and the return address.
    words[22] = (base + STACK_FLOOR) as u64;
    words[23] = limit as u64;
    words[24] = (base + STACK_ALIGN) as u64;
    words[27] = arg as u64;
    words[28] = entry as u64;
    words[33] = trampoline as *const () as u64;
    // SAFETY: the caller gives room for the frame below `top`. 64 bytes of
    // zeros stay above it, where a walk of the stack ends.
    unsafe {
        let above = top.sub(64);
        above.write_bytes(0, 64);
        let sp = above.cast::<u64>().sub(words.len());
        sp.copy_from_nonoverlapping(words.as_ptr(), words.len());
        sp.cast()
    }
}
