//! What stands beside a SQLite database is found by name, and may be that of
//! another database (D500).
//!
//! SQLite looks for the journal and the log of a database by the name with
//! which that was opened. When the file, or a folder above it, got another
//! name since, these are the names of files of the database that took its
//! place. SQLite played the journal of that one back into the file it has
//! open, deleted it, and left its own behind: rows were lost in both.
//!
//! So the runtime stands between SQLite and the files of Unix. A connection
//! whose file has moved looks for no journal and opens neither that nor a
//! log: it is an error, `SQLITE_READONLY_DBMOVED`, which SQLite itself gives
//! for some of it. It goes on in what it has open, and SQLite's calls that
//! close and delete files ([`crate::held`]) take away only what it had open.
//!
//! This holds for each database of a connection, with those that are
//! attached, and for the connections of native crates.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Once, OnceLock};

use rusqlite::ffi::{self, sqlite3_file, sqlite3_filename, sqlite3_io_methods, sqlite3_vfs};

use crate::held::unix::{self as held, What};
use crate::mapped;

type Open = unsafe extern "C" fn(
    *mut sqlite3_vfs,
    sqlite3_filename,
    *mut sqlite3_file,
    c_int,
    *mut c_int,
) -> c_int;
type Delete = unsafe extern "C" fn(*mut sqlite3_vfs, *const c_char, c_int) -> c_int;
type Access = unsafe extern "C" fn(*mut sqlite3_vfs, *const c_char, c_int, *mut c_int) -> c_int;

/// SQLite's own functions.
struct Theirs {
    open: Open,
    delete: Delete,
    access: Access,
}

static THEIRS: OnceLock<Theirs> = OnceLock::new();

type Size = unsafe extern "C" fn(*mut sqlite3_file, *mut i64) -> c_int;

/// The function that says how large a file is, which all of [`SYSTEMS`] have.
static SIZE: OnceLock<Size> = OnceLock::new();

/// The names that SQLite gives its ways to lock a file on Unix. All open,
/// delete and look for files with the same functions.
const SYSTEMS: [&CStr; 6] = [
    c"unix",
    c"unix-excl",
    c"unix-none",
    c"unix-posix",
    c"unix-flock",
    c"unix-nfs",
];

/// Those that are taken away, so that `?vfs=unix-dotfile` is an error. Two
/// lock by the name of the database, which is that of another one when its
/// folder was replaced: the lock of that one was taken off. SQLite crashes
/// with the third when it is asked for by this name. What it does is there by
/// `pragma lock_proxy_file` of macOS too, which [`control`] refuses.
const TAKEN_AWAY: [&CStr; 3] = [c"unix-dotfile", c"unix-afp", c"unix-proxy"];

/// Has SQLite open, close and delete its files where the runtime sees it;
/// call it before a database is opened. Not in
/// [`crate::sqlite_lock::install`]: this makes SQLite ready, after which a
/// crate can no longer set it up with `sqlite3_config`.
pub(crate) fn watch() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: SQLite's file system for Unix, which stays. It takes other
        // functions in place of the system's by name, and calls each as what
        // it is: these have the types of its own. Its own functions are
        // replaced whole, one pointer each, by some that do the same for a
        // file that they have not seen opened. Those that are taken out of
        // its list no database uses yet.
        unsafe {
            let system = ffi::sqlite3_vfs_find(SYSTEMS[0].as_ptr());
            let Some(theirs) = system.as_ref() else {
                return;
            };
            type Any = unsafe extern "C" fn();
            if let Some(set) = theirs.xSetSystemCall {
                held::watch();
                type Opens = unsafe extern "C" fn(*const c_char, c_int, c_int) -> c_int;
                let open = std::mem::transmute::<Opens, Any>(held::open);
                set(system, c"open".as_ptr(), Some(open));
                type Closes = unsafe extern "C" fn(c_int) -> c_int;
                let close = std::mem::transmute::<Closes, Any>(held::close_theirs);
                set(system, c"close".as_ptr(), Some(close));
                type Unlinks = unsafe extern "C" fn(*const c_char) -> c_int;
                let unlink = std::mem::transmute::<Unlinks, Any>(held::unlink);
                set(system, c"unlink".as_ptr(), Some(unlink));
                type Looks = unsafe extern "C" fn(c_int, *mut libc::stat) -> c_int;
                let look = std::mem::transmute::<Looks, Any>(held::fstat);
                set(system, c"fstat".as_ptr(), Some(look));
                type Maps = unsafe extern "C" fn(
                    *mut c_void,
                    usize,
                    c_int,
                    c_int,
                    c_int,
                    libc::off_t,
                ) -> *mut c_void;
                let map = std::mem::transmute::<Maps, Any>(mapped::mmap);
                set(system, c"mmap".as_ptr(), Some(map));
                type Unmaps = unsafe extern "C" fn(*mut c_void, usize) -> c_int;
                let unmap = std::mem::transmute::<Unmaps, Any>(mapped::munmap);
                set(system, c"munmap".as_ptr(), Some(unmap));
                #[cfg(target_os = "linux")]
                {
                    type Remaps =
                        unsafe extern "C" fn(*mut c_void, usize, usize, c_int) -> *mut c_void;
                    let remap = std::mem::transmute::<Remaps, Any>(mapped::mremap);
                    set(system, c"mremap".as_ptr(), Some(remap));
                }
                #[cfg(target_vendor = "apple")]
                {
                    type Finds = unsafe extern "C" fn(*const c_char, *mut libc::stat) -> c_int;
                    let find = std::mem::transmute::<Finds, Any>(held::stat);
                    set(system, c"stat".as_ptr(), Some(find));
                }
            }
            let (Some(open), Some(delete), Some(access)) =
                (theirs.xOpen, theirs.xDelete, theirs.xAccess)
            else {
                return;
            };
            let first = THEIRS.set(Theirs {
                open,
                delete,
                access,
            });
            debug_assert!(first.is_ok(), "set once");
            for name in TAKEN_AWAY {
                let system = ffi::sqlite3_vfs_find(name.as_ptr());
                if !system.is_null() {
                    ffi::sqlite3_vfs_unregister(system);
                }
            }
            for name in SYSTEMS {
                let system = ffi::sqlite3_vfs_find(name.as_ptr());
                if !system.is_null() {
                    (&raw mut (*system).xOpen).write_volatile(Some(open_beside));
                    (&raw mut (*system).xDelete).write_volatile(Some(delete_beside));
                    (&raw mut (*system).xAccess).write_volatile(Some(look_beside));
                }
            }
        }
    });
}

/// The file of a database that a connection has open.
struct Main {
    /// SQLite's functions for it.
    theirs: &'static sqlite3_io_methods,
    at: Place,
    /// Whether it has the memory that connections with a log share.
    shares: bool,
    /// Where its names are in `All::beside`.
    beside: Vec<usize>,
}

/// Where a database is.
#[derive(Clone)]
struct Place {
    /// Its name as SQLite opened it.
    name: Arc<CStr>,
    /// The file that it opened, or that it had open already.
    file: Option<held::Mark>,
}

impl Place {
    /// Whether the file has another name now, or none.
    ///
    /// Not as SQLite says it, which looks only at the number of a file and not
    /// on which disk it is, and says no for `unix-none` and `unix-flock`.
    fn has_moved(&self) -> bool {
        self.file.is_some_and(|file| !file.has(&self.name))
    }
}

struct Beside {
    /// The databases, as in `All::files`: one, but for a file system of a
    /// crate that opens a file twice by one name.
    of: Vec<c_int>,
    /// Whether it is that of the log.
    log: bool,
}

/// What the names of the journal and of the log have after that of the
/// database.
const ENDS: [(&[u8], bool); 2] = [(b"-journal", false), (b"-wal", true)];

#[derive(Default)]
struct All {
    /// The open databases, by the descriptor ([`descriptor`]).
    files: HashMap<c_int, Main>,
    /// The names of their journals and of their logs, by where SQLite has
    /// them: it has both as long as it has the file open, and gives these very
    /// texts to the functions here.
    beside: HashMap<usize, Beside>,
    /// SQLite's own functions for a database, each time with what that gets
    /// here: the same, but for four of them.
    tables: Vec<(&'static sqlite3_io_methods, &'static sqlite3_io_methods)>,
}

static ALL: LazyLock<Mutex<All>> = LazyLock::new(Mutex::default);

fn all() -> MutexGuard<'static, All> {
    ALL.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a connection gets that asks for a file beside a database that is not
/// where it was.
const MOVED: c_int = ffi::SQLITE_READONLY_DBMOVED;

/// Which file it is that SQLite has open as `file`: the number of its
/// descriptor, which only this one has.
///
/// Not by its address: a file system of a crate may move what SQLite has of an
/// open file to another place, as SQLite's own extension `appendvfs` does
/// (D503).
fn descriptor(file: *mut sqlite3_file) -> Option<c_int> {
    let size = *SIZE.get()?;
    let mut bytes = 0;
    // SAFETY: a file that one of `SYSTEMS` opened, and its own function, which
    // asks the system with the descriptor and writes one number.
    held::looked_at(|| unsafe { size(file, &mut bytes) })
}

/// The open database whose journal or log has `name`: one that is where it was,
/// if there are two. `changes` says whether the file is deleted or written.
/// Whether the database is there is seen when the file is opened or deleted,
/// in the same folder (D505).
///
/// Where SQLite has the name tells of which one. A file system of a crate may
/// have names of its own for the same files; only if `changes` they are known
/// by their text. SQLite reads such a name without one too: of the journals
/// that a transaction over several databases left, when it opens one of them
/// (D503).
fn whose(name: *const c_char, changes: bool) -> Option<Place> {
    let of = {
        let all = all();
        let at = |file: &c_int| Some(all.files.get(file)?.at.clone());
        let of: Vec<Place> = match all.beside.get(&name.addr()) {
            Some(beside) => beside.of.iter().filter_map(at).collect(),
            None if !changes => Vec::new(),
            None => {
                // SAFETY: a name that SQLite or a crate gives.
                let text = unsafe { CStr::from_ptr(name) }.to_bytes();
                let of = ENDS.iter().find_map(|(end, _)| text.strip_suffix(*end));
                let is = |main: &&Main| Some(main.at.name.to_bytes()) == of;
                let of = all.files.values().filter(is);
                of.map(|main| main.at.clone()).collect()
            }
        };
        of
    };
    let there = || of.iter().find(|at| !at.has_moved());
    of.get(1).and_then(|_| there()).or(of.first()).cloned()
}

