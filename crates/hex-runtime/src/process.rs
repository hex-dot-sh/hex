//! Child processes for `Process` (stdlib §4, T161, D108, D163). Unix only
//! (D113).
//!
//! A child is started with `std::process::Command`, never through a shell:
//! its pipes are made close-on-exec, the program is looked up on `PATH`
//! (the child's own `PATH` when `~env` replaces it, as Node does), and an
//! `exec` that fails comes back as the error it was, so a program that is
//! not there is `NotFound` and not a panic. For that the child is started
//! on Linux with `fork` and `exec`, whose failure comes back through a
//! close-on-exec pipe, not with glibc's `posix_spawn`: under x86-64
//! emulation (an amd64 container on an arm64 Mac) `posix_spawn` cannot tell
//! that `exec` failed, and a missing program would start and exit with 127.
//! On macOS it is `posix_spawn`, always (`locate`): `fork` runs handlers of
//! the system's libraries in the child, which abort it with `SIGKILL` when
//! another thread was using one of them for the first time. The child
//! starts with no signal blocked and `SIGPIPE` back to its default, even
//! though the runtime ignores `SIGPIPE` (Node does the same).
//!
//! **Pipes.** The parent's ends of the child's stdin, stdout and stderr are
//! non-blocking and registered with the reactor, so a task that waits for
//! one parks and holds up no worker. [`process_wait`] writes the input,
//! and reads stdout and stderr, in one loop that waits for whichever is
//! ready first: a child that fills its stderr while the parent waits for
//! its stdout cannot leave both waiting for each other.
//!
//! **Exit.** Every child gets a thread of its own, which waits for it
//! with `waitid(WNOWAIT)` and then reaps it under the child's lock. So the
//! child is always reaped, also when no task waits for it, its handle is
//! dropped, or the task that held it panicked; and `kill` (under the same
//! lock) never signals a process id the system has given to another
//! process since. The status is read with `WIFEXITED` and `WTERMSIG`, and
//! a signal is named as on every system (`SIGKILL`), never by its number,
//! which differs between macOS and Linux.
//!
//! **Mocks.** Inside `Process.withMock` a child is one of the mock's
//! programs: its output is canned, and what is written to it is logged.
//!
//! The functions are written with `hex-ffi`, like `file.rs`:
//! `process_spawn` is the symbol `hex_export_hex_runtime_processSpawn`.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use hex_ffi::{export, opaque, record, Bytes, HexOpaque};
use mio::unix::pipe::{Receiver, Sender};
use mio::Interest;

use crate::net::wait_for;
use crate::reactor::{register, Registration, Wait};
use crate::task::Waker;

/// The codes of `Process.processError`, as `lib/hex/Process.hex` reads
/// them; `CANCELLED` is no error, but the task's cancellation.
const NOT_FOUND: i64 = 1;
const PERMISSION_DENIED: i64 = 2;
const OTHER: i64 = 3;
const CANCELLED: i64 = 4;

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

/// Why a call failed: the `code` of `Process.processError` and its text
/// (the program for `NotFound` and `PermissionDenied`).
#[record]
#[derive(Debug, PartialEq)]
pub struct Failure {
    pub code: i64,
    pub message: String,
}

fn failure(code: i64, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
    }
}

fn cancelled() -> Failure {
    failure(CANCELLED, "")
}

/// What a child left: its output, as text with U+FFFD for what is not
/// UTF-8, and its exit code or the signal that ended it.
#[record]
#[derive(Debug, PartialEq)]
pub struct Finished {
    pub stdout: String,
    pub stderr: String,
    pub status: Option<i64>,
    pub signal: Option<String>,
}

/// A call `Process.withMock` logged: the program, its arguments, and what
/// was written to its stdin.
#[record]
#[derive(Debug, PartialEq, Clone)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: String,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A child process, real or a mock's.
#[opaque]
pub struct ChildProcess {
    program: String,
    kind: Kind,
}

enum Kind {
    Real(Real),
    Mock(MockChild),
}

