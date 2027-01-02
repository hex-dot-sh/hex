//! The sampling profiler behind `hex prof` (overview, Performance plan;
//! D125, T139).
//!
//! With `HEX_PROF` set to a path, a program records where its time goes,
//! where it allocates on the heap and what copy-on-write copies, and writes
//! that to the path as it ends. `hex prof` names the addresses from the
//! binary's symbols, and writes a pprof profile and a summary.
//!
//! - **Time:** a sampler thread wakes `HEX_PROF_HZ` times a second (1000
//!   by default) and looks at every thread that is running a task: on Linux
//!   it sends it `SIGPROF`, whose handler looks; on macOS it holds the
//!   thread up, looks itself and lets it go on, as a signal there makes
//!   threads that wait for a `pthread_rwlock` wait for good (D499). The look
//!   reads the program counter and frame pointer, and walks the chain of
//!   frame pointers inside the task's stack: every Hex function keeps its
//!   frame pointer, in both backends, and the walk stops at the first frame
//!   outside the stack, so a function without one only cuts the stack
//!   short. It writes the addresses to the thread's ring, which the sampler
//!   empties; it neither allocates nor locks, as the thread may hold any
//!   lock. A thread not running a task is not looked at, so the samples
//!   measure the time tasks run, not the time workers sleep.
//! - **Allocations:** as in Go, one sample for every [`ALLOC_RATE`] bytes
//!   allocated on the heap on average, at random distances; each stands for
//!   the allocations of its size it is likely to have passed over.
//! - **Copies:** every copy-on-write copy of an `array` or `bytes`, with
//!   its size. Records are copied by compiled code; their size is fixed
//!   and small, so they are not counted.
//!
//! The file is text, one record per line, addresses in hexadecimal:
//!
//! ```text
//! hex prof v1
//! hz 1000
//! anchor 1009c4f20          the address of `hex_start`, for the slide
//! duration 2350000000       nanoseconds the program ran
//! lost 0                    samples dropped because a ring was full
//! cpu 812 1009c3a10 1009c3b44 ...           samples, then the stack
//! alloc 3 1572864 1009c5e00 1009c3a10 ...   allocations, bytes, stack
//! copy 10 8000000 1009c6200 1009c3a10 ...   copies, bytes, stack
//! ```
//!
//! Each stack starts at the innermost frame: the interrupted instruction,
//! then return addresses.

use std::cell::Cell;
use std::collections::HashMap;
#[cfg(not(target_os = "macos"))]
use std::ffi::c_void;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::task::{STACK_ALIGN, STACK_FLOOR};

/// The deepest stack recorded.
const MAX_FRAMES: usize = 64;

/// The threads that can be sampled; more are not.
const MAX_THREADS: usize = 256;

/// The words of each thread's ring: about a second of samples at 1000 a
/// second, which the sampler empties every period.
const RING: usize = 1 << 14;

/// The average bytes allocated between two allocation samples, as Go's
/// `MemProfileRate`.
pub const ALLOC_RATE: u64 = 512 * 1024;

/// The samples a second unless `HEX_PROF_HZ` says otherwise.
const DEFAULT_HZ: u64 = 1000;

/// Whether the program is being profiled.
static ON: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static LOST: AtomicU64 = AtomicU64::new(0);

/// A thread that runs tasks.
struct Slot {
    /// Its `pthread_t`; 0 once it has ended.
    thread: AtomicUsize,
    /// The region of the task it runs; 0 when it runs none.
    base: AtomicUsize,
    /// Set while the sampler looks at the thread, which waits for it to
    /// clear before it ends.
    signalling: AtomicBool,
    ring: AtomicPtr<Ring>,
}

impl Slot {
    const fn new() -> Slot {
        Slot {
            thread: AtomicUsize::new(0),
            base: AtomicUsize::new(0),
            signalling: AtomicBool::new(false),
            ring: AtomicPtr::new(std::ptr::null_mut()),
        }
    }
}

static SLOTS: [Slot; MAX_THREADS] = [const { Slot::new() }; MAX_THREADS];
/// The slots handed out, perhaps more than [`MAX_THREADS`].
static USED: AtomicUsize = AtomicUsize::new(0);

