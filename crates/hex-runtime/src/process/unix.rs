//! Children of the system, on Unix (see the module's notes).

#[cfg(target_os = "macos")]
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::process::{ChildStderr, ChildStdin, ChildStdout};
use std::sync::Arc;

use hex_ffi::Bytes;
use mio::unix::pipe::{Receiver, Sender};
use mio::Interest;

use super::{cancelled, failure, lock, Failure, Finished};
use super::{NOT_FOUND, OTHER, PERMISSION_DENIED};
use crate::net::wait_for;
use crate::reactor::{register, Registration, Wait};
use crate::sync::atomic::{AtomicBool, Ordering};
use crate::sync::Mutex;
use crate::task::Waker;

/// How much one read takes from a pipe, as a socket's (`Net`).
const CHUNK: usize = 64 * 1024;

/// The signals `Process.kill` sends, in the order of `Process.signal`.
const SIGNALS: [libc::c_int; 14] = [
    libc::SIGTERM,
    libc::SIGKILL,
    libc::SIGINT,
    libc::SIGHUP,
    libc::SIGQUIT,
    libc::SIGUSR1,
    libc::SIGUSR2,
    libc::SIGSTOP,
    libc::SIGCONT,
    libc::SIGTSTP,
    libc::SIGALRM,
    libc::SIGPIPE,
    libc::SIGABRT,
    libc::SIGWINCH,
];

/// The name of signal `n`, the same on every system.
fn signal_name(n: libc::c_int) -> String {
    let name = match n {
        libc::SIGHUP => "SIGHUP",
        libc::SIGINT => "SIGINT",
        libc::SIGQUIT => "SIGQUIT",
        libc::SIGILL => "SIGILL",
        libc::SIGTRAP => "SIGTRAP",
        libc::SIGABRT => "SIGABRT",
        libc::SIGBUS => "SIGBUS",
        libc::SIGFPE => "SIGFPE",
        libc::SIGKILL => "SIGKILL",
        libc::SIGUSR1 => "SIGUSR1",
        libc::SIGSEGV => "SIGSEGV",
        libc::SIGUSR2 => "SIGUSR2",
        libc::SIGPIPE => "SIGPIPE",
        libc::SIGALRM => "SIGALRM",
        libc::SIGTERM => "SIGTERM",
        libc::SIGCHLD => "SIGCHLD",
        libc::SIGCONT => "SIGCONT",
        libc::SIGSTOP => "SIGSTOP",
        libc::SIGTSTP => "SIGTSTP",
        libc::SIGTTIN => "SIGTTIN",
        libc::SIGTTOU => "SIGTTOU",
        libc::SIGURG => "SIGURG",
        libc::SIGXCPU => "SIGXCPU",
        libc::SIGXFSZ => "SIGXFSZ",
        libc::SIGVTALRM => "SIGVTALRM",
        libc::SIGPROF => "SIGPROF",
        libc::SIGWINCH => "SIGWINCH",
        libc::SIGIO => "SIGIO",
        libc::SIGSYS => "SIGSYS",
        _ => return format!("SIG{n}"),
    };
    name.to_string()
}

/// The parent's end of one pipe, with its registration (dropped first, so
/// the reactor stops reporting the pipe before it closes).
struct Pipe<T> {
    registration: Registration,
    end: T,
}

/// One end of a pipe (`P`, a [`Pipe`]), held by the task using it: it is
/// taken out of its place while a task waits on it, since a lock cannot be
/// held across a park, and `busy` keeps a second task out meanwhile.
struct Slot<P> {
    place: Mutex<Place<P>>,
    busy: AtomicBool,
    /// What a `wait` read that was cancelled before the end: the next bytes
    /// of the child's output, before those in the pipe.
    kept: Mutex<Kept>,
}

/// Output that was read and not given yet: `bytes` from `at` on.
#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    at: usize,
}

