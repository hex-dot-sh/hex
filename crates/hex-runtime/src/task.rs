//! Task stacks and switching between tasks (reference §12, D43, T62).
//!
//! Each task runs on its own stack: 1 MB of virtual memory with a guard
//! page below it, so the system backs only the pages the task touches and
//! running off the end faults instead of writing over other memory. D46
//! adds a check against [`Stack::limit`] at the start of every function, so
//! a deep recursion panics before it reaches the guard page.
//!
//! Switching saves the callee-saved registers on the current stack, stores
//! the stack pointer, and loads the other task's (`hex_switch`, written in
//! assembly for x86-64 and aarch64). A new stack starts with the frame that
//! switch would have saved, returning into a trampoline that calls the
//! task's entry function.
//!
//! [`Local`] runs tasks on the current thread, one at a time, until they
//! finish; each [`yield_now`] lets the next one run. The M:N scheduler of
//! T64 builds on the same stacks and switch.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::ptr;

/// The stack each task reserves (reference §12).
pub const STACK_SIZE: usize = 1 << 20;

/// A task's stack: `size` usable bytes above one guard page that may not
/// be read or written.
pub struct Stack {
    /// The start of the mapping: the guard page.
    base: *mut u8,
    /// The whole mapping, guard page included.
    len: usize,
    guard: usize,
}

impl Stack {
    /// Reserves `size` bytes, rounded up to whole pages, and a guard page.
    pub fn new(size: usize) -> io::Result<Stack> {
        let page = page_size();
        let size = size.div_ceil(page) * page;
        let len = size + page;
        // MAP_NORESERVE: Linux would otherwise count the whole megabyte
        // against overcommit for every task, though few pages are used.
        #[cfg(target_os = "linux")]
        let flags = libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_NORESERVE | libc::MAP_STACK;
        #[cfg(not(target_os = "linux"))]
        let flags = libc::MAP_PRIVATE | libc::MAP_ANON;
        // SAFETY: a fresh anonymous mapping; no existing memory is touched.
        let base = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                flags,
                -1,
                0,
            )
        };
        if base == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let base = base.cast::<u8>();
        // SAFETY: the first page of the mapping made above.
        if unsafe { libc::mprotect(base.cast(), page, libc::PROT_NONE) } != 0 {
            let error = io::Error::last_os_error();
            // SAFETY: the mapping made above, not used by anyone else.
            unsafe { libc::munmap(base.cast(), len) };
            return Err(error);
        }
        Ok(Stack {
            base,
            len,
            guard: page,
        })
    }

    /// One past the highest usable byte: stacks grow down from here.
    pub fn top(&self) -> *mut u8 {
        // SAFETY: the end of the mapping, which is one allocation.
        unsafe { self.base.add(self.len) }
    }

    /// The lowest usable byte, just above the guard page.
    pub fn limit(&self) -> *mut u8 {
        // SAFETY: inside the mapping.
        unsafe { self.base.add(self.guard) }
    }

    /// The usable bytes.
    pub fn size(&self) -> usize {
        self.len - self.guard
    }
}

impl Drop for Stack {
    fn drop(&mut self) {
        // SAFETY: the mapping `new` made; no task runs on it any more.
        unsafe { libc::munmap(self.base.cast(), self.len) };
    }
}

fn page_size() -> usize {
    // SAFETY: sysconf has no preconditions.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    usize::try_from(page).unwrap_or(4096)
}

/// The entry of a task: called once with its argument, on its own stack.
/// It must never return; it ends by switching away for good.
pub type Entry = extern "C" fn(*mut u8) -> !;

/// The stack pointer of a fresh `stack`, as if `hex_switch` had saved a
/// context there: switching to it calls `entry(arg)`.
///
/// # Safety
///
/// `stack` must outlive every switch to the returned pointer, and `entry`
/// must not return.
pub unsafe fn prepare(stack: &Stack, entry: Entry, arg: *mut u8) -> *mut u8 {
    let top = (stack.top() as usize) & !15;
    // SAFETY: the frame lies within the top of `stack`, which is far larger.
    unsafe { arch::prepare(top as *mut u8, entry as *const u8, arg) }
}

/// Saves the current context into `*from` and continues the one at `to`.
/// Returns when something switches back to `*from`.
///
/// # Safety
///
/// `to` must come from [`prepare`] or an earlier save, on a stack that is
/// still alive, and nothing else may run on it.
pub unsafe fn switch(from: *mut *mut u8, to: *mut u8) {
    // SAFETY: as the caller promises.
    unsafe { arch::hex_switch(from, to) }
}

