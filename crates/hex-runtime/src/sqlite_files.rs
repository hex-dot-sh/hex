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
use std::sync::{LazyLock, Mutex, MutexGuard, Once, OnceLock};

use rusqlite::ffi::{self, sqlite3_file, sqlite3_filename, sqlite3_io_methods, sqlite3_vfs};

use crate::held::unix::{self as held, What};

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
/// with the third when it is asked for by this name; what it does is there by
/// `pragma lock_proxy_file` of macOS.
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
                #[cfg(target_vendor = "apple")]
                {
                    type Cuts = unsafe extern "C" fn(c_int, libc::off_t) -> c_int;
                    let cut = std::mem::transmute::<Cuts, Any>(held::ftruncate);
                    set(system, c"ftruncate".as_ptr(), Some(cut));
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
    beside: [usize; 2],
}

/// Where a database is.
#[derive(Clone, Copy)]
struct Place {
    /// Its name as SQLite opened it, there as long as the file is open.
    name: *const c_char,
    /// The file that had the name then, if it is one.
    id: Option<held::Id>,
}

// SAFETY: the name is only read by the thread that has the connection, which
// is the one that asks.
unsafe impl Send for Place {}

impl Place {
    /// Whether the file has another name now, or none.
    ///
    /// Not as SQLite says it, which looks only at the number of a file and not
    /// on which disk it is, and says no for `unix-none` and `unix-flock`.
    ///
    /// # Safety
    ///
    /// The file is open, and this thread has its connection.
    unsafe fn has_moved(self) -> bool {
        // SAFETY: as above.
        let now = || held::id_at(unsafe { CStr::from_ptr(self.name) });
        self.id.is_some_and(|id| now() != Some(id))
    }
}

struct Beside {
    /// The database, by where SQLite has the file.
    of: usize,
    /// Whether it is that of the log.
    log: bool,
    name: *const c_char,
}

// SAFETY: a name is there until `close_main` takes it out of `All`.
unsafe impl Send for Beside {}

#[derive(Default)]
struct All {
    /// The open databases, by where SQLite has the file.
    files: HashMap<usize, Main>,
    /// The names of their journals and of their logs, by where SQLite has
    /// them: it has both as long as it has the file open, and gives these very
    /// texts to the functions here.
    beside: HashMap<usize, Beside>,
    /// What an open database gets, for each of SQLite's own by its address:
    /// that one, but for four functions.
    tables: HashMap<usize, &'static sqlite3_io_methods>,
}

static ALL: LazyLock<Mutex<All>> = LazyLock::new(Mutex::default);

fn all() -> MutexGuard<'static, All> {
    ALL.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a connection gets that asks for a file beside a database that is not
/// where it was.
const MOVED: c_int = ffi::SQLITE_READONLY_DBMOVED;

/// Whether `name` is of the journal or the log of an open database whose file
/// has another name now, or none.
fn is_astray(name: *const c_char) -> bool {
    is_astray_as(name, |_| true)
}

