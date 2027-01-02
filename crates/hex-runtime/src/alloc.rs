//! The memory of heap objects and array buffers (T90, D67): mimalloc
//! (overview, Toolchain: "an allocator such as mimalloc"), linked into the
//! runtime. On binary trees it halves the cycles of the system's
//! allocator. The runtime's own Rust values use it through [`Mimalloc`].

#[cfg(not(feature = "asan"))]
use libmimalloc_sys::{
    mi_free, mi_malloc, mi_malloc_aligned, mi_realloc_aligned, mi_zalloc, mi_zalloc_aligned,
};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

// Still a dependency, only not called.
#[cfg(feature = "asan")]
use libmimalloc_sys as _;
#[cfg(feature = "asan")]
use system::{
    mi_free, mi_malloc, mi_malloc_aligned, mi_realloc_aligned, mi_zalloc, mi_zalloc_aligned,
};

/// The C library's allocator under mimalloc's names, for a build with
/// AddressSanitizer (D421), which watches that one: a block has poisoned
/// bytes on both sides, and is not used again for a while once freed.
#[cfg(feature = "asan")]
mod system {
    use std::ffi::c_void;

    /// What `malloc` aligns to, on the 64-bit machines Hex runs on.
    const MALLOC_ALIGN: usize = 16;

    pub unsafe extern "C" fn mi_malloc(size: usize) -> *mut c_void {
        libc::malloc(size)
    }

    pub unsafe extern "C" fn mi_zalloc(size: usize) -> *mut c_void {
        libc::calloc(1, size)
    }

    pub unsafe extern "C" fn mi_free(memory: *mut c_void) {
        libc::free(memory)
    }

    pub unsafe extern "C" fn mi_malloc_aligned(size: usize, align: usize) -> *mut c_void {
        if align <= MALLOC_ALIGN {
            return libc::malloc(size);
        }
        let mut memory = std::ptr::null_mut();
        match libc::posix_memalign(&mut memory, align, size) {
            0 => memory,
            _ => std::ptr::null_mut(),
        }
    }

    pub unsafe extern "C" fn mi_zalloc_aligned(size: usize, align: usize) -> *mut c_void {
        if align <= MALLOC_ALIGN {
            return libc::calloc(1, size);
        }
        let memory = mi_malloc_aligned(size, align);
        if !memory.is_null() {
            memory.cast::<u8>().write_bytes(0, size);
        }
        memory
    }

    pub unsafe extern "C" fn mi_realloc_aligned(
        memory: *mut c_void,
        size: usize,
        align: usize,
    ) -> *mut c_void {
        let moved = libc::realloc(memory, size);
        if moved.is_null() || moved as usize & (align - 1) == 0 {
            return moved;
        }
        // Moved to where it is not aligned: once more, to where it is.
        let aligned = mi_malloc_aligned(size, align);
        if !aligned.is_null() {
            std::ptr::copy_nonoverlapping(moved.cast::<u8>(), aligned.cast(), size);
        }
        libc::free(moved);
        aligned
    }
}

/// The alignment of an array's buffer, enough for any element.
pub const BUFFER_ALIGN: usize = 16;

