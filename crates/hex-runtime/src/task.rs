//! Task stacks and switching between tasks (reference §12, D43, T62).
//!
//! Each task runs on its own stack: 1 MB of virtual memory with a guard
//! below it, so the system backs only the pages the task touches and
//! running off the end faults instead of writing over other memory. The
//! stack sits in a region aligned to [`STACK_ALIGN`] that ends with the
//! task's [`TaskHeader`], so compiled code finds both from its stack
//! pointer: every function checks it still has [`RED_ZONE`] bytes (D46),
//! and every function entry and loop round counts down the task's budget
//! (D30). The stack grows down from just below the header, so a task that
//! never goes deep holds a single page, header and frames together: a
//! server holds a few tasks for each connection that waits.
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

use std::cell::{Cell, RefCell, UnsafeCell};
use std::collections::VecDeque;
use std::io;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::ptr;

use crate::sync::atomic::{AtomicU8, Ordering};
use crate::sync::locals;
#[cfg(feature = "loom")]
use crate::sync::Alive;

/// The stack each task reserves (reference §12).
pub const STACK_SIZE: usize = 1 << 20;

/// Every task's region starts at a multiple of this, so compiled code finds
/// the region from its stack pointer alone (`sp | (STACK_ALIGN - 1)` is its
/// last byte), with no thread-local state, on whatever thread runs the task
/// (T63).
pub const STACK_ALIGN: usize = 2 << 20;

/// The region, from its end: [`STACK_SIZE`] bytes that hold the
/// [`TaskHeader`] in their last `HEADER_SIZE` bytes and the stack below it,
/// then a guard down to the region's start. The offsets are constants the
/// compiler uses; the floor stays a multiple of 64 KB, so the check at
/// each function's entry compares with an immediate (D46).
pub const HEADER_SIZE: usize = 128;
/// Where the header is, from the start of its region.
pub const HEADER_AT: usize = STACK_ALIGN - HEADER_SIZE;
/// The lowest usable byte of a stack, from the start of its region.
pub const STACK_FLOOR: usize = STACK_ALIGN - STACK_SIZE;

/// The bytes at the start of a region that may not be touched: all below
/// the stack. Windows guards its stacks itself.
#[cfg(all(unix, not(feature = "asan")))]
const GUARD: usize = STACK_FLOOR;
/// Less of them under AddressSanitizer (D421): the runtime's functions then
/// have frames several times larger, for which [`RED_ZONE`], a constant in
/// compiled code, is not enough.
#[cfg(all(unix, feature = "asan"))]
const GUARD: usize = 64 << 10;

/// The room a function may still need when it starts (D46): its frame,
/// the frame of a small function it calls that has no check of its own
/// because it calls nothing (T197), and the runtime functions they reach.
/// A function entered with less panics with `stack overflow` instead of
/// reaching the guard page.
pub const RED_ZONE: usize = 64 << 10;

/// A function whose frame is larger than this touches the stack once in
/// every so many bytes before it uses it (D428). Its frame may be larger
/// than [`RED_ZONE`], so its own check comes too late; it then touches the
/// guard, however large it is, and [`crate::signal`] ends the program.
pub const PROBE_STEP: usize = RED_ZONE;

/// A stack pointer whose offset in its region is below this has overflowed.
pub const STACK_CHECK: usize = STACK_FLOOR + RED_ZONE;

/// The function entries and loop rounds a task runs before it lets others
/// run (D30), like reductions in BEAM. Fewer when they take longer than
/// [`TURN`], more beside tasks that run for longer than that takes
/// ([`Turn`]).
pub const BUDGET: i64 = 20_000;

/// The same of a task's first turn, as nothing is known yet of how long its
/// rounds take.
const FIRST_TURN: i64 = 2_000;

/// A task gets its budget in pieces of at most this many rounds, and looks
/// at the time between two: rounds that were quick may be slow from here on.
const PIECE: i64 = 4_000;

/// Its first piece; each after it is twice as large, up to [`PIECE`].
pub const FIRST_BUDGET: i64 = if RESTLESS { 0 } else { 64 };

/// Whether a turn is over at every function entry and loop round, for the
/// tests that a task may let others run there, and go on in another thread,
/// wherever that is (the feature `restless`, D482).
const RESTLESS: bool = cfg!(feature = "restless");

/// About the longest that a task should run before it lets others run, in
/// nanoseconds: a round may be a call that goes over a long text.
pub(crate) const TURN: u64 = 10_000_000;

/// The fewest rounds of a turn.
const FEWEST: i64 = 16;

/// How long the turns of a task take, by which each gets its budget.
pub(crate) struct Turn {
    /// The budget of a whole turn.
    rounds: i64,
    /// What it has not been given of it yet, beside what its header says.
    left: i64,
    /// The size of the last piece.
    piece: i64,
    /// Both together as the task went on last.
    had: i64,
    /// When that was ([`ticks`]); 0 before its first turn.
    pub(crate) since: u64,
    /// How long the turn may go on, in nanoseconds, though its rounds are
    /// spent: a task waits for the next one until each of the others has had
    /// one, so beside tasks with long steps, turns of a few microseconds
    /// would have it wait again and again for little (D484).
    at_least: u64,
    /// The task lets others run as its budget is spent, so it goes behind
    /// those that were woken meanwhile ([`crate::sched`]).
    pub(crate) spent: bool,
    /// How long its turns took since it last waited, before this one, in
    /// nanoseconds.
    ran: u64,
    /// Whether it did not wait since the last turn.
    goes_on: bool,
}

impl Turn {
    fn first() -> Turn {
        Turn {
            rounds: FIRST_TURN,
            left: FIRST_TURN - FIRST_BUDGET,
            piece: FIRST_BUDGET,
            had: FIRST_TURN,
            since: 0,
            at_least: 0,
            spent: false,
            ran: 0,
            goes_on: false,
        }
    }

    /// How long ago the task went on, by the time `now`.
    pub(crate) fn took(&self, now: u64) -> u64 {
        match self.since {
            0 => 0,
            since => now.saturating_sub(since),
        }
    }

