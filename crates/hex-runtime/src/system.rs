//! The calls to the operating system that Rust's standard library has no
//! safe form of, for the server and `Net` (D422).

use std::io::{self, Read, Write};
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::Duration;

use mio::net::{TcpListener, TcpStream};

use crate::reactor::Registration;

/// Whether a closed pipe ended the program before [`ignore_sigpipe`]: not
/// if the one that started it ignores that signal, as systemd does.
#[cfg(unix)]
static PIPE_ENDS: AtomicBool = AtomicBool::new(false);

/// Writing to a socket the peer closed must give `EPIPE`, not end the
/// program, as in Node. Windows has no such signal.
pub(crate) fn ignore_sigpipe() {
    #[cfg(unix)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            // SAFETY: setting a signal's disposition to ignore.
            let before = unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
            PIPE_ENDS.store(before == libc::SIG_DFL, Ordering::Relaxed);
        });
    }
}

/// Ends the program, as nobody reads what it prints any more: `prog | head`
/// ran on for nobody, and for good if it had no end of its own, once the
/// signal that ends other programs there was ignored for its sockets and
/// pipes (D488). With that signal, as a program in Go does.
pub(crate) fn nobody_reads_output() {
    #[cfg(unix)]
    if PIPE_ENDS.load(Ordering::Relaxed) {
        // SAFETY: plain calls of the C library, on a set of signals made by
        // it; the signal is of this thread, and ends the program.
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
            let mut pipe = std::mem::MaybeUninit::uninit();
            libc::sigemptyset(pipe.as_mut_ptr());
            libc::sigaddset(pipe.as_mut_ptr(), libc::SIGPIPE);
            libc::pthread_sigmask(libc::SIG_UNBLOCK, pipe.as_ptr(), std::ptr::null_mut());
            libc::raise(libc::SIGPIPE);
        }
    }
    // At once, as by the signal: there is nothing left to write.
    #[cfg(windows)]
    // SAFETY: it does not return, and runs no other code.
    unsafe {
        libc::_exit(1)
    };
}

/// `path` from the root, for a file that is opened later: a native crate may
/// have the program work in another folder by then (D496). As it is if the
/// folder is not there any more.
pub(crate) fn whole_path(path: &str) -> String {
    let whole = std::path::absolute(path).ok();
    let whole = whole.and_then(|whole| whole.into_os_string().into_string().ok());
    whole.unwrap_or_else(|| path.to_string())
}

/// Before the program writes to `file`, which it opened by its name: that may
/// be a pipe, whose reader may go, and then a write is `EPIPE` too. A program
/// that has only files still ends when it prints to a pipe that is closed, as
/// others do.
pub(crate) fn will_write(file: &std::fs::File) {
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        ignore_sigpipe();
    }
}

/// Has the first three descriptors open and the program live through a file
/// that may not grow, as Rust's own start and Node do. Called before the
/// program opens anything.
#[cfg(unix)]
pub(crate) fn prepare() {
    know_program();
    // For a `fork` that does not go through `hex_fork`, as in `forkpty`.
    // SAFETY: the function only sets a flag.
    unsafe { libc::pthread_atfork(None, None, Some(this_is_a_copy)) };
    for fd in 0..=2 {
        // SAFETY: only asks about a descriptor.
        let known = unsafe { libc::fcntl(fd, libc::F_GETFD) } >= 0;
        if !known && io::Error::last_os_error().raw_os_error() == Some(libc::EBADF) {
            // It is the lowest that is free, so `open` gives it. Else the
            // first file that the program opens would be its standard output.
            // SAFETY: a C string, and flags that need no mode.
            unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDWR) };
        }
    }
    // A write past the size limit is `EFBIG`, not the end of the program.
    // A handler and not `SIG_IGN`, which the programs that this one starts
    // would have too.
    extern "C" fn nothing(_: libc::c_int) {}
    // SAFETY: a handler that does nothing, for a signal that has none.
    unsafe {
        let mut now: libc::sigaction = std::mem::zeroed();
        let asked = libc::sigaction(libc::SIGXFSZ, std::ptr::null(), &mut now);
        if asked == 0 && now.sa_sigaction == libc::SIG_DFL {
            now.sa_sigaction = nothing as extern "C" fn(libc::c_int) as usize;
            now.sa_flags = libc::SA_RESTART | libc::SA_ONSTACK;
            libc::sigaction(libc::SIGXFSZ, &now, std::ptr::null_mut());
        }
    }
}

