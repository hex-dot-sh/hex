//! Files that the program reads while SQLite has them open (D479).
//!
//! On Unix, SQLite's locks on a file belong to the process, and closing any
//! descriptor of that file gives all of them back ("How To Corrupt An SQLite
//! Database File", 2.2). So a program that read the file of its open
//! database, as for a download or a backup, let other programs write in the
//! middle of its transaction, and what one of the two had written was lost.
//!
//! SQLite tells which files it has open: it opens and closes them with
//! [`watch`]'s functions. A file of the program that is one of them ([`File`])
//! is not closed before SQLite has closed it too. The next that reads the
//! same file takes that one, so there are never more of them than there were
//! readers at once.
//!
//! Here too SQLite deletes only files that it had open itself (D500). It
//! closes the journal or the log of a database first and then deletes what
//! has that name, which is a file of another database by then if the folder
//! was replaced. Such a file is emptied in place of it: an empty journal says
//! the same as none.
//!
//! Other systems lock by the open file, and nothing of this is needed.

use std::io;
use std::ops::{Deref, DerefMut};
use std::path::Path;

/// An open file, which knows whether it may be closed.
pub(crate) struct File {
    /// `None` only while it is dropped.
    file: Option<std::fs::File>,
    /// Opened to be read only, as any other is that reads the same file.
    reads: bool,
}

impl File {
    /// The file at `path`, opened to be read.
    pub(crate) fn open(path: &Path) -> io::Result<File> {
        if let Some(file) = kept(path) {
            return Ok(file);
        }
        std::fs::File::open(path).map(File::reading)
    }

    /// `file`, which was opened to be read only.
    pub(crate) fn reading(file: std::fs::File) -> File {
        File {
            file: Some(file),
            reads: true,
        }
    }

    /// `file`, which was opened to be written.
    pub(crate) fn writing(file: std::fs::File) -> File {
        File {
            file: Some(file),
            reads: false,
        }
    }
}

impl Deref for File {
    type Target = std::fs::File;
    fn deref(&self) -> &std::fs::File {
        self.file.as_ref().expect("open until it is dropped")
    }
}

impl DerefMut for File {
    fn deref_mut(&mut self) -> &mut std::fs::File {
        self.file.as_mut().expect("open until it is dropped")
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            close(file, self.reads);
        }
    }
}

/// What is in the file at `path`, as `std::fs::read`.
pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    io::Read::read_to_end(&mut *File::open(path)?, &mut content)?;
    Ok(content)
}

/// Copies the file at `from` to `to`, as `std::fs::copy`. That one closes
/// the two files itself, though SQLite may have opened one of them since it
/// began, also when it had none open then (D484).
#[cfg(unix)]
pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let read = File::open(from)?;
    let meta = read.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the source path is neither a regular file nor a symlink to a regular file",
        ));
    }
    #[cfg(target_vendor = "apple")]
    if unix::cloned(&read, to)? {
        return Ok(());
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    options.mode(meta.permissions().mode());
    let written = File::writing(options.open(to)?);
    if written.metadata()?.is_file() {
        written.set_permissions(meta.permissions())?;
    }
    #[cfg(target_vendor = "apple")]
    unix::copied(&read, &written)?;
    #[cfg(not(target_vendor = "apple"))]
    io::copy(&mut &*read, &mut &*written)?;
    Ok(())
}

/// Copies the file at `from` to `to`.
#[cfg(windows)]
pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::copy(from, to).map(|_| ())
}

#[cfg(windows)]
pub(crate) fn kept(_: &Path) -> Option<File> {
    None
}

#[cfg(windows)]
fn close(file: std::fs::File, _: bool) {
    drop(file);
}

#[cfg(unix)]
use unix::close;
#[cfg(unix)]
pub(crate) use unix::kept;

#[cfg(unix)]
pub(crate) mod unix {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::ffi::{c_char, c_int, CStr, CString, OsStr};
    use std::fs::{File, Metadata};
    use std::io::{Seek, SeekFrom};
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{LazyLock, Mutex, MutexGuard};

    /// A file, whatever its names: its device and its number there.
    pub(crate) type Id = (u64, u64);

