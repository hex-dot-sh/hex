//! What the runtime needs from Windows x86-64 and does not have yet, tried
//! apart from it (D398): stacks of its own with a guard page, switching
//! between them, and the two ways a panic unwinds
//! (`crates/hex-runtime/src/unwind.rs`). `code.c` stands in for compiled
//! Hex code. `expected.txt` is what it prints; with the argument `panic` it
//! ends as a panic in `main` does, with status 101.

mod arch;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};

extern "C-unwind" {
    fn code_deep(depth: u64, panics: u64) -> u64;
}

extern "system" {
    fn VirtualAlloc(at: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualFree(at: *mut u8, size: usize, kind: u32) -> i32;
    fn VirtualProtect(at: *mut u8, size: usize, protect: u32, old: *mut u32) -> i32;
}

const COMMIT_RESERVE: u32 = 0x3000;
const RELEASE: u32 = 0x8000;
const NO_ACCESS: u32 = 1;
const READ_WRITE: u32 = 4;

const STACK: usize = 256 * 1024;
const GUARD: usize = 4096;

/// A task: a stack of its own, and where it and its switcher stopped.
struct Task {
    stack: *mut u8,
    sp: *mut u8,
    back: *mut u8,
    /// The frame of the innermost `probe_enter`.
    entry: usize,
    done: bool,
    work: Option<Box<dyn FnOnce()>>,
}

thread_local! {
    static CURRENT: Cell<*mut Task> = const { Cell::new(std::ptr::null_mut()) };
    /// The innermost `probe_enter` outside a task.
    static MAIN_ENTRY: Cell<usize> = const { Cell::new(0) };
}

/// Never inlined: a task can go on on another thread, where the address of
/// a thread-local read before is wrong.
#[inline(never)]
fn current() -> *mut Task {
    CURRENT.get()
}

#[inline(never)]
fn set_current(task: *mut Task) {
    CURRENT.set(task)
}

impl Task {
    fn new(work: impl FnOnce() + 'static) -> Box<Task> {
        let mut task = Box::new(Task {
            stack: std::ptr::null_mut(),
            sp: std::ptr::null_mut(),
            back: std::ptr::null_mut(),
            entry: 0,
            done: false,
            work: Some(Box::new(work)),
        });
        let arg: *mut Task = &mut *task;
        // SAFETY: a new mapping, whose lowest page becomes the guard.
        unsafe {
            let stack = VirtualAlloc(std::ptr::null_mut(), STACK, COMMIT_RESERVE, READ_WRITE);
            assert!(!stack.is_null(), "VirtualAlloc failed");
            let mut old = 0;
            assert!(VirtualProtect(stack, GUARD, NO_ACCESS, &mut old) != 0);
            task.stack = stack;
            task.sp = arch::prepare(
                stack,
                stack.add(GUARD),
                stack.add(STACK),
                run as *const () as *const u8,
                arg.cast(),
            );
        }
        task
    }

    /// Runs the task until it yields or ends; true while it is not done.
    fn go(&mut self) -> bool {
        let before = current();
        set_current(self);
        // SAFETY: `sp` is from `prepare` or the last switch away.
        unsafe { arch::probe_switch(&mut self.back, self.sp) };
        set_current(before);
        !self.done
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        // SAFETY: mapped in `new`, and nothing runs on it.
        unsafe { VirtualFree(self.stack, 0, RELEASE) };
    }
}

unsafe extern "C" fn run(task: *mut Task) {
    // SAFETY: `go` keeps the task alive while it runs.
    unsafe {
        let work = (*task).work.take().unwrap();
        work();
        (*task).done = true;
        arch::probe_switch(&mut (*task).sp, (*task).back);
    }
}

/// Back to who runs the task; nothing outside a task.
#[no_mangle]
extern "C-unwind" fn probe_yield() {
    let task = current();
    if !task.is_null() {
        // SAFETY: the running task, whose switcher waits in `go`.
        unsafe { arch::probe_switch(&mut (*task).sp, (*task).back) };
    }
}

static RELEASED: AtomicUsize = AtomicUsize::new(0);

#[no_mangle]
extern "C" fn probe_released() {
    RELEASED.fetch_add(1, Ordering::Relaxed);
}

fn entry() -> *mut usize {
    let task = current();
    if task.is_null() {
        MAIN_ENTRY.with(Cell::as_ptr)
    } else {
        // SAFETY: the running task.
        unsafe { &raw mut (*task).entry }
    }
}

/// Calls `f(a, b)`; `None` when it unwound.
fn enter(f: *const (), a: u64, b: u64) -> Option<u64> {
    let mut result = 0;
    // SAFETY: `f` takes two words and gives one.
    let unwound = unsafe { arch::probe_enter(f, a, b, &mut result, entry()) };
    (unwound == 0).then_some(result)
}

// As in the runtime (`hex_raise`, `stop`).
#[repr(C, align(16))]
struct Exception {
    class: u64,
    cleanup: usize,
    private: [u64; 6],
}

type Stop = extern "C" fn(i32, i32, u64, *mut Exception, *mut c_void, *mut c_void) -> i32;

extern "C-unwind" {
    fn _Unwind_ForcedUnwind(exception: *mut Exception, stop: Stop, parameter: *mut c_void) -> i32;
}
extern "C" {
    fn _Unwind_GetGR(context: *mut c_void, register: i32) -> usize;
}

const END_OF_STACK: i32 = 16;
const FRAME_POINTER: i32 = 6;

#[no_mangle]
extern "C-unwind" fn probe_raise() {
    // SAFETY: the running task's entry, or the thread's.
    let to = unsafe { *entry() };
    let exception = Box::into_raw(Box::new(Exception {
        class: u64::from_be_bytes(*b"HEX\0UNWD"),
        cleanup: 0,
        private: [0; 6],
    }));
    // SAFETY: `stop` ends it at `probe_enter`.
    let code = unsafe { _Unwind_ForcedUnwind(exception, stop, to as *mut c_void) };
    println!("the unwinder stopped with {code}");
    std::process::exit(3);
}

extern "C" fn stop(
    _version: i32,
    actions: i32,
    _class: u64,
    exception: *mut Exception,
    context: *mut c_void,
    entry: *mut c_void,
) -> i32 {
    if actions & END_OF_STACK != 0 {
        println!("the unwinder did not find `probe_enter`");
        std::process::exit(4);
    }
    // SAFETY: the context of the frame it asks about.
    if unsafe { _Unwind_GetGR(context, FRAME_POINTER) } != entry as usize {
        return 0;
    }
    // SAFETY: boxed by `probe_raise`; `entry` is a live `probe_enter`.
    unsafe {
        drop(Box::from_raw(exception));
        arch::back_to_enter(entry as usize)
    }
}

/// Goes back to `probe_enter` with no unwinder, as Cranelift's code does.
extern "C" fn jump_back(_: u64, _: u64) -> u64 {
    // SAFETY: called through `enter`, whose frame is live.
    unsafe { arch::back_to_enter(*entry()) }
}

extern "C" fn add(a: u64, b: u64) -> u64 {
    a + b
}

fn deep(panics: u64) -> (Option<u64>, usize) {
    let before = RELEASED.load(Ordering::Relaxed);
    let result = enter(code_deep as *const (), 10, panics);
    (result, RELEASED.load(Ordering::Relaxed) - before)
}

fn unwound(what: &str, (result, released): (Option<u64>, usize)) {
    match result {
        None => println!("{what}: unwound, {released} frames released"),
        Some(n) => println!("{what}: returned {n} instead of unwinding"),
    }
}

thread_local!(static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) });

