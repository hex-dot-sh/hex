//! Heap objects: a [`Header`] with the reference count, followed by the
//! value. A value that is not referenced any more is released: its drop
//! function releases what it holds, then its memory is freed.
//!
//! Literals are objects in the program's data, with [`STATIC_RC`] as their
//! count; they are never counted or freed. An object the compiler put in
//! a stack frame (T86) is counted like any other, and its size of 0 tells
//! that releasing it only releases what it holds.
//!
//! A value where an object's address is expected may be a short string
//! instead, held in the value itself (D131, [`crate::string`]): its lowest
//! bit is set. It is no object, so counting, sharing and copying out of
//! an arena leave it as it is.
//!
//! Counts are plain until an object is shared between tasks, which may run
//! on different threads (D41, T65): [`hex_share`] then sets [`SHARED`] in
//! the count of the object and of everything it holds, and from then on
//! its count changes atomically. While another reference to it remains,
//! a shared object is not unique, so copy-on-write copies it instead of
//! changing it in place, as in Lean 4: what another thread can see never
//! changes. Once the others are gone, its count is `SHARED` and 1, and
//! its owner may change it in place, as with `Arc::get_mut` (T85):
//! [`hex_is_unique`] then makes it unshared again, as no other thread can
//! reach it, so what is stored in it need not be shared. What it holds
//! stays shared: a shared object only ever holds shared ones, which is why
//! [`hex_share`] never visits them again.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use crate::pool::{self, Pool};
use crate::string::is_inline;
use crate::sync::atomic::{fence, AtomicU64};
use crate::sync::locals;
use crate::task;

// The functions every allocation and release goes through each start a
// section of their own, aligned to a cache line (T201). Without that,
// where they lie depends on the size of whatever code comes before them:
// after an unrelated change to the strings, binary trees ran 5% slower
// with the very same instructions in `hex_dec`, and as before once its
// functions were aligned.
macro_rules! own_section {
    ($macos:literal, $linux:literal) => {
        #[cfg(target_os = "macos")]
        std::arch::global_asm!(
            concat!(".section __TEXT,", $macos, ",regular,pure_instructions"),
            ".p2align 6",
            ".text"
        );
        #[cfg(target_os = "linux")]
        std::arch::global_asm!(
            concat!(".section ", $linux, ",\"ax\",@progbits"),
            ".p2align 6",
            ".previous"
        );
    };
}

own_section!("__hex_alloc", ".text.hex_alloc");
own_section!("__hex_allocheap", ".text.hex_alloc_heap");
own_section!("__hex_allocf", ".text.hex_alloc_fields");
own_section!("__hex_allocfh", ".text.hex_alloc_heap_fields");
own_section!("__hex_inc", ".text.hex_inc");
own_section!("__hex_dec", ".text.hex_dec");
own_section!("__hex_free", ".text.hex_free");
own_section!("__hex_release", ".text.hex_release");

/// Called with [`RELEASE`] to release what an object holds, such as the
/// elements of an array, just before the object itself is freed; with
/// [`SHARE`] to pass [`hex_share`] to each object it holds.
pub type DropFn = unsafe extern "C" fn(*mut Header, u64);

/// What a [`DropFn`] does.
pub const RELEASE: u64 = 0;
pub const SHARE: u64 = 1;
/// On a copy of an object, just made outside an arena with the same bytes
/// (T87, D65): replace each object it holds with
/// [`crate::arena::hex_promote_field`] of it, and give it a buffer of its
/// own if it has one.
pub const PROMOTE: u64 = 2;

/// Set in the `size` of an object in an arena (T87, D65): the top half is
/// then the arena's tag, and the bottom half the object's size.
pub const ARENA: u64 = 1 << 63;

/// The size of `object`, header included, wherever it is.
///
/// # Safety
///
/// `object` must be a live object.
pub unsafe fn size_of_object(object: *const Header) -> u64 {
    let size = (*object).size;
    if size & ARENA != 0 {
        size & 0xFFFF_FFFF
    } else {
        size
    }
}

/// The arena tag of `object`: the top half of its `size`, 0 outside an
/// arena.
///
/// # Safety
///
/// `object` must be a live object.
pub unsafe fn tag_of(object: *const Header) -> u64 {
    (*object).size >> 32
}