impl Kept {
    /// Up to `most` of it, as a copy of its own. What is given goes once it
    /// is half of what is held, so a byte moves once on average, however
    /// much is left.
    fn next(&mut self, most: usize) -> Option<Vec<u8>> {
        let left = &self.bytes[self.at..];
        if left.is_empty() {
            return None;
        }
        let piece = left[..left.len().min(most)].to_vec();
        self.at += piece.len();
        if self.at * 2 >= self.bytes.len() {
            self.bytes = self.bytes.split_off(self.at);
            self.at = 0;
        }
        Some(piece)
    }

    /// All of it.
    fn take(&mut self) -> Vec<u8> {
        let mut kept = std::mem::take(self);
        kept.bytes.drain(..kept.at);
        kept.bytes
    }

    /// Puts `read` back, before what is here.
    fn put_back(&mut self, mut read: Vec<u8>) {
        read.append(&mut self.take());
        self.bytes = read;
    }
}

struct Place<P> {
    pipe: Option<P>,
    /// Whether the pipe is to close: a call that has it then drops it when
    /// it is over, rather than put it back. Under one lock with `pipe`, so
    /// that whichever comes second, [`Slot::close`] or the end of the call,
    /// finds what the first one did.
    closed: bool,
}

impl<P> Slot<P> {
    fn new(pipe: Option<P>) -> Slot<P> {
        Slot {
            place: Mutex::new(Place {
                pipe,
                closed: false,
            }),
            busy: AtomicBool::new(false),
            kept: Mutex::default(),
        }
    }

    /// Takes the pipe for one call, or says another task has it.
    fn take(&self, what: &str, program: &str) -> Result<Taken<'_, P>, Failure> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err(failure(
                OTHER,
                format!("{program}: another task is already using its {what} (EBUSY)"),
            ));
        }
        let pipe = lock(&self.place).pipe.take();
        Ok(Taken { slot: self, pipe })
    }

    /// Closes the pipe: now, or once the call that has it is over.
    fn close(&self) {
        let mut place = lock(&self.place);
        place.closed = true;
        let pipe = place.pipe.take();
        drop(place);
        drop(pipe);
    }
}

/// A pipe taken from its [`Slot`], put back when the call ends; `None`
/// once it is closed.
struct Taken<'a, P> {
    slot: &'a Slot<P>,
    pipe: Option<P>,
}

impl<P> Drop for Taken<'_, P> {
    fn drop(&mut self) {
        {
            let mut place = lock(&self.slot.place);
            if !place.closed {
                place.pipe = self.pipe.take();
            }
        }
        self.slot.busy.store(false, Ordering::Release);
    }
}

/// What a `wait` has read of a child's output; the child keeps it unless
/// the wait comes to its end.
struct Output<'a> {
    child: &'a Real,
    out: Vec<u8>,
    err: Vec<u8>,
}

impl Drop for Output<'_> {
    fn drop(&mut self) {
        let parts = [
            (&self.child.stdout, &mut self.out),
            (&self.child.stderr, &mut self.err),
        ];
        for (slot, read) in parts {
            lock(&slot.kept).put_back(std::mem::take(read));
        }
    }
}

/// A child of the system.
pub struct Real {
    pid: libc::pid_t,
    pub(super) exit: Arc<Exit>,
    stdin: Slot<Pipe<Sender>>,
    stdout: Slot<Pipe<Receiver>>,
    stderr: Slot<Pipe<Receiver>>,
}

/// How a child ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Status {
    Code(i32),
    Signal(i32),
    /// Reaped by someone else: code in Rust that waits for any child.
    Unknown,
}

/// A child's exit, which its thread sets and tasks wait for.
#[derive(Default)]
pub(super) struct Exit {
    state: Mutex<ExitState>,
}

#[derive(Default)]
struct ExitState {
    status: Option<Status>,
    waiting: Vec<Waker>,
}

