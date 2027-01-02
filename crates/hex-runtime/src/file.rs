//! Open files for `Fs.openFile` and `File` (stdlib §4, T160, D25, D161).
//!
//! An [`OpenFile`] is a file on disk, or one of `Fs.withMemory`'s files
//! when the task that opens it runs inside one. Its lock keeps one call at
//! a time on it, so a `write` from one task is never mixed with another's,
//! and a `seek` and the `read` after it are not split by another task's
//! `seek` within either call. A disk call is a blocking call (T66), made
//! while the lock is held on the worker that runs it. The file is closed
//! when the last Hex value that holds it is released (stdlib §1,
//! principle 3): `Drop` of `std::fs::File`.
//!
//! The functions are written with `hex-ffi`, like `compress.rs`:
//! `file_open` is the symbol `hex_export_hex_runtime_fileOpen`.

use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex, MutexGuard};

use hex_ffi::{export, opaque, record, Bytes};

use crate::blocking::blocking_io;
use crate::dir::Stat;
use crate::fs::{describe, key, Content, Memory};
use crate::held;

/// The modes, as `lib/hex/Fs.hex` numbers `Fs.mode`: Node's `'r'`, `'w'`,
/// `'a'` and `'r+'`.
const READ: i64 = 0;
const WRITE: i64 = 1;
const APPEND: i64 = 2;
const READ_WRITE: i64 = 3;
/// A new file only its owner may read and write (0600), for writing, as
/// Go's `os.CreateTemp`: an upload's temporary file (T215, D205). It
/// fails when the file is there already.
const PRIVATE: i64 = 4;
/// For reading, and only an ordinary file: a pipe, which would have to wait
/// for somebody to write, and a device are as if they were not there.
/// `Http.static` opens what it serves so.
const REGULAR: i64 = 5;

/// Where `File.seek` counts from, as `lib/hex/File.hex` numbers
/// `File.seekFrom`.
const FROM_START: i64 = 0;
const FROM_CURRENT: i64 = 1;

/// The codes of `Fs.fsError`, as `hex_fs_status` gives them.
const NOT_FOUND: i64 = 1;
const PERMISSION_DENIED: i64 = 2;
const OTHER: i64 = 3;

/// Why a call failed: the `code` of `Fs.fsError`, the path it failed on
/// (which, inside a folder that `Fs.copy` or `Fs.remove` walks, is not the
/// one given; D162), and the path with the system's description, for
/// `Other`.
#[record]
#[derive(Debug, PartialEq)]
pub struct Failure {
    pub code: i64,
    pub path: String,
    pub message: String,
}

/// An open file.
#[opaque]
pub struct OpenFile {
    path: String,
    place: Place,
}

enum Place {
    /// Shared with the blocking calls that use it.
    Disk(Arc<Mutex<held::File>>),
    Memory(Mutex<MemoryFile>),
}

