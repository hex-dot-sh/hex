//! Child processes for `Process` (stdlib §4, T161, D108, D163). Unix only
//! (D113);
//! on Windows only the mocks work so far (D398).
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

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use hex_ffi::{export, opaque, record, Bytes};

use crate::sync::atomic::{AtomicBool, Ordering};
use crate::sync::{Mutex, MutexGuard};
use crate::value::{self, abi, or_failed, Any, Borrowed, Func, Opaque, Own};

#[cfg(unix)]
#[allow(unsafe_code, reason = "starts processes and waits for them")]
mod unix;
#[cfg(unix)]
use unix::Real;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Real;

/// The codes of `Process.processError`, as `lib/hex/Process.hex` reads
/// them; `CANCELLED` is no error, but the task's cancellation.
const NOT_FOUND: i64 = 1;
#[cfg(unix)]
const PERMISSION_DENIED: i64 = 2;
const OTHER: i64 = 3;
#[cfg(unix)]
const CANCELLED: i64 = 4;
/// `SIGKILL` for [`process_kill`]: its place in `Process.signal`.
const SIGKILL: i64 = 1;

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

#[cfg(unix)]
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
    Real(Box<Real>),
    Mock(MockChild),
}

/// The mocks of `Process.withMock`: answers by program, and the calls
/// made.
#[derive(Default)]
pub struct Mocks {
    answers: Mutex<HashMap<String, Finished>>,
    calls: Mutex<Vec<Logged>>,
}

/// A [`Call`] as it comes in: a character may be in two writes.
struct Logged {
    program: String,
    args: Vec<String>,
    stdin: Vec<u8>,
}

impl Mocks {
    fn calls(&self) -> Vec<Call> {
        let calls = lock(&self.calls);
        let call = |call: &Logged| Call {
            program: call.program.clone(),
            args: call.args.clone(),
            stdin: String::from_utf8_lossy(&call.stdin).into_owned(),
        };
        calls.iter().map(call).collect()
    }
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
    /// Whether its stdin is closed, which a write after that is told.
    ended: AtomicBool,
    stdout: Mutex<VecDeque<u8>>,
    stderr: Mutex<VecDeque<u8>>,
    status: Option<i64>,
    signal: Option<String>,
}