/// The thread that waits for `pid` and reaps it.
fn watch(pid: libc::pid_t, exit: &Exit) {
    loop {
        // SAFETY: a zeroed `siginfo_t` for `waitid` to fill.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: waiting for our own child, without reaping it.
        unsafe {
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        // Reaped under the lock, so `kill` never signals the id once it is
        // free to be given to another process, and without waiting: macOS
        // gives back from `waitid` for a child that only stopped too. Its
        // stop is taken here, so that the next `waitid` waits.
        let mut state = lock(&exit.state);
        let mut raw = 0;
        // SAFETY: asking about our own child, and reaping it if it ended.
        let r = unsafe { libc::waitpid(pid, &mut raw, libc::WNOHANG | libc::WUNTRACED) };
        let interrupted = || std::io::Error::last_os_error().kind() == ErrorKind::Interrupted;
        if r == 0 || (r == pid && libc::WIFSTOPPED(raw)) || (r < 0 && interrupted()) {
            continue;
        }
        state.status = Some(match r == pid {
            true if libc::WIFSIGNALED(raw) => Status::Signal(libc::WTERMSIG(raw)),
            true => Status::Code(libc::WEXITSTATUS(raw)),
            false => Status::Unknown,
        });
        for waker in state.waiting.drain(..) {
            waker.wake();
        }
        return;
    }
}

/// Parks the running task until something it registered for wakes it, or
/// until it is cancelled: gives `false` then. Code that is not a task of
/// the scheduler sleeps a little instead.
fn park_once() -> bool {
    if !crate::task::can_park() {
        std::thread::sleep(std::time::Duration::from_millis(1));
        return !crate::scope::cancelled();
    }
    let mut parked = false;
    crate::scope::park_until(|| std::mem::replace(&mut parked, true))
}

impl Exit {
    /// Waits until the child has ended, or the task is cancelled.
    pub(super) fn wait(&self) -> Option<Status> {
        let me = Waker::current();
        let found = loop {
            {
                let mut state = lock(&self.state);
                if let Some(status) = state.status {
                    break Some(status);
                }
                if let Some(me) = me {
                    if !state.waiting.contains(&me) {
                        state.waiting.push(me);
                    }
                }
            }
            if !park_once() {
                break None;
            }
        };
        // Nothing may wake this task once it goes on.
        if let Some(me) = me {
            lock(&self.state).waiting.retain(|w| *w != me);
        }
        found
    }
}

impl Real {
    /// Starts `program` (see [`super::process_spawn`]), with only the
    /// variables `env` if given.
    pub fn spawn(
        program: &str,
        args: Vec<String>,
        cwd: &str,
        env: Option<Vec<(String, String)>>,
    ) -> Result<Real, Failure> {
        // A child that closed its stdin is `EPIPE` for a write, as in Node,
        // not the end of this program.
        crate::system::ignore_sigpipe();
        crate::system::remember_children();
        if !cwd.is_empty() {
            // Checked first: the system says `ENOENT` for a missing folder as
            // for a missing program, and the program would be blamed.
            match std::fs::metadata(cwd) {
                Ok(m) if m.is_dir() => {}
                Ok(_) => {
                    return Err(failure(
                        OTHER,
                        format!("{program}: the cwd {cwd} is not a folder"),
                    ))
                }
                Err(e) => {
                    return Err(failure(
                        OTHER,
                        format!("{program}: the cwd {cwd}: {}", crate::fs::describe(&e)),
                    ))
                }
            }
        }
        let started = crate::system::start_child(|| start(program, args, cwd, env));
        let (pid, stdin, stdout, stderr) = match started? {
            Ok(started) => started,
            Err(e) => {
                return Err(match e.kind() {
                    ErrorKind::NotFound => failure(NOT_FOUND, program),
                    ErrorKind::PermissionDenied => failure(PERMISSION_DENIED, program),
                    _ => failure(OTHER, format!("{program}: {}", crate::fs::describe(&e))),
                })
            }
        };
        let exit = Arc::new(Exit::default());
        let pipes = (|| -> std::io::Result<_> {
            let stdin = pipe_out(stdin)?;
            let stdout = pipe_in(stdout)?;
            let stderr = pipe_in(stderr)?;
            Ok((stdin, stdout, stderr))
        })();
        let watching = {
            let exit = exit.clone();
            std::thread::Builder::new()
                .name("hex-process".to_string())
                .stack_size(64 * 1024)
                .spawn(move || watch(pid, &exit))
        };
        let problem = match (pipes, watching) {
            (Ok((stdin, stdout, stderr)), Ok(_)) => {
                return Ok(Real {
                    pid,
                    exit,
                    stdin: Slot::new(stdin),
                    stdout: Slot::new(stdout),
                    stderr: Slot::new(stderr),
                });
            }
            (Err(e), Ok(_)) => e,
            (_, Err(e)) => {
                // No thread to reap it: this call does, after ending it.
                // SAFETY: signalling and reaping our own child, not reaped yet.
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                    let mut raw = 0;
                    while libc::waitpid(pid, &mut raw, 0) < 0
                        && std::io::Error::last_os_error().kind() == ErrorKind::Interrupted
                    {
                    }
                }
                return Err(failure(
                    OTHER,
                    format!("{program}: {}", crate::fs::describe(&e)),
                ));
            }
        };
        let _ = kill(&exit, pid, libc::SIGKILL);
        Err(failure(
            OTHER,
            format!("{program}: {}", crate::fs::describe(&problem)),
        ))
    }

    pub fn pid(&self) -> i64 {
        self.pid as i64
    }

    /// Sends `SIGNALS[signal]`; whether it was sent.
    pub fn kill(&self, signal: i64) -> bool {
        let n = usize::try_from(signal)
            .ok()
            .and_then(|i| SIGNALS.get(i))
            .copied()
            .unwrap_or(libc::SIGTERM);
        kill(&self.exit, self.pid, n)
    }

    /// Writes all of `data` to its stdin.
    pub fn write(&self, program: &str, data: &[u8]) -> Result<i64, Failure> {
        let mut taken = self.stdin.take("stdin", program)?;
        let ended = || failure(OTHER, format!("{}: its stdin is closed (EPIPE)", program));
        let Some(pipe) = &taken.pipe else {
            return Err(ended());
        };
        let mut written = 0;
        while written < data.len() {
            match (&pipe.end).write(&data[written..]) {
                Ok(n) => written += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if let Wait::Cancelled = wait_for(&pipe.registration, false, None) {
                        return Err(cancelled());
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::BrokenPipe => {
                    taken.pipe = None;
                    return Err(ended());
                }
                Err(e) => {
                    return Err(failure(
                        OTHER,
                        format!("{}: stdin: {}", program, crate::fs::describe(&e)),
                    ))
                }
            }
        }
        Ok(written as i64)
    }

    /// Closes its stdin.
    pub fn end(&self) {
        self.stdin.close();
    }

    /// The next bytes of its stdout, or its stderr (`which` 2).
    pub fn read(&self, program: &str, which: i64) -> Result<Option<Bytes>, Failure> {
        let (slot, name) = if which == 2 {
            (&self.stderr, "stderr")
        } else {
            (&self.stdout, "stdout")
        };
        let mut taken = slot.take(name, program)?;
        if let Some(piece) = lock(&slot.kept).next(CHUNK) {
            return Ok(Some(Bytes::from(piece)));
        }
        let Some(pipe) = &taken.pipe else {
            return Ok(None);
        };
        let mut buffer = vec![0; CHUNK];
        loop {
            match (&pipe.end).read(&mut buffer) {
                Ok(0) => {
                    taken.pipe = None;
                    return Ok(None);
                }
                Ok(n) => {
                    buffer.truncate(n);
                    return Ok(Some(Bytes::from(buffer)));
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if let Wait::Cancelled = wait_for(&pipe.registration, true, None) {
                        return Err(cancelled());
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    return Err(failure(
                        OTHER,
                        format!("{}: {name}: {}", program, crate::fs::describe(&e)),
                    ))
                }
            }
        }
    }

    /// Writes `input`, reads the rest of its output, and waits for its end.
    pub fn wait(&self, program: &str, input: &[u8]) -> Result<Finished, Failure> {
        let mut stdin = self.stdin.take("stdin", program)?;
        let mut stdout = self.stdout.take("stdout", program)?;
        let mut stderr = self.stderr.take("stderr", program)?;
        let mut output = Output {
            child: self,
            out: lock(&self.stdout.kept).take(),
            err: lock(&self.stderr.kept).take(),
        };
        let mut written = 0;
        loop {
            let mut moved = false;
            // Input first: what it writes may be what the child waits for.
            if let Some(pipe) = &stdin.pipe {
                if written == input.len() {
                    stdin.pipe = None;
                    moved = true;
                } else {
                    match (&pipe.end).write(&input[written..]) {
                        Ok(n) => {
                            written += n;
                            moved = true;
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                        Err(e) if e.kind() == ErrorKind::Interrupted => moved = true,
                        // A child that does not read all of its input, such as
                        // `head`, is no error.
                        Err(e) if e.kind() == ErrorKind::BrokenPipe => {
                            stdin.pipe = None;
                            moved = true;
                        }
                        Err(e) => {
                            return Err(failure(
                                OTHER,
                                format!("{program}: stdin: {}", crate::fs::describe(&e)),
                            ))
                        }
                    }
                }
            }
            for (taken, into, name) in [
                (&mut stdout, &mut output.out, "stdout"),
                (&mut stderr, &mut output.err, "stderr"),
            ] {
                let Some(pipe) = &taken.pipe else { continue };
                let mut chunk = [0; 16 * 1024];
                match (&pipe.end).read(&mut chunk) {
                    Ok(0) => {
                        taken.pipe = None;
                        moved = true;
                    }
                    Ok(n) => {
                        into.extend_from_slice(&chunk[..n]);
                        moved = true;
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(e) if e.kind() == ErrorKind::Interrupted => moved = true,
                    Err(e) => {
                        return Err(failure(
                            OTHER,
                            format!("{program}: {name}: {}", crate::fs::describe(&e)),
                        ))
                    }
                }
            }
            if stdin.pipe.is_none() && stdout.pipe.is_none() && stderr.pipe.is_none() {
                break;
            }
            if moved {
                continue;
            }
            // Waits for whichever pipe is ready first.
            let mut ready = false;
            if let Some(pipe) = &stdin.pipe {
                ready |= pipe.registration.poll_ready(false);
            }
            for taken in [&stdout, &stderr] {
                if let Some(pipe) = &taken.pipe {
                    ready |= pipe.registration.poll_ready(true);
                }
            }
            let going = ready || park_once();
            for pipe in [stdin.pipe.as_ref().map(|p| &p.registration)]
                .into_iter()
                .chain([&stdout, &stderr].map(|t| t.pipe.as_ref().map(|p| &p.registration)))
                .flatten()
            {
                pipe.forget_waiters();
            }
            if !going {
                return Err(cancelled());
            }
        }
        // The pipes are closed now: put back as closed. Those of the output
        // only once nothing can fail: were this to end before, a `read` in
        // between would say that nothing is left, and then give what `output`
        // puts back, which it does before they are.
        self.stdin.close();
        drop(stdin);
        let Some(status) = self.exit.wait() else {
            return Err(cancelled());
        };
        let (status, signal) = match status {
            Status::Code(code) => (Some(code as i64), None),
            Status::Signal(n) => (None, Some(signal_name(n))),
            Status::Unknown => {
                return Err(failure(
                    OTHER,
                    format!("{program}: its exit status was taken by other code (ECHILD)"),
                ))
            }
        };
        drop((stdout, stderr));
        let text = |read: &mut Vec<u8>| String::from_utf8_lossy(&std::mem::take(read)).into_owned();
        Ok(Finished {
            stdout: text(&mut output.out),
            stderr: text(&mut output.err),
            status,
            signal,
        })
    }
}

/// A child that runs its program, and this side of its pipes.
type Started = (
    libc::pid_t,
    Option<ChildStdin>,
    Option<ChildStdout>,
    Option<ChildStderr>,
);

/// Starts `program` with `fork` and `exec` (see the module's notes).
#[cfg(not(target_os = "macos"))]
fn start(
    program: &str,
    args: Vec<String>,
    cwd: &str,
    env: Option<Vec<(String, String)>>,
) -> Result<std::io::Result<Started>, Failure> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Any `pre_exec` makes std use `fork` and `exec` instead of
    // `posix_spawn`. This one has the program start with no signal blocked,
    // as Node does: a native crate may have blocked some on this thread, and
    // `kill` would do nothing (D496).
    // SAFETY: the closure makes calls that may be made between `fork` and
    // `exec`.
    unsafe {
        command.pre_exec(|| {
            let mut none = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::pthread_sigmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
            Ok(())
        });
    }
    if !cwd.is_empty() {
        command.current_dir(cwd);
    }
    if let Some(env) = env {
        command.env_clear();
        command.envs(env);
    }
    // The child holds nothing more once its pipes are taken. Dropping it
    // neither waits nor kills.
    Ok(command.spawn().map(|mut child| {
        let pid = child.id() as libc::pid_t;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        (pid, stdin, stdout, child.stderr.take())
    }))
}

/// Starts `program` with `posix_spawn`, as std's `Command` does. But that
/// has the program start with the signals blocked that are so on this thread,
/// and `kill` would do nothing to it (D496). To let them through here for
/// that moment is no way: a signal to this program then came to this thread,
/// and not to the one of a native crate that waits for it with `sigwait`,
/// and ended the program (D498).
#[cfg(target_os = "macos")]
fn start(
    program: &str,
    args: Vec<String>,
    cwd: &str,
    env: Option<Vec<(String, String)>>,
) -> Result<std::io::Result<Started>, Failure> {
    let path = env.as_ref().map(|env| {
        let last = env.iter().rfind(|(name, _)| name == "PATH");
        last.map(|(_, value)| value.as_str())
    });
    let file = locate(program, cwd, path).map_err(|code| failure(code, program))?;
    Ok(spawn_at(&file, program, args, cwd, env))
}

/// Starts `file`, which is called `program` for itself.
#[cfg(target_os = "macos")]
fn spawn_at(
    file: &std::path::Path,
    program: &str,
    args: Vec<String>,
    cwd: &str,
    env: Option<Vec<(String, String)>>,
) -> std::io::Result<Started> {
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, OwnedFd};

    /// A list that the system reads to its null.
    fn pointers(texts: &[CString]) -> Vec<*mut libc::c_char> {
        let texts = texts.iter().map(|text| text.as_ptr().cast_mut());
        texts.chain([std::ptr::null_mut()]).collect()
    }
    /// The child's end of a pipe, which is none of the first three: those it
    /// is copied to, and a copy to itself would be closed on `exec`.
    fn high(end: impl Into<OwnedFd>) -> std::io::Result<OwnedFd> {
        let end = end.into();
        match end.as_raw_fd() {
            0..=2 => end.try_clone(),
            _ => Ok(end),
        }
    }
    let done = |code: libc::c_int| match code {
        0 => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code)),
    };

    let file = CString::new(file.as_os_str().as_encoded_bytes())?;
    let cwd = CString::new(cwd)?;
    let args = std::iter::once(program.to_string()).chain(args);
    let args = args.map(CString::new).collect::<Result<Vec<_>, _>>()?;
    let args = (pointers(&args), args);
    // Of two values for one name, the later one.
    let env = env.map(|env| env.into_iter().collect::<BTreeMap<_, _>>());
    let env = env.map(|env| {
        let texts = env.iter().map(|(name, value)| format!("{name}={value}"));
        texts.map(CString::new).collect::<Result<Vec<_>, _>>()
    });
    let env = env.transpose()?.map(|env| (pointers(&env), env));

    let (stdin, to) = std::io::pipe()?;
    let (out, stdout) = std::io::pipe()?;
    let (err, stderr) = std::io::pipe()?;
    let ends = [high(stdin)?, high(stdout)?, high(stderr)?];

    /// What `posix_spawn` is to do, freed when this is dropped.
    struct Plan(libc::posix_spawnattr_t, libc::posix_spawn_file_actions_t);
    impl Drop for Plan {
        fn drop(&mut self) {
            // SAFETY: both were made, or are null, which is refused; neither
            // is used after this.
            unsafe {
                libc::posix_spawnattr_destroy(&mut self.0);
                libc::posix_spawn_file_actions_destroy(&mut self.1);
            }
        }
    }
    let mut plan = Plan(std::ptr::null_mut(), std::ptr::null_mut());
    let Plan(attributes, actions) = &mut plan;
    let mut pid = 0;
    // SAFETY: the plan is made before it is filled in, and every text and
    // list lives until the child runs its program, which is when the call
    // returns. Without an `env` that is the array of this program, of which
    // nothing is ever freed (see `environ.rs`).
    unsafe {
        done(libc::posix_spawnattr_init(attributes))?;
        done(libc::posix_spawn_file_actions_init(actions))?;
        for (end, its) in ends.iter().zip(0..) {
            let end = end.as_raw_fd();
            done(libc::posix_spawn_file_actions_adddup2(actions, end, its))?;
        }
        if !cwd.is_empty() {
            let cwd = cwd.as_ptr();
            done(libc::posix_spawn_file_actions_addchdir_np(actions, cwd))?;
        }
        let (mut blocked, mut usual) = (std::mem::zeroed(), std::mem::zeroed());
        libc::sigemptyset(&mut blocked);
        libc::sigemptyset(&mut usual);
        libc::sigaddset(&mut usual, libc::SIGPIPE);
        done(libc::posix_spawnattr_setsigmask(attributes, &blocked))?;
        done(libc::posix_spawnattr_setsigdefault(attributes, &usual))?;
        let flags = libc::POSIX_SPAWN_SETSIGMASK | libc::POSIX_SPAWN_SETSIGDEF;
        done(libc::posix_spawnattr_setflags(attributes, flags as _))?;
        let env = match &env {
            Some((env, _)) => env.as_ptr(),
            None => (*libc::_NSGetEnviron()).cast_const(),
        };
        let (file, args) = (file.as_ptr(), args.0.as_ptr());
        done(libc::posix_spawnp(
            &mut pid, file, actions, attributes, args, env,
        ))?;
    }
    let (to, out, err) = (OwnedFd::from(to), OwnedFd::from(out), OwnedFd::from(err));
    Ok((pid, Some(to.into()), Some(out.into()), Some(err.into())))
}