/// The start of every heap object.
#[repr(C)]
#[derive(Debug)]
pub struct Header {
    /// The references to the object, or [`STATIC_RC`].
    pub rc: u64,
    /// The size of the whole object, header included, to free it; 0 for
    /// one in a function's stack frame (T86), which its frame holds, so
    /// releasing it only runs its drop function.
    pub size: u64,
    /// `None` when the object holds no counted references.
    pub drop: Option<DropFn>,
}

/// The lowest byte of the value of a constructor without fields (D132):
/// `None`, `Ok()`, the `Leaf` of a tree. Such a value is no object: its
/// lowest bit is set, as a short string's is (D131), so nothing is
/// allocated for it and counting skips it; this byte is one no short
/// string has, and the constructor's tag is in the bytes above it.
pub const NO_FIELDS: u64 = 0x11;

/// The value of the constructor `tag` of a variant, which has no fields.
pub const fn no_fields(tag: u64) -> u64 {
    tag << 8 | NO_FIELDS
}

/// The lowest byte of the `None` of an `option` whose `Some(x)` is `x`
/// itself (D132): an `option` of what is stored as an object. No object,
/// no short string and no constructor without fields has this byte.
pub const BARE_NONE: u64 = 0x21;

/// The `None` of such an `option`, when what it holds is itself such an
/// `option` `depth` deep (0 for any other type): each level has a `None`
/// of its own, so `Some(None)` is not `None`.
pub const fn bare_none(depth: u64) -> u64 {
    depth << 8 | BARE_NONE
}

/// The tag of the constructor that made the variant `value`: read from
/// its object, or, for a constructor without fields, from the value.
///
/// # Safety
///
/// `value` must be a live value of a variant type.
pub unsafe fn constructor(value: *const Header) -> u64 {
    if is_inline(value) {
        return value as u64 >> 8;
    }
    ((value as *const u8).add(HEADER_SIZE) as *const u64).read()
}

/// The size of [`Header`]; the value starts this many bytes in.
pub const HEADER_SIZE: usize = std::mem::size_of::<Header>();

/// Objects are aligned for any value Hex stores in them.
pub const ALIGN: usize = 8;

/// The count of an object in the program's data, which is never freed.
pub const STATIC_RC: u64 = u64::MAX;

/// Set in the count of a shared object: the bits below it are the count,
/// changed atomically.
pub const SHARED: u64 = 1 << 62;

/// The count of `object`, read atomically: another thread may be changing
/// it if the object is shared.
///
/// # Safety
///
/// `object` must be a live object.
#[cfg(not(feature = "loom"))]
#[inline]
pub unsafe fn count_word(object: *const Header) -> &'static AtomicU64 {
    // SAFETY: `rc` is the first field, a `u64`, as an `AtomicU64` is.
    unsafe { &*(object as *const AtomicU64) }
}

/// As above, from where a model keeps it.
///
/// # Safety
///
/// `object` must be a live object.
#[cfg(feature = "loom")]
#[track_caller]
pub unsafe fn count_word(object: *const Header) -> std::rc::Rc<AtomicU64> {
    crate::sync::objects::count(object as usize, (*object).rc)
}

/// Whether anything counts the objects made and freed on the heap: the
/// leak check ([`count_live_objects`]) or `HEX_STATS` ([`crate::stats`]).
///
/// One look at this is all that making or freeing an object costs a
/// program that asked for neither. Counting live objects always meant one
/// count that every worker wrote at every allocation and every free: one
/// cache line all of them waited for, which made eight tasks allocating
/// at once thirty times slower than they are without it. This is only
/// read, so the workers share it without waiting.
static WATCHED: AtomicBool = AtomicBool::new(false);

/// Makes every object made and freed from here on reach the counts.
pub(crate) fn watch() {
    WATCHED.store(true, Ordering::Relaxed);
    crate::pool::make_plain();
}

/// Whether live objects are counted: with `HEX_LEAK_CHECK` (see
/// [`crate::entry`]), and in tests that compare [`live_objects`].
static COUNTING: AtomicBool = AtomicBool::new(false);

/// Objects allocated and not yet freed, while they are counted.
static LIVE: AtomicI64 = AtomicI64::new(0);

/// Counts live objects from here on. Call it before the first object is
/// made: one made before and freed after is counted out but never in.
pub fn count_live_objects() {
    COUNTING.store(true, Ordering::Relaxed);
    watch();
}

