//! Arenas (T87, D65; overview, Performance plan, Request arenas): each
//! request `Http.serve` answers, and each `Arena.scope(f)`, allocates in an
//! arena of its task, freed in one step at the end.
//!
//! - **Allocation.** While a task has an arena, [`crate::object::hex_alloc`]
//!   takes the object from it: the next bytes of a 64 KB chunk, or a block
//!   of its own for a large object. Chunks go back to a pool of the thread
//!   once their arena is freed. The objects the runtime keeps for itself (a
//!   channel's end, a `Shared` cell, a request) stay on the heap
//!   ([`crate::object::alloc_heap`]).
//! - **Counting.** An arena's objects are counted as any other, so
//!   copy-on-write still changes a unique one in place. When a count falls
//!   to zero the drop function releases what the object holds, and the
//!   memory stays until the arena goes. Each arena counts its live objects.
//! - **The tag.** An object in an arena has [`ARENA`] and the arena's tag
//!   in the top half of its `size`; the task's header has the tag of its
//!   innermost arena. Only an object of that arena is unique
//!   ([`crate::object::hex_is_unique`], and the compiler's own check): an
//!   older one, on the heap or in an arena around this one, is copied into
//!   this arena before a change, so nothing older ever holds an object of
//!   the arena, which goes first.
//! - **Leaving.** What goes where the arena does not, which the runtime
//!   sees as it shares it (D41), is copied out: a value a channel sends, a
//!   `Shared` cell holds, a new task's closure ([`out_of_arenas`]), and the
//!   result of `Arena.scope`, into the arena around it or the heap
//!   ([`hex_arena_leave`]). The copy is deep, and an object held twice is
//!   copied once: each copy's drop function, with [`PROMOTE`], replaces
//!   what it holds with copies in turn.
//! - **Safety.** An arena whose objects are not all released when it ends
//!   would leave something pointing into it: its memory is kept instead,
//!   and its live objects count as leaks for `HEX_LEAK_CHECK`.

use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::object::{
    alloc_heap, hex_dec, hex_inc, payload, size_of_object, tag_of, DropFn, Header, ALIGN, ARENA,
    HEADER_SIZE, PROMOTE, RELEASE,
};
use crate::task::TaskHeader;

/// The size of a chunk.
const CHUNK: usize = 64 << 10;

/// Objects larger than this get a block of their own.
#[cfg(not(feature = "asan"))]
const LARGE: usize = 16 << 10;
/// Every object does under AddressSanitizer, which then sees a use past
/// its end, and one after its arena is gone (D421).
#[cfg(feature = "asan")]
const LARGE: usize = 0;

/// The chunks a thread keeps for the next arenas.
const POOLED: usize = 64;

/// One arena of a task.
pub struct Arena {
    /// The top half of the `size` of its objects: [`ARENA`] shifted down,
    /// and a number.
    tag: u64,
    /// The free bytes of the current chunk.
    next: usize,
    end: usize,
    chunks: Vec<*mut u8>,
    large: Vec<(*mut u8, Layout)>,
    /// Its objects whose count is not zero.
    live: u64,
    /// The arena around it, or null.
    outer: *mut Arena,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static POOL: RefCell<Vec<*mut u8>> = const { RefCell::new(Vec::new()) };
}

fn chunk_layout() -> Layout {
    Layout::from_size_align(CHUNK, ALIGN).expect("a chunk's layout")
}

fn header() -> Option<*mut TaskHeader> {
    crate::unwind::current_header()
}

/// The running task's innermost arena, if any.
pub fn current() -> Option<*mut Arena> {
    let header = header()?;
    // SAFETY: the running task's header.
    let arena = unsafe { (*header).arena };
    (!arena.is_null()).then_some(arena)
}

/// The tag of the running task's innermost arena; 0 without one.
pub fn current_tag() -> u64 {
    // SAFETY: the running task's header.
    header().map_or(0, |header| unsafe { (*header).arena_tag })
}

