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
use std::ffi::{c_char, c_int, c_void};
use std::sync::{LazyLock, Mutex, MutexGuard, Once, OnceLock};

use rusqlite::ffi::{self, sqlite3_file, sqlite3_filename, sqlite3_io_methods, sqlite3_vfs};

use crate::held::unix as held;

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
const SYSTEMS: [&std::ffi::CStr; 9] = [
    c"unix",
    c"unix-excl",
    c"unix-none",
    c"unix-dotfile",
    c"unix-posix",
    c"unix-flock",
    c"unix-afp",
    c"unix-nfs",
    c"unix-proxy",
];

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
        // file that they have not seen opened.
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
    file: *mut sqlite3_file,
    /// Whether the name is that of the log.
    log: bool,
    /// Whether it has the memory that connections with a log share.
    shares: bool,
}

// SAFETY: the file is only used by the thread that has its connection, which
// is the one that asks with its names.
unsafe impl Send for Main {}

/// The functions of an open database: SQLite's, but for three.
#[repr(C)]
struct Methods {
    ours: sqlite3_io_methods,
    theirs: &'static sqlite3_io_methods,
}

#[derive(Default)]
struct All {
    /// The open databases by where SQLite has the names of their journal and
    /// of their log: it has both as long as it has the file open, and gives
    /// these very texts to the functions here.
    names: HashMap<usize, Main>,
    /// For each of SQLite's own, by its address.
    methods: HashMap<usize, &'static Methods>,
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

/// As [`is_astray`], for the names that `which` takes.
fn is_astray_as(name: *const c_char, which: impl FnOnce(&Main) -> bool) -> bool {
    let file = {
        let all = all();
        let main = all.names.get(&name.addr());
        main.filter(|main| which(main)).map(|main| main.file)
    };
    // SAFETY: open, as the names are there, and this thread has it.
    file.is_some_and(|file| unsafe { has_moved(file) })
}

/// Whether the file has another name now than it was opened with, or none.
///
/// # Safety
///
/// `file` is one that SQLite has open, and this thread has its connection.
unsafe fn has_moved(file: *mut sqlite3_file) -> bool {
    let mut moved: c_int = 0;
    // SAFETY: as above; SQLite writes one number.
    unsafe {
        if let Some(control) = (*file).pMethods.as_ref().and_then(|m| m.xFileControl) {
            let moved = (&raw mut moved).cast::<c_void>();
            control(file, ffi::SQLITE_FCNTL_HAS_MOVED, moved);
        }
    }
    moved != 0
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
    if flags & (ffi::SQLITE_OPEN_MAIN_JOURNAL | ffi::SQLITE_OPEN_WAL) != 0 && is_astray(name) {
        // SAFETY: room for a file, which SQLite then knows is not open.
        unsafe { (*file).pMethods = std::ptr::null() };
        return MOVED;
    }
    // SAFETY: SQLite's own arguments, for its own function.
    let code = unsafe { (theirs().open)(system, name, file, flags, opened) };
    if code == ffi::SQLITE_OK && flags & ffi::SQLITE_OPEN_MAIN_DB != 0 && !name.is_null() {
        // SAFETY: open now, and this is the name of a database, beside which
        // SQLite has the two others.
        unsafe {
            if let Some(methods) = (*file).pMethods.as_ref() {
                let journal = ffi::sqlite3_filename_journal(name);
                let log = ffi::sqlite3_filename_wal(name);
                let mut all = all();
                for (name, log) in [(journal, false), (log, true)] {
                    let shares = false;
                    all.names.insert(name.addr(), Main { file, log, shares });
                }
                (*file).pMethods = &raw const methods_for(&mut all, methods).ours;
            }
        }
    }
    code
}

/// `theirs` with the functions here in the place of three; made once.
fn methods_for(all: &mut All, theirs: &'static sqlite3_io_methods) -> &'static Methods {
    let at = std::ptr::from_ref(theirs).addr();
    all.methods.entry(at).or_insert_with(|| {
        let mut ours = *theirs;
        ours.xClose = theirs.xClose.and(Some(close_main));
        ours.xShmMap = theirs.xShmMap.and(Some(share));
        ours.xFileControl = theirs.xFileControl.and(Some(control));
        Box::leak(Box::new(Methods { ours, theirs }))
    })
}

/// SQLite's own functions for the open database `file`.
///
/// # Safety
///
/// `file` has the functions that [`open_beside`] gave it.
unsafe fn theirs_of(file: *mut sqlite3_file) -> &'static sqlite3_io_methods {
    // SAFETY: they are the first part of a `Methods`, which stays.
    unsafe { (*(*file).pMethods.cast::<Methods>()).theirs }
}

/// `xClose` for SQLite, of a database.
unsafe extern "C" fn close_main(file: *mut sqlite3_file) -> c_int {
    all().names.retain(|_, main| main.file != file);
    // SAFETY: only [`open_beside`] gives a file this function; it is there
    // when its original is.
    unsafe {
        let theirs = theirs_of(file);
        (*file).pMethods = theirs;
        theirs.xClose.map_or(ffi::SQLITE_OK, |close| close(file))
    }
}

/// `xFileControl` for SQLite, of a database.
unsafe extern "C" fn control(file: *mut sqlite3_file, asks: c_int, with: *mut c_void) -> c_int {
    // SAFETY: as in `close_main`; SQLite's own arguments.
    unsafe {
        let theirs = theirs_of(file);
        let Some(control) = theirs.xFileControl else {
            return ffi::SQLITE_NOTFOUND;
        };
        if asks != ffi::SQLITE_FCNTL_SET_LOCKPROXYFILE {
            return control(file, asks, with);
        }
        // `pragma lock_proxy_file` of macOS: SQLite gives the file other
        // functions, and it was no longer seen here when it was closed.
        (*file).pMethods = theirs;
        let code = control(file, asks, with);
        if let Some(theirs) = (*file).pMethods.as_ref() {
            (*file).pMethods = &raw const methods_for(&mut all(), theirs).ours;
        }
        code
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
    let first = (all().names.values()).any(|main| main.file == file && !main.shares);
    // SAFETY: as in `close_main`; SQLite's own arguments.
    unsafe {
        if first && has_moved(file) {
            // After one of `SQLITE_READONLY` SQLite takes the memory for one
            // that it may not write, also when the file is back.
            return ffi::SQLITE_CANTOPEN;
        }
        let Some(map) = theirs_of(file).xShmMap else {
            return ffi::SQLITE_IOERR;
        };
        let code = map(file, region, size, extend, at);
        if first && code == ffi::SQLITE_OK {
            for main in all().names.values_mut().filter(|main| main.file == file) {
                main.shares = true;
            }
        }
        code
    }
}

/// `xDelete` for SQLite.
unsafe extern "C" fn delete_beside(
    system: *mut sqlite3_vfs,
    name: *const c_char,
    sync: c_int,
) -> c_int {
    // What it closed just now is emptied in place of it.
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
    if is_astray_as(name, |main| !main.log) {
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
        let is_ours = |methods: &&Methods| std::ptr::eq(&raw const methods.ours, functions);
        assert!(all().methods.values().any(is_ours));
        db.execute_batch("insert into t values (2, null)").unwrap();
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