/// Adds `n` to the count of live objects, if they are counted.
fn count_live(n: i64) {
    if COUNTING.load(Ordering::Relaxed) {
        LIVE.fetch_add(n, Ordering::Relaxed);
    }
}

/// How many objects are allocated and not yet freed; zero unless they
/// are counted ([`count_live_objects`]).
pub fn live_objects() -> i64 {
    LIVE.load(Ordering::Relaxed)
}

/// Counts `n` objects of an arena that was kept because they were still
/// live (T87), so the leak check reports them.
pub fn count_kept(n: i64) {
    count_live(n);
}

/// A new object of `size` bytes, header included, with a count of 1. The
/// bytes after the header are zero. It is in the task's arena while the
/// task has one (T87, D65), else on the heap.
///
/// # Safety
///
/// `size` must be at least [`HEADER_SIZE`], and `drop`, if given, must
/// accept this object.
#[no_mangle]
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_alloc,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_alloc")]
pub unsafe extern "C" fn hex_alloc(size: u64, drop: Option<DropFn>) -> *mut Header {
    let pool = pool::mine();
    if let Some(arena) = arena_of(pool) {
        return (*arena).alloc(size, drop);
    }
    zeroed(pool, size, drop)
}

/// The innermost arena of the task that `pool`'s thread runs, if any.
#[inline(always)]
unsafe fn arena_of(pool: *mut Pool) -> Option<*mut crate::arena::Arena> {
    let header = (*pool).header;
    if header.is_null() || (*header).arena.is_null() {
        return None;
    }
    Some((*header).arena)
}

/// A new object on the heap with zeroes after its header, from `pool`'s
/// lists or the allocator.
#[inline(always)]
unsafe fn zeroed(pool: *mut Pool, size: u64, drop: Option<DropFn>) -> *mut Header {
    if size as usize > pool::LARGEST {
        return on_heap(crate::alloc::object(size as usize), size, drop);
    }
    crate::prof::allocated(size as usize);
    let memory = pool::take(pool, size as usize);
    std::ptr::write_bytes(memory, 0, size as usize);
    on_heap(memory, size, drop)
}

/// [`zeroed`] without the zeroes.
#[inline(always)]
unsafe fn unzeroed(pool: *mut Pool, size: u64, drop: Option<DropFn>) -> *mut Header {
    if size as usize > pool::LARGEST {
        return on_heap(crate::alloc::object_unzeroed(size as usize), size, drop);
    }
    crate::prof::allocated(size as usize);
    on_heap(pool::take(pool, size as usize), size, drop)
}

/// Gives back the memory of the heap object at `object`, of `size` bytes.
///
/// # Safety
///
/// `pool` must be this thread's, and `object` not used again.
#[inline(always)]
unsafe fn give_back(pool: *mut Pool, object: *mut Header, size: u64) {
    if size as usize > pool::LARGEST {
        crate::alloc::free_object(object.cast());
    } else {
        pool::give(pool, object.cast());
    }
}

/// [`alloc_heap`], for compiled code that has seen that the task has no
/// arena (T87).
///
/// # Safety
///
/// As [`hex_alloc`].
#[no_mangle]
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_allocheap,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_alloc_heap")]
pub unsafe extern "C" fn hex_alloc_heap(size: u64, drop: Option<DropFn>) -> *mut Header {
    alloc_heap(size, drop)
}

/// A new object on the heap, as [`hex_alloc`] makes outside an arena: for
/// objects that hold what only the runtime may copy (a channel's end, a
/// `Shared` cell, a request), which never go in an arena.
///
/// # Safety
///
/// As [`hex_alloc`].
#[inline(always)]
pub unsafe fn alloc_heap(size: u64, drop: Option<DropFn>) -> *mut Header {
    zeroed(pool::mine(), size, drop)
}

/// [`hex_alloc`] without zeroing the bytes after the header (T452): for
/// compiled code, which writes a constructor's tag and every slot of its
/// fields, the part of a slot a narrow field leaves included, before the
/// object is used; and for strings, whose length and text the runtime
/// writes. A call, not inlined in each string function: inlined, JSON
/// took 0.5% more instructions.
///
/// # Safety
///
/// As [`hex_alloc`], and the caller must write every byte after the
/// header before anything reads it.
#[no_mangle]
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_allocf,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_alloc_fields")]
pub unsafe extern "C" fn hex_alloc_fields(size: u64, drop: Option<DropFn>) -> *mut Header {
    let pool = pool::mine();
    if let Some(arena) = arena_of(pool) {
        return (*arena).alloc_unzeroed(size, drop);
    }
    unzeroed(pool, size, drop)
}

