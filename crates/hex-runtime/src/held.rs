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
//! the same as none. Which connection a journal is of is told by where SQLite
//! has its name: it gives the same text each time, from the first use to the
//! last, and no two connections have one in the same place (D502).
//!
//! A file is known by its device and its number there. On FAT macOS takes its
//! first block for that, so a file that is emptied gets another number, and
//! the old one goes to the next file that is written. There the numbers are
//! read again each time, from the descriptor, and SQLite is told one that
//! stays: it knows by the number which of its connections have the same file,
//! and gave back the locks of one as it closed another (D502, D503).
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
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::ffi::{c_char, c_int, CStr, CString, OsStr};
    use std::fs::{File, Metadata};
    use std::hash::Hasher;
    use std::io::{Seek, SeekFrom};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{FileExt, MetadataExt};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{LazyLock, Mutex, MutexGuard};

    /// A file, whatever its names: its device and its number there.
    pub(crate) type Id = (u64, u64);

    #[derive(Default)]
    struct Watched {
        /// SQLite's descriptors.
        open: HashMap<c_int, Opened>,
        /// The journals and logs that SQLite has closed and not deleted, by
        /// where it has their names. Until their connection is closed.
        left: HashMap<usize, Left>,
        files: HashMap<Id, Theirs>,
        /// The files of transactions over several databases that SQLite made here
        /// and has not deleted, by what [`place_of`] gives for their names.
        ties: HashMap<u64, Tie>,
        /// How many files there are to be read again, in all of `files`.
        spare: usize,
        /// How many of `open` have a number made up for SQLite.
        made_up: usize,
        /// How many numbers SQLite was told for one.
        told: u64,
    }

    /// The numbers that SQLite is told are above this one, where no file has
    /// its own: on FAT that is a block of the disk, which has 32 bits, and that
    /// of an empty file is made up, from the largest one down. SQLite is told
    /// the own one of a file that it does not have open, and would take that
    /// for the file that it was told the same for (D504).
    ///
    /// So are those of a file whose own number is that of one that SQLite has
    /// open on a disk that is gone: the disk came back, and macOS gave it the
    /// same number. SQLite thought that it had locks on the new one (D505).
    const TOLD: u64 = 1 << 62;

    struct Opened {
        id: Id,
        /// The number that SQLite is told, if not its own: the same as long as
        /// SQLite has the file open, and never that of another one. Only then
        /// that in `id` may be another one by now.
        told: Option<u64>,
        what: Option<What>,
        /// Where SQLite has its name, if it stands beside a database.
        beside: Option<usize>,
    }

    /// What a file is. SQLite says so when it opens one; its name does not: a
    /// database may be called `trade-journal`.
    #[derive(Clone, Copy, PartialEq)]
    pub(crate) enum What {
        Database,
        /// A journal or a log, on which there is never a lock.
        Log,
        /// A journal that somebody left, as [`What::Log`].
        Journal,
        /// The memory that connections with a log share.
        Shared,
    }

    thread_local! {
        /// What the file is that SQLite opens now on this thread.
        static OPENS: Cell<Option<What>> = const { Cell::new(None) };
        /// The descriptor that it looked at last.
        static LOOKED: Cell<Option<c_int>> = const { Cell::new(None) };
        /// The database beside which it opens or deletes a file now.
        static BESIDE: Cell<Option<Mark>> = const { Cell::new(None) };
        /// Whether it was not let, as the database was not there any more.
        static REFUSED: Cell<bool> = const { Cell::new(false) };
        /// The name of the file that it did not get to write, and why: unless
        /// it may only read the file.
        static SHORT: Cell<Option<(usize, c_int)>> = const { Cell::new(None) };
    }

    /// The descriptor that SQLite looks at in `call`.
    pub(crate) fn looked_at(call: impl FnOnce() -> c_int) -> Option<c_int> {
        LOOKED.set(None);
        // It may be one that somebody else closed: that is an error, and it is
        // the same one still.
        let _ = call();
        LOOKED.take()
    }

    /// Where SQLite has the name of the journal that it reads now, if that is of
    /// the transaction over several databases whose file has `name`. It asked
    /// how large the journal is just before, on this thread; but it may ask for
    /// such a file without a journal too, and then it looked at any other one
    /// last (D509).
    pub(crate) fn journal_that_names(name: &CStr) -> Option<usize> {
        let fd = LOOKED.get()?;
        let all = all();
        let file = all.open.get(&fd).filter(|file| file.is_journal())?;
        (tie_of(&borrowed(fd)).as_deref() == Some(name)).then_some(file.beside)?
    }

    /// The file with which SQLite ends a transaction over several databases:
    /// each journal ends with its name, and once it is deleted they are of a
    /// transaction that all have in their files.
    struct Tie {
        name: Box<CStr>,
        /// The file itself, once SQLite has closed it.
        file: Option<File>,
        /// Whether the transaction failed, and a journal may have the name still.
        has_failed: bool,
    }

    impl Tie {
        /// Takes the name off the journals of `tied` that have it, and deletes
        /// the file then. Whether nothing is left to do: not if the disk does
        /// not take that, and `closing` is not one of them.
        fn is_over(&mut self, tied: &[(c_int, CString)], closing: Option<c_int>) -> bool {
            if !self.has_failed {
                return false;
            }
            let (mut is_over, mut is_needed) = (true, false);
            for (fd, _) in tied.iter().filter(|(_, of)| **of == *self.name) {
                match untie(&borrowed(*fd), &self.name) {
                    Ok(is_on_disk) => is_needed |= !is_on_disk,
                    Err(_) => {
                        is_needed = true;
                        is_over &= closing == Some(*fd);
                    }
                }
            }
            if !is_needed {
                self.delete();
            }
            is_over
        }

        /// Deletes the file, also in a folder that moved. It may fail: nobody
        /// needs the file any more.
        fn delete(&self) {
            let Some(file) = &self.file else { return };
            let is = file.metadata().ok().as_ref().and_then(id);
            let delete = |name: &CStr| {
                let folder = Folder::of(name);
                // SAFETY: a folder that is open, and a name that ends with a NUL.
                is.is_some()
                    && folder.look(&folder.file) == is
                    && unsafe { libc::unlinkat(folder.at(), folder.file.as_ptr(), 0) } == 0
            };
            let _ = delete(&self.name) || name_now(file).is_some_and(|name| delete(&name));
        }
    }

    /// The name that the system has for `file` now, if it says.
    fn name_now(file: &File) -> Option<CString> {
        #[cfg(target_vendor = "apple")]
        {
            let mut name = [0_u8; libc::PATH_MAX as usize];
            // SAFETY: an open file, and as much room as the system asks for.
            let code = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, name.as_mut_ptr()) };
            let name = (code == 0).then(|| CStr::from_bytes_until_nul(&name).ok())??;
            Some(name.into())
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            let link = format!("/proc/self/fd/{}", file.as_raw_fd());
            let name = std::fs::read_link(link).ok()?;
            CString::new(name.into_os_string().into_encoded_bytes()).ok()
        }
    }

    /// What a journal has at its end that is of such a transaction: the name,
    /// how long that is, a sum, and these. Before the name stands a number.
    const MAGIC: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];

    /// The name of the file that `journal` is tied to.
    fn tie_of(journal: &File) -> Option<CString> {
        let size = journal.metadata().ok()?.len();
        let mut end = [0; 16];
        let at = size.checked_sub(16)?;
        journal.read_exact_at(&mut end, at).ok()?;
        let long = u32::from_be_bytes([end[0], end[1], end[2], end[3]]);
        // No system has longer ones.
        if end[8..] != MAGIC || long > 1 << 16 {
            return None;
        }
        let mut name = vec![0; long as usize];
        let at = at.checked_sub(u64::from(long))?;
        journal.read_exact_at(&mut name, at).ok()?;
        CString::new(name).ok()
    }

    /// Takes `name` off `journal`, which SQLite then plays back whether that
    /// file is there or not. Also says whether that is on the disk.
    fn untie(journal: &File, name: &CStr) -> std::io::Result<bool> {
        let size = journal.metadata()?.len();
        let long = 20 + name.to_bytes().len() as u64;
        journal.set_len(size.saturating_sub(long))?;
        Ok(journal.sync_all().is_ok())
    }

    /// The file that SQLite has open as `fd`, which this does not close. Only
    /// with `ALL` held, without which SQLite closes none.
    fn borrowed(fd: c_int) -> std::mem::ManuallyDrop<File> {
        // SAFETY: open, as above, and not closed here.
        std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(fd) })
    }

    impl Opened {
        fn is_journal(&self) -> bool {
            matches!(self.what, Some(What::Log | What::Journal))
        }
    }

    impl Watched {
        /// Takes the names of transactions that failed off their journals, and
        /// lets go of them. `closing` is a file that SQLite closes now.
        fn unties(&mut self, closing: Option<c_int>) {
            if !self.ties.values().any(|tie| tie.has_failed) {
                return;
            }
            let journals = self.open.iter().filter(|(_, file)| file.is_journal());
            let tied = journals.filter_map(|(fd, _)| Some((*fd, tie_of(&borrowed(*fd))?)));
            let tied: Vec<_> = tied.collect();
            self.ties.retain(|_, tie| !tie.is_over(&tied, closing));
        }
    }

    thread_local! {
        /// The file that SQLite made on this thread to end a transaction over
        /// several databases with, as long as it has that open.
        static MADE: Cell<Option<(c_int, u64)>> = const { Cell::new(None) };
        /// That file, when SQLite has closed it, and deletes it next.
        static ENDS: Cell<Option<u64>> = const { Cell::new(None) };
        /// That of the last one that failed.
        static FAILED: Cell<Option<u64>> = const { Cell::new(None) };
    }

    /// Where [`Watched::ties`] has the file with `name`, if that may be one:
    /// `app.db-mj012345978` beside `app.db`.
    fn place_of(name: &CStr) -> Option<u64> {
        let name = name.to_bytes();
        let is_one = name.len() > 12 && name[name.len() - 12..].starts_with(b"-mj");
        is_one.then(|| {
            let mut hasher = std::hash::DefaultHasher::new();
            hasher.write(name);
            hasher.finish()
        })
    }

    /// SQLite made `name` as `fd` to end a transaction over several databases.
    pub(crate) fn ties(name: &CStr, fd: c_int) {
        gives_up();
        let Some(at) = place_of(name) else { return };
        let tie = Tie {
            name: name.into(),
            file: None,
            has_failed: false,
        };
        all().ties.insert(at, tie);
        MADE.set(Some((fd, at)));
    }

    /// SQLite does something else on this thread than to delete the file that
    /// was to end its transaction over several databases: that failed, and each
    /// of them takes its part back next. It does so from here on whatever
    /// becomes of that file, its folder and the program. SQLite itself deletes
    /// the file after the first one if it does not find the journals of the
    /// others, as in a folder that moved; then the next one who opened such a
    /// database took its journal for one of a transaction that was kept (D510).
    pub(crate) fn gives_up() {
        let Some(at) = ENDS.take() else { return };
        FAILED.set(Some(at));
        let mut all = all();
        if let Some(tie) = all.ties.get_mut(&at) {
            tie.has_failed = true;
        }
        all.unties(None);
    }

    /// Whether `name` is of a transaction over several databases that failed,
    /// and that this thread takes back.
    pub(crate) fn has_failed(name: &CStr) -> bool {
        FAILED.get().is_some_and(|at| place_of(name) == Some(at))
    }

    /// Whether `name` is of a transaction over several databases that began
    /// here and did not come to its end.
    pub(crate) fn is_tie(name: &CStr) -> bool {
        has_failed(name) || place_of(name).is_some_and(|at| all().ties.contains_key(&at))
    }

    /// SQLite asked to delete `name`, which `is_deleted` or not there: if this
    /// ends a transaction over several databases, all of them have it in their
    /// files. It ends all the same when the file is not there, as its folder is
    /// elsewhere or gone: an empty one is none for SQLite, also when the folder
    /// is back (D509). Whether that is done.
    pub(crate) fn ends(name: &CStr, is_deleted: bool) -> bool {
        let Some(at) = ENDS.get().filter(|at| place_of(name) == Some(*at)) else {
            return is_deleted;
        };
        let Some(tie) = all().ties.remove(&at) else {
            return is_deleted;
        };
        let empty = |file: &File| file.set_len(0).and_then(|()| file.sync_all()).is_ok();
        let is_emptied = !is_deleted && tie.file.as_ref().is_some_and(empty);
        if is_emptied {
            tie.delete();
        }
        let is_done = is_deleted || is_emptied;
        if is_done {
            ENDS.set(None);
        } else {
            all().ties.insert(at, tie);
        }
        is_done
    }

    /// Whether a transaction over databases in `folder` has no end yet.
    #[cfg(test)]
    pub(crate) fn has_ties(folder: &[u8]) -> bool {
        (all().ties.values()).any(|tie| tie.name.to_bytes().starts_with(folder))
    }

    /// A file that SQLite has open, to ask later whether a name is still its.
    #[derive(Clone, Copy)]
    pub(crate) struct Mark {
        id: Id,
        /// As in [`Opened`].
        told: Option<u64>,
        /// The descriptor of the connection that asks, if that is known.
        fd: Option<c_int>,
    }

    impl Mark {
        /// That of the file with `name`, which SQLite has open.
        pub(crate) fn of(name: &CStr) -> Option<Mark> {
            let id = id_at(name)?;
            let told = all().told_for(id);
            let fd = None;
            Some(Mark { id, told, fd })
        }

        /// That of the file that SQLite has open as `fd`.
        pub(crate) fn open_as(fd: c_int) -> Option<Mark> {
            let all = all();
            let Opened { id, told, .. } = *all.open.get(&fd)?;
            let fd = Some(fd);
            Some(Mark { id, told, fd })
        }

        /// Whether `name` is that of the file now.
        pub(crate) fn has(self, name: &CStr) -> bool {
            self.is(|| id_at(name))
        }

        /// As [`Mark::has`], but for a file whose disk is gone: then the name
        /// may be that of another one with its number. It asks the system
        /// once, as it is asked for each short read.
        pub(crate) fn may_have(self, name: &CStr) -> bool {
            match self.told {
                None => id_at(name) == Some(self.id),
                Some(_) => self.has(name),
            }
        }

        /// Whether this is the file that `found` finds.
        fn is(self, found: impl Fn() -> Option<Id>) -> bool {
            // Another program may change the number between two looks.
            for _ in 0..10 {
                let Some(id) = self.now() else {
                    return false;
                };
                let has = found() == Some(id);
                if self.told.is_none() || self.now() == Some(id) {
                    return has;
                }
            }
            false
        }

        /// Its number, or none if its disk is gone.
        fn now(self) -> Option<Id> {
            // Without the lock, as many tasks ask at once. Should another
            // thread have closed the descriptor just now, this says no.
            if self.told.is_none() && self.fd.and_then(look) == Some(self.id) {
                return Some(self.id);
            }
            let all = all();
            let is = |file: &Opened| {
                file.told == self.told && (self.told.is_some() || file.id == self.id)
            };
            match all.open.iter().find(|(_, file)| is(file)) {
                Some((fd, _)) => look(*fd),
                None => Some(self.id),
            }
        }
    }

    /// `call`, in which SQLite opens a file that is `what`. With `beside` only
    /// if it stands beside that database; also says whether it did not.
    pub(crate) fn opening<T>(
        what: Option<What>,
        beside: Option<Mark>,
        call: impl FnOnce() -> T,
    ) -> (T, bool) {
        let before = OPENS.replace(what);
        SHORT.set(None);
        let done = only_beside(beside, call);
        OPENS.set(before);
        done
    }

    /// Whether SQLite took a file that it had open to read, in the [`opening`]
    /// before, for the one that it did not get to write.
    pub(crate) fn only_reads() -> bool {
        SHORT.take().is_some()
    }

    /// `call`, in which SQLite deletes a file, as [`opening`].
    pub(crate) fn only_beside<T>(beside: Option<Mark>, call: impl FnOnce() -> T) -> (T, bool) {
        let before = (BESIDE.replace(beside), REFUSED.replace(false));
        let done = call();
        BESIDE.set(before.0);
        (done, REFUSED.replace(before.1))
    }

    /// The folder of a file beside a database, held open: another folder that
    /// gets its name meanwhile is not this one (D505).
    struct Folder {
        /// None if it cannot be opened: then the names are whole ones.
        open: Option<OwnedFd>,
        /// The names of the file and of the database in it.
        file: CString,
        database: CString,
    }

    impl Folder {
        fn of(path: &CStr) -> Folder {
            let whole = path.to_bytes();
            let end = whole.iter().rposition(|byte| *byte == b'/');
            let (folder, name) = whole.split_at(end.map_or(0, |end| end + 1));
            // No byte of a part of a C string is a NUL.
            let text = |bytes: &[u8]| CString::new(bytes).unwrap_or_default();
            // Also one whose names this program may not read.
            #[cfg(target_vendor = "apple")]
            let flags = libc::O_SEARCH | libc::O_CLOEXEC;
            #[cfg(target_os = "linux")]
            let flags = libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC;
            #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
            let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
            // SAFETY: a path that ends with a NUL; what `open` gives is new.
            let open = unsafe {
                let fd = libc::open(text(folder).as_ptr(), flags);
                (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))
            };
            let name = if open.is_some() { name } else { whole };
            let ends: [&[u8]; 3] = [b"-journal", b"-wal", b"-shm"];
            let database = ends.iter().find_map(|end| name.strip_suffix(*end));
            Folder {
                open,
                file: text(name),
                database: text(database.unwrap_or(name)),
            }
        }

        fn at(&self) -> c_int {
            (self.open.as_ref()).map_or(libc::AT_FDCWD, |folder| folder.as_raw_fd())
        }

        /// The file that has `name` in it now.
        fn look(&self, name: &CStr) -> Option<Id> {
            let mut meta = std::mem::MaybeUninit::<libc::stat>::uninit();
            // SAFETY: room for what the system says, which is whole if it
            // gives 0.
            let meta = unsafe {
                let code = libc::fstatat(self.at(), name.as_ptr(), meta.as_mut_ptr(), 0);
                (code == 0).then(|| meta.assume_init())?
            };
            let is_file = meta.st_mode & libc::S_IFMT == libc::S_IFREG;
            #[allow(clippy::unnecessary_cast, reason = "other types on other systems")]
            is_file.then_some((meta.st_dev as u64, meta.st_ino as u64))
        }

        /// Whether `database` is in it.
        fn has(&self, database: Mark) -> bool {
            database.is(|| self.look(&self.database))
        }
    }

    /// What SQLite gets that opens or deletes a file where its database is not.
    fn refuse() -> c_int {
        REFUSED.set(true);
        crate::system::set_errno(libc::ENOENT);
        -1
    }

    /// `open` for SQLite of a file beside `database`.
    fn open_beside(database: Mark, path: &CStr, flags: c_int, mode: c_int) -> c_int {
        let folder = Folder::of(path);
        // It tries again only to read.
        if REFUSED.get() || !folder.has(database) {
            return refuse();
        }
        #[cfg(test)]
        between();
        // SAFETY: a folder that is open, a name that ends with a NUL, and what
        // `open` takes.
        let open = || unsafe {
            let mode = mode as libc::c_uint;
            libc::openat(folder.at(), folder.file.as_ptr(), flags, mode)
        };
        let mut fd = open();
        // When two make a file at once, macOS says to one of them that it is
        // not there, for `openat` alone (D508).
        let makes = flags & libc::O_CREAT != 0;
        let is_lost = || std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOENT);
        for _ in 0..10 {
            if fd >= 0 || !makes || !is_lost() || !folder.has(database) {
                break;
            }
            fd = open();
        }
        if fd < 0 || folder.has(database) {
            return fd;
        }
        // The database alone got another name just now.
        // SAFETY: the descriptor that was opened here. SQLite may have the
        // same file open for the database that is there now.
        close(unsafe { File::from_raw_fd(fd) }, false);
        refuse()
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
        /// Takes the numbers again that may be others by now: all at once, as
        /// one may be that of another of these files.
        fn look_again(&mut self) {
            if self.made_up == 0 {
                return;
            }
            let mut kept = Vec::new();
            for opened in self.open.values().filter(|opened| opened.told.is_some()) {
                if let Some(theirs) = self.files.remove(&opened.id) {
                    self.spare -= theirs.read.len();
                    kept.extend(theirs.read.into_iter().map(|file| (file, true)));
                    kept.extend(theirs.other.into_iter().map(|file| (file, false)));
                }
            }
            let open = self.open.iter_mut();
            for (fd, opened) in open.filter(|(_, opened)| opened.told.is_some()) {
                opened.id = look(*fd).unwrap_or(opened.id);
                self.files.entry(opened.id).or_default().times += 1;
            }
            for (file, reads) in kept {
                self.keep(file, reads);
            }
        }

        /// What SQLite is told for the file that has the number `id` now, if it
        /// has that open and is told another one.
        fn told_for(&mut self, id: Id) -> Option<u64> {
            self.look_again();
            let of = |file: &Opened| file.told.is_some() && file.id == id;
            let mut open = self.open.iter();
            // One whose disk is gone has its last number here still.
            let is = open.find(|(fd, file)| of(file) && look(**fd) == Some(id));
            is?.1.told
        }

        /// Whether SQLite was told the number `id` for a file whose disk is gone.
        fn is_gone(&self, id: Id) -> bool {
            let of = |file: &Opened| file.told.is_none() && file.id == id;
            // All of these are the same file.
            let is = self.open.iter().find(|(_, file)| of(file));
            is.is_some_and(|(fd, _)| is_dead(*fd))
        }

        /// What SQLite is told for the file that it opened as `fd`, which may
        /// not be its own number.
        fn told(&mut self, fd: c_int) -> u64 {
            // Another program may change the number between two looks.
            for _ in 0..10 {
                let id = look(fd);
                let told = id.and_then(|id| self.told_for(id));
                if look(fd) == id {
                    if let Some(told) = told {
                        return told;
                    }
                    break;
                }
            }
            self.new_number()
        }

        fn new_number(&mut self) -> u64 {
            self.told += 1;
            TOLD + self.told
        }

        /// Keeps `file` if SQLite has the same one open, or closes it.
        fn keep(&mut self, file: File, reads: bool) {
            let id = file.metadata().ok().as_ref().and_then(id);
            match id.and_then(|id| self.files.get_mut(&id)) {
                Some(theirs) if reads => {
                    self.spare += 1;
                    theirs.read.push(file);
                }
                Some(theirs) => theirs.other.push(file),
                None => drop(file),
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

    /// Which file `fd` is.
    fn look(fd: c_int) -> Option<Id> {
        // SAFETY: an open descriptor of SQLite, which this does not close.
        let file = std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(fd) });
        id(&file.metadata().ok()?)
    }

    /// Whether the disk of `fd`, or the file on a server, is gone. Any other
    /// error may be over a moment later, and the file is the same one then.
    fn is_dead(fd: c_int) -> bool {
        // SAFETY: as above.
        let file = std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(fd) });
        match file.metadata() {
            // It was one when SQLite opened it.
            Ok(meta) => !meta.is_file(),
            Err(e) => matches!(e.raw_os_error(), Some(libc::EBADF | libc::ESTALE)),
        }
    }

    /// Whether `fd` is on a disk where macOS gives a file another number when it
    /// gets its first byte, or loses its last.
    fn is_on_fat(fd: c_int) -> bool {
        #[cfg(target_vendor = "apple")]
        {
            let mut disk = std::mem::MaybeUninit::<libc::statfs>::uninit();
            // SAFETY: room for what the system says, which is whole if it
            // gives 0; the name of a file system ends with a NUL.
            let name = unsafe {
                if libc::fstatfs(fd, disk.as_mut_ptr()) != 0 {
                    return false;
                }
                CStr::from_ptr((&raw const (*disk.as_ptr()).f_fstypename).cast())
            };
            matches!(name.to_bytes(), b"msdos" | b"exfat")
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            let _ = fd;
            false
        }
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
    fn id_at(name: &CStr) -> Option<Id> {
        let name = OsStr::from_bytes(name.to_bytes());
        id(&std::fs::metadata(name).ok()?)
    }

    /// What SQLite closed is open still: it may get another name until it is to
    /// be deleted, and is emptied then, if it is of a transaction that ended.
    struct Left {
        file: File,
        /// Whether it was there before the transaction.
        was_there: bool,
    }

    impl Left {
        fn is(&self, found: Option<Id>) -> bool {
            found.is_some() && found == self.file.metadata().ok().as_ref().and_then(id)
        }
    }

    /// Lets go of what a connection left that is closed: nothing of it is
    /// deleted any more, and another one may have its names in the same places.
    pub(crate) fn forget(names: &[usize]) {
        let left: Vec<_> = {
            let mut all = all();
            let left = names.iter().filter_map(|name| all.left.remove(name));
            left.collect()
        };
        drop(left);
    }

    /// `unlink` for SQLite.
    pub(crate) unsafe extern "C" fn unlink(path: *const c_char) -> c_int {
        // SAFETY: a path that ends with a NUL.
        let name = unsafe { CStr::from_ptr(path) };
        // The folder is opened by SQLite itself after this.
        let database = BESIDE.take();
        #[cfg(test)]
        between();
        let (shared, left) = {
            let mut all = all();
            // It deletes the memory that connections share while it has that
            // open still, by the name that the first of them had for it.
            let is =
                |file: &Opened| file.what == Some(What::Shared) && file.beside == Some(path.addr());
            let shared = name.to_bytes().ends_with(b"-shm");
            let is = || all.open.iter().find(|(_, file)| is(file));
            // None if its disk is gone.
            let shared = shared.then(is).flatten().map(|(fd, _)| look(*fd));
            (shared, all.left.remove(&path.addr()))
        };
        if shared.is_none() && left.is_none() && database.is_none() {
            // SAFETY: as above.
            return unsafe { libc::unlink(path) };
        }
        let folder = Folder::of(name);
        let found = folder.look(&folder.file);
        if shared.is_some_and(|id| id.is_none() || found != id) {
            return 0;
        }
        if left.is_none() && database.is_some_and(|database| !folder.has(database)) {
            return refuse();
        }
        if let Some(Left { file, was_there }) = left.filter(|left| !left.is(found)) {
            // It takes back what a program left that was killed, and may do
            // so again: SQLite may have found wrongly that there is nothing to
            // take back (D506).
            if was_there {
                return refuse();
            }
            // Before it is told as done: a journal that is there after a loss
            // of power takes back what was told as kept.
            let emptied = file.set_len(0).and_then(|()| file.sync_all());
            drop(file);
            return match emptied {
                Ok(()) => 0,
                Err(e) => {
                    crate::system::set_errno(e.raw_os_error().unwrap_or(libc::EIO));
                    -1
                }
            };
        }
        #[cfg(test)]
        between();
        // SAFETY: a folder that is open, and a name that ends with a NUL.
        unsafe { libc::unlinkat(folder.at(), folder.file.as_ptr(), 0) }
    }

    /// `open` for SQLite. It tries again only to read whatever the reason was,
    /// and keeps what it gets: a program that had no descriptor left for a
    /// moment could not write to its database any more (D506). It reads only
    /// where that is all the program may do.
    pub(crate) unsafe extern "C" fn open(path: *const c_char, flags: c_int, mode: c_int) -> c_int {
        let reads = flags & libc::O_ACCMODE == libc::O_RDONLY;
        let again = SHORT.take().filter(|(of, _)| reads && *of == path.addr());
        if let Some((_, why)) = again {
            crate::system::set_errno(why);
            return -1;
        }
        // SAFETY: the same arguments.
        let fd = unsafe { open_any(path, flags, mode) };
        if fd < 0 && !reads {
            let why = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            let only_reads = [libc::EACCES, libc::EPERM, libc::EROFS, libc::EISDIR];
            SHORT.set((!only_reads.contains(&why)).then_some((path.addr(), why)));
        }
        fd
    }

    /// As [`open`], but for what SQLite does next.
    unsafe fn open_any(path: *const c_char, flags: c_int, mode: c_int) -> c_int {
        #[cfg(test)]
        if fails() {
            crate::system::set_errno(libc::EMFILE);
            return -1;
        }
        // SAFETY: SQLite's own arguments, as `open` takes them. It opens one
        // file that is not beside the database when it got a descriptor of
        // the standard streams.
        let fd = unsafe {
            let file = CStr::from_ptr(path);
            match BESIDE.get().filter(|_| file != c"/dev/null") {
                Some(database) => open_beside(database, file, flags, mode),
                None => libc::open(path, flags, mode as libc::c_uint),
            }
        };
        if fd < 0 {
            return fd;
        }
        // Before SQLite has the descriptor, and so before it takes a lock.
        let Some(mut id) = look(fd) else {
            return fd;
        };
        let (what, fat) = (OPENS.get(), is_on_fat(fd));
        let beside = what.filter(|what| *what != What::Database);
        let beside = beside.map(|_| path.addr());
        let mut all = all();
        let has_other = |all: &mut Watched| {
            all.files.contains_key(&id) && (all.told_for(id).is_some() || all.is_gone(id))
        };
        let told = (fat || has_other(&mut all)).then(|| all.told(fd));
        if told.is_some() {
            #[cfg(target_vendor = "apple")]
            MADE_UP.store(true, Ordering::Release);
            all.made_up += 1;
            id = look(fd).unwrap_or(id);
        }
        let opened = Opened {
            id,
            told,
            what,
            beside,
        };
        all.open.insert(fd, opened);
        all.files.entry(id).or_default().times += 1;
        let before = all.left.remove(&path.addr());
        drop(all);
        drop(before);
        fd
    }

    /// Whether SQLite was told a number that was made up. Else it needs no look
    /// at `ALL` each time that it asks how large a file is.
    #[cfg(target_vendor = "apple")]
    static MADE_UP: AtomicBool = AtomicBool::new(false);

    /// `fstat` for SQLite.
    pub(crate) unsafe extern "C" fn fstat(fd: c_int, to: *mut libc::stat) -> c_int {
        LOOKED.set(Some(fd));
        // How large the first journal is, which it is about to play back.
        gives_up();
        // SAFETY: SQLite's own arguments, and what the system wrote there.
        unsafe {
            let code = libc::fstat(fd, to);
            #[cfg(target_vendor = "apple")]
            if code == 0 && MADE_UP.load(Ordering::Acquire) {
                if let Some(told) = all().open.get(&fd).and_then(|file| file.told) {
                    (*to).st_ino = told;
                }
            }
            code
        }
    }

    /// `stat` for SQLite.
    #[cfg(target_vendor = "apple")]
    pub(crate) unsafe extern "C" fn stat(path: *const c_char, to: *mut libc::stat) -> c_int {
        // SAFETY: as in `fstat`.
        unsafe {
            let mut code = libc::stat(path, to);
            // Another program may change the number between two looks.
            for _ in 0..10 {
                if code != 0 {
                    break;
                }
                let id = ((*to).st_dev as u64, (*to).st_ino);
                let told = {
                    let mut all = all();
                    if !all.files.contains_key(&id) && all.made_up == 0 {
                        break;
                    }
                    match all.told_for(id) {
                        // Or SQLite takes what it has open of that one.
                        None if all.is_gone(id) => Some(all.new_number()),
                        told => told,
                    }
                };
                let Some(told) = told else {
                    break;
                };
                if id_at(CStr::from_ptr(path)) == Some(id) {
                    (*to).st_ino = told;
                    break;
                }
                code = libc::stat(path, to);
            }
            code
        }
    }

    /// `close` for SQLite, which has no lock left on the file then.
    pub(crate) unsafe extern "C" fn close_theirs(fd: c_int) -> c_int {
        let mut all = all();
        all.look_again();
        all.unties(Some(fd));
        let closed = all.open.remove(&fd);
        if let Some(Opened { id, told, .. }) = closed {
            all.made_up -= usize::from(told.is_some());
            // Closes what was kept, before SQLite may open the file again.
            if let Some(done) = all.gives_back(id) {
                all.spare -= done.read.len();
            }
        }
        if let Some(Opened {
            what: Some(what @ (What::Log | What::Journal)),
            beside: Some(at),
            ..
        }) = closed
        {
            // SAFETY: the descriptor that SQLite gives away here. It has no
            // locks on it, as it is a journal or a log.
            let file = unsafe { File::from_raw_fd(fd) };
            let was_there = what == What::Journal;
            let left = Left { file, was_there };
            all.left.insert(at, left);
            return 0;
        }
        if let Some((_, at)) = MADE.get().filter(|(made, _)| *made == fd) {
            MADE.set(None);
            if let Some(tie) = all.ties.get_mut(&at) {
                // SAFETY: as above.
                tie.file = Some(unsafe { File::from_raw_fd(fd) });
                ENDS.set(Some(at));
                return 0;
            }
        }
        // SAFETY: SQLite's own descriptor. Last, for its `errno`, and with the
        // lock held: the next file that is opened may have the same one.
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
        all.look_again();
        // With the lock held: SQLite may be opening it just now.
        all.keep(file, reads);
    }

    /// A file of the program that was opened to read what is at `path`, and
    /// was kept: at its start.
    pub(crate) fn kept(path: &Path) -> Option<super::File> {
        if !watched() || all().spare == 0 {
            return None;
        }
        let now = || id(&std::fs::metadata(path).ok()?);
        let id = now()?;
        let file = {
            let mut all = all();
            all.look_again();
            let file = all.files.get_mut(&id)?.read.pop()?;
            all.spare -= 1;
            // It may be that of another file since, or on a disk that is gone.
            let is = || self::id(&file.metadata().ok()?);
            if is() != Some(id) || (all.made_up > 0 && now() != Some(id)) {
                all.keep(file, true);
                return None;
            }
            file
        };
        let mut file = super::File::reading(file);
        file.seek(SeekFrom::Start(0)).ok()?;
        Some(file)
    }

    #[cfg(test)]
    thread_local! {
        static BETWEEN: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
            const { std::cell::RefCell::new(None) };
        static FAILS: Cell<Option<usize>> = const { Cell::new(None) };
    }

    /// Has `does` run on this thread, for a test, each time between a look at
    /// where a database is and what is done beside it.
    #[cfg(test)]
    pub(crate) fn does_between(does: Option<Box<dyn FnMut()>>) {
        BETWEEN.set(does);
    }

    #[cfg(test)]
    pub(crate) fn between() {
        // A connection may be closed when the thread has ended.
        let _ = BETWEEN.try_with(|does| {
            if let Some(does) = does.borrow_mut().as_mut() {
                does();
            }
        });
    }

    /// How many files SQLite may open on this thread, for a test, until there
    /// is no descriptor for one of them; none to end that. Says whether there
    /// was one without.
    #[cfg(test)]
    pub(crate) fn fails_after(times: Option<usize>) -> bool {
        FAILS.replace(times).is_none()
    }

    #[cfg(test)]
    fn fails() -> bool {
        let left = FAILS.get();
        FAILS.set(left.and_then(|left| left.checked_sub(1)));
        left == Some(0)
    }

    /// As if the disk of the file at `path` were gone for those that have it
    /// open, and there again.
    #[cfg(all(test, target_vendor = "apple"))]
    pub(crate) fn loses_the_disk_of(path: &Path) {
        let id = id(&std::fs::metadata(path).unwrap()).unwrap();
        let other = File::open("/dev/null").unwrap();
        for (fd, _) in all().open.iter().filter(|(fd, _)| look(**fd) == Some(id)) {
            // SAFETY: a descriptor that SQLite has open, which keeps its number.
            assert_eq!(unsafe { libc::dup2(other.as_raw_fd(), *fd) }, *fd);
        }
    }

    /// As before the program first used SQLite, for a test.
    #[cfg(test)]
    pub(super) fn not_yet_watched() {
        WATCHED.store(false, Ordering::SeqCst);
    }

    /// As if SQLite had been told one number less than the file at `path` has.
    #[cfg(all(test, target_vendor = "apple"))]
    pub(super) fn told_up_to(path: &Path) {
        let id = id(&std::fs::metadata(path).unwrap()).unwrap();
        // macOS 15 says for a while the number that the file had when it was
        // empty, which is above those too.
        if id.1 < TOLD {
            all().told = id.1 - 1;
        }
    }

    /// As if the file at `path`, which SQLite has open, were on FAT and had got
    /// another number, and that was not seen yet.
    #[cfg(test)]
    pub(super) fn had_another_number(path: &Path) {
        let id = id(&std::fs::metadata(path).unwrap()).unwrap();
        let before = (id.0, u64::MAX);
        let all = &mut *all();
        let theirs = all.files.remove(&id).unwrap();
        all.files.insert(before, theirs);
        for file in all.open.values_mut().filter(|file| file.id == id) {
            all.made_up += usize::from(file.told.is_none());
            (file.id, file.told) = (before, Some(u64::MAX));
        }
    }

    #[cfg(test)]
    impl PartialEq for Mark {
        fn eq(&self, other: &Mark) -> bool {
            (self.id, self.told) == (other.id, other.told)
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

    /// A disk of its own, as a stick has one.
    #[cfg(target_vendor = "apple")]
    struct Disk(std::path::PathBuf);

    #[cfg(target_vendor = "apple")]
    impl Disk {
        /// `None` where none can be made.
        fn new(system: &str) -> Option<Disk> {
            let dir = format!("hex-held-disk-{system}-{}", std::process::id());
            let dir = std::env::temp_dir().join(dir);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("at")).unwrap();
            let disk = Disk(dir);
            let image = disk.0.join("disk.dmg");
            let make = ["create", "-quiet", "-size", "20m", "-volname", "HEXTEST"];
            let attach = ["attach", "-quiet", "-nobrowse", "-mountpoint"];
            let made = run(hdiutil().args(make).args(["-fs", system]).arg(&image))
                && run(hdiutil().args(attach).arg(disk.0.join("at")).arg(&image));
            made.then_some(disk)
        }
    }

    #[cfg(target_vendor = "apple")]
    fn hdiutil() -> std::process::Command {
        std::process::Command::new("hdiutil")
    }

    #[cfg(target_vendor = "apple")]
    fn run(command: &mut std::process::Command) -> bool {
        command.status().is_ok_and(|status| status.success())
    }

    #[cfg(target_vendor = "apple")]
    impl Drop for Disk {
        fn drop(&mut self) {
            let at = self.0.join("at");
            run(hdiutil().args(["detach", "-quiet", "-force"]).arg(at));
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    #[cfg(target_vendor = "apple")]
    fn a_file_on_fat_is_known_whatever_its_number() {
        // Attack rounds 42 to 45: macOS gives an empty file another
        // number with its first byte, and its old one to the next file.
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        crate::sqlite_lock::install();
        crate::sqlite_files::watch();
        // All that is wrong, as no two versions of macOS are alike here.
        let mut wrong = Vec::new();
        for system in ["ExFAT", "MS-DOS FAT16"] {
            let Some(disk) = Disk::new(system) else {
                println!("no disk with {system} can be made here");
                continue;
            };
            let at = disk.0.join("at");
            let path = at.join("a.db");
            let mut numbers = Vec::new();
            let mut is = |what: &str, right: bool| {
                let meta = std::fs::metadata(&path).unwrap();
                numbers.push((std::os::unix::fs::MetadataExt::ino(&meta), meta.len()));
                if !right {
                    let last = &numbers[numbers.len().saturating_sub(8)..];
                    wrong.push(format!("{system}: {what}, {last:?}"));
                }
            };
            // A new database, that is empty again when its first transaction
            // is taken back: here, and by another program.
            let big = "pragma cache_size = 1; begin; create table b (b blob);
                with recursive c(n) as (select 1 union all select n + 1 from c where n < 200)
                insert into b select zeroblob(3000) from c; rollback";
            let db = Connection::open(&path).unwrap();
            is("new", true);
            db.execute_batch("pragma locking_mode = exclusive").unwrap();
            let done = db.execute_batch(big);
            is("taken back", done.is_ok());
            let done = db.execute_batch("begin immediate; create table t (n integer)");
            is("a first transaction", done.is_ok());
            read(&path).unwrap();
            copy(&path, &at.join("copy.db")).unwrap();
            // Another connection of this program, that comes and goes.
            drop(Connection::open(&path).unwrap());
            is("locked", others_may_write(&path) != Some(true));
            is("kept", db.execute_batch("commit").is_ok());
            drop(db);
            std::fs::remove_file(&path).unwrap();

            let db = Connection::open(&path).unwrap();
            let other = std::process::Command::new("python3")
                .args(["-I", "-c"])
                .arg(
                    "import sqlite3, sys\n\
                     db = sqlite3.connect(sys.argv[1], isolation_level=None)\n\
                     [db.execute(what) for what in sys.argv[2].split(';')]",
                )
                .args([path.as_os_str(), big.as_ref()])
                .status();
            is(
                "another program",
                other.is_err() || other.unwrap().success(),
            );
            let done = db.execute_batch("begin immediate; create table t (n integer)");
            is("after another program", done.is_ok());
            read(&path).unwrap();
            drop(Connection::open(&path).unwrap());
            is("locked after it", others_may_write(&path) != Some(true));
            is("kept after it", db.execute_batch("commit").is_ok());
            drop(db);

            // Attack round 45: the number that SQLite was told for a file was
            // the own one of another. It had a descriptor to spare of the
            // first, as a connection was closed while another one had a lock,
            // and took that for the second.
            let second = at.join("second.db");
            let made = Connection::open(&second).unwrap();
            made.execute_batch("create table second (n integer)")
                .unwrap();
            drop(made);
            super::unix::told_up_to(&second);
            let db = Connection::open(&path).unwrap();
            let other = Connection::open(&path).unwrap();
            let done = db.execute_batch("begin immediate; insert into t values (0)");
            is("a transaction", done.is_ok());
            drop(other);
            let made = Connection::open(&second).unwrap();
            let done = made.execute_batch("insert into second values (1)");
            is("another database", done.is_ok());
            is("kept beside it", db.execute_batch("commit").is_ok());
            drop((db, made));

            // A log that is emptied now and then, beside other files that the
            // program reads and writes.
            let db = Connection::open(&path).unwrap();
            db.execute_batch("pragma journal_mode = wal").unwrap();
            std::fs::write(at.join("fill"), vec![0; 17 << 20]).unwrap();
            for round in 0..90 {
                let done = db.execute_batch(&format!("insert into t values ({round})"));
                is("a row", done.is_ok());
                if round % 3 == 0 {
                    let done = db.execute_batch("pragma wal_checkpoint(truncate)");
                    is("emptied", done.is_ok());
                }
                let text = |file: u32, round: u32| format!("file {file} of {round}").into_bytes();
                let name = |file: u32| at.join(format!("{file}.txt"));
                let file = round * 7 % 20;
                std::fs::remove_file(name(file)).ok();
                std::fs::write(name(file), text(file, round)).unwrap();
                for file in 0..20 {
                    let read = read(&name(file)).ok();
                    is("a file", read == std::fs::read(name(file)).ok());
                }
            }
            drop(db);
            for beside in ["a.db-wal", "a.db-shm", "a.db-journal"] {
                is(beside, !at.join(beside).exists());
            }
        }
        wrong.truncate(5);
        assert!(wrong.is_empty(), "{wrong:#?}");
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