/// Stacks that the look at one thread writes and the sampler reads: each is
/// its length, then its addresses.
struct Ring {
    words: Box<[AtomicUsize]>,
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl Ring {
    fn new() -> Ring {
        Ring {
            words: (0..RING).map(|_| AtomicUsize::new(0)).collect(),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Adds `frames`; false when there is no room. Only one look at a time
    /// pushes.
    fn push(&self, frames: &[usize]) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        let need = frames.len() + 1;
        if RING - (head - tail) < need {
            return false;
        }
        self.words[head % RING].store(frames.len(), Ordering::Relaxed);
        for (i, frame) in frames.iter().enumerate() {
            self.words[(head + 1 + i) % RING].store(*frame, Ordering::Relaxed);
        }
        self.head.store(head + need, Ordering::Release);
        true
    }

    /// Counts every stack in the ring into `stacks`, and empties it. Only
    /// one thread at a time drains.
    fn drain(&self, stacks: &mut HashMap<Vec<usize>, u64>) {
        let head = self.head.load(Ordering::Acquire);
        let mut at = self.tail.load(Ordering::Relaxed);
        while at < head {
            let len = self.words[at % RING].load(Ordering::Relaxed);
            let frames = (0..len)
                .map(|i| self.words[(at + 1 + i) % RING].load(Ordering::Relaxed))
                .collect();
            *stacks.entry(frames).or_default() += 1;
            at += len + 1;
        }
        self.tail.store(head, Ordering::Release);
    }
}

/// What is profiled, once started.
struct Profile {
    /// The whole name of the file (D496), and the one asked for.
    path: String,
    asked: String,
    hz: u64,
    started: Instant,
    sampler: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// Time samples, by stack.
    cpu: Mutex<HashMap<Vec<usize>, u64>>,
    /// Allocations and copies, by kind and stack.
    events: Mutex<HashMap<(Kind, Vec<usize>), Weight>>,
}

static PROFILE: OnceLock<Profile> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Alloc,
    Copy,
}

#[derive(Default)]
struct Weight {
    count: f64,
    bytes: f64,
}

/// Starts profiling into `path`, from `HEX_PROF`.
pub fn start(path: String) {
    // Every allocation is a candidate for a sample.
    crate::pool::make_plain();
    crate::unwind::load_code();
    let hz = hz_of(std::env::var("HEX_PROF_HZ").ok().as_deref());
    let profile = Profile {
        path: crate::system::whole_path(&path),
        asked: path,
        hz,
        started: Instant::now(),
        sampler: Mutex::new(None),
        cpu: Mutex::new(HashMap::new()),
        events: Mutex::new(HashMap::new()),
    };
    if PROFILE.set(profile).is_err() {
        return;
    }
    // SAFETY: the handler only reads atomics and the stack of the task it
    // interrupts, and writes its thread's ring.
    #[cfg(not(target_os = "macos"))]
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = on_signal as *const () as usize;
        action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART | libc::SA_ONSTACK;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(libc::SIGPROF, &action, std::ptr::null_mut());
    }
    ON.store(true, Ordering::Release);
    let period = Duration::from_nanos(1_000_000_000 / hz);
    let sampler = std::thread::Builder::new()
        .name("hex-prof".to_string())
        .spawn(move || sample(period));
    if let (Ok(handle), Some(profile)) = (sampler, PROFILE.get()) {
        *profile.sampler.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
    }
}

/// The samples a second `HEX_PROF_HZ` asks for, from 1 to 10000.
fn hz_of(value: Option<&str>) -> u64 {
    value
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(DEFAULT_HZ, |hz| hz.clamp(1, 10_000))
}

/// Stops profiling and writes the file; does nothing when not profiling.
pub fn finish() {
    let Some(profile) = PROFILE.get() else {
        return;
    };
    if !ON.swap(false, Ordering::AcqRel) {
        return;
    }
    STOP.store(true, Ordering::Release);
    let sampler = profile
        .sampler
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(sampler) = sampler {
        let _ = sampler.join();
    }
    drain_all(profile);
    let text = write(profile);
    if let Err(e) = std::fs::write(&profile.path, text) {
        let message = format!("hex: cannot write the profile `{}`: {e}\n", profile.asked);
        crate::io::write_stderr(message.as_bytes());
    }
}

