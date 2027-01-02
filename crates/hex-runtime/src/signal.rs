//! SIGTERM and SIGINT while an HTTP server runs (D48, T73), and the faults
//! of a stack overflow (D428, [`Alternate`]).
//!
//! The first time a server starts, a handler is installed for both. It
//! only writes the signal's number to a pipe, which is all a handler may
//! safely do; a thread reads it and starts a graceful shutdown of every
//! server. When no server is left to shut down, or a second signal comes
//! while they are shutting down, the signal does what it does by default
//! and ends the program, so Ctrl-C still works.
//!
//! On Windows Ctrl-C and closing the console do the same, through a handler
//! that the system calls on a thread of its own.

#[cfg(unix)]
use std::sync::atomic::{AtomicI32, Ordering};
#[cfg(unix)]
use std::sync::Once;

/// Installs the handler, once.
#[cfg(windows)]
pub fn install() {
    crate::windows::on_console_end(crate::http::shutdown_all);
}

#[cfg(unix)]
static PIPE: AtomicI32 = AtomicI32::new(-1);

#[cfg(unix)]
extern "C" fn on_signal(signal: libc::c_int) {
    if crate::system::is_copy_already() {
        return in_child(signal);
    }
    let fd = PIPE.load(Ordering::Relaxed);
    if fd >= 0 {
        let byte = signal as u8;
        // SAFETY: `write` is async-signal-safe, on a pipe this module owns.
        unsafe { libc::write(fd, (&raw const byte).cast(), 1) };
    }
}

/// The signal came to a child that a native crate made with `fork`, which has
/// a copy of the handler and the very pipe of the program: the program would
/// shut its servers down, and the child would live on. So the signal does in
/// the child what it does by default (D495). A handler that the crate has put
/// in the place of this one, and that calls it, decides for itself.
///
/// The child may not have left `fork` yet. `raise` fails there on macOS, as
/// it means the thread by a name that only the program has (D496).
#[cfg(unix)]
fn in_child(signal: libc::c_int) {
    // SAFETY: plain calls that a handler may make. The signal is held back
    // until this one returns, and then ends the child.
    unsafe {
        let mut now: libc::sigaction = std::mem::zeroed();
        let asked = libc::sigaction(signal, std::ptr::null(), &mut now);
        if asked == 0 && now.sa_sigaction == on_signal as *const () as usize {
            libc::signal(signal, libc::SIG_DFL);
            libc::kill(crate::system::process_id(), signal);
        }
    }
}

/// Installs the handlers, once.
#[cfg(unix)]
pub fn install() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let mut fds = [0; 2];
        // SAFETY: plain calls on descriptors this function makes.
        unsafe {
            if libc::pipe(fds.as_mut_ptr()) < 0 {
                return;
            }
            for fd in fds {
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            }
        }
        PIPE.store(fds[1], Ordering::Relaxed);
        crate::system::know_program();
        let reader = fds[0];
        let started = std::thread::Builder::new()
            .name("hex-signals".to_string())
            .spawn(move || watch(reader));
        if started.is_err() {
            return;
        }
        for signal in [libc::SIGTERM, libc::SIGINT] {
            // SAFETY: a handler that only writes to a pipe.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as *const () as usize;
                action.sa_flags = libc::SA_RESTART;
                libc::sigemptyset(&mut action.sa_mask);
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    });
}

