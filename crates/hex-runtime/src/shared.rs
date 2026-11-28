//! `Shared` (reference §12, D22, D56, T70): one value that many tasks read
//! and change.
//!
//! A cell is an object made here, which the stdlib (`lib/core/Shared.hex`)
//! only passes around. It holds its value in one word: the bits of a
//! number, a `bool` or a `char`, or an object, which is shared (D41) before
//! it goes in.
//!
//! - **Reads never wait.** Reading a number is one atomic load. Reading an
//!   object must add a reference before a writer can release it, so a
//!   reader counts itself in one of two counters, picked by the cell's
//!   epoch, while it loads the object and adds that reference. A writer
//!   replaces the object, moves the epoch on, then waits for the readers
//!   of the old epoch, which take a few instructions, before it releases
//!   the old object. New readers count in the other counter, so a stream
//!   of them never holds a writer up.
//! - **Updates run one at a time.** `update` and `modify` take the cell's
//!   lock, a queue of parked tasks that a cancellation wakes (T69), so `f`
//!   runs exactly once on the latest value. The lock is held through an
//!   object, the guard: a panic in `f` releases the guard as it unwinds,
//!   which releases the lock, and the cell keeps the old value (D22).
//!   `f` works on a snapshot, which the cell still holds, so its changes
//!   copy it (D63), even now that a value no one else holds changes in
//!   place (T85).
//! - **Additions are atomic.** The compiler turns `update(s, n => n + e)`
//!   and `n - e` on an `int` into a compare-and-swap (D56). One must not
//!   land while an update's `f` runs, so an addition counts itself in the
//!   cell's state first, and a writer that takes the lock marks the state
//!   [`UPDATING`] and waits for the additions in progress. An addition that
//!   finds the mark takes the stdlib's `update` instead.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::object::{alloc_heap, hex_dec, hex_inc, hex_share, Header, ALIGN, RELEASE};
use crate::task::Waker;

/// Set in [`Cell::state`] while an update holds the lock; the bits below
/// count the additions in progress.
const UPDATING: u64 = 1 << 63;

#[repr(C)]
struct Cell {
    header: Header,
    /// The value: its bits, or the object when `boxed`.
    word: AtomicU64,
    boxed: bool,
    /// Moved on by each replacement of an object.
    epoch: AtomicU64,
    /// The readers of an object, by epoch.
    readers: [AtomicU64; 2],
    /// [`UPDATING`] and the additions in progress.
    state: AtomicU64,
    lock: Mutex<Queue>,
}

const _: () = assert!(std::mem::align_of::<Cell>() <= ALIGN);

/// The cell's lock.
#[derive(Default)]
struct Queue {
    held: bool,
    /// Who holds it, so that an update inside its own update is a panic
    /// and not a task that waits for itself for good (R21).
    holder: Option<Owner>,
    /// The tasks waiting for it, first come first served.
    waiting: VecDeque<Arc<Waiter>>,
}

struct Waiter {
    /// Set, with the queue locked, when the lock is handed to this task.
    granted: AtomicBool,
    waker: Option<Waker>,
    owner: Owner,
}

/// What runs an update: a task, or a thread that is not a scheduler's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Task(Waker),
    Thread(std::thread::ThreadId),
}

impl Owner {
    fn current() -> Owner {
        match Waker::current() {
            Some(waker) => Owner::Task(waker),
            None => Owner::Thread(std::thread::current().id()),
        }
    }
}

/// What `update` and `modify` hold while their `f` runs.
#[repr(C)]
struct Guard {
    header: Header,
    cell: *mut Cell,
    /// Whether it holds the lock: not when a cancellation stopped the
    /// wait for it.
    held: bool,
}