impl Arena {
    /// A new object of `size` bytes, as [`crate::object::hex_alloc`].
    ///
    /// # Safety
    ///
    /// As [`crate::object::hex_alloc`].
    pub unsafe fn alloc(&mut self, size: u64, drop: Option<DropFn>) -> *mut Header {
        self.place(size, drop, true)
    }

    /// [`Arena::alloc`] without zeroing the bytes after the header, as
    /// [`crate::object::hex_alloc_fields`] (T452).
    ///
    /// # Safety
    ///
    /// As [`crate::object::hex_alloc_fields`].
    pub unsafe fn alloc_unzeroed(&mut self, size: u64, drop: Option<DropFn>) -> *mut Header {
        self.place(size, drop, false)
    }

    #[inline(always)]
    unsafe fn place(&mut self, size: u64, drop: Option<DropFn>, zero: bool) -> *mut Header {
        if size > u64::from(u32::MAX) {
            return alloc_heap(size, drop);
        }
        let room = (size as usize + ALIGN - 1) & !(ALIGN - 1);
        let object = if room > LARGE {
            crate::alloc::refuse_past_memory(room);
            let layout = Layout::from_size_align(room, ALIGN).expect("an object's layout");
            let block = alloc(layout);
            if block.is_null() {
                crate::panic::panic_message("out of memory", None);
            }
            self.large.push((block, layout));
            block
        } else {
            if self.next + room > self.end {
                self.grow();
            }
            let at = self.next as *mut u8;
            self.next += room;
            at
        };
        if zero {
            std::ptr::write_bytes(object, 0, size as usize);
        }
        let object = object as *mut Header;
        object.write(Header {
            rc: 1,
            size: size | (self.tag << 32),
            drop,
        });
        self.live += 1;
        crate::stats::count(|c| crate::stats::bump(&c.arena, 1));
        object
    }

    fn grow(&mut self) {
        let chunk = POOL
            .with(|pool| pool.borrow_mut().pop())
            .unwrap_or_else(|| {
                // SAFETY: a layout of non-zero size.
                let chunk = unsafe { alloc(chunk_layout()) };
                if chunk.is_null() {
                    crate::panic::panic_message("out of memory", None);
                }
                chunk
            });
        self.chunks.push(chunk);
        self.next = chunk as usize;
        self.end = chunk as usize + CHUNK;
    }
}

/// Starts a new arena for the running task, inside its current one;
/// `None` outside a task.
///
/// # Safety
///
/// [`leave`] must end it on the same task, before any arena around it.
pub unsafe fn enter() -> Option<*mut Arena> {
    let header = header()?;
    // The numbers come round again after 2^31 arenas: not one that an
    // arena around this one has, whose objects would pass for this
    // arena's (R13).
    let tag = loop {
        let number = NEXT.fetch_add(1, Ordering::Relaxed) % (1 << 31);
        let tag = (ARENA >> 32) | number.max(1);
        let mut around = (*header).arena;
        while !around.is_null() && (*around).tag != tag {
            around = (*around).outer;
        }
        if around.is_null() {
            break tag;
        }
    };
    let arena = Box::into_raw(Box::new(Arena {
        tag,
        next: 0,
        end: 0,
        chunks: Vec::new(),
        large: Vec::new(),
        live: 0,
        outer: (*header).arena,
    }));
    (*header).arena = arena;
    (*header).arena_tag = tag;
    Some(arena)
}

