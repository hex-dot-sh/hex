//! The memory of small objects: slabs of one size each, in front of
//! mimalloc, which every object of at most [`LARGEST`] bytes comes from.
//!
//! A thread has a [`Pool`]. A worker points the header of the task it runs
//! at its pool ([`crate::task::TaskHeader::pool`]), so compiled code takes
//! an object off the list of its size with two loads and a store, wherever
//! the task runs.
//!
//! - **Slab:** [`SLAB`] bytes at a multiple of [`SLAB`], so an object's
//!   address gives its slab. It belongs to the pool that made it for as
//!   long as it lives, and only the thread that has that pool touches it.
//! - **Making an object:** from `Pool::free`. When that list is empty, all
//!   that a slab of the size has free becomes the list ([`refill`]).
//! - **Freeing one:** onto its slab's own list. A slab with nothing left
//!   in use goes back: a few are kept, the others go to mimalloc.
//! - **Freeing one of another thread's pool:** onto that pool's `remote`
//!   list, the one thing threads share, which its thread empties when it
//!   looks for a slab, or is about to sleep.
//! - **A thread that ends** leaves its pool for the next one that starts
//!   ([`IDLE`]); until then a worker about to sleep empties the pool's
//!   `remote` list in its place.
//!
//! While objects are counted or profiled ([`plain`]), each one goes
//! through the runtime: the task's header then points at [`NONE`], whose
//! lists stay empty. So it is with AddressSanitizer and in loom's models,
//! where each object is a block of its own besides, for them to watch
//! ([`take`]).

use std::cell::{Cell, UnsafeCell};
use std::collections::BTreeMap;
use std::ptr::null_mut;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use crate::object::Header;
use crate::sync::atomic::{AtomicPtr, Ordering};
use crate::sync::locals;
use crate::task::TaskHeader;

/// The size of the largest object a slab holds.
pub const LARGEST: usize = 512;
/// A size for each multiple of 8 bytes.
pub const CLASSES: usize = LARGEST / 8 + 1;
/// The bytes of a slab, and what its address is a multiple of.
const SLAB: usize = 64 << 10;
/// Where the objects of a slab start.
const FIRST: usize = 64;
/// How many bytes of a fresh slab become objects at a time, so that a
/// program with few objects of a size touches few pages.
const CARVED: usize = 4 << 10;
/// The empty slabs a pool keeps for its next objects, of any size.
const EMPTY_KEPT: usize = 16;

/// An object that is free: the next one in its list.
#[repr(C)]
struct Free {
    next: *mut Free,
}

/// The start of a slab.
#[repr(C)]
struct Slab {
    /// The pool it belongs to. Read by any thread that frees an object;
    /// written once.
    owner: *mut Pool,
    /// The objects freed since the slab last gave its list to the pool.
    free: *mut Free,
    /// The next and the one before in the pool's list of slabs with
    /// something free, or in its list of empty ones.
    next: *mut Slab,
    before: *mut Slab,
    /// The objects made of it that are not in `free`; those in the pool's
    /// list count as in use.
    used: u32,
    /// The bytes an object takes.
    size: u32,
    /// Where the part that was never used starts.
    fresh: u32,
    /// Whether it is in the pool's list of slabs with something free.
    listed: bool,
}

const _: () = assert!(std::mem::size_of::<Slab>() <= FIRST);

/// The slabs of a chunk: what is asked of mimalloc at a time, so that the
/// slabs are not each a large block of their own.
const CHUNK_SLABS: usize = 16;
const CHUNK: usize = CHUNK_SLABS * SLAB;
/// Chunks with no slab in use that are kept for the next slabs.
const CHUNKS_KEPT: usize = 2;

/// The chunks, for every thread: which slabs of each are free.
struct Chunks {
    /// A bit for each free slab, by the chunk's address.
    free: BTreeMap<usize, u16>,
    /// Chunks with a free slab, and perhaps some that have none any more.
    some: Vec<usize>,
    /// Chunks whose slabs are all free.
    unused: usize,
}

static CHUNKS: Mutex<Chunks> = Mutex::new(Chunks {
    free: BTreeMap::new(),
    some: Vec::new(),
    unused: 0,
});

