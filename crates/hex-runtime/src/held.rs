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

/// Copies the file at `from` to `to`, as `std::fs::copy`.
pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(unix)]
    if unix::watched() {
        use std::os::unix::fs::OpenOptionsExt;
        let mut read = File::open(from)?;
        let meta = read.metadata()?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        options.mode(std::os::unix::fs::PermissionsExt::mode(&meta.permissions()));
        let mut written = File::writing(options.open(to)?);
        io::copy(&mut *read, &mut *written)?;
        if written.metadata()?.is_file() {
            written.set_permissions(meta.permissions())?;
        }
        return Ok(());
    }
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
    use std::collections::HashMap;
    use std::ffi::{c_char, c_int};
    use std::fs::{File, Metadata};
    use std::io::{Seek, SeekFrom};
    use std::os::fd::FromRawFd;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{LazyLock, Mutex, MutexGuard};

    /// A file, whatever its names: its device and its number there.
    type Id = (u64, u64);

    #[derive(Default)]
    struct Watched {
        /// SQLite's descriptors.
        open: HashMap<c_int, Id>,
        files: HashMap<Id, Theirs>,
        /// How many files there are to be read again, in all of `files`.
        spare: usize,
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

    /// Whether SQLite opens its files with [`open`]. A program without it
    /// takes no lock to close a file.
    static WATCHED: AtomicBool = AtomicBool::new(false);

    static ALL: LazyLock<Mutex<Watched>> = LazyLock::new(Mutex::default);

    /// Held while a file is opened or closed, so that SQLite has no lock on
    /// one that is being closed.
    fn all() -> MutexGuard<'static, Watched> {
        ALL.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn watched() -> bool {
        WATCHED.load(Ordering::Acquire)
    }

    /// From now on SQLite opens and closes its files here.
    pub(crate) fn watch() {
        WATCHED.store(true, Ordering::Release);
    }

    fn id(meta: &Metadata) -> Option<Id> {
        meta.is_file().then(|| (meta.dev(), meta.ino()))
    }

    /// `open` for SQLite.
    pub(crate) unsafe extern "C" fn open(path: *const c_char, flags: c_int, mode: c_int) -> c_int {
        // SAFETY: SQLite's own arguments, as `open` takes them.
        let fd = unsafe { libc::open(path, flags, mode as libc::c_uint) };
        if fd < 0 {
            return fd;
        }
        // SAFETY: the descriptor just opened, which this does not close.
        let file = std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(fd) });
        // Before SQLite has the descriptor, and so before it takes a lock.
        if let Some(id) = file.metadata().ok().as_ref().and_then(id) {
            let mut all = all();
            all.open.insert(fd, id);
            all.files.entry(id).or_default().times += 1;
        }
        fd
    }

    /// `close` for SQLite, which has no lock left on the file then.
    pub(crate) unsafe extern "C" fn close_theirs(fd: c_int) -> c_int {
        let mut all = all();
        if let Some(id) = all.open.remove(&fd) {
            let last = all.files.get_mut(&id).is_some_and(|theirs| {
                theirs.times -= 1;
                theirs.times == 0
            });
            if last {
                // Closes them, before SQLite may open the file again.
                let done = all.files.remove(&id).unwrap_or_default();
                all.spare -= done.read.len();
            }
        }
        // SAFETY: SQLite's own descriptor. Last, for its `errno`.
        unsafe { libc::close(fd) }
    }

    /// Closes `file`, or keeps it while SQLite has the same file open.
    pub(super) fn close(file: File, reads: bool) {
        if !watched() {
            return drop(file);
        }
        let mut all = all();
        let all = &mut *all;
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
            let file = all.files.get_mut(&id)?.read.pop()?;
            all.spare -= 1;
            file
        };
        let mut file = super::File::reading(file);
        file.seek(SeekFrom::Start(0)).ok()?;
        Some(file)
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

    #[test]
    fn reading_a_database_leaves_its_locks() {
        crate::sqlite_lock::install();
        crate::sqlite_lock::watch_files();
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
