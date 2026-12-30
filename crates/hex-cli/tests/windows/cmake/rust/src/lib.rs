//! C and C++ from CMake and from `cc`, for the target of the program.

use std::ffi::{c_char, CStr};

use hex_ffi::export;

extern "C" {
    fn sum_of_squares(count: i32) -> i32;
    fn words(count: i32) -> *const c_char;
}

#[export]
pub fn made_with_cmake(count: i32) -> i32 {
    // SAFETY: it takes any number.
    unsafe { sum_of_squares(count) }
}

#[export]
pub fn made_with_cc(count: i32) -> String {
    // SAFETY: it gives a text that is there until it is called again.
    unsafe { CStr::from_ptr(words(count)) }
        .to_string_lossy()
        .into_owned()
}