/// The file's text.
fn write(profile: &Profile) -> String {
    let mut out = String::new();
    let anchor = crate::entry::hex_start as *const () as usize;
    let _ = writeln!(out, "hex prof v1");
    let _ = writeln!(out, "hz {}", profile.hz);
    let _ = writeln!(out, "anchor {anchor:x}");
    let _ = writeln!(out, "duration {}", profile.started.elapsed().as_nanos());
    let _ = writeln!(out, "lost {}", LOST.load(Ordering::Relaxed));
    let stack = |out: &mut String, frames: &[usize]| {
        for frame in frames {
            let _ = write!(out, " {frame:x}");
        }
        out.push('\n');
    };
    let cpu = profile.cpu.lock().unwrap_or_else(|e| e.into_inner());
    for (frames, count) in cpu.iter() {
        let _ = write!(out, "cpu {count}");
        stack(&mut out, frames);
    }
    let events = profile.events.lock().unwrap_or_else(|e| e.into_inner());
    for ((kind, frames), weight) in events.iter() {
        let name = match kind {
            Kind::Alloc => "alloc",
            Kind::Copy => "copy",
        };
        let _ = write!(
            out,
            "{name} {} {}",
            weight.count.round() as u64,
            weight.bytes.round() as u64
        );
        stack(&mut out, frames);
    }
    out
}

/// The sampler thread: looks at the threads running tasks every `period`,
/// and empties their rings.
fn sample(period: Duration) {
    let Some(profile) = PROFILE.get() else {
        return;
    };
    #[cfg(target_os = "macos")]
    rehearse();
    while !STOP.load(Ordering::Acquire) {
        std::thread::sleep(period);
        for slot in used_slots() {
            if slot.base.load(Ordering::Relaxed) == 0 {
                continue;
            }
            slot.signalling.store(true, Ordering::SeqCst);
            let thread = slot.thread.load(Ordering::SeqCst);
            if thread != 0 {
                // SAFETY: the thread has not ended: it clears `thread`
                // before it ends, then waits for `signalling` to clear.
                unsafe { look(slot, thread as libc::pthread_t) };
            }
            slot.signalling.store(false, Ordering::SeqCst);
        }
        drain_all(profile);
    }
}

/// Has `thread`, which is `slot`'s, looked at.
///
/// # Safety
///
/// The thread must not end before this returns.
#[cfg(not(target_os = "macos"))]
unsafe fn look(_: &Slot, thread: libc::pthread_t) {
    libc::pthread_kill(thread, libc::SIGPROF);
}

/// Holds `thread`, which is `slot`'s, up while this one looks at it. It may
/// hold any lock meanwhile, so nothing here takes one: not the allocator's,
/// nor that of the dynamic linker, which may look for a function when it is
/// called for the first time ([`rehearse`]).
///
/// # Safety
///
/// The thread must not end before this returns, and it must not be this one.
#[cfg(target_os = "macos")]
unsafe fn look(slot: &Slot, thread: libc::pthread_t) {
    let thread = libc::pthread_mach_thread_np(thread);
    if mach::thread_suspend(thread) != 0 {
        return;
    }
    let registers = mach::registers(thread);
    if let Some(registers) = registers {
        record_sample(slot, registers);
    }
    mach::thread_resume(thread);
}

/// Calls all that [`look`] calls, before any thread is held up.
#[cfg(target_os = "macos")]
fn rehearse() {
    let (slot, ring) = (Slot::new(), Ring::new());
    slot.ring
        .store((&raw const ring).cast_mut(), Ordering::Relaxed);
    let here = (&raw const slot) as usize;
    slot.base.store(here - STACK_FLOOR, Ordering::Relaxed);
    let registers = Registers {
        pc: here,
        fp: 0,
        sp: here,
        lr: Some(here),
    };
    // SAFETY: no thread has the port 0, which the calls say; the frame
    // pointer 0 is not read, and the ring outlives the look at it.
    unsafe {
        mach::thread_suspend(0);
        let _ = mach::registers(0);
        record_sample(&slot, registers);
        mach::thread_resume(0);
    }
}

