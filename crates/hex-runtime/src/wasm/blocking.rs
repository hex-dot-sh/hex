//! Blocking calls in the browser, where a program has one thread and no
//! tasks: the call is made where it is.

/// Runs `work`, the call of an `#[export(blocking)]` function (T110).
///
/// # Safety
///
/// `work` must be safe to call once with `ctx`.
#[no_mangle]
pub unsafe extern "C" fn hex_blocking(work: unsafe extern "C" fn(*mut u8), ctx: *mut u8) {
    work(ctx);
}

/// Runs `work`, the call of an `#[export(main)]` function (D418): the page's
/// one thread is the main thread.
///
/// # Safety
///
/// `work` must be safe to call once with `ctx`.
#[no_mangle]
pub unsafe extern "C" fn hex_on_main(work: unsafe extern "C" fn(*mut u8), ctx: *mut u8) {
    work(ctx);
}