/// The parent's end of one pipe, with its registration (dropped first, so
/// the reactor stops reporting the pipe before it closes).
struct Pipe<T> {
    registration: Registration,
    end: T,
}

/// One end of a pipe, held by the task using it: it is taken out of its
/// place while a task waits on it, since a lock cannot be held across a
/// park, and `busy` keeps a second task out meanwhile.
struct Slot<T> {
    pipe: Mutex<Option<Pipe<T>>>,
    busy: AtomicBool,
    /// Set by `end` while a write has the pipe: the writer closes it.
    closed: AtomicBool,
}

impl<T> Slot<T> {
    fn new(pipe: Option<Pipe<T>>) -> Slot<T> {
        Slot {
            pipe: Mutex::new(pipe),
            busy: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }
    }

    /// Takes the pipe for one call, or says another task has it.
    fn take(&self, what: &str, program: &str) -> Result<Taken<'_, T>, Failure> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err(failure(
                OTHER,
                format!("{program}: another task is already using its {what} (EBUSY)"),
            ));
        }
        let pipe = lock(&self.pipe).take();
        Ok(Taken { slot: self, pipe })
    }
}

/// A pipe taken from its [`Slot`], put back when the call ends; `None`
/// once it is closed.
struct Taken<'a, T> {
    slot: &'a Slot<T>,
    pipe: Option<Pipe<T>>,
}

impl<T> Drop for Taken<'_, T> {
    fn drop(&mut self) {
        let pipe = self.pipe.take();
        if !self.slot.closed.load(Ordering::Acquire) {
            *lock(&self.slot.pipe) = pipe;
        }
        self.slot.busy.store(false, Ordering::Release);
    }
}

struct Real {
    pid: libc::pid_t,
    exit: Arc<Exit>,
    stdin: Slot<Sender>,
    stdout: Slot<Receiver>,
    stderr: Slot<Receiver>,
}

/// How a child ended.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Status {
    Code(i32),
    Signal(i32),
    /// Reaped by someone else: code in Rust that waits for any child.
    Unknown,
}