fn take_slab() -> *mut Slab {
    let mut chunks = CHUNKS.lock().unwrap_or_else(|e| e.into_inner());
    let chunks = &mut *chunks;
    while let Some(&chunk) = chunks.some.last() {
        if let Some(free) = chunks.free.get_mut(&chunk).filter(|free| **free != 0) {
            if *free == u16::MAX {
                chunks.unused -= 1;
            }
            let slab = free.trailing_zeros();
            *free &= !(1 << slab);
            return with_address(chunk + slab as usize * SLAB);
        }
        chunks.some.pop();
    }
    let chunk = crate::alloc::slab(CHUNK).expose_provenance();
    chunks.free.insert(chunk, u16::MAX - 1);
    chunks.some.push(chunk);
    with_address(chunk)
}

fn with_address(address: usize) -> *mut Slab {
    std::ptr::with_exposed_provenance_mut(address)
}

/// Gives back a slab of [`take_slab`], and its chunk when it was the last
/// one in use there and enough are kept.
///
/// # Safety
///
/// Nothing uses the slab any more.
unsafe fn give_slab(slab: *mut Slab) {
    let address = slab.addr();
    let chunk = address & !(CHUNK - 1);
    let gone = {
        let mut chunks = CHUNKS.lock().unwrap_or_else(|e| e.into_inner());
        let chunks = &mut *chunks;
        let free = chunks.free.get_mut(&chunk).expect("the slab's chunk");
        if *free == 0 {
            chunks.some.push(chunk);
        }
        *free |= 1 << ((address - chunk) / SLAB);
        if *free != u16::MAX {
            return;
        }
        if chunks.unused < CHUNKS_KEPT {
            chunks.unused += 1;
            return;
        }
        chunks.free.remove(&chunk);
        // Or a later chunk at this address would be there twice.
        chunks.some.retain(|c| *c != chunk);
        chunk
    };
    crate::alloc::free_slab(with_address(gone).cast());
}

/// What a thread keeps.
#[repr(C)]
pub struct Pool {
    /// The free objects of each size; compiled code takes them, at 8 bytes
    /// times the [`class`].
    free: [*mut Free; CLASSES],
    /// Whether the thread is releasing objects in [`crate::object`]'s loop.
    pub(crate) dropping: bool,
    /// Whether this is [`NONE`].
    pub(crate) none: bool,
    /// The objects whose count reached zero, still to be freed: a list
    /// through their counts.
    pub(crate) pending: *mut Header,
    /// The header of the task the thread runs; null when it runs none.
    pub(crate) header: *mut TaskHeader,
    /// The slabs of each size that have something free.
    slabs: [*mut Slab; CLASSES],
    /// Empty slabs, and how many there are.
    empty: *mut Slab,
    empties: usize,
    /// Objects of another pool that this thread freed, not sent yet.
    leaving: *mut Chain,
    /// Objects of this pool that other threads freed.
    remote: Remote,
}

/// On a cache line of its own, as other threads write it.
#[repr(align(128))]
struct Remote(AtomicPtr<Chain>);

impl Pool {
    #[cfg(not(feature = "loom"))]
    const fn new(none: bool) -> Pool {
        Pool::with(none, AtomicPtr::new(null_mut()))
    }

    /// Loom's atomics are no constants.
    #[cfg(feature = "loom")]
    fn new(none: bool) -> Pool {
        Pool::with(none, AtomicPtr::new(null_mut()))
    }

    const fn with(none: bool, remote: AtomicPtr<Chain>) -> Pool {
        Pool {
            free: [null_mut(); CLASSES],
            dropping: false,
            none,
            pending: null_mut(),
            header: null_mut(),
            slabs: [null_mut(); CLASSES],
            empty: null_mut(),
            empties: 0,
            leaving: null_mut(),
            remote: Remote(remote),
        }
    }
}

locals! {
    /// The pool of this thread; null before it needs one and once it ends.
    static MINE: Cell<*mut Pool> = const { Cell::new(null_mut()) };
}

#[cfg(not(feature = "loom"))]
thread_local! {
    /// Leaves the pool to another thread as this one ends.
    static AT_END: AtEnd = const { AtEnd };
}

/// The pools of threads that have ended. A pool is never freed, as objects
/// of its slabs may live on.
static IDLE: Mutex<Vec<Idle>> = Mutex::new(Vec::new());

struct Idle(*mut Pool);

// SAFETY: a pool no thread has; whoever takes it out of `IDLE`, or holds
// the lock, is the only one to use it.
unsafe impl Send for Idle {}

fn idle() -> std::sync::MutexGuard<'static, Vec<Idle>> {
    IDLE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pool of every task while [`plain`] holds: nothing is ever in it,
/// and nothing writes it.
#[cfg(not(feature = "loom"))]
struct Empty(UnsafeCell<Pool>);