fn see(what: impl ToString) {
    SEEN.with_borrow_mut(|seen| seen.push(what.to_string()));
}

/// Moves a task to another thread, which its raw pointers do not allow.
struct Send_(Box<Task>);
// SAFETY: only one thread runs it at a time.
unsafe impl Send for Send_ {}

#[no_mangle]
extern "C" fn probe_main() -> i32 {
    std::panic::set_hook(Box::new(|panic| {
        if panic.payload_as_str() != Some("inner") {
            eprintln!("{panic}");
        }
    }));
    if std::env::args().nth(1).as_deref() == Some("panic") {
        println!("before");
        if deep(1) == (None, 10) {
            eprintln!("panic: from main");
            std::process::exit(101);
        }
        return 1;
    }
    println!("main: hello");

    let mut task = Task::new(|| {
        for x in ["a", "b", "c"] {
            see(x);
            probe_yield();
        }
    });
    for i in 1..=3 {
        see(i);
        task.go();
    }
    assert!(!task.go());
    let seen = SEEN.take();
    assert_eq!(seen, ["1", "a", "2", "b", "3", "c"]);
    println!("switch: 1 2 3 on one stack, a b c on the other");

    // Each side holds other values in the registers a callee must keep.
    let mut task = Task::new(|| loop {
        // SAFETY: only calls `probe_yield`.
        assert!(unsafe { arch::probe_keeps(0xaaaa, probe_yield) } == 1);
    });
    let other: *mut Task = &mut *task;
    thread_local!(static OTHER: Cell<*mut Task> = const { Cell::new(std::ptr::null_mut()) });
    OTHER.set(other);
    extern "C-unwind" fn go_other() {
        // SAFETY: the task above, alive until the end of the loop.
        unsafe { (*OTHER.get()).go() };
    }
    for _ in 0..1000 {
        // SAFETY: only calls `go_other`.
        assert!(unsafe { arch::probe_keeps(0x5555, go_other) } == 1);
    }
    println!("registers: kept over 1000 switches");

    let mut task = Send_(Task::new(|| {
        probe_yield();
        // The unwinder checks that frames lie in the thread's stack, whose
        // limits moved with the task.
        assert_eq!(deep(1), (None, 10));
    }));
    let first = std::thread::current().id();
    assert!(task.0.go());
    let second = std::thread::spawn(move || {
        let mut task = task;
        while task.0.go() {}
        std::thread::current().id()
    })
    .join()
    .expect("the other thread");
    assert_ne!(first, second);
    println!("threads: a task started on one thread ended on another");

    assert_eq!(enter(jump_back as *const (), 0, 0), None);
    let sum = enter(add as *const (), 40, 2);
    println!(
        "resume: back in enter with 1, then a call returned {}",
        sum.unwrap()
    );

    unwound("raise on main", deep(1));

    let mut panics = Task::new(|| unwound("raise in a task", deep(1)));
    let mut other = Task::new(|| {
        // Not how many it released: the other task releases in between.
        let (result, _) = deep(0);
        println!("other task: went on and returned {}", result.unwrap());
    });
    let before = RELEASED.load(Ordering::Relaxed);
    assert!(panics.go() && other.go());
    assert!(!panics.go() && !other.go());
    assert_eq!(RELEASED.load(Ordering::Relaxed) - before, 20);

    let mut task = Task::new(|| {
        let caught = catch_unwind(AssertUnwindSafe(|| {
            probe_yield();
            panic!("inner")
        }));
        let text = caught.unwrap_err();
        let text = text.downcast_ref::<&str>().unwrap();
        println!("rust panic in a task: caught `{text}`");
    });
    while task.go() {}

    println!("all passed");
    0
}
