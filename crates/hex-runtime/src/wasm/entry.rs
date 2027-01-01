//! The start and the end of a Hex program in the browser. There is no C
//! `main`: the page calls [`hex_start`], and the program stays, with its
//! top-level values, so that events can call it.

use crate::object::Header;

extern "C" {
    /// The program's `main`, written by the compiler: takes over the
    /// arguments, and gives 0, or 1 after printing an error.
    fn hex_main(args: *mut Header) -> i32;
    /// Releases the top-level values that are set, written by the compiler.
    fn hex_release_globals();
}

/// Runs the program's `main` with no arguments; its exit status. With
/// `leak_check`, [`hex_finish`] can tell what was never freed.
///
/// # Safety
///
/// The page calls it once, before anything else of the program.
#[no_mangle]
pub unsafe extern "C" fn hex_start(leak_check: bool) -> i32 {
    if leak_check {
        crate::object::count_live_objects();
    }
    hex_main(crate::array::of_objects(&[]))
}

/// Releases the top-level values of a program that is done; how many
/// objects were never freed, when [`hex_start`] was asked to count them.
///
/// # Safety
///
/// Nothing of the program may be called afterwards.
#[no_mangle]
pub unsafe extern "C" fn hex_finish() -> i32 {
    hex_release_globals();
    crate::object::release_immortals();
    crate::object::live_objects() as i32
}