    /// The turn is over at `now`, and the task goes on in another: gives how
    /// long it has run since it last waited.
    pub(crate) fn goes_on_later(&mut self, now: u64) -> u64 {
        self.goes_on = true;
        self.ran = self.ran.saturating_add(self.took(now));
        self.ran
    }

    /// What the header had is spent, down to `budget`, below zero: gives
    /// what it has from now on. The turn is over if `spent` says so then; not
    /// for its rounds while the task is `alone`, as nobody waits for its end.
    fn more(&mut self, budget: i64, now: u64, alone: impl FnOnce() -> bool) -> i64 {
        if RESTLESS {
            self.spent = true;
            return 0;
        }
        let took = self.took(now);
        self.left += budget;
        if self.left <= 0 && (took < self.at_least || (took < TURN && alone())) {
            self.rounds = self.after(self.had - self.left, took);
            self.had += self.rounds - self.left;
            self.left = self.rounds;
        } else if self.left <= 0 || took >= TURN {
            self.rounds = self.after(self.had - self.left, took);
            self.left = self.rounds;
            self.had = self.rounds;
            self.spent = true;
        }
        self.piece = (self.piece * 2).min(PIECE);
        let piece = self.left.min(self.piece);
        self.left -= piece;
        piece
    }

    /// The budget of a turn after one that ran `ran` rounds in `took`.
    fn after(&self, ran: i64, took: u64) -> i64 {
        if took > TURN {
            let share = TURN as f64 / took as f64;
            return ((ran as f64 * share) as i64).clamp(FEWEST, self.rounds);
        }
        // Not after a turn that was short as the task waited in it.
        if took < TURN / 2 && ran >= self.rounds / 2 {
            return (self.rounds * 2).min(BUDGET);
        }
        self.rounds
    }
}

/// What compiled code reads and writes at the start of a task's region.
#[repr(C)]
pub struct TaskHeader {
    /// Counts down at every function entry and loop round; below zero the
    /// code calls [`hex_preempt`]. The monitor of the scheduler takes it
    /// from a task that runs for long, from its own thread.
    pub budget: std::sync::atomic::AtomicI64,
    /// The frame of the innermost `hex_enter` on this stack, where an
    /// unwinding panic stops (D22); 0 when Hex code is not running.
    pub entry: usize,
    /// The panic this task is unwinding for; null otherwise, and while it
    /// unwinds because it was cancelled (T69).
    pub failure: *mut crate::panic::Failure,
    /// The scope the running code belongs to (T68, T69): the `Task.scope`
    /// or `Task.timeout` it runs in, or the scope a task was spawned in;
    /// null for `main` outside them. Whoever sets it holds the scope.
    pub scope: *const crate::scope::Scope,
    /// The innermost arena the task allocates in (T87, D65); null when it
    /// allocates on the heap.
    pub arena: *mut crate::arena::Arena,
    /// The tag of that arena's objects, as the top half of their `size`
    /// ([`crate::arena`]); 0 without one. Compiled code reads it: only an
    /// object with this tag can change in place.
    pub arena_tag: u64,
    /// The pool of the thread the task runs on ([`crate::pool`]), set each
    /// time it starts to; compiled code takes new objects from it.
    pub pool: *mut crate::pool::Pool,
    /// Whether the running code takes something or gives it back, which is
    /// not left halfway: cancelled, it stops only where it waits, not at a
    /// preemption point ([`crate::scope::hex_task_steady`]).
    pub steady: bool,
    /// Where a release build puts the arguments of a call for which there
    /// is no register, up to [`ARGS`] of them: memory of the thread the task
    /// runs on, set as it goes on ([`resume`]). The function called takes
    /// them out before it does anything else, so no other use of it comes
    /// between.
    ///
    /// On Windows it is the lowest committed byte of the stack, below which
    /// it grows (`windows::stack`), while no task runs on it.
    pub args: *mut u64,
}

const _: () = assert!(std::mem::size_of::<TaskHeader>() <= HEADER_SIZE);

/// Where [`TaskHeader::budget`] is, which compiled code reads and writes.
pub const BUDGET_AT: usize = std::mem::offset_of!(TaskHeader, budget);
/// Where [`TaskHeader::arena_tag`] is, which compiled code reads.
pub const ARENA_TAG: usize = std::mem::offset_of!(TaskHeader, arena_tag);
/// Where [`TaskHeader::args`] is, which compiled code reads.
pub const ARGS_AT: usize = std::mem::offset_of!(TaskHeader, args);
/// How many arguments have room at [`TaskHeader::args`].
pub const ARGS: usize = 8 << 10;

/// Where [`TaskHeader::pool`] is, which compiled code reads.
pub const POOL: usize = std::mem::offset_of!(TaskHeader, pool);

/// Where compiled code finds the field of the header at `offset` (such as
/// [`ARENA_TAG`]): from the region's last byte, `sp | (STACK_ALIGN - 1)`,
/// as one instruction takes it.
pub const fn header_field(offset: usize) -> i32 {
    offset as i32 - (HEADER_SIZE as i32 - 1)
}

/// The start of the region of the task whose stack holds `address`.
pub fn region_of(address: usize) -> usize {
    address & !(STACK_ALIGN - 1)
}

/// The header of the task whose stack holds `address`.
pub fn header_of(address: usize) -> *mut TaskHeader {
    (region_of(address) + HEADER_AT) as *mut TaskHeader
}

/// The header of the running task, for a function called only from
/// compiled code, which runs on a task's stack.
#[inline(always)]
pub(crate) fn running_header() -> *mut TaskHeader {
    header_of(stack_pointer())
}

/// The stack pointer.
#[inline(always)]
fn stack_pointer() -> usize {
    let sp: usize;
    // SAFETY: reads a register.
    #[cfg(target_arch = "aarch64")]
    unsafe {
        std::arch::asm!("mov {}, sp", out(reg) sp, options(nomem, nostack, preserves_flags));
    }
    // SAFETY: as above.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        std::arch::asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags));
    }
    sp
}