/// A child's exit, which its thread sets and tasks wait for.
#[derive(Default)]
struct Exit {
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
        let r = unsafe {
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        if r == 0 || std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
            break;
        }
    }
    // Reaped under the lock, so `kill` never signals the id once it is
    // free to be given to another process.
    let mut state = lock(&exit.state);
    let mut raw = 0;
    let status = loop {
        // SAFETY: reaping our own child.
        let r = unsafe { libc::waitpid(pid, &mut raw, 0) };
        if r == pid {
            break if libc::WIFSIGNALED(raw) {
                Status::Signal(libc::WTERMSIG(raw))
            } else {
                Status::Code(libc::WEXITSTATUS(raw))
            };
        }
        if r < 0 && std::io::Error::last_os_error().kind() == ErrorKind::Interrupted {
            continue;
        }
        break Status::Unknown;
    };
    state.status = Some(status);
    for waker in state.waiting.drain(..) {
        waker.wake();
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
    fn wait(&self) -> Option<Status> {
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

/// The mocks of `Process.withMock`: answers by program, and the calls
/// made.
#[derive(Default)]
pub struct Mocks {
    answers: Mutex<HashMap<String, Finished>>,
    calls: Mutex<Vec<Call>>,
}

/// The mocks as Hex holds them.
#[opaque]
pub struct ProcessMock {
    mocks: Arc<Mocks>,
}

/// A mock's child: its output not read yet, and its place in the log.
struct MockChild {
    mocks: Arc<Mocks>,
    call: usize,
    stdout: Mutex<Vec<u8>>,
    stderr: Mutex<Vec<u8>>,
    status: Option<i64>,
    signal: Option<String>,
}

impl MockChild {
    fn log_stdin(&self, data: &[u8]) {
        let mut calls = lock(&self.mocks.calls);
        if let Some(call) = calls.get_mut(self.call) {
            call.stdin.push_str(&String::from_utf8_lossy(data));
        }
    }
}

/// Starts `program` with `args`: in the folder `cwd` unless it is empty,
/// and with only the variables `env_names` and `env_values` when `env` is
/// 1, as Node's `env` option.
#[export]
pub fn process_spawn(
    program: &str,
    args: Vec<String>,
    cwd: &str,
    env: i64,
    env_names: Vec<String>,
    env_values: Vec<String>,
) -> Result<ChildProcess, Failure> {
    if let Some(mocks) = crate::scope::context::<Mocks>() {
        return spawn_mock(program, args, mocks);
    }
    // A child that closed its stdin is `EPIPE` for a write, as in Node,
    // not the end of this program.
    crate::net::ignore_sigpipe();
    #[cfg(target_os = "macos")]
    let mut command = {
        let path = (env == 1).then(|| {
            let last = env_names.iter().rposition(|name| name == "PATH");
            last.and_then(|i| env_values.get(i)).map(String::as_str)
        });
        let file = locate(program, cwd, path).map_err(|code| failure(code, program))?;
        let mut command = Command::new(file);
        command.arg0(program);
        command
    };
    #[cfg(not(target_os = "macos"))]
    let mut command = Command::new(program);
    command
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Any `pre_exec` makes std use `fork` and `exec` instead of
    // `posix_spawn` (see the module's notes).
    // SAFETY: the closure does nothing, so it is safe between `fork` and
    // `exec`.
    #[cfg(not(target_os = "macos"))]
    unsafe {
        command.pre_exec(|| Ok(()));
    }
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
        command.current_dir(cwd);
    }
    if env == 1 {
        command.env_clear();
        command.envs(env_names.iter().zip(env_values.iter()));
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            return Err(match e.kind() {
                ErrorKind::NotFound => failure(NOT_FOUND, program),
                ErrorKind::PermissionDenied => failure(PERMISSION_DENIED, program),
                _ => failure(OTHER, format!("{program}: {}", crate::fs::describe(&e))),
            })
        }
    };
    let pid = child.id() as libc::pid_t;
    let exit = Arc::new(Exit::default());
    let pipes = (|| -> std::io::Result<_> {
        let stdin = pipe_out(child.stdin.take())?;
        let stdout = pipe_in(child.stdout.take())?;
        let stderr = pipe_in(child.stderr.take())?;
        Ok((stdin, stdout, stderr))
    })();
    let watching = {
        let exit = exit.clone();
        std::thread::Builder::new()
            .name("hex-process".to_string())
            .stack_size(64 * 1024)
            .spawn(move || watch(pid, &exit))
    };
    // `child` holds nothing more: its pipes are taken, and the thread
    // waits for it. Dropping a `Child` neither waits nor kills.
    drop(child);
    let problem = match (pipes, watching) {
        (Ok((stdin, stdout, stderr)), Ok(_)) => {
            return Ok(ChildProcess {
                program: program.to_string(),
                kind: Kind::Real(Real {
                    pid,
                    exit,
                    stdin: Slot::new(stdin),
                    stdout: Slot::new(stdout),
                    stderr: Slot::new(stderr),
                }),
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

/// The file to start for `program`, so that std has no reason to `fork`
/// (see the module's notes). It would for a name to look up on the `PATH`
/// of a replaced environment (`path`: `Some`, with the `PATH` it has, if
/// any), and for a relative path with a `cwd`: both are found here, as
/// `execvp` in the child finds them. Or the code of the failure.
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

fn spawn_mock(
    program: &str,
    args: Vec<String>,
    mocks: Arc<Mocks>,
) -> Result<ChildProcess, Failure> {
    let Some(answer) = lock(&mocks.answers).get(program).map(|a| Finished {
        stdout: a.stdout.clone(),
        stderr: a.stderr.clone(),
        status: a.status,
        signal: a.signal.clone(),
    }) else {
        // A program the mock does not have is not there, as on a system
        // without it.
        return Err(failure(NOT_FOUND, program));
    };
    let call = {
        let mut calls = lock(&mocks.calls);
        calls.push(Call {
            program: program.to_string(),
            args,
            stdin: String::new(),
        });
        calls.len() - 1
    };
    Ok(ChildProcess {
        program: program.to_string(),
        kind: Kind::Mock(MockChild {
            mocks,
            call,
            stdout: Mutex::new(answer.stdout.into_bytes()),
            stderr: Mutex::new(answer.stderr.into_bytes()),
            status: answer.status,
            signal: answer.signal,
        }),
    })
}

/// The process id of the child; 0 for a mock's.
#[export]
pub fn process_pid(child: &ChildProcess) -> i64 {
    match &child.kind {
        Kind::Real(real) => real.pid as i64,
        Kind::Mock(_) => 0,
    }
}

/// Sends `SIGNALS[signal]` to the child, unless it has ended: gives 1
/// when it was sent, as Node's `subprocess.kill()` gives `true`.
#[export]
pub fn process_kill(child: &ChildProcess, signal: i64) -> i64 {
    let Kind::Real(real) = &child.kind else {
        // A mock's child has ended before anyone can signal it.
        return 0;
    };
    let n = usize::try_from(signal)
        .ok()
        .and_then(|i| SIGNALS.get(i))
        .copied()
        .unwrap_or(libc::SIGTERM);
    kill(&real.exit, real.pid, n) as i64
}

fn kill(exit: &Exit, pid: libc::pid_t, signal: libc::c_int) -> bool {
    let state = lock(&exit.state);
    // SAFETY: the child is not reaped while the lock is held, so `pid` is
    // still ours.
    let sent = state.status.is_none() && unsafe { libc::kill(pid, signal) } == 0;
    drop(state);
    sent
}

/// Writes all of `data` to the child's stdin, waiting while the pipe is
/// full. A child that closed its stdin, or ended, is `EPIPE`.
#[export]
pub fn process_write(child: &ChildProcess, data: &[u8]) -> Result<i64, Failure> {
    let real = match &child.kind {
        Kind::Real(real) => real,
        Kind::Mock(mock) => {
            mock.log_stdin(data);
            return Ok(data.len() as i64);
        }
    };
    let mut taken = real.stdin.take("stdin", &child.program)?;
    let ended = || {
        failure(
            OTHER,
            format!("{}: its stdin is closed (EPIPE)", child.program),
        )
    };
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
                    format!("{}: stdin: {}", child.program, crate::fs::describe(&e)),
                ))
            }
        }
    }
    Ok(written as i64)
}

