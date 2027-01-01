//! Console output. Standard output is buffered and flushed when the program
//! ends, when it panics, and before anything goes to standard error, so the
//! two keep their order in a terminal (D7). To a terminal it is also
//! written at the end of every line, so the output of a program that runs
//! for long, as under `hex dev`, shows as it comes (D36). To a pipe or a
//! file, what is buffered waits for [`DELAY`] at most, so the log of a
//! server or a worker shows as it runs, and one that is killed loses no
//! more than that (D380).
//!
//! Like every runtime function, these borrow their object arguments: the
//! caller keeps its reference.

use std::io::{ErrorKind, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, Once, TryLockError};
use std::time::Duration;

use crate::value::abi;

/// Standard output is written once this much is buffered.
const BUFFER: usize = 8 * 1024;

/// How long output to a pipe or a file is buffered at most.
const DELAY: Duration = Duration::from_millis(100);

/// Bytes collected for a writer, written in large pieces.
struct Buffered<W: Write> {
    bytes: Vec<u8>,
    out: W,
    /// Whether every line is written when it ends; found on the first
    /// write for standard output.
    lines: Option<bool>,
}

impl<W: Write> Buffered<W> {
    fn write(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
        let lines = *self
            .lines
            .get_or_insert_with(|| std::io::stdout().is_terminal());
        if self.bytes.len() >= BUFFER || (lines && bytes.contains(&b'\n')) {
            self.flush();
        }
    }

    fn flush(&mut self) {
        // Output that cannot be written (a full disk, or the log of a server
        // that nobody reads) is dropped, as there is nowhere to report it.
        let _ = self.out.write_all(&self.bytes);
        let _ = self.out.flush();
        self.bytes.clear();
        // One long line does not keep its room for the rest of the program.
        self.bytes.shrink_to(8 * BUFFER);
    }
}

/// The process's standard output, without Rust's own line buffering.
struct Stdout;

impl Write for Stdout {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // In pieces, so that `exit` sees that a slow reader still reads.
        let piece = &bytes[..bytes.len().min(BUFFER)];
        let taken = writing(|| patiently(1, || std::io::stdout().lock().write(piece)));
        TAKEN.fetch_add(1, Ordering::Relaxed);
        taken.inspect_err(unread)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        writing(|| patiently(1, || std::io::stdout().lock().flush()))
    }
}

/// Whether the program is a server, or was one.
static SERVER: AtomicBool = AtomicBool::new(false);

/// Says that the program is a server. Who reads its log may end before it
/// does: it goes on then, without that, also once it has stopped serving and
/// puts away what it has (D489).
pub(crate) fn serves() {
    SERVER.store(true, Ordering::Relaxed);
}

/// After a write of output that failed: ends the program if nobody reads it
/// any more, as others end there, unless it is a server (D488).
fn unread(error: &std::io::Error) {
    if error.kind() == ErrorKind::BrokenPipe && !SERVER.load(Ordering::Relaxed) {
        crate::system::nobody_reads_output();
    }
}

/// Whether the thread that has [`STDOUT`] is handing bytes to the system,
/// which may wait for whoever reads them.
static WRITING: AtomicBool = AtomicBool::new(false);

/// How many pieces of standard output the system has taken.
static TAKEN: AtomicUsize = AtomicUsize::new(0);

fn writing<T>(write: impl FnOnce() -> T) -> T {
    WRITING.store(true, Ordering::Relaxed);
    let done = write();
    WRITING.store(false, Ordering::Relaxed);
    done
}

/// Writes to the descriptor `fd` with `write`, and waits while it is full:
/// whoever made the pipe, or shares it, may have made it non-blocking.
fn patiently<T>(fd: i32, mut write: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    loop {
        match write() {
            Err(e) if e.kind() == ErrorKind::WouldBlock => crate::system::wait_writable(fd),
            done => return done,
        }
    }
}

static STDOUT: Mutex<Buffered<Stdout>> = Mutex::new(Buffered {
    bytes: Vec::new(),
    out: Stdout,
    lines: None,
});

/// Told when [`STDOUT`] holds bytes again after it was empty.
static HOLDS: Condvar = Condvar::new();

/// Whether the program is ending, and what it printed until then goes out.
static ENDING: AtomicBool = AtomicBool::new(false);

fn stdout() -> MutexGuard<'static, Buffered<Stdout>> {
    let out = STDOUT.lock().unwrap_or_else(|e| e.into_inner());
    if ENDING.load(Ordering::Relaxed) {
        // Another thread has called `exit`, and one that goes on printing
        // would keep it from the lock for ever. This one ends with the
        // program.
        drop(out);
        loop {
            std::thread::park();
        }
    }
    out
}

/// Ends a write to `out`, which was empty before it or not: what it holds
/// now is written later. While it holds bytes, the thread is on its way
/// already.
#[inline]
fn wrote(out: MutexGuard<'static, Buffered<Stdout>>, was_empty: bool) {
    if was_empty && !out.bytes.is_empty() && out.lines == Some(false) {
        drop(out);
        flush_later();
    }
}