/// A task's region: a guard that may not be read or written, then the
/// usable bytes of stack, then the header: [`STACK_SIZE`] bytes for both.
pub struct Stack {
    /// The start of the region, a multiple of [`STACK_ALIGN`].
    base: *mut u8,
}

/// The stacks of finished tasks a thread keeps for its next ones (T250,
/// D208): as they were left, so taking one makes no system call and
/// touches no new page.
pub const KEPT_HERE: usize = 8;

/// The stacks kept for every thread, once a thread keeps [`KEPT_HERE`]: a
/// worker whose tasks finish on other workers, such as one that accepts
/// connections, takes its stacks from here. One whose task went deeper than
/// the top [`KEPT_TOP`] bytes of its region loses the rest first, so these
/// hold little memory.
pub const KEPT_SHARED: usize = 64;

/// What a stack kept for every thread still holds: the end of its region,
/// with the header and the top of the stack, where most tasks stay. A
/// multiple of every page size.
pub const KEPT_TOP: usize = 64 << 10;

/// The region of a finished task's stack, kept for another task: its
/// guard still in place, its header and its stack as they were left.
/// Unmapped when dropped.
struct Kept(usize);

impl Drop for Kept {
    fn drop(&mut self) {
        // The copy ends, and its memory with it.
        if crate::system::is_copy_already() {
            return;
        }
        // SAFETY: as below; what is mapped there next is not a stack.
        #[cfg(feature = "asan")]
        unsafe {
            crate::asan::unpoison((self.0 + GUARD) as *const u8, STACK_ALIGN - GUARD)
        };
        #[cfg(not(feature = "loom"))]
        let _monitor = no_stack_goes();
        // SAFETY: a region `Stack::new` mapped; no task runs on it, and the
        // monitor, which writes to the header of one that does, is not at
        // it.
        unsafe {
            #[cfg(unix)]
            libc::munmap(self.0 as *mut libc::c_void, STACK_ALIGN);
            #[cfg(windows)]
            crate::windows::stack::unmap(self.0);
        }
    }
}

/// Held while a stack is unmapped, and by whoever writes to the header of a
/// task that runs on another thread: none is unmapped meanwhile.
#[cfg(not(feature = "loom"))]
pub(crate) fn no_stack_goes() -> std::sync::MutexGuard<'static, ()> {
    static GOING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    GOING.lock().unwrap_or_else(|e| e.into_inner())
}

thread_local! {
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
}

static SHARED_KEPT: std::sync::Mutex<Vec<Kept>> = std::sync::Mutex::new(Vec::new());

/// How many stacks are kept: by this thread, and for every thread.
pub fn kept_stacks() -> (usize, usize) {
    let here = KEPT.try_with(|kept| kept.borrow().len()).unwrap_or(0);
    (here, shared_kept().len())
}

fn shared_kept() -> std::sync::MutexGuard<'static, Vec<Kept>> {
    SHARED_KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// A kept region: this thread's own, or one kept for every thread.
fn take_kept() -> Option<Kept> {
    let here = KEPT
        .try_with(|kept| kept.try_borrow_mut().ok()?.pop())
        .ok()
        .flatten();
    here.or_else(|| shared_kept().pop())
}

/// Keeps the region of a stack whose task finished, or unmaps it when
/// enough are kept.
fn keep(region: Kept) {
    let region = match KEPT.try_with(|kept| match kept.try_borrow_mut() {
        Ok(mut kept) if kept.len() < KEPT_HERE => {
            kept.push(region);
            None
        }
        _ => Some(region),
    }) {
        Ok(None) => return,
        Ok(Some(region)) => region,
        // The thread is ending; the closure dropped the region.
        Err(_) => return,
    };
    if shared_kept().len() >= KEPT_SHARED {
        return;
    }
    // SAFETY: no task runs on the region.
    if unsafe { went_deep(region.0) } && !unsafe { shrink(region.0) } {
        return;
    }
    let mut shared = shared_kept();
    if shared.len() < KEPT_SHARED {
        shared.push(region);
    }
}

/// The bytes at the lower end of [`KEPT_TOP`] in which a deep task leaves
/// its traces.
#[cfg(unix)]
const TRACES: usize = 16 << 10;

/// Whether a task used the stack at `base` below its last [`KEPT_TOP`]
/// bytes: one that did wrote something just above there, which this clears.
/// Few tasks do, and giving pages back is a system call that took most of
/// the time of a small task. One whose frame spans all of [`TRACES`]
/// without a write goes unseen, and its pages stay until another is seen.
///
/// # Safety
///
/// As for [`shrink`].
#[cfg(unix)]
unsafe fn went_deep(base: usize) -> bool {
    let low = (base + STACK_ALIGN - KEPT_TOP) as *mut u64;
    // SAFETY: part of the region's stack; poisoned again below, as all of it
    // is between two tasks.
    #[cfg(feature = "asan")]
    unsafe {
        crate::asan::unpoison(low.cast(), TRACES)
    };
    // SAFETY: part of the region's stack, aligned, on which no task runs.
    let traces = unsafe { std::slice::from_raw_parts_mut(low, TRACES / 8) };
    let deep = traces.iter().fold(0, |all, word| all | *word) != 0;
    if deep {
        traces.fill(0);
    }
    // SAFETY: as above.
    #[cfg(feature = "asan")]
    unsafe {
        crate::asan::poison(low.cast(), TRACES)
    };
    deep
}

/// On Windows the pages past the first ones are committed as they are
/// reached, and each stack gives them back.
#[cfg(windows)]
unsafe fn went_deep(_base: usize) -> bool {
    true
}

/// Puts fresh pages in place of the stack below the last [`KEPT_TOP`]
/// bytes of the region at `base`: the memory a deep task touched goes back
/// to the system; the guard below and the page with the header stay. False
/// when the region is of no use then.
///
/// # Safety
///
/// `base` must be a region [`Stack::map`] made, on which no task runs.
#[cfg(unix)]
unsafe fn shrink(base: usize) -> bool {
    let low = base + STACK_FLOOR;
    let high = base + STACK_ALIGN - KEPT_TOP;
    // SAFETY: whole pages of the region's stack, above the guard and below
    // the header; no task runs on them.
    let fresh = unsafe {
        libc::mmap(
            low as *mut libc::c_void,
            high - low,
            libc::PROT_READ | libc::PROT_WRITE,
            map_flags() | libc::MAP_FIXED,
            -1,
            0,
        )
    };
    fresh != libc::MAP_FAILED
}