/// The open database that SQLite asks for when it looks for `name`, if that is
/// the file of a transaction over several of them: `app.db-mj012345978` beside
/// `app.db`. Once that is deleted, a journal that names it is of a transaction
/// that was kept: SQLite must not look for it where the database is not any
/// more (D506).
///
/// That of the journal in which it has read the name, if that one moved, or else
/// the one that the name is of. Not if that was replaced, as the file is then
/// of the new one, which may not be open.
fn whose_transaction(name: *const c_char) -> Option<Place> {
    // SAFETY: a name that SQLite gives.
    let text = unsafe { CStr::from_ptr(name) }.to_bytes();
    let (database, end) = text.split_at_checked(text.len().checked_sub(12)?)?;
    if !end.starts_with(b"-mj") {
        return None;
    }
    // SAFETY: as above.
    let journal = held::journal_that_names(unsafe { CStr::from_ptr(name) });
    let (its, named): (Vec<Place>, Vec<Place>) = {
        let all = all();
        let beside = journal.and_then(|at| all.beside.get(&at));
        let its = beside.iter().flat_map(|beside| &beside.of);
        let its = its.filter_map(|file| Some(all.files.get(file)?.at.clone()));
        let named = (all.files.values()).filter(|main| main.at.name.to_bytes() == database);
        (its.collect(), named.map(|main| main.at.clone()).collect())
    };
    let moved = its.into_iter().find(Place::has_moved);
    let there = || named.iter().find(|at| !at.has_moved());
    let away = || {
        named
            .first()
            .filter(|at| held::Mark::of(&at.name).is_none())
    };
    moved.or_else(|| there().or_else(away).cloned())
}

/// Whether what SQLite has at `at` is the name of `database` with `end`.
///
/// # Safety
///
/// A text that ends with a NUL. Nothing is read after the first byte that is
/// another one: a crate may have given a name without those beside it.
unsafe fn is_beside(at: *const c_char, database: &CStr, end: &[u8]) -> bool {
    let is = database.to_bytes().iter().chain(end).chain(&[0]);
    // SAFETY: as above.
    !at.is_null() && (is.enumerate()).all(|(i, byte)| unsafe { *at.cast::<u8>().add(i) } == *byte)
}

/// Whether SQLite has this name for an open database, here.
fn is_known(name: *const c_char) -> bool {
    all().beside.contains_key(&name.addr())
}

fn theirs() -> &'static Theirs {
    THEIRS.get().expect("set before the functions here are")
}

/// `xOpen` for SQLite.
unsafe extern "C" fn open_beside(
    system: *mut sqlite3_vfs,
    name: sqlite3_filename,
    file: *mut sqlite3_file,
    flags: c_int,
    opened: *mut c_int,
) -> c_int {
    let what = match flags {
        _ if flags & ffi::SQLITE_OPEN_MAIN_DB != 0 => Some(What::Database),
        _ if flags & ffi::SQLITE_OPEN_WAL != 0 => Some(What::Log),
        _ if flags & ffi::SQLITE_OPEN_MAIN_JOURNAL == 0 => None,
        _ if flags & ffi::SQLITE_OPEN_CREATE != 0 => Some(What::Log),
        _ => Some(What::Journal),
    };
    let changes = flags & ffi::SQLITE_OPEN_READONLY == 0;
    let is_log = |what: &What| matches!(what, What::Log | What::Journal);
    let database = (what.as_ref().is_some_and(is_log)).then(|| whose(name, changes)?.file);
    let database = database.flatten();
    // What has a name that nobody takes away again is not remembered.
    let what = what.filter(|what| !is_log(what) || is_known(name));
    let is_super = flags & ffi::SQLITE_OPEN_SUPER_JOURNAL != 0;
    // A journal in memory, as that of the connection's own tables, has the name
    // still of the file of a transaction that failed: that names no others.
    // SAFETY: a name that SQLite gives.
    let is_of_failed = is_super && !changes && held::has_failed(unsafe { CStr::from_ptr(name) });
    let at = if is_of_failed {
        c"/dev/null".as_ptr()
    } else {
        name
    };
    // SAFETY: SQLite's own arguments, for its own function.
    let (code, has_moved) = held::opening(what, database, || unsafe {
        (theirs().open)(system, at, file, flags, opened)
    });
    if has_moved {
        // SAFETY: room for a file, which SQLite then knows is not open.
        unsafe { (*file).pMethods = std::ptr::null() };
        return MOVED;
    }
    if code == ffi::SQLITE_OK && held::only_reads() {
        // SAFETY: a file that SQLite has opened here; it then knows that it
        // is not open.
        unsafe {
            let methods = std::mem::replace(&mut (*file).pMethods, std::ptr::null());
            if let Some(close) = methods.as_ref().and_then(|methods| methods.xClose) {
                close(file);
            }
            (*file).pMethods = std::ptr::null();
        }
        return ffi::SQLITE_CANTOPEN;
    }
    if code == ffi::SQLITE_OK && is_super && changes {
        // SAFETY: the name of a file that SQLite has just opened.
        let name = unsafe { CStr::from_ptr(name) };
        if let Some(fd) = descriptor(file) {
            held::ties(name, fd);
        }
        #[cfg(test)]
        held::between();
    }
    if code == ffi::SQLITE_OK && what == Some(What::Database) && !name.is_null() {
        // SAFETY: open now, and this is the name of a database, beside which
        // SQLite has the two others.
        unsafe {
            let theirs = (*file).pMethods.as_ref();
            if let Some(size) = theirs.and_then(|theirs| theirs.xFileSize) {
                SIZE.get_or_init(|| size);
            }
            if let (Some(theirs), Some(fd)) = (theirs, descriptor(file)) {
                let beside = [
                    ffi::sqlite3_filename_journal(name),
                    ffi::sqlite3_filename_wal(name),
                ];
                let name: Arc<CStr> = CStr::from_ptr(name).into();
                let beside = (beside.into_iter().zip(ENDS))
                    .filter(|(at, (end, _))| is_beside(*at, &name, end))
                    .map(|(at, (_, log))| (at.addr(), log));
                let beside: Vec<(usize, bool)> = beside.collect();
                let opened = held::Mark::open_as(fd);
                let mut all = all();
                for (at, log) in &beside {
                    let new = || Beside {
                        of: Vec::new(),
                        log: *log,
                    };
                    all.beside.entry(*at).or_insert_with(new).of.push(fd);
                }
                let main = Main {
                    theirs,
                    at: Place { name, file: opened },
                    shares: false,
                    beside: beside.into_iter().map(|(at, _)| at).collect(),
                };
                all.files.insert(fd, main);
                (*file).pMethods = all.table_for(theirs);
            }
        }
    }
    code
}

impl All {
    /// `theirs` with the functions here in the place of four; made once.
    fn table_for(&mut self, theirs: &'static sqlite3_io_methods) -> &'static sqlite3_io_methods {
        let mut made = self.tables.iter();
        if let Some((_, ours)) = made.find(|(of, _)| std::ptr::eq(*of, theirs)) {
            return ours;
        }
        let mut ours = *theirs;
        ours.xClose = theirs.xClose.and(Some(close_main));
        ours.xShmMap = theirs.xShmMap.and(Some(share));
        ours.xShmUnmap = theirs.xShmUnmap.and(Some(unshare));
        ours.xFileControl = theirs.xFileControl.and(Some(control));
        let ours = Box::leak(Box::new(ours));
        self.tables.push((theirs, ours));
        ours
    }

    /// Takes out the database that was opened as `fd`. Nobody has the names
    /// any more that it gives with it.
    fn closes(&mut self, fd: c_int) -> Option<(Main, Vec<usize>)> {
        let main = self.files.remove(&fd)?;
        let mut free = Vec::new();
        for at in &main.beside {
            if let Some(beside) = self.beside.get_mut(at) {
                beside.of.retain(|of| *of != fd);
                if beside.of.is_empty() {
                    self.beside.remove(at);
                    free.push(*at);
                }
            }
        }
        Some((main, free))
    }
}

/// SQLite's own functions for an open database, and where that is. By the
/// file and not by the table it has: a crate may have given it a copy of that
/// with functions of its own.
fn known(file: *mut sqlite3_file) -> Option<(&'static sqlite3_io_methods, Place)> {
    let fd = descriptor(file)?;
    let all = all();
    let main = all.files.get(&fd)?;
    Some((main.theirs, main.at.clone()))
}

/// SQLite's own functions for a file that cannot say which one it is: a crate
/// took the runtime's functions out of SQLite. By the table that it has.
fn by_table(file: *mut sqlite3_file) -> Option<&'static sqlite3_io_methods> {
    // SAFETY: an open file.
    let has = unsafe { (*file).pMethods };
    let all = all();
    let is = all.tables.iter().find(|(_, ours)| std::ptr::eq(*ours, has));
    is.or_else(|| all.tables.first()).map(|(theirs, _)| *theirs)
}

/// `xClose` for SQLite, of a database.
unsafe extern "C" fn close_main(file: *mut sqlite3_file) -> c_int {
    let closed = descriptor(file).and_then(|fd| all().closes(fd));
    let theirs = match closed {
        Some((main, free)) => {
            held::forget(&free);
            held::gives_up();
            Some(main.theirs)
        }
        None => by_table(file),
    };
    let Some(theirs) = theirs else {
        return ffi::SQLITE_OK;
    };
    // SAFETY: open, with SQLite's own functions.
    unsafe {
        (*file).pMethods = theirs;
        theirs.xClose.map_or(ffi::SQLITE_OK, |close| close(file))
    }
}

