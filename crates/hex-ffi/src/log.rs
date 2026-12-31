//! What an app prints on Android, where nobody sees its output: each line
//! goes to the system's log, as `adb logcat -s hex` shows it (D479).

use std::ffi::{c_char, c_int, CString};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::fd::FromRawFd;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Mutex, Once};
use std::time::Duration;

#[link(name = "log")]
extern "C" {
    fn __android_log_write(level: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

extern "C" {
    fn pipe2(ends: *mut c_int, flags: c_int) -> c_int;
    fn dup2(from: c_int, to: c_int) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(file: c_int) -> c_int;
    fn atexit(function: extern "C" fn()) -> c_int;
}

/// Closed in the programs that this one starts, but for what they print.
const CLOEXEC: c_int = 0o2000000;
const WRITE_ONLY: c_int = 1;
/// The system cuts a longer line off.
const LONGEST: usize = 4000;
const INFO: c_int = 4;

/// Hears when the last line is in the log.
static ENDED: Mutex<Option<Receiver<()>>> = Mutex::new(None);

/// Sends what the program prints to the log, from now on. Without it the
/// program goes on.
pub fn log_output() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut ends = [0; 2];
        // SAFETY: `ends` has room for the two it writes, of which the first
        // belongs to the file from here on, and the other is closed once.
        let printed = unsafe {
            if pipe2(ends.as_mut_ptr(), CLOEXEC) != 0 {
                return;
            }
            dup2(ends[1], 1);
            dup2(ends[1], 2);
            close(ends[1]);
            File::from_raw_fd(ends[0])
        };
        let (ended, hears) = channel();
        *ENDED.lock().unwrap_or_else(|e| e.into_inner()) = Some(hears);
        std::thread::spawn(move || {
            let lines = BufReader::new(printed).split(b'\n');
            for line in lines.map_while(Result::ok) {
                write(line);
            }
            let _ = ended.send(());
        });
        // SAFETY: a function that needs nothing.
        unsafe { atexit(finish) };
    });
}

fn write(mut line: Vec<u8>) {
    line.retain(|byte| *byte != 0);
    let parts = line.chunks(LONGEST);
    for part in parts {
        if let Ok(text) = CString::new(part) {
            // SAFETY: two texts that end with a zero.
            unsafe { __android_log_write(INFO, c"hex".as_ptr(), text.as_ptr()) };
        }
    }
}

/// Waits for the last lines, as a program that ends by a panic prints them
/// just before. A program it started may go on printing, so not for long.
extern "C" fn finish() {
    // SAFETY: with these two gone the pipe has nobody who writes.
    unsafe {
        let nowhere = open(c"/dev/null".as_ptr(), WRITE_ONLY);
        dup2(nowhere, 1);
        dup2(nowhere, 2);
    }
    let ended = ENDED.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(ended) = ended {
        let _ = ended.recv_timeout(Duration::from_secs(1));
    }
}
