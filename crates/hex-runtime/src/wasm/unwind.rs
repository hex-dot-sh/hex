//! A panic in the browser does not unwind: it ends the program where it
//! happens ([`crate::panic::record`]).

/// Where compiled code goes after a panic is recorded, which never
/// returns here.
#[no_mangle]
pub extern "C" fn hex_raise() {
    std::process::abort()
}

/// Where a task that was cancelled leaves its work: never, as a page has
/// no tasks. `Shared.update` names it.
#[no_mangle]
pub extern "C" fn hex_unwind() {
    std::process::abort()
}