/// `xFileControl` for SQLite, of a database.
unsafe extern "C" fn control(file: *mut sqlite3_file, asks: c_int, with: *mut c_void) -> c_int {
    let Some((theirs, at)) = known(file) else {
        return ffi::SQLITE_NOTFOUND;
    };
    let Some(control) = theirs.xFileControl else {
        return ffi::SQLITE_NOTFOUND;
    };
    // SAFETY: SQLite's own arguments; it has the file open in this thread.
    unsafe {
        match asks {
            ffi::SQLITE_FCNTL_HAS_MOVED => {
                with.cast::<c_int>().write(c_int::from(at.has_moved()));
                ffi::SQLITE_OK
            }
            // `pragma lock_proxy_file` of macOS: with its first lock SQLite
            // closes the file then and opens what has the name now, which may
            // be another database, and the runtime no longer knows it (D504).
            ffi::SQLITE_FCNTL_SET_LOCKPROXYFILE => ffi::SQLITE_ERROR,
            _ => control(file, asks, with),
        }
    }
}

/// `xShmMap` for SQLite: the memory that connections with a log share. The
/// first one opens its file by the name, a moment after the log, or long
/// after when it waits for a lock.
unsafe extern "C" fn share(
    file: *mut sqlite3_file,
    region: c_int,
    size: c_int,
    extend: c_int,
    at: *mut *mut c_void,
) -> c_int {
    let main = descriptor(file).and_then(|fd| {
        let all = all();
        let main = all.files.get(&fd)?;
        Some((
            main.theirs.xShmMap?,
            (!main.shares).then(|| main.at.clone()),
        ))
    });
    let Some((map, first)) = main else {
        return ffi::SQLITE_IOERR;
    };
    // SAFETY: as in `control`.
    unsafe {
        if first.as_ref().is_some_and(Place::has_moved) {
            // After one of `SQLITE_READONLY` SQLite takes the memory for one
            // that it may not write, also when the file is back.
            return ffi::SQLITE_CANTOPEN;
        }
        let beside = first.as_ref().and_then(|at| at.file);
        let map = || map(file, region, size, extend, at);
        let (code, has_moved) = held::opening(Some(What::Shared), beside, map);
        if has_moved {
            return ffi::SQLITE_CANTOPEN;
        }
        if first.is_some() && code == ffi::SQLITE_OK {
            has_shared(file, true);
        }
        code
    }
}

fn has_shared(file: *mut sqlite3_file, shares: bool) {
    let Some(fd) = descriptor(file) else { return };
    if let Some(main) = all().files.get_mut(&fd) {
        main.shares = shares;
    }
}

/// `xShmUnmap` for SQLite: the connection no longer uses a log. If it does
/// again, it opens the shared memory by the name as the first time.
unsafe extern "C" fn unshare(file: *mut sqlite3_file, delete: c_int) -> c_int {
    has_shared(file, false);
    let unmap = known(file).and_then(|(theirs, _)| theirs.xShmUnmap);
    // SAFETY: as in `control`.
    unmap.map_or(ffi::SQLITE_OK, |unmap| unsafe { unmap(file, delete) })
}

/// `xDelete` for SQLite.
unsafe extern "C" fn delete_beside(
    system: *mut sqlite3_vfs,
    name: *const c_char,
    sync: c_int,
) -> c_int {
    // SAFETY: a name that SQLite gives.
    let text = unsafe { CStr::from_ptr(name) };
    // It would do so after the first journal that it played back.
    if held::has_failed(text) {
        return ffi::SQLITE_OK;
    }
    // SAFETY: SQLite's own arguments, for its own function.
    let delete = || unsafe { (theirs().delete)(system, name, sync) };
    let (code, has_moved) = held::only_beside(whose(name, true).and_then(|at| at.file), delete);
    if has_moved {
        return MOVED;
    }
    // Also if the folder could not be written to the disk after it.
    let is_deleted = matches!(code, ffi::SQLITE_OK | ffi::SQLITE_IOERR_DIR_FSYNC);
    let was_there = code != ffi::SQLITE_IOERR_DELETE_NOENT;
    match (is_deleted || !was_there) && held::ends(text, is_deleted) {
        true if !was_there => ffi::SQLITE_OK,
        _ => code,
    }
}