impl MockChild {
    fn log_stdin(&self, data: &[u8]) {
        let mut calls = lock(&self.mocks.calls);
        if let Some(call) = calls.get_mut(self.call) {
            call.stdin.extend_from_slice(data);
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
    let env = (env == 1).then(|| env_names.into_iter().zip(env_values).collect());
    let real = Real::spawn(program, args, cwd, env)?;
    Ok(ChildProcess {
        program: program.to_string(),
        kind: Kind::Real(Box::new(real)),
    })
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
        calls.push(Logged {
            program: program.to_string(),
            args,
            stdin: Vec::new(),
        });
        calls.len() - 1
    };
    Ok(ChildProcess {
        program: program.to_string(),
        kind: Kind::Mock(MockChild {
            mocks,
            call,
            ended: AtomicBool::new(false),
            stdout: Mutex::new(answer.stdout.into_bytes().into()),
            stderr: Mutex::new(answer.stderr.into_bytes().into()),
            status: answer.status,
            signal: answer.signal,
        }),
    })
}

/// The process id of the child; 0 for a mock's.
#[export]
pub fn process_pid(child: &ChildProcess) -> i64 {
    match &child.kind {
        Kind::Real(real) => real.pid(),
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
    real.kill(signal) as i64
}

/// Writes all of `data` to the child's stdin, waiting while the pipe is
/// full. A child that closed its stdin, or ended, is `EPIPE`.
#[export]
pub fn process_write(child: &ChildProcess, data: &[u8]) -> Result<i64, Failure> {
    match &child.kind {
        Kind::Real(real) => real.write(&child.program, data),
        Kind::Mock(mock) if mock.ended.load(Ordering::Acquire) => Err(is_closed(&child.program)),
        Kind::Mock(mock) => {
            mock.log_stdin(data);
            Ok(data.len() as i64)
        }
    }
}

/// Closes the child's stdin, so that it reads the end, as Node's
/// `subprocess.stdin.end()`. Gives 0.
#[export]
pub fn process_end(child: &ChildProcess) -> i64 {
    match &child.kind {
        Kind::Real(real) => real.end(),
        Kind::Mock(mock) => mock.ended.store(true, Ordering::Release),
    }
    0
}

/// What a write to a child's closed stdin gives.
fn is_closed(program: &str) -> Failure {
    failure(OTHER, format!("{program}: its stdin is closed (EPIPE)"))
}

/// The next bytes from the child's stdout (`which` 1) or stderr (2),
/// waiting for them: up to 64 KiB, or `None` at the end.
#[export]
pub fn process_read(child: &ChildProcess, which: i64) -> Result<Option<Bytes>, Failure> {
    match &child.kind {
        Kind::Real(real) => real.read(&child.program, which),
        Kind::Mock(mock) => {
            let mut rest = lock(if which == 2 {
                &mock.stderr
            } else {
                &mock.stdout
            });
            if rest.is_empty() {
                return Ok(None);
            }
            // As much at once as a pipe gives, so that what takes a piece for
            // all of it is found in a test.
            let some = rest.len().min(64 * 1024);
            Ok(Some(Bytes::from(rest.drain(..some).collect::<Vec<u8>>())))
        }
    }
}

/// Starts `program` as [`process_spawn`] does and waits for it as
/// [`process_wait`] does, for `Process.run`. One call, as nobody else knows
/// the child: when the wait does not come to its end, because the task is
/// cancelled, the child is killed, and between two calls a cancelled task
/// could stop and leave it running.
#[export]
pub fn process_run(
    program: &str,
    args: Vec<String>,
    cwd: &str,
    env: i64,
    env_names: Vec<String>,
    env_values: Vec<String>,
    input: &[u8],
) -> Result<Finished, Failure> {
    let child = process_spawn(program, args, cwd, env, env_names, env_values)?;
    let done = process_wait(&child, input);
    if done.is_err() {
        process_kill(&child, SIGKILL);
    }
    done
}

/// Writes `input` to the child's stdin and closes it, reads the rest of
/// its stdout and stderr, all at once, and waits for it to end. When the
/// task is cancelled meanwhile, the child keeps what was read, for the next
/// call that asks for it.
#[export]
pub fn process_wait(child: &ChildProcess, input: &[u8]) -> Result<Finished, Failure> {
    match &child.kind {
        Kind::Real(real) => real.wait(&child.program, input),
        Kind::Mock(mock) => {
            mock.log_stdin(input);
            mock.ended.store(true, Ordering::Release);
            let take = |m: &Mutex<VecDeque<u8>>| {
                let rest = Vec::from(std::mem::take(&mut *lock(m)));
                String::from_utf8_lossy(&rest).into_owned()
            };
            Ok(Finished {
                stdout: take(&mock.stdout),
                stderr: take(&mock.stderr),
                status: mock.status,
                signal: mock.signal.clone(),
            })
        }
    }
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
    mock.mocks.calls()
}

/// Runs `closure`, through `call`, with `mock` answering the processes it
/// starts, as `hex_fs_memory_run` does with files.
#[abi]
pub fn hex_process_mock_run(
    mock: Opaque<'_, ProcessMock>,
    closure: Borrowed<'_, Func>,
    call: value::Call,
) -> Own<Any> {
    let scope = crate::scope::Cancel::with_context(mock.mocks.clone());
    or_failed(call.run_in(&scope, closure))
}

#[cfg(all(test, unix))]
#[allow(unsafe_code, reason = "asks the system about the processes it started")]
mod tests {
    use super::unix::Status;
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
        let done = process_wait(&cat, &big).unwrap();
        assert_eq!(done.stdout.len(), big.len());
        assert_eq!((done.status, done.signal), (Some(0), None));
        assert_eq!(process_read(&cat, 1).unwrap(), None);
        assert_eq!(process_kill(&cat, 0), 0);

        let sh = spawn("sh", &["-c", "echo out; echo err >&2; exit 3"]).unwrap();
        let done = process_wait(&sh, b"").unwrap();
        assert_eq!(done.stdout, "out\n");
        assert_eq!(done.stderr, "err\n");
        assert_eq!(done.status, Some(3));
    }

    /// Attack round 43 (D502): a mock gave all at once, so that a program
    /// that takes the first piece for everything passed its test.
    #[test]
    fn a_mock_gives_as_much_at_once_as_a_pipe() {
        let mocks = Arc::new(Mocks::default());
        let answer = Finished {
            stdout: "x".repeat(200_000),
            stderr: "e".repeat(10),
            status: Some(0),
            signal: None,
        };
        lock(&mocks.answers).insert("made".to_string(), answer);
        let child = spawn_mock("made", Vec::new(), mocks).unwrap();
        let mut pieces = Vec::new();
        for _ in 0..2 {
            pieces.push(process_read(&child, 1).unwrap().unwrap().as_slice().len());
        }
        assert_eq!(pieces, [64 * 1024; 2]);
        // And the rest.
        let done = process_wait(&child, b"").unwrap();
        assert_eq!(done.stdout.len(), 200_000 - 2 * 64 * 1024);
        assert_eq!(done.stderr.len(), 10);
        assert_eq!(process_read(&child, 1).unwrap(), None);
    }

    #[test]
    fn signals_and_missing_programs() {
        let sleep = spawn("sleep", &["30"]).unwrap();
        assert_eq!(process_kill(&sleep, SIGKILL), 1);
        let done = process_wait(&sleep, b"").unwrap();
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
    fn a_program_starts_with_no_signal_blocked() {
        // Attack round 38 (D496): a native crate may have blocked some on the
        // thread, and `kill` did nothing to what it started from there.
        std::thread::spawn(|| {
            // SAFETY: of this thread, which ends with the test.
            let blocked = |change| unsafe {
                let (mut signals, mut before) = (std::mem::zeroed(), std::mem::zeroed());
                libc::sigemptyset(&mut signals);
                libc::sigaddset(&mut signals, libc::SIGTERM);
                libc::pthread_sigmask(change, &signals, &mut before);
                libc::sigismember(&before, libc::SIGTERM) == 1
            };
            assert!(!blocked(libc::SIG_BLOCK));
            let sleep = spawn("sleep", &["30"]).unwrap();
            assert!(blocked(libc::SIG_BLOCK), "it stays so for the thread");
            assert_eq!(process_kill(&sleep, 0), 1);
            let done = process_wait(&sleep, b"").unwrap();
            assert_eq!(done.signal.as_deref(), Some("SIGTERM"));
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_start_lets_no_signal_through_to_this_thread() {
        // Attack round 39 (D498): the thread let all signals through while it
        // started a program, and took those that another one waited for.
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        static TAKEN: AtomicUsize = AtomicUsize::new(0);
        static BLOCKED: AtomicBool = AtomicBool::new(false);
        static DONE: AtomicBool = AtomicBool::new(false);
        extern "C" fn taken(_: libc::c_int) {
            TAKEN.fetch_add(1, Ordering::SeqCst);
        }
        let handler = taken as extern "C" fn(libc::c_int);
        // SAFETY: a handler that only counts, for a signal of this test.
        unsafe { libc::signal(libc::SIGUSR2, handler as libc::sighandler_t) };
        let starts = std::thread::spawn(|| {
            // SAFETY: of this thread, which ends with the test.
            let signals = unsafe {
                let mut signals = std::mem::zeroed();
                libc::sigemptyset(&mut signals);
                libc::sigaddset(&mut signals, libc::SIGUSR2);
                libc::pthread_sigmask(libc::SIG_BLOCK, &signals, std::ptr::null_mut());
                signals
            };
            BLOCKED.store(true, Ordering::SeqCst);
            for _ in 0..40 {
                // One that waits already is not let through.
                // SAFETY: only what is for this thread.
                unsafe {
                    let (mut waiting, mut which) = (std::mem::zeroed(), 0);
                    libc::sigpending(&mut waiting);
                    if libc::sigismember(&waiting, libc::SIGUSR2) == 1 {
                        libc::sigwait(&signals, &mut which);
                    }
                }
                let done = process_wait(&spawn("true", &[]).unwrap(), b"").unwrap();
                assert_eq!(done.status, Some(0));
            }
            DONE.store(true, Ordering::SeqCst);
            // The thread is there while it is signalled.
            std::thread::park();
        });
        while !DONE.load(Ordering::SeqCst) && !starts.is_finished() {
            use std::os::unix::thread::JoinHandleExt;
            if BLOCKED.load(Ordering::SeqCst) {
                // SAFETY: the thread has not been joined.
                unsafe { libc::pthread_kill(starts.as_pthread_t() as _, libc::SIGUSR2) };
            }
            std::thread::sleep(std::time::Duration::from_micros(50));
        }
        starts.thread().unpark();
        starts.join().unwrap();
        assert_eq!(TAKEN.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn cwd_and_env_are_the_childs() {
        let names = vec!["HEX_A".to_string(), "PATH".to_string()];
        let values = vec!["1".to_string(), std::env::var("PATH").unwrap()];
        let args = vec!["-c".to_string(), "pwd; env | sort".to_string()];
        let sh = process_spawn("sh", args, "/", 1, names, values).unwrap();
        let done = process_wait(&sh, b"").unwrap();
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
                let done = process_wait(&child, b"").unwrap();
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
        // Attack round 42: a character in two writes became two U+FFFD.
        process_write(&git, b"in\xc3").unwrap();
        let done = process_wait(&git, b"\xa9put").unwrap();
        // And a write after the end was told as done.
        let late = process_write(&git, b"late").unwrap_err();
        assert_eq!(late.code, OTHER);
        assert_eq!(done.stdout, "abc\n");
        assert_eq!(process_pid(&git), 0);
        assert_eq!(process_kill(&git, 0), 0);
        let missing = spawn_mock("make", Vec::new(), mocks.clone()).err().unwrap();
        assert_eq!(missing.code, NOT_FOUND);
        assert_eq!(
            mocks.calls(),
            vec![Call {
                program: "git".into(),
                args: vec!["log".into()],
                stdin: "inéput".into(),
            }]
        );
    }
}