/// What the kernel of macOS tells of a thread.
#[cfg(target_os = "macos")]
mod mach {
    use super::Registers;
    use libc::{c_int, mach_port_t};

    extern "C" {
        pub(super) fn thread_suspend(thread: mach_port_t) -> c_int;
        pub(super) fn thread_resume(thread: mach_port_t) -> c_int;
        fn thread_get_state(
            thread: mach_port_t,
            flavor: c_int,
            state: *mut u32,
            count: *mut u32,
        ) -> c_int;
    }

    /// The state `flavor` of a thread, `WORDS` of 64 bits, if the kernel
    /// fills it.
    unsafe fn state<const WORDS: usize>(
        thread: mach_port_t,
        flavor: c_int,
    ) -> Option<[u64; WORDS]> {
        let mut state = [0u64; WORDS];
        let mut count = 2 * WORDS as u32;
        let failed = thread_get_state(thread, flavor, state.as_mut_ptr().cast(), &mut count);
        (failed == 0 && count == 2 * WORDS as u32).then_some(state)
    }

    /// `ARM_THREAD_STATE64`: x0 to x28, then these, and the flags.
    #[cfg(target_arch = "aarch64")]
    pub(super) unsafe fn registers(thread: mach_port_t) -> Option<Registers> {
        let state = state::<34>(thread, 6)?;
        let at = |i: usize| state[i] as usize;
        Some(Registers {
            pc: at(32),
            fp: at(29),
            sp: at(31),
            lr: Some(at(30)),
        })
    }

    /// `x86_THREAD_STATE64`: rax, rbx, rcx, rdx, rdi, rsi, rbp, rsp, r8 to
    /// r15, rip and others.
    #[cfg(target_arch = "x86_64")]
    pub(super) unsafe fn registers(thread: mach_port_t) -> Option<Registers> {
        let state = state::<21>(thread, 4)?;
        let at = |i: usize| state[i] as usize;
        Some(Registers {
            pc: at(16),
            fp: at(6),
            sp: at(7),
            lr: None,
        })
    }
}

fn used_slots() -> &'static [Slot] {
    &SLOTS[..USED.load(Ordering::Acquire).min(MAX_THREADS)]
}

fn drain_all(profile: &Profile) {
    let mut cpu = profile.cpu.lock().unwrap_or_else(|e| e.into_inner());
    for slot in used_slots() {
        let ring = slot.ring.load(Ordering::Acquire);
        if !ring.is_null() {
            // SAFETY: rings are leaked, so they live as long as the slot.
            unsafe { (*ring).drain(&mut cpu) };
        }
    }
}

/// Clears this thread's slot as the thread ends.
struct Leaving(&'static Slot);

impl Drop for Leaving {
    fn drop(&mut self) {
        // Nobody is there who would stop signalling.
        if crate::system::is_copy_already() {
            return;
        }
        self.0.base.store(0, Ordering::Relaxed);
        self.0.thread.store(0, Ordering::SeqCst);
        while self.0.signalling.load(Ordering::SeqCst) {
            std::hint::spin_loop();
        }
    }
}

thread_local! {
    static MINE: Cell<Option<&'static Slot>> = const { Cell::new(None) };
    static LEAVING: std::cell::RefCell<Option<Leaving>> = const { std::cell::RefCell::new(None) };
}

/// This thread's slot, taken on first use; `None` past [`MAX_THREADS`].
fn my_slot() -> Option<&'static Slot> {
    if let Some(slot) = MINE.with(Cell::get) {
        return Some(slot);
    }
    let index = USED.load(Ordering::Relaxed);
    if index >= MAX_THREADS {
        return None;
    }
    let index = USED.fetch_add(1, Ordering::AcqRel);
    let slot = SLOTS.get(index)?;
    slot.ring
        .store(Box::into_raw(Box::new(Ring::new())), Ordering::Release);
    // SAFETY: `pthread_self` has no preconditions.
    let me = unsafe { libc::pthread_self() } as usize;
    slot.thread.store(me, Ordering::SeqCst);
    MINE.with(|mine| mine.set(Some(slot)));
    LEAVING.with(|leaving| *leaving.borrow_mut() = Some(Leaving(slot)));
    Some(slot)
}