/// As [`is_astray`], if `which` takes the name: whether it is of a log.
fn is_astray_as(name: *const c_char, which: impl Fn(bool) -> bool) -> bool {
    let all = all();
    let at = |beside: &Beside| Some(all.files.get(&beside.of)?.at);
    if let Some(beside) = all.beside.get(&name.addr()) {
        let at = at(beside).filter(|_| which(beside.log));
        drop(all);
        // SAFETY: open, as the names are there, and this thread has it.
        return at.is_some_and(|at| unsafe { at.has_moved() });
    }
    // A file system of a crate may have names of its own for the same files.
    // SAFETY: a name that SQLite or a crate gives, and those of databases that
    // are open until the lock is free.
    unsafe {
        let text = CStr::from_ptr(name);
        let is = |beside: &&Beside| which(beside.log) && CStr::from_ptr(beside.name) == text;
        let mut of = all.beside.values().filter(is).filter_map(at).peekable();
        of.peek().is_some() && of.all(|at| at.has_moved())
    }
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
        _ if flags & (ffi::SQLITE_OPEN_MAIN_JOURNAL | ffi::SQLITE_OPEN_WAL) != 0 => Some(What::Log),
        _ => None,
    };
    if what == Some(What::Log) && is_astray(name) {
        // SAFETY: room for a file, which SQLite then knows is not open.
        unsafe { (*file).pMethods = std::ptr::null() };
        return MOVED;
    }
    // What has a name that nobody takes away again is not remembered.
    let what = what.filter(|what| *what != What::Log || is_known(name));
    // SAFETY: SQLite's own arguments, for its own function.
    let (code, id) = held::opening(what, || unsafe {
        (theirs().open)(system, name, file, flags, opened)
    });
    if code == ffi::SQLITE_OK && what == Some(What::Database) && !name.is_null() {
        // SAFETY: open now, and this is the name of a database, beside which
        // SQLite has the two others.
        unsafe {
            if let Some(theirs) = (*file).pMethods.as_ref() {
                let journal = ffi::sqlite3_filename_journal(name);
                let log = ffi::sqlite3_filename_wal(name);
                // SQLite takes one that it has open already if that has the
                // name now.
                let id = id.or_else(|| held::id_at(CStr::from_ptr(name)));
                let mut all = all();
                let main = Main {
                    theirs,
                    at: Place { name, id },
                    shares: false,
                    beside: [journal.addr(), log.addr()],
                };
                all.files.insert(file.addr(), main);
                for (name, log) in [(journal, false), (log, true)] {
                    let of = file.addr();
                    all.beside.insert(name.addr(), Beside { of, log, name });
                }
                (*file).pMethods = all.table_for(theirs);
            }
        }
    }
    code
}

