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
//!   lock, so `f` runs exactly once on the latest value. Taking a free lock
//!   is one compare-and-swap on the cell's [`Cell::lock`] word. A task that
//!   finds it held tries again for a moment ([`SPINS`]), as the holder
//!   runs on another worker, then parks in the cell's queue, which a
//!   cancellation wakes (T69). Releasing it wakes the first task waiting,
//!   which tries again for a moment too, then waits at the head of the
//!   queue; a task that comes along meanwhile may take the lock before it,
//!   as more updates then run while the woken one gets going. A task that
//!   has waited [`FAIR`] is handed the lock instead, so none waits for good
//!   (D321). The lock is held through an object, the guard: a panic in `f`
//!   releases the guard as it unwinds, which releases the lock, and the
//!   cell keeps the old value (D22).
//!   `f` works on a snapshot, which the cell still holds, so its changes
//!   copy it (D63), even now that a value no one else holds changes in
//!   place (T85).
//! - **Additions are atomic.** The compiler turns `update(s, n => n + e)`
//!   and `n - e` on an `int`, where `e` calls no function, into a
//!   compare-and-swap (D56, D321 (e3)). One must not
//!   land while an update's `f` runs, so an addition counts itself in the
//!   cell's state first, and a writer that takes the lock marks the state
//!   [`UPDATING`] and waits for the additions in progress. An addition that
//!   finds the mark takes the stdlib's `update` instead.
//!
//! The lock's design is modelled in `models/shared-lock/` (D342): a change
//! to [`hex_shared_lock`], [`acquire`], [`give_up`], [`take_free`] or
//! [`release`] changes the model first.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::object::{alloc_heap, hex_dec, hex_inc, hex_share, Header, ALIGN, RELEASE};
use crate::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use crate::sync::{Mutex, MutexGuard};
use crate::task::Waker;

/// Set in [`Cell::state`] while an update holds the lock; the bits below
/// count the additions in progress.
const UPDATING: u64 = 1 << 63;

/// In [`Cell::lock`]: an update holds the lock.
const LOCKED: u64 = 1;
/// In [`Cell::lock`]: tasks wait in the queue, so releasing the lock
/// takes the queue's mutex.
const QUEUED: u64 = 2;

/// How many times a task looks at a held lock again before it parks:
/// about 4 µs on Apple M3 (D321 (d1)).
const SPINS: u32 = if cfg!(feature = "loom") { 1 } else { 300 };

/// How long a task waits before the lock is handed to it, rather than
/// freed for whoever takes it first (D321 (c1)).
const FAIR: Duration = Duration::from_millis(1);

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
    /// [`LOCKED`] and [`QUEUED`].
    lock: AtomicU64,
    /// Who holds the lock ([`owner`]), or 0, so that an update inside its
    /// own update is a panic and not a task that waits for itself for
    /// good (R21).
    holder: AtomicU64,
    queue: Mutex<Queue>,
}

const _: () = assert!(std::mem::align_of::<Cell>() <= ALIGN);

/// The tasks waiting for the cell's lock.
#[derive(Default)]
struct Queue {
    /// The first in line goes first, but a task that comes along may take
    /// the lock before it.
    waiting: VecDeque<Arc<Waiter>>,
}

/// [`Waiter::turn`]: still waiting.
const WAITING: u8 = 0;
/// [`Waiter::turn`]: the lock was handed to the task.
const HANDED: u8 = 1;
/// [`Waiter::turn`]: the lock was freed, and the task tries again.
const FREED: u8 = 2;

struct Waiter {
    /// Set, with the queue locked, when the task is woken.
    turn: AtomicU8,
    waker: Option<Waker>,
    owner: u64,
    /// When it first found the lock held.
    since: Instant,
}

thread_local! {
    static THREAD_MARK: u8 = const { 0 };
}

/// What runs an update, as a number: its task's, or for a thread that is
/// not a scheduler's, an odd number of its own.
fn owner() -> u64 {
    match Waker::current() {
        Some(waker) => waker.id(),
        None => THREAD_MARK.with(|mark| mark as *const u8 as u64) | 1,
    }
}

/// What `update` and `modify` hold while their `f` runs. It holds a
/// reference to its cell: `update` may be given the last one, and release
/// it once it has read the value.
#[repr(C)]
struct Guard {
    header: Header,
    cell: *mut Cell,
    lock: Lock,
}

/// What came of asking for a cell's lock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lock {
    Held,
    /// The task was cancelled before it got the lock.
    Cancelled,
    /// The task holds the lock already, and would wait for itself for good.
    Own,
}

