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
        /// The journals and logs that SQLite has closed and not deleted, by
        /// where it has their names. Until their connection is closed.
        left: HashMap<usize, Left>,
        files: HashMap<Id, Theirs>,
        /// How many files there are to be read again, in all of `files`.
        spare: usize,
        /// How many of `open` are on FAT.
        on_fat: usize,
        /// How many numbers SQLite was told for one.
        told: u64,
    }

    /// The numbers that SQLite is told are above this one, where no file has
    /// its own: on FAT that is a block of the disk, which has 32 bits, and that
    /// of an empty file is made up, from the largest one down. SQLite is told
    /// the own one of a file that it does not have open, and would take that
    /// for the file that it was told the same for (D504).
    const TOLD: u64 = 1 << 62;

    struct Opened {
        id: Id,
        /// The number that SQLite is told, if that in `id` may be another one
        /// by now: the same as long as SQLite has the file open, and never
        /// that of another one.
        told: Option<u64>,
        what: Option<What>,
        /// Its name and where SQLite has that, if it stands beside a database.
        beside: Option<(usize, CString)>,
    }

    /// What a file is. SQLite says so when it opens one; its name does not: a
    /// database may be called `trade-journal`.
    #[derive(Clone, Copy, PartialEq)]
    pub(crate) enum What {
        Database,
        /// A journal or a log, on which there is never a lock.
        Log,
        /// The memory that connections with a log share.
        Shared,
    }

    thread_local! {
        /// What the file is that SQLite opens now on this thread.
        static OPENS: Cell<Option<What>> = const { Cell::new(None) };
        /// The descriptor that it looked at last.
        static LOOKED: Cell<Option<c_int>> = const { Cell::new(None) };
    }

    /// The descriptor that SQLite looks at in `call`.
    pub(crate) fn looked_at(call: impl FnOnce() -> c_int) -> Option<c_int> {
        LOOKED.set(None);
        // It may be one that somebody else closed: that is an error, and it is
        // the same one still.
        let _ = call();
        LOOKED.take()
    }

    /// A file that SQLite has open, to ask later whether a name is still its.
    #[derive(Clone, Copy, PartialEq)]
    pub(crate) struct Mark {
        id: Id,
        /// As in [`Opened`].
        told: Option<u64>,
    }

    impl Mark {
        /// That of the file with `name`, which SQLite has open.
        pub(crate) fn of(name: &CStr) -> Option<Mark> {
            let id = id_at(name)?;
            let told = all().told_for(id);
            Some(Mark { id, told })
        }

        /// That of the file that SQLite has open as `fd`.
        pub(crate) fn open_as(fd: c_int) -> Option<Mark> {
            let all = all();
            let Opened { id, told, .. } = *all.open.get(&fd)?;
            Some(Mark { id, told })
        }

        /// Whether `name` is that of the file now.
        pub(crate) fn has(self, name: &CStr) -> bool {
            // Another program may change the number between two looks.
            for _ in 0..10 {
                let id = self.now();
                let has = id_at(name) == Some(id);
                if self.now() == id {
                    return has;
                }
            }
            false
        }

        fn now(self) -> Id {
            let Some(told) = self.told else {
                return self.id;
            };
            let all = all();
            let mut open = all.open.iter();
            let is = open.find(|(_, file)| file.told == Some(told));
            is.and_then(|(fd, _)| look(*fd)).unwrap_or(self.id)
        }
    }

    /// `call`, in which SQLite opens a file that is `what`.
    pub(crate) fn opening<T>(what: Option<What>, call: impl FnOnce() -> T) -> T {
        let before = OPENS.replace(what);
        let done = call();
        OPENS.set(before);
        done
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
            if self.on_fat == 0 {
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
        /// has that open and the number may change.
        fn told_for(&mut self, id: Id) -> Option<u64> {
            self.look_again();
            let mut files = self.open.values();
            files
                .find(|file| file.told.is_some() && file.id == id)?
                .told
        }

        /// What SQLite is told for the file that it opened as `fd`, on FAT.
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

    struct Left {
        /// Open still if another file, or none, had its name when it was
        /// closed, or its number may change.
        file: Option<File>,
        id: Id,
    }

    impl Left {
        fn now(&self) -> Id {
            let now = self
                .file
                .as_ref()
                .and_then(|file| id(&file.metadata().ok()?));
            now.unwrap_or(self.id)
        }
    }

    /// Whether SQLite has closed the journal or the log whose name it has here
    /// and may delete it now.
    pub(crate) fn has_left(name: *const c_char) -> bool {
        all().left.contains_key(&name.addr())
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
        let (shared, left) = {
            let mut all = all();
            all.look_again();
            // It deletes the memory that connections share while it has that
            // open still, by the name that the first of them had for it.
            let is = |file: &&Opened| {
                let at = file.beside.as_ref().map(|(at, _)| *at);
                file.what == Some(What::Shared) && at == Some(path.addr())
            };
            let shared = name.to_bytes().ends_with(b"-shm");
            let shared = shared.then(|| all.open.values().find(is).map(|file| file.id));
            (shared.flatten(), all.left.remove(&path.addr()))
        };
        if shared.is_some_and(|id| id_at(name) != Some(id)) {
            return 0;
        }
        if let Some(left) = left.filter(|left| id_at(name) != Some(left.now())) {
            // Before it is told as done: a journal that is there after a loss
            // of power takes back what was told as kept.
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
        // SAFETY: as above.
        unsafe { libc::unlink(path) }
    }

    /// `open` for SQLite.
    pub(crate) unsafe extern "C" fn open(path: *const c_char, flags: c_int, mode: c_int) -> c_int {
        // SAFETY: SQLite's own arguments, as `open` takes them.
        let fd = unsafe { libc::open(path, flags, mode as libc::c_uint) };
        if fd < 0 {
            return fd;
        }
        // Before SQLite has the descriptor, and so before it takes a lock.
        let Some(mut id) = look(fd) else {
            return fd;
        };
        let (what, fat) = (OPENS.get(), is_on_fat(fd));
        // SAFETY: the path that `open` took.
        let name = || (path.addr(), unsafe { CStr::from_ptr(path) }.into());
        let beside = what.filter(|what| *what != What::Database).map(|_| name());
        let mut all = all();
        let told = fat.then(|| all.told(fd));
        if fat {
            #[cfg(target_vendor = "apple")]
            SEEN_FAT.store(true, Ordering::Release);
            all.on_fat += 1;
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

    /// Whether SQLite has had a file on FAT. Others need no look at `ALL` each
    /// time that it asks how large a file is.
    #[cfg(target_vendor = "apple")]
    static SEEN_FAT: AtomicBool = AtomicBool::new(false);

    /// `fstat` for SQLite.
    pub(crate) unsafe extern "C" fn fstat(fd: c_int, to: *mut libc::stat) -> c_int {
        LOOKED.set(Some(fd));
        // SAFETY: SQLite's own arguments, and what the system wrote there.
        unsafe {
            let code = libc::fstat(fd, to);
            #[cfg(target_vendor = "apple")]
            if code == 0 && SEEN_FAT.load(Ordering::Acquire) {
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
            if !SEEN_FAT.load(Ordering::Acquire) {
                return code;
            }
            // Another program may change the number between two looks.
            for _ in 0..10 {
                if code != 0 {
                    break;
                }
                let id = ((*to).st_dev as u64, (*to).st_ino);
                let Some(told) = all().told_for(id) else {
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
        let beside = {
            let mut all = all();
            all.look_again();
            let log = |file: &&mut Opened| file.what == Some(What::Log);
            let file = all.open.get_mut(&fd).filter(log);
            file.and_then(|file| Some((file.id, file.told, file.beside.take()?)))
        };
        let left = beside.map(|(id, told, (at, name))| {
            // SAFETY: the descriptor that SQLite gives away here, which is not
            // closed below then. It has no locks on it, as it is a journal or
            // a log.
            let file = || unsafe { File::from_raw_fd(fd) };
            let file = (told.is_some() || id_at(&name) != Some(id)).then(file);
            (at, Left { file, id })
        });
        let mut all = all();
        if let Some(Opened { id, told, .. }) = all.open.remove(&fd) {
            all.on_fat -= usize::from(told.is_some());
            // Closes what was kept, before SQLite may open the file again.
            if let Some(done) = all.gives_back(id) {
                all.spare -= done.read.len();
            }
        }
        if let Some((at, left)) = left {
            let stays_open = left.file.is_some();
            all.left.insert(at, left);
            if stays_open {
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
            // On FAT it may be that of another file since.
            let is = || self::id(&file.metadata().ok()?);
            if all.on_fat > 0 && (is() != Some(id) || now() != Some(id)) {
                all.keep(file, true);
                return None;
            }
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
            all.on_fat += usize::from(file.told.is_none());
            (file.id, file.told) = (before, Some(u64::MAX));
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