/// The file to start for `program`, where `posix_spawnp` does not find it
/// by itself: a name to look up on the `PATH` of a replaced environment
/// (`path`: `Some`, with the `PATH` it has, if any), and a relative path
/// with a `cwd`. Both are found here, as `execvp` in the child finds them.
/// Or the code of the failure.
#[cfg(target_os = "macos")]
fn locate(program: &str, cwd: &str, path: Option<Option<&str>>) -> Result<std::path::PathBuf, i64> {
    let from_cwd = |file: &std::path::Path| {
        let file = std::path::Path::new(cwd).join(file);
        std::path::absolute(&file).unwrap_or(file)
    };
    if program.contains('/') {
        return Ok(if cwd.is_empty() {
            program.into()
        } else {
            from_cwd(program.as_ref())
        });
    }
    let Some(path) = path else {
        return Ok(program.into());
    };
    let mut code = NOT_FOUND;
    // Without a `PATH`, the default of `execvp`.
    for dir in path.unwrap_or("/usr/bin:/bin").split(':') {
        // An empty entry is the folder the child runs in.
        let file = from_cwd(&std::path::Path::new(dir).join(program));
        if !file.is_file() {
            continue;
        }
        let Ok(name) = std::ffi::CString::new(file.as_os_str().as_encoded_bytes()) else {
            continue;
        };
        // SAFETY: a string that ends with NUL, which `access` only reads.
        if unsafe { libc::access(name.as_ptr(), libc::X_OK) } == 0 {
            return Ok(file);
        }
        code = PERMISSION_DENIED;
    }
    Err(code)
}

