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
    let fd = PIPE.load(Ordering::Relaxed);
    if fd >= 0 {
        let byte = signal as u8;
        // SAFETY: `write` is async-signal-safe, on a pipe this module owns.
        unsafe { libc::write(fd, (&raw const byte).cast(), 1) };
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
/// below a task's stack ends the program with a message (D428).
///
/// The check at the start of each function panics, and stops only the task,
/// while [`crate::task::RED_ZONE`] bytes are left. A frame larger than that
/// can pass it and touch the guard, which is a fault: SIGBUS on macOS and
/// SIGSEGV on Linux. Its handler needs a stack of its own, as the task has
/// none left. Nothing is unwound, so it cannot stop only the task.
///
/// AddressSanitizer has its own handler, and loom no stacks.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
pub(crate) struct Alternate {
    /// Never read or written here.
    stack: Vec<u8>,
}

#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
impl Alternate {
    /// Enough for the handler and for what the kernel saves on it, which on
    /// x86-64 with all its vector registers is some 11 KB.
    const SIZE: usize = 64 << 10;

    /// For this thread. None where something else has a handler for faults,
    /// as Rust's own programs and tests do.
    pub(crate) fn new() -> Option<Alternate> {
        static HANDLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !HANDLED.get_or_init(|| handle_fault(libc::SIGSEGV) & handle_fault(libc::SIGBUS)) {
            return None;
        }
        let mut stack: Vec<u8> = Vec::with_capacity(Alternate::SIZE);
        let new = libc::stack_t {
            ss_sp: stack.as_mut_ptr().cast(),
            ss_flags: 0,
            ss_size: Alternate::SIZE,
        };
        // SAFETY: memory of this size that lives until `drop` takes it back.
        let set = unsafe { libc::sigaltstack(&new, std::ptr::null_mut()) };
        // So the handler does not make this thread's copy.
        crate::task::in_guard(0);
        (set == 0).then_some(Alternate { stack })
    }
}

#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
impl Drop for Alternate {
    fn drop(&mut self) {
        let none = libc::stack_t {
            ss_sp: self.stack.as_mut_ptr().cast(),
            ss_flags: libc::SS_DISABLE,
            ss_size: Alternate::SIZE,
        };
        // SAFETY: this thread is on its own stack here and not on that one.
        unsafe { libc::sigaltstack(&none, std::ptr::null_mut()) };
    }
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

#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
extern "C" fn on_fault(
    signal: libc::c_int,
    info: *mut libc::siginfo_t,
    _context: *mut libc::c_void,
) {
    // SAFETY: the kernel gives the handler the signal's own `info`.
    let address = unsafe { (*info).si_addr() } as usize;
    if crate::task::in_guard(address) {
        crate::io::last_words(
            b"panic: stack overflow\n  a function called here needs more than 64 KB of stack, \
              so this ends the program and not only its task\n",
        );
        // SAFETY: ends the process, without what may wait for this thread.
        unsafe { libc::_exit(crate::panic::PANIC_STATUS) };
    }
    // Any other fault is a bug: the instruction runs again when this
    // returns, and then does what it does without a handler.
    // SAFETY: back to the default action.
    unsafe { libc::signal(signal, libc::SIG_DFL) };
}