/// Whether the program cannot open one more file now: what was not found
/// then may be there, so it is not remembered as missing.
pub(crate) fn short_of_descriptors() -> bool {
    #[cfg(unix)]
    {
        let error = std::fs::File::open("/dev/null").err();
        let code = error.and_then(|e| e.raw_os_error());
        matches!(code, Some(libc::EMFILE | libc::ENFILE))
    }
    #[cfg(not(unix))]
    false
}

/// Before a child is started: how it ends is asked, which the system forgets
/// at once for a program whose parent had it ignore `SIGCHLD`.
#[cfg(unix)]
pub(crate) fn remember_children() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: gives a signal its default disposition, if it is ignored.
    ONCE.call_once(|| unsafe {
        let mut now: libc::sigaction = std::mem::zeroed();
        let asked = libc::sigaction(libc::SIGCHLD, std::ptr::null(), &mut now);
        if asked == 0 && now.sa_sigaction == libc::SIG_IGN {
            libc::signal(libc::SIGCHLD, libc::SIG_DFL);
        }
    });
}

/// Keeps the start of a child apart from what must not go on meanwhile: a
/// child has a copy of each descriptor of this program until it runs its own.
/// See [`make_socket`] and [`close_listener`].
#[cfg(all(unix, not(feature = "loom")))]
static STARTING: crate::apart::Apart = crate::apart::Apart::new();

/// Holds [`STARTING`] to start a child. On macOS one at a time: a pipe is
/// made first and closed on `exec` next, so another child started between the
/// two would keep it open: that of a program that reads its stdin to the end,
/// which would then never come.
#[cfg(unix)]
fn starting() -> impl Sized {
    #[cfg(all(target_os = "macos", not(feature = "loom")))]
    return (!is_copy()).then(|| STARTING.alone());
    #[cfg(all(not(target_os = "macos"), not(feature = "loom")))]
    return (!is_copy()).then(|| STARTING.together());
    #[cfg(feature = "loom")]
    return;
}

/// Whether this process is a copy of the program that `fork` made, and has
/// not run another program yet.
#[cfg(unix)]
static COPY: AtomicBool = AtomicBool::new(false);

/// Whether this process is a copy that `fork` made of the program, in which
/// only the thread is that made it. It may end by `exit`, as it does in every
/// book on C when the program that it should run is not there, and then what
/// the runtime does at the end of the program and of a thread is not for it:
/// locks may be held for good by a thread that is not there, and the output
/// that waits is written by the program itself (D493).
#[cfg(unix)]
pub(crate) fn is_copy() -> bool {
    COPY.load(Ordering::Relaxed)
}

/// The program's number: 0 until something has asked [`know_program`].
#[cfg(unix)]
static PROGRAM: AtomicI32 = AtomicI32::new(0);

/// Keeps the number of this process, which is the program.
#[cfg(unix)]
pub(crate) fn know_program() {
    PROGRAM.store(process_id(), Ordering::Relaxed);
}

/// The number of this process, from the system itself. `getpid` of macOS
/// gives one that the C library keeps, and in a child that is the program's
/// until the child has left `fork`: a signal may come before that (D496).
#[cfg(unix)]
pub(crate) fn process_id() -> libc::pid_t {
    #[cfg(target_vendor = "apple")]
    let id = {
        /// `SYS_getpid` of the system, which the crate `libc` does not name.
        const GETPID: libc::c_int = 20;
        // SAFETY: only asks for a number.
        unsafe { libc::syscall(GETPID) }
    };
    #[cfg(not(target_vendor = "apple"))]
    // SAFETY: only asks for a number.
    let id = unsafe { libc::getpid() };
    id
}

/// As [`is_copy`], and true from the first moment of the copy, in which the
/// handler of a signal may run. It asks the system.
pub(crate) fn is_copy_already() -> bool {
    #[cfg(unix)]
    {
        let program = PROGRAM.load(Ordering::Relaxed);
        is_copy() || program != 0 && program != process_id()
    }
    #[cfg(not(unix))]
    false
}

/// Runs in the copy, before `fork` returns there.
#[cfg(unix)]
extern "C" fn this_is_a_copy() {
    COPY.store(true, Ordering::Relaxed);
}

/// Starts a child with `start`, which returns once it runs its program.
#[cfg(unix)]
pub(crate) fn start_child<T>(start: impl FnOnce() -> T) -> T {
    let _held = starting();
    start()
}

