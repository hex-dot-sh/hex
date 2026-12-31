//! A crate that starts the program on a phone (D462, D479), as SDL does for a
//! game.

use hex_ffi::{export, start, Program};
use std::ffi::{c_char, c_int};
use std::sync::atomic::{AtomicI64, Ordering};

static STARTS: AtomicI64 = AtomicI64::new(0);

#[start]
fn begin(argc: c_int, argv: *mut *mut c_char, program: Program) -> c_int {
    STARTS.fetch_add(1, Ordering::SeqCst);
    // SAFETY: once, with the arguments of the app.
    unsafe { program(argc, argv) }
}

/// How often this crate started the program, less what it should have.
#[export]
pub fn starts_too_many() -> i64 {
    let is_app = cfg!(any(target_os = "ios", target_os = "android"));
    STARTS.load(Ordering::SeqCst) - i64::from(is_app)
}

/// What `Main.java` calls, on a thread of its own.
#[cfg(target_os = "android")]
#[no_mangle]
extern "C" fn Java_sh_hex_start_Main_start(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
    bytes: i32,
) -> c_int {
    extern "C" {
        fn hex_start_app(argc: c_int, argv: *mut *mut c_char) -> c_int;
    }
    let args = ["start".to_string(), bytes.to_string()];
    let args = args.map(|arg| std::ffi::CString::new(arg).unwrap().into_raw());
    let mut args = [args[0], args[1], std::ptr::null_mut()];
    // SAFETY: two texts and the end, which stay.
    unsafe { hex_start_app(2, args.as_mut_ptr()) }
}