impl Cell {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// # Safety
///
/// `cell` must be a live cell.
unsafe fn cell<'a>(cell: *mut Header) -> &'a Cell {
    unsafe { &*cell.cast::<Cell>() }
}

unsafe extern "C" fn drop_cell(object: *mut Header, mode: u64) {
    // Its value is shared already, so sharing the cell has nothing to do.
    if mode != RELEASE {
        return;
    }
    let cell = object.cast::<Cell>();
    // SAFETY: the last reference to a cell is going.
    unsafe {
        if (*cell).boxed {
            hex_dec((*cell).word.load(Ordering::Acquire) as *mut Header);
        }
        std::ptr::drop_in_place(&raw mut (*cell).lock);
    }
}

unsafe extern "C" fn drop_guard(object: *mut Header, mode: u64) {
    if mode != RELEASE {
        return;
    }
    let guard = object.cast::<Guard>();
    // SAFETY: the guard holds a reference to its cell.
    unsafe {
        let cell = (*guard).cell;
        if (*guard).held {
            unlock(&*cell);
        }
        hex_dec(cell.cast());
    }
}

/// A new cell holding `word`.
fn new_cell(word: u64, boxed: bool) -> *mut Header {
    let size = std::mem::size_of::<Cell>() as u64;
    // SAFETY: the size of a `Cell`, whose drop function is `drop_cell`.
    unsafe {
        let object = alloc_heap(size, Some(drop_cell));
        let cell = object.cast::<Cell>();
        (&raw mut (*cell).word).write(AtomicU64::new(word));
        (&raw mut (*cell).boxed).write(boxed);
        (&raw mut (*cell).epoch).write(AtomicU64::new(0));
        (&raw mut (*cell).readers).write([AtomicU64::new(0), AtomicU64::new(0)]);
        (&raw mut (*cell).state).write(AtomicU64::new(0));
        (&raw mut (*cell).lock).write(Mutex::new(Queue::default()));
        // A cell is made to be shared: its count changes atomically from
        // the start (D41).
        hex_share(object);
        object
    }
}

/// `Shared.make(value)` for an object, which it shares.
///
/// # Safety
///
/// `value` must be a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_make_object(value: *mut Header) -> *mut Header {
    // It outlives this task's arenas (T87).
    let value = unsafe { crate::arena::out_of_arenas(value) };
    unsafe { hex_share(value) };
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
    let cell = unsafe { self::cell(cell) };
    let readers = loop {
        let epoch = cell.epoch.load(Ordering::SeqCst);
        let readers = &cell.readers[(epoch % 2) as usize];
        readers.fetch_add(1, Ordering::SeqCst);
        // A writer that moved the epoch on before this count may not wait
        // for it: count again in the new epoch.
        if cell.epoch.load(Ordering::SeqCst) == epoch {
            break readers;
        }
        readers.fetch_sub(1, Ordering::SeqCst);
    };
    let object = cell.word.load(Ordering::SeqCst) as *mut Header;
    // SAFETY: a writer releases the object only once this count is gone.
    unsafe { hex_inc(object) };
    readers.fetch_sub(1, Ordering::Release);
    object
}

/// # Safety
///
/// `cell` must be a live cell holding a word.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_get_word(cell: *mut Header) -> i64 {
    unsafe { self::cell(cell) }.word.load(Ordering::Acquire) as i64
}

/// # Safety
///
/// `cell` must be a live cell holding a `float`.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_get_float(cell: *mut Header) -> f64 {
    f64::from_bits(unsafe { self::cell(cell) }.word.load(Ordering::Acquire))
}

/// Takes the lock of `cell` for an update, parking while another update
/// holds it. Gives the guard, whose release releases the lock; it holds
/// nothing if the task was cancelled while it waited, and the stdlib
/// then unwinds.
///
/// # Safety
///
/// `cell` must be a live cell.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_lock(object: *mut Header) -> *mut Header {
    let cell = unsafe { self::cell(object) };
    let held = acquire(cell);
    if held {
        begin_update(cell);
    }
    // SAFETY: a guard's size and drop function; it keeps a reference to
    // the cell.
    unsafe {
        hex_inc(object);
        let guard = alloc_heap(std::mem::size_of::<Guard>() as u64, Some(drop_guard));
        let g = guard.cast::<Guard>();
        (&raw mut (*g).cell).write(object.cast());
        (&raw mut (*g).held).write(held);
        guard
    }
}