// SAFETY: never written (see [`NONE`]).
#[cfg(not(feature = "loom"))]
unsafe impl Sync for Empty {}

#[cfg(not(feature = "loom"))]
static NONE: Empty = Empty(UnsafeCell::new(Pool::new(true)));

/// The pool that the header of a task points at while `pool` is its
/// thread's.
#[cfg(not(feature = "loom"))]
fn seen(pool: *mut Pool) -> *mut Pool {
    if plain() {
        NONE.0.get()
    } else {
        pool
    }
}

/// Models run no compiled code.
#[cfg(feature = "loom")]
fn seen(pool: *mut Pool) -> *mut Pool {
    pool
}

static PLAIN: AtomicBool = AtomicBool::new(false);

/// Whether every object goes through the runtime.
fn plain() -> bool {
    cfg!(feature = "asan") || PLAIN.load(Ordering::Relaxed)
}

/// Sends every object through the runtime from here on: before tasks run,
/// or from the only one that does.
pub fn make_plain() {
    PLAIN.store(true, Ordering::Relaxed);
    // SAFETY: this thread's pool, and the header of the task it runs.
    unsafe {
        let header = (*mine()).header;
        if !header.is_null() {
            (*header).pool = seen(mine());
        }
    }
}

#[cfg(not(feature = "loom"))]
struct AtEnd;

#[cfg(not(feature = "loom"))]
impl Drop for AtEnd {
    fn drop(&mut self) {
        let pool = MINE.replace(null_mut());
        if !pool.is_null() {
            // SAFETY: this thread had it, and has it no more.
            unsafe { trim(pool) };
            idle().push(Idle(pool));
        }
    }
}

/// This thread's pool. A function of its own: a task can move to another
/// thread whenever it switches, so no caller may keep what it gives across
/// a switch.
#[inline(never)]
pub fn mine() -> *mut Pool {
    let pool = MINE.with(Cell::get);
    if pool.is_null() {
        return first();
    }
    pool
}

#[cold]
#[inline(never)]
fn first() -> *mut Pool {
    let left = idle().pop();
    let pool = match left {
        Some(Idle(pool)) => pool,
        None => Box::into_raw(Box::new(Pool::new(false))),
    };
    MINE.with(|mine| mine.set(pool));
    // Registers it. In a thread that is ending already the pool is lost,
    // which costs its memory and nothing else. So it is in a model, whose
    // atomics are of no use to the next run.
    #[cfg(not(feature = "loom"))]
    AT_END.try_with(|_| ()).ok();
    pool
}

/// Makes `header`'s task, null for none, the one this thread runs; returns
/// the one before.
///
/// # Safety
///
/// `header` must be null or the header of a task that runs here next.
pub(crate) unsafe fn enter(header: *mut TaskHeader) -> *mut TaskHeader {
    let pool = mine();
    if !header.is_null() {
        (*header).pool = seen(pool);
    }
    std::mem::replace(&mut (*pool).header, header)
}

/// The list for objects of `size` bytes, at most [`LARGEST`].
#[inline(always)]
pub const fn class(size: usize) -> usize {
    size.div_ceil(8)
}

/// An object of `size` bytes, which may hold anything.
///
/// # Safety
///
/// `pool` must be this thread's, and `size` from 8 to [`LARGEST`].
#[cfg(any(feature = "asan", feature = "loom"))]
pub(crate) unsafe fn take(_pool: *mut Pool, size: usize) -> *mut u8 {
    crate::alloc::piece(size)
}

/// As above, from the pool's list.
///
/// # Safety
///
/// As above.
#[cfg(not(any(feature = "asan", feature = "loom")))]
#[inline(always)]
pub(crate) unsafe fn take(pool: *mut Pool, size: usize) -> *mut u8 {
    take_from(pool, size)
}

/// Gives back an object of [`take`].
///
/// # Safety
///
/// `pool` must be this thread's, and the object at `memory` not used
/// again.
#[inline(always)]
pub(crate) unsafe fn give(pool: *mut Pool, memory: *mut u8) {
    if cfg!(any(feature = "asan", feature = "loom")) {
        return crate::alloc::free_object(memory);
    }
    give_to(pool, memory);
}

/// [`take`], of a slab always.
#[inline(always)]
#[cfg_attr(any(feature = "asan", feature = "loom"), allow(dead_code))]
unsafe fn take_from(pool: *mut Pool, size: usize) -> *mut u8 {
    debug_assert!((8..=LARGEST).contains(&size) && !(*pool).none);
    let list = &mut (*pool).free[class(size)];
    let first = *list;
    if first.is_null() {
        return refill(pool, class(size));
    }
    *list = (*first).next;
    first.cast()
}