#[cfg(unix)]
fn watch(reader: libc::c_int) {
    loop {
        let mut byte = 0u8;
        // SAFETY: reading one byte into a local.
        let n = unsafe { libc::read(reader, (&raw mut byte).cast(), 1) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n != 1 {
            return;
        }
        if !crate::http::shutdown_all() {
            // SAFETY: back to the default action, which ends the program.
            unsafe {
                libc::signal(byte as libc::c_int, libc::SIG_DFL);
                libc::raise(byte as libc::c_int);
            }
        }
    }
}

/// While it lives, a stack overflow on this thread that reaches the guard
/// below a task's stack ends the program with a message (D428), and so does
/// one that reaches the guard below the thread's own stack, where a blocking
/// call runs (D487).
///
/// The check at the start of each function panics, and stops only the task,
/// while [`crate::task::RED_ZONE`] bytes are left. A frame larger than that
/// can pass it and touch the guard, which is a fault: SIGBUS on macOS and
/// SIGSEGV on Linux. Its handler needs a stack of its own, as the task has
/// none left. Nothing is unwound, so it cannot stop only the task. Rust has no
/// such check, and a function of a crate that recurses in a blocking call goes
/// on to the guard.
///
/// AddressSanitizer has its own handler, and loom no stacks.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
pub(crate) struct Alternate {
    /// A page that nothing may touch, and the stack above it.
    region: *mut libc::c_void,
}

#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
impl Alternate {
    /// Twice what macOS says a handler may want (`SIGSTKSZ`), as the handlers
    /// of native crates run here too; the system gives memory for what is
    /// used. One that uses more ends the program at the page below, as it
    /// would in C, and does not write over what is there (D493).
    const SIZE: usize = 256 << 10;

    fn page() -> usize {
        // SAFETY: asks for the size of a page.
        usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096)
    }

    /// Whether this thread has a stack for handlers already.
    fn is_there() -> bool {
        // SAFETY: only asks what the thread has.
        unsafe {
            let mut has: libc::stack_t = std::mem::zeroed();
            libc::sigaltstack(std::ptr::null(), &mut has);
            has.ss_flags & libc::SS_DISABLE == 0
        }
    }

    fn of(region: *mut libc::c_void, flags: libc::c_int) -> libc::stack_t {
        libc::stack_t {
            ss_sp: region.wrapping_byte_add(Alternate::page()),
            ss_flags: flags,
            ss_size: Alternate::SIZE,
        }
    }

    /// For this thread. Where something else has a handler for faults, only if
    /// the thread has no such stack, which Rust's own programs and tests give
    /// it: a crate may have set a handler before `main`, which could say
    /// nothing of an overflow without one (D495).
    pub(crate) fn new() -> Option<Alternate> {
        static HANDLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let handled = || handle_fault(libc::SIGSEGV) & handle_fault(libc::SIGBUS);
        if !HANDLED.get_or_init(handled) && Alternate::is_there() {
            return None;
        }
        // SAFETY: new memory of this size, whose first page is taken back.
        let region = unsafe {
            let region = libc::mmap(
                std::ptr::null_mut(),
                Alternate::page() + Alternate::SIZE,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            );
            if region == libc::MAP_FAILED {
                return None;
            }
            libc::mprotect(region, Alternate::page(), libc::PROT_NONE);
            region
        };
        let stack = Alternate { region };
        // SAFETY: memory of this size that lives until `drop` takes it back.
        let set = unsafe { libc::sigaltstack(&Alternate::of(region, 0), std::ptr::null_mut()) };
        // So the handler does not make this thread's copies.
        crate::task::in_guard(0);
        OWN_GUARD.with(|own| own.set(own_guard()));
        (set == 0).then_some(stack)
    }
}

#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
impl Drop for Alternate {
    fn drop(&mut self) {
        let none = Alternate::of(self.region, libc::SS_DISABLE);
        // SAFETY: this thread is on its own stack here and not on that one,
        // whose memory `new` got.
        unsafe {
            libc::sigaltstack(&none, std::ptr::null_mut());
            libc::munmap(self.region, Alternate::page() + Alternate::SIZE);
        }
    }
}

#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
thread_local! {
    /// Where the guard below this thread's own stack starts and ends.
    static OWN_GUARD: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// The guard below the stack of this thread, and as much again above it:
/// whether the system counts it as part of the stack is not the same
/// everywhere. Nothing of a stack that is whole is there, as no thread of the
/// scheduler comes that near to its end but by an overflow.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
fn own_guard() -> (usize, usize) {
    // SAFETY: asks for the size of a page.
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096);
    #[cfg(target_vendor = "apple")]
    let (lowest, guard) = {
        // SAFETY: these only read what the system knows of this thread, and
        // the first gives the end of the stack, from which it grows down.
        let (end, size) = unsafe {
            let this = libc::pthread_self();
            let end = libc::pthread_get_stackaddr_np(this);
            (end as usize, libc::pthread_get_stacksize_np(this))
        };
        (end.saturating_sub(size), page)
    };
    #[cfg(not(target_vendor = "apple"))]
    let (lowest, guard) = {
        let (mut low, mut size, mut guard) = (std::ptr::null_mut(), 0, 0);
        // SAFETY: `attr` is made by the first call, read by the next two and
        // ended by the last.
        unsafe {
            let mut attr: libc::pthread_attr_t = std::mem::zeroed();
            if libc::pthread_getattr_np(libc::pthread_self(), &mut attr) != 0 {
                return (0, 0);
            }
            libc::pthread_attr_getstack(&attr, &mut low, &mut size);
            libc::pthread_attr_getguardsize(&attr, &mut guard);
            libc::pthread_attr_destroy(&mut attr);
        }
        (low as usize, guard.max(page))
    };
    (lowest.saturating_sub(guard), lowest + guard)
}

