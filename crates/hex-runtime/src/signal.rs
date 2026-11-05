//! SIGTERM and SIGINT while an HTTP server runs (D48, T73).
//!
//! The first time a server starts, a handler is installed for both. It
//! only writes the signal's number to a pipe, which is all a handler may
//! safely do; a thread reads it and starts a graceful shutdown of every
//! server. When no server is left to shut down, or a second signal comes
//! while they are shutting down, the signal does what it does by default
//! and ends the program, so Ctrl-C still works.

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Once;

static PIPE: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_signal(signal: libc::c_int) {
    let fd = PIPE.load(Ordering::Relaxed);
    if fd >= 0 {
        let byte = signal as u8;
        // SAFETY: `write` is async-signal-safe, on a pipe this module owns.
        unsafe { libc::write(fd, (&raw const byte).cast(), 1) };
    }
}

/// Installs the handlers, once.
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