/// A file of `Fs.withMemory`, whose bytes other handles and `Fs.writeText`
/// may change between calls. `None` is a folder, which the disk opens for
/// reading too, and then does not read.
struct MemoryFile {
    content: Option<Content>,
    position: u64,
    readable: bool,
    writable: bool,
    append: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn failure(path: &str, e: &std::io::Error) -> Failure {
    let code = match e.kind() {
        ErrorKind::NotFound => NOT_FOUND,
        ErrorKind::PermissionDenied => PERMISSION_DENIED,
        _ => OTHER,
    };
    Failure {
        code,
        path: path.to_string(),
        message: format!("{path}: {}", describe(e)),
    }
}

/// The error the system gives for a file not opened for this use
/// (`EBADF`), from a memory file.
fn bad_descriptor() -> std::io::Error {
    crate::dir::os(libc::EBADF)
}

/// How large a memory file may become. The disk has a limit too, but a far
/// larger one: a file with a gap takes no room there, and here it does.
const LARGEST: usize = 1 << 30;

/// The error the system gives for a position before the start (`EINVAL`).
fn invalid_argument() -> std::io::Error {
    crate::dir::os(libc::EINVAL)
}

/// Opens the file at `path` in `mode`.
#[export]
pub fn file_open(path: &str, mode: i64) -> Result<OpenFile, Failure> {
    let path = path.to_string();
    if let Some(memory) = crate::scope::context::<Memory>() {
        return open_in_memory(path, mode, memory);
    }
    let mut options = std::fs::OpenOptions::new();
    match mode {
        WRITE => options.write(true).create(true).truncate(true),
        APPEND => options.append(true).create(true),
        READ_WRITE => options.read(true).write(true),
        PRIVATE => {
            // On Windows a file has the rights of its folder, and that of
            // temporary files is the user's own.
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.write(true).create_new(true)
        }
        REGULAR => {
            // Else opening a pipe waits for its other end.
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK);
            options.read(true)
        }
        _ => options.read(true),
    };
    let opened = {
        let path = path.clone();
        blocking_io(move || {
            let reads = matches!(mode, REGULAR | READ);
            if reads {
                if let Some(file) = held::kept(path.as_ref()) {
                    return Ok(file);
                }
            }
            let file = crate::dir::past_links(|| options.open(&path))?;
            let file = match reads {
                true => held::File::reading(file),
                false => held::File::writing(file),
            };
            if mode == REGULAR && !file.metadata()?.is_file() {
                return Err(ErrorKind::NotFound.into());
            }
            if !reads {
                crate::system::will_write(&file);
            }
            Ok(file)
        })
    };
    match opened {
        Ok(file) => Ok(OpenFile {
            path,
            place: Place::Disk(Arc::new(Mutex::new(file))),
        }),
        Err(e) => Err(failure(&path, &e)),
    }
}

fn open_in_memory(path: String, mode: i64, memory: Arc<Memory>) -> Result<OpenFile, Failure> {
    let opened = {
        let mut tree = memory.lock();
        let name = key(&path);
        match mode {
            WRITE => tree.file_to_write(name).map(|content| {
                content.lock().clear();
                Some(content)
            }),
            PRIVATE if tree.files.contains_key(&name) || tree.is_dir(&name) => {
                Err(crate::dir::os(libc::EEXIST))
            }
            PRIVATE | APPEND => tree.file_to_write(name).map(Some),
            REGULAR if tree.is_dir(&name) => Err(ErrorKind::NotFound.into()),
            READ if tree.is_dir(&name) => Ok(None),
            _ => tree.file(&name).map(Some),
        }
    };
    let content = opened.map_err(|e| failure(&path, &e))?;
    Ok(OpenFile {
        place: Place::Memory(Mutex::new(MemoryFile {
            content,
            position: 0,
            readable: matches!(mode, READ | READ_WRITE | REGULAR),
            writable: !matches!(mode, READ | REGULAR),
            append: mode == APPEND,
        })),
        path,
    })
}

/// Runs `work` on the disk file as a blocking call, or on the memory file,
/// with the handle's lock held; a failure names the path.
fn with<R: Send + 'static>(
    file: &OpenFile,
    disk: impl FnOnce(&mut std::fs::File) -> std::io::Result<R> + Send + 'static,
    memory: impl FnOnce(&mut MemoryFile, &mut Vec<u8>) -> std::io::Result<R>,
) -> Result<R, Failure> {
    let done = match &file.place {
        Place::Disk(shared) => {
            let shared = shared.clone();
            blocking_io(move || disk(&mut lock(&shared)))
        }
        Place::Memory(m) => {
            let mut m = lock(m);
            match m.content.clone() {
                Some(content) => memory(&mut m, &mut content.lock()),
                None => memory(&mut m, &mut Vec::new()),
            }
        }
    };
    done.map_err(|e| failure(&file.path, &e))
}

/// Up to `n` bytes from the file's position: fewer only at its end, and
/// none there.
#[export]
pub fn file_read(file: &OpenFile, n: i64) -> Result<Bytes, Failure> {
    let n = n.max(0) as u64;
    with(
        file,
        move |f| {
            let mut out = Vec::with_capacity(n.min(64 * 1024) as usize);
            f.take(n).read_to_end(&mut out)?;
            Ok(Bytes::from(out))
        },
        |m, bytes| {
            // The disk is not asked for nothing, so any file gives it.
            if n == 0 {
                return Ok(Bytes::from(Vec::new()));
            }
            if !m.readable {
                return Err(bad_descriptor());
            }
            if m.content.is_none() {
                return Err(crate::dir::os(libc::EISDIR));
            }
            // Past the end there is nothing, and the position stays there.
            let left = (bytes.len() as u64).saturating_sub(m.position);
            if left == 0 {
                return Ok(Bytes::from(Vec::new()));
            }
            let start = m.position as usize;
            let end = start + n.min(left) as usize;
            m.position = end as u64;
            Ok(Bytes::from(bytes[start..end].to_vec()))
        },
    )
}

