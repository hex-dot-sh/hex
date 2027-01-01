//! The start of a Hex program. The compiler writes the C `main`, which
//! calls [`hex_start`] with the program's `hex_main`; the runtime has no
//! `main` of its own, so Rust code can link it too.
//!
//! `hex_start` passes the arguments after the program name to `hex_main` as
//! an `array<string>` (D8). The compiler writes `hex_main`: it takes over
//! the array, runs the program's `main`, prints its error if it returns one
//! (D7), and returns the exit status, 0 or 1. Then standard output is
//! flushed. `main` runs as the first task of the scheduler (T63, T64).
//!
//! A panic in `main` unwinds it like any task (D22); then the top-level
//! values are released with `hex_release_globals`, the panic is written to
//! standard error, and the exit status is 101 (D7).
//!
//! With `HEX_STATS` set, the counts of `crate::stats` are printed as the
//! program ends (T80).
//!
//! With `HEX_LEAK_CHECK` set to anything but `0`, objects still allocated
//! at the end are reported on standard error, and a program that would
//! have exited with 0 exits with 1, so tests can find missing releases.

use crate::array;
use crate::object::{live_objects, Header};
use crate::string::hex_string_new;

/// The arguments after the program name, as an `array<string>`.
///
/// # Safety
///
/// `argv` must hold `argc` C strings.
pub unsafe fn program_args(argc: i32, argv: *const *const std::ffi::c_char) -> *mut Header {
    // The C library's are in the console's code page.
    #[cfg(windows)]
    let items: Vec<*mut Header> = {
        let _ = (argc, argv);
        (std::env::args_os().skip(1))
            .map(|arg| {
                let arg = arg.to_string_lossy();
                hex_string_new(arg.as_ptr(), arg.len() as u64)
            })
            .collect()
    };
    #[cfg(not(windows))]
    // Any bytes may come, as in the name of an old file, and a string of Hex
    // is UTF-8: Rust code that takes one as `&str` counts on it.
    let items: Vec<*mut Header> = (1..argc.max(1) as usize)
        .map(|i| {
            let arg = std::ffi::CStr::from_ptr(*argv.add(i)).to_string_lossy();
            hex_string_new(arg.as_ptr(), arg.len() as u64)
        })
        .collect();
    array::of_objects(&items)
}

/// Flushes standard output and runs the leak check; returns the final exit
/// status.
pub fn finish(status: i32, leak_check: bool) -> i32 {
    crate::io::flush_stdout();
    // What the immortal values hold is counted like any other (T88).
    crate::object::release_immortals();
    crate::prof::finish();
    if let Some(report) = crate::stats::report() {
        crate::io::write_stderr(report.as_bytes());
    }
    match leak_report(live_objects(), leak_check) {
        Some(report) => {
            crate::io::write_stderr(report.as_bytes());
            if status == 0 {
                1
            } else {
                status
            }
        }
        None => status,
    }
}

fn leak_report(live: i64, leak_check: bool) -> Option<String> {
    (leak_check && live != 0).then(|| {
        let objects = if live == 1 {
            "object was"
        } else {
            "objects were"
        };
        format!("leak check: {live} {objects} never freed\n")
    })
}

/// The program's entry point, written by the compiler.
pub type Main = unsafe extern "C" fn(args: *mut Header) -> i32;

/// Releases the top-level values that are set, written by the compiler.
pub type Release = unsafe extern "C" fn();

/// Runs a Hex program from the C `main`; returns the exit status.
///
/// # Safety
///
/// `argv` must hold `argc` C strings, and `main`, `release` and `table`
/// must be the program's `hex_main`, `hex_release_globals` and
/// `hex_code_table`.
#[no_mangle]
pub unsafe extern "C" fn hex_start(
    argc: i32,
    argv: *const *const std::ffi::c_char,
    main: Main,
    release: Release,
    table: *const u64,
) -> i32 {
    #[cfg(unix)]
    crate::system::prepare();
    #[cfg(not(feature = "loom"))]
    crate::reactor::prepare();
    // SAFETY: the compiler's table, which lives as long as the program.
    unsafe { crate::unwind::register(table) };
    crate::io::flush_at_exit();
    // Rust has not started this thread, so nothing else holds its handle. The
    // semaphore in it, with which the thread waits, may not be given back in
    // a child of `fork` that ends by `exit`: macOS ends the child (D493).
    let _this_thread = std::thread::current();
    if argc > 0 && !argv.is_null() {
        // SAFETY: `argv` holds `argc` C strings, as the caller promises.
        let name = unsafe { std::ffi::CStr::from_ptr(*argv) };
        crate::flag::set_program(&name.to_string_lossy());
    }
    let leak_check = std::env::var("HEX_LEAK_CHECK").is_ok_and(|v| !v.is_empty() && v != "0");
    if leak_check {
        // Before the first object, the arguments, is made.
        crate::object::count_live_objects();
    }
    if std::env::var("HEX_STATS").is_ok_and(|v| !v.is_empty() && v != "0") {
        crate::stats::enable();
    }
    if let Some(path) = std::env::var("HEX_PROF").ok().filter(|p| !p.is_empty()) {
        crate::prof::start(path);
    }
    /// The arguments, handed to the first task.
    struct Args(*mut Header);
    // SAFETY: nothing else holds the array; the task takes it over.
    unsafe impl Send for Args {}
    let args = Args(program_args(argc, argv));
    let status = crate::sched::run_main(move || {
        let args = args;
        // SAFETY: the array for `main`, which nothing else has yet.
        #[cfg(feature = "asan")]
        unsafe {
            crate::asan::probe(args.0)
        };
        // SAFETY: `main` is the program's `hex_main`, which takes over the
        // array, and this is the first task.
        unsafe {
            let main: crate::unwind::Entry = std::mem::transmute(main);
            match crate::unwind::enter(main, args.0 as usize, 0) {
                Some(status) => status as i32,
                None => {
                    release();
                    // `main` is in no scope, so nothing cancels it.
                    let text = crate::unwind::take_failure()
                        .map_or_else(|| "panic\n".to_string(), |f| f.text);
                    crate::io::write_stderr(text.as_bytes());
                    crate::panic::PANIC_STATUS
                }
            }
        }
    });
    finish(status, leak_check)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, test_lock};
    use std::ffi::CString;

    #[test]
    fn arguments_leave_out_the_program_name() {
        let _lock = test_lock();
        let live = live_objects();
        let args: Vec<CString> = ["./hello", "--port", "8080"]
            .iter()
            .map(|a| CString::new(*a).unwrap())
            .collect();
        let argv: Vec<*const std::ffi::c_char> = args.iter().map(|a| a.as_ptr()).collect();
        unsafe {
            let array = program_args(3, argv.as_ptr());
            assert_eq!(array::len(array), 2);
            assert_eq!(crate::string::bytes(&array::object_at(array, 0)), b"--port");
            assert_eq!(crate::string::bytes(&array::object_at(array, 1)), b"8080");
            hex_dec(array);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn finish_keeps_the_status_without_a_leak_check() {
        assert_eq!(finish(0, false), 0);
        assert_eq!(finish(1, false), 1);
    }

    #[test]
    fn leak_report_only_when_asked_and_leaking() {
        assert_eq!(leak_report(0, true), None);
        assert_eq!(leak_report(3, false), None);
        assert_eq!(
            leak_report(1, true).as_deref(),
            Some("leak check: 1 object was never freed\n")
        );
    }
}