/// [`give`], for an object of [`take_from`].
#[inline(always)]
unsafe fn give_to(pool: *mut Pool, memory: *mut u8) {
    let slab = slab_of(memory);
    if (*slab).owner != pool {
        return give_remote(pool, slab, memory.cast());
    }
    give_own(pool, slab, memory.cast());
}

#[inline(always)]
fn slab_of(memory: *mut u8) -> *mut Slab {
    memory.map_addr(|a| a & !(SLAB - 1)).cast()
}

#[inline(always)]
unsafe fn give_own(pool: *mut Pool, slab: *mut Slab, object: *mut Free) {
    (*object).next = (*slab).free;
    (*slab).free = object;
    (*slab).used -= 1;
    if !(*slab).listed || (*slab).used == 0 {
        changed(pool, slab);
    }
}

/// `slab` has something free for the first time since it gave its list
/// away, or has nothing in use any more.
#[cold]
#[inline(never)]
unsafe fn changed(pool: *mut Pool, slab: *mut Slab) {
    let class = class((*slab).size as usize);
    if (*slab).used > 0 {
        list(pool, slab, class);
        return;
    }
    if (*slab).listed {
        unlist(pool, slab, class);
    }
    if (*pool).empties >= EMPTY_KEPT {
        give_slab(slab);
        return;
    }
    (*slab).next = (*pool).empty;
    (*pool).empty = slab;
    (*pool).empties += 1;
}

unsafe fn list(pool: *mut Pool, slab: *mut Slab, class: usize) {
    let first = (*pool).slabs[class];
    (*slab).next = first;
    (*slab).before = null_mut();
    (*slab).listed = true;
    if !first.is_null() {
        (*first).before = slab;
    }
    (*pool).slabs[class] = slab;
}

unsafe fn unlist(pool: *mut Pool, slab: *mut Slab, class: usize) {
    let (next, before) = ((*slab).next, (*slab).before);
    if before.is_null() {
        (*pool).slabs[class] = next;
    } else {
        (*before).next = next;
    }
    if !next.is_null() {
        (*next).before = before;
    }
    (*slab).listed = false;
}

/// The first object of objects of one slab on their way back to its pool:
/// linked from here to `last` by their `next`.
#[repr(C)]
struct Chain {
    next: *mut Free,
    /// Where the last one is in the slab, and how many there are.
    last: u32,
    count: u32,
    /// The next chain of the pool.
    chain: *mut Chain,
}

const _: () = assert!(std::mem::size_of::<Chain>() <= crate::object::HEADER_SIZE);

/// The most objects of a chain: what a thread may keep from their pool.
const CHAIN: u32 = 64;

/// Leaves `object`, of `slab`, to the thread that has its pool. Objects of
/// one slab are mostly freed one after another, so they gather in a chain
/// that goes back in one step.
#[inline(never)]
unsafe fn give_remote(pool: *mut Pool, slab: *mut Slab, object: *mut Free) {
    let chain = (*pool).leaving;
    if !chain.is_null() {
        if slab_of(chain.cast()) == slab && (*chain).count < CHAIN {
            (*object).next = (*chain).next;
            (*chain).next = object;
            if (*chain).count == 1 {
                (*chain).last = (object.addr() - slab.addr()) as u32;
            }
            (*chain).count += 1;
            return;
        }
        send(chain);
    }
    let chain = object.cast::<Chain>();
    chain.write(Chain {
        next: null_mut(),
        last: (object.addr() - slab.addr()) as u32,
        count: 1,
        chain: null_mut(),
    });
    (*pool).leaving = chain;
}

/// Puts `chain` on the list of its slab's pool.
unsafe fn send(chain: *mut Chain) {
    let owner = (*slab_of(chain.cast())).owner;
    let remote = &(*owner).remote.0;
    let mut first = remote.load(Ordering::Relaxed);
    loop {
        (*chain).chain = first;
        // `Release`: the owner sees all this thread did with the objects.
        match remote.compare_exchange_weak(first, chain, Ordering::Release, Ordering::Relaxed) {
            Ok(_) => return,
            Err(now) => first = now,
        }
    }
}

/// Sends what `pool`'s thread freed of other pools.
unsafe fn send_leaving(pool: *mut Pool) {
    let chain = std::mem::replace(&mut (*pool).leaving, null_mut());
    if !chain.is_null() {
        send(chain);
    }
}