/// [`hex_alloc_fields`], for compiled code that has seen that the task
/// has no arena (T87).
///
/// # Safety
///
/// As [`hex_alloc_fields`].
#[no_mangle]
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_allocfh,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_alloc_heap_fields")]
pub unsafe extern "C" fn hex_alloc_heap_fields(size: u64, drop: Option<DropFn>) -> *mut Header {
    let pool = (*task::running_header()).pool;
    unzeroed(if (*pool).none { pool::mine() } else { pool }, size, drop)
}

/// The object at `memory`, just allocated on the heap: its header, and
/// the count for whoever is watching.
#[inline(always)]
unsafe fn on_heap(memory: *mut u8, size: u64, drop: Option<DropFn>) -> *mut Header {
    let object = memory as *mut Header;
    object.write(Header { rc: 1, size, drop });
    #[cfg(feature = "loom")]
    crate::sync::objects::made(object as usize);
    if WATCHED.load(Ordering::Relaxed) {
        made(size);
    }
    object
}

/// Counts an object just made on the heap, for whoever is watching.
#[cold]
#[inline(never)]
fn made(size: u64) {
    count_live(1);
    crate::stats::count(|c| {
        crate::stats::bump(&c.allocated, 1);
        crate::stats::bump(&c.bytes, size);
    });
}

/// Counts an object just freed from the heap, for whoever is watching.
#[cold]
#[inline(never)]
fn freed() {
    count_live(-1);
    crate::stats::count(|c| crate::stats::bump(&c.freed, 1));
}

/// Adds a reference to `object`.
///
/// # Safety
///
/// `object` must be a live object.
#[no_mangle]
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_inc,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_inc")]
pub unsafe extern "C" fn hex_inc(object: *mut Header) {
    if is_inline(object) {
        return;
    }
    let count = count_word(object);
    let rc = count.load(Ordering::Relaxed);
    if rc == STATIC_RC {
        // It may be in read-only memory: never write its count.
    } else if rc & SHARED != 0 {
        // A new reference comes from an existing one, so no ordering is
        // needed, as in `Arc::clone`.
        count.fetch_add(1, Ordering::Relaxed);
        crate::stats::count(|c| {
            crate::stats::bump(&c.inc, 1);
            crate::stats::bump(&c.atomic_inc, 1);
        });
    } else {
        count.store(rc + 1, Ordering::Relaxed);
        crate::stats::count(|c| crate::stats::bump(&c.inc, 1));
    }
}

/// Removes a reference to `object`, releasing it when it was the last.
///
/// # Safety
///
/// `object` must be a live object, and the caller must own the reference;
/// or null, which is skipped: the hole a part of a place leaves while it is
/// taken out to change (R6), which a panic may release with its parent.
#[no_mangle]
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_dec,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_dec")]
pub unsafe extern "C" fn hex_dec(object: *mut Header) {
    if object.is_null() || is_inline(object) {
        return;
    }
    if last_reference(object) {
        release_last(object);
    }
}

/// Removes a reference to `object`, a live object that is not inline, and
/// tells whether it was the last: then the caller frees it.
///
/// # Safety
///
/// As [`hex_dec`], with `object` neither null nor inline.
#[inline(always)]
unsafe fn last_reference(object: *mut Header) -> bool {
    let count = count_word(object);
    let rc = count.load(Ordering::Relaxed);
    if rc == STATIC_RC {
        return false;
    }
    crate::stats::count(|c| {
        crate::stats::bump(&c.dec, 1);
        if rc & SHARED != 0 {
            crate::stats::bump(&c.atomic_dec, 1);
        }
    });
    if rc & SHARED != 0 {
        // As in `Arc::drop`: whoever releases the last reference sees
        // every other thread's use of the object.
        if count.fetch_sub(1, Ordering::Release) != SHARED + 1 {
            return false;
        }
        fence(Ordering::Acquire);
    } else if rc > 1 {
        count.store(rc - 1, Ordering::Relaxed);
        return false;
    }
    true
}