/// Writes all of `data` at the file's position, or at its end in `Append`
/// mode; gives the number of bytes.
#[export]
pub fn file_write(file: &OpenFile, data: &[u8]) -> Result<i64, Failure> {
    // Copied, since a blocking call owns what it takes; one copy is small
    // next to the system call.
    let owned = data.to_vec();
    let len = data.len() as i64;
    with(
        file,
        move |f| f.write_all(&owned).map(|()| len),
        |m, bytes| {
            // As with a read of nothing; and it fills no gap.
            if data.is_empty() {
                return Ok(0);
            }
            if !m.writable {
                return Err(bad_descriptor());
            }
            if m.append {
                m.position = bytes.len() as u64;
            }
            let start = m.position as usize;
            let end = start.saturating_add(data.len());
            if bytes.len() < end {
                if end > LARGEST || bytes.try_reserve(end - bytes.len()).is_err() {
                    return Err(crate::dir::os(libc::EFBIG));
                }
                bytes.resize(end, 0);
            }
            bytes[start..end].copy_from_slice(data);
            m.position = end as u64;
            Ok(len)
        },
    )
}

/// [`file_write`] for a string, without turning it into `Bytes` first.
#[export]
pub fn file_write_text(file: &OpenFile, text: &str) -> Result<i64, Failure> {
    file_write(file, text.as_bytes())
}

/// Moves the file's position to `offset` from the start, the position or
/// the end (`from`); gives the new position from the start.
#[export]
pub fn file_seek(file: &OpenFile, offset: i64, from: i64) -> Result<i64, Failure> {
    let to = match from {
        FROM_START if offset < 0 => None,
        FROM_START => Some(SeekFrom::Start(offset as u64)),
        FROM_CURRENT => Some(SeekFrom::Current(offset)),
        _ => Some(SeekFrom::End(offset)),
    };
    with(
        file,
        move |f| match to {
            Some(to) => f.seek(to).map(|p| p as i64),
            None => Err(invalid_argument()),
        },
        |m, bytes| {
            let base = match to {
                Some(SeekFrom::Start(_)) => 0,
                Some(SeekFrom::Current(_)) => m.position as i64,
                Some(SeekFrom::End(_)) => bytes.len() as i64,
                None => return Err(invalid_argument()),
            };
            match base.checked_add(offset) {
                Some(p) if p >= 0 => {
                    m.position = p as u64;
                    Ok(p)
                }
                _ => Err(invalid_argument()),
            }
        },
    )
}

/// Waits until what was written is on the disk (`fsync`); a memory file
/// has nothing to wait for. Gives 0.
#[export]
pub fn file_sync(file: &OpenFile) -> Result<i64, Failure> {
    with(file, |f| f.sync_all().map(|()| 0), |_, _| Ok(0))
}