/// Installs [`on_fault`] for `signal`, where nothing else has one.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
fn handle_fault(signal: libc::c_int) -> bool {
    // SAFETY: a handler that only reads what does not change, writes to
    // descriptors and ends the program.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        libc::sigaction(signal, std::ptr::null(), &mut action);
        if action.sa_sigaction != libc::SIG_DFL {
            return false;
        }
        action.sa_sigaction = on_fault as *const () as usize;
        action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(signal, &action, std::ptr::null_mut()) == 0
    }
}

/// Ends the program with a message, for the handler of a fault.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
fn ends(message: &[u8]) -> ! {
    static ENDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // Another thread may run into the same a moment later: it is said once.
    while ENDS.swap(true, Ordering::SeqCst) {
        // SAFETY: waits for a signal.
        unsafe { libc::pause() };
    }
    crate::io::last_words(message);
    // SAFETY: ends the process, without what may wait for this thread.
    unsafe { libc::_exit(crate::panic::PANIC_STATUS) }
}

#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
extern "C" fn on_fault(
    signal: libc::c_int,
    info: *mut libc::siginfo_t,
    _context: *mut libc::c_void,
) {
    // SAFETY: the kernel gives the handler the signal's own `info`.
    let address = unsafe { (*info).si_addr() } as usize;
    if crate::task::in_guard(address) {
        ends(
            b"panic: stack overflow\n  a function called here needs more than 64 KB of stack, \
              so this ends the program and not only its task\n",
        );
    }
    let (from, to) = OWN_GUARD.with(std::cell::Cell::get);
    if (from..to).contains(&address) {
        ends(
            b"panic: stack overflow\n  a blocking call needs more than the whole stack of its \
              thread, so this ends the program and not only its task\n",
        );
    }
    if signal == libc::SIGBUS && crate::mapped::has(address) {
        ends(
            b"panic: a file of a SQLite database was cut while the program used it, or its disk \
              is gone\n  SQLite has the file with the end `-shm` in memory, and with \
              `pragma mmap_size` the database too, so this ends the program and not only its \
              task\n",
        );
    }
    // Any other fault is a bug: the instruction runs again when this
    // returns, and then does what it does without a handler.
    // SAFETY: back to the default action.
    unsafe { libc::signal(signal, libc::SIG_DFL) };
}

#[cfg(all(test, unix, not(feature = "asan"), not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn a_handler_that_was_there_first_has_a_stack_on_every_thread() {
        // Attack round 37 (D495). A test has the handler of Rust for faults,
        // as a program has that of a crate that sets one before `main`. Rust
        // gives the threads that it starts a stack for it, and nobody those
        // of the C library.
        extern "C" fn thread(_: *mut libc::c_void) -> *mut libc::c_void {
            assert!(!Alternate::is_there());
            let stack = Alternate::new();
            assert!(stack.is_some() && Alternate::is_there());
            drop(stack);
            assert!(!Alternate::is_there());
            std::ptr::null_mut()
        }
        std::thread::spawn(|| assert!(Alternate::is_there() && Alternate::new().is_none()))
            .join()
            .unwrap();
        // SAFETY: a thread that takes and gives nothing, and is waited for.
        unsafe {
            let mut id = std::mem::zeroed();
            let none = std::ptr::null_mut();
            assert_eq!(
                libc::pthread_create(&mut id, std::ptr::null(), thread, none),
                0
            );
            assert_eq!(libc::pthread_join(id, std::ptr::null_mut()), 0);
        }
    }
}