/// Puts `value` in the cell of `guard`, which holds its lock; `value` is
/// shared first. The old value is released once no reader still needs it.
///
/// # Safety
///
/// `guard` must be a guard holding the lock of a cell of objects, and
/// `value` a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_object(guard: *mut Header, value: *mut Header) {
    unsafe {
        let cell = &*(*guard.cast::<Guard>()).cell;
        let value = crate::arena::out_of_arenas(value);
        hex_share(value);
        let old = cell.word.swap(value as u64, Ordering::SeqCst) as *mut Header;
        let epoch = cell.epoch.fetch_add(1, Ordering::SeqCst);
        let readers = &cell.readers[(epoch % 2) as usize];
        wait_until(|| readers.load(Ordering::Acquire) == 0);
        hex_dec(old);
    }
}

/// # Safety
///
/// `guard` must be a guard holding the lock of a cell of words.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_word(guard: *mut Header, value: i64) {
    let cell = unsafe { &*(*guard.cast::<Guard>()).cell };
    cell.word.store(value as u64, Ordering::Release);
}

/// # Safety
///
/// `guard` must be a guard holding the lock of a cell of `float`s.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_float(guard: *mut Header, value: f64) {
    let cell = unsafe { &*(*guard.cast::<Guard>()).cell };
    cell.word.store(value.to_bits(), Ordering::Release);
}

/// Starts an atomic addition to the `int` in `cell`: gives whether it may
/// go on with [`hex_shared_add`] or [`hex_shared_sub`], which end it. When
/// an update holds the lock it may not, and the caller takes the stdlib's
/// `update` instead.
///
/// # Safety
///
/// `cell` must be a live cell holding an `int`.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_adding(cell: *mut Header) -> bool {
    let cell = unsafe { self::cell(cell) };
    if cell.state.fetch_add(1, Ordering::Acquire) & UPDATING == 0 {
        return true;
    }
    cell.state.fetch_sub(1, Ordering::Release);
    false
}

/// Adds `delta` to the `int` in `cell`, after [`hex_shared_adding`]; gives
/// the value before. On overflow it changes nothing, and the compiled code
/// then panics, as its own `old + delta` overflows too.
///
/// # Safety
///
/// As for [`hex_shared_adding`], which gave `true`.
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
    let mut old = cell.word.load(Ordering::Acquire) as i64;
    while let Some(new) = op(old) {
        match cell.word.compare_exchange_weak(
            old as u64,
            new as u64,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => break,
            Err(now) => old = now as i64,
        }
    }
    cell.state.fetch_sub(1, Ordering::Release);
    old
}

/// Takes the cell's lock, parking until it is handed over; gives `false`
/// if the task was cancelled first.
fn acquire(cell: &Cell) -> bool {
    let owner = Owner::current();
    let waiter = {
        let mut queue = cell.queue();
        if !queue.held {
            queue.held = true;
            queue.holder = Some(owner);
            return true;
        }
        if queue.holder == Some(owner) {
            // This task holds the lock already: it would wait for itself
            // for good. The stdlib asks `hex_shared_reentered` next, and
            // panics (R21).
            REENTERED.with(|flag| flag.set(true));
            return false;
        }
        let waiter = Arc::new(Waiter {
            granted: AtomicBool::new(false),
            waker: Waker::current(),
            owner,
        });
        queue.waiting.push_back(waiter.clone());
        waiter
    };
    let granted = if waiter.waker.is_some() {
        crate::scope::park_until(|| waiter.granted.load(Ordering::Acquire))
    } else {
        // Not a task of a scheduler: nothing can wake it.
        wait_until(|| waiter.granted.load(Ordering::Acquire));
        true
    };
    // The task that hands the lock over wakes this one with the queue
    // locked: taking it here waits for that, so this task cannot end and
    // free itself while it is being woken.
    let mut queue = cell.queue();
    if granted {
        return true;
    }
    if waiter.granted.load(Ordering::Acquire) {
        // Handed over just as the cancellation came: pass it on.
        drop(queue);
        unlock_queue(cell);
    } else {
        queue.waiting.retain(|w| !Arc::ptr_eq(w, &waiter));
    }
    false
}