/// As on Unix, where the header then says how far the stack is committed.
#[cfg(windows)]
unsafe fn shrink(base: usize) -> bool {
    use crate::windows::stack;
    // SAFETY: as the caller promises; the header is committed.
    unsafe {
        (*((base + HEADER_AT) as *mut TaskHeader)).args = (base + stack::FRESH_LIMIT) as *mut u64;
        stack::shrink(base)
    }
}

#[cfg(unix)]
fn map_flags() -> libc::c_int {
    // MAP_NORESERVE: Linux would otherwise count the whole megabyte
    // against overcommit for every task, though few pages are used.
    #[cfg(target_os = "linux")]
    return libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_NORESERVE;
    #[cfg(not(target_os = "linux"))]
    return libc::MAP_PRIVATE | libc::MAP_ANON;
}

impl Stack {
    /// Reserves a region with [`STACK_SIZE`] bytes of stack and header:
    /// the region of a finished task's stack when one is kept (T250), or
    /// a fresh one. Its header starts afresh either way.
    pub fn new() -> io::Result<Stack> {
        let stack = match take_kept() {
            Some(region) => {
                let base = region.0 as *mut u8;
                std::mem::forget(region);
                Stack { base }
            }
            None => Stack::map()?,
        };
        // SAFETY: a region of this stack's own, which no task uses yet.
        #[cfg(feature = "asan")]
        unsafe {
            crate::asan::unpoison(stack.base.add(GUARD), STACK_ALIGN - GUARD)
        };
        #[cfg(not(windows))]
        let args = ptr::null_mut();
        // SAFETY: the header of a kept or a fresh stack.
        #[cfg(windows)]
        let args = unsafe { (*stack.header()).args };
        // SAFETY: the header is at the end of the region, readable and
        // writable.
        unsafe {
            stack.header().write(TaskHeader {
                budget: std::sync::atomic::AtomicI64::new(FIRST_BUDGET),
                entry: 0,
                failure: ptr::null_mut(),
                scope: ptr::null(),
                arena: ptr::null_mut(),
                arena_tag: 0,
                pool: ptr::null_mut(),
                steady: false,
                args,
            })
        };
        Ok(stack)
    }

    /// Maps a fresh region with its guard.
    #[cfg(windows)]
    fn map() -> io::Result<Stack> {
        let base = crate::windows::stack::map()?;
        let stack = Stack {
            base: base as *mut u8,
        };
        // SAFETY: the header of a fresh region, committed and zeroed.
        unsafe {
            (*stack.header()).args = (base + crate::windows::stack::FRESH_LIMIT) as *mut u64;
        }
        Ok(stack)
    }

    /// Maps a fresh region with its guard.
    #[cfg(unix)]
    fn map() -> io::Result<Stack> {
        let flags = map_flags();
        // Twice the alignment, so an aligned region fits inside; the rest is
        // given back below.
        let reserved = 2 * STACK_ALIGN;
        // SAFETY: a fresh anonymous mapping; no existing memory is touched.
        let start = unsafe {
            libc::mmap(
                ptr::null_mut(),
                reserved,
                libc::PROT_READ | libc::PROT_WRITE,
                flags,
                -1,
                0,
            )
        };
        if start == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let start = start as usize;
        let base = (start + STACK_ALIGN - 1) & !(STACK_ALIGN - 1);
        let end = base + STACK_ALIGN;
        // SAFETY: the parts of the mapping above that lie outside the
        // aligned region; nothing uses them.
        unsafe {
            if base > start {
                libc::munmap(start as *mut libc::c_void, base - start);
            }
            if start + reserved > end {
                libc::munmap(end as *mut libc::c_void, start + reserved - end);
            }
        }
        let stack = Stack {
            base: base as *mut u8,
        };
        // SAFETY: the guard, everything below the floor, lies inside the
        // region kept above; the floor is a multiple of every page size.
        let guarded = unsafe { libc::mprotect(base as *mut libc::c_void, GUARD, libc::PROT_NONE) };
        if guarded != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(stack)
    }

    /// The header at the end of the region.
    pub fn header(&self) -> *mut TaskHeader {
        // SAFETY: inside the region.
        unsafe { self.base.add(HEADER_AT).cast() }
    }

    /// One past the highest usable byte, where the header starts: stacks
    /// grow down from here.
    pub fn top(&self) -> *mut u8 {
        self.header().cast()
    }

    /// The lowest usable byte, just above the guard.
    pub fn limit(&self) -> *mut u8 {
        // SAFETY: inside the region.
        unsafe { self.base.add(STACK_FLOOR) }
    }

    /// What AddressSanitizer is told of it before a switch to it.
    #[cfg(feature = "asan")]
    fn bounds(&self) -> crate::asan::Bounds {
        // SAFETY: inside the region.
        let bottom = unsafe { self.base.add(GUARD) };
        crate::asan::Bounds::new(bottom, STACK_ALIGN - GUARD)
    }

    /// The usable bytes.
    pub fn size(&self) -> usize {
        STACK_SIZE - HEADER_SIZE
    }
}