    #[derive(Default)]
    struct Watched {
        /// SQLite's descriptors.
        open: HashMap<c_int, Opened>,
        /// The name that SQLite deletes of shared memory it has open still,
        /// by the thread that does, which closes it next. Not in the thread
        /// itself: a crate may have its connections there, and they are
        /// closed when other things of the thread are gone.
        leaves: HashMap<usize, CString>,
        files: HashMap<Id, Theirs>,
        /// How many files there are to be read again, in all of `files`.
        spare: usize,
        /// How many of `open` are `empty`.
        empty: usize,
    }

    struct Opened {
        id: Id,
        /// Whether it was empty when that was taken. On a disk with FAT, macOS
        /// gives a file another number with its first byte.
        empty: bool,
        /// What it is and its name, if it stands beside a database.
        beside: Option<(Beside, CString)>,
    }

    /// What a file is that stands beside a database. SQLite says so when it
    /// opens one; its name does not: a database may be called `trade-journal`.
    #[derive(Clone, Copy, PartialEq)]
    pub(crate) enum Beside {
        /// A journal or a log, on which there is never a lock.
        Log,
        /// The memory that connections with a log share.
        Shared,
    }

    thread_local! {
        /// What the file is that SQLite opens now on this thread.
        static OPENS: Cell<Option<Beside>> = const { Cell::new(None) };
        /// The descriptor of the file that it opened last.
        static OPENED: Cell<Option<c_int>> = const { Cell::new(None) };
    }

    /// `call`, in which SQLite opens a file that is `what`. Also gives its
    /// descriptor, if it opened one and did not take one that it had.
    pub(crate) fn opening<T>(what: Option<Beside>, call: impl FnOnce() -> T) -> (T, Option<c_int>) {
        let before = OPENS.replace(what);
        OPENED.set(None);
        let done = call();
        OPENS.set(before);
        (done, OPENED.take())
    }

    /// This thread, among those that run.
    fn me() -> usize {
        // SAFETY: always.
        unsafe { libc::pthread_self() as usize }
    }

    /// A file that SQLite has open.
    #[derive(Default)]
    struct Theirs {
        /// How many times.
        times: usize,
        /// Files of the program, done with: to be read again, or kept alone.
        read: Vec<File>,
        other: Vec<File>,
    }

    impl Watched {
        /// Which file SQLite's descriptor `fd` is, as the system says now.
        fn now(&mut self, fd: c_int) -> Option<Id> {
            let opened = self.open.get_mut(&fd)?;
            let Some((id, empty)) = look(fd) else {
                return Some(opened.id);
            };
            self.empty -= usize::from(opened.empty);
            self.empty += usize::from(empty);
            opened.empty = empty;
            let before = std::mem::replace(&mut opened.id, id);
            if before != id {
                let old = self.gives_back(before).unwrap_or_default();
                let new = self.files.entry(id).or_default();
                new.times += 1;
                new.read.extend(old.read);
                new.other.extend(old.other);
            }
            Some(id)
        }

        /// Takes the numbers again that may have changed.
        fn look_again(&mut self) {
            if self.empty > 0 {
                let empty = self.open.iter().filter(|(_, opened)| opened.empty);
                for fd in empty.map(|(fd, _)| *fd).collect::<Vec<_>>() {
                    self.now(fd);
                }
            }
        }

        /// SQLite has `id` open once less. Gives what was kept for it if that
        /// was the last time.
        fn gives_back(&mut self, id: Id) -> Option<Theirs> {
            let theirs = self.files.get_mut(&id)?;
            theirs.times -= 1;
            (theirs.times == 0).then(|| self.files.remove(&id))?
        }
    }