/// Marks this thread as running the task whose region starts at `base`;
/// returns what it ran before, for [`leave_task`].
#[inline]
pub fn enter_task(base: usize) -> usize {
    if !ON.load(Ordering::Relaxed) {
        return 0;
    }
    my_slot().map_or(0, |slot| slot.base.swap(base, Ordering::Relaxed))
}

/// Marks this thread as running `outer` again, from [`enter_task`].
#[inline]
pub fn leave_task(outer: usize) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    if let Some(slot) = MINE.with(Cell::get) {
        slot.base.store(outer, Ordering::Relaxed);
    }
}

/// The registers a sample starts from.
struct Registers {
    pc: usize,
    fp: usize,
    sp: usize,
    /// The link register, on arm64.
    lr: Option<usize>,
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
unsafe fn registers(context: *mut c_void) -> Option<Registers> {
    let mcontext = &(*(context as *const libc::ucontext_t)).uc_mcontext;
    Some(Registers {
        pc: mcontext.pc as usize,
        fp: mcontext.regs[29] as usize,
        sp: mcontext.sp as usize,
        lr: Some(mcontext.regs[30] as usize),
    })
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
unsafe fn registers(context: *mut c_void) -> Option<Registers> {
    let gregs = &(*(context as *const libc::ucontext_t)).uc_mcontext.gregs;
    Some(Registers {
        pc: gregs[libc::REG_RIP as usize] as usize,
        fp: gregs[libc::REG_RBP as usize] as usize,
        sp: gregs[libc::REG_RSP as usize] as usize,
        lr: None,
    })
}

#[cfg(not(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "aarch64", target_arch = "x86_64")
    )
)))]
unsafe fn registers(_context: *mut c_void) -> Option<Registers> {
    None
}

/// A return address as saved, without a pointer signature on arm64.
fn strip(address: usize) -> usize {
    if cfg!(target_arch = "aarch64") {
        address & 0x0000_ffff_ffff_ffff
    } else {
        address
    }
}

/// Whether the two words of a frame at `fp` lie in `[low, high)`. `fp` may
/// be any number: code in C uses the register for others, and one just
/// below zero must not pass by wrapping around.
fn holds_frame(fp: usize, low: usize, high: usize) -> bool {
    fp >= low && fp < high && high - fp >= 16 && fp.is_multiple_of(8)
}

/// Follows the chain of frame pointers from `fp`, adding each return
/// address after `frames[..n]`; returns the new length. Only words in
/// `[low, high)` are read, and each frame must lie above the one before,
/// so a chain that is broken ends the walk.
///
/// # Safety
///
/// `[low, high)` must be readable.
unsafe fn walk(
    mut fp: usize,
    low: usize,
    high: usize,
    frames: &mut [usize; MAX_FRAMES],
    mut n: usize,
) -> usize {
    while n < MAX_FRAMES && holds_frame(fp, low, high) {
        let next = *(fp as *const usize);
        let ret = strip(*((fp + 8) as *const usize));
        if ret == 0 {
            break;
        }
        frames[n] = ret;
        n += 1;
        if next <= fp {
            break;
        }
        fp = next;
    }
    n
}

/// `SIGPROF`: records the stack of the task this thread runs, if any.
#[cfg(not(target_os = "macos"))]
extern "C" fn on_signal(_: libc::c_int, _: *mut libc::siginfo_t, context: *mut c_void) {
    // SAFETY: `pthread_self` has no preconditions.
    let me = unsafe { libc::pthread_self() } as usize;
    for slot in used_slots() {
        if slot.thread.load(Ordering::Acquire) == me {
            // SAFETY: the context of this signal, on this slot's thread.
            unsafe {
                if let Some(registers) = registers(context) {
                    record_sample(slot, registers);
                }
            }
            return;
        }
    }
}