impl Drop for Stack {
    fn drop(&mut self) {
        // SAFETY: as below; the next task to have it unpoisons it.
        #[cfg(feature = "asan")]
        unsafe {
            crate::asan::poison(self.base.add(GUARD), STACK_ALIGN - GUARD)
        };
        // The region `new` kept; no task runs on it any more.
        keep(Kept(self.base as usize));
    }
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

#[cfg(windows)]
#[path = "windows/task_arch.rs"]
mod arch;

#[cfg(all(target_arch = "x86_64", not(windows)))]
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

/// What a task is doing, as seen by its scheduler when the task switches
/// back, and by [`Waker::wake`] from any thread.
pub(crate) mod state {
    /// Queued or running.
    pub const RUNNABLE: u8 = 0;
    /// It switched back to let others run, and goes back in the queue.
    pub const YIELDED: u8 = 1;
    /// It is switching back to wait for [`super::Waker::wake`].
    pub const PARKING: u8 = 2;
    /// Waiting; `wake` queues it again.
    pub const PARKED: u8 = 3;
    /// `wake` came while it was runnable: its next `park` returns at once.
    pub const NOTIFIED: u8 = 4;
    pub const DONE: u8 = 5;
}

/// A task: its stack, its saved stack pointer while it waits, and the work
/// it has left.
pub(crate) struct Task {
    pub(crate) stack: Stack,
    pub(crate) sp: *mut u8,
    work: Option<Box<dyn FnOnce()>>,
    pub(crate) state: AtomicU8,
    /// A Rust panic in the work, carried back to the scheduler.
    pub(crate) panic: Option<Box<dyn std::any::Any + Send>>,
    /// Where [`Waker::wake`] queues the task again; null for [`Local`].
    pub(crate) runtime: *const crate::sched::Shared,
    /// A call the task switched back to have its worker make, on the
    /// worker's own stack ([`call_on_worker`]).
    pub(crate) call: Option<Call>,
    /// Its turn, which only the task itself changes, and the worker that
    /// takes it back.
    pub(crate) turn: Turn,
    /// The stack it was last switched to from, to which it switches back.
    #[cfg(feature = "asan")]
    scheduler: crate::asan::Bounds,
    /// Used by each wake, which must come before the task's end (D425).
    #[cfg(feature = "loom")]
    pub(crate) alive: Alive,
    /// Changed by each worker that switches to it: they must be in order.
    #[cfg(feature = "loom")]
    runs: Alive,
    /// The thread that is this task, in a model without workers.
    #[cfg(feature = "loom")]
    thread: Option<on_threads::Thread>,
}

#[cfg(feature = "loom")]
pub(crate) mod on_threads;

/// A call a task has its worker make ([`call_on_worker`]).
pub(crate) type Call = Box<dyn FnOnce()>;

/// Tasks taking turns on the current thread.
pub struct Local {
    ready: VecDeque<Box<Task>>,
}

/// What the running task needs to switch back: where its scheduler's stack
/// pointer is saved, and the task itself.
#[derive(Clone, Copy)]
pub(crate) struct Running {
    pub(crate) scheduler: *mut *mut u8,
    pub(crate) task: *mut Task,
}

locals! {
    static RUNNING: Cell<Option<Running>> = const { Cell::new(None) };
}

thread_local! {
    // Boxed: a task's stack holds a pointer to it, so it must not move.
    #[allow(clippy::vec_box)]
    static SPAWNED: RefCell<Vec<Box<Task>>> = const { RefCell::new(Vec::new()) };
}

// A task can move to another thread whenever it switches. These read the
// thread-local afresh in a function of their own, so no caller keeps the
// address of another thread's copy across a switch.

/// The task running on this thread.
#[inline(never)]
pub(crate) fn running() -> Option<Running> {
    RUNNING.with(Cell::get)
}

/// Whether `address` is in the guard below the stack of the task that runs
/// on this thread. Only reads, so a signal handler may ask.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
pub(crate) fn in_guard(address: usize) -> bool {
    running().is_some_and(|running| {
        // SAFETY: the running task lives while it runs, and nothing moves
        // its stack.
        let base = unsafe { (*running.task).stack.base } as usize;
        (base..base + GUARD).contains(&address)
    })
}

/// The bytes of stack left below the caller before the red zone of its
/// task (D46): for runtime code that recurses, which compiled code's checks
/// do not cover (T97). Outside a task, as much as it likes.
#[inline(never)]
pub fn stack_room() -> usize {
    if running().is_none() {
        return usize::MAX;
    }
    let here = 0u8;
    let sp = std::ptr::addr_of!(here) as usize;
    let offset = sp & (STACK_ALIGN - 1);
    offset.saturating_sub(STACK_CHECK)
}

/// Sets the task running on this thread; returns the one before.
#[inline(never)]
pub(crate) fn set_running(running: Option<Running>) -> Option<Running> {
    RUNNING.with(|r| r.replace(running))
}

thread_local! {
    /// The memory of this thread that [`TaskHeader::args`] names.
    static ARGUMENTS: UnsafeCell<Box<[u64]>> = UnsafeCell::new(vec![0; ARGS].into());
}

/// Runs `task` on this thread until it switches back, and returns the state
/// it left with.
///
/// # Safety
///
/// `task` must be runnable and run nowhere else.
pub(crate) unsafe fn resume(task: &mut Task) -> u8 {
    let mut scheduler: *mut u8 = ptr::null_mut();
    let outer = set_running(Some(Running {
        scheduler: &mut scheduler,
        task,
    }));
    #[cfg(feature = "loom")]
    task.runs.changed();
    let args = ARGUMENTS.with(|args| args.get());
    // SAFETY: only the task that runs on this thread uses the memory, and
    // the header is of a task that no other thread runs.
    unsafe { (*task.stack.header()).args = (*args).as_mut_ptr() };
    // SAFETY: the task runs here next.
    let before = unsafe { crate::pool::enter(task.stack.header()) };
    let profiled = crate::prof::enter_task(region_of(task.stack.header() as usize));
    // SAFETY: `task.sp` was prepared or saved on `task.stack`, which lives
    // in `task` for the whole switch; `scheduler` stays alive until the
    // task switches back to it.
    unsafe {
        #[cfg(feature = "asan")]
        let fake = crate::asan::leaving(task.stack.bounds(), false);
        switch(&mut scheduler, task.sp);
        #[cfg(feature = "asan")]
        crate::asan::arrived(fake);
    };
    #[cfg(feature = "loom")]
    task.runs.changed();
    crate::prof::leave_task(profiled);
    crate::pool::enter(before);
    set_running(outer);
    task.state.load(Ordering::Acquire)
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
        self.ready.push_back(new_task(Box::new(work), ptr::null())?);
        Ok(())
    }