/// Takes back what other threads freed.
unsafe fn collect(pool: *mut Pool) {
    let remote = &(*pool).remote.0;
    if remote.load(Ordering::Relaxed).is_null() {
        return;
    }
    // The whole list at once, so no thread can put a chain back between a
    // look at it and its removal.
    let mut chain = remote.swap(null_mut(), Ordering::Acquire);
    while !chain.is_null() {
        let Chain {
            last,
            count,
            chain: next,
            ..
        } = *chain;
        let slab = slab_of(chain.cast());
        let last = slab.cast::<u8>().add(last as usize).cast::<Free>();
        (*last).next = (*slab).free;
        (*slab).free = chain.cast();
        (*slab).used -= count;
        if !(*slab).listed || (*slab).used == 0 {
            changed(pool, slab);
        }
        chain = next;
    }
}

/// Fills the empty list of `class`, and takes an object off it.
#[cold]
#[inline(never)]
unsafe fn refill(pool: *mut Pool, class: usize) -> *mut u8 {
    collect(pool);
    let mut slab = (*pool).slabs[class];
    if slab.is_null() {
        slab = fresh(pool, class);
    }
    let mut first = std::mem::replace(&mut (*slab).free, null_mut());
    if first.is_null() {
        first = carve(slab);
    }
    // All that is made of it is in use or in the pool's list now.
    let size = (*slab).size;
    (*slab).used = ((*slab).fresh - FIRST as u32) / size;
    let more = (*slab).fresh + size <= SLAB as u32;
    match ((*slab).listed, more) {
        (true, false) => unlist(pool, slab, class),
        (false, true) => list(pool, slab, class),
        _ => {}
    }
    (*pool).free[class] = (*first).next;
    first.cast()
}

/// A slab for objects of `class` with nothing made of it.
unsafe fn fresh(pool: *mut Pool, class: usize) -> *mut Slab {
    let mut slab = (*pool).empty;
    if slab.is_null() {
        slab = take_slab();
    } else {
        (*pool).empty = (*slab).next;
        (*pool).empties -= 1;
    }
    slab.write(Slab {
        owner: pool,
        free: null_mut(),
        next: null_mut(),
        before: null_mut(),
        used: 0,
        size: 8 * class as u32,
        fresh: FIRST as u32,
        listed: false,
    });
    slab
}

/// Makes a list of objects of the next bytes of `slab` that were never
/// used, which has room for one.
unsafe fn carve(slab: *mut Slab) -> *mut Free {
    let size = (*slab).size as usize;
    let start = (*slab).fresh as usize;
    let count = (CARVED / size).max(1).min((SLAB - start) / size);
    let base = slab.cast::<u8>().add(start);
    for i in 0..count {
        let object = base.add(i * size).cast::<Free>();
        (*object).next = if i + 1 < count {
            base.add((i + 1) * size).cast()
        } else {
            null_mut()
        };
    }
    (*slab).fresh = (start + count * size) as u32;
    base.cast()
}

/// Gives back what `pool` has no use for now: what its lists hold goes to
/// the slabs, and the empty ones to mimalloc.
unsafe fn trim(pool: *mut Pool) {
    send_leaving(pool);
    collect(pool);
    for class in 0..CLASSES {
        let mut object = std::mem::replace(&mut (*pool).free[class], null_mut());
        while !object.is_null() {
            let next = (*object).next;
            give_own(pool, slab_of(object.cast()), object);
            object = next;
        }
    }
    while !(*pool).empty.is_null() {
        let slab = (*pool).empty;
        (*pool).empty = (*slab).next;
        give_slab(slab);
    }
    (*pool).empties = 0;
}

/// Called by a worker that has slept a while with nothing to do.
pub(crate) fn resting() {
    // SAFETY: this thread's pool, and those no thread has, which the lock
    // keeps from being taken.
    unsafe {
        trim(mine());
        if let Ok(idle) = IDLE.try_lock() {
            for Idle(pool) in idle.iter() {
                trim(*pool);
            }
        }
    }
}