/// Records the stack of the task that `slot`'s thread runs, if any.
///
/// # Safety
///
/// `registers` must be those of `slot`'s thread, which stands still or is
/// this one.
unsafe fn record_sample(slot: &Slot, registers: Registers) {
    let base = slot.base.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let high = base + STACK_ALIGN;
    // Between switching stacks the thread is not on the task's stack yet.
    if registers.sp < base + STACK_FLOOR || registers.sp >= high {
        return;
    }
    let mut frames = [0usize; MAX_FRAMES];
    frames[0] = registers.pc;
    let mut n = 1;
    // On arm64 a function that calls nothing may keep its return address
    // in the link register without a frame of its own; Hex functions
    // always have one.
    if let Some(lr) = registers.lr {
        let lr = strip(lr);
        let fp = registers.fp;
        let framed =
            holds_frame(fp, registers.sp, high) && strip(*((fp + 8) as *const usize)) == lr;
        if lr != 0 && !framed && !crate::unwind::in_hex_code(registers.pc) {
            frames[1] = lr;
            n = 2;
        }
    }
    let n = walk(registers.fp, registers.sp, high, &mut frames, n);
    let ring = slot.ring.load(Ordering::Acquire);
    if ring.is_null() || !(*ring).push(&frames[..n]) {
        LOST.fetch_add(1, Ordering::Relaxed);
    }
}

/// The frame pointer of the function this is inlined into.
#[inline(always)]
fn frame_pointer() -> usize {
    let fp: usize;
    // SAFETY: reads a register.
    #[cfg(target_arch = "aarch64")]
    unsafe {
        std::arch::asm!("mov {}, x29", out(reg) fp, options(nomem, nostack, preserves_flags));
    }
    // SAFETY: reads a register.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        std::arch::asm!("mov {}, rbp", out(reg) fp, options(nomem, nostack, preserves_flags));
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        fp = 0;
    }
    fp
}

/// Adds an allocation or a copy, with the stack of the running task.
#[inline(never)]
fn record_event(kind: Kind, count: f64, bytes: f64) {
    let Some(profile) = PROFILE.get() else {
        return;
    };
    let Some(header) = crate::unwind::current_header() else {
        return;
    };
    let base = crate::task::region_of(header as usize);
    let mut frames = [0usize; MAX_FRAMES];
    // SAFETY: the running task's stack, which is mapped.
    let n = unsafe {
        walk(
            frame_pointer(),
            base + STACK_FLOOR,
            base + STACK_ALIGN,
            &mut frames,
            0,
        )
    };
    let mut events = profile.events.lock().unwrap_or_else(|e| e.into_inner());
    let weight = events.entry((kind, frames[..n].to_vec())).or_default();
    weight.count += count;
    weight.bytes += bytes;
}

/// Records a copy-on-write copy of `bytes` bytes.
#[inline]
pub fn copied(bytes: usize) {
    if ON.load(Ordering::Relaxed) {
        record_event(Kind::Copy, 1.0, bytes as f64);
    }
}

/// Counts a heap allocation of `size` bytes, now and then sampled.
#[inline(always)]
pub fn allocated(size: usize) {
    if ON.load(Ordering::Relaxed) {
        allocated_slowly(size);
    }
}

thread_local! {
    /// The bytes left before the next allocation sample; negative before
    /// the first.
    static UNTIL: Cell<i64> = const { Cell::new(-1) };
    static SEED: Cell<u64> = const { Cell::new(0) };
}

#[cold]
#[inline(never)]
fn allocated_slowly(size: usize) {
    let left = match UNTIL.with(Cell::get) {
        left if left < 0 => next_gap(),
        left => left,
    };
    let left = left - size as i64;
    if left > 0 {
        UNTIL.with(|u| u.set(left));
        return;
    }
    UNTIL.with(|u| u.set(next_gap()));
    // The allocations of this size one sample stands for (Go's
    // `scaleHeapSample`).
    let size = size as f64;
    let count = 1.0 / (1.0 - (-size / ALLOC_RATE as f64).exp());
    record_event(Kind::Alloc, count, count * size);
}

