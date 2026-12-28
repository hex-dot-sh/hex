//! `Shared` in the browser (D412): a cell with a value in it. A page does
//! one thing at a time, so nobody waits, and the lock is only there to
//! notice an update inside its own (R21).

use std::cell::Cell as Slot;

use crate::object::{alloc_heap, hex_dec, hex_inc, DropFn, Header, RELEASE};

#[repr(C)]
struct Cell {
    header: Header,
    /// The value: its bits, or the object when `boxed`.
    word: Slot<u64>,
    boxed: bool,
    /// Whether an update runs.
    updating: Slot<bool>,
}

/// What `update` and `modify` hold while their `f` runs, with a reference
/// to its cell.
#[repr(C)]
struct Guard {
    header: Header,
    cell: *mut Cell,
    /// Whether it holds the lock: not inside an update of the same cell.
    held: bool,
}

/// # Safety
///
/// `cell` must be a live cell.
unsafe fn cell<'a>(cell: *mut Header) -> &'a Cell {
    unsafe { &*cell.cast::<Cell>() }
}

/// The cell whose lock `guard` is for.
///
/// # Safety
///
/// `guard` must be a live guard.
unsafe fn cell_of<'a>(guard: *mut Header) -> &'a Cell {
    unsafe { &*(*guard.cast::<Guard>()).cell }
}

unsafe extern "C" fn drop_cell(object: *mut Header, mode: u64) {
    if mode != RELEASE {
        return;
    }
    // SAFETY: the last reference to a cell is going.
    unsafe {
        let cell = cell(object);
        if cell.boxed {
            hex_dec(cell.word.get() as *mut Header);
        }
    }
}

unsafe extern "C" fn drop_guard(object: *mut Header, mode: u64) {
    if mode != RELEASE {
        return;
    }
    // SAFETY: the guard holds a reference to its cell.
    unsafe {
        let guard = object.cast::<Guard>();
        if (*guard).held {
            (*(*guard).cell).updating.set(false);
        }
        hex_dec((*guard).cell.cast());
    }
}

/// An object of the size of `T`, whose fields the caller writes.
fn object<T>(drop: DropFn) -> *mut T {
    // SAFETY: `drop` is that of a `T`.
    unsafe { alloc_heap(std::mem::size_of::<T>() as u64, Some(drop)).cast() }
}

fn new_cell(word: u64, boxed: bool) -> *mut Header {
    let cell = object::<Cell>(drop_cell);
    // SAFETY: a new object with room for a `Cell`.
    unsafe {
        (&raw mut (*cell).word).write(Slot::new(word));
        (&raw mut (*cell).boxed).write(boxed);
        (&raw mut (*cell).updating).write(Slot::new(false));
    }
    cell.cast()
}

/// `Shared.make(value)` for an object.
///
/// # Safety
///
/// `value` must be a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_make_object(value: *mut Header) -> *mut Header {
    unsafe { hex_inc(value) };
    new_cell(value as u64, true)
}

/// `Shared.make(value)` for a number, `bool` or `char`, as an `i64`.
#[no_mangle]
pub extern "C" fn hex_shared_make_word(value: i64) -> *mut Header {
    new_cell(value as u64, false)
}

#[no_mangle]
pub extern "C" fn hex_shared_make_float(value: f64) -> *mut Header {
    new_cell(value.to_bits(), false)
}

/// `Shared.get(cell)` for an object: a new reference to it.
///
/// # Safety
///
/// `cell` must be a live cell holding an object.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_get_object(cell: *mut Header) -> *mut Header {
    unsafe {
        let object = self::cell(cell).word.get() as *mut Header;
        hex_inc(object);
        object
    }
}

/// # Safety
///
/// `cell` must be a live cell holding a word.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_get_word(cell: *mut Header) -> i64 {
    unsafe { self::cell(cell) }.word.get() as i64
}

/// # Safety
///
/// `cell` must be a live cell holding a `float`.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_get_float(cell: *mut Header) -> f64 {
    f64::from_bits(unsafe { self::cell(cell) }.word.get())
}

/// Takes the lock of a cell for an update. Gives the guard, whose release
/// releases the lock; it holds nothing inside an update of the same cell.
///
/// # Safety
///
/// `object` must be a live cell.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_lock(object: *mut Header) -> *mut Header {
    let guard = self::object::<Guard>(drop_guard);
    // SAFETY: a new object with room for a `Guard`, which keeps a
    // reference to the cell.
    unsafe {
        hex_inc(object);
        (&raw mut (*guard).cell).write(object.cast());
        (&raw mut (*guard).held).write(!cell(object).updating.replace(true));
    }
    guard.cast()
}

/// Whether `guard` holds its cell's lock.
///
/// # Safety
///
/// `guard` must be a live guard.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_holds(guard: *mut Header) -> bool {
    unsafe { (*guard.cast::<Guard>()).held }
}

/// Whether the lock just made was refused because an update of the same
/// cell runs, which is the only reason here.
#[no_mangle]
pub extern "C" fn hex_shared_reentered() -> bool {
    true
}

/// Puts `value` in the cell of `guard`, and releases the old one.
///
/// # Safety
///
/// `guard` must be a guard of a cell of objects, and `value` a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_object(guard: *mut Header, value: *mut Header) {
    unsafe {
        hex_inc(value);
        hex_dec(cell_of(guard).word.replace(value as u64) as *mut Header);
    }
}

/// # Safety
///
/// `guard` must be a guard of a cell of words.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_word(guard: *mut Header, value: i64) {
    unsafe { cell_of(guard) }.word.set(value as u64);
}

/// # Safety
///
/// `guard` must be a guard of a cell of `float`s.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_float(guard: *mut Header, value: f64) {
    unsafe { cell_of(guard) }.word.set(value.to_bits());
}

/// Whether [`hex_shared_add`] or [`hex_shared_sub`] may go on: not while an
/// update runs, whose `f` then panics in the stdlib's `update`.
///
/// # Safety
///
/// `cell` must be a live cell holding an `int`.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_adding(cell: *mut Header) -> bool {
    !unsafe { self::cell(cell) }.updating.get()
}

/// Adds `delta` to the `int` in `cell`; gives the value before. On overflow
/// it changes nothing, and the compiled code then panics.
///
/// # Safety
///
/// `cell` must be a live cell holding an `int`.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_add(cell: *mut Header, delta: i64) -> i64 {
    unsafe { change(self::cell(cell), |n| n.checked_add(delta)) }
}

/// # Safety
///
/// As for [`hex_shared_add`].
#[no_mangle]
pub unsafe extern "C" fn hex_shared_sub(cell: *mut Header, delta: i64) -> i64 {
    unsafe { change(self::cell(cell), |n| n.checked_sub(delta)) }
}

fn change(cell: &Cell, op: impl Fn(i64) -> Option<i64>) -> i64 {
    let old = cell.word.get() as i64;
    if let Some(new) = op(old) {
        cell.word.set(new as u64);
    }
    old
}