    /// Which file `fd` is, and whether it is empty.
    fn look(fd: c_int) -> Option<(Id, bool)> {
        // SAFETY: an open descriptor of SQLite, which this does not close.
        let file = std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(fd) });
        let meta = file.metadata().ok()?;
        Some((id(&meta)?, meta.len() == 0))
    }

    /// Which file SQLite's descriptor `fd` is.
    pub(crate) fn file_of(fd: c_int) -> Option<Id> {
        all().now(fd)
    }

    /// Whether SQLite opens its files with [`open`]. A program without it
    /// takes no lock to close a file.
    static WATCHED: AtomicBool = AtomicBool::new(false);

    static ALL: LazyLock<Mutex<Watched>> = LazyLock::new(Mutex::default);

    /// Held while a file is opened or closed, so that SQLite has no lock on
    /// one that is being closed.
    fn all() -> MutexGuard<'static, Watched> {
        ALL.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn watched() -> bool {
        WATCHED.load(Ordering::Acquire)
    }

    /// How many files are being closed that were looked at before [`watch`].
    static CLOSING: AtomicUsize = AtomicUsize::new(0);

    /// From now on SQLite opens and closes its files here. It has opened none
    /// yet, and none that it opens next is being closed as this returns.
    pub(crate) fn watch() {
        WATCHED.store(true, Ordering::SeqCst);
        // Each that is counted from here on sees the line above.
        while CLOSING.load(Ordering::SeqCst) > 0 {
            std::thread::yield_now();
        }
    }

    /// Makes `to` a clone of `read`, which shares its blocks until one of the
    /// two is written, if the file system can and there is no file yet.
    #[cfg(target_vendor = "apple")]
    pub(super) fn cloned(read: &File, to: &Path) -> std::io::Result<bool> {
        use std::os::{fd::AsRawFd, unix::ffi::OsStrExt};
        let to = std::ffi::CString::new(to.as_os_str().as_bytes())?;
        // SAFETY: an open file and a path that ends with a NUL.
        if unsafe { libc::fclonefileat(read.as_raw_fd(), libc::AT_FDCWD, to.as_ptr(), 0) } == 0 {
            return Ok(true);
        }
        let error = std::io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ENOTSUP | libc::EEXIST | libc::EXDEV) => Ok(false),
            _ => Err(error),
        }
    }

    /// Copies what is in `read` to `written`, both at their start, and what
    /// else the system keeps for a file.
    #[cfg(target_vendor = "apple")]
    pub(super) fn copied(read: &File, written: &File) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        let what = if written.metadata()?.is_file() {
            libc::COPYFILE_ACL | libc::COPYFILE_STAT | libc::COPYFILE_XATTR | libc::COPYFILE_DATA
        } else {
            libc::COPYFILE_DATA
        };
        let (read, written) = (read.as_raw_fd(), written.as_raw_fd());
        // SAFETY: two open files, and no state to keep.
        match unsafe { libc::fcopyfile(read, written, std::ptr::null_mut(), what) } {
            0.. => Ok(()),
            _ => Err(std::io::Error::last_os_error()),
        }
    }

    fn id(meta: &Metadata) -> Option<Id> {
        meta.is_file().then(|| (meta.dev(), meta.ino()))
    }

    /// The file that has `name` now.
    pub(crate) fn id_at(name: &CStr) -> Option<Id> {
        let name = OsStr::from_bytes(name.to_bytes());
        id(&std::fs::metadata(name).ok()?)
    }

    thread_local! {
        /// The journal or the log that SQLite closed last on this thread. It
        /// comes back at once to delete it, if it wants that. Without it, at
        /// the end of a thread, that is an error beside a moved database.
        static LEFT: RefCell<Option<Left>> = const { RefCell::new(None) };
    }

    struct Left {
        /// Open still if another file, or none, had its name when it was
        /// closed, until SQLite opens, closes or deletes another.
        file: Option<File>,
        id: Id,
        name: CString,
    }

    /// Nothing once the thread is at its end.
    fn left() -> Option<Left> {
        LEFT.try_with(RefCell::take).ok().flatten()
    }

    /// Whether this is the name of what SQLite closed last on this thread.
    pub(crate) fn has_left(name: *const c_char) -> bool {
        // SAFETY: a name that SQLite gives.
        let name = unsafe { CStr::from_ptr(name) };
        let is = |left: &RefCell<Option<Left>>| {
            (left.borrow().as_ref()).is_some_and(|left| *left.name == *name)
        };
        LEFT.try_with(is).unwrap_or(false)
    }

    /// `unlink` for SQLite.
    pub(crate) unsafe extern "C" fn unlink(path: *const c_char) -> c_int {
        // SAFETY: a path that ends with a NUL.
        let name = unsafe { CStr::from_ptr(path) };
        // It gives the memory that connections share this name.
        if name.to_bytes().ends_with(b"-shm") {
            let mut all = all();
            let is_open = all.open.values().any(|theirs| {
                let beside = theirs.beside.as_ref();
                beside.is_some_and(|(what, its)| *what == Beside::Shared && **its == *name)
            });
            // By the name that the first of its connections had for it: that
            // may be of another one's by now, and which one SQLite means is
            // seen when it closes it, which it does next.
            if is_open {
                all.leaves.insert(me(), name.into());
                return 0;
            }
        }
        if let Some(left) = left().filter(|left| *left.name == *name) {
            if id_at(name) != Some(left.id) {
                // Before it is told as done: a journal that is there after a
                // loss of power takes back what was told as kept.
                let emptied = match &left.file {
                    Some(file) => file.set_len(0).and_then(|()| file.sync_all()),
                    // Its name went this very moment.
                    None => Err(std::io::Error::from_raw_os_error(libc::EIO)),
                };
                drop(left);
                return match emptied {
                    Ok(()) => 0,
                    Err(e) => {
                        crate::system::set_errno(e.raw_os_error().unwrap_or(libc::EIO));
                        -1
                    }
                };
            }
        }
        // SAFETY: as above.
        unsafe { libc::unlink(path) }
    }

    /// `open` for SQLite.
    pub(crate) unsafe extern "C" fn open(path: *const c_char, flags: c_int, mode: c_int) -> c_int {
        drop(left());
        // SAFETY: SQLite's own arguments, as `open` takes them.
        let fd = unsafe { libc::open(path, flags, mode as libc::c_uint) };
        if fd < 0 {
            return fd;
        }
        // Before SQLite has the descriptor, and so before it takes a lock.
        if let Some((id, empty)) = look(fd) {
            // SAFETY: the path that `open` took.
            let beside = (OPENS.get()).map(|what| (what, unsafe { CStr::from_ptr(path) }.into()));
            OPENED.set(Some(fd));
            let mut all = all();
            all.empty += usize::from(empty);
            let opened = Opened { id, empty, beside };
            all.open.insert(fd, opened);
            all.files.entry(id).or_default().times += 1;
        }
        fd
    }

    /// `close` for SQLite, which has no lock left on the file then.
    pub(crate) unsafe extern "C" fn close_theirs(fd: c_int) -> c_int {
        drop(left());
        let beside = {
            let mut all = all();
            let beside = all.open.get_mut(&fd).and_then(|file| file.beside.take());
            beside.and_then(|beside| Some((all.now(fd)?, beside)))
        };
        let mut left = None;
        if let Some((id, (what, name))) = beside {
            if what == Beside::Shared {
                let deletes = all().leaves.remove(&me());
                if let Some(name) = deletes.filter(|name| id_at(name) == Some(id)) {
                    // SAFETY: a path that ends with a NUL.
                    unsafe { libc::unlink(name.as_ptr()) };
                }
            } else {
                let has_its_name = id_at(&name) == Some(id);
                left = Some((
                    has_its_name,
                    Left {
                        file: None,
                        id,
                        name,
                    },
                ));
            }
        }
        let mut all = all();
        if let Some(Opened { id, empty, .. }) = all.open.remove(&fd) {
            all.empty -= usize::from(empty);
            // Closes what was kept, before SQLite may open the file again.
            if let Some(done) = all.gives_back(id) {
                all.spare -= done.read.len();
            }
        }
        if let Some((has_its_name, mut left)) = left {
            if !has_its_name {
                // SAFETY: the descriptor that SQLite gives away here. It has
                // no locks on it, as it is a journal or a log.
                left.file = Some(unsafe { File::from_raw_fd(fd) });
            }
            // At the end of the thread this closes it.
            let _ = LEFT.try_with(|to| to.replace(Some(left)));
            if !has_its_name {
                return 0;
            }
        }
        // SAFETY: SQLite's own descriptor. Last, for its `errno`.
        unsafe { libc::close(fd) }
    }

    /// Closes `file`, or keeps it while SQLite has the same file open.
    pub(super) fn close(file: File, reads: bool) {
        CLOSING.fetch_add(1, Ordering::SeqCst);
        if !WATCHED.load(Ordering::SeqCst) {
            drop(file);
            CLOSING.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        CLOSING.fetch_sub(1, Ordering::SeqCst);
        let mut all = all();
        let all = &mut *all;
        all.look_again();
        let theirs = match file.metadata().ok().as_ref().and_then(id) {
            Some(id) => all.files.get_mut(&id),
            None => None,
        };
        match theirs {
            Some(theirs) if reads => {
                all.spare += 1;
                theirs.read.push(file);
            }
            Some(theirs) => theirs.other.push(file),
            // With the lock held: SQLite may be opening it just now.
            None => drop(file),
        }
    }

    /// A file of the program that was opened to read what is at `path`, and
    /// was kept: at its start.
    pub(crate) fn kept(path: &Path) -> Option<super::File> {
        if !watched() || all().spare == 0 {
            return None;
        }
        let id = id(&std::fs::metadata(path).ok()?)?;
        let file = {
            let mut all = all();
            all.look_again();
            let file = all.files.get_mut(&id)?.read.pop()?;
            all.spare -= 1;
            file
        };
        let mut file = super::File::reading(file);
        file.seek(SeekFrom::Start(0)).ok()?;
        Some(file)
    }

    /// As before the program first used SQLite, for a test.
    #[cfg(test)]
    pub(super) fn not_yet_watched() {
        WATCHED.store(false, Ordering::SeqCst);
    }

    /// As if the file at `path`, which SQLite has open, had got its number with
    /// its first byte, and that was not seen yet.
    #[cfg(test)]
    pub(super) fn had_another_number(path: &Path) {
        let id = id(&std::fs::metadata(path).unwrap()).unwrap();
        let before = (id.0, u64::MAX);
        let all = &mut *all();
        let theirs = all.files.remove(&id).unwrap();
        all.files.insert(before, theirs);
        for file in all.open.values_mut().filter(|file| file.id == id) {
            all.empty += usize::from(!file.empty);
            (file.id, file.empty) = (before, true);
        }
    }

    #[cfg(test)]
    pub(super) fn kept_now(path: &Path) -> usize {
        let id = id(&std::fs::metadata(path).unwrap()).unwrap();
        let all = all();
        (all.files.get(&id)).map_or(0, |theirs| theirs.read.len() + theirs.other.len())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use rusqlite::Connection;

    /// Whether another process could write to the database at `path`: what
    /// SQLite's own command line says, or `None` without one.
    fn others_may_write(path: &Path) -> Option<bool> {
        let out = std::process::Command::new("python3")
            .args(["-I", "-c"])
            .arg(
                "import sqlite3, sys\n\
                 db = sqlite3.connect(sys.argv[1], timeout=0)\n\
                 try:\n db.execute('begin immediate'); print('yes')\n\
                 except sqlite3.OperationalError: print('no')",
            )
            .arg(path)
            .output()
            .ok()?;
        match String::from_utf8_lossy(&out.stdout).trim() {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        }
    }

    /// Held by the tests that look at what SQLite has open.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_copy_that_began_before_the_database_was_opened_leaves_its_locks() {
        // Attack round 28 (D484): a copy looked once whether the program uses
        // SQLite, as it began, and closed the file under a transaction that
        // had begun since. Here it goes to a pipe, so it ends when the test
        // has it do so.
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        crate::sqlite_lock::install();
        let dir = std::env::temp_dir().join(format!("hex-held-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (path, pipe) = (dir.join("a.db"), dir.join("pipe"));
        let db = Connection::open(&path).unwrap();
        db.execute_batch("create table t (n integer)").unwrap();
        db.close().unwrap();
        let name = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        // SAFETY: a path that ends with a NUL.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        unix::not_yet_watched();
        let copies = {
            let (path, pipe) = (path.clone(), pipe.clone());
            std::thread::spawn(move || copy(&path, &pipe))
        };
        // It waits for a reader of the pipe with the database open.
        std::thread::sleep(std::time::Duration::from_millis(100));
        crate::sqlite_files::watch();
        // Also when another test was first.
        unix::watch();
        let db = Connection::open(&path).unwrap();
        db.execute_batch("begin immediate; insert into t values (1)")
            .unwrap();
        assert!(std::fs::read(&pipe)
            .unwrap()
            .starts_with(b"SQLite format 3\0"));
        copies.join().unwrap().unwrap();
        assert_ne!(others_may_write(&path), Some(true));
        db.execute_batch("commit").unwrap();
        db.close().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_database_with_the_name_of_a_journal_keeps_its_locks() {
        // Attack round 42: a file was taken for a journal by its name. Its
        // folder was moved, so it was kept open when the last connection was
        // closed, and closed at the next file that SQLite opened: by then
        // the program had it open again, in a transaction.
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        crate::sqlite_lock::install();
        crate::sqlite_files::watch();
        let dir = std::env::temp_dir().join(format!("hex-held-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for name in ["trade-journal", "app-wal", "app-shm"] {
            std::fs::create_dir_all(dir.join("a")).unwrap();
            let db = Connection::open(dir.join("a").join(name)).unwrap();
            db.execute_batch("create table t (n integer)").unwrap();
            std::fs::rename(dir.join("a"), dir.join("b")).unwrap();
            let (to_thread, goes_on) = std::sync::mpsc::channel::<()>();
            let (to_test, is_closed) = std::sync::mpsc::channel();
            let other = dir.join("other.db");
            let thread = std::thread::spawn(move || {
                drop(db);
                to_test.send(()).unwrap();
                goes_on.recv().unwrap();
                let other = Connection::open(other).unwrap();
                other.execute_batch("pragma user_version = 1").unwrap();
            });
            is_closed.recv().unwrap();
            let path = dir.join("b").join(name);
            let db = Connection::open(&path).unwrap();
            db.execute_batch("begin immediate; insert into t values (1)")
                .unwrap();
            to_thread.send(()).unwrap();
            thread.join().unwrap();
            assert_ne!(others_may_write(&path), Some(true), "{name}");
            db.execute_batch("commit").unwrap();
            drop(db);
            std::fs::remove_dir_all(dir.join("b")).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reading_a_database_leaves_its_locks() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        crate::sqlite_lock::install();
        crate::sqlite_files::watch();
        let dir = std::env::temp_dir().join(format!("hex-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("create table t (n integer); begin immediate; insert into t values (1)")
            .unwrap();
        for _ in 0..3 {
            assert!(read(&path).unwrap().starts_with(b"SQLite format 3\0"));
        }
        // One, which each of them read, from its start.
        assert_eq!(unix::kept_now(&path), 1);
        copy(&path, &dir.join("copy.db")).unwrap();
        assert_eq!(
            std::fs::read(dir.join("copy.db")).unwrap(),
            read(&path).unwrap()
        );
        assert_eq!(unix::kept_now(&path), 1);
        // Over one that is there, which the system cannot clone (D484).
        copy(&path, &dir.join("copy.db")).unwrap();
        assert_eq!(unix::kept_now(&path), 1);
        assert!(copy(&dir, &dir.join("none")).is_err());
        assert!(!dir.join("none").exists());
        {
            let one = File::open(&path).unwrap();
            let _two = File::open(&path).unwrap();
            let link = dir.join("link.db");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            let _three = File::open(&link).unwrap();
            assert_eq!(unix::kept_now(&path), 0);
            drop(one);
            assert_eq!(unix::kept_now(&path), 1);
        }
        assert_eq!(unix::kept_now(&path), 3);
        // Attack round 42: on a disk with FAT a new file has another number.
        unix::had_another_number(&path);
        assert!(read(&path).unwrap().starts_with(b"SQLite format 3\0"));
        assert_eq!(unix::kept_now(&path), 3);
        unix::had_another_number(&path);
        drop(File::writing(
            std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap(),
        ));
        assert_ne!(others_may_write(&path), Some(true));
        db.execute_batch("insert into t values (2); commit")
            .unwrap();
        assert_ne!(others_may_write(&path), Some(false));
        db.close().unwrap();
        assert_eq!(unix::kept_now(&path), 0);
        // What SQLite does not have open is closed at once.
        read(&path).unwrap();
        assert_eq!(unix::kept_now(&path), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
