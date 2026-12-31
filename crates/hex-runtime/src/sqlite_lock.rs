//! The locks SQLite uses inside `Sqlite` (D401).
//!
//! Every read of a WAL database takes the lock of its shared memory twice,
//! for a few instructions each time, and all connections of a program
//! share that lock. SQLite's own locks are plain pthread mutexes, and on
//! Linux a thread that finds one taken sleeps in the kernel at once: with
//! as many tasks as cores, most of the time went to falling asleep and
//! waking up. These are the same mutexes, but a thread looks again for a
//! few microseconds before it sleeps, as Rust's and Go's locks do.
//!
//! They go in through `sqlite3_config(SQLITE_CONFIG_MUTEX)`, which works
//! only before SQLite is first used. If other code of the program used it
//! before, SQLite keeps the locks it has. On Windows it always does: its
//! locks there are not pthread mutexes.

use std::cell::UnsafeCell;
use std::ffi::c_int;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Once;

use rusqlite::ffi::{self, sqlite3_mutex};

/// How many times a thread looks again before it sleeps, waiting twice as
/// long each time up to [`LONGEST`] pauses.
const LOOKS: u32 = 10;
const LONGEST: u32 = 64;

/// [`LOOKS`], or 0 on a machine with one core, where whoever holds the lock
/// cannot run while this thread waits.
static ROUNDS: AtomicU32 = AtomicU32::new(0);

/// On cache lines of its own, as SQLite's are.
#[repr(align(128))]
struct Lock(UnsafeCell<libc::pthread_mutex_t>);

// SAFETY: a pthread mutex is made to be used from many threads.
unsafe impl Sync for Lock {}

/// The locks SQLite asks for by number, from 2 (`SQLITE_MUTEX_STATIC_MAIN`).
const STATICS: usize = (ffi::SQLITE_MUTEX_STATIC_VFS3 - 1) as usize;
static STATIC: [Lock; STATICS] =
    [const { Lock(UnsafeCell::new(libc::PTHREAD_MUTEX_INITIALIZER)) }; STATICS];

/// Gives SQLite these locks; call it before anything else of SQLite.
pub(crate) fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        ROUNDS.store(if cores > 1 { LOOKS } else { 0 }, Ordering::Relaxed);
        let methods = ffi::sqlite3_mutex_methods {
            xMutexInit: Some(nothing),
            xMutexEnd: Some(nothing),
            xMutexAlloc: Some(alloc),
            xMutexFree: Some(free),
            xMutexEnter: Some(enter),
            xMutexTry: Some(try_enter),
            xMutexLeave: Some(leave),
            // Only for SQLite's own assertions, which are not compiled in.
            xMutexHeld: None,
            xMutexNotheld: None,
        };
        // SAFETY: SQLite copies the struct. If it is in use already it
        // answers SQLITE_MISUSE and changes nothing.
        unsafe { ffi::sqlite3_config(ffi::SQLITE_CONFIG_MUTEX, &methods) };
    });
}

/// Has SQLite open and close its files where the runtime sees it
/// ([`crate::held`]); call it before a database is opened. Not in
/// [`install`]: this makes SQLite ready, after which a crate can no longer
/// set it up with `sqlite3_config`.
pub(crate) fn watch_files() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        use crate::held::unix::{close_theirs, open, watch};
        type Any = unsafe extern "C" fn();
        type Open = unsafe extern "C" fn(*const std::ffi::c_char, c_int, c_int) -> c_int;
        type Close = unsafe extern "C" fn(c_int) -> c_int;
        // SAFETY: SQLite's file system for Unix, which stays, takes other
        // functions in place of the system's by name, and calls each as what
        // it is: these have the types of its own. No file is open yet.
        unsafe {
            let system = ffi::sqlite3_vfs_find(c"unix".as_ptr());
            let set = system.as_ref().and_then(|system| system.xSetSystemCall);
            if let Some(set) = set {
                watch();
                let open = std::mem::transmute::<Open, Any>(open);
                set(system, c"open".as_ptr(), Some(open));
                let close = std::mem::transmute::<Close, Any>(close_theirs);
                set(system, c"close".as_ptr(), Some(close));
            }
        }
    });
}

unsafe extern "C" fn nothing() -> c_int {
    ffi::SQLITE_OK
}