impl Cell {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// # Safety
///
/// `cell` must be a live cell.
unsafe fn cell<'a>(cell: *mut Header) -> &'a Cell {
    // SAFETY: a live cell.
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
        std::ptr::drop_in_place(&raw mut (*cell).queue);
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
        if (*guard).lock == Lock::Held {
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
        (&raw mut (*cell).lock).write(AtomicU64::new(0));
        (&raw mut (*cell).holder).write(AtomicU64::new(0));
        (&raw mut (*cell).queue).write(Mutex::new(Queue::default()));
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
    // SAFETY: a live object, of which this makes a reference of its own.
    let value = unsafe { crate::arena::out_of_arenas(value) };
    // SAFETY: that reference, which no other thread has yet.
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
    // SAFETY: a live cell.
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
    // SAFETY: a live cell.
    unsafe { self::cell(cell) }.word.load(Ordering::Acquire) as i64
}

/// # Safety
///
/// `cell` must be a live cell holding a `float`.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_get_float(cell: *mut Header) -> f64 {
    // SAFETY: a live cell.
    f64::from_bits(unsafe { self::cell(cell) }.word.load(Ordering::Acquire))
}

/// Takes the lock of `cell` for an update, parking while another update
/// holds it. Gives the guard, whose release releases the lock. It holds
/// nothing ([`hex_shared_holds`]) when the task is cancelled, before or
/// while it waits, and the stdlib then unwinds; or when the task holds
/// the lock already ([`hex_shared_reentered`]), and the stdlib then panics
/// (R21). Steady code ([`crate::scope::hex_task_steady`]) of a cancelled
/// task gets the lock, and waits for it as any other: it is giving back
/// what it took, and would stop halfway.
///
/// # Safety
///
/// `cell` must be a live cell.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_lock(object: *mut Header) -> *mut Header {
    // SAFETY: a live cell.
    let cell = unsafe { self::cell(object) };
    let mut lock = acquire(cell);
    if lock == Lock::Held && crate::scope::cancelled() && !crate::task::is_steady() {
        // Cancelled before `f` runs: it never does.
        release(cell);
        lock = Lock::Cancelled;
    }
    if lock == Lock::Held {
        begin_update(cell);
    }
    // SAFETY: a guard's size and drop function; it keeps a reference to
    // the cell.
    unsafe {
        hex_inc(object);
        let guard = alloc_heap(std::mem::size_of::<Guard>() as u64, Some(drop_guard));
        let g = guard.cast::<Guard>();
        (&raw mut (*g).cell).write(object.cast());
        (&raw mut (*g).lock).write(lock);
        guard
    }
}

/// Whether `guard` holds its cell's lock (see [`hex_shared_lock`]).
///
/// # Safety
///
/// `guard` must be a live guard.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_holds(guard: *mut Header) -> bool {
    // SAFETY: a live guard.
    unsafe { (*guard.cast::<Guard>()).lock == Lock::Held }
}

/// Whether `guard` holds nothing because its task holds the cell's lock
/// already: an `update` or `modify` inside its own. The guard says so, not
/// the thread: the task may go on in another one before it asks.
///
/// # Safety
///
/// `guard` must be a live guard.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_reentered(guard: *mut Header) -> bool {
    // SAFETY: a live guard.
    unsafe { (*guard.cast::<Guard>()).lock == Lock::Own }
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
    // SAFETY: a live guard, which keeps its cell, and a live object. The old
    // value is released once the readers of its epoch are gone.
    unsafe {
        let cell = &*(*guard.cast::<Guard>()).cell;
        let value = crate::arena::out_of_arenas(value);
        hex_share(value);
        let old = cell.word.swap(value as u64, Ordering::SeqCst) as *mut Header;
        let epoch = cell.epoch.fetch_add(1, Ordering::SeqCst);
        let readers = &cell.readers[(epoch % 2) as usize];
        // `SeqCst`, as a reader's count before it looks at the epoch again:
        // else this could miss a count that is there, and the reader still see
        // the old epoch (D425).
        wait_until(|| readers.load(Ordering::SeqCst) == 0);
        hex_dec(old);
    }
}

/// # Safety
///
/// `guard` must be a guard holding the lock of a cell of words.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_word(guard: *mut Header, value: i64) {
    // SAFETY: a live guard, which keeps its cell.
    let cell = unsafe { &*(*guard.cast::<Guard>()).cell };
    cell.word.store(value as u64, Ordering::Release);
}

/// # Safety
///
/// `guard` must be a guard holding the lock of a cell of `float`s.
#[no_mangle]
pub unsafe extern "C" fn hex_shared_put_float(guard: *mut Header, value: f64) {
    // SAFETY: a live guard, which keeps its cell.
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
    // SAFETY: a live cell.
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
    // SAFETY: a live cell.
    unsafe { change(self::cell(cell), |n| n.checked_add(delta)) }
}

