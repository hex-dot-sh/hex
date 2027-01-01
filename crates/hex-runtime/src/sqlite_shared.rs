//! The one SQLite of a program, for its native crates (D473, D475).
//!
//! `hex build` leaves a crate's own SQLite out, so that two of them do not
//! undo each other's locks on a file, and has the crate call the runtime's.
//! What was apart with a SQLite for each crate stays so here:
//!
//! - A database in memory that has a name (`file:pool-0` with a shared
//!   cache, as sqlx makes one for `sqlite::memory:`) is found by that name
//!   and by the file system it was opened with. Each crate makes its names
//!   with a counter of its own, so two of them ask for the same one. So a
//!   crate opens its databases with a copy of SQLite's file system that has
//!   another name. The copy does the same with the same locks on files.
//! - SQLite is set up by [`crate::sqlite_lock`] before any other use of it,
//!   and that is safe only when no other thread uses it. So each function of
//!   such a crate waits for it ([`hex_native_ready_sqlite`]).

use std::ffi::{c_char, c_int, CStr, CString};
use std::ptr;
use std::sync::OnceLock;

use rusqlite::ffi::{self, sqlite3, sqlite3_vfs};

/// How many crates can have file systems of their own: `hex build` refuses
/// more (`hex-cli/src/names.rs`).
const CRATES: usize = 16;

/// Before a crate runs any code. A write to a pipe or a socket that nobody
/// reads is an `Err` there, as in every program in Rust, and does not end the
/// program (D487): Rust's own start sees to that, which a program in Hex does
/// not have.
#[no_mangle]
pub extern "C" fn hex_native_ready() {
    crate::system::ignore_sigpipe();
}

/// The same for a crate that uses SQLite.
#[no_mangle]
pub extern "C" fn hex_native_ready_sqlite() {
    hex_native_ready();
    #[cfg(unix)]
    crate::sqlite_lock::install();
}

/// The file system that the crate `n` opens a database with when it names
/// none (null): a copy of SQLite's own, or null for the default one if a
/// crate has put another in its place.
fn files_of(n: usize) -> *const c_char {
    /// The name of each crate's copy.
    static COPIES: [OnceLock<Option<CString>>; CRATES] = [const { OnceLock::new() }; CRATES];
    #[cfg(unix)]
    crate::sqlite_lock::watch_files();
    // SAFETY: SQLite has a list of its file systems, which stay there.
    let system = unsafe { ffi::sqlite3_vfs_find(ptr::null()) };
    if system.is_null() {
        return ptr::null();
    }
    // SAFETY: a file system of the list, which has a name for good.
    let name = unsafe { CStr::from_ptr((*system).zName) };
    // One that is not SQLite's own may be the start of something larger.
    if name != c"unix" && name != c"win32" {
        return ptr::null();
    }
    let copy = COPIES[n].get_or_init(|| {
        let name = CString::new(format!("hex-crate-{n}")).ok()?;
        // SAFETY: SQLite's own is this struct and nothing after it, whose
        // other fields never change.
        let mut copy: sqlite3_vfs = unsafe { *system };
        copy.pNext = ptr::null_mut();
        copy.zName = name.as_ptr();
        // SAFETY: the copy and its name stay for good, as SQLite needs.
        let put = unsafe { ffi::sqlite3_vfs_register(Box::into_raw(Box::new(copy)), 0) };
        (put == ffi::SQLITE_OK).then_some(name)
    });
    copy.as_ref().map_or(ptr::null(), |name| name.as_ptr())
}

macro_rules! of_each_crate {
    ($($n:literal $open:ident $open_v2:ident)*) => {
        $(
            /// `sqlite3_open` of a crate.
            ///
            /// # Safety
            ///
            /// As `sqlite3_open`.
            #[no_mangle]
            pub unsafe extern "C" fn $open(path: *const c_char, db: *mut *mut sqlite3) -> c_int {
                let flags = ffi::SQLITE_OPEN_READWRITE | ffi::SQLITE_OPEN_CREATE;
                // SAFETY: the caller's arguments, as SQLite takes them.
                unsafe { ffi::sqlite3_open_v2(path, db, flags, files_of($n)) }
            }

            /// `sqlite3_open_v2` of a crate.
            ///
            /// # Safety
            ///
            /// As `sqlite3_open_v2`.
            #[no_mangle]
            pub unsafe extern "C" fn $open_v2(
                path: *const c_char,
                db: *mut *mut sqlite3,
                flags: c_int,
                files: *const c_char,
            ) -> c_int {
                let own = files_of($n);
                let files = if files.is_null() { own } else { files };
                // SAFETY: the caller's arguments, as SQLite takes them.
                unsafe { ffi::sqlite3_open_v2(path, db, flags, files) }
            }
        )*
        const _: () = assert!([$($n),*].len() == CRATES);
    };
}