/// In place of the C library's `posix_spawn` in a native crate: its children
/// are kept apart from what the runtime makes, as the runtime's own are. One
/// that lives long kept the stdin of a `Process.run` open (D491).
///
/// # Safety
///
/// As of `posix_spawn`.
#[cfg(unix)]
#[no_mangle]
pub unsafe extern "C" fn hex_posix_spawn(
    pid: *mut libc::pid_t,
    program: *const libc::c_char,
    actions: *const libc::posix_spawn_file_actions_t,
    attributes: *const libc::posix_spawnattr_t,
    args: *const *mut libc::c_char,
    env: *const *mut libc::c_char,
) -> libc::c_int {
    // SAFETY: as the caller promises.
    start_child(|| unsafe { libc::posix_spawn(pid, program, actions, attributes, args, env) })
}

/// In place of the C library's `posix_spawnp` in a native crate.
///
/// # Safety
///
/// As of `posix_spawnp`.
#[cfg(unix)]
#[no_mangle]
pub unsafe extern "C" fn hex_posix_spawnp(
    pid: *mut libc::pid_t,
    program: *const libc::c_char,
    actions: *const libc::posix_spawn_file_actions_t,
    attributes: *const libc::posix_spawnattr_t,
    args: *const *mut libc::c_char,
    env: *const *mut libc::c_char,
) -> libc::c_int {
    // SAFETY: as the caller promises.
    start_child(|| unsafe { libc::posix_spawnp(pid, program, actions, attributes, args, env) })
}

/// In place of the C library's `fork` in a native crate. What the child has
/// is of one moment, in which the runtime makes no socket and no pipe; what
/// was made before is closed when the child runs its program.
///
/// # Safety
///
/// As of `fork`: in the child only what a signal handler may do, or `exit`.
#[cfg(unix)]
#[no_mangle]
pub unsafe extern "C" fn hex_fork() -> libc::pid_t {
    // Called before `main`, by a constructor: the one that goes on to `main`
    // is the program, and there is nothing yet that it could be a copy of. A
    // crate that made a daemon so had SIGTERM end it at once, and it gave no
    // stack of a task back (D498).
    if PROGRAM.load(Ordering::Relaxed) == 0 {
        // SAFETY: as the caller promises.
        return unsafe { libc::fork() };
    }
    let held = starting();
    // SAFETY: as the caller promises.
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        // A thread that is not here may have the child's copy of the lock.
        // None is taken in it: nothing goes on beside what it does.
        std::mem::forget(held);
        this_is_a_copy();
    }
    pid
}

/// Makes a socket with `make`. On macOS that is two steps too, and a child
/// started between them would keep the socket open for as long as it lives:
/// a client that reads to the end would wait for the child, and the port of
/// a server that has ended would stay taken (D477).
pub(crate) fn make_socket<T>(make: impl FnOnce() -> T) -> T {
    #[cfg(all(target_os = "macos", not(feature = "loom")))]
    let _held = (!is_copy()).then(|| STARTING.together());
    make()
}

/// Takes the next connection of `listener`. One that its client has reset
/// already is `ConnectionAborted`, after which the next can be had at once:
/// macOS gives such a connection without an address, which `mio` says is
/// `InvalidInput`, and the server took that for the lack of a descriptor and
/// waited a second (D479).
pub(crate) fn accept(listener: &TcpListener) -> io::Result<TcpStream> {
    match make_socket(|| listener.accept()) {
        Ok((stream, _)) => Ok(stream),
        Err(e) if e.kind() == io::ErrorKind::InvalidInput && e.raw_os_error().is_none() => {
            Err(io::ErrorKind::ConnectionAborted.into())
        }
        Err(e) => Err(e),
    }
}

/// Whether no later `accept` will do better than this one, as the listener is
/// none any more. Any other error is the lack of something that comes back,
/// most often of descriptors.
pub(crate) fn listens_no_more(e: &io::Error) -> bool {
    #[cfg(unix)]
    let gone = [libc::EBADF, libc::EINVAL, libc::ENOTSOCK];
    // `WSAEBADF`, `WSAEINVAL` and `WSAENOTSOCK`.
    #[cfg(windows)]
    let gone = [10009, 10022, 10038];
    e.raw_os_error().is_some_and(|code| gone.contains(&code))
}

/// How often a server that waits for a connection asks whether it still
/// listens ([`still_listens`]); `None` where nothing takes that from it.
pub(crate) fn look_again() -> Option<Duration> {
    let apple = cfg!(all(target_vendor = "apple", not(feature = "loom")));
    apple.then(|| Duration::from_millis(if cfg!(test) { 100 } else { 5_000 }))
}