/// Ends `arena`, the running task's innermost one: the task allocates in
/// the one around it again, and the arena is freed, or kept when objects
/// in it are still live (see the module).
///
/// # Safety
///
/// `arena` must be what [`enter`] gave on this task, and the innermost.
pub unsafe fn leave(arena: *mut Arena) {
    if let Some(header) = header() {
        debug_assert_eq!((*header).arena, arena, "the innermost arena");
        let outer = (*arena).outer;
        (*header).arena = outer;
        (*header).arena_tag = if outer.is_null() { 0 } else { (*outer).tag };
    }
    let Arena {
        chunks,
        large,
        live,
        ..
    } = *Box::from_raw(arena);
    if live > 0 {
        // Something still points into it: keep its memory.
        crate::object::count_kept(live as i64);
        std::mem::forget(chunks);
        std::mem::forget(large);
        return;
    }
    for (block, layout) in large {
        dealloc(block, layout);
    }
    POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        for chunk in chunks {
            if pool.len() < POOLED {
                pool.push(chunk);
            } else {
                // SAFETY: a chunk this module allocated.
                unsafe { dealloc(chunk, chunk_layout()) };
            }
        }
    });
}

/// Counts an object of an arena whose count fell to zero, its drop
/// function done.
///
/// # Safety
///
/// `object` must be an object of an arena.
pub unsafe fn released(object: *mut Header) {
    let tag = tag_of(object);
    let mut arena = current().unwrap_or(std::ptr::null_mut());
    while !arena.is_null() {
        if (*arena).tag == tag {
            (*arena).live -= 1;
            // Nothing uses it from here until the arena goes.
            #[cfg(feature = "asan")]
            crate::asan::poison(
                object.cast(),
                crate::object::size_of_object(object) as usize,
            );
            return;
        }
        arena = (*arena).outer;
    }
    // Its arena was kept, as an object in it was still live: nothing to
    // count.
}

/// Which objects a copy takes out.
#[derive(Clone, Copy)]
enum From {
    /// Those in any arena.
    Any,
    /// Those of the arena with this tag.
    Tag(u64),
    /// Those of the task's arenas inside this one: from the innermost up
    /// to it, not included.
    Inside(*mut Arena),
}

impl From {
    unsafe fn holds(self, object: *const Header) -> bool {
        // A short string is in its value, and in no arena (D131).
        if crate::string::is_inline(object) {
            return false;
        }
        let size = (*object).size;
        match self {
            From::Any => size & ARENA != 0,
            From::Tag(tag) => size >> 32 == tag,
            From::Inside(stop) => {
                let mut arena = current().unwrap_or(std::ptr::null_mut());
                while !arena.is_null() && arena != stop {
                    if (*arena).tag == size >> 32 {
                        return true;
                    }
                    arena = (*arena).outer;
                }
                false
            }
        }
    }
}

/// Where the copies go.
#[derive(Clone, Copy)]
enum To {
    Heap,
    Arena(*mut Arena),
}

/// A copy in progress (see the module).
struct Promotion {
    from: From,
    to: To,
    /// Each object copied, with its copy.
    copies: HashMap<usize, *mut Header>,
    /// The copies whose fields still point to the originals'.
    pending: Vec<*mut Header>,
}

thread_local! {
    static PROMOTION: RefCell<Option<Promotion>> = const { RefCell::new(None) };
}

/// A new reference to an object with the value of `object`, whose objects
/// `from` takes out are copied `to` there.
unsafe fn promote(object: *mut Header, from: From, to: To) -> *mut Header {
    if !from.holds(object) {
        hex_inc(object);
        return object;
    }
    PROMOTION.with(|p| {
        *p.borrow_mut() = Some(Promotion {
            from,
            to,
            copies: HashMap::new(),
            pending: Vec::new(),
        })
    });
    let root = hex_promote_field(object);
    // The fields of each copy, one at a time, so that a long list needs no
    // deep recursion.
    while let Some(copy) = PROMOTION.with(|p| p.borrow_mut().as_mut().and_then(|p| p.pending.pop()))
    {
        if let Some(drop) = (*copy).drop {
            drop(copy, PROMOTE);
        }
    }
    PROMOTION.with(|p| *p.borrow_mut() = None);
    root
}

