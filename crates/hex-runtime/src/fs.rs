//! Files as text (`Fs`, D12, T50).
//!
//! Each function does its work and records how it went, which the stdlib
//! reads right after with [`hex_fs_status`] and [`hex_fs_problem`] to build
//! the `result` (see `lib/std/fs.hex`), so the runtime never builds Hex
//! values other than strings.

use std::cell::RefCell;

use crate::blocking::blocking;
use std::io::ErrorKind;

use crate::object::Header;
use crate::string::{bytes, hex_string_new};

/// Worked.
const OK: i64 = 0;
/// `NotFound`: no such file, or no such directory on its path.
const NOT_FOUND: i64 = 1;
/// `PermissionDenied`.
const PERMISSION_DENIED: i64 = 2;
/// `Other`, described by the problem text.
const OTHER: i64 = 3;

thread_local! {
    /// How the last call went, and the text for `Other`.
    static LAST: RefCell<(i64, String)> = const { RefCell::new((OK, String::new())) };
}

/// Sets the outcome for this thread. Not inlined: a caller that waited
/// may be on another thread than before the wait, and must not keep the
/// address of the old thread's outcome.
#[inline(never)]
fn set_last(last: (i64, String)) {
    LAST.with(|l| *l.borrow_mut() = last);
}

fn record(path: &str, outcome: Result<(), std::io::Error>) {
    let last = match outcome {
        Ok(()) => (OK, String::new()),
        Err(e) => match e.kind() {
            ErrorKind::NotFound => (NOT_FOUND, String::new()),
            ErrorKind::PermissionDenied => (PERMISSION_DENIED, String::new()),
            _ => (OTHER, format!("{path}: {}", describe(&e))),
        },
    };
    set_last(last);
}

/// The system's description of `e`, without Rust's `(os error 21)`.
fn describe(e: &std::io::Error) -> String {
    let text = e.to_string();
    match text.find(" (os error") {
        Some(end) => text[..end].to_string(),
        None => text,
    }
}

unsafe fn text<'a>(object: *const Header) -> &'a str {
    std::str::from_utf8_unchecked(bytes(object))
}

fn string(text: &str) -> *mut Header {
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// The text of the file at `path`, or `""` when it cannot be read; the
/// outcome goes to [`hex_fs_status`]. A file that is not UTF-8 is `Other`
/// (D13). The file is read on the blocking pool, so a task parks meanwhile
/// (T66).
///
/// # Safety
///
/// `path` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_fs_read(path: *const Header) -> *mut Header {
    let path = text(path).to_string();
    let read = {
        let path = path.clone();
        blocking(move || std::fs::read(path))
    };
    // After the wait the task may be on another thread; the outcome is
    // recorded on the one it returns on, where `hex_fs_status` runs.
    match read {
        Ok(content) => match String::from_utf8(content) {
            Ok(content) => {
                record(&path, Ok(()));
                string(&content)
            }
            Err(_) => {
                let problem = format!("{path}: the file is not UTF-8 text");
                set_last((OTHER, problem));
                string("")
            }
        },
        Err(e) => {
            record(&path, Err(e));
            string("")
        }
    }
}

/// Writes `content` to the file at `path`, created or replaced; the
/// outcome goes to [`hex_fs_status`]. The write runs on the blocking pool.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_fs_write(path: *const Header, content: *const Header) {
    let path = text(path).to_string();
    let content = bytes(content).to_vec();
    let written = {
        let path = path.clone();
        blocking(move || std::fs::write(path, content))
    };
    record(&path, written);
}

/// How the last call went: 0 when it worked, then 1 for `NotFound`, 2 for
/// `PermissionDenied` and 3 for `Other`.
#[no_mangle]
pub extern "C" fn hex_fs_status() -> i64 {
    LAST.with(|l| l.borrow().0)
}

/// What went wrong in the last call, for `Other`: the path and the
/// system's description.
#[no_mangle]
pub extern "C" fn hex_fs_problem() -> *mut Header {
    LAST.with(|l| string(&l.borrow().1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, live_objects, test_lock};

    fn owned(object: *mut Header) -> String {
        let s = unsafe { text(object) }.to_string();
        unsafe { hex_dec(object) };
        s
    }

    #[test]
    fn reads_writes_and_reports() {
        let _lock = test_lock();
        let live = live_objects();
        let dir = std::env::temp_dir().join(format!("hex-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        let path = string(file.to_str().unwrap());
        unsafe {
            let content = string("héllo\n");
            hex_fs_write(path, content);
            hex_dec(content);
            assert_eq!(hex_fs_status(), OK);
            assert_eq!(owned(hex_fs_read(path)), "héllo\n");
            assert_eq!(hex_fs_status(), OK);

            let missing = string(dir.join("none.txt").to_str().unwrap());
            assert_eq!(owned(hex_fs_read(missing)), "");
            assert_eq!(hex_fs_status(), NOT_FOUND);
            hex_dec(missing);

            let folder = string(dir.to_str().unwrap());
            hex_dec(hex_fs_read(folder));
            assert_eq!(hex_fs_status(), OTHER);
            let problem = owned(hex_fs_problem());
            assert!(problem.starts_with(dir.to_str().unwrap()), "{problem}");
            assert!(!problem.contains("os error"), "{problem}");
            hex_dec(folder);

            std::fs::write(&file, [0xff, 0xfe]).unwrap();
            hex_dec(hex_fs_read(path));
            assert_eq!(hex_fs_status(), OTHER);
            assert!(owned(hex_fs_problem()).ends_with(": the file is not UTF-8 text"));
            hex_dec(path);
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(live_objects(), live);
    }
}