/// Fails when the system has closed `listener`. macOS does that to the
/// sockets of any program when it is short of network memory, and iOS when
/// the device sleeps. Nothing tells: `accept` goes on saying that no
/// connection is there, no event comes, and the server would wait for good
/// while each client is refused (D486).
pub(crate) fn still_listens(listener: &TcpListener) -> io::Result<()> {
    #[cfg(target_vendor = "apple")]
    {
        use std::os::fd::AsRawFd;
        /// `TCPS_CLOSED`; a listener's state is `TCPS_LISTEN`, 1.
        const CLOSED: u8 = 0;
        // SAFETY: a plain C struct of numbers, for which all zeros is a value.
        let mut info: libc::tcp_connection_info = unsafe { std::mem::zeroed() };
        let mut size = std::mem::size_of_val(&info) as libc::socklen_t;
        // SAFETY: `info` is writable for `size` bytes, and the descriptor is
        // open as long as `listener` is borrowed.
        let asked = unsafe {
            libc::getsockopt(
                listener.as_raw_fd(),
                libc::IPPROTO_TCP,
                libc::TCP_CONNECTION_INFO,
                (&raw mut info).cast(),
                &mut size,
            )
        };
        if asked == 0 && info.tcpi_state == CLOSED {
            return Err(io::Error::other("the system closed the listening socket"));
        }
    }
    let _ = listener;
    Ok(())
}

/// A stream whose writes may find the system without network memory, which
/// macOS says with `ENOBUFS`: nothing was written, and no event tells when
/// there is some again. So the write is one that would block, and who waits
/// until the stream takes more tries again after a moment (D486), up to its
/// own deadline (D487); it ended the connection in the middle of an answer.
#[derive(Clone, Copy)]
pub(crate) struct Patient<'a>(pub &'a TcpStream, pub &'a Registration);

impl Patient<'_> {
    fn later(&self, done: io::Result<usize>) -> io::Result<usize> {
        // Others have that error only for a socket that has no room itself.
        let short = |e: &io::Error| {
            cfg!(target_vendor = "apple") && e.raw_os_error() == Some(libc::ENOBUFS)
        };
        if done.as_ref().is_err_and(short) {
            self.1.writable_soon();
            return Err(io::ErrorKind::WouldBlock.into());
        }
        done
    }

    fn write_with(
        &self,
        write: impl FnOnce(&mut &TcpStream) -> io::Result<usize>,
    ) -> io::Result<usize> {
        #[cfg(all(test, target_vendor = "apple"))]
        if no_memory::is_short(self.0) {
            return self.later(Err(io::Error::from_raw_os_error(libc::ENOBUFS)));
        }
        let mut stream = self.0;
        self.later(write(&mut stream))
    }
}

/// Lets a test have the system without network memory for one connection.
#[cfg(all(test, target_vendor = "apple"))]
pub(crate) mod no_memory {
    use super::*;
    use std::sync::atomic::{AtomicU16, Ordering};

    static PORT: AtomicU16 = AtomicU16::new(0);

    /// Writes to the peer at `port` fail until this is dropped.
    pub(crate) struct Short(());

    pub(crate) fn to(port: u16) -> Short {
        PORT.store(port, Ordering::SeqCst);
        Short(())
    }

    impl Drop for Short {
        fn drop(&mut self) {
            PORT.store(0, Ordering::SeqCst);
        }
    }

    pub(super) fn is_short(stream: &TcpStream) -> bool {
        let port = PORT.load(Ordering::SeqCst);
        port != 0 && stream.peer_addr().is_ok_and(|peer| peer.port() == port)
    }
}