#[cfg(target_arch = "x86_64")]
mod arch {
    use std::arch::naked_asm;

    /// The callee-saved registers of System V (rbx, rbp, r12–r15), and
    /// MXCSR and the x87 control word, which a callee must keep too.
    #[unsafe(naked)]
    pub unsafe extern "C" fn hex_switch(from: *mut *mut u8, to: *mut u8) {
        naked_asm!(
            "push rbp",
            "push rbx",
            "push r12",
            "push r13",
            "push r14",
            "push r15",
            "sub rsp, 8",
            "stmxcsr [rsp]",
            "fnstcw [rsp + 4]",
            "mov [rdi], rsp",
            "mov rsp, rsi",
            "ldmxcsr [rsp]",
            "fldcw [rsp + 4]",
            "add rsp, 8",
            "pop r15",
            "pop r14",
            "pop r13",
            "pop r12",
            "pop rbx",
            "pop rbp",
            "ret",
        )
    }

    /// Where a new task's first switch returns: `entry` is in r12 and its
    /// argument in r13. The stack is 16-byte aligned here, as a call needs.
    #[unsafe(naked)]
    unsafe extern "C" fn trampoline() {
        naked_asm!("mov rdi, r13", "call r12", "ud2")
    }

    /// The frame `hex_switch` restores, below `top` (16-byte aligned).
    pub unsafe fn prepare(top: *mut u8, entry: *const u8, arg: *mut u8) -> *mut u8 {
        let frame = top.cast::<u64>();
        // From the stack pointer up: MXCSR and the control word, r15, r14,
        // r13, r12, rbx, rbp, and the return address.
        let words: [u64; 8] = [
            0x1f80 | (0x037f << 32),
            0,
            0,
            arg as u64,
            entry as u64,
            0,
            0,
            trampoline as *const () as u64,
        ];
        // SAFETY: the caller gives room for the frame below `top`.
        unsafe {
            let sp = frame.sub(words.len());
            for (i, word) in words.iter().enumerate() {
                sp.add(i).write(*word);
            }
            sp.cast()
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod arch {
    use std::arch::naked_asm;

    /// The callee-saved registers of AAPCS64: x19–x28, the frame pointer,
    /// the link register, and the low halves of v8–v15. x18 is left alone:
    /// Apple reserves it.
    #[unsafe(naked)]
    pub unsafe extern "C" fn hex_switch(from: *mut *mut u8, to: *mut u8) {
        naked_asm!(
            "sub sp, sp, #160",
            "stp x19, x20, [sp, #0]",
            "stp x21, x22, [sp, #16]",
            "stp x23, x24, [sp, #32]",
            "stp x25, x26, [sp, #48]",
            "stp x27, x28, [sp, #64]",
            "stp x29, x30, [sp, #80]",
            "stp d8, d9, [sp, #96]",
            "stp d10, d11, [sp, #112]",
            "stp d12, d13, [sp, #128]",
            "stp d14, d15, [sp, #144]",
            "mov x2, sp",
            "str x2, [x0]",
            "mov sp, x1",
            "ldp x19, x20, [sp, #0]",
            "ldp x21, x22, [sp, #16]",
            "ldp x23, x24, [sp, #32]",
            "ldp x25, x26, [sp, #48]",
            "ldp x27, x28, [sp, #64]",
            "ldp x29, x30, [sp, #80]",
            "ldp d8, d9, [sp, #96]",
            "ldp d10, d11, [sp, #112]",
            "ldp d12, d13, [sp, #128]",
            "ldp d14, d15, [sp, #144]",
            "add sp, sp, #160",
            "ret",
        )
    }

    /// Where a new task's first switch returns: `entry` is in x19 and its
    /// argument in x20.
    #[unsafe(naked)]
    unsafe extern "C" fn trampoline() {
        naked_asm!("mov x0, x20", "blr x19", "brk #1")
    }

    /// The frame `hex_switch` restores, below `top` (16-byte aligned).
    pub unsafe fn prepare(top: *mut u8, entry: *const u8, arg: *mut u8) -> *mut u8 {
        let mut words = [0u64; 20];
        words[0] = entry as u64; // x19
        words[1] = arg as u64; // x20
        words[10] = 0; // x29: the end of the frame-pointer chain
        words[11] = trampoline as *const () as u64; // x30
                                                    // SAFETY: the caller gives room for the frame below `top`.
        unsafe {
            let sp = top.cast::<u64>().sub(words.len());
            for (i, word) in words.iter().enumerate() {
                sp.add(i).write(*word);
            }
            sp.cast()
        }
    }
}

/// A task of [`Local`]: its stack, its saved stack pointer while it waits,
/// and the work it has left.
struct Task {
    stack: Stack,
    sp: *mut u8,
    work: Option<Box<dyn FnOnce()>>,
    done: bool,
    /// A Rust panic in the work, carried back to [`Local::run`].
    panic: Option<Box<dyn std::any::Any + Send>>,
}

/// Tasks taking turns on the current thread.
pub struct Local {
    ready: VecDeque<Box<Task>>,
}

/// What the running task needs to switch back: where the scheduler's
/// stack pointer is saved, and the task itself.
#[derive(Clone, Copy)]
struct Running {
    scheduler: *mut *mut u8,
    task: *mut Task,
}

thread_local! {
    static RUNNING: Cell<Option<Running>> = const { Cell::new(None) };
    // Boxed: a task's stack holds a pointer to it, so it must not move.
    #[allow(clippy::vec_box)]
    static SPAWNED: RefCell<Vec<Box<Task>>> = const { RefCell::new(Vec::new()) };
}

impl Default for Local {
    fn default() -> Self {
        Self::new()
    }
}

impl Local {
    pub fn new() -> Local {
        Local {
            ready: VecDeque::new(),
        }
    }

    /// Adds a task that runs `work` on a stack of its own.
    pub fn spawn(&mut self, work: impl FnOnce() + 'static) -> io::Result<()> {
        self.ready.push_back(new_task(Box::new(work))?);
        Ok(())
    }

    /// Runs the tasks in turn until all of them finish, including the ones
    /// they spawn. A Rust panic in a task is raised here once it ends.
    pub fn run(&mut self) {
        while let Some(mut task) = self.ready.pop_front() {
            let mut scheduler: *mut u8 = ptr::null_mut();
            let running = Running {
                scheduler: &mut scheduler,
                task: &mut *task,
            };
            let outer = RUNNING.with(|r| r.replace(Some(running)));
            // SAFETY: `task.sp` was prepared or saved on `task.stack`, which
            // lives in `task` for the whole switch; `scheduler` stays alive
            // until the task switches back to it.
            unsafe { switch(&mut scheduler, task.sp) };
            RUNNING.with(|r| r.set(outer));
            SPAWNED.with(|s| self.ready.extend(s.borrow_mut().drain(..)));
            if let Some(panic) = task.panic.take() {
                resume_unwind(panic);
            }
            if !task.done {
                self.ready.push_back(task);
            }
        }
    }
}

fn new_task(work: Box<dyn FnOnce()>) -> io::Result<Box<Task>> {
    let stack = Stack::new(STACK_SIZE)?;
    let mut task = Box::new(Task {
        stack,
        sp: ptr::null_mut(),
        work: Some(work),
        done: false,
        panic: None,
    });
    let arg: *mut Task = &mut *task;
    // SAFETY: the stack lives in the boxed task, which is never moved out
    // of its box while it can run, and `task_entry` never returns.
    task.sp = unsafe { prepare(&task.stack, task_entry, arg.cast()) };
    Ok(task)
}

/// Adds a task from inside a running task; it starts after this one
/// yields or ends.
pub fn spawn(work: impl FnOnce() + 'static) -> io::Result<()> {
    let task = new_task(Box::new(work))?;
    SPAWNED.with(|s| s.borrow_mut().push(task));
    Ok(())
}

/// Lets the other tasks run; this one continues after them.
pub fn yield_now() {
    let Some(running) = RUNNING.with(Cell::get) else {
        return;
    };
    // SAFETY: `running.task` is this task and `running.scheduler` holds the
    // context `run` saved for it; `run` switches back here later.
    unsafe { switch(&mut (*running.task).sp, *running.scheduler) };
}

extern "C" fn task_entry(arg: *mut u8) -> ! {
    let task = arg.cast::<Task>();
    // SAFETY: `arg` is the task `new_task` prepared, alive while it runs.
    let work = unsafe { (*task).work.take() };
    if let Some(work) = work {
        // A panic must not unwind into the trampoline, which has no frame
        // to unwind through.
        if let Err(panic) = catch_unwind(AssertUnwindSafe(work)) {
            // SAFETY: as above.
            unsafe { (*task).panic = Some(panic) };
        }
    }
    let Some(running) = RUNNING.with(Cell::get) else {
        std::process::abort();
    };
    // SAFETY: as above; `run` drops the task after this last switch, and
    // nothing switches back to it.
    unsafe {
        (*task).done = true;
        let mut unused: *mut u8 = ptr::null_mut();
        switch(&mut unused, *running.scheduler);
    }
    std::process::abort()
}
