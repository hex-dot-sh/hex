//! The files that SQLite has in memory, for the handler of faults (D505).
//!
//! Connections with a log share the file `-shm` by mapping it, and with
//! `pragma mmap_size` SQLite reads the database so. When another program cuts
//! such a file, or its disk goes away, the system stops whoever reads there
//! with SIGBUS. That is no bug of the program: it ends with a message.

use std::collections::BTreeMap;
use std::ffi::{c_int, c_void};
use std::sync::{Mutex, MutexGuard};

/// Where each starts and ends. None lies over another one.
static MAPS: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

fn maps() -> MutexGuard<'static, BTreeMap<usize, usize>> {
    MAPS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether `address` is in such a file. For the handler of a fault: the thread
/// was in SQLite, and so not in a function here; another one has the lock for
/// a moment only.
#[cfg(all(not(feature = "asan"), not(feature = "loom")))]
pub(crate) fn has(address: usize) -> bool {
    for _ in 0..1_000_000 {
        if let Ok(maps) = MAPS.try_lock() {
            let before = maps.range(..=address).next_back();
            return before.is_some_and(|(_, end)| address < *end);
        }
        std::hint::spin_loop();
    }
    false
}

/// Takes what is from `from` to `to` out of `maps`.
fn without(maps: &mut BTreeMap<usize, usize>, from: usize, to: usize) {
    while let Some((&start, &end)) = maps.range(..to).next_back() {
        if end <= from {
            return;
        }
        maps.remove(&start);
        if end > to {
            maps.insert(to, end);
        }
        if start < from {
            maps.insert(start, from);
        }
    }
}

/// `mmap` for SQLite.
pub(crate) unsafe extern "C" fn mmap(
    at: *mut c_void,
    size: usize,
    may: c_int,
    flags: c_int,
    file: c_int,
    from: libc::off_t,
) -> *mut c_void {
    // SAFETY: SQLite's own arguments, as `mmap` takes them.
    let at = unsafe { libc::mmap(at, size, may, flags, file, from) };
    if at != libc::MAP_FAILED && size > 0 {
        let mut maps = maps();
        without(&mut maps, at.addr(), at.addr() + size);
        maps.insert(at.addr(), at.addr() + size);
    }
    at
}

/// `munmap` for SQLite.
pub(crate) unsafe extern "C" fn munmap(at: *mut c_void, size: usize) -> c_int {
    // Before the system gives the place to somebody else.
    without(&mut maps(), at.addr(), at.addr() + size);
    // SAFETY: SQLite's own arguments, as `munmap` takes them.
    unsafe { libc::munmap(at, size) }
}

/// `mremap` for SQLite.
#[cfg(target_os = "linux")]
pub(crate) unsafe extern "C" fn mremap(
    at: *mut c_void,
    size: usize,
    new: usize,
    flags: c_int,
) -> *mut c_void {
    let mut maps = maps();
    // SAFETY: SQLite's own arguments, as `mremap` takes them.
    let to = unsafe { libc::mremap(at, size, new, flags) };
    if to != libc::MAP_FAILED {
        without(&mut maps, at.addr(), at.addr() + size);
        without(&mut maps, to.addr(), to.addr() + new);
        maps.insert(to.addr(), to.addr() + new);
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_a_file_may_leave_the_memory() {
        let mut maps = BTreeMap::from([(10, 20), (20, 30), (40, 50)]);
        let has = |maps: &BTreeMap<usize, usize>| -> Vec<(usize, usize)> {
            maps.iter().map(|(from, to)| (*from, *to)).collect()
        };
        without(&mut maps, 30, 40);
        assert_eq!(has(&maps), [(10, 20), (20, 30), (40, 50)]);
        without(&mut maps, 15, 25);
        assert_eq!(has(&maps), [(10, 15), (25, 30), (40, 50)]);
        without(&mut maps, 42, 44);
        assert_eq!(has(&maps), [(10, 15), (25, 30), (40, 42), (44, 50)]);
        without(&mut maps, 0, 60);
        assert_eq!(has(&maps), []);
    }
}