impl All {
    /// `theirs` with the functions here in the place of four; made once.
    fn table_for(&mut self, theirs: &'static sqlite3_io_methods) -> &'static sqlite3_io_methods {
        let at = std::ptr::from_ref(theirs).addr();
        self.tables.entry(at).or_insert_with(|| {
            let mut ours = *theirs;
            ours.xClose = theirs.xClose.and(Some(close_main));
            ours.xShmMap = theirs.xShmMap.and(Some(share));
            ours.xShmUnmap = theirs.xShmUnmap.and(Some(unshare));
            ours.xFileControl = theirs.xFileControl.and(Some(control));
            Box::leak(Box::new(ours))
        })
    }
}

/// SQLite's own functions for an open database, and where that is. By the
/// file and not by the table it has: a crate may have given it a copy of that
/// with functions of its own.
fn known(file: *mut sqlite3_file) -> Option<(&'static sqlite3_io_methods, Place)> {
    let all = all();
    let main = all.files.get(&file.addr())?;
    Some((main.theirs, main.at))
}

/// `xClose` for SQLite, of a database.
unsafe extern "C" fn close_main(file: *mut sqlite3_file) -> c_int {
    let main = {
        let mut all = all();
        let main = all.files.remove(&file.addr());
        for name in main.iter().flat_map(|main| main.beside) {
            all.beside.remove(&name);
        }
        main
    };
    let Some(Main { theirs, beside, .. }) = main else {
        return ffi::SQLITE_OK;
    };
    held::forget(beside);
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
            // `pragma lock_proxy_file` of macOS: SQLite gives the file other
            // functions, and it was no longer seen here when it was closed.
            ffi::SQLITE_FCNTL_SET_LOCKPROXYFILE => {
                (*file).pMethods = theirs;
                let code = control(file, asks, with);
                if let Some(theirs) = (*file).pMethods.as_ref() {
                    let mut all = all();
                    if let Some(main) = all.files.get_mut(&file.addr()) {
                        main.theirs = theirs;
                    }
                    (*file).pMethods = all.table_for(theirs);
                }
                code
            }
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
    let main = {
        let all = all();
        let main = all.files.get(&file.addr());
        main.and_then(|main| Some((main.theirs.xShmMap?, main.at, !main.shares)))
    };
    let Some((map, place, first)) = main else {
        return ffi::SQLITE_IOERR;
    };
    // SAFETY: as in `control`.
    unsafe {
        if first && place.has_moved() {
            // After one of `SQLITE_READONLY` SQLite takes the memory for one
            // that it may not write, also when the file is back.
            return ffi::SQLITE_CANTOPEN;
        }
        let (code, _) = held::opening(Some(What::Shared), || map(file, region, size, extend, at));
        if first && code == ffi::SQLITE_OK {
            has_shared(file, true);
        }
        code
    }
}

fn has_shared(file: *mut sqlite3_file, shares: bool) {
    if let Some(main) = all().files.get_mut(&file.addr()) {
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
    // What it had open itself is emptied in place of it.
    if is_astray(name) && !held::has_left(name) {
        return MOVED;
    }
    // SAFETY: SQLite's own arguments, for its own function.
    unsafe { (theirs().delete)(system, name, sync) }
}

/// `xAccess` for SQLite. Each time it reads a database without a log, it
/// first looks for a journal that a program left that came to its end in a
/// transaction; where that of a file is that has moved, nobody knows. It
/// looks for a log right after that, and then opens it or deletes it.
unsafe extern "C" fn look_beside(
    system: *mut sqlite3_vfs,
    name: *const c_char,
    flags: c_int,
    is_there: *mut c_int,
) -> c_int {
    if is_astray_as(name, |log| !log) {
        return MOVED;
    }
    // SAFETY: as in `delete_beside`.
    unsafe { (theirs().access)(system, name, flags, is_there) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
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
    fn a_database_with_another_way_to_lock_is_still_seen() {
        let folders = Folders::new("proxy");
        let path = folders.at("app/a.db");
        drop(database(&path, "delete"));
        let db = database_at(&path);
        let proxy = folders.at("app/locks");
        let asked = format!("pragma lock_proxy_file = '{}'", proxy.display());
        db.execute_batch(&asked).unwrap();
        assert_eq!(rows(&db, "t"), Ok(1));
        let mut file: *mut sqlite3_file = std::ptr::null_mut();
        // SAFETY: an open connection; SQLite writes one pointer.
        let functions = unsafe {
            let asks = ffi::SQLITE_FCNTL_FILE_POINTER;
            let to = (&raw mut file).cast();
            ffi::sqlite3_file_control(db.handle(), c"main".as_ptr(), asks, to);
            (*file).pMethods
        };
        let is_ours = |table: &&sqlite3_io_methods| std::ptr::eq(*table, functions);
        assert!(all().tables.values().any(is_ours));
        db.execute_batch("insert into t values (2, null)").unwrap();
    }

    #[test]
    fn the_shared_memory_is_opened_only_beside_its_database() {
        // Also when the connection had a log before, and left it.
        let folders = Folders::new("again");
        let db = database(&folders.at("app/a.db"), "wal");
        db.execute_batch("pragma journal_mode = delete; pragma journal_mode = wal")
            .unwrap();
        let shares = |db: &Connection| {
            let id = held::id_at(&std::ffi::CString::new(db.path().unwrap()).unwrap());
            let all = all();
            let main = all.files.values().find(|main| main.at.id == id);
            main.unwrap().shares
        };
        assert!(!shares(&db));
        assert_eq!(rows(&db, "t"), Ok(1));
        assert!(shares(&db));
        db.execute_batch("pragma journal_mode = delete").unwrap();
        assert!(!shares(&db));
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
        drop(db);
        assert!(!all().files.contains_key(&file.addr()));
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
        assert!(!is_astray(journal.as_ptr()));
        let other = folders.replaced("delete");
        // Two have this name here now, and one of them is there.
        assert!(!is_astray(journal.as_ptr()));
        other.execute_batch("commit").unwrap();
        drop(other);
        assert!(is_astray(journal.as_ptr()) && is_astray(log.as_ptr()));
        assert!(!is_astray(name("").as_ptr()));
        drop(db);
        assert!(!is_astray(journal.as_ptr()));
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