thread_local! {
    /// Set by an `acquire` that found its own task holding the lock, until
    /// the stdlib asks.
    static REENTERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the `hex_shared_lock` this thread just made was refused
/// because its task already holds the cell's lock: an `update` or `modify`
/// inside its own. Asked once, right after the lock.
#[no_mangle]
pub extern "C" fn hex_shared_reentered() -> bool {
    REENTERED.with(|flag| flag.replace(false))
}

/// Marks the cell as updating and waits for the additions in progress.
fn begin_update(cell: &Cell) {
    cell.state.fetch_or(UPDATING, Ordering::AcqRel);
    wait_until(|| cell.state.load(Ordering::Acquire) & !UPDATING == 0);
}

/// Ends an update and releases the lock.
fn unlock(cell: &Cell) {
    cell.state.fetch_and(!UPDATING, Ordering::Release);
    unlock_queue(cell);
}

/// Hands the lock to the first task waiting, or frees it.
fn unlock_queue(cell: &Cell) {
    let mut queue = cell.queue();
    match queue.waiting.pop_front() {
        Some(next) => {
            queue.holder = Some(next.owner);
            next.granted.store(true, Ordering::Release);
            if let Some(waker) = next.waker {
                waker.wake();
            }
        }
        None => {
            queue.held = false;
            queue.holder = None;
        }
    }
}

/// Spins until `done`, for waits that take a few instructions of another
/// thread, unless that thread is descheduled.
fn wait_until(done: impl Fn() -> bool) {
    let mut spins = 0u32;
    while !done() {
        if spins < 100 {
            std::hint::spin_loop();
            spins += 1;
        } else {
            std::thread::yield_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_alloc, live_objects, test_lock, HEADER_SIZE};

    fn object() -> *mut Header {
        // SAFETY: an object with no fields.
        unsafe { hex_alloc(HEADER_SIZE as u64, None) }
    }

    #[test]
    fn a_cell_releases_its_value() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let value = object();
            let shared = hex_shared_make_object(value);
            hex_dec(value);
            let read = hex_shared_get_object(shared);
            assert_eq!(read, value);
            assert!(crate::object::is_shared(read));
            hex_dec(read);
            let guard = hex_shared_lock(shared);
            let new = object();
            hex_shared_put_object(guard, new);
            hex_dec(new);
            hex_dec(guard);
            let read = hex_shared_get_object(shared);
            assert_eq!(read, new);
            hex_dec(read);
            hex_dec(shared);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn words_and_additions() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let shared = hex_shared_make_word(i64::MAX - 1);
            assert!(hex_shared_adding(shared));
            assert_eq!(hex_shared_add(shared, 1), i64::MAX - 1);
            assert!(hex_shared_adding(shared));
            // Overflow changes nothing.
            assert_eq!(hex_shared_add(shared, 1), i64::MAX);
            assert_eq!(hex_shared_get_word(shared), i64::MAX);
            let guard = hex_shared_lock(shared);
            // An update holds the lock: additions take the slow way.
            assert!(!hex_shared_adding(shared));
            hex_shared_put_word(guard, 5);
            hex_dec(guard);
            assert!(hex_shared_adding(shared));
            assert_eq!(hex_shared_sub(shared, 2), 5);
            assert_eq!(hex_shared_get_word(shared), 3);
            hex_dec(shared);
            let float = hex_shared_make_float(-0.5);
            assert_eq!(hex_shared_get_float(float), -0.5);
            hex_dec(float);
        }
        assert_eq!(live_objects(), live);
    }
}