/// Closes the child's stdin, so that it reads the end, as Node's
/// `subprocess.stdin.end()`. Gives 0.
#[export]
pub fn process_end(child: &ChildProcess) -> i64 {
    if let Kind::Real(real) = &child.kind {
        real.stdin.closed.store(true, Ordering::Release);
        drop(lock(&real.stdin.pipe).take());
    }
    0
}

/// The next bytes from the child's stdout (`which` 1) or stderr (2),
/// waiting for them: up to 64 KiB, or `None` at the end.
#[export]
pub fn process_read(child: &ChildProcess, which: i64) -> Result<Option<Bytes>, Failure> {
    let real = match &child.kind {
        Kind::Real(real) => real,
        Kind::Mock(mock) => {
            let mut rest = lock(if which == 2 {
                &mock.stderr
            } else {
                &mock.stdout
            });
            if rest.is_empty() {
                return Ok(None);
            }
            return Ok(Some(Bytes::from(std::mem::take(&mut *rest))));
        }
    };
    let (slot, name) = if which == 2 {
        (&real.stderr, "stderr")
    } else {
        (&real.stdout, "stdout")
    };
    let mut taken = slot.take(name, &child.program)?;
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
                    format!("{}: {name}: {}", child.program, crate::fs::describe(&e)),
                ))
            }
        }
    }
}

