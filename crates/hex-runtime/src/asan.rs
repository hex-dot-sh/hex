//! What AddressSanitizer needs to know of the runtime (D421), only in a
//! build with the feature `asan`, which `scripts/asan.sh` makes with
//! `-Zsanitizer=address`; without that flag the feature does not link.
//!
//! In that build memory comes from the system's allocator, which the
//! sanitizer watches, and what the runtime uses again on purpose is hidden
//! from the program in between: an object of an arena has a block of its
//! own, poisoned once its count is zero, and the stack of a finished task
//! is poisoned until another task takes it. A switch between stacks and an
//! unwind that jumps over frames are announced, as the sanitizer keeps
//! bounds and poison for each stack.

use std::ffi::c_void;
use std::hint::black_box;

use crate::object::{hex_dec, Header};

unsafe extern "C" {
    fn __asan_poison_memory_region(start: *const c_void, size: usize);
    fn __asan_unpoison_memory_region(start: *const c_void, size: usize);
    fn __asan_handle_no_return();
    fn __sanitizer_start_switch_fiber(
        fake_stack: *mut *mut c_void,
        bottom: *const c_void,
        size: usize,
    );
    fn __sanitizer_finish_switch_fiber(
        fake_stack: *mut c_void,
        bottom: *mut *const c_void,
        size: *mut usize,
    );
}

/// Makes every use of these bytes an error, until [`unpoison`].
///
/// # Safety
///
/// The bytes must be the caller's, and nothing may use them meanwhile.
pub unsafe fn poison(start: *const u8, size: usize) {
    // SAFETY: as the caller promises.
    unsafe { __asan_poison_memory_region(start.cast(), size) }
}

/// Lets these bytes be used again.
///
/// # Safety
///
/// The bytes must be the caller's.
pub unsafe fn unpoison(start: *const u8, size: usize) {
    // SAFETY: as the caller promises.
    unsafe { __asan_unpoison_memory_region(start.cast(), size) }
}

/// Before a jump out of the frames below: they do not return, so what they
/// poisoned on the stack would stay poisoned.
pub fn frames_left() {
    // SAFETY: it only clears the poison of the running stack.
    unsafe { __asan_handle_no_return() }
}

/// The lowest address and the size of a stack.
#[derive(Clone, Copy)]
pub struct Bounds {
    bottom: *const c_void,
    size: usize,
}

impl Bounds {
    pub const NONE: Bounds = Bounds {
        bottom: std::ptr::null(),
        size: 0,
    };

    pub fn new(bottom: *const u8, size: usize) -> Bounds {
        Bounds {
            bottom: bottom.cast(),
            size,
        }
    }
}

/// Just before a switch to the stack `to`. What it gives goes to
/// [`arrived`] once something switches back. A stack that is `done` is
/// never switched back to.
///
/// # Safety
///
/// The switch must follow, on this thread.
pub unsafe fn leaving(to: Bounds, done: bool) -> *mut c_void {
    let mut fake = std::ptr::null_mut();
    let keep = if done {
        std::ptr::null_mut()
    } else {
        &raw mut fake
    };
    // SAFETY: as the caller promises.
    unsafe { __sanitizer_start_switch_fiber(keep, to.bottom, to.size) };
    fake
}

/// Just after a switch: `fake` is what [`leaving`] gave as this stack was
/// left, or null on a new stack. Gives the stack the switch came from.
///
/// # Safety
///
/// Called once after each switch, on the stack it went to.
pub unsafe fn arrived(fake: *mut c_void) -> Bounds {
    let mut from = Bounds::NONE;
    // SAFETY: as the caller promises.
    unsafe { __sanitizer_finish_switch_fiber(fake, &mut from.bottom, &mut from.size) };
    from
}

/// Makes the error that `HEX_ASAN_PROBE` names, if any, on the task that
/// runs `main`: how `scripts/asan.sh` knows that errors in a compiled
/// program are seen at all. Gives when the sanitizer said nothing. `args`,
/// the array `main` gets, or null, is freed for `freed-arguments`: then
/// compiled code itself reads what was freed.
///
/// # Safety
///
/// `args` must be that array or null. With `HEX_ASAN_PROBE` set nothing is
/// safe any more, on purpose.
pub unsafe fn probe(args: *mut Header) {
    let Ok(kind) = std::env::var("HEX_ASAN_PROBE") else {
        return;
    };
    if kind == "freed-arguments" {
        // SAFETY: none, as below.
        return unsafe { hex_dec(args) };
    }
    // SAFETY: none: each of these is an error on purpose, in a build made
    // to find them, and only when asked for.
    unsafe { make_error(&kind) };
    crate::io::write_stderr(format!("HEX_ASAN_PROBE={kind}: nothing seen\n").as_bytes());
}

unsafe fn make_error(kind: &str) {
    let text = |s: &str| crate::string::string_object(s.as_bytes());
    // SAFETY: see `probe`.
    unsafe {
        match kind {
            "use-after-free" => {
                let object = text("freed");
                hex_dec(object);
                black_box((*black_box(object)).rc);
            }
            "double-free" => {
                let object = text("freed twice").cast::<u8>();
                crate::alloc::free_object(object);
                crate::alloc::free_object(black_box(object));
            }
            "past-the-end" => {
                let array: *mut Header = crate::array::hex_array_new(3, 8, false);
                let data = crate::array::data(array).cast::<u64>();
                black_box(data.add(black_box(3)).read());
            }
            "after-release-in-arena" => {
                let arena = crate::arena::enter().expect("on a task");
                let object = text("released");
                hex_dec(object);
                black_box((*black_box(object)).rc);
                crate::arena::leave(arena);
            }
            "after-arena" => {
                let arena = crate::arena::enter().expect("on a task");
                let object = text("in the arena");
                hex_dec(object);
                crate::arena::leave(arena);
                black_box((*black_box(object)).rc);
            }
            "finished-task-stack" => {
                let stack = crate::task::Stack::new().expect("a stack");
                let top = stack.top();
                drop(stack);
                black_box(black_box(top).sub(64).read());
            }
            _ => panic!("no such probe: {kind}"),
        }
    }
}