fn pipe_out(end: Option<std::process::ChildStdin>) -> std::io::Result<Option<Pipe<Sender>>> {
    let Some(end) = end else { return Ok(None) };
    let mut end = Sender::from(end);
    end.set_nonblocking(true)?;
    let registration = register(&mut end, Interest::WRITABLE)?;
    Ok(Some(Pipe { registration, end }))
}

fn pipe_in<T: Into<Receiver>>(end: Option<T>) -> std::io::Result<Option<Pipe<Receiver>>> {
    let Some(end) = end else { return Ok(None) };
    let mut end: Receiver = end.into();
    end.set_nonblocking(true)?;
    let registration = register(&mut end, Interest::READABLE)?;
    Ok(Some(Pipe { registration, end }))
}

fn kill(exit: &Exit, pid: libc::pid_t, signal: libc::c_int) -> bool {
    let state = lock(&exit.state);
    // SAFETY: the child is not reaped while the lock is held, so `pid` is
    // still ours.
    let sent = state.status.is_none() && unsafe { libc::kill(pid, signal) } == 0;
    drop(state);
    sent
}

#[cfg(all(test, feature = "loom"))]
#[path = "../models/process.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn input_that_cannot_be_written_is_told() {
        // Attack round 31 (D487): any error was taken for a child that reads
        // no more, and the run was `Ok` with a part of the input.
        use std::os::fd::AsRawFd;
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            let cat = || Real::spawn("cat", Vec::new(), "", None).unwrap();
            let read = cat().wait("cat", b"some").unwrap();
            assert_eq!(read.stdout, "some");
            let child = cat();
            let none = std::fs::File::open("/dev/null").unwrap();
            let taken = child.stdin.take("stdin", "cat").unwrap();
            let end = taken.pipe.as_ref().unwrap().end.as_raw_fd();
            // SAFETY: two open descriptors. The pipe is closed by it, and its
            // place is taken by one that cannot be written to.
            assert_eq!(unsafe { libc::dup2(none.as_raw_fd(), end) }, end);
            drop(taken);
            let failed = child.wait("cat", b"some").err().unwrap();
            assert!(
                failed.message.starts_with("cat: stdin: "),
                "{}",
                failed.message
            );
        })
        .unwrap();
    }

    #[test]
    fn what_a_cut_wait_read_is_given_piece_by_piece() {
        let output: Vec<u8> = (0..1000).map(|n| n as u8).collect();
        let mut kept = Kept::default();
        assert_eq!(kept.next(64), None);
        kept.put_back(output.clone());
        let mut given = Vec::new();
        while let Some(piece) = kept.next(64) {
            // A piece has no room for the rest, and the rest goes as it is
            // given.
            assert!(piece.capacity() < 128, "{}", piece.capacity());
            given.extend(piece);
            let left = output.len() - given.len();
            assert!(kept.bytes.len() <= 2 * left + 64, "{left}");
            if given.len() == 320 {
                // Another `wait`, which is cut too.
                let rest = kept.take();
                assert_eq!(rest, &output[320..]);
                kept.put_back(rest[100..].to_vec());
                kept.put_back(rest[..100].to_vec());
            }
        }
        assert!(given == output);
        assert_eq!(kept.take(), b"");
    }
}