/// What a copy (see [`PROMOTE`]) holds in place of `field`, a field of
/// the original: a new reference to it, or to its copy.
///
/// # Safety
///
/// Only during a copy, with a live `field`.
#[no_mangle]
pub unsafe extern "C" fn hex_promote_field(field: *mut Header) -> *mut Header {
    let (from, to, copied) = PROMOTION.with(|p| {
        let p = p.borrow();
        let p = p.as_ref().expect("a copy in progress");
        (p.from, p.to, p.copies.get(&(field as usize)).copied())
    });
    if !from.holds(field) {
        hex_inc(field);
        return field;
    }
    if let Some(copy) = copied {
        hex_inc(copy);
        return copy;
    }
    let size = size_of_object(field);
    let drop = (*field).drop;
    let copy = match to {
        To::Heap => alloc_heap(size, drop),
        To::Arena(arena) => (*arena).alloc(size, drop),
    };
    std::ptr::copy_nonoverlapping(payload(field), payload(copy), size as usize - HEADER_SIZE);
    crate::stats::count(|c| crate::stats::bump(&c.promoted, 1));
    PROMOTION.with(|p| {
        let mut p = p.borrow_mut();
        let p = p.as_mut().expect("a copy in progress");
        p.copies.insert(field as usize, copy);
        if drop.is_some() {
            p.pending.push(copy);
        }
    });
    copy
}

/// A new reference to an object with the value of `object`, in no arena:
/// itself when it is in none. For what may outlive the task's arenas, as
/// the runtime shares it (D41).
///
/// # Safety
///
/// `object` must be a live object.
pub unsafe fn out_of_arenas(object: *mut Header) -> *mut Header {
    promote(object, From::Any, To::Heap)
}

/// What the box `object` may hold of `value` (T87): a box is changed in
/// place, so a value from an arena inside the box's is copied out into the
/// box's arena, or the heap. Gives a new reference.
///
/// # Safety
///
/// `object` and `value` must be live objects.
#[no_mangle]
pub unsafe extern "C" fn hex_arena_keep(object: *mut Header, value: *mut Header) -> *mut Header {
    let tag = tag_of(object);
    if crate::string::is_inline(value) || (*value).size & ARENA == 0 || tag_of(value) == tag {
        hex_inc(value);
        return value;
    }
    // The box's arena, or the heap.
    let mut home = current().unwrap_or(std::ptr::null_mut());
    while !home.is_null() && (*home).tag != tag {
        home = (*home).outer;
    }
    let to = if home.is_null() {
        To::Heap
    } else {
        To::Arena(home)
    };
    promote(value, From::Inside(home), to)
}

/// What `Arena.scope` holds while its function runs: its arena, which a
/// release before [`hex_arena_leave`], as a panic unwinds, ends.
#[repr(C)]
struct Guard {
    header: Header,
    arena: *mut Arena,
}

unsafe extern "C" fn drop_guard(object: *mut Header, mode: u64) {
    if mode != RELEASE {
        return;
    }
    let arena = (*object.cast::<Guard>()).arena;
    if !arena.is_null() {
        leave(arena);
    }
}

/// `Arena.scope` starting: a new arena for the running task, held by the
/// guard it gives.
#[no_mangle]
pub extern "C" fn hex_arena_enter() -> *mut Header {
    // SAFETY: a guard's size, with its drop function; the arena is left
    // by `hex_arena_leave` or the guard's release, on this task.
    unsafe {
        let guard = alloc_heap(std::mem::size_of::<Guard>() as u64, Some(drop_guard));
        let arena = enter().unwrap_or(std::ptr::null_mut());
        (&raw mut (*guard.cast::<Guard>()).arena).write(arena);
        guard
    }
}