/// Has a thread, started the first time, write what is buffered after
/// [`DELAY`]. Without the thread, output waits as it would for `flush`.
#[cold]
fn flush_later() {
    static START: Once = Once::new();
    START.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("hex-stdout".to_string())
            .spawn(|| loop {
                let held = HOLDS
                    .wait_while(stdout(), |out| out.bytes.is_empty())
                    .unwrap_or_else(|e| e.into_inner());
                drop(held);
                std::thread::sleep(DELAY);
                flush_stdout();
            });
    });
    HOLDS.notify_one();
}

/// Adds `bytes` to standard output.
pub fn write_stdout(bytes: &[u8]) {
    let mut out = stdout();
    let was_empty = out.bytes.is_empty();
    out.write(bytes);
    wrote(out, was_empty);
}

/// Writes what standard output has buffered.
pub fn flush_stdout() {
    stdout().flush();
}

/// Has what standard output holds written when the program ends in another
/// way than the end of `main`: a native crate may call `exit`.
pub fn flush_at_exit() {
    extern "C" fn flush() {
        if crate::system::is_copy_already() {
            return;
        }
        ENDING.store(true, Ordering::Relaxed);
        let mut looks = 0;
        let mut taken = TAKEN.load(Ordering::Relaxed);
        while looks < 100 {
            let mut out = match STDOUT.try_lock() {
                Ok(out) => out,
                Err(TryLockError::Poisoned(out)) => out.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    // A thread that is writing takes as long as whoever reads
                    // the output does, who may be slow, or never read. And
                    // this thread may hold the lock itself, if it ran out of
                    // memory with it.
                    let now = TAKEN.load(Ordering::Relaxed);
                    looks = if now == taken { looks + 1 } else { 0 };
                    taken = now;
                    let writing = WRITING.load(Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(if writing { 20 } else { 10 }));
                    continue;
                }
            };
            if !out.bytes.is_empty() {
                out.flush();
            }
            return;
        }
    }
    crate::system::at_exit(flush);
}

/// Writes what standard output has buffered and then `bytes` to standard
/// error, from the handler of a fault: with nothing but `write`, and
/// without what is buffered when the lock stays taken, as by the function
/// that failed.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
pub(crate) fn last_words(bytes: &[u8]) {
    // In a child of `fork` that is the program's to write.
    let looks = if crate::system::is_copy_already() {
        0
    } else {
        50
    };
    for _ in 0..looks {
        let mut out = match STDOUT.try_lock() {
            Ok(out) => out,
            Err(TryLockError::Poisoned(out)) => out.into_inner(),
            // Another thread writes: a moment.
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
        };
        crate::system::write_all(1, &out.bytes);
        // Another thread may fail before this one has ended the program.
        out.bytes.clear();
        break;
    }
    crate::system::write_all(2, bytes);
}

/// Writes `bytes` to standard error, after standard output.
pub fn write_stderr(bytes: &[u8]) {
    flush_stdout();
    // What `Stdout` is, without a buffer of its own.
    struct Stderr;
    impl Write for Stderr {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            patiently(2, || std::io::stderr().write(bytes)).inspect_err(unread)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let _ = Stderr.write_all(bytes);
}

/// `Console.log` for a string: the text and a line break (D12).
#[abi]
pub fn hex_console_log_string(text: &str) {
    let bytes = text.as_bytes();
    if crate::test::capture_stdout(bytes) {
        return;
    }
    let mut out = stdout();
    let was_empty = out.bytes.is_empty();
    out.write(bytes);
    out.write(b"\n");
    wrote(out, was_empty);
}

/// `Console.error` for a string, to standard error.
#[abi]
pub fn hex_console_error_string(text: &str) {
    let bytes = text.as_bytes();
    let mut line = Vec::with_capacity(bytes.len() + 1);
    line.extend_from_slice(bytes);
    line.push(b'\n');
    write_stderr(&line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_only_in_large_pieces_or_on_flush() {
        let mut buffered = Buffered {
            bytes: Vec::new(),
            out: Vec::new(),
            lines: Some(false),
        };
        buffered.write(b"hello\n");
        assert!(buffered.out.is_empty());
        buffered.flush();
        assert_eq!(buffered.out, b"hello\n");
        buffered.write(&vec![b'x'; BUFFER]);
        assert_eq!(buffered.out.len(), 6 + BUFFER);
        assert!(buffered.bytes.is_empty());
    }

    #[test]
    fn writes_each_line_to_a_terminal() {
        let mut buffered = Buffered {
            bytes: Vec::new(),
            out: Vec::new(),
            lines: Some(true),
        };
        buffered.write(b"hello");
        assert!(buffered.out.is_empty());
        buffered.write(b"\n");
        assert_eq!(buffered.out, b"hello\n");
    }
}