/// Frees `object`, whose last reference was just removed.
///
/// # Safety
///
/// `object` must be a live object no one else refers to.
#[inline(always)]
unsafe fn release_last(object: *mut Header) {
    release_in(pool::mine(), object);
}

/// [`release_last`] on the thread whose pool is `pool`.
///
/// # Safety
///
/// As [`hex_dec`], for an object no one refers to.
#[inline(always)]
unsafe fn release_in(pool: *mut Pool, object: *mut Header) {
    // A drop function releases the fields, which may release theirs: a
    // long list would nest as deep as it is long. So an object released
    // while another one is being dropped waits in `pending`, a list
    // through the counts of the objects, and the outermost call frees them
    // one by one.
    if (*pool).dropping {
        (*object).rc = (*pool).pending as u64;
        (*pool).pending = object;
        return;
    }
    drain(pool, object);
}

/// Frees `object`, and then what its drop function and theirs release.
#[inline(never)]
unsafe fn drain(pool: *mut Pool, object: *mut Header) {
    (*pool).dropping = true;
    let mut next = object;
    while !next.is_null() {
        // `free` may add to `pending` again.
        free(pool, next);
        next = (*pool).pending;
        if !next.is_null() {
            (*pool).pending = (*next).rc as *mut Header;
        }
    }
    (*pool).dropping = false;
}

/// Releases `object`, whose count compiled code has seen to be 1, not
/// shared, while nothing is counted ([`pool::plain`]): the last reference
/// to it is gone.
///
/// # Safety
///
/// Called on a task's stack, with a live object that no one uses after
/// this.
#[no_mangle]
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_release,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_release")]
pub unsafe extern "C" fn hex_release(object: *mut Header) {
    let pool = (*task::running_header()).pool;
    // First the case of a field of an object that is being dropped; the
    // pool of a program that counts is never dropping.
    if (*pool).dropping {
        (*object).rc = (*pool).pending as u64;
        (*pool).pending = object;
        return;
    }
    release_first(pool, object);
}

#[inline(never)]
unsafe extern "C" fn release_first(pool: *mut Pool, object: *mut Header) {
    if (*pool).none {
        return hex_dec(object);
    }
    drain(pool, object);
}

/// Whether `drop` is that of an array of objects, whose elements may be
/// arrays of objects again.
#[inline(always)]
fn is_object_array(drop: DropFn) -> bool {
    std::ptr::fn_addr_eq(drop, crate::array::hex_drop_object_array as DropFn)
}

/// Removes a reference to each of `elements`, as [`hex_dec`] does one by
/// one (T453). Most elements of an array are freed with it, so each one
/// whose count reaches zero is freed here, without [`hex_dec`]'s
/// thread-local queue. The stack stays flat: a freed element's drop
/// function releases its fields through [`hex_dec`], which queues them
/// while a drop is under way. Only an element that is an array of objects
/// takes the queue, as it would free its own elements here again, as deep
/// as arrays are nested.
///
/// # Safety
///
/// Each element must be as [`hex_dec`] takes it.
pub unsafe fn dec_all(elements: &[*mut Header]) {
    let pool = pool::mine();
    for &object in elements {
        if object.is_null() || is_inline(object) || !last_reference(object) {
            continue;
        }
        match (*object).drop {
            Some(drop) if is_object_array(drop) => release_in(pool, object),
            _ => free(pool, object),
        }
    }
}

locals! {
    /// Whether this thread is in [`hex_share`]'s loop.
    static SHARING: Cell<bool> = const { Cell::new(false) };
    /// Objects still to mark as shared.
    static TO_SHARE: RefCell<Vec<*mut Header>> = const { RefCell::new(Vec::new()) };
    /// Whether [`hex_share`] makes objects immortal instead (T88).
    static IMMORTAL: Cell<bool> = const { Cell::new(false) };
    /// Whether [`hex_share`] only gathers objects, for [`reaches_at_most`].
    static REACHING: Cell<bool> = const { Cell::new(false) };
    /// The objects [`reaches_at_most`] is still to visit.
    static TO_REACH: RefCell<Vec<*mut Header>> = const { RefCell::new(Vec::new()) };
}