/// `Arena.scope` ending with `result`, which it takes over with the guard:
/// gives `result` copied out of the arena, into the one around it or the
/// heap, and ends the arena.
///
/// # Safety
///
/// `guard` must be what [`hex_arena_enter`] gave on this task, and its
/// arena the innermost; `result` a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_arena_leave(guard: *mut Header, result: *mut Header) -> *mut Header {
    let arena = (*guard.cast::<Guard>()).arena;
    if arena.is_null() {
        hex_dec(guard);
        return result;
    }
    let outer = (*arena).outer;
    let to = if outer.is_null() {
        To::Heap
    } else {
        To::Arena(outer)
    };
    let copy = promote(result, From::Tag((*arena).tag), to);
    hex_dec(result);
    (*guard.cast::<Guard>()).arena = std::ptr::null_mut();
    leave(arena);
    hex_dec(guard);
    copy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_is_unique, live_objects, test_lock};
    use crate::sched::run;
    use crate::string::bytes;

    fn text(s: &str) -> *mut Header {
        // An object, however short the text (D131).
        crate::string::string_object(s.as_bytes())
    }

    #[test]
    fn objects_go_in_the_arena_and_copies_leave_it() {
        let _lock = test_lock();
        let live = live_objects();
        run(1, || unsafe {
            let old = text("old");
            let arena = enter().expect("on a task");
            let young = text("young");
            assert!((*young).size & ARENA != 0);
            assert!(hex_is_unique(young));
            // An older object is not unique in the arena, so a change
            // copies it into the arena.
            assert!(!hex_is_unique(old));
            let list = crate::array::of_objects(&[young, old]);
            hex_inc(young);
            let pair = crate::array::of_objects(&[list, young]);
            // Out of the arenas: a deep copy, the string held twice copied
            // once, the older one shared.
            let out = out_of_arenas(pair);
            assert_eq!((*out).size & ARENA, 0);
            let copied_list = crate::array::object_at(out, 0);
            let copied_young = crate::array::object_at(out, 1);
            assert_eq!((*copied_list).size & ARENA, 0);
            assert_eq!(crate::array::object_at(copied_list, 0), copied_young);
            assert_eq!(crate::array::object_at(copied_list, 1), old);
            assert_eq!(bytes(&copied_young), b"young");
            hex_dec(pair);
            assert_eq!((*arena).live, 0);
            leave(arena);
            assert!(hex_is_unique(out));
            hex_dec(out);
        })
        .unwrap();
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn an_arena_left_with_live_objects_is_kept_as_a_leak() {
        static KEPT: AtomicU64 = AtomicU64::new(0);
        let _lock = test_lock();
        let live = live_objects();
        run(1, || unsafe {
            let arena = enter().expect("on a task");
            let stray = text("stray");
            leave(arena);
            // Still readable: the arena kept its memory.
            assert_eq!(bytes(&stray), b"stray");
            KEPT.store(stray as u64, Ordering::Relaxed);
        })
        .unwrap();
        assert_eq!(live_objects(), live + 1);
        // SAFETY: the stray object, whose arena is gone: releasing it
        // counts nothing, and the test takes its leak back.
        unsafe { hex_dec(KEPT.load(Ordering::Relaxed) as *mut Header) };
        crate::object::count_kept(-1);
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_tag_that_comes_round_is_not_one_of_an_arena_around() {
        // R13: after 2^31 arenas the numbers repeat. An inner arena does
        // not get the tag of one around it.
        let _lock = test_lock();
        run(1, || unsafe {
            let outer = enter().expect("on a task");
            let number = (*outer).tag & ((1 << 31) - 1);
            // The next number, modulo 2^31, is the outer arena's again.
            NEXT.store((1 << 31) + number, Ordering::Relaxed);
            let inner = enter().expect("on a task");
            assert_ne!((*inner).tag, (*outer).tag);
            let innermost = enter().expect("on a task");
            assert_ne!((*innermost).tag, (*inner).tag);
            assert_ne!((*innermost).tag, (*outer).tag);
            leave(innermost);
            leave(inner);
            leave(outer);
        })
        .unwrap();
    }
}