/// A random distance to the next allocation sample, exponentially
/// distributed with mean [`ALLOC_RATE`].
fn next_gap() -> i64 {
    let mut x = SEED.with(Cell::get);
    if x == 0 {
        let marker = 0u8;
        x = (&marker as *const u8 as u64) ^ 0x9e37_79b9_7f4a_7c15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    SEED.with(|s| s.set(x));
    let unit = ((x >> 11) as f64 + 1.0) / (1u64 << 53) as f64;
    (-unit.ln() * ALLOC_RATE as f64) as i64 + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_keep_stacks_until_drained() {
        let ring = Ring::new();
        assert!(ring.push(&[1, 2, 3]));
        assert!(ring.push(&[1, 2, 3]));
        assert!(ring.push(&[4]));
        let mut stacks = HashMap::new();
        ring.drain(&mut stacks);
        assert_eq!(stacks[&vec![1, 2, 3]], 2);
        assert_eq!(stacks[&vec![4]], 1);
        ring.drain(&mut stacks);
        assert_eq!(stacks.len(), 2);
    }

    #[test]
    fn a_full_ring_refuses_and_wraps_once_drained() {
        let ring = Ring::new();
        let frames = [7usize; MAX_FRAMES];
        let fits = RING / (MAX_FRAMES + 1);
        for _ in 0..fits {
            assert!(ring.push(&frames));
        }
        assert!(!ring.push(&frames));
        let mut stacks = HashMap::new();
        ring.drain(&mut stacks);
        assert_eq!(stacks[&frames.to_vec()], fits as u64);
        // Past the end of the words, the stack wraps around.
        for _ in 0..fits {
            assert!(ring.push(&frames));
        }
        let mut again = HashMap::new();
        ring.drain(&mut again);
        assert_eq!(again[&frames.to_vec()], fits as u64);
    }

    #[test]
    fn a_frame_pointer_that_is_no_address_ends_the_walk() {
        // D421: -8 passed the check of the end of the stack, as adding the
        // size of a frame wrapped around: the walk, in a signal handler,
        // then read address 0.
        let stack = [0usize; 4];
        let low = stack.as_ptr() as usize;
        let high = low + size_of_val(&stack);
        let mut frames = [0usize; MAX_FRAMES];
        for fp in [-1isize, -8, -16, 0, 1].map(|fp| fp as usize) {
            // SAFETY: the array above.
            assert_eq!(unsafe { walk(fp, low, high, &mut frames, 0) }, 0);
        }
        assert!(holds_frame(high - 16, low, high));
        assert!(!holds_frame(high - 8, low, high));
        assert!(!holds_frame(low + 4, low, high));
    }

    #[test]
    fn a_walk_follows_frames_and_stops_at_a_broken_chain() {
        // Two frames, each `[next, return address]`, in a fake stack.
        let mut stack = [0usize; 16];
        let words = stack.as_mut_ptr();
        let at = |i: usize| words as usize + 8 * i;
        // SAFETY: every index is inside `stack`.
        let set = |i: usize, value: usize| unsafe { *words.add(i) = value };
        let (a, c) = (at(2), at(10));
        set(2, c);
        set(3, 0x1111);
        set(10, 0);
        set(11, 0x3333);
        let low = at(0);
        let high = at(15) + 8;
        let mut frames = [0usize; MAX_FRAMES];
        frames[0] = 0x9999;
        // SAFETY: the fake stack is readable.
        let n = unsafe { walk(a, low, high, &mut frames, 1) };
        assert_eq!(&frames[..n], &[0x9999, 0x1111, 0x3333]);
        // A next frame below the current one ends the walk.
        set(2, at(1));
        let mut frames = [0usize; MAX_FRAMES];
        // SAFETY: as above.
        let n = unsafe { walk(a, low, high, &mut frames, 0) };
        assert_eq!(&frames[..n], &[0x1111]);
        // A frame outside the bounds is not read.
        let mut frames = [0usize; MAX_FRAMES];
        // SAFETY: as above.
        let n = unsafe { walk(high, low, high, &mut frames, 0) };
        assert_eq!(n, 0);
    }

    #[test]
    fn hz_is_clamped_and_defaults() {
        assert_eq!(hz_of(None), 1000);
        assert_eq!(hz_of(Some("250")), 250);
        assert_eq!(hz_of(Some("0")), 1);
        assert_eq!(hz_of(Some("1000000")), 10_000);
        assert_eq!(hz_of(Some("fast")), 1000);
    }

    #[test]
    fn gaps_average_the_rate() {
        let n = 20_000;
        let total: i64 = (0..n).map(|_| next_gap()).sum();
        let mean = total as f64 / n as f64;
        let rate = ALLOC_RATE as f64;
        assert!((mean - rate).abs() < rate * 0.05, "mean {mean}");
    }
}