/// Whether `object` reaches at most `limit` objects, itself included, that
/// are not static or immortal already: what making it immortal would visit
/// (T261). It stops looking past `limit`, and changes nothing.
///
/// # Safety
///
/// `object` must be a live object that no other thread changes.
pub unsafe fn reaches_at_most(object: *mut Header, limit: usize) -> bool {
    let mut seen = std::collections::HashSet::new();
    let mut next = vec![object];
    REACHING.with(|r| r.set(true));
    while let Some(object) = next.pop() {
        if is_inline(object) || object.is_null() {
            continue;
        }
        if count_word(object).load(Ordering::Relaxed) == STATIC_RC || !seen.insert(object) {
            continue;
        }
        if seen.len() > limit {
            break;
        }
        // A drop function asked to share passes each object it holds to
        // `hex_share`, which gathers it while `REACHING` is set.
        if let Some(drop) = (*object).drop {
            drop(object, SHARE);
        }
        TO_REACH.with(|t| next.append(&mut t.borrow_mut()));
    }
    REACHING.with(|r| r.set(false));
    TO_REACH.with(|t| t.borrow_mut().clear());
    seen.len() <= limit
}

/// Runs the drop function of an object whose count is zero, then frees it.
#[cfg_attr(
    target_os = "macos",
    link_section = "__TEXT,__hex_free,regular,pure_instructions"
)]
#[cfg_attr(target_os = "linux", link_section = ".text.hex_free")]
unsafe fn free(pool: *mut Pool, object: *mut Header) {
    let header = &*object;
    if let Some(drop) = header.drop {
        drop(object, RELEASE);
    }
    let size = header.size;
    if size == 0 {
        // In a stack frame (T86), which holds its memory.
        return;
    }
    if size & ARENA != 0 {
        // Its arena frees it with the rest (T87).
        crate::arena::released(object);
        return;
    }
    #[cfg(feature = "loom")]
    crate::sync::objects::freed(object as usize);
    give_back(pool, object, size);
    if WATCHED.load(Ordering::Relaxed) {
        freed();
    }
}

/// Whether `object` has no other reference, so it can be changed in place
/// (copy-on-write, §4). A shared object whose other references are all
/// gone is unique, and stops being shared (T85, see the module).
///
/// While the task has an arena (T87, D65), only that arena's objects are:
/// an older one must not come to hold the arena's objects, which go with
/// it, so a change copies it into the arena first.
///
/// The compiler checks for a count of 1 and the tag itself, and calls this
/// when the count is `SHARED` and 1.
///
/// # Safety
///
/// `object` must be a live object, and the caller must own a reference.
#[no_mangle]
pub unsafe extern "C" fn hex_is_unique(object: *const Header) -> bool {
    if is_inline(object) {
        return false;
    }
    let current = crate::arena::current_tag();
    if current != 0 && tag_of(object) != current {
        return false;
    }
    let count = count_word(object);
    // Acquire, as in `Arc::get_mut`: the threads that released the other
    // references are done with the object before it changes.
    match count.load(Ordering::Acquire) {
        1 => true,
        rc if rc == SHARED + 1 => {
            // No other thread can reach it to change the count meanwhile.
            count.store(1, Ordering::Relaxed);
            crate::stats::count(|c| crate::stats::bump(&c.unshared, 1));
            true
        }
        _ => false,
    }
}

/// Marks `object` and every object it holds as shared, so their counts
/// change atomically from now on (D41). Objects already shared, and the
/// objects they hold, are not visited again.
///
/// # Safety
///
/// `object` must be a live object that no other thread can reach yet.
#[no_mangle]
pub unsafe extern "C" fn hex_share(object: *mut Header) {
    if is_inline(object) {
        return;
    }
    if REACHING.with(Cell::get) {
        TO_REACH.with(|t| t.borrow_mut().push(object));
        return;
    }
    // A drop function shares an object's fields by calling this again; as
    // in `hex_dec`, those wait in `TO_SHARE`, so long lists need no deep
    // recursion.
    if SHARING.with(|sharing| sharing.replace(true)) {
        TO_SHARE.with(|queue| queue.borrow_mut().push(object));
        return;
    }
    let immortal = IMMORTAL.with(Cell::get);
    let mut next = Some(object);
    while let Some(object) = next {
        let count = count_word(object);
        let rc = count.load(Ordering::Relaxed);
        if immortal && rc != STATIC_RC && (*object).size & ARENA == 0 {
            // No other task changes its count yet (see `hex_immortal`).
            count.store(STATIC_RC, Ordering::Relaxed);
            IMMORTALS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(object as usize);
            if (*object).size != 0 {
                count_live(-1);
            }
            crate::stats::count(|c| crate::stats::bump(&c.immortal, 1));
            if let Some(drop) = (*object).drop {
                drop(object, SHARE);
            }
        } else if !immortal && rc != STATIC_RC && rc & SHARED == 0 {
            count.store(rc | SHARED, Ordering::Relaxed);
            crate::stats::count(|c| crate::stats::bump(&c.shared, 1));
            if let Some(drop) = (*object).drop {
                drop(object, SHARE);
            }
        }
        next = TO_SHARE.with(|queue| queue.borrow_mut().pop());
    }
    SHARING.with(|sharing| sharing.set(false));
}