/// `xAccess` for SQLite. Each time it reads a database without a log, it
/// first looks for a journal that a program left that came to its end in a
/// transaction; where that of a file is that has moved, nobody knows. It
/// looks for a log right after that, and then opens it or deletes it.
///
/// The file of a transaction over several databases that began here is there
/// until SQLite itself has deleted it: when that failed, each of them takes it
/// back. It may be gone with its folder, and SQLite would take that for the
/// end, and leave half of it in one of them (D507, D509).
unsafe extern "C" fn look_beside(
    system: *mut sqlite3_vfs,
    name: *const c_char,
    flags: c_int,
    is_there: *mut c_int,
) -> c_int {
    // SAFETY: a name that SQLite gives.
    if held::is_tie(unsafe { CStr::from_ptr(name) }) {
        // SAFETY: SQLite's own room for the answer.
        unsafe { *is_there = 1 };
        return ffi::SQLITE_OK;
    }
    let is_log = |beside: &Beside| beside.log;
    let is_log = all().beside.get(&name.addr()).is_some_and(is_log);
    let of = || whose(name, false).or_else(|| whose_transaction(name));
    let database = (!is_log).then(of).flatten();
    // A connection whose disk is gone gets no lock, and does not come here.
    let place = database.as_ref().and_then(|at| Some((at, at.file?)));
    let has_moved = || place.is_some_and(|(at, file)| !file.may_have(&at.name));
    if has_moved() {
        return MOVED;
    }
    #[cfg(test)]
    held::between();
    // SAFETY: as in `delete_beside`.
    let code = unsafe { (theirs().access)(system, name, flags, is_there) };
    // Its folder may have got another name just now: then that was the journal
    // of another one, or none was there (D505).
    if has_moved() {
        return MOVED;
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    /// Two folders, each with a place for a database `a.db`.
    struct Folders(PathBuf);

    impl Folders {
        fn new(name: &str) -> Folders {
            crate::sqlite_lock::install();
            watch();
            let all = format!("hex-test-files-{name}-{}", std::process::id());
            let all = std::env::temp_dir().join(all);
            let _ = std::fs::remove_dir_all(&all);
            std::fs::create_dir_all(all.join("app")).unwrap();
            // As SQLite has it, past the links above it.
            Folders(all.canonicalize().unwrap())
        }

        fn at(&self, inside: &str) -> PathBuf {
            self.0.join(inside)
        }

        fn bytes(&self) -> &[u8] {
            self.0.as_os_str().as_encoded_bytes()
        }

        /// Whether a transaction over several databases here has no end yet.
        fn has_ties(&self) -> bool {
            held::has_ties(self.bytes())
        }

        /// Gives `app` another name, and has a new one in its place whose
        /// database has a transaction open that is half in its file.
        fn replaced(&self, mode: &str) -> Connection {
            std::fs::rename(self.at("app"), self.at("old")).unwrap();
            std::fs::create_dir(self.at("app")).unwrap();
            let other = database(&self.at("app/a.db"), mode);
            let half = "pragma cache_size = 1; pragma cache_spill = 1; begin;
                with recursive c(n) as (select 2 union all select n + 1 from c where n < 50)
                insert into t select n, zeroblob(3000) from c";
            other.execute_batch(half).unwrap();
            other
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// One with a row.
    fn database(path: &Path, mode: &str) -> Connection {
        let db = Connection::open(path).unwrap();
        db.execute_batch(&format!(
            "pragma journal_mode = {mode};
             create table t (n integer, more blob); insert into t values (1, null)"
        ))
        .unwrap();
        db
    }

    fn rows(db: &Connection, of: &str) -> Result<i64, c_int> {
        let counted = db.query_row(&format!("select count(*) from {of}"), [], |row| row.get(0));
        counted.map_err(|e| match e {
            rusqlite::Error::SqliteFailure(error, _) => error.extended_code,
            e => panic!("{e}"),
        })
    }

    /// Whether `name` is of the journal or the log of an open database that
    /// is not beside it.
    fn is_astray(name: &CStr, changes: bool) -> bool {
        whose(name.as_ptr(), changes).is_some_and(|at| at.has_moved())
    }

    fn is_whole(db: &Connection) {
        let said: String = (db.query_row("pragma integrity_check", [], |row| row.get(0))).unwrap();
        assert_eq!(said, "ok");
    }

    #[test]
    fn an_attached_database_that_moved_leaves_the_journal_of_the_next_one() {
        // Attack round 41: only the first database of a connection was looked
        // at. With a log of its own it said that all was right, and the
        // journal of another database was played back into the attached one.
        for writes in [false, true] {
            let folders = Folders::new("attach");
            drop(database(&folders.at("app/a.db"), "delete"));
            let db = database(&folders.at("main.db"), "wal");
            let attach = format!("attach '{}' as b", folders.at("app/a.db").display());
            db.execute_batch(&attach).unwrap();
            assert_eq!(rows(&db, "b.t"), Ok(1));
            if writes {
                let begun = "begin immediate; insert into b.t values (2, null)";
                db.execute_batch(begun).unwrap();
            }
            let other = folders.replaced("delete");
            let journal = folders.at("app/a.db-journal");
            let before = std::fs::read(&journal).unwrap();
            if writes {
                db.execute_batch("commit").unwrap();
            }
            assert_eq!(rows(&db, "b.t"), Err(MOVED));
            assert_eq!(rows(&db, "t"), Ok(1));
            assert_eq!(std::fs::read(&journal).unwrap(), before);
            other.execute_batch("rollback").unwrap();
            assert_eq!(rows(&other, "t"), Ok(1));
            drop(other);
            // It has its name again.
            std::fs::remove_dir_all(folders.at("app")).unwrap();
            std::fs::rename(folders.at("old"), folders.at("app")).unwrap();
            assert_eq!(rows(&db, "b.t"), Ok(1 + i64::from(writes)));
            is_whole(&db);
            db.execute_batch("insert into b.t values (3, null)")
                .unwrap();
        }
    }

    #[test]
    fn a_database_that_moved_leaves_the_log_of_the_next_one() {
        // Attack round 41: leaving the log deleted that of another database,
        // with all that was in it.
        let folders = Folders::new("mode");
        let db = database(&folders.at("app/a.db"), "wal");
        let other = folders.replaced("wal");
        other.execute_batch("commit").unwrap();
        let _ = db.execute_batch("pragma journal_mode = delete");
        for beside in ["app/a.db-wal", "app/a.db-shm"] {
            assert!(folders.at(beside).exists(), "{beside}");
        }
        drop(db);
        // What another program would see.
        for name in ["a.db", "a.db-wal"] {
            std::fs::create_dir_all(folders.at("copy")).unwrap();
            let copy = folders.at("copy").join(name);
            std::fs::copy(folders.at("app").join(name), copy).unwrap();
        }
        assert_eq!(rows(&other, "t"), Ok(50));
        for folder in ["copy", "old"] {
            let db = Connection::open(folders.at(folder).join("a.db")).unwrap();
            is_whole(&db);
            assert_eq!(rows(&db, "t"), Ok(if folder == "copy" { 50 } else { 1 }));
        }
    }

    #[test]
    fn the_memory_of_another_database_stays_when_a_link_leads_there() {
        // Attack round 41: the folder became a link to itself, a further
        // connection had the name past the link, and then the link led to
        // another folder. The file of the shared memory has the name that the
        // first connection had, and the last one deletes it.
        let folders = Folders::new("link");
        let first = database(&folders.at("app/a.db"), "wal");
        let link = |to: &str| {
            let _ = std::fs::remove_file(folders.at("app"));
            std::os::unix::fs::symlink(folders.at(to), folders.at("app")).unwrap();
        };
        std::fs::rename(folders.at("app"), folders.at("v1")).unwrap();
        link("v1");
        let second = Connection::open(folders.at("app/a.db")).unwrap();
        assert_eq!(rows(&second, "t"), Ok(1));
        std::fs::create_dir(folders.at("v2")).unwrap();
        link("v2");
        let other = database(&folders.at("app/a.db"), "wal");
        drop(first);
        second
            .execute_batch("insert into t values (2, null)")
            .unwrap();
        drop(second);
        assert!(folders.at("v2/a.db-shm").exists());
        assert!(!folders.at("v1/a.db-wal").exists());
        drop(other);
        assert!(!folders.at("v2/a.db-shm").exists());
        assert_eq!(rows(&database_at(&folders.at("v1/a.db")), "t"), Ok(2));
    }

    #[test]
    fn a_database_that_was_replaced_ends_a_transaction_with_another_one() {
        // Attack round 48: connections that had the old file open still were
        // taken for the one that the transaction was of.
        for end in ["commit", "rollback"] {
            let folders = Folders::new("replaced");
            let path = folders.at("app/a.db");
            drop(database(&path, "delete"));
            let old = [(); 4].map(|()| database_at(&path));
            for db in &old {
                assert_eq!(rows(db, "t"), Ok(1));
            }
            std::fs::remove_file(&path).unwrap();
            let db = database(&path, "delete");
            let other = folders.at("z.db");
            drop(database(&other, "delete"));
            db.execute("attach ? as z", [other.to_str()]).unwrap();
            let adds = "begin; insert into main.t values (2, null);
                insert into z.t values (2, null)";
            db.execute_batch(adds).unwrap();
            db.execute_batch(end).unwrap();
            let count = if end == "commit" { 2 } else { 1 };
            assert_eq!(rows(&db, "main.t"), Ok(count));
            assert_eq!(rows(&db, "z.t"), Ok(count));
            // What a program left that was killed: the journal of the other
            // one alone, and the file that it names was beside the new one.
            db.execute_batch("detach z").unwrap();
            let journal = journal_that_names(&folders, &other);
            drop(db);
            let left = other.with_extension("db-journal");
            std::fs::write(&left, journal).unwrap();
            assert_eq!(rows(&database_at(&other), "t"), Ok(count));
            assert!(!left.exists());
            drop(old);
        }
    }

    #[test]
    fn a_transaction_with_another_database_is_in_both_or_in_none() {
        // Whatever the moment is at which the folder of one of them is
        // swapped with that of another database, and however often.
        let folders = Folders::new("both");
        std::fs::create_dir(folders.at("next")).unwrap();
        let paths = [folders.at("app/a.db"), folders.at("z.db")];
        for path in [&paths[0], &paths[1], &folders.at("next/a.db")] {
            drop(database(path, "delete"));
        }
        let (mut kept, mut last, mut turn) = (0, 1, 0);
        loop {
            let [app, next, between] = ["app", "next", "between"].map(|at| folders.at(at));
            let swap = move || {
                std::fs::rename(&app, &between).unwrap();
                std::fs::rename(&next, &app).unwrap();
                std::fs::rename(&between, &next).unwrap();
            };
            let (swap_now, mut looks) = (swap.clone(), 0);
            let swapped = std::rc::Rc::new(std::cell::Cell::new(false));
            let was = swapped.clone();
            let db = database_at(&paths[0]);
            db.execute("attach ? as z", [paths[1].to_str()]).unwrap();
            // So that nothing is rolled back in memory alone.
            db.execute_batch("pragma cache_size = 1; pragma cache_spill = 1")
                .unwrap();
            held::does_between(Some(Box::new(move || {
                if looks == turn {
                    swap_now();
                    was.set(true);
                }
                looks += 1;
            })));
            let adds = "begin; update main.t set n = n + 1, more = zeroblob(20000);
                update z.t set n = n + 1, more = zeroblob(20000); commit";
            let done = db.execute_batch(adds);
            if done.is_err() && !db.is_autocommit() {
                let _ = db.execute_batch("rollback");
            }
            held::does_between(None);
            drop(db);
            assert_eq!(rows(&database_at(&paths[1]), "t"), Ok(1), "look {turn}");
            assert!(!folders.has_ties(), "look {turn} {done:?}");
            if swapped.get() {
                swap();
            }
            let seen = paths.each_ref().map(|path| {
                let n = database_at(path).query_row("select n from t", [], |row| row.get(0));
                n.unwrap()
            });
            let [n, in_z]: [i64; 2] = seen;
            assert_eq!(n, in_z, "swapped at look {turn}");
            assert_eq!(n - last, i64::from(done.is_ok()), "{done:?} {turn}");
            kept += n - std::mem::replace(&mut last, n);
            if !swapped.get() {
                break;
            }
            turn += 1;
        }
        assert!(turn > 6 && kept > 0, "{turn} {kept}");
    }

    /// A journal of `database` that names a file beside `app/a.db` that is not
    /// there.
    fn journal_that_names(folders: &Folders, database: &Path) -> Vec<u8> {
        let db = database_at(database);
        db.execute_batch("begin; update t set more = zeroblob(9000)")
            .unwrap();
        let mut journal = std::fs::read(database.with_extension("db-journal")).unwrap();
        let name = [folders.bytes(), b"/app/a.db-mj012345978"].concat();
        let sum = name
            .iter()
            .fold(0u32, |sum, b| sum.wrapping_add(u32::from(*b)));
        // As `writeSuperJournal` has it: the number of a page that no database
        // has, the name, its length, the sum of its bytes and the mark, which
        // is first in a journal that was written to the disk.
        let mark = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
        journal.extend(0x4000_0000u32.to_be_bytes());
        journal.extend(&name);
        journal.extend((name.len() as u32).to_be_bytes());
        journal.extend(sum.to_be_bytes());
        journal.extend(mark);
        journal[..8].copy_from_slice(&mark);
        journal
    }

    #[test]
    fn a_folder_that_goes_for_good_leaves_the_other_database() {
        // Attack round 49: a folder was removed or moved in a transaction over
        // two databases, and the program got no more from the other one. One
        // with a log has its part before the others, and keeps it.
        for is_removed in [false, true] {
            for turn in 0.. {
                let folders = Folders::new("goes");
                let paths = [folders.at("app/a.db"), folders.at("z.db")];
                for path in &paths {
                    drop(database(path, "delete"));
                }
                let (app, new) = (folders.at("app"), folders.at("new"));
                let goes = move || {
                    if is_removed {
                        std::fs::remove_dir_all(&app).unwrap();
                    } else {
                        std::fs::rename(&app, &new).unwrap();
                    }
                };
                let db = database_at(&paths[0]);
                db.execute("attach ? as z", [paths[1].to_str()]).unwrap();
                let log = folders.at("log.db");
                drop(database(&log, "wal"));
                db.execute("attach ? as log", [log.to_str()]).unwrap();
                db.execute_batch("pragma cache_size = 1; pragma cache_spill = 1")
                    .unwrap();
                let (mut goes, mut looks) = (Some(goes), 0);
                let gone = std::rc::Rc::new(std::cell::Cell::new(false));
                let was = gone.clone();
                held::does_between(Some(Box::new(move || {
                    if looks == turn {
                        goes.take().unwrap()();
                        was.set(true);
                    }
                    looks += 1;
                })));
                let adds = "begin; update main.t set n = n + 1, more = zeroblob(20000);
                    update z.t set n = n + 1, more = zeroblob(20000);
                    update log.t set n = n + 1; commit";
                let done = db.execute_batch(adds);
                if done.is_err() && !db.is_autocommit() {
                    let _ = db.execute_batch("rollback");
                }
                held::does_between(None);
                drop(db);
                let n = |path: &Path| -> i64 {
                    let n = database_at(path).query_row("select n from t", [], |row| row.get(0));
                    n.unwrap_or_else(|e| panic!("{} at look {turn}: {e}", path.display()))
                };
                let want = 1 + i64::from(done.is_ok());
                assert_eq!(n(&paths[1]), want, "look {turn} {done:?}");
                assert_eq!(n(&log), want, "look {turn} {done:?}");
                assert!(!folders.has_ties(), "look {turn} {done:?}");
                if !gone.get() {
                    assert!(turn > 6 && done.is_ok(), "{turn} {done:?}");
                    break;
                }
                if !is_removed {
                    assert_eq!(n(&folders.at("new/a.db")), want, "look {turn} {done:?}");
                }
            }
        }
    }

    #[test]
    fn a_third_database_that_moved_leaves_a_transaction_over_two() {
        // Attack round 49: SQLite had looked at the journal of that one last on
        // this thread, and the file of the transaction was taken for its own.
        for mode in ["delete", "persist", "truncate"] {
            let folders = Folders::new("third");
            let [x, z] = ["x.db", "z.db"].map(|name| folders.at(name));
            drop((database(&x, mode), database(&z, mode)));
            let db = database_at(&x);
            db.execute("attach ? as z", [z.to_str()]).unwrap();
            let adds = "begin immediate; insert into main.t values (2, null);
                insert into z.t values (2, null)";
            db.execute_batch(adds).unwrap();
            let third = database(&folders.at("app/a.db"), mode);
            third
                .execute_batch("begin immediate; insert into t values (2, null)")
                .unwrap();
            std::fs::rename(folders.at("app"), folders.at("old")).unwrap();
            db.execute_batch("commit").unwrap();
            assert_eq!((rows(&db, "main.t"), rows(&db, "z.t")), (Ok(2), Ok(2)));
        }
    }

    thread_local! {
        /// After how many more folders SQLite gets one that it cannot write to
        /// the disk.
        static FAILS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    }

    type OpenFolder = unsafe extern "C" fn(*const c_char, *mut c_int) -> c_int;
    static OPEN_FOLDER: OnceLock<OpenFolder> = OnceLock::new();

    unsafe extern "C" fn open_folder(name: *const c_char, to: *mut c_int) -> c_int {
        use std::os::fd::IntoRawFd;
        // SAFETY: SQLite's own arguments; the descriptor is its own after that.
        unsafe {
            let code = OPEN_FOLDER.get().unwrap()(name, to);
            let left = FAILS.get();
            FAILS.set(left.and_then(|left| left.checked_sub(1)));
            if code == ffi::SQLITE_OK && left == Some(0) {
                libc::close(*to);
                *to = std::os::unix::net::UnixStream::pair()
                    .unwrap()
                    .0
                    .into_raw_fd();
            }
            code
        }
    }

    #[test]
    fn a_folder_that_fails_once_leaves_both_databases() {
        // Attack round 49: the file of a transaction over two databases was
        // deleted, but writing its folder to the disk failed: both were refused
        // for as long as the program ran.
        let folders = Folders::new("fails");
        // SAFETY: as in `watch`; what it does is the same for other threads.
        unsafe {
            type Any = unsafe extern "C" fn();
            let system = ffi::sqlite3_vfs_find(SYSTEMS[0].as_ptr());
            let name = c"openDirectory".as_ptr();
            let own = (*system).xGetSystemCall.unwrap()(system, name).unwrap();
            OPEN_FOLDER
                .set(std::mem::transmute::<Any, OpenFolder>(own))
                .unwrap();
            let ours = std::mem::transmute::<OpenFolder, Any>(open_folder);
            (*system).xSetSystemCall.unwrap()(system, name, Some(ours));
        }
        let paths = [folders.at("app/a.db"), folders.at("z.db")];
        for path in &paths {
            drop(database(path, "delete"));
        }
        let mut failed = 0;
        for turn in 0.. {
            let db = database_at(&paths[0]);
            db.execute("attach ? as z", [paths[1].to_str()]).unwrap();
            FAILS.set(Some(turn));
            let adds = "begin; update main.t set n = n + 1; update z.t set n = n + 1; commit";
            let done = db.execute_batch(adds);
            let is_over = FAILS.take().is_some();
            if done.is_err() && !db.is_autocommit() {
                db.execute_batch("rollback").unwrap();
            }
            failed += usize::from(done.is_err());
            let n = |db: &Connection, of: &str| -> i64 {
                db.query_row(&format!("select n from {of}"), [], |row| row.get(0))
                    .unwrap_or_else(|e| panic!("{of} after folder {turn}: {e}"))
            };
            assert_eq!(n(&db, "main.t"), n(&db, "z.t"), "folder {turn}");
            drop(db);
            let [a, z] = paths.each_ref().map(|path| n(&database_at(path), "t"));
            assert_eq!(a, z, "folder {turn}");
            if is_over {
                break;
            }
        }
        assert!(failed > 0);
    }

    thread_local! {
        /// How many writes of SQLite the disk has room for.
        static ROOM: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    }

    type Write = unsafe extern "C" fn(c_int, *const c_void, usize, libc::off_t) -> isize;
    static WRITE: OnceLock<Write> = OnceLock::new();

    unsafe extern "C" fn write(
        fd: c_int,
        from: *const c_void,
        size: usize,
        at: libc::off_t,
    ) -> isize {
        let room = ROOM.get();
        ROOM.set(room.map(|left| left.saturating_sub(1)));
        if room == Some(0) {
            crate::system::set_errno(libc::ENOSPC);
            return -1;
        }
        // SAFETY: SQLite's own arguments, for its own function.
        unsafe { WRITE.get().unwrap()(fd, from, size, at) }
    }

    #[test]
    fn a_full_disk_leaves_databases_in_folders_that_moved() {
        // Attack round 50: a transaction over two databases failed on a full
        // disk after the folder of the second one got another name. SQLite did
        // not find the journal of that one any more, and deleted the file that
        // the journals name before the second database was taken back: it stayed
        // as it was, and was no database any more. And the file was held for as
        // long as the program ran when no journal had its name yet.
        let folders = Folders::new("full");
        // SAFETY: as in `watch`; what it does is the same for other threads.
        unsafe {
            type Any = unsafe extern "C" fn();
            let system = ffi::sqlite3_vfs_find(SYSTEMS[0].as_ptr());
            let name = c"pwrite".as_ptr();
            let own = (*system).xGetSystemCall.unwrap()(system, name).unwrap();
            WRITE.set(std::mem::transmute::<Any, Write>(own)).unwrap();
            let ours = std::mem::transmute::<Write, Any>(write);
            (*system).xSetSystemCall.unwrap()(system, name, Some(ours));
        }
        let n = |db: &Connection, of: &str| -> i64 {
            let all = format!("select min(n) * (min(n) = max(n)) from {of}");
            (db.query_row(&all, [], |row| row.get(0))).unwrap_or_else(|e| panic!("{of}: {e}"))
        };
        for moves in ["", "app", "z"] {
            for mode in ["delete", "truncate", "persist"] {
                let mut failed = 0;
                for room in 0.. {
                    for folder in ["app", "z", "old"] {
                        let _ = std::fs::remove_dir_all(folders.at(folder));
                    }
                    std::fs::create_dir(folders.at("app")).unwrap();
                    std::fs::create_dir(folders.at("z")).unwrap();
                    let paths = ["app/a.db", "z/z.db"];
                    for path in paths {
                        let db = database(&folders.at(path), mode);
                        let more = "with recursive c (n) as (select 1 union all
                                    select n + 1 from c where n < 10)
                                    insert into t select 1, randomblob(3000) from c";
                        db.execute_batch(more).unwrap();
                    }
                    let db = database_at(&folders.at(paths[0]));
                    db.execute("attach ? as z", [folders.at(paths[1]).to_str()])
                        .unwrap();
                    db.execute_batch(&format!(
                        "pragma main.journal_mode = {mode}; pragma z.journal_mode = {mode};
                         pragma temp.cache_size = 5; create temp table own as select * from z.t;
                         begin; update own set n = 2, more = randomblob(3000);
                         update main.t set n = 2, more = randomblob(3000);
                         update z.t set n = 2, more = randomblob(3000)"
                    ))
                    .unwrap();
                    // When the file is made that ends the transaction.
                    let (from, to, ties) = (folders.at(moves), folders.at("old"), folders.bytes());
                    let ties = ties.to_vec();
                    held::does_between(Some(Box::new(move || {
                        if !moves.is_empty() && held::has_ties(&ties) && !to.exists() {
                            std::fs::rename(&from, &to).unwrap();
                        }
                    })));
                    ROOM.set(Some(room));
                    let done = db.execute_batch("commit");
                    let left = ROOM.take();
                    held::does_between(None);
                    if !db.is_autocommit() {
                        db.execute_batch("rollback").unwrap();
                    }
                    let what = format!("{moves} moved, {mode}, {room} writes: {done:?}");
                    let want = if done.is_ok() { 2 } else { 1 };
                    let has_moved = folders.at("old").exists();
                    assert_eq!(has_moved, !moves.is_empty(), "{what}");
                    assert_eq!(n(&db, "own"), want, "{what}");
                    assert!(!folders.has_ties(), "{what}");
                    drop(db);
                    for path in paths {
                        let now = match path.strip_prefix(moves) {
                            Some(name) if !moves.is_empty() => format!("old{name}"),
                            _ => path.to_owned(),
                        };
                        let db = database_at(&folders.at(&now));
                        is_whole(&db);
                        assert_eq!(n(&db, "t"), want, "{now}: {what}");
                        let beside = folders.at(&now);
                        for file in std::fs::read_dir(beside.parent().unwrap()).unwrap() {
                            let file = file.unwrap().file_name().into_string().unwrap();
                            assert!(!file.contains("-mj"), "{file}: {what}");
                        }
                    }
                    failed += usize::from(done.is_err());
                    if left > Some(0) {
                        done.unwrap();
                        break;
                    }
                }
                assert!(failed > 15, "{failed}");
            }
        }
    }

    #[test]
    fn a_folder_away_for_a_moment_keeps_what_takes_a_transaction_back() {
        // Attack round 47: a program was killed as it ended a transaction over
        // two databases. At the next start the folder of one was away when
        // SQLite looked for the file that says whether both had it: its
        // journal was emptied, and the half of the transaction stayed.
        let folders = Folders::new("killed");
        std::fs::create_dir(folders.at("z")).unwrap();
        let paths = [folders.at("app/a.db"), folders.at("z/z.db")];
        let journals = paths.each_ref().map(|path| {
            let journal = path.with_extension("db-journal");
            (journal.clone(), journal.with_extension("db-kept"))
        });
        let db = database(&paths[0], "delete");
        drop(database(&paths[1], "delete"));
        db.execute("attach ? as z", [paths[1].to_str()]).unwrap();
        // Both files are written when the first of the journals is deleted.
        let copied = journals.clone();
        held::does_between(Some(Box::new(move || {
            let has = |path: &PathBuf| {
                let text = std::fs::read(path).unwrap_or_default();
                text.windows(3).any(|part| part == b"-mj")
            };
            if copied.iter().all(|(journal, _)| has(journal)) {
                for (journal, kept) in &copied {
                    std::fs::copy(journal, kept).unwrap();
                }
            }
        })));
        db.execute_batch("begin; update main.t set n = 2; update z.t set n = 2; commit")
            .unwrap();
        held::does_between(None);
        drop(db);
        let journal = std::fs::read(&journals[0].1).unwrap();
        let name = [folders.bytes(), b"/app/a.db-mj"].concat();
        let at = (journal.windows(name.len())).position(|part| part == name);
        let name = &journal[at.unwrap()..][..name.len() + 9];
        let of_both = PathBuf::from(std::ffi::OsStr::from_bytes(name));
        let names = journals.each_ref().map(|(journal, _)| journal.as_os_str());
        let names = names.map(|name| [name.as_bytes(), b"\0"].concat()).concat();
        let written = paths.each_ref().map(|path| std::fs::read(path).unwrap());

        // With nothing in its place, or with the folder of another database.
        std::fs::create_dir(folders.at("next")).unwrap();
        drop(database(&folders.at("next/a.db"), "delete"));
        let [app, next, away] = ["app", "next", "away"].map(|at| folders.at(at));
        let goes = |has_next: bool| {
            let (app, next, away) = (app.clone(), next.clone(), away.clone());
            move || {
                let moves = |from: &Path, to: &Path| std::fs::rename(from, to).unwrap();
                if away.exists() {
                    if has_next {
                        moves(&app, &next);
                    }
                    moves(&away, &app);
                } else {
                    moves(&app, &away);
                    if has_next {
                        moves(&next, &app);
                    }
                }
            }
        };
        let mut moves = 0;
        for (has_next, looks) in [(false, 1), (false, 2), (true, 1), (true, 2)] {
            for turn in 0.. {
                for (i, path) in paths.iter().enumerate() {
                    std::fs::copy(&journals[i].1, &journals[i].0).unwrap();
                    std::fs::write(path, &written[i]).unwrap();
                }
                std::fs::write(&of_both, &names).unwrap();
                let (moves_now, mut look) = (goes(has_next), 0);
                let db = database_at(&paths[0]);
                held::does_between(Some(Box::new(move || {
                    if look == turn || look == turn + looks {
                        moves_now();
                    }
                    look += 1;
                })));
                let _ = rows(&db, "t");
                held::does_between(None);
                let was_away = away.exists();
                if was_away {
                    goes(has_next)();
                }
                drop(db);
                for path in &paths {
                    let n: i64 = database_at(path)
                        .query_row("select n from t", [], |row| row.get(0))
                        .unwrap();
                    assert_eq!(n, 1, "{} after look {turn}", path.display());
                }
                if !was_away && turn > 20 {
                    break;
                }
                moves += 1;
            }
        }
        assert!(moves > 6, "{moves}");
    }

    fn database_at(path: &Path) -> Connection {
        Connection::open(path).unwrap()
    }

    #[test]
    fn a_database_that_alone_moved_takes_its_journal_away() {
        // The journal has the old name, and is its own.
        for end in ["commit", "rollback"] {
            let folders = Folders::new("alone");
            let db = database(&folders.at("app/a.db"), "delete");
            db.execute_batch("begin; insert into t values (2, null)")
                .unwrap();
            assert!(folders.at("app/a.db-journal").exists());
            std::fs::rename(folders.at("app/a.db"), folders.at("app/b.db")).unwrap();
            db.execute_batch(end).unwrap();
            assert!(!folders.at("app/a.db-journal").exists());
            assert_eq!(rows(&db, "t"), Err(MOVED));
            drop(db);
            let db = database_at(&folders.at("app/b.db"));
            assert_eq!(rows(&db, "t"), Ok(if end == "commit" { 2 } else { 1 }));
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_database_gets_no_other_file_to_lock_by() {
        // Attack round 45: with `pragma lock_proxy_file` SQLite closed the file
        // and opened it again, and the runtime took it for another one.
        let folders = Folders::new("proxy");
        let db = database(&folders.at("app/a.db"), "delete");
        let asked = format!(
            "pragma lock_proxy_file = '{}'",
            folders.at("app/locks").display()
        );
        let refused = db.execute_batch(&asked).unwrap_err().to_string();
        assert!(
            refused.contains("failed to set lock proxy file"),
            "{refused}"
        );
        assert_eq!(rows(&db, "t"), Ok(1));
        db.execute_batch("insert into t values (2, null)").unwrap();
        assert_eq!(rows(&db, "t"), Ok(2));
    }

    #[test]
    fn the_shared_memory_is_opened_only_beside_its_database() {
        // Also when the connection had a log before, and left it.
        let folders = Folders::new("again");
        let db = database(&folders.at("app/a.db"), "wal");
        db.execute_batch("pragma journal_mode = delete; pragma journal_mode = wal")
            .unwrap();
        let shares = |db: &Connection| {
            let file = held::Mark::of(&std::ffi::CString::new(db.path().unwrap()).unwrap());
            let all = all();
            let main = all.files.values().find(|main| main.at.file == file);
            main.unwrap().shares
        };
        assert!(!shares(&db));
        assert_eq!(rows(&db, "t"), Ok(1));
        assert!(shares(&db));
        db.execute_batch("pragma journal_mode = delete").unwrap();
        assert!(!shares(&db));
    }

    #[test]
    fn a_connection_that_was_short_of_a_descriptor_writes_later() {
        // Attack round 47: SQLite opened the file again only to read, and a
        // server refused writes at random until it was started again.
        for mode in ["wal", "delete"] {
            let mut opens = 0;
            loop {
                let folders = Folders::new("short");
                let path = folders.at("app/a.db");
                drop(database(&path, mode));
                held::fails_after(Some(opens));
                let mut db = Connection::open(&path);
                let write = |db: &Connection| db.execute("insert into t values (2, null)", []);
                let first = db.as_ref().map(write);
                if !held::fails_after(None) {
                    assert!(opens > 1 && matches!(first, Ok(Ok(1))));
                    break;
                }
                if db.is_err() {
                    db = Connection::open(&path);
                }
                assert_eq!(write(&db.unwrap()), Ok(1), "{mode}, file {opens}");
                opens += 1;
            }
        }
    }

    #[test]
    fn connections_that_make_a_log_at_once_all_work() {
        // Attack round 48: on macOS one of them got the answer that the log
        // that both were making is not there.
        let folders = Folders::new("first");
        let path = folders.at("app/a.db");
        drop(database(&path, "wal"));
        let here = std::sync::Barrier::new(3);
        for _ in 0..200 {
            let log = path.with_extension("db-wal");
            assert!(!log.exists());
            let said = std::thread::scope(|scope| {
                let uses = [0, 1, 2].map(|i| {
                    let (here, path) = (&here, &path);
                    scope.spawn(move || {
                        let db = database_at(path);
                        db.busy_timeout(std::time::Duration::from_secs(20)).unwrap();
                        here.wait();
                        let done = match i {
                            0 => db.execute("insert into t values (2, null)", []).map(drop),
                            _ => db.query_row("select count(*) from t", [], |_| Ok(())),
                        };
                        (done, db)
                    })
                });
                // The last one that is closed takes the log away.
                let uses = uses.map(|uses| uses.join().unwrap());
                uses.map(|(done, _)| done)
            });
            assert_eq!(said, [Ok(()), Ok(()), Ok(())]);
        }
    }

    #[test]
    fn a_file_that_may_only_be_read_is_opened_to_read() {
        use std::os::unix::fs::PermissionsExt;
        let folders = Folders::new("reads");
        let path = folders.at("app/a.db");
        drop(database(&path, "delete"));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).unwrap();
        // SAFETY: only asks who runs this, as root may write anything.
        let is_root = unsafe { libc::geteuid() } == 0;
        let db = Connection::open(&path).unwrap();
        assert_eq!(rows(&db, "t"), Ok(1));
        assert_eq!(db.is_readonly("main"), Ok(!is_root));
    }

    #[test]
    fn a_folder_that_moves_at_the_last_moment_keeps_its_journal() {
        // Attack round 46: two folders were swapped between the look at where
        // a database is and the opening of its journal or its log, whose name
        // was that of the other one's then. Rows were lost in both, or in the
        // wrong one.
        for mode in ["delete", "wal"] {
            let folders = Folders::new("swap");
            std::fs::create_dir(folders.at("next")).unwrap();
            let paths = ["app", "next"].map(|folder| folders.at(folder).join("a.db"));
            for path in &paths {
                drop(database(path, mode));
            }
            let swap = {
                let [app, next, between] = ["app", "next", "between"].map(|at| folders.at(at));
                move || {
                    std::fs::rename(&app, &between).unwrap();
                    std::fs::rename(&next, &app).unwrap();
                    std::fs::rename(&between, &next).unwrap();
                }
            };
            let (mut told, mut swaps) = ([vec![1], vec![1]], 0);
            // The first looks also open the log and its memory.
            for turn in 0..64 {
                let dbs = paths.each_ref().map(|path| database_at(path));
                for (i, n) in [(0, 2 * turn), (1, 2 * turn), (0, 2 * turn + 1)] {
                    // The other one is in a transaction, with a journal.
                    let other = &dbs[1 - i];
                    (other.execute_batch("begin; update t set more = zeroblob(9000)")).unwrap();
                    // At another of the looks each time.
                    let (swap_now, mut left) = (swap.clone(), turn % 8);
                    let swapped = std::rc::Rc::new(std::cell::Cell::new(false));
                    let was = swapped.clone();
                    held::does_between(Some(Box::new(move || {
                        if left == 0 {
                            swap_now();
                            was.set(true);
                        }
                        left -= 1;
                    })));
                    let n = 10 + n;
                    if (dbs[i].execute("insert into t values (?, null)", [n])).is_ok() {
                        told[i].push(n);
                    }
                    held::does_between(None);
                    if swapped.get() {
                        swaps += 1;
                        swap();
                    }
                    other.execute_batch("rollback").unwrap();
                }
            }
            assert!(swaps > 10, "{mode}: {swaps}");
            for (path, told) in paths.iter().zip(told) {
                let db = database_at(path);
                is_whole(&db);
                let mut asks = db.prepare("select n from t order by n").unwrap();
                let has = asks.query_map([], |row| row.get(0)).unwrap();
                let has: Vec<i64> = has.map(Result::unwrap).collect();
                assert_eq!(has, told, "{mode}");
                assert!(told.len() > 20, "{mode}");
            }
        }
    }

    #[test]
    #[cfg(target_vendor = "apple")]
    fn a_disk_that_came_back_has_other_files_with_the_same_numbers() {
        // Attack round 46: SQLite knew a file by its number, and took the one
        // that is there now for the one that it has open on the disk that is
        // gone. It thought that it had locks on it, and another program wrote
        // at the same time.
        for (mode, writes) in [("delete", true), ("delete", false), ("wal", true)] {
            let folders = Folders::new("gone");
            let path = folders.at("app/a.db");
            let old = database(&path, mode);
            let holds = "begin immediate; insert into t values (2, null)";
            old.execute_batch(if writes { holds } else { "begin immediate" })
                .unwrap();
            for end in ["", "-wal", "-shm", "-journal"] {
                let file = folders.at(&format!("app/a.db{end}"));
                if file.exists() {
                    held::loses_the_disk_of(&file);
                }
            }
            let new = database_at(&path);
            new.execute_batch(holds).unwrap();
            // A further one has the same file as the last one.
            let further = database_at(&path);
            further.busy_timeout(std::time::Duration::ZERO).unwrap();
            assert!(further.execute_batch(holds).is_err(), "{mode}");
            assert_eq!(rows(&further, "t"), Ok(1), "{mode}");
            // What the lost one does is nothing to them.
            let beside = folders.at(if mode == "wal" {
                "app/a.db-wal"
            } else {
                "app/a.db-journal"
            });
            let before = std::fs::read(&beside).unwrap();
            assert!(old
                .execute_batch("insert into t values (3, null); commit")
                .is_err());
            drop(old);
            assert_eq!(std::fs::read(&beside).unwrap(), before, "{mode}");
            assert!(further.execute_batch(holds).is_err(), "{mode}");
            new.execute_batch("commit").unwrap();
            assert_eq!(rows(&further, "t"), Ok(2), "{mode}");
            drop((new, further));
            let db = database_at(&path);
            is_whole(&db);
            assert_eq!(rows(&db, "t"), Ok(2), "{mode}");
        }
    }

    fn with_system(path: &Path, system: &str) -> rusqlite::Result<Connection> {
        Connection::open(format!("file:{}?vfs={system}", path.display()))
    }

    #[test]
    fn a_way_to_lock_by_name_is_not_there() {
        // Attack round 42: `?vfs=unix-proxy` ended the program.
        let folders = Folders::new("away");
        for system in ["unix-dotfile", "unix-afp", "unix-proxy"] {
            let refused = with_system(&folders.at("app/a.db"), system).unwrap_err();
            assert!(refused.to_string().contains("no such vfs"), "{refused}");
        }
    }

    #[test]
    fn each_way_to_lock_sees_that_a_database_moved() {
        // Attack round 42: SQLite says of a file without locks, or with those
        // of `flock`, that it has not. A read played the journal of the next
        // database back into it.
        let systems: &[&str] = if cfg!(target_os = "macos") {
            &["unix", "unix-none", "unix-excl", "unix-flock", "unix-posix"]
        } else {
            &["unix", "unix-none", "unix-excl"]
        };
        for system in systems {
            let folders = Folders::new("ways");
            drop(database(&folders.at("app/a.db"), "delete"));
            let db = with_system(&folders.at("app/a.db"), system).unwrap();
            assert_eq!(rows(&db, "t"), Ok(1));
            let other = folders.replaced("delete");
            assert_eq!(rows(&db, "t"), Err(MOVED), "{system}");
            other.execute_batch("commit").unwrap();
            assert_eq!(rows(&other, "t"), Ok(50), "{system}");
        }
    }

    #[test]
    fn a_crate_may_give_the_file_functions_of_its_own() {
        // Attack round 42: a file system of a crate that changes one function
        // of an open database, in a copy of its table, crashed the program.
        let folders = Folders::new("table");
        let db = database(&folders.at("app/a.db"), "wal");
        let mut file: *mut sqlite3_file = std::ptr::null_mut();
        // SAFETY: an open connection; SQLite writes one pointer. The table
        // stays longer than the file is open.
        unsafe {
            let asks = ffi::SQLITE_FCNTL_FILE_POINTER;
            let to = (&raw mut file).cast();
            ffi::sqlite3_file_control(db.handle(), c"main".as_ptr(), asks, to);
            (*file).pMethods = Box::leak(Box::new(*(*file).pMethods));
        }
        db.execute_batch("insert into t values (2, null); pragma journal_mode = delete")
            .unwrap();
        assert_eq!(rows(&db, "t"), Ok(2));
        let fd = descriptor(file).unwrap();
        assert!(all().files.contains_key(&fd));
        let name = all().files[&fd].at.name.clone();
        drop(db);
        assert!(!all().files.values().any(|main| main.at.name == name));
    }

    #[test]
    fn what_a_connection_left_is_not_that_of_the_next_one() {
        // Attack round 43: SQLite closes a log, and its database only later as
        // another connection has locks on that. What was known of the log was
        // for the thread, and the next connection, of a database in the same
        // place, deletes a log there that nobody has open: the first one was
        // emptied for it.
        let folders = Folders::new("next");
        let first = database(&folders.at("app/a.db"), "wal");
        let second = Connection::open(folders.at("app/a.db")).unwrap();
        assert_eq!(rows(&second, "t"), Ok(1));
        // A log that somebody left beside a database that is not there.
        drop(folders.replaced("wal"));
        let log = folders.at("app/a.db-wal");
        let other = Connection::open(folders.at("app/a.db")).unwrap();
        other
            .execute_batch("pragma wal_autocheckpoint = 0; insert into t values (-1, null)")
            .unwrap();
        let stale = std::fs::read(&log).unwrap();
        drop(other);
        for left in std::fs::read_dir(folders.at("app")).unwrap() {
            std::fs::remove_file(left.unwrap().path()).unwrap();
        }
        std::fs::write(&log, stale).unwrap();
        let next = Connection::open(folders.at("app/a.db")).unwrap();
        drop(first);
        next.execute_batch("begin immediate; create table t (n integer, more blob); commit")
            .unwrap();
        assert!(std::fs::metadata(folders.at("old/a.db-wal")).unwrap().len() > 0);
        assert_eq!(rows(&next, "t"), Ok(0));
        drop(next);
        drop(second);
        let old = database_at(&folders.at("old/a.db"));
        is_whole(&old);
        assert_eq!(rows(&old, "t"), Ok(1));
    }

    #[test]
    fn a_name_of_a_crate_for_the_same_file_is_known_by_its_text() {
        // Attack round 43: a file system of a crate may copy what SQLite gives.
        let folders = Folders::new("copied");
        let db = database(&folders.at("app/a.db"), "delete");
        let name = |end: &str| {
            let path = folders.at("app/a.db").display().to_string() + end;
            std::ffi::CString::new(path).unwrap()
        };
        let (journal, log) = (name("-journal"), name("-wal"));
        assert!(!is_astray(&journal, true));
        let other = folders.replaced("delete");
        // Two have this name here now, and one of them is there.
        assert!(!is_astray(&journal, true));
        other.execute_batch("commit").unwrap();
        drop(other);
        assert!(is_astray(&journal, true) && is_astray(&log, true));
        assert!(!is_astray(&name(""), true));
        // It may be read: see the next test.
        assert!(!is_astray(&journal, false));
        drop(db);
        assert!(!is_astray(&journal, true));
    }

    /// A file system as a crate makes it: SQLite's own, with some functions in
    /// the place of its. They call those with what SQLite gave them.
    fn of_a_crate(name: &'static CStr, change: fn(&mut sqlite3_vfs)) {
        // SAFETY: SQLite's own file system, copied; the copy stays. A second
        // one of a name takes the place of the first.
        unsafe {
            let mut system = *ffi::sqlite3_vfs_find(c"unix".as_ptr());
            system.zName = name.as_ptr();
            system.pNext = std::ptr::null_mut();
            change(&mut system);
            ffi::sqlite3_vfs_register(Box::leak(Box::new(system)), 0);
        }
    }

    /// Opens a file at one place and moves it to where SQLite wants it.
    unsafe extern "C" fn open_moved(
        system: *mut sqlite3_vfs,
        name: sqlite3_filename,
        file: *mut sqlite3_file,
        flags: c_int,
        opened: *mut c_int,
    ) -> c_int {
        // SAFETY: room for a file, which is none before it is opened; what
        // SQLite has in it may be moved.
        unsafe {
            let words = (*system).szOsFile as usize / size_of::<u64>();
            let mut first = vec![0u64; words];
            let code = open_beside(system, name, first.as_mut_ptr().cast(), flags, opened);
            first.as_ptr().copy_to(file.cast(), words);
            code
        }
    }

    #[test]
    fn a_file_that_a_crate_moves_in_memory_is_still_known() {
        // Attack round 44: SQLite's extension `appendvfs` does so. The file was
        // never closed, a log could not be used, and names were read that
        // SQLite had given back.
        let folders = Folders::new("moved");
        of_a_crate(c"test-moved", |system| system.xOpen = Some(open_moved));
        for mode in ["delete", "wal"] {
            drop(database(&folders.at("app/a.db"), mode));
            let db = with_system(&folders.at("app/a.db"), "test-moved").unwrap();
            db.execute_batch("insert into t values (2, null)").unwrap();
            assert_eq!(rows(&db, "t"), Ok(2), "{mode}");
            let other = folders.replaced(mode);
            let code = rows(&db, "t");
            // With a log it goes on in what it has open.
            let goes_on = if mode == "wal" { Ok(2) } else { Err(MOVED) };
            assert_eq!(code, goes_on, "{mode}");
            other.execute_batch("commit").unwrap();
            assert_eq!(rows(&other, "t"), Ok(50), "{mode}");
            drop(other);
            let is = |main: &&Main| main.at.name.to_bytes().starts_with(folders.bytes());
            let fd = all()
                .files
                .iter()
                .find(|(_, main)| is(main))
                .map(|(fd, _)| *fd);
            let meta = std::fs::metadata(folders.at("old/a.db")).unwrap();
            assert!(is_open_as(fd.unwrap(), &meta), "{mode}");
            drop(db);
            assert!(!is_open_as(fd.unwrap(), &meta), "{mode}");
            assert!(!all().files.values().any(|main| is(&main)), "{mode}");
            let old = database_at(&folders.at("old/a.db"));
            is_whole(&old);
            assert_eq!(rows(&old, "t"), Ok(2), "{mode}");
            drop(old);
            for folder in ["app", "old"] {
                std::fs::remove_dir_all(folders.at(folder)).unwrap();
            }
            std::fs::create_dir(folders.at("app")).unwrap();
        }
    }

    /// Whether `fd` is the file that `meta` is of.
    fn is_open_as(fd: c_int, meta: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        let mut now = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: room for what the system writes, which is whole if it gives 0.
        unsafe { libc::fstat(fd, now.as_mut_ptr()) == 0 && (*now.as_ptr()).st_ino == meta.ino() }
    }

    /// Opens a database a second time for a moment, by the same name.
    unsafe extern "C" fn open_twice(
        system: *mut sqlite3_vfs,
        name: sqlite3_filename,
        file: *mut sqlite3_file,
        flags: c_int,
        opened: *mut c_int,
    ) -> c_int {
        // SAFETY: as in `open_moved`; the second one is closed here.
        unsafe {
            let code = open_beside(system, name, file, flags, opened);
            if code == ffi::SQLITE_OK && flags & ffi::SQLITE_OPEN_MAIN_DB != 0 {
                let mut second = vec![0u64; (*system).szOsFile as usize / size_of::<u64>()];
                let second: *mut sqlite3_file = second.as_mut_ptr().cast();
                if open_beside(system, name, second, flags, opened) == ffi::SQLITE_OK {
                    (*(*second).pMethods).xClose.unwrap()(second);
                }
            }
            code
        }
    }

    #[test]
    fn a_file_that_a_crate_opens_twice_by_one_name_is_known_until_both_are_closed() {
        // Attack round 44: the first one that was closed took the names of the
        // other away. A database that was in its place got the error of one
        // that had moved and had the same name.
        let folders = Folders::new("twice");
        of_a_crate(c"test-twice", |system| system.xOpen = Some(open_twice));
        drop(database(&folders.at("app/a.db"), "delete"));
        let old = with_system(&folders.at("app/a.db"), "test-twice").unwrap();
        assert_eq!(rows(&old, "t"), Ok(1));
        drop(folders.replaced("delete"));
        let new = with_system(&folders.at("app/a.db"), "test-twice").unwrap();
        new.execute_batch("insert into t values (2, null)").unwrap();
        assert_eq!(rows(&new, "t"), Ok(2));
        assert_eq!(rows(&old, "t"), Err(MOVED));
        new.execute_batch("begin; insert into t values (3, null)")
            .unwrap();
        assert!(old.execute_batch("insert into t values (4, null)").is_err());
        drop(old);
        assert!(folders.at("app/a.db-journal").exists());
        new.execute_batch("rollback").unwrap();
        assert_eq!(rows(&new, "t"), Ok(2));
    }

    /// Copies the folder before the file is deleted that holds a transaction
    /// over several databases together, as if the program ended there.
    unsafe extern "C" fn delete_after_a_copy(
        system: *mut sqlite3_vfs,
        name: *const c_char,
        sync: c_int,
    ) -> c_int {
        use std::os::unix::ffi::OsStrExt;
        // SAFETY: SQLite's own arguments.
        let text = unsafe { CStr::from_ptr(name) }.to_bytes();
        if text.windows(3).any(|part| part == b"-mj") {
            let from = Path::new(std::ffi::OsStr::from_bytes(text))
                .parent()
                .unwrap();
            let to = from.with_file_name("crash");
            std::fs::create_dir(&to).unwrap();
            for file in std::fs::read_dir(from).unwrap() {
                let file = file.unwrap();
                std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
            }
        }
        // SAFETY: as above.
        unsafe { delete_beside(system, name, sync) }
    }

    #[test]
    fn a_transaction_over_two_databases_is_taken_back_beside_one_that_moved() {
        // Attack round 44: SQLite reads the journals of both by the names that
        // it finds in a file. That of the second was taken for one of an old
        // connection, and the first answer was an error.
        let folders = Folders::new("super");
        of_a_crate(c"test-copies", |system| {
            system.xDelete = Some(delete_after_a_copy)
        });
        let (a, b) = (folders.at("app/a.db"), folders.at("app/b.db"));
        drop((database(&a, "delete"), database(&b, "delete")));
        let db = with_system(&a, "test-copies").unwrap();
        db.execute_batch(&format!(
            "attach '{}' as b; begin; insert into t values (2, null);
             insert into b.t values (2, null); commit",
            b.display()
        ))
        .unwrap();
        drop(db);
        let old = database_at(&b);
        assert_eq!(rows(&old, "t"), Ok(2));
        std::fs::rename(folders.at("app"), folders.at("old")).unwrap();
        std::fs::rename(folders.at("crash"), folders.at("app")).unwrap();
        assert!(folders.at("app/b.db-journal").exists());
        for at in [a, b] {
            let db = database_at(&at);
            assert_eq!(rows(&db, "t"), Ok(1), "{}", at.display());
            is_whole(&db);
        }
        assert_eq!(rows(&old, "t"), Err(MOVED));
        assert_eq!(std::fs::read_dir(folders.at("app")).unwrap().count(), 2);
    }

    #[test]
    fn a_connection_that_ends_with_its_thread_takes_its_journal_away() {
        // Attack round 43: the database alone got another name, and its
        // journal stayed for the next one of the old name.
        thread_local! {
            static DB: std::cell::RefCell<Option<Connection>> =
                const { std::cell::RefCell::new(None) };
        }
        let folders = Folders::new("own");
        drop(database(&folders.at("app/a.db"), "delete"));
        let (app, moved) = (folders.at("app/a.db"), folders.at("app/b.db"));
        let begun = "pragma cache_size = 1; pragma cache_spill = 1; begin;
            with recursive c(n) as (select 2 union all select n + 1 from c where n < 50)
            insert into t select n, zeroblob(3000) from c";
        let thread = std::thread::spawn(move || {
            DB.with(|db| {
                let mine = Connection::open(&app).unwrap();
                mine.execute_batch(begun).unwrap();
                *db.borrow_mut() = Some(mine);
            });
            std::fs::rename(app, moved).unwrap();
        });
        thread.join().unwrap();
        assert!(!folders.at("app/a.db-journal").exists());
        let db = database_at(&folders.at("app/b.db"));
        is_whole(&db);
        assert_eq!(rows(&db, "t"), Ok(1));
    }

    #[test]
    fn a_connection_that_ends_with_its_thread_leaves_the_memory_of_another_database() {
        // Attack round 42: a crate has its connection in a `thread_local!`.
        // What the runtime had there to delete the file by was gone by then,
        // and it was deleted by the name.
        thread_local! {
            static DB: std::cell::RefCell<Option<Connection>> =
                const { std::cell::RefCell::new(None) };
        }
        let folders = Folders::new("thread");
        let first = database(&folders.at("app/a.db"), "wal");
        let link = |to: &str| {
            let _ = std::fs::remove_file(folders.at("app"));
            std::os::unix::fs::symlink(folders.at(to), folders.at("app")).unwrap();
        };
        std::fs::rename(folders.at("app"), folders.at("v1")).unwrap();
        link("v1");
        std::fs::create_dir(folders.at("v2")).unwrap();
        let (to_thread, goes_on) = std::sync::mpsc::channel::<()>();
        let (to_test, is_open) = std::sync::mpsc::channel();
        let (warm, app) = (folders.at("warm.db"), folders.at("app/a.db"));
        // A `join` waits until what the thread has of its own is gone too.
        let thread = std::thread::spawn(move || {
            // Its own things first, and then those of the runtime.
            DB.with(|db| {
                drop(database(&warm, "wal"));
                let second = Connection::open(app).unwrap();
                assert_eq!(rows(&second, "t"), Ok(1));
                *db.borrow_mut() = Some(second);
            });
            to_test.send(()).unwrap();
            let _ = goes_on.recv();
        });
        is_open.recv().unwrap();
        link("v2");
        let other = database(&folders.at("app/a.db"), "wal");
        drop(first);
        drop(to_thread);
        thread.join().unwrap();
        assert!(folders.at("v2/a.db-shm").exists());
        assert_eq!(rows(&other, "t"), Ok(1));
    }

    #[test]
    fn a_log_is_opened_only_beside_its_database() {
        // A connection that has not read yet has no log open.
        let folders = Folders::new("first");
        drop(database(&folders.at("app/a.db"), "wal"));
        let db = database_at(&folders.at("app/a.db"));
        let other = folders.replaced("wal");
        other.execute_batch("commit").unwrap();
        assert_eq!(rows(&db, "t"), Err(MOVED));
        drop(db);
        assert_eq!(rows(&other, "t"), Ok(50));
        for beside in ["app/a.db-wal", "app/a.db-shm"] {
            assert!(folders.at(beside).exists(), "{beside}");
        }
    }
}