impl Read for Patient<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for Patient<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_with(|stream| stream.write(buf))
    }

    fn write_vectored(&mut self, bufs: &[io::IoSlice<'_>]) -> io::Result<usize> {
        self.write_with(|stream| stream.write_vectored(bufs))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Closes a listener while no child is being started: the child would keep
/// it open for a moment, in which the port cannot be had again.
pub(crate) fn close_listener(listener: TcpListener) {
    #[cfg(all(target_os = "macos", not(feature = "loom")))]
    let _held = (!is_copy()).then(|| STARTING.together());
    #[cfg(all(unix, not(target_os = "macos"), not(feature = "loom")))]
    let _held = (!is_copy()).then(|| STARTING.alone());
    drop(listener);
}

/// Runs `work` when the program ends, also by a call of `exit` in C or Rust;
/// also in a copy of the program ([`is_copy`]).
pub(crate) fn at_exit(work: extern "C" fn()) {
    extern "C" {
        fn atexit(work: extern "C" fn()) -> std::ffi::c_int;
    }
    // SAFETY: a function of the C library, and `work` does not unwind.
    unsafe { atexit(work) };
}

/// Ends the program without what else runs at its end.
pub(crate) fn end_now(status: i32) -> ! {
    // SAFETY: a function of the C library.
    unsafe { libc::_exit(status) }
}

/// Writes `bytes` to the descriptor `fd`, as far as it takes them; a signal
/// handler may call it.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
pub(crate) fn write_all(fd: libc::c_int, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: `bytes` is readable for its length.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        match usize::try_from(n) {
            Ok(n) if n > 0 => bytes = &bytes[n.min(bytes.len())..],
            _ if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => {}
            _ => return,
        }
    }
}

/// Waits until the descriptor `fd` may be written to.
#[cfg(unix)]
pub(crate) fn wait_writable(fd: i32) {
    let mut wanted = libc::pollfd {
        fd,
        events: libc::POLLOUT,
        revents: 0,
    };
    // SAFETY: one `pollfd`, which lives through the call.
    if unsafe { libc::poll(&mut wanted, 1, -1) } < 0 {
        // Interrupted, or it cannot be asked: the caller tries again.
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[cfg(windows)]
pub(crate) fn wait_writable(_fd: i32) {
    std::thread::sleep(std::time::Duration::from_millis(1));
}

/// Nanoseconds on a clock that never goes back, from no moment in
/// particular but never 0: read each time a worker takes a task, so a
/// cheaper one than `Instant`, and on Linux one that moves only every few
/// milliseconds.
#[cfg(not(feature = "loom"))]
pub(crate) fn ticks() -> u64 {
    #[cfg(target_os = "macos")]
    let now = {
        extern "C" {
            fn mach_absolute_time() -> u64;
        }
        /// Nanoseconds in 1,024 of its units: 1,024 or, with Apple's
        /// processors, 42,666.
        static UNIT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let unit = UNIT.get_or_init(|| {
            #[repr(C)]
            struct Timebase {
                numer: u32,
                denom: u32,
            }
            extern "C" {
                fn mach_timebase_info(info: *mut Timebase) -> i32;
            }
            let mut info = Timebase { numer: 0, denom: 0 };
            // SAFETY: the system writes the two numbers.
            let failed = unsafe { mach_timebase_info(&mut info) } != 0;
            if failed || info.denom == 0 {
                return 1024;
            }
            1024 * u64::from(info.numer) / u64::from(info.denom)
        });
        // SAFETY: it only reads a counter.
        let units = u128::from(unsafe { mach_absolute_time() });
        (units * u128::from(*unit) / 1024) as u64
    };
    #[cfg(target_os = "linux")]
    let now = {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: the system writes the time to `time`.
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_COARSE, &mut time) };
        time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let now = {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_nanos() as u64
    };
    now.max(1)
}

/// In a model, each look at the clock finds it half a turn on, so that the
/// queues change places and turns end there too. Loom runs all threads of a
/// model on one of the system's, so a cell of that one is each model's own.
#[cfg(feature = "loom")]
pub(crate) fn ticks() -> u64 {
    std::thread_local! {
        static NOW: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    }
    NOW.with(|now| now.replace(now.get() + crate::task::TURN / 2))
}

/// Turns TCP keep-alive probes of `stream` on or off, the first after
/// `seconds` idle.
#[cfg(windows)]
pub(crate) fn keep_alive(stream: &TcpStream, on: bool, seconds: Option<i32>) {
    use std::os::windows::io::AsRawSocket;
    crate::windows::socket::keep_alive(stream.as_raw_socket(), on, seconds);
}

/// Turns TCP keep-alive probes of `stream` on or off, the first after
/// `seconds` idle.
#[cfg(unix)]
pub(crate) fn keep_alive(stream: &TcpStream, on: bool, seconds: Option<i32>) {
    use std::os::fd::AsRawFd;
    let fd = stream.as_raw_fd();
    let set = |level: libc::c_int, name: libc::c_int, value: libc::c_int| {
        // SAFETY: an int option on the socket of a live stream.
        unsafe {
            libc::setsockopt(
                fd,
                level,
                name,
                (&raw const value).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
    };
    set(libc::SOL_SOCKET, libc::SO_KEEPALIVE, on as libc::c_int);
    if let Some(seconds) = seconds {
        #[cfg(target_os = "macos")]
        set(libc::IPPROTO_TCP, libc::TCP_KEEPALIVE, seconds);
        #[cfg(not(target_os = "macos"))]
        set(libc::IPPROTO_TCP, libc::TCP_KEEPIDLE, seconds);
    }
}

/// Has the system break the connection of `stream` when it is closed, and
/// not end it: the other side gets an error and no end of what came.
#[cfg(windows)]
pub(crate) fn reset_when_closed(stream: &TcpStream) {
    use std::os::windows::io::AsRawSocket;
    crate::windows::socket::reset_when_closed(stream.as_raw_socket());
}

/// Has the system break the connection of `stream` when it is closed, and
/// not end it: the other side gets an error and no end of what came.
#[cfg(unix)]
pub(crate) fn reset_when_closed(stream: &TcpStream) {
    use std::os::fd::AsRawFd;
    let at_once = libc::linger {
        l_onoff: 1,
        l_linger: 0,
    };
    // SAFETY: a `linger` option on the socket of a live stream.
    unsafe {
        libc::setsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_LINGER,
            (&raw const at_once).cast(),
            std::mem::size_of::<libc::linger>() as libc::socklen_t,
        )
    };
}

/// How many bytes that were written to `stream` have not come to the other
/// side yet, as far as the system tells.
#[cfg(unix)]
pub(crate) fn unsent(stream: &TcpStream) -> usize {
    use std::os::fd::AsRawFd;
    let mut left: libc::c_int = 0;
    #[cfg(target_os = "macos")]
    let asked = {
        let mut size = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        // SAFETY: an int option of the socket of a live stream, into `left`.
        unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_NWRITE,
                (&raw mut left).cast(),
                &raw mut size,
            )
        }
    };
    #[cfg(not(target_os = "macos"))]
    // SAFETY: asks the socket of a live stream for an int, into `left`.
    let asked = unsafe { libc::ioctl(stream.as_raw_fd(), libc::TIOCOUTQ, &raw mut left) };
    match asked {
        0 => usize::try_from(left).unwrap_or(0),
        _ => 0,
    }
}

/// How many bytes that were written to `stream` have not come to the other
/// side yet: Windows does not tell.
#[cfg(windows)]
pub(crate) fn unsent(_stream: &TcpStream) -> usize {
    0
}

/// The soft limit of open descriptors.
#[cfg(unix)]
pub(crate) fn descriptor_limit() -> libc::rlim_t {
    let mut rlimit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: a plain call that fills `rlimit`.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rlimit) } == 0 {
        rlimit.rlim_cur
    } else {
        1024
    }
}