/// The objects [`hex_immortal`] made immortal, to release as the program
/// ends.
static IMMORTALS: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// Releases what the immortal objects hold, then frees them, as the program
/// ends, once no task runs (T88). What they hold that is still counted, as
/// the value of a `Shared` cell or the end of a channel, is released as it
/// was before they were immortal.
pub fn release_immortals() {
    let objects = std::mem::take(&mut *IMMORTALS.lock().unwrap_or_else(|e| e.into_inner()));
    // Every drop function first, as one may read the count of another
    // immortal object, which is never freed until then.
    for &object in &objects {
        let object = object as *mut Header;
        // SAFETY: an immortal object, which nothing uses any more.
        unsafe {
            if let Some(drop) = (*object).drop {
                drop(object, RELEASE);
            }
        }
    }
    for object in objects {
        let object = object as *mut Header;
        // SAFETY: as above; it left the objects the leak check counts
        // when it became immortal.
        unsafe {
            let size = (*object).size;
            if size != 0 {
                give_back(pool::mine(), object, size);
            }
        }
    }
}

/// Makes `object` and everything it holds immortal (T88; overview,
/// Performance plan, Immortal values): their count becomes [`STATIC_RC`],
/// like a literal's, so they are never counted again, by any task, nor
/// freed, nor changed in place. For values that live as long as the
/// program: the top-level values.
/// They leave the objects the leak check counts, and are released as the
/// program ends ([`release_immortals`]). What a `Shared` cell holds is not
/// reached, as it changes, and stays counted.
///
/// It visits what [`hex_share`] visits, and in the same way: what reaches
/// it is shared already or has not reached another task yet, and no other
/// task changes those counts while it runs, as `init` runs before `main`.
///
/// # Safety
///
/// `object` must be a live object, held as long as the program runs, with
/// no other task changing the counts of what it holds meanwhile.
#[no_mangle]
pub unsafe extern "C" fn hex_immortal(object: *mut Header) {
    IMMORTAL.with(|i| i.set(true));
    hex_share(object);
    IMMORTAL.with(|i| i.set(false));
}

/// Whether `object` is shared.
///
/// # Safety
///
/// `object` must be a live object.
pub unsafe fn is_shared(object: *const Header) -> bool {
    if is_inline(object) {
        return false;
    }
    let rc = count_word(object).load(Ordering::Relaxed);
    rc != STATIC_RC && rc & SHARED != 0
}

/// The value of `object`, right after its header.
pub fn payload(object: *mut Header) -> *mut u8 {
    (object as *mut u8).wrapping_add(HEADER_SIZE)
}

/// Frees `object`, whose only reference the caller held, without running
/// its drop function: the compiler has released or taken over its fields
/// already (T83). It counts as a `dec` that freed the object.
///
/// An object in a stack frame (T86) is left to its frame.
///
/// # Safety
///
/// `object` must be a live object with a count of 1, not shared or
/// static, that no one uses after this.
#[no_mangle]
pub unsafe extern "C" fn hex_free(object: *mut Header) {
    debug_assert_eq!(count_word(object).load(Ordering::Relaxed), 1);
    crate::stats::count(|c| crate::stats::bump(&c.dec, 1));
    let size = (*object).size;
    if size == 0 {
        // In a stack frame (T86), which holds its memory.
        return;
    }
    if size & ARENA != 0 {
        crate::arena::released(object);
        return;
    }
    #[cfg(feature = "loom")]
    crate::sync::objects::freed(object as usize);
    let pool = (*task::running_header()).pool;
    let pool = if (*pool).none { pool::mine() } else { pool };
    give_back(pool, object, size);
    if WATCHED.load(Ordering::Relaxed) {
        freed();
    }
}