/// The size, time of change and kind of the open file, also when another one
/// is at its path by now.
#[export]
pub fn file_stat(file: &OpenFile) -> Result<Stat, Failure> {
    with(
        file,
        |f| f.metadata().map(|meta| Stat::of(&meta)),
        |m, bytes| {
            Ok(Stat {
                size: bytes.len() as i64,
                modified: 0,
                dir: i64::from(m.content.is_none()),
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hex-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn read_all(f: &OpenFile) -> Vec<u8> {
        file_read(f, 1 << 20).unwrap().as_slice().to_vec()
    }

    #[test]
    fn modes_read_write_and_seek() {
        let dir = dir("modes");
        let path = dir.join("a.txt");
        let p = path.to_str().unwrap();
        let missing = file_open(p, READ).err().unwrap();
        assert_eq!(missing.code, NOT_FOUND);

        let w = file_open(p, WRITE).unwrap();
        assert_eq!(file_write_text(&w, "hello world").unwrap(), 11);
        assert_eq!(file_seek(&w, 6, FROM_START).unwrap(), 6);
        file_write(&w, b"there").unwrap();
        assert_eq!(file_sync(&w).unwrap(), 0);
        // Writing to a file opened to write and not read.
        assert_eq!(file_read(&w, 1).err().unwrap().code, OTHER);
        drop(w);
        assert_eq!(std::fs::read(&path).unwrap(), b"hello there");

        let a = file_open(p, APPEND).unwrap();
        file_seek(&a, 0, FROM_START).unwrap();
        file_write_text(&a, "!").unwrap();
        drop(a);
        assert_eq!(std::fs::read(&path).unwrap(), b"hello there!");

        let r = file_open(p, READ).unwrap();
        assert_eq!(file_read(&r, 5).unwrap().as_slice(), b"hello");
        assert_eq!(file_seek(&r, -1, 2).unwrap(), 11);
        assert_eq!(read_all(&r), b"!");
        assert!(read_all(&r).is_empty());
        let bad = file_seek(&r, -1, FROM_START).err().unwrap();
        assert_eq!(bad.code, OTHER);
        assert!(bad.message.starts_with(p), "{}", bad.message);
        assert!(!bad.message.contains("os error"), "{}", bad.message);
        let wrote = file_write_text(&r, "x").err().unwrap();
        assert_eq!(wrote.code, OTHER);

        let rw = file_open(p, READ_WRITE).unwrap();
        file_write_text(&rw, "J").unwrap();
        assert_eq!(read_all(&rw), b"ello there!");
        drop(rw);
        assert_eq!(std::fs::read(&path).unwrap(), b"Jello there!");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn private_files_are_new_and_their_owners_only() {
        // T215 (D205): an upload's temporary file.
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("private");
        let path = dir.join("upload");
        let p = path.to_str().unwrap();
        let f = file_open(p, PRIVATE).unwrap();
        file_write(&f, b"secret").unwrap();
        assert_eq!(file_read(&f, 1).err().unwrap().code, OTHER);
        drop(f);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
        // Never a file that is there already.
        assert!(file_open(p, PRIVATE).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_to_serve_is_an_ordinary_one() {
        let dir = dir("regular");
        let path = dir.join("a.txt");
        let p = path.to_str().unwrap();
        std::fs::write(&path, b"first").unwrap();
        let f = file_open(p, REGULAR).unwrap();
        // Another file at the path is not the one that is open.
        std::fs::write(dir.join("new"), b"the second").unwrap();
        std::fs::rename(dir.join("new"), &path).unwrap();
        let stat = file_stat(&f).unwrap();
        assert_eq!((stat.size, stat.dir), (5, 0));
        assert_eq!(read_all(&f), b"first");
        assert_eq!(file_write(&f, b"x").err().unwrap().code, OTHER);

        // Neither waits for the other end of the pipe.
        let pipe = dir.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        for other in [pipe.as_path(), &dir, std::path::Path::new("/dev/null")] {
            let refused = file_open(other.to_str().unwrap(), REGULAR).err();
            assert_eq!(refused.unwrap().code, NOT_FOUND, "{other:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_files_act_as_disk_files() {
        let memory = Arc::new(Memory::from_files([("a".to_string(), b"abc".to_vec())]));
        let r = open_in_memory("a".into(), READ, memory.clone()).unwrap();
        let missing = open_in_memory("b".into(), READ_WRITE, memory.clone());
        assert_eq!(missing.err().unwrap().code, NOT_FOUND);
        assert_eq!(file_read(&r, 2).unwrap().as_slice(), b"ab");
        assert_eq!(file_write(&r, b"x").err().unwrap().code, OTHER);

        let a = open_in_memory("a".into(), APPEND, memory.clone()).unwrap();
        file_write(&a, b"de").unwrap();
        assert_eq!(read_all(&r), b"cde");
        assert_eq!(file_read(&a, 1).err().unwrap().code, OTHER);

        let w = open_in_memory("b".into(), WRITE, memory.clone()).unwrap();
        file_seek(&w, 2, FROM_START).unwrap();
        file_write(&w, b"z").unwrap();
        assert_eq!(file_seek(&w, -1, FROM_CURRENT).unwrap(), 2);
        assert_eq!(file_seek(&w, -4, FROM_CURRENT).err().unwrap().code, OTHER);
        assert_eq!(file_sync(&w).unwrap(), 0);
        let served = open_in_memory("a".into(), REGULAR, memory.clone()).unwrap();
        assert_eq!(file_stat(&served).unwrap().size, 5);
        assert_eq!(read_all(&served), b"abcde");
        assert_eq!(file_write(&served, b"x").err().unwrap().code, OTHER);
        let folder = open_in_memory(".".into(), REGULAR, memory.clone());
        assert_eq!(folder.err().unwrap().code, NOT_FOUND);
        let files = &memory.lock().files;
        assert_eq!(*files["a"].lock(), b"abcde");
        assert_eq!(*files["b"].lock(), b"\0\0z");
    }

    /// The same steps on the disk and in memory, with the same answers.
    #[test]
    fn a_folder_and_the_end_of_a_file_are_the_same_in_memory() {
        let dir = dir("same");
        let p = |s: &str| dir.join(s).to_string_lossy().into_owned();
        std::fs::create_dir(p("folder")).unwrap();
        std::fs::write(p("folder/in"), "").unwrap();
        std::fs::write(p("a"), "abc").unwrap();
        let memory = Arc::new(Memory::from_files([
            (p("folder/in"), Vec::new()),
            (p("a"), b"abc".to_vec()),
        ]));
        let both = |path: &str, mode: i64| {
            let disk = file_open(&p(path), mode);
            (disk, open_in_memory(p(path), mode, memory.clone()))
        };
        for path in ["folder", "a/below", "a/be/low"] {
            for mode in [READ, WRITE, APPEND, READ_WRITE, PRIVATE] {
                let (disk, inside) = both(path, mode);
                assert_eq!(disk.err(), inside.err(), "{path} {mode}");
            }
        }
        // The disk opens a folder for reading, and then does not read it.
        let (disk, inside) = both("folder", READ);
        for f in [disk.unwrap(), inside.unwrap()] {
            assert!(file_read(&f, 0).unwrap().as_slice().is_empty());
            let failed = file_read(&f, 1).err().unwrap();
            assert!(failed.message.ends_with("folder: Is a directory"));
            assert_eq!(file_write(&f, b"x").err().unwrap().code, OTHER);
        }
        let (disk, inside) = both("a", READ_WRITE);
        for f in [disk.unwrap(), inside.unwrap()] {
            // Past the end the position stays, and a write of nothing fills
            // no gap.
            file_seek(&f, 5, FROM_START).unwrap();
            assert!(read_all(&f).is_empty());
            assert_eq!(file_seek(&f, 0, FROM_CURRENT).unwrap(), 5);
            file_write(&f, b"").unwrap();
            assert_eq!(file_seek(&f, 0, 2).unwrap(), 3);
            // Farther than any file goes.
            for far in [1 << 62, i64::MAX] {
                // The file systems of Linux say so already at the seek.
                let failed = match file_seek(&f, far, FROM_START) {
                    Ok(position) => {
                        assert_eq!(position, far);
                        file_write(&f, b"x").err().unwrap().message
                    }
                    Err(e) => e.message.replace("Invalid argument", "File too large"),
                };
                assert!(failed.ends_with("a: File too large"), "{failed}");
            }
            file_seek(&f, 5, FROM_START).unwrap();
            file_write(&f, b"x").unwrap();
            file_seek(&f, 0, FROM_START).unwrap();
            assert_eq!(read_all(&f), b"abc\0\0x");
        }
        // Once its name is removed, an open file is no longer in the folder.
        let (disk, inside) = both("a", READ_WRITE);
        std::fs::remove_file(p("a")).unwrap();
        memory.lock().files.remove(&p("a"));
        for f in [disk.unwrap(), inside.unwrap()] {
            file_write(&f, b"A").unwrap();
            assert_eq!(read_all(&f), b"bc\0\0x");
        }
        assert!(!dir.join("a").exists() && !memory.lock().files.contains_key(&p("a")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