/// A listener on `[::]` that takes IPv4 too.
#[cfg(windows)]
pub(crate) fn listen_v6(port: u16) -> io::Result<TcpListener> {
    let listener = crate::windows::socket::listen_v6(port)?;
    listener.set_nonblocking(true)?;
    Ok(TcpListener::from_std(listener))
}

/// A listener on `[::]` that takes IPv4 too.
#[cfg(unix)]
pub(crate) fn listen_v6(port: u16) -> io::Result<TcpListener> {
    make_socket(|| listen_on_all(port))
}

#[cfg(unix)]
fn listen_on_all(port: u16) -> io::Result<TcpListener> {
    use std::net::Ipv6Addr;
    use std::os::fd::FromRawFd;
    // SAFETY: plain socket calls on a socket this function owns until it
    // hands it to `TcpListener`.
    unsafe {
        // Closed in the programs that this one starts: a child that outlives
        // the server would keep the port, and answer no one on it.
        #[cfg(target_os = "macos")]
        let kind = libc::SOCK_STREAM;
        #[cfg(not(target_os = "macos"))]
        let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC;
        let fd = libc::socket(libc::AF_INET6, kind, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let listener = std::net::TcpListener::from_raw_fd(fd);
        #[cfg(target_os = "macos")]
        if libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) < 0 {
            return Err(io::Error::last_os_error());
        }
        let set = |option, value: libc::c_int| {
            let ok = libc::setsockopt(
                fd,
                if option == libc::IPV6_V6ONLY {
                    libc::IPPROTO_IPV6
                } else {
                    libc::SOL_SOCKET
                },
                option,
                (&raw const value).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
            if ok < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        set(libc::IPV6_V6ONLY, 0)?;
        set(libc::SO_REUSEADDR, 1)?;
        let mut address: libc::sockaddr_in6 = std::mem::zeroed();
        address.sin6_family = libc::AF_INET6 as libc::sa_family_t;
        address.sin6_port = port.to_be();
        address.sin6_addr.s6_addr = Ipv6Addr::UNSPECIFIED.octets();
        let size = std::mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t;
        if libc::bind(fd, (&raw const address).cast(), size) < 0 || libc::listen(fd, 1024) < 0 {
            return Err(io::Error::last_os_error());
        }
        listener.set_nonblocking(true)?;
        Ok(TcpListener::from_std(listener))
    }
}

/// An open folder, whose entries are reached through it and not by path:
/// someone else may put a symlink where a folder was a moment ago.
#[cfg(unix)]
pub(crate) struct Folder(std::fs::File);

#[cfg(unix)]
impl Folder {
    /// The folder `name` in `parent`, or at the path `name` without one; a
    /// symlink is an error (`ELOOP` or `ENOTDIR`).
    pub(crate) fn open(parent: Option<&Folder>, name: &std::ffi::OsStr) -> io::Result<Folder> {
        use std::os::fd::{AsRawFd, FromRawFd};
        let name = c_name(name)?;
        let parent = parent.map_or(libc::AT_FDCWD, |p| p.0.as_raw_fd());
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        loop {
            // SAFETY: a string that ends with NUL, and an open folder.
            let fd = unsafe { libc::openat(parent, name.as_ptr(), flags) };
            if fd >= 0 {
                // SAFETY: just opened, and nothing else has it.
                return Ok(Folder(unsafe { std::fs::File::from_raw_fd(fd) }));
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    /// Its device and its number there: the same for the same folder, however
    /// it is reached, for as long as the folder is there.
    pub(crate) fn id(&self) -> io::Result<(u64, u64)> {
        use std::os::unix::fs::MetadataExt;
        let meta = self.0.metadata()?;
        Ok((meta.dev(), meta.ino()))
    }

    /// Makes the folder `name` in it.
    #[cfg(test)]
    pub(crate) fn make(&self, name: &str) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let name = c_name(name.as_ref())?;
        // SAFETY: a string that ends with NUL, and an open folder.
        match unsafe { libc::mkdirat(self.0.as_raw_fd(), name.as_ptr(), 0o755) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// The names in the folder, without `.` and `..`.
    pub(crate) fn names(&self) -> io::Result<Vec<std::ffi::OsString>> {
        use std::os::fd::{AsRawFd, IntoRawFd};
        use std::os::unix::ffi::OsStrExt;
        let copy = self.0.try_clone()?;
        // SAFETY: an open folder, which the stream takes over if it opens.
        let stream = unsafe { libc::fdopendir(copy.as_raw_fd()) };
        if stream.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _ = copy.into_raw_fd();
        let mut names = Vec::new();
        let result = loop {
            errno_clear();
            // SAFETY: the open stream, which only this function reads.
            let entry = unsafe { libc::readdir(stream) };
            if entry.is_null() {
                let error = io::Error::last_os_error();
                break match error.raw_os_error() {
                    None | Some(0) => Ok(names),
                    Some(_) => Err(error),
                };
            }
            // SAFETY: the entry's name ends with NUL, and stays until the
            // next `readdir`.
            let name = unsafe { std::ffi::CStr::from_ptr((&raw const (*entry).d_name).cast()) };
            if name != c"." && name != c".." {
                names.push(std::ffi::OsStr::from_bytes(name.to_bytes()).to_owned());
            }
        };
        // SAFETY: opened above, and not used after.
        unsafe { libc::closedir(stream) };
        result
    }

    /// Removes the entry `name`: an empty folder with `folder`, else a file
    /// or a symlink.
    pub(crate) fn remove(&self, name: &std::ffi::OsStr, folder: bool) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let name = c_name(name)?;
        let flags = if folder { libc::AT_REMOVEDIR } else { 0 };
        // SAFETY: a string that ends with NUL, and an open folder.
        match unsafe { libc::unlinkat(self.0.as_raw_fd(), name.as_ptr(), flags) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

#[cfg(unix)]
fn c_name(name: &std::ffi::OsStr) -> io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(name.as_bytes()).map_err(|_| io::ErrorKind::InvalidInput.into())
}

/// The name of the interface `index`, or the number when it has none, which
/// the system takes too.
#[cfg(unix)]
pub(crate) fn interface(index: u32) -> String {
    let mut name = [0; libc::IF_NAMESIZE];
    // SAFETY: room for the longest name and the NUL after it.
    let found = unsafe { libc::if_indextoname(index, name.as_mut_ptr()) };
    if found.is_null() {
        return index.to_string();
    }
    // SAFETY: the system wrote a name that ends in NUL.
    let name = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) };
    name.to_string_lossy().into_owned()
}

/// On Windows a zone is a number.
#[cfg(not(unix))]
pub(crate) fn interface(index: u32) -> String {
    index.to_string()
}

/// Sets `errno` to 0: `readdir` gives a null at the end and for an error.
#[cfg(unix)]
fn errno_clear() {
    // SAFETY: the calling thread's own `errno`.
    unsafe {
        #[cfg(target_os = "macos")]
        let errno = libc::__error();
        #[cfg(not(target_os = "macos"))]
        let errno = libc::__errno_location();
        *errno = 0;
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A child has what this program has open as it starts (D477).
    #[test]
    #[cfg(target_os = "macos")]
    fn no_socket_is_made_while_a_child_starts() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static STARTED: AtomicBool = AtomicBool::new(false);
        let maker = start_child(|| {
            let maker = std::thread::spawn(|| make_socket(|| STARTED.load(Ordering::SeqCst)));
            std::thread::sleep(std::time::Duration::from_millis(50));
            STARTED.store(true, Ordering::SeqCst);
            maker
        });
        assert!(maker.join().unwrap(), "made as the child started");
    }

    /// Nor while a native crate starts one (D491).
    #[test]
    #[cfg(target_os = "macos")]
    fn no_child_of_a_crate_starts_while_a_socket_is_made() {
        use std::ptr::{null, null_mut};
        use std::sync::atomic::{AtomicUsize, Ordering};
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        // As in `main`, before which nothing is kept apart.
        know_program();
        fn spawn(in_path: bool) -> libc::pid_t {
            let mut pid = 0;
            // SAFETY: C strings, and arrays of them that end in a null.
            let failed = unsafe {
                let args = [c"true".as_ptr().cast_mut(), null_mut()];
                let (args, env) = (args.as_ptr(), args[1..].as_ptr());
                if in_path {
                    hex_posix_spawnp(&mut pid, c"true".as_ptr(), null(), null(), args, env)
                } else {
                    let program = c"/usr/bin/true".as_ptr();
                    hex_posix_spawn(&mut pid, program, null(), null(), args, env)
                }
            };
            assert_eq!(failed, 0);
            pid
        }
        fn fork() -> libc::pid_t {
            // SAFETY: the child only starts one of its own, and ends.
            unsafe {
                let pid = hex_fork();
                if pid == 0 {
                    libc::_exit(i32::from(hex_fork() < 0));
                }
                pid
            }
        }
        let ways: [fn() -> libc::pid_t; 3] = [|| spawn(false), || spawn(true), fork];
        let children = make_socket(|| {
            let children = ways.map(|start| {
                std::thread::spawn(move || {
                    let pid = start();
                    STARTED.fetch_add(1, Ordering::SeqCst);
                    pid
                })
            });
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert_eq!(STARTED.load(Ordering::SeqCst), 0);
            children
        });
        for child in children {
            let (pid, mut status) = (child.join().unwrap(), -1);
            // SAFETY: a child of this process, and a number of this function.
            assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
            assert_eq!(status, 0);
        }
    }

    #[test]
    fn a_stream_is_unsent_until_the_other_side_has_taken_it() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (taken, _) = listener.accept().unwrap();
        taken.set_nonblocking(true).unwrap();
        let mut stream = TcpStream::from_std(taken);
        assert_eq!(unsent(&stream), 0);
        let mut sent = 0;
        while let Ok(n) = stream.write(&[b'x'; 65536]) {
            sent += n;
        }
        assert!(unsent(&stream) > 0, "{sent} bytes and all have come");
        client.read_exact(&mut vec![0; sent]).unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while unsent(&stream) > 0 {
            assert!(std::time::Instant::now() < until, "some never came");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

/// A socket that is connected to itself, for a test. The port is asked for:
/// the system chooses the one that it connects to once in thousands of times.
/// macOS does not give it when asked.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn met_itself() -> std::net::TcpStream {
    use std::os::fd::{AsRawFd, FromRawFd};
    // SAFETY: zero is a valid value of each field.
    let mut at: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    at.sin_family = libc::AF_INET as libc::sa_family_t;
    at.sin_addr.s_addr = u32::from_ne_bytes([127, 0, 0, 1]);
    let mut size = std::mem::size_of_val(&at) as libc::socklen_t;
    // SAFETY: no arguments that point anywhere.
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
    assert!(fd >= 0);
    // SAFETY: a new descriptor, which nothing else owns.
    let stream = unsafe { std::net::TcpStream::from_raw_fd(fd) };
    let (fd, to) = (stream.as_raw_fd(), std::ptr::addr_of_mut!(at).cast());
    // SAFETY: an open socket, an address and its size.
    assert_eq!(unsafe { libc::bind(fd, to, size) }, 0);
    // SAFETY: as above, and it writes no more than that size.
    assert_eq!(unsafe { libc::getsockname(fd, to, &mut size) }, 0);
    // SAFETY: as above.
    assert_eq!(unsafe { libc::connect(fd, to, size) }, 0);
    stream
}