of_each_crate! {
    0 hex_sqlite3_open_0 hex_sqlite3_open_v2_0
    1 hex_sqlite3_open_1 hex_sqlite3_open_v2_1
    2 hex_sqlite3_open_2 hex_sqlite3_open_v2_2
    3 hex_sqlite3_open_3 hex_sqlite3_open_v2_3
    4 hex_sqlite3_open_4 hex_sqlite3_open_v2_4
    5 hex_sqlite3_open_5 hex_sqlite3_open_v2_5
    6 hex_sqlite3_open_6 hex_sqlite3_open_v2_6
    7 hex_sqlite3_open_7 hex_sqlite3_open_v2_7
    8 hex_sqlite3_open_8 hex_sqlite3_open_v2_8
    9 hex_sqlite3_open_9 hex_sqlite3_open_v2_9
    10 hex_sqlite3_open_10 hex_sqlite3_open_v2_10
    11 hex_sqlite3_open_11 hex_sqlite3_open_v2_11
    12 hex_sqlite3_open_12 hex_sqlite3_open_v2_12
    13 hex_sqlite3_open_13 hex_sqlite3_open_v2_13
    14 hex_sqlite3_open_14 hex_sqlite3_open_v2_14
    15 hex_sqlite3_open_15 hex_sqlite3_open_v2_15
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The database `path`, opened with a crate's function.
    fn run(
        open: unsafe extern "C" fn(*const c_char, *mut *mut sqlite3, c_int, *const c_char) -> c_int,
        path: &CStr,
    ) -> *mut sqlite3 {
        let flags = ffi::SQLITE_OPEN_READWRITE
            | ffi::SQLITE_OPEN_CREATE
            | ffi::SQLITE_OPEN_URI
            | ffi::SQLITE_OPEN_SHAREDCACHE;
        let mut db = ptr::null_mut();
        // SAFETY: a path and a place for the connection.
        let opened = unsafe { open(path.as_ptr(), &mut db, flags, ptr::null()) };
        assert_eq!(opened, ffi::SQLITE_OK);
        db
    }

    fn execute(db: *mut sqlite3, sql: &CStr) -> c_int {
        // SAFETY: an open connection and a statement.
        unsafe { ffi::sqlite3_exec(db, sql.as_ptr(), None, ptr::null_mut(), ptr::null_mut()) }
    }

    #[test]
    fn a_named_database_in_memory_is_one_crates() {
        // Attack round 21: two crates that count their databases in memory
        // from 0 had one between them, and each wrote over the other's.
        let path = c"file:pool-0?mode=memory&cache=shared";
        let one = run(hex_sqlite3_open_v2_0, path);
        let same = run(hex_sqlite3_open_v2_0, path);
        let other = run(hex_sqlite3_open_v2_1, path);
        assert_eq!(execute(one, c"create table t (n)"), ffi::SQLITE_OK);
        assert_eq!(execute(same, c"insert into t values (1)"), ffi::SQLITE_OK);
        assert_eq!(execute(other, c"select * from t"), ffi::SQLITE_ERROR);
        // Also one that a statement opens.
        let attach = c"attach 'file:side?mode=memory&cache=shared' as side";
        for db in [one, same, other] {
            assert_eq!(execute(db, attach), ffi::SQLITE_OK);
        }
        assert_eq!(execute(one, c"create table side.u (n)"), ffi::SQLITE_OK);
        assert_eq!(execute(same, c"select * from side.u"), ffi::SQLITE_OK);
        assert_eq!(execute(other, c"select * from side.u"), ffi::SQLITE_ERROR);
        for db in [one, same, other] {
            // SAFETY: no statement of the connection is left.
            assert_eq!(unsafe { ffi::sqlite3_close(db) }, ffi::SQLITE_OK);
        }
    }

    #[test]
    fn two_crates_see_each_others_locks_on_a_file() {
        let dir = std::env::temp_dir().join(format!("hex-sqlite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = CString::new(dir.join("a.db").to_str().unwrap()).unwrap();
        let one = run(hex_sqlite3_open_v2_2, &path);
        let mut other = ptr::null_mut();
        // SAFETY: a path and a place for the connection.
        let opened = unsafe { hex_sqlite3_open_3(path.as_ptr(), &mut other) };
        assert_eq!(opened, ffi::SQLITE_OK);
        assert_eq!(
            execute(one, c"create table t (n); begin immediate"),
            ffi::SQLITE_OK
        );
        assert_eq!(
            execute(other, c"insert into t values (1)"),
            ffi::SQLITE_BUSY
        );
        assert_eq!(execute(one, c"commit"), ffi::SQLITE_OK);
        assert_eq!(execute(other, c"insert into t values (1)"), ffi::SQLITE_OK);
        for db in [one, other] {
            // SAFETY: as above.
            assert_eq!(unsafe { ffi::sqlite3_close(db) }, ffi::SQLITE_OK);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