    /// Runs the tasks in turn until all of them finish, including the ones
    /// they spawn. A Rust panic in a task is raised here once it ends. A
    /// task of `Local` cannot park.
    pub fn run(&mut self) {
        while let Some(mut task) = self.ready.pop_front() {
            // SAFETY: a runnable task, which runs only here.
            let state = unsafe { resume(&mut task) };
            SPAWNED.with(|s| self.ready.extend(s.borrow_mut().drain(..)));
            if let Some(panic) = task.panic.take() {
                resume_unwind(panic);
            }
            if state != state::DONE {
                task.state.store(state::RUNNABLE, Ordering::Release);
                self.ready.push_back(task);
            }
        }
    }
}

pub(crate) fn new_task(
    work: Box<dyn FnOnce()>,
    runtime: *const crate::sched::Shared,
) -> io::Result<Box<Task>> {
    let stack = Stack::new()?;
    let mut task = Box::new(Task {
        stack,
        sp: ptr::null_mut(),
        work: Some(work),
        state: AtomicU8::new(state::RUNNABLE),
        panic: None,
        runtime,
        call: None,
        turn: Turn::first(),
        #[cfg(feature = "asan")]
        scheduler: crate::asan::Bounds::NONE,
        #[cfg(feature = "loom")]
        alive: Alive::new(),
        #[cfg(feature = "loom")]
        runs: Alive::new(),
        #[cfg(feature = "loom")]
        thread: None,
    });
    let arg: *mut Task = &mut *task;
    // SAFETY: the stack lives in the boxed task, which is never moved out
    // of its box while it can run, and `task_entry` never returns.
    task.sp = unsafe { prepare(&task.stack, task_entry, arg.cast()) };
    Ok(task)
}

/// Adds a task of [`Local`] from inside a running one; it starts after
/// this one yields or ends.
pub fn spawn(work: impl FnOnce() + 'static) -> io::Result<()> {
    let task = new_task(Box::new(work), ptr::null())?;
    SPAWNED.with(|s| s.borrow_mut().push(task));
    Ok(())
}

/// Switches the running task back to its scheduler, leaving `state`.
fn leave(state: u8) {
    let Some(running) = running() else {
        return;
    };
    // SAFETY: `running.task` is this task and `running.scheduler` holds the
    // context `resume` saved for it; the scheduler switches back here.
    unsafe {
        let task = running.task;
        if state != state::PARKING {
            // A swap, not a store: like every change of the state, it is a
            // read-modify-write, so this task sees what a waker did before
            // its `wake` (see `park`).
            (*task).state.swap(state, Ordering::AcqRel);
        }
        #[cfg(feature = "loom")]
        if let Some(thread) = &(*task).thread {
            return thread.leave(&*task, state);
        }
        #[cfg(feature = "asan")]
        let fake = crate::asan::leaving((*task).scheduler, state == state::DONE);
        switch(&mut (*task).sp, *running.scheduler);
        #[cfg(feature = "asan")]
        {
            (*task).scheduler = crate::asan::arrived(fake);
        }
    }
}

/// Has the running task's worker make `call` on the worker's own stack,
/// and returns when it has (D130): for a call that may block or run deep,
/// such as a file call or an `#[export(blocking)]` function. The task
/// switches back to its worker and waits, so nothing of it runs
/// meanwhile; to a waker it stays runnable, so a wake during the call
/// makes its next [`park`] return at once. It may go on on another
/// thread, as after any switch. Outside a task of the M:N scheduler,
/// `call` runs here.
pub(crate) fn call_on_worker(call: Call) {
    let Some(running) = running().filter(|_| can_park()) else {
        return call();
    };
    // SAFETY: `running.task` is this task and `running.scheduler` holds
    // the context `resume` saved for it; the worker takes the call, makes
    // it, and switches back here.
    unsafe {
        let task = running.task;
        (*task).call = Some(call);
        #[cfg(feature = "asan")]
        let fake = crate::asan::leaving((*task).scheduler, false);
        switch(&mut (*task).sp, *running.scheduler);
        #[cfg(feature = "asan")]
        {
            (*task).scheduler = crate::asan::arrived(fake);
        }
    }
}

/// Whether the running code is a task that can [`park`]: one of the M:N
/// scheduler, not of [`Local`] or a plain thread.
pub fn can_park() -> bool {
    // SAFETY: the running task is alive while it runs.
    running().is_some_and(|running| unsafe { !(*running.task).runtime.is_null() })
}

/// Lets the other tasks run; this one continues after them.
pub fn yield_now() {
    leave(state::YIELDED);
}

/// Waits until [`Waker::wake`] is called, or returns at once if it was
/// called since the last `park`. Only tasks of the M:N scheduler park.
pub fn park() {
    let Some(running) = running() else {
        return;
    };
    // SAFETY: the running task, alive while it runs.
    let task = unsafe { &*running.task };
    assert!(!task.runtime.is_null(), "only a scheduler's task can park");
    match task.state.compare_exchange(
        state::RUNNABLE,
        state::PARKING,
        Ordering::AcqRel,
        Ordering::Acquire,
    ) {
        Ok(_) => leave(state::PARKING),
        // Woken already: take the notice and go on. Every change of the
        // state is a read-modify-write, a later `wake` included, even of a
        // task already notified: so either that `wake` comes first and this
        // swap sees what its waker did before it, such as setting the flag
        // the caller checks next, or it comes after and sees `RUNNABLE`,
        // and the next `park` returns at once. With a plain store here and
        // a plain load there, both could miss the other, and the task
        // would park for good (T70).
        Err(_) => {
            task.state.swap(state::RUNNABLE, Ordering::AcqRel);
        }
    }
}

/// A handle that wakes a parked task, from any thread. Two are equal when
/// they wake the same task.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Waker {
    task: *mut Task,
}

// SAFETY: a waker only touches the task's atomic state, and hands the task
// to its scheduler's queue, which is shared between threads.
unsafe impl Send for Waker {}
// SAFETY: as above.
unsafe impl Sync for Waker {}