/// Writes `input` to the child's stdin and closes it, reads the rest of
/// its stdout and stderr, all at once, and waits for it to end. When the
/// task is cancelled meanwhile, the child is killed if `kill_on_cancel` is
/// 1, as `Process.run` does.
#[export]
pub fn process_wait(
    child: &ChildProcess,
    input: &[u8],
    kill_on_cancel: i64,
) -> Result<Finished, Failure> {
    let real = match &child.kind {
        Kind::Real(real) => real,
        Kind::Mock(mock) => {
            mock.log_stdin(input);
            let take = |m: &Mutex<Vec<u8>>| {
                String::from_utf8_lossy(&std::mem::take(&mut *lock(m))).into_owned()
            };
            return Ok(Finished {
                stdout: take(&mock.stdout),
                stderr: take(&mock.stderr),
                status: mock.status,
                signal: mock.signal.clone(),
            });
        }
    };
    let program = &child.program;
    let stop = || {
        if kill_on_cancel == 1 {
            kill(&real.exit, real.pid, libc::SIGKILL);
        }
        cancelled()
    };
    let mut stdin = real.stdin.take("stdin", program)?;
    let mut stdout = real.stdout.take("stdout", program)?;
    let mut stderr = real.stderr.take("stderr", program)?;
    let mut out = Vec::new();
    let mut err = Vec::new();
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
                    Err(_) => {
                        stdin.pipe = None;
                        moved = true;
                    }
                }
            }
        }
        for (taken, into, name) in [
            (&mut stdout, &mut out, "stdout"),
            (&mut stderr, &mut err, "stderr"),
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
            return Err(stop());
        }
    }
    // The pipes are closed now: put back as closed.
    real.stdin.closed.store(true, Ordering::Release);
    drop((stdin, stdout, stderr));
    let Some(status) = real.exit.wait() else {
        return Err(stop());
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
    Ok(Finished {
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
        status,
        signal,
    })
}

/// An empty mock for `Process.withMock`.
#[export]
pub fn process_mock_new() -> ProcessMock {
    ProcessMock {
        mocks: Arc::new(Mocks::default()),
    }
}

/// Adds the answer of `program` to `mock`; the last for a program wins.
#[export]
pub fn process_mock_add(
    mock: &ProcessMock,
    program: &str,
    stdout: &str,
    stderr: &str,
    status: Option<i64>,
    signal: Option<String>,
) -> i64 {
    lock(&mock.mocks.answers).insert(
        program.to_string(),
        Finished {
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
            status,
            signal,
        },
    );
    0
}

/// The calls made under `mock`, in order.
#[export]
pub fn process_mock_calls(mock: &ProcessMock) -> Vec<Call> {
    lock(&mock.mocks.calls).clone()
}