/// Called by a worker that is about to sleep.
pub(crate) fn sleeping() {
    // SAFETY: this thread's pool.
    unsafe {
        let pool = mine();
        send_leaving(pool);
        collect(pool);
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/pool.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    /// A pool of the test's own, emptied and freed at its end.
    struct Own(*mut Pool);

    impl Own {
        fn new() -> Own {
            Own(Box::into_raw(Box::new(Pool::new(false))))
        }

        fn listed(&self, size: usize) -> usize {
            let mut slab = unsafe { (*self.0).slabs[class(size)] };
            let mut count = 0;
            while !slab.is_null() {
                count += 1;
                slab = unsafe { (*slab).next };
            }
            count
        }
    }

    impl Drop for Own {
        fn drop(&mut self) {
            // SAFETY: nothing else uses it.
            unsafe {
                trim(self.0);
                assert!((*self.0).slabs.iter().all(|s| s.is_null()), "a leak");
                drop(Box::from_raw(self.0));
            }
        }
    }

    #[test]
    fn objects_do_not_overlap_and_come_back() {
        let pool = Own::new();
        for size in [24, 32, 40, 41, 48, 100, 256, LARGEST] {
            // SAFETY: the pool and the objects are this test's.
            unsafe {
                let mut objects: Vec<*mut u8> = Vec::new();
                for round in 0..3 {
                    for i in 0..5000 {
                        let object = take_from(pool.0, size);
                        assert_eq!(object as usize % 8, 0);
                        object.write_bytes((i % 251) as u8, size);
                        objects.push(object);
                    }
                    for (i, object) in objects.iter().enumerate() {
                        for at in [0, size / 2, size - 1] {
                            assert_eq!(object.add(at).read(), (i % 5000 % 251) as u8);
                        }
                    }
                    let mut seen: Vec<usize> = objects.iter().map(|o| *o as usize).collect();
                    seen.sort_unstable();
                    assert!(seen.windows(2).all(|w| w[0] + size <= w[1]));
                    // Every other one the first time, then all.
                    let mut keep = Vec::new();
                    for (i, object) in objects.drain(..).enumerate() {
                        if round == 0 && i % 2 == 0 {
                            keep.push((i, object));
                        } else {
                            give_to(pool.0, object);
                        }
                    }
                    for (_, object) in keep {
                        give_to(pool.0, object);
                    }
                }
                // The one whose objects are in the pool's list.
                assert!(pool.listed(size) <= 1, "{}", pool.listed(size));
            }
        }
    }

    #[test]
    fn a_slab_freed_in_part_is_used_again() {
        let pool = Own::new();
        // SAFETY: as above.
        unsafe {
            let objects: Vec<_> = (0..20_000).map(|_| take_from(pool.0, 64)).collect();
            let slabs = |o: &[*mut u8]| {
                let mut s: Vec<_> = o.iter().map(|o| slab_of(*o) as usize).collect();
                s.sort_unstable();
                s.dedup();
                s
            };
            let before = slabs(&objects);
            for object in objects.iter().step_by(2) {
                give_to(pool.0, *object);
            }
            let again: Vec<_> = (0..10_000).map(|_| take_from(pool.0, 64)).collect();
            assert!(slabs(&again).iter().all(|s| before.contains(s)));
            for object in again
                .into_iter()
                .chain(objects.into_iter().skip(1).step_by(2))
            {
                give_to(pool.0, object);
            }
        }
    }

    #[test]
    fn other_threads_give_objects_back_to_the_pool_they_came_from() {
        let pool = Own::new();
        // SAFETY: each object is freed once; the threads end before the
        // pool is looked at again.
        unsafe {
            for _ in 0..20 {
                let objects: Vec<usize> =
                    (0..4000).map(|_| take_from(pool.0, 48) as usize).collect();
                std::thread::scope(|s| {
                    for part in objects.chunks(1000) {
                        s.spawn(move || {
                            for object in part {
                                give_to(mine(), *object as *mut u8);
                            }
                            sleeping();
                        });
                    }
                    // Meanwhile the owner goes on.
                    for _ in 0..10 {
                        let own: Vec<_> = (0..1000).map(|_| take_from(pool.0, 48)).collect();
                        for object in own {
                            give_to(pool.0, object);
                        }
                    }
                });
            }
        }
        // `Own` finds a leak if one is lost.
    }

    #[test]
    fn a_thread_that_ends_leaves_its_pool() {
        let made = std::thread::spawn(|| {
            // SAFETY: this thread's pool.
            let object = unsafe { take_from(mine(), 48) };
            (object as usize, mine() as usize)
        });
        let (object, pool) = made.join().unwrap();
        // SAFETY: the object is still live, and freed once.
        unsafe {
            assert_eq!((*slab_of(object as *mut u8)).owner as usize, pool);
            give_to(mine(), object as *mut u8);
        }
        resting();
    }
}