/// # Safety
///
/// As for [`hex_shared_add`].
#[no_mangle]
pub unsafe extern "C" fn hex_shared_sub(cell: *mut Header, delta: i64) -> i64 {
    // SAFETY: a live cell.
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

/// Takes the cell's lock, parking while others hold it.
fn acquire(cell: &Cell) -> Lock {
    let owner = owner();
    if cell
        .lock
        .compare_exchange(0, LOCKED, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
    {
        cell.holder.store(owner, Ordering::Relaxed);
        return Lock::Held;
    }
    if cell.holder.load(Ordering::Relaxed) == owner {
        return Lock::Own;
    }
    // The holder runs elsewhere and is likely done in a moment; with one
    // worker it is not running at all.
    let spin = crate::sched::others_run();
    let mut since = None;
    let mut again = false;
    loop {
        // Before each wait in the queue, the first and those after a
        // wake that found the lock taken again.
        if spin {
            for _ in 0..SPINS {
                crate::sync::spin_loop();
                if take_free(cell, owner) {
                    return Lock::Held;
                }
            }
        }
        let since = *since.get_or_insert_with(crate::sync::now);
        let waiter = {
            let mut queue = cell.queue();
            // Marked before the last look, so a release from now on takes
            // the queue's mutex and finds this task.
            let mut word = cell.lock.fetch_or(QUEUED, Ordering::AcqRel) | QUEUED;
            // Freed meanwhile: taken, unless a task spinning takes it
            // first.
            let more = if queue.waiting.is_empty() { 0 } else { QUEUED };
            while word & LOCKED == 0 {
                match cell.lock.compare_exchange_weak(
                    word,
                    LOCKED | more,
                    Ordering::Acquire,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        cell.holder.store(owner, Ordering::Relaxed);
                        return Lock::Held;
                    }
                    Err(now) => word = now,
                }
            }
            let waiter = Arc::new(Waiter {
                turn: AtomicU8::new(WAITING),
                waker: Waker::current(),
                owner,
                since,
            });
            // Woken once already: it keeps its place.
            if again {
                queue.waiting.push_front(waiter.clone());
            } else {
                queue.waiting.push_back(waiter.clone());
            }
            waiter
        };
        let woken = || waiter.turn.load(Ordering::Acquire) != WAITING;
        let ready = if waiter.waker.is_none() {
            // Not a task of a scheduler: nothing can wake it.
            wait_until(woken);
            true
        } else if crate::task::is_steady() {
            // Cancelled or not, it waits for its turn.
            while !woken() {
                crate::task::park();
            }
            true
        } else {
            crate::scope::park_until(woken)
        };
        // The task that releases the lock wakes this one with the queue
        // locked: taking it here waits for that, so this task cannot end
        // and free itself while it is being woken.
        let queue = cell.queue();
        if !ready {
            give_up(cell, queue, &waiter);
            return Lock::Cancelled;
        }
        match waiter.turn.load(Ordering::Acquire) {
            HANDED => return Lock::Held,
            _ => again = true,
        }
    }
}

/// Ends the wait of a cancelled task, whose turn may have come just as the
/// cancellation did: the turn then goes to the next task waiting.
fn give_up(cell: &Cell, mut queue: MutexGuard<'_, Queue>, waiter: &Arc<Waiter>) {
    match waiter.turn.load(Ordering::Acquire) {
        HANDED => {
            drop(queue);
            release(cell);
        }
        FREED => {
            // The release that freed the lock woke this task alone, so it
            // wakes the next one, which tries for the lock in its place.
            // Another task may hold the lock by now: then the next one
            // waits again, at the head of the queue.
            let Some(next) = queue.waiting.pop_front() else {
                return;
            };
            if queue.waiting.is_empty() {
                cell.lock.fetch_and(!QUEUED, Ordering::AcqRel);
            }
            next.turn.store(FREED, Ordering::Release);
            if let Some(waker) = &next.waker {
                waker.wake();
            }
        }
        _ => {
            queue.waiting.retain(|w| !Arc::ptr_eq(w, waiter));
            if queue.waiting.is_empty() {
                cell.lock.fetch_and(!QUEUED, Ordering::AcqRel);
            }
        }
    }
}

/// Takes the lock if it is free, waiting tasks or not.
fn take_free(cell: &Cell, owner: u64) -> bool {
    let word = cell.lock.load(Ordering::Relaxed);
    if word & LOCKED != 0 {
        return false;
    }
    let taken = cell
        .lock
        .compare_exchange_weak(word, word | LOCKED, Ordering::Acquire, Ordering::Relaxed)
        .is_ok();
    if taken {
        cell.holder.store(owner, Ordering::Relaxed);
    }
    taken
}

/// Marks the cell as updating and waits for the additions in progress.
fn begin_update(cell: &Cell) {
    cell.state.fetch_or(UPDATING, Ordering::AcqRel);
    wait_until(|| cell.state.load(Ordering::Acquire) & !UPDATING == 0);
}

/// Ends an update and releases the lock.
fn unlock(cell: &Cell) {
    cell.state.fetch_and(!UPDATING, Ordering::Release);
    release(cell);
}

/// Frees the lock, or hands it to the task that has waited longest if
/// that was [`FAIR`] or more; wakes that task.
fn release(cell: &Cell) {
    cell.holder.store(0, Ordering::Relaxed);
    if cell
        .lock
        .compare_exchange(LOCKED, 0, Ordering::Release, Ordering::Relaxed)
        .is_ok()
    {
        return;
    }
    // Tasks wait. While this one holds the lock and the queue's mutex,
    // nothing else changes the word.
    let mut queue = cell.queue();
    let Some(next) = queue.waiting.pop_front() else {
        cell.lock.store(0, Ordering::Release);
        return;
    };
    let more = if queue.waiting.is_empty() { 0 } else { QUEUED };
    if crate::sync::now() - next.since >= FAIR {
        cell.holder.store(next.owner, Ordering::Relaxed);
        cell.lock.store(LOCKED | more, Ordering::Release);
        next.turn.store(HANDED, Ordering::Release);
    } else {
        cell.lock.store(more, Ordering::Release);
        next.turn.store(FREED, Ordering::Release);
    }
    if let Some(waker) = next.waker {
        waker.wake();
    }
}

/// Spins until `done`, for waits that take a few instructions of another
/// thread, unless that thread is descheduled.
fn wait_until(done: impl Fn() -> bool) {
    let mut spins = 0u32;
    while !done() {
        if spins < 100 {
            crate::sync::spin_loop();
            spins += 1;
        } else {
            crate::sync::yield_now();
        }
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/shared.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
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
    fn the_lock_goes_to_a_task_that_waited_long() {
        // D321 (c1): releasing the lock frees it for whoever comes first,
        // unless the first task waiting has waited `FAIR`: then it is
        // handed the lock, and no task that comes along can take it.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let shared = hex_shared_make_word(0);
            let cell = self::cell(shared);
            for (waited, turn, word, holder) in [
                (Duration::ZERO, FREED, 0, 0),
                (FAIR * 2, HANDED, LOCKED, 42),
            ] {
                assert_eq!(acquire(cell), Lock::Held);
                let waiter = Arc::new(Waiter {
                    turn: AtomicU8::new(WAITING),
                    waker: None,
                    owner: 42,
                    since: Instant::now() - waited,
                });
                cell.queue().waiting.push_back(waiter.clone());
                cell.lock.fetch_or(QUEUED, Ordering::AcqRel);
                release(cell);
                assert_eq!(waiter.turn.load(Ordering::Acquire), turn);
                assert_eq!(cell.lock.load(Ordering::Acquire), word);
                assert_eq!(cell.holder.load(Ordering::Acquire), holder);
                assert!(cell.queue().waiting.is_empty());
                assert_eq!(take_free(cell, 7), word == 0);
                release(cell);
                assert_eq!(cell.lock.load(Ordering::Acquire), 0);
            }
            hex_dec(shared);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_cancelled_task_gives_its_turn_to_the_next() {
        // MD3, found by `models/shared-lock/`: the lock was freed for a
        // task just as it was cancelled, and it woke no one in its place,
        // so the tasks behind it waited for good. The end of the model's
        // trace, with three tasks waiting: the first gives up with its
        // turn come, then the second, then the third.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let shared = hex_shared_make_word(0);
            let cell = self::cell(shared);
            for handed in [false, true] {
                assert_eq!(acquire(cell), Lock::Held);
                // Far from `FAIR` either way, however slow this test runs.
                let now = Instant::now();
                let since = if handed {
                    now - FAIR * 2
                } else {
                    now + Duration::from_secs(3600)
                };
                let waiters: Vec<Arc<Waiter>> = (0..3)
                    .map(|_| {
                        Arc::new(Waiter {
                            turn: AtomicU8::new(WAITING),
                            waker: None,
                            owner: 42,
                            since,
                        })
                    })
                    .collect();
                cell.queue().waiting.extend(waiters.iter().cloned());
                cell.lock.fetch_or(QUEUED, Ordering::AcqRel);
                release(cell);
                let turn = if handed { HANDED } else { FREED };
                let locked = if handed { LOCKED } else { 0 };
                for (i, waiter) in waiters.iter().enumerate() {
                    assert_eq!(waiter.turn.load(Ordering::Acquire), turn, "waiter {i}");
                    let left = cell.queue().waiting.len();
                    assert_eq!(left, 2 - i);
                    let queued = if left == 0 { 0 } else { QUEUED };
                    assert_eq!(cell.lock.load(Ordering::Acquire), locked | queued);
                    give_up(cell, cell.queue(), waiter);
                }
                assert_eq!(cell.lock.load(Ordering::Acquire), 0);
            }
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