unsafe extern "C" fn alloc(kind: c_int) -> *mut sqlite3_mutex {
    if kind != ffi::SQLITE_MUTEX_FAST && kind != ffi::SQLITE_MUTEX_RECURSIVE {
        let lock = usize::try_from(kind - 2).ok().and_then(|i| STATIC.get(i));
        return lock.map_or(std::ptr::null_mut(), |lock| lock.0.get().cast());
    }
    let lock = Box::new(Lock(UnsafeCell::new(libc::PTHREAD_MUTEX_INITIALIZER)));
    if kind == ffi::SQLITE_MUTEX_RECURSIVE {
        // SAFETY: `attr` is initialized before it is used, and the mutex
        // is not in use yet.
        unsafe {
            let mut attr = std::mem::MaybeUninit::uninit();
            libc::pthread_mutexattr_init(attr.as_mut_ptr());
            libc::pthread_mutexattr_settype(attr.as_mut_ptr(), libc::PTHREAD_MUTEX_RECURSIVE);
            libc::pthread_mutex_init(lock.0.get(), attr.as_ptr());
            libc::pthread_mutexattr_destroy(attr.as_mut_ptr());
        }
    }
    Box::into_raw(lock).cast()
}

/// SQLite frees only the locks that are not static.
unsafe extern "C" fn free(lock: *mut sqlite3_mutex) {
    // SAFETY: a lock from `alloc`, which nobody holds or uses any more.
    unsafe {
        libc::pthread_mutex_destroy(lock.cast());
        drop(Box::from_raw(lock.cast::<Lock>()));
    }
}

unsafe extern "C" fn enter(lock: *mut sqlite3_mutex) {
    let lock: *mut libc::pthread_mutex_t = lock.cast();
    // SAFETY: a lock from `alloc`, which lives until `free`.
    unsafe {
        if libc::pthread_mutex_trylock(lock) == 0 {
            return;
        }
        let mut pauses = 1;
        for _ in 0..ROUNDS.load(Ordering::Relaxed) {
            for _ in 0..pauses {
                std::hint::spin_loop();
            }
            if libc::pthread_mutex_trylock(lock) == 0 {
                return;
            }
            pauses = (pauses * 2).min(LONGEST);
        }
        libc::pthread_mutex_lock(lock);
    }
}

unsafe extern "C" fn try_enter(lock: *mut sqlite3_mutex) -> c_int {
    // SAFETY: as in `enter`.
    match unsafe { libc::pthread_mutex_trylock(lock.cast()) } {
        0 => ffi::SQLITE_OK,
        _ => ffi::SQLITE_BUSY,
    }
}

unsafe extern "C" fn leave(lock: *mut sqlite3_mutex) {
    // SAFETY: as in `enter`; this thread holds the lock.
    unsafe { libc::pthread_mutex_unlock(lock.cast()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_uses_these_locks() {
        install();
        // SAFETY: SQLite gives a lock of the kind asked for, here one of
        // the static ones; `install` ran before SQLite was first used.
        let lock = unsafe { ffi::sqlite3_mutex_alloc(ffi::SQLITE_MUTEX_STATIC_APP1) };
        let ours = STATIC[(ffi::SQLITE_MUTEX_STATIC_APP1 - 2) as usize].0.get();
        assert_eq!(lock.cast(), ours);
    }

    #[test]
    fn a_lock_lets_one_thread_in() {
        struct Counter(*mut sqlite3_mutex, UnsafeCell<u64>);
        // SAFETY: the count is only touched with the lock held.
        unsafe impl Sync for Counter {}
        for kind in [ffi::SQLITE_MUTEX_FAST, ffi::SQLITE_MUTEX_RECURSIVE] {
            let counter = Counter(unsafe { alloc(kind) }, UnsafeCell::new(0));
            std::thread::scope(|s| {
                for _ in 0..4 {
                    let counter = &counter;
                    s.spawn(move || {
                        for _ in 0..10_000 {
                            // SAFETY: entered and left once each.
                            unsafe {
                                enter(counter.0);
                                *counter.1.get() += 1;
                                leave(counter.0);
                            }
                        }
                    });
                }
            });
            assert_eq!(unsafe { *counter.1.get() }, 40_000);
            unsafe { free(counter.0) };
        }
    }

    #[test]
    fn a_recursive_lock_is_entered_again_by_its_thread_only() {
        // SAFETY: each lock is left as often as it is entered, then freed.
        unsafe {
            let lock = alloc(ffi::SQLITE_MUTEX_RECURSIVE);
            enter(lock);
            enter(lock);
            let at = lock as usize;
            let other = std::thread::spawn(move || try_enter(at as *mut sqlite3_mutex));
            assert_eq!(other.join().unwrap(), ffi::SQLITE_BUSY);
            leave(lock);
            leave(lock);
            free(lock);
            assert!(alloc(ffi::SQLITE_MUTEX_STATIC_VFS3 + 1).is_null());
        }
    }
}