/// `size` zeroed bytes for an object, aligned for any value (mimalloc
/// aligns to 16); panics with `out of memory` when there are none.
///
/// # Safety
///
/// `size` must not be zero.
#[inline(always)]
pub unsafe fn object(size: usize) -> *mut u8 {
    crate::prof::allocated(size);
    let memory = mi_zalloc(size) as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// [`object`] without zeroing the bytes (T452): for an object whose every
/// byte past its header the caller writes before anything reads it, as
/// compiled code writes a constructor's tag and fields and the runtime a
/// string's length and text. Zeroing was about a tenth of the
/// instructions of making a record.
///
/// # Safety
///
/// `size` must not be zero, and the caller must write the bytes it reads.
#[inline(always)]
pub unsafe fn object_unzeroed(size: usize) -> *mut u8 {
    crate::prof::allocated(size);
    let memory = mi_malloc(size) as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// Below this many bytes an allocation is not compared with the
/// machine's memory: one comparison with a constant on the common path.
const LARGE: usize = 1 << 30;

/// Panics with `out of memory` for one allocation of more bytes than the
/// machine has (B6, D332). mimalloc asks the system for a huge block with
/// `MAP_NORESERVE` where it overcommits (Linux by default, macOS), so a
/// block of 100 TB is given, pages come one by one as they are written,
/// and `String.repeat`, `padStart` or `Array.make` wrote until the system
/// killed the process instead of failing as D214 says.
///
/// Called where a size can come from a program's own number: [`buffer`]
/// (arrays, `bytes`), a string the runtime sizes before writing it
/// (`string::new_uninit`) and an arena's large block. Not in [`object`],
/// whose sizes are the compiler's own, so that path keeps its
/// instructions.
#[inline(always)]
pub fn refuse_past_memory(size: usize) {
    if size > LARGE && size > memory() {
        crate::panic::panic_message("out of memory", None);
    }
}

/// The bytes of physical memory, read once; unknown is no limit.
#[cold]
#[inline(never)]
fn memory() -> usize {
    static MEMORY: AtomicUsize = AtomicUsize::new(0);
    let known = MEMORY.load(Ordering::Relaxed);
    if known != 0 {
        return known;
    }
    #[cfg(windows)]
    let total = crate::windows::memory().unwrap_or(usize::MAX);
    #[cfg(unix)]
    let total = physical();
    MEMORY.store(total, Ordering::Relaxed);
    total
}

#[cfg(unix)]
fn physical() -> usize {
    // SAFETY: `sysconf` only reads.
    let (pages, page) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    match (usize::try_from(pages), usize::try_from(page)) {
        (Ok(pages), Ok(page)) if pages > 0 && page > 0 => pages.saturating_mul(page),
        _ => usize::MAX,
    }
}

/// A slab of `size` bytes at a multiple of `size`, for
/// [`crate::pool`]; it may hold anything.
pub fn slab(size: usize) -> *mut u8 {
    // SAFETY: a size that is a power of two, and not zero.
    let memory = unsafe { mi_malloc_aligned(size, size) } as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// An object of `size` bytes, a block of its own, as [`crate::pool`] gives
/// them in builds that watch each one.
#[cfg(any(feature = "asan", feature = "loom"))]
pub unsafe fn piece(size: usize) -> *mut u8 {
    let memory = mi_malloc(size) as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// Gives back what [`slab`] gave.
///
/// # Safety
///
/// `memory` must come from [`slab`], and not be used again.
pub unsafe fn free_slab(memory: *mut u8) {
    mi_free(memory.cast());
}

/// Gives back what [`object`] gave.
///
/// # Safety
///
/// `memory` must come from [`object`], and not be used again.
#[inline(always)]
pub unsafe fn free_object(memory: *mut u8) {
    // A model keeps it, for a use by mistake to find.
    #[cfg(feature = "loom")]
    return crate::sync::bury(Box::new(Kept(memory)));
    #[cfg(not(feature = "loom"))]
    mi_free(memory.cast());
}

/// The memory of an object that a model keeps for a while.
#[cfg(feature = "loom")]
struct Kept(*mut u8);

#[cfg(feature = "loom")]
impl Drop for Kept {
    fn drop(&mut self) {
        // SAFETY: what `free_object` was given; the model is over.
        unsafe { mi_free(self.0.cast()) };
    }
}

/// `size` zeroed bytes for an array's elements; null for none.
///
/// # Safety
///
/// None beyond the use of what it gives.
pub unsafe fn buffer(size: usize) -> *mut u8 {
    some_buffer(size, mi_zalloc_aligned)
}

/// [`buffer`] without zeroing the bytes: for elements that are written
/// before the array's length takes them in.
///
/// # Safety
///
/// What it gives holds nothing that may be read.
pub unsafe fn raw_buffer(size: usize) -> *mut u8 {
    some_buffer(size, mi_malloc_aligned)
}

unsafe fn some_buffer(
    size: usize,
    allocate: unsafe extern "C" fn(usize, usize) -> *mut std::ffi::c_void,
) -> *mut u8 {
    if size == 0 {
        return std::ptr::null_mut();
    }
    refuse_past_memory(size);
    crate::prof::allocated(size);
    let memory = allocate(size, BUFFER_ALIGN) as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// Gives back what [`buffer`] gave.
///
/// # Safety
///
/// `memory` must come from [`buffer`], not null, and not be used again.
pub unsafe fn free_buffer(memory: *mut u8) {
    mi_free(memory.cast());
}

/// Gives back what other threads freed of this thread's memory: mimalloc
/// looks for it only when the thread allocates in the same size again, so a
/// server kept many times what was ever in use, for as long as it then did
/// other work (D487). The system gets it a second later.
#[cfg(not(any(feature = "asan", feature = "loom")))]
pub fn collect() {
    // Of mimalloc, which its crate names only with a feature that brings
    // another crate.
    extern "C" {
        fn mi_collect(force: bool);
    }
    // SAFETY: it only looks for memory that is free.
    unsafe { mi_collect(false) };
}

/// mimalloc as the allocator of Rust code: of the runtime in a program
/// (T459, D365), set by the package in `archive/`, and of `hex` itself
/// (D402).
pub struct Mimalloc;

// SAFETY: mimalloc gives memory of the size and alignment asked for, or
// null, and frees what it gave.
unsafe impl GlobalAlloc for Mimalloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: a size and a power-of-two alignment from `Layout`.
        unsafe { mi_malloc_aligned(layout.size(), layout.align()).cast() }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as in `alloc`.
        unsafe { mi_zalloc_aligned(layout.size(), layout.align()).cast() }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        // SAFETY: `ptr` came from this allocator.
        unsafe { mi_free(ptr.cast()) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr` came from this allocator with `layout`'s alignment.
        unsafe { mi_realloc_aligned(ptr.cast(), new_size, layout.align()).cast() }
    }
}

#[cfg(all(test, target_os = "macos", not(feature = "asan")))]
mod given_back {
    use super::*;
    use std::time::{Duration, Instant};

    const NAME: &str = "alloc::given_back::what_other_threads_free_goes_back_once_a_worker_rests";

    /// The memory of this program, as the system counts it.
    fn footprint() -> u64 {
        // SAFETY: a plain C struct of numbers, for which all zeros is a value.
        let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
        // SAFETY: it writes the version of the struct asked for to `info`.
        let failed = unsafe {
            let into = (&raw mut info).cast();
            libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V2, into)
        };
        assert_eq!(failed, 0);
        info.ri_phys_footprint
    }

    #[test]
    fn what_other_threads_free_goes_back_once_a_worker_rests() {
        // Attack round 31 (D487): a server kept it until the same worker
        // allocated in the same size again.
        // The memory of the process is measured: alone in one of its own, as
        // the tests beside it take and give back some too.
        const ALONE: &str = "HEX_TEST_ALONE";
        if std::env::var_os(ALONE).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture"])
                .env(ALONE, "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&output.stdout);
            assert!(said.contains("1 passed"), "{said}{output:?}");
            return;
        }
        const MB: u64 = 1 << 20;
        struct Buffers(Vec<*mut u8>);
        // SAFETY: nothing else has them.
        unsafe impl Send for Buffers {}
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            // Eighty megabytes, in pieces of many sizes.
            let sizes = (0..400).map(|i| 8_000 + i * 1_000);
            let made = sizes.map(|size| {
                // SAFETY: freed below, once.
                let buffer = unsafe { buffer(size) };
                // SAFETY: of `size` bytes, which are written for the system
                // to count them.
                unsafe { buffer.write_bytes(1, size) };
                buffer
            });
            let made = Buffers(made.collect());
            let most = footprint();
            let freed = std::thread::spawn(move || {
                let Buffers(made) = { made };
                // SAFETY: of `buffer`, and used by nothing any more.
                made.into_iter().for_each(|at| unsafe { free_buffer(at) });
            });
            freed.join().unwrap();
            let until = Instant::now() + Duration::from_secs(20);
            while footprint() + 60 * MB > most {
                assert!(
                    Instant::now() < until,
                    "{} of {} MB are left",
                    footprint() / MB,
                    most / MB
                );
                crate::reactor::sleep(Duration::from_millis(100));
            }
        })
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machines_memory_is_known_and_below_it_is_allowed() {
        // D332: the limit is the physical memory, read once; a large but
        // ordinary size passes.
        let total = memory();
        assert!(total > LARGE, "{total}");
        assert_eq!(memory(), total);
        refuse_past_memory(LARGE + 1);
        refuse_past_memory(16);
    }
}