impl Waker {
    /// A number for the task, never 0 and always even, for comparing
    /// owners without a lock.
    pub(crate) fn id(&self) -> u64 {
        self.task as u64
    }

    /// The running task's waker. It must not be used after the task ends.
    pub fn current() -> Option<Waker> {
        running().map(|running| Waker { task: running.task })
    }

    /// Queues the task again if it is parked, or makes its next `park`
    /// return at once.
    pub fn wake(self) {
        #[cfg(all(test, not(feature = "loom")))]
        slow_wake::pause(self.id());
        // SAFETY: the task is alive, as `current` requires.
        let task = unsafe { &*self.task };
        #[cfg(feature = "loom")]
        task.alive.used();
        loop {
            let now = task.state.load(Ordering::Acquire);
            let next = match now {
                state::PARKED => state::RUNNABLE,
                // Notified already: written again all the same (see `park`).
                state::RUNNABLE | state::PARKING | state::YIELDED | state::NOTIFIED => {
                    state::NOTIFIED
                }
                _ => return,
            };
            if task
                .state
                .compare_exchange(now, next, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                if now == state::PARKED {
                    #[cfg(feature = "loom")]
                    if let Some(thread) = &task.thread {
                        return thread.queue();
                    }
                    // SAFETY: a parked task of a running scheduler.
                    unsafe { crate::sched::requeue(task.runtime, self.task) };
                }
                return;
            }
        }
    }
}

extern "C" fn task_entry(arg: *mut u8) -> ! {
    let task = arg.cast::<Task>();
    // SAFETY: the first switch to this stack just came here.
    #[cfg(feature = "asan")]
    unsafe {
        (*task).scheduler = crate::asan::arrived(ptr::null_mut());
    }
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
    // Where the stack is committed to, for the task that has it next.
    // SAFETY: this task's own header.
    #[cfg(windows)]
    unsafe {
        (*(*task).stack.header()).args = crate::windows::stack::limit() as *mut u64;
    }
    leave(state::DONE);
    // The scheduler drops a finished task and never switches back to it.
    std::process::abort()
}

/// What a system call that reads or writes a socket counts for in the
/// budget, beside a function entry; each 8 bytes it moves count for one
/// more, as they are then looked at.
const SYSTEM_CALL: i64 = 250;

/// Counts `cost` function entries against the running task's budget, for a
/// loop of the runtime that goes round for as long as someone else gives it
/// something to do. Such a loop asks [`crate::reactor::may_go_on`]; and when
/// it returns to compiled code, that finds the budget spent. Waits do not
/// refill it. Does nothing outside a task.
pub(crate) fn charge(cost: i64) {
    if let Some(header) = crate::unwind::current_header() {
        // SAFETY: the running task's header, which only the task uses.
        let budget = unsafe { &(*header).budget };
        // Only this task counts, and it is no loss if the monitor's word is
        // written over: it says it again.
        budget.store(budget.load(Ordering::Relaxed) - cost, Ordering::Relaxed);
    }
}

/// [`charge`] for a read or a write of `bytes` bytes.
pub(crate) fn charge_io(bytes: usize) {
    charge(SYSTEM_CALL + (bytes / 8) as i64);
}

/// Has the running task go on with `budget`, the last of its turn.
#[cfg(test)]
pub(crate) fn leave_budget(budget: i64) {
    let header = crate::unwind::current_header().expect("on a task");
    let running = running().expect("on a task");
    // SAFETY: as in `charge`, and the running task's turn, which nothing
    // else touches while it runs.
    unsafe {
        (*header).budget.store(budget, Ordering::Relaxed);
        (*running.task).turn.left = 0;
    }
}

/// A worker takes `task` up at the time `now`: its turn begins, or goes on
/// after a wait. It may last for `at_least`, no more than [`TURN`], however
/// quick its rounds are.
///
/// # Safety
///
/// No other thread runs `task`.
pub(crate) unsafe fn begin_turn(task: *mut Task, now: u64, at_least: u64) {
    // SAFETY: as the caller promises.
    unsafe {
        let task = &mut *task;
        if !std::mem::take(&mut task.turn.goes_on) {
            task.turn.ran = 0;
        }
        task.turn.since = now;
        task.turn.at_least = at_least;
        task.turn.had = task.turn.left + (*task.stack.header()).budget.load(Ordering::Relaxed);
    }
}

/// Whether the running task's budget is spent.
pub(crate) fn is_spent() -> bool {
    // SAFETY: as in `charge`.
    crate::unwind::current_header()
        .is_some_and(|header| unsafe { (*header).budget.load(Ordering::Relaxed) < 0 })
}

/// Refills the running task's budget if it is spent, and lets the other
/// tasks run when its turn is over; gives whether they ran.
pub(crate) fn give_way() -> bool {
    match crate::unwind::current_header() {
        // SAFETY: as in `charge`.
        Some(header) if unsafe { (*header).budget.load(Ordering::Relaxed) < 0 } => {
            take_turns(header)
        }
        _ => false,
    }
}

/// Gives the running task, whose header is `header` and whose budget is
/// spent, the next piece of it, and lets the other tasks run first when its
/// turn is over; gives whether it was.
fn take_turns(header: *mut TaskHeader) -> bool {
    let now = crate::system::ticks();
    // SAFETY: the running task's header and turn, which only the task uses
    // while it runs.
    let over = unsafe {
        let Some(running) = running() else {
            (*header).budget.store(BUDGET, Ordering::Relaxed);
            return false;
        };
        let turn = &mut (*running.task).turn;
        let budget = &(*header).budget;
        // As the monitor may just now take it, no more than is there.
        let more = turn.more(
            budget.load(Ordering::Relaxed),
            now,
            crate::sched::none_waits,
        );
        budget.store(more, Ordering::Relaxed);
        turn.spent
    };
    if over {
        yield_now();
    }
    over
}

/// Whether the running code is steady ([`TaskHeader::steady`]).
pub(crate) fn is_steady() -> bool {
    // SAFETY: as in `charge`.
    crate::unwind::current_header().is_some_and(|header| unsafe { (*header).steady })
}