/// Runs `closure`, through `call`, with `mock` answering the processes it
/// starts, as `hex_fs_memory_run` does with files.
///
/// # Safety
///
/// `mock` must be a live mock, and `closure` a live closure that `call`
/// runs with no arguments and that gives an object.
#[no_mangle]
pub unsafe extern "C" fn hex_process_mock_run(
    mock: *mut crate::object::Header,
    closure: *mut crate::object::Header,
    call: u64,
) -> *mut crate::object::Header {
    // SAFETY: the compiler gives the address of a function of `Entry`'s
    // convention.
    let call: crate::unwind::Entry =
        unsafe { std::mem::transmute::<u64, crate::unwind::Entry>(call) };
    // SAFETY: a live mock, held by the caller during the call.
    let mocks = unsafe { ProcessMock::borrow(mock.cast()) }.mocks.clone();
    let scope = crate::scope::Cancel::with_context(mocks);
    // SAFETY: the call takes over a reference to the closure.
    let result = scope.run(|| unsafe {
        crate::object::hex_inc(closure);
        crate::unwind::enter(call, closure as usize, 0)
    });
    match result {
        Some(object) => object as *mut crate::object::Header,
        None => crate::scope::failed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spawn(program: &str, args: &[&str]) -> Result<ChildProcess, Failure> {
        let args = args.iter().map(|a| a.to_string()).collect();
        process_spawn(program, args, "", 0, Vec::new(), Vec::new())
    }

    #[test]
    fn pipes_both_ways_and_exit_codes() {
        let cat = spawn("cat", &[]).unwrap();
        assert!(process_pid(&cat) > 0);
        process_write(&cat, b"hello\n").unwrap();
        let got = process_read(&cat, 1).unwrap().unwrap();
        assert_eq!(got.as_slice(), b"hello\n");
        // Much more than a pipe holds, both ways at once.
        let big = vec![b'x'; 1 << 20];
        let done = process_wait(&cat, &big, 0).unwrap();
        assert_eq!(done.stdout.len(), big.len());
        assert_eq!((done.status, done.signal), (Some(0), None));
        assert_eq!(process_read(&cat, 1).unwrap(), None);
        assert_eq!(process_kill(&cat, 0), 0);

        let sh = spawn("sh", &["-c", "echo out; echo err >&2; exit 3"]).unwrap();
        let done = process_wait(&sh, b"", 0).unwrap();
        assert_eq!(done.stdout, "out\n");
        assert_eq!(done.stderr, "err\n");
        assert_eq!(done.status, Some(3));
    }

    #[test]
    fn signals_and_missing_programs() {
        let sleep = spawn("sleep", &["30"]).unwrap();
        assert_eq!(process_kill(&sleep, 1), 1);
        let done = process_wait(&sleep, b"", 0).unwrap();
        assert_eq!(
            (done.status, done.signal.as_deref()),
            (None, Some("SIGKILL"))
        );
        assert_eq!(process_kill(&sleep, 0), 0);
        let written = process_write(&sleep, b"x").err().unwrap();
        assert!(written.message.contains("EPIPE"), "{}", written.message);

        let missing = spawn("hex-no-such-program", &[]).err().unwrap();
        assert_eq!(missing, failure(NOT_FOUND, "hex-no-such-program"));
        let folder = spawn("/", &[]).err().unwrap();
        assert_eq!(folder.code, PERMISSION_DENIED);
        let args = Vec::new();
        let cwd = process_spawn(
            "pwd",
            args,
            "/hex-no-such-folder",
            0,
            Vec::new(),
            Vec::new(),
        );
        let cwd = cwd.err().unwrap();
        assert_eq!(cwd.code, OTHER);
        assert!(
            cwd.message.contains("/hex-no-such-folder"),
            "{}",
            cwd.message
        );
    }

    #[test]
    fn cwd_and_env_are_the_childs() {
        let names = vec!["HEX_A".to_string(), "PATH".to_string()];
        let values = vec!["1".to_string(), std::env::var("PATH").unwrap()];
        let args = vec!["-c".to_string(), "pwd; env | sort".to_string()];
        let sh = process_spawn("sh", args, "/", 1, names, values).unwrap();
        let done = process_wait(&sh, b"", 0).unwrap();
        let lines: Vec<&str> = done.stdout.lines().collect();
        assert_eq!(lines[0], "/");
        assert!(lines.contains(&"HEX_A=1"), "{lines:?}");
        assert!(!lines.iter().any(|l| l.starts_with("HOME=")), "{lines:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn no_child_is_forked_on_macos() {
        // A `fork` while another thread uses a library of the system for the
        // first time leaves a child that aborts before its program runs.
        // The handler counts the forks of this thread alone.
        thread_local!(static FORKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
        extern "C" fn before() {
            FORKS.with(|n| n.set(n.get() + 1));
        }
        // SAFETY: the handler only counts, in the thread that forks.
        assert_eq!(unsafe { libc::pthread_atfork(Some(before), None, None) }, 0);
        let dir = std::env::temp_dir().join(format!("hex-process-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let file = |name: &str, text: &str, mode: u32| {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(bin.join(name), text).unwrap();
            std::fs::set_permissions(bin.join(name), PermissionsExt::from_mode(mode)).unwrap();
        };
        file("tool", "#!/bin/sh\necho tool; pwd -P\n", 0o755);
        file("plain", "echo plain\n", 0o755);
        file("closed", "echo closed\n", 0o644);
        let at = dir.to_str().unwrap();
        let real = std::fs::canonicalize(&dir).unwrap();
        let tool = format!("tool\n{}\n", real.display());
        let run = |program: &str, args: &[&str], cwd: &str, path: Option<Option<&str>>| {
            let args = args.iter().map(|a| a.to_string()).collect();
            let set = path.flatten();
            let names = set.iter().map(|_| "PATH".to_string()).collect();
            let values = set.iter().map(|p| p.to_string()).collect();
            let child = process_spawn(program, args, cwd, path.is_some() as i64, names, values);
            child.map_err(|e| e.code).map(|child| {
                let done = process_wait(&child, b"", 0).unwrap();
                assert_eq!(done.status, Some(0), "{program}: {}", done.stderr);
                done.stdout
            })
        };
        let ok = |text: &str| Ok(text.to_string());
        let own = format!("/hex-none:{}:/bin", bin.display());
        assert_eq!(run("echo", &["hi"], "", None), ok("hi\n"));
        assert_eq!(run("pwd", &[], "/", None), ok("/\n"));
        // A name, on the `PATH` of the child: its own, none, and relative.
        assert_eq!(run("tool", &[], at, Some(Some(&own))), ok(&tool));
        assert_eq!(run("echo", &["hi"], "", Some(None)), ok("hi\n"));
        assert_eq!(run("tool", &[], at, Some(Some("bin:/bin"))), ok(&tool));
        // A script without `#!`, which `execvp` gives to `sh`.
        assert_eq!(run("plain", &[], "", Some(Some(&own))), ok("plain\n"));
        assert_eq!(run("tool", &[], at, None), Err(NOT_FOUND));
        assert_eq!(run("none", &[], "", Some(Some(&own))), Err(NOT_FOUND));
        assert_eq!(
            run("closed", &[], "", Some(Some(&own))),
            Err(PERMISSION_DENIED)
        );
        // A relative path is one from the child's folder.
        assert_eq!(run("bin/tool", &[], at, None), ok(&tool));
        assert_eq!(run("../bin/tool", &[], bin.to_str().unwrap(), None), {
            ok(&format!("tool\n{}\n", real.join("bin").display()))
        });
        assert_eq!(run("bin/none", &[], at, None), Err(NOT_FOUND));
        // The child sees the name it was started with.
        let zero = run("sh", &["-c", "echo $0"], "", Some(Some("/bin")));
        assert_eq!(zero, ok("sh\n"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(FORKS.with(|n| n.get()), 0);
    }

    #[test]
    fn dropped_children_are_reaped() {
        let sh = spawn("sh", &["-c", "exit 0"]).unwrap();
        let pid = process_pid(&sh) as libc::pid_t;
        let exit = match &sh.kind {
            Kind::Real(real) => real.exit.clone(),
            Kind::Mock(_) => unreachable!(),
        };
        drop(sh);
        assert_eq!(exit.wait(), Some(Status::Code(0)));
        // SAFETY: asking about a process id, which is no child of ours
        // any more.
        let r = unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) };
        assert_eq!(r, -1);
    }

    #[test]
    fn mocks_answer_and_log() {
        let mocks = Arc::new(Mocks::default());
        lock(&mocks.answers).insert(
            "git".into(),
            Finished {
                stdout: "abc\n".into(),
                stderr: String::new(),
                status: Some(0),
                signal: None,
            },
        );
        let git = spawn_mock("git", vec!["log".into()], mocks.clone()).unwrap();
        process_write(&git, b"in").unwrap();
        let done = process_wait(&git, b"put", 0).unwrap();
        assert_eq!(done.stdout, "abc\n");
        assert_eq!(process_pid(&git), 0);
        assert_eq!(process_kill(&git, 0), 0);
        let missing = spawn_mock("make", Vec::new(), mocks.clone()).err().unwrap();
        assert_eq!(missing.code, NOT_FOUND);
        let calls = lock(&mocks.calls).clone();
        assert_eq!(
            calls,
            vec![Call {
                program: "git".into(),
                args: vec!["log".into()],
                stdin: "input".into(),
            }]
        );
    }
}