/// Serializes the tests that allocate, so [`live_objects`] can be checked.
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // Before any of these tests makes an object.
    count_live_objects();
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/object.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static DROPPED: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn count_drop(_: *mut Header, mode: u64) {
        if mode == RELEASE {
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_constructor_without_fields_is_its_value() {
        // D132: the tag is above the lowest byte, the lowest bit is set
        // so that counting skips it, and no short string has that byte.
        let none = no_fields(0) as usize as *mut Header;
        let third = no_fields(2) as usize as *mut Header;
        assert!(is_inline(none) && is_inline(third));
        assert_ne!(none, crate::string::inline(b""));
        // The object with fields below is counted while it lives.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            assert_eq!(constructor(none), 0);
            assert_eq!(constructor(third), 2);
            hex_inc(third);
            hex_share(third);
            hex_dec(third);
            assert!(!hex_is_unique(third));
            // One with fields has its tag in its object.
            let object = alloc_heap((HEADER_SIZE + 16) as u64, None);
            ((object as *mut u8).add(HEADER_SIZE) as *mut u64).write(1);
            assert_eq!(constructor(object), 1);
            hex_dec(object);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn header_layout() {
        assert_eq!(HEADER_SIZE, 24);
        assert_eq!(std::mem::align_of::<Header>(), ALIGN);
    }

    #[test]
    fn last_reference_drops_and_frees() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let object = hex_alloc(HEADER_SIZE as u64 + 16, Some(count_drop));
            assert_eq!((*object).rc, 1);
            assert!(hex_is_unique(object));
            assert_eq!(*(payload(object) as *const u64), 0, "zeroed");
            hex_inc(object);
            assert!(!hex_is_unique(object));
            let before = DROPPED.load(Ordering::Relaxed);
            hex_dec(object);
            assert_eq!(DROPPED.load(Ordering::Relaxed), before);
            hex_dec(object);
            assert_eq!(DROPPED.load(Ordering::Relaxed), before + 1);
        }
        assert_eq!(live_objects(), live);
    }

    /// An object holding the next one, as a list's nodes do.
    unsafe extern "C" fn drop_next(object: *mut Header, mode: u64) {
        let next = *(payload(object) as *const *mut Header);
        if !next.is_null() {
            if mode == SHARE {
                hex_share(next);
            } else {
                hex_dec(next);
            }
        }
    }

    #[test]
    fn long_chains_are_freed_without_deep_recursion() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let mut head: *mut Header = std::ptr::null_mut();
            for _ in 0..1_000_000 {
                let node = hex_alloc(HEADER_SIZE as u64 + 8, Some(drop_next));
                *(payload(node) as *mut *mut Header) = head;
                head = node;
            }
            assert_eq!(live_objects(), live + 1_000_000);
            hex_dec(head);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn sharing_marks_everything_reachable() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let mut head: *mut Header = std::ptr::null_mut();
            let mut nodes = Vec::new();
            for _ in 0..100_000 {
                let node = hex_alloc(HEADER_SIZE as u64 + 8, Some(drop_next));
                *(payload(node) as *mut *mut Header) = head;
                head = node;
                nodes.push(node);
            }
            hex_share(head);
            assert!(nodes.iter().all(|n| is_shared(*n)));
            hex_inc(head);
            assert_eq!(count_word(head).load(Ordering::Relaxed), SHARED + 2);
            assert!(!hex_is_unique(head), "another reference remains");
            hex_dec(head);
            // T85: the last reference makes it unique and unshared again;
            // what it holds stays shared.
            assert!(hex_is_unique(head));
            assert_eq!(count_word(head).load(Ordering::Relaxed), 1);
            assert!(!is_shared(head));
            assert!(nodes[..nodes.len() - 1].iter().all(|n| is_shared(*n)));
            hex_dec(head);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn static_objects_are_never_counted() {
        let mut object = Header {
            rc: STATIC_RC,
            size: HEADER_SIZE as u64,
            drop: Some(count_drop),
        };
        let before = DROPPED.load(Ordering::Relaxed);
        unsafe {
            hex_inc(&mut object);
            hex_dec(&mut object);
            hex_dec(&mut object);
            hex_share(&mut object);
        }
        assert_eq!(object.rc, STATIC_RC);
        assert_eq!(DROPPED.load(Ordering::Relaxed), before);
    }
}