/// Called by compiled code when the running task's budget is spent (D30):
/// refills it, and lets the other tasks run at the end of a turn. Gives
/// whether the task was cancelled, as it then unwinds (T69), unless its code
/// is steady.
#[no_mangle]
pub extern "C" fn hex_preempt() -> bool {
    if running().is_none() {
        return false;
    }
    let marker = 0u8;
    let header = header_of(&marker as *const u8 as usize);
    // A task is running, and this function runs on its stack, so `header`
    // is the start of that task's region.
    take_turns(header);
    // SAFETY: as above; the task keeps its region across the switch.
    crate::scope::cancelled() && !unsafe { (*header).steady }
}

/// Called by compiled code when a function starts with less than
/// [`RED_ZONE`] bytes of stack left (D46). Like the other panics, it only
/// records the panic; the code then unwinds (D22).
#[no_mangle]
pub extern "C" fn hex_stack_overflow() {
    crate::panic::record("stack overflow", None)
}

/// For the tests that no task goes on, and may end and be freed, while
/// something still wakes it: the first wake of a task takes long, so that a
/// task that can go on meanwhile does.
#[cfg(all(test, not(feature = "loom")))]
pub(crate) mod slow_wake {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard};
    use std::time::Duration;

    static TASK: AtomicU64 = AtomicU64::new(0);
    static WAKING: AtomicBool = AtomicBool::new(false);
    static WENT_ON: AtomicBool = AtomicBool::new(false);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// Taken by each test that uses this.
    pub fn test() -> MutexGuard<'static, ()> {
        let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        WENT_ON.store(false, Ordering::SeqCst);
        guard
    }

    /// Makes the next wake of the running task the slow one.
    pub fn next() {
        let task = super::Waker::current().expect("on a task");
        TASK.store(task.id(), Ordering::SeqCst);
    }

    pub(super) fn pause(id: u64) {
        if TASK
            .compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            WAKING.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(200));
            WAKING.store(false, Ordering::SeqCst);
        }
    }

    /// Waits, on a plain thread, until the slow wake is under way.
    pub fn until_waking() {
        while !WAKING.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Called by the task once its wait is over; it stays alive a while, so
    /// that a wake that comes too late finds it.
    pub fn over() {
        WENT_ON.store(WAKING.load(Ordering::SeqCst), Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(300));
    }

    /// Whether the task went on during the wake.
    pub fn went_on() -> bool {
        WENT_ON.load(Ordering::SeqCst)
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/task.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn a_turn_of_slow_rounds_gets_shorter_and_of_quick_ones_longer() {
        let ms = |n: u64| n * 1_000_000;
        let mut turn = Turn::first();
        turn.rounds = BUDGET;
        // 840 ms for 20,000 rounds: 10 ms for 238.
        assert_eq!(turn.after(BUDGET, ms(840)), 238);
        // As many for each round of a turn that was stopped halfway.
        assert_eq!(turn.after(PIECE, ms(168)), 238);
        turn.rounds = 238;
        assert_eq!(turn.after(238, ms(10)), 238);
        assert_eq!(turn.after(238, ms(5)), 238);
        assert_eq!(turn.after(238, ms(1)), 476);
        // It waited, and ran for the end of the turn alone.
        assert_eq!(turn.after(10, ms(1)), 238);
        assert_eq!(turn.after(238, ms(100_000)), FEWEST);
        turn.rounds = FEWEST;
        assert_eq!(turn.after(FEWEST, u64::MAX), FEWEST);
        // When nobody looked at the time.
        turn.rounds = BUDGET - 1;
        assert_eq!(turn.after(BUDGET - 1, 0), BUDGET);
    }

    #[test]
    fn a_turn_ends_when_its_budget_or_its_time_does() {
        let mut turn = Turn::first();
        let first: Vec<i64> = (0..4).map(|_| turn.more(0, 1, || false)).collect();
        assert_eq!(first, [128, 256, 512, 1024]);
        turn.piece = PIECE;
        (turn.rounds, turn.left) = (BUDGET, BUDGET - PIECE);
        (turn.had, turn.since) = (BUDGET, 1);
        let quick = 1 + TURN / 10;
        for left in [3, 2, 1, 0] {
            assert_eq!(
                turn.more(-1, quick, || false),
                PIECE - i64::from(left == 0) * 4
            );
            assert!(!turn.spent);
        }
        assert_eq!(turn.more(-1, quick, || false), PIECE);
        assert!(turn.spent);
        // Quick rounds, then slow ones: at the next look the turn is over.
        (turn.spent, turn.had) = (false, BUDGET);
        assert_eq!(turn.more(-1, quick, || false), PIECE);
        assert!(!turn.spent);
        let budget = turn.more(-1, 1 + 80 * TURN, || false);
        assert!(turn.spent);
        assert_eq!(budget, 100);
        // Beside tasks with long steps it goes on for a while.
        (turn.spent, turn.rounds, turn.left, turn.had) = (false, BUDGET, 1, BUDGET);
        turn.at_least = TURN / 2;
        assert_eq!(turn.more(-1, quick, || false), PIECE);
        assert!(!turn.spent);
        assert_eq!((turn.left, turn.had), (BUDGET - PIECE, 2 * BUDGET));
        turn.left = 1;
        assert_eq!(turn.more(-1, 1 + TURN / 2, || false), PIECE);
        assert!(turn.spent);
        turn.at_least = 0;
        // What the runtime counted beyond the budget is paid from the rest.
        (turn.spent, turn.rounds, turn.left, turn.had) = (false, BUDGET, BUDGET - PIECE, BUDGET);
        assert_eq!(turn.more(PIECE - BUDGET + 10, quick, || false), 10);
        assert!(!turn.spent);
        // Alone, it goes on until its time is over.
        (turn.spent, turn.rounds, turn.left, turn.had) = (false, BUDGET, 1, BUDGET);
        turn.more(-1, quick, || true);
        assert!(!turn.spent);
        turn.left = 1;
        turn.more(-1, 1 + TURN, || true);
        assert!(turn.spent);
    }
}
