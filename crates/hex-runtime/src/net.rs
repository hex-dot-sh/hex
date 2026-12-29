//! `Net`, `Dns` and `Dgram` (T119, D94): TCP, name lookup and UDP, shaped
//! like Node's `net`, `dns` and `dgram`, with calls that park the task
//! instead of callbacks.
//!
//! Each call does its work and records how it went, which the stdlib
//! (`lib/hex/Net.hex`, `Dns.hex`, `Dgram.hex`) reads right after with
//! [`hex_net_status`] and [`hex_net_problem`], as `Fs` does. The problem
//! is Node's message, `connect ECONNREFUSED 127.0.0.1:8080`: the call, the
//! error's code, and the address.
//!
//! Servers and sockets are objects whose drop function closes them, so a
//! socket closes when its last reference goes (stdlib §1, principle 3).
//! Each is registered with the reactor once; a call that would block parks
//! the task until the socket is ready, its timeout passes, or the task is
//! cancelled.

use std::cell::RefCell;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use mio::net::{TcpListener, TcpStream, UdpSocket};
use mio::Interest;

use crate::object::{alloc_heap, hex_dec, Header, RELEASE};
use crate::reactor::{register, Registration, Wait};
use crate::scope::Cancel;
use crate::unwind::take_failure;
use crate::value::{Any, Arg, Call, Own, Shared};

/// Worked.
pub(crate) const OK: i64 = 0;
pub(crate) const REFUSED: i64 = 1;
pub(crate) const RESET: i64 = 2;
pub(crate) const TIMED_OUT: i64 = 3;
pub(crate) const IN_USE: i64 = 4;
pub(crate) const NOT_FOUND: i64 = 5;
pub(crate) const BROKEN_PIPE: i64 = 6;
pub(crate) const UNREACHABLE: i64 = 7;
/// `Other`, any other error.
pub(crate) const OTHER: i64 = 8;
/// The task was cancelled while it waited; the stdlib unwinds.
pub(crate) const CANCELLED: i64 = 9;
/// A read found the end of the stream.
pub(crate) const END: i64 = 10;

thread_local! {
    /// How the last call went, and Node's message for it.
    static LAST: RefCell<(i64, String)> = const { RefCell::new((OK, String::new())) };
}

/// Sets the outcome for this thread. Not inlined: a caller that waited may
/// be on another thread than before the wait.
#[inline(never)]
pub(crate) fn set_last(code: i64, message: String) {
    LAST.with(|l| *l.borrow_mut() = (code, message));
}

pub(crate) fn ok() {
    set_last(OK, String::new());
}

/// Records `error` from `call` on `address`, as Node writes it.
pub(crate) fn record(call: &str, error: &io::Error, address: &str) {
    let (status, code) = classify(error);
    let message = if address.is_empty() {
        format!("{call} {code}")
    } else {
        format!("{call} {code} {address}")
    };
    set_last(status, message);
}

/// The status and Node's code for `error`.
pub(crate) fn classify(error: &io::Error) -> (i64, &'static str) {
    if let Some(errno) = error.raw_os_error() {
        #[cfg(windows)]
        let errno = crate::windows::socket_code(errno);
        let found = match errno {
            libc::ECONNREFUSED => Some((REFUSED, "ECONNREFUSED")),
            libc::ECONNRESET => Some((RESET, "ECONNRESET")),
            libc::ETIMEDOUT => Some((TIMED_OUT, "ETIMEDOUT")),
            libc::EADDRINUSE => Some((IN_USE, "EADDRINUSE")),
            libc::EPIPE => Some((BROKEN_PIPE, "EPIPE")),
            libc::EHOSTUNREACH => Some((UNREACHABLE, "EHOSTUNREACH")),
            libc::ENETUNREACH => Some((UNREACHABLE, "ENETUNREACH")),
            libc::EADDRNOTAVAIL => Some((OTHER, "EADDRNOTAVAIL")),
            libc::EACCES => Some((OTHER, "EACCES")),
            libc::ECONNABORTED => Some((OTHER, "ECONNABORTED")),
            libc::ENOTCONN => Some((OTHER, "ENOTCONN")),
            libc::EMSGSIZE => Some((OTHER, "EMSGSIZE")),
            libc::EMFILE => Some((OTHER, "EMFILE")),
            libc::EAFNOSUPPORT => Some((OTHER, "EAFNOSUPPORT")),
            _ => None,
        };
        if let Some(found) = found {
            return found;
        }
    }
    match error.kind() {
        ErrorKind::ConnectionRefused => (REFUSED, "ECONNREFUSED"),
        ErrorKind::ConnectionReset => (RESET, "ECONNRESET"),
        ErrorKind::TimedOut => (TIMED_OUT, "ETIMEDOUT"),
        ErrorKind::AddrInUse => (IN_USE, "EADDRINUSE"),
        ErrorKind::BrokenPipe => (BROKEN_PIPE, "EPIPE"),
        ErrorKind::InvalidInput => (OTHER, "EINVAL"),
        _ => (OTHER, "EIO"),
    }
}

/// Records how a wait that did not end `Ready` ended.
pub(crate) fn record_wait(call: &str, wait: Wait, address: &str) {
    match wait {
        Wait::Cancelled => set_last(CANCELLED, String::new()),
        _ => record(call, &io::Error::from(ErrorKind::TimedOut), address),
    }
}

pub(crate) fn text(s: &str) -> *mut Header {
    crate::string::string_of(s.as_bytes())
}

pub(crate) unsafe fn str_of<V: crate::string::Value>(s: &V) -> &str {
    std::str::from_utf8_unchecked(crate::string::bytes(s))
}

/// How Node writes an address and port: `127.0.0.1:80`, `::1:80`.
pub(crate) fn shown(addr: &SocketAddr) -> String {
    format!("{}:{}", addr.ip(), addr.port())
}

/// No deadline.
pub(crate) fn forever() -> Option<Instant> {
    None
}

/// The deadline `ns` nanoseconds from now, or none for 0 or less.
pub(crate) fn deadline_in(ns: i64) -> Option<Instant> {
    (ns > 0).then(|| Instant::now() + Duration::from_nanos(ns as u64))
}

/// Waits until `registration` may be readable (`read`) or writable, until
/// `deadline` if there is one. The reactor's poll takes a bounded timeout,
/// so a wait with no deadline is a series of waits of an hour.
pub(crate) fn wait_for(registration: &Registration, read: bool, deadline: Option<Instant>) -> Wait {
    loop {
        let step = Instant::now() + Duration::from_secs(3600);
        let until = deadline.map_or(step, |d| d.min(step));
        let wait = if read {
            registration.wait_readable_until(until)
        } else {
            registration.wait_writable_until(until)
        };
        match wait {
            Wait::TimedOut if deadline.is_none_or(|d| Instant::now() < d) => {}
            wait => return wait,
        }
    }
}

/// Writing to a socket the peer closed must give `EPIPE`, not end the
/// program, as in Node.
///
/// Windows has no such signal.
#[cfg(windows)]
pub(crate) fn ignore_sigpipe() {}

/// Writing to a socket the peer closed must give `EPIPE`, not end the
/// program, as in Node.
#[cfg(unix)]
pub(crate) fn ignore_sigpipe() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: setting a signal's disposition to ignore.
    ONCE.call_once(|| unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    });
}

/// The addresses of `host` and `port`, from the system's resolver, as a
/// blocking call; a failure is recorded as Node's `ENOTFOUND`.
pub(crate) fn resolve(host: &str, port: u16) -> Option<Vec<SocketAddr>> {
    let name = host.to_string();
    let found = crate::blocking::blocking(move || {
        (name.as_str(), port)
            .to_socket_addrs()
            .map(|addrs| addrs.collect::<Vec<_>>())
    });
    match found {
        Ok(addrs) if !addrs.is_empty() => Some(addrs),
        _ => {
            set_last(NOT_FOUND, format!("getaddrinfo ENOTFOUND {host}"));
            None
        }
    }
}

/// An object holding `inner`, which its drop function `drop` frees.
pub(crate) fn handle<T>(
    inner: Arc<T>,
    drop: unsafe extern "C" fn(*mut Header, u64),
) -> *mut Header {
    #[repr(C)]
    struct Handle {
        header: Header,
        inner: *const (),
    }
    // SAFETY: the size of a `Handle`, whose drop function frees `inner`.
    unsafe {
        let object = alloc_heap(std::mem::size_of::<Handle>() as u64, Some(drop));
        (&raw mut (*object.cast::<Handle>()).inner).write(Arc::into_raw(inner).cast());
        object
    }
}

/// The `T` of a handle, which stays alive while the caller holds it.
///
/// # Safety
///
/// `object` must be a live handle made with a `T`.
pub(crate) unsafe fn inner_of<T>(object: *const Header) -> Arc<T> {
    let raw = object.cast::<u8>().add(std::mem::size_of::<Header>()) as *const *const T;
    let raw = raw.read();
    Arc::increment_strong_count(raw);
    Arc::from_raw(raw)
}

/// Frees the `T` of a handle.
///
/// # Safety
///
/// `object` must be a handle made with a `T`, being freed.
pub(crate) unsafe fn release<T>(object: *mut Header, mode: u64) {
    if mode == RELEASE {
        let raw = object.cast::<u8>().add(std::mem::size_of::<Header>()) as *const *const T;
        drop(Arc::from_raw(raw.read()));
    }
}

/// A listening TCP server, or the empty one a failed `listen` gives.
pub(crate) struct Server {
    // Dropped first: the reactor stops reporting before the socket closes.
    registration: Option<Registration>,
    listener: Option<TcpListener>,
    local: Option<SocketAddr>,
}

unsafe extern "C" fn drop_server(object: *mut Header, mode: u64) {
    release::<Server>(object, mode);
}

/// A TCP connection, or the empty one a failed call gives.
pub(crate) struct Socket {
    pub(crate) registration: Option<Registration>,
    pub(crate) stream: Option<TcpStream>,
    pub(crate) local: Option<SocketAddr>,
    pub(crate) peer: Option<SocketAddr>,
    /// `setTimeout`, in nanoseconds; 0 for none.
    pub(crate) timeout: AtomicI64,
    pub(crate) reading: AtomicBool,
    pub(crate) writing: AtomicBool,
}

pub(crate) unsafe extern "C" fn drop_socket(object: *mut Header, mode: u64) {
    release::<Socket>(object, mode);
}

impl Socket {
    pub(crate) fn empty() -> Socket {
        Socket {
            registration: None,
            stream: None,
            local: None,
            peer: None,
            timeout: AtomicI64::new(0),
            reading: AtomicBool::new(false),
            writing: AtomicBool::new(false),
        }
    }

    fn open(mut stream: TcpStream) -> io::Result<Socket> {
        let registration = register(&mut stream, Interest::READABLE | Interest::WRITABLE)?;
        Ok(Socket {
            local: stream.local_addr().ok(),
            peer: stream.peer_addr().ok(),
            registration: Some(registration),
            stream: Some(stream),
            ..Socket::empty()
        })
    }

    pub(crate) fn peer_text(&self) -> String {
        self.peer.as_ref().map(shown).unwrap_or_default()
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        deadline_in(self.timeout.load(Ordering::Acquire))
    }
}

/// Marks a direction of a socket busy while one task uses it.
pub(crate) struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    pub(crate) fn take(flag: &'a AtomicBool, call: &str) -> Option<Busy<'a>> {
        if flag.swap(true, Ordering::AcqRel) {
            set_last(
                OTHER,
                format!("{call} EBUSY: another task is already doing this on the socket"),
            );
            return None;
        }
        Some(Busy(flag))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Listens on `host` (every address when empty, as Node's `::`) and
/// `port`; 0 picks a free port.
///
/// # Safety
///
/// `host` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_net_listen(host: *const Header, port: i64) -> *mut Header {
    ignore_sigpipe();
    let empty = || {
        handle(
            Arc::new(Server {
                registration: None,
                listener: None,
                local: None,
            }),
            drop_server,
        )
    };
    let host = str_of(&host).to_string();
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("listen ERR_SOCKET_BAD_PORT {port}"));
        return empty();
    };
    let bound = if host.is_empty() {
        crate::http::listen_any(port)
    } else {
        let Some(addrs) = resolve(&host, port) else {
            return empty();
        };
        TcpListener::bind(addrs[0])
    };
    let place = if host.is_empty() {
        format!(":::{port}")
    } else {
        format!("{host}:{port}")
    };
    let mut listener = match bound {
        Ok(listener) => listener,
        Err(error) => {
            record("listen", &error, &place);
            return empty();
        }
    };
    let registration = match register(&mut listener, Interest::READABLE) {
        Ok(registration) => registration,
        Err(error) => {
            record("listen", &error, &place);
            return empty();
        }
    };
    ok();
    handle(
        Arc::new(Server {
            local: listener.local_addr().ok(),
            registration: Some(registration),
            listener: Some(listener),
        }),
        drop_server,
    )
}

/// The address `server` listens on, as text (`::` for every address).
///
/// # Safety
///
/// `server` must be a live server.
#[no_mangle]
pub unsafe extern "C" fn hex_net_server_host(server: *const Header) -> *mut Header {
    let server = inner_of::<Server>(server);
    text(&server.local.map(|a| a.ip().to_string()).unwrap_or_default())
}

/// The port `server` listens on.
///
/// # Safety
///
/// `server` must be a live server.
#[no_mangle]
pub unsafe extern "C" fn hex_net_server_port(server: *const Header) -> i64 {
    let server = inner_of::<Server>(server);
    server.local.map_or(0, |a| a.port() as i64)
}

/// The next connection to `server`, waiting for one.
///
/// # Safety
///
/// `server` must be a live server.
#[no_mangle]
pub unsafe extern "C" fn hex_net_accept(server: *const Header) -> *mut Header {
    let server = inner_of::<Server>(server);
    let empty = || handle(Arc::new(Socket::empty()), drop_socket);
    let (Some(listener), Some(registration)) = (&server.listener, &server.registration) else {
        set_last(OTHER, "accept EBADF".to_string());
        return empty();
    };
    loop {
        match accept_one(listener, registration, forever()) {
            Ok(Some(socket)) => {
                ok();
                return handle(Arc::new(socket), drop_socket);
            }
            Ok(None) => {}
            Err(wait) => {
                record_wait("accept", wait, "");
                return empty();
            }
        }
    }
}

/// One connection, or `None` for a failure worth trying again after.
pub(crate) fn accept_one(
    listener: &TcpListener,
    registration: &Registration,
    deadline: Option<Instant>,
) -> Result<Option<Socket>, Wait> {
    match listener.accept() {
        Ok((stream, _)) => Ok(Socket::open(stream).ok()),
        Err(e) if e.kind() == ErrorKind::WouldBlock => {
            match wait_for(registration, true, deadline) {
                Wait::Ready => Ok(None),
                wait => Err(wait),
            }
        }
        Err(e) if e.kind() == ErrorKind::Interrupted => Ok(None),
        Err(e) if e.kind() == ErrorKind::ConnectionAborted => Ok(None),
        // Out of descriptors: again once a connection closes, or after a
        // second (R10).
        Err(_) => {
            if crate::conns::wait_for_close(Some(Duration::from_secs(1))) {
                Ok(None)
            } else {
                Err(Wait::Cancelled)
            }
        }
    }
}

/// The servers `Net.serve` runs, which SIGTERM and SIGINT shut down as
/// they do HTTP servers (D48).
static SERVING: Mutex<Vec<Weak<Serving>>> = Mutex::new(Vec::new());

struct Serving {
    /// Cancelled when the server stops accepting.
    accept: Cancel,
    /// Cancelled when the grace time is over: connections still open.
    work: Cancel,
    stopping: AtomicBool,
    open: AtomicUsize,
}

/// Starts a graceful shutdown of every `Net.serve`; gives whether there
/// was one to shut down.
pub fn shutdown_all() -> bool {
    let servers: Vec<Arc<Serving>> = SERVING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    let mut any = false;
    for serving in servers {
        if !serving.stopping.swap(true, Ordering::AcqRel) {
            any = true;
            serving.accept.cancel();
        }
    }
    any
}

/// How long a server that stops waits for its open connections.
const GRACE: Duration = if cfg!(test) {
    Duration::from_millis(100)
} else {
    Duration::from_secs(10)
};

/// `Net.serve`: runs `closure` with each connection to `server`, each on a
/// task of its own, until SIGTERM or SIGINT; then waits up to 10 s for
/// open connections and cancels what is left. Takes over `server` and
/// `closure`. Gives 0, or a status when the server cannot serve.
///
/// # Safety
///
/// `server` must be a live server, and `closure` a closure that `call`
/// runs with one object.
#[no_mangle]
pub unsafe extern "C" fn hex_net_serve(
    server: *mut Header,
    closure: *mut Header,
    call: u64,
) -> i64 {
    serve_with(server, closure, call, |socket| {
        Some(handle(Arc::new(socket), drop_socket))
    })
}

/// `hex_net_serve`, where `open` turns each connection into the object the
/// closure gets, on the connection's task; `None` drops the connection
/// (`Tls.serve`, whose handshake failed).
///
/// # Safety
///
/// As for [`hex_net_serve`].
pub(crate) unsafe fn serve_with(
    server: *mut Header,
    closure: *mut Header,
    call: u64,
    open: impl Fn(Socket) -> Option<*mut Header> + Clone + Send + 'static,
) -> i64 {
    crate::io::flush_stdout();
    let inner = inner_of::<Server>(server);
    hex_dec(server);
    let closure = Shared::new(Own::from_raw(closure), Call::from_abi(&call));
    let (Some(listener), Some(registration)) = (&inner.listener, &inner.registration) else {
        set_last(OTHER, "accept EBADF".to_string());
        return OTHER;
    };
    crate::signal::install();
    let serving = Arc::new(Serving {
        accept: Cancel::default(),
        work: Cancel::default(),
        stopping: AtomicBool::new(false),
        open: AtomicUsize::new(0),
    });
    {
        let mut all = SERVING.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|s| s.strong_count() > 0);
        all.push(Arc::downgrade(&serving));
    }
    serving.accept.run(|| loop {
        // At the limit of connections, new ones wait in the kernel's
        // backlog (D120, R10).
        if !crate::conns::wait_for_room(false) {
            break;
        }
        match accept_one(listener, registration, forever()) {
            Ok(Some(socket)) => {
                let serving = serving.clone();
                let open = open.clone();
                // Its own reference: the connection may outlive the server's.
                let closure = closure.clone();
                serving.open.fetch_add(1, Ordering::AcqRel);
                let slot = crate::conns::open();
                let spawned = crate::sched::spawn(move || {
                    let _slot = slot;
                    serving.work.run(|| {
                        let peer = socket.peer_text();
                        if let Some(object) = open(socket) {
                            connection(&closure, Own::from_raw(object), peer);
                        }
                    });
                    serving.open.fetch_sub(1, Ordering::AcqRel);
                });
                if spawned.is_err() {
                    // No memory for a task: the socket was dropped with it.
                }
            }
            Ok(None) => {}
            Err(_) => break,
        }
    });
    let deadline = Instant::now() + GRACE;
    while serving.open.load(Ordering::Acquire) > 0 && Instant::now() < deadline {
        crate::reactor::sleep(Duration::from_millis(10));
    }
    serving.work.cancel();
    ok();
    OK
}

/// Runs the closure for one connection; a panic is logged.
fn connection(closure: &Shared, object: Own<Any>, peer: String) {
    if closure.run_with(object) {
        return;
    }
    let mut fields = vec![("remote", peer)];
    match take_failure() {
        Some(failure) => {
            fields.push(("panic", failure.message.clone()));
            crate::log::entry("ERROR", "connection panicked", &fields);
        }
        None => crate::log::entry("ERROR", "connection cancelled", &fields),
    }
}

/// A connection to `host` and `port`, trying each of its addresses in
/// turn, each until `timeout` nanoseconds have passed (none for 0).
///
/// # Safety
///
/// `host` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_net_connect(
    host: *const Header,
    port: i64,
    timeout: i64,
) -> *mut Header {
    let socket = connect_to(str_of(&host), port, timeout).unwrap_or_else(Socket::empty);
    handle(Arc::new(socket), drop_socket)
}

/// A connection to `host` and `port`, trying each of its addresses in
/// turn, each until `timeout` nanoseconds have passed (none for 0); `None`
/// once the failure is recorded.
pub(crate) fn connect_to(host: &str, port: i64, timeout: i64) -> Option<Socket> {
    ignore_sigpipe();
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("connect ERR_SOCKET_BAD_PORT {port}"));
        return None;
    };
    let addrs = resolve(host, port)?;
    let deadline = deadline_in(timeout);
    for (i, addr) in addrs.iter().enumerate() {
        let last = i + 1 == addrs.len();
        match connect_one(*addr, deadline) {
            Ok(socket) => {
                ok();
                return Some(socket);
            }
            Err(Some(wait)) => {
                record_wait("connect", wait, &shown(addr));
                return None;
            }
            Err(None) if last => return None,
            Err(None) => {}
        }
    }
    None
}

/// Why `stream` did not connect, when its peer's address gave `error`: the
/// socket's own error if it has one. macOS answers `EINVAL` for the address
/// once the other side refused, which may come after the socket was asked
/// for its error.
fn why_not(stream: &TcpStream, error: io::Error) -> io::Error {
    match stream.take_error() {
        Ok(Some(own)) => own,
        _ => error,
    }
}

/// The address `stream` is connected to, or `NotConnected` while it still
/// connects.
fn connected_to(stream: &TcpStream) -> io::Result<SocketAddr> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        if !crate::windows::socket::connected(stream.as_raw_socket()) {
            return Err(ErrorKind::NotConnected.into());
        }
    }
    stream.peer_addr()
}

/// Connects to `addr`; on failure, records it and gives `None`, or the
/// wait that stopped it.
pub(crate) fn connect_one(
    addr: SocketAddr,
    deadline: Option<Instant>,
) -> Result<Socket, Option<Wait>> {
    let fail = |error: io::Error| {
        record("connect", &error, &shown(&addr));
        None
    };
    let stream = TcpStream::connect(addr).map_err(fail)?;
    let mut socket = Socket::open(stream).map_err(fail)?;
    let (peer, local) = {
        let registration = socket.registration.as_ref().expect("an open socket");
        let stream = socket.stream.as_ref().expect("an open socket");
        loop {
            if let Ok(Some(error)) | Err(error) = stream.take_error() {
                return Err(fail(error));
            }
            match connected_to(stream) {
                Ok(peer) => break (peer, stream.local_addr().ok()),
                Err(e) if e.kind() == ErrorKind::NotConnected => {}
                Err(e) => return Err(fail(why_not(stream, e))),
            }
            match wait_for(registration, false, deadline) {
                Wait::Ready => {}
                wait => return Err(Some(wait)),
            }
        }
    };
    socket.peer = Some(peer);
    socket.local = local;
    Ok(socket)
}

/// Up to 64 KiB that `socket` received, waiting for some; empty with the
/// status `END` at the end of the stream.
///
/// # Safety
///
/// `socket` must be a live socket.
#[no_mangle]
pub unsafe extern "C" fn hex_net_read(socket: *const Header) -> *mut Header {
    let socket = inner_of::<Socket>(socket);
    let none = || crate::bytes::hex_bytes_new(std::ptr::null(), 0);
    let (Some(mut stream), Some(registration)) = (socket.stream.as_ref(), &socket.registration)
    else {
        set_last(OTHER, "read EBADF".to_string());
        return none();
    };
    let Some(_busy) = Busy::take(&socket.reading, "read") else {
        return none();
    };
    let deadline = socket.deadline();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                set_last(END, String::new());
                return none();
            }
            Ok(n) => {
                ok();
                return crate::bytes::hex_bytes_new(chunk.as_ptr(), n as u64);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                match wait_for(registration, true, deadline) {
                    Wait::Ready => {}
                    wait => {
                        record_wait("read", wait, &socket.peer_text());
                        return none();
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => {
                record("read", &e, &socket.peer_text());
                return none();
            }
        }
    }
}

/// Writes all of `data` to `socket`, waiting as it must.
///
/// # Safety
///
/// `socket` must be a live socket and `data` live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_net_write(socket: *const Header, data: *const Header) {
    let socket = inner_of::<Socket>(socket);
    let (Some(mut stream), Some(registration)) = (socket.stream.as_ref(), &socket.registration)
    else {
        set_last(OTHER, "write EBADF".to_string());
        return;
    };
    let Some(_busy) = Busy::take(&socket.writing, "write") else {
        return;
    };
    let deadline = socket.deadline();
    let mut rest = crate::bytes::bytes(data);
    while !rest.is_empty() {
        match stream.write(rest) {
            Ok(0) => {
                record(
                    "write",
                    &io::Error::from(ErrorKind::BrokenPipe),
                    &socket.peer_text(),
                );
                return;
            }
            Ok(n) => rest = &rest[n..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                match wait_for(registration, false, deadline) {
                    Wait::Ready => {}
                    wait => {
                        record_wait("write", wait, &socket.peer_text());
                        return;
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => {
                record("write", &e, &socket.peer_text());
                return;
            }
        }
    }
    ok();
}

/// Stops writing to `socket`: the peer reads the end of the stream, and
/// can still send (Node's `socket.end()`).
///
/// # Safety
///
/// `socket` must be a live socket.
#[no_mangle]
pub unsafe extern "C" fn hex_net_end(socket: *const Header) {
    let socket = inner_of::<Socket>(socket);
    if let Some(stream) = &socket.stream {
        let _ = stream.shutdown(Shutdown::Write);
    }
}

/// The remote (`remote`) or local address of `socket`, as text.
///
/// # Safety
///
/// `socket` must be a live socket.
#[no_mangle]
pub unsafe extern "C" fn hex_net_socket_host(socket: *const Header, remote: bool) -> *mut Header {
    let socket = inner_of::<Socket>(socket);
    let addr = if remote { socket.peer } else { socket.local };
    text(&addr.map(|a| a.ip().to_string()).unwrap_or_default())
}

/// The remote (`remote`) or local port of `socket`.
///
/// # Safety
///
/// `socket` must be a live socket.
#[no_mangle]
pub unsafe extern "C" fn hex_net_socket_port(socket: *const Header, remote: bool) -> i64 {
    let socket = inner_of::<Socket>(socket);
    let addr = if remote { socket.peer } else { socket.local };
    addr.map_or(0, |a| a.port() as i64)
}

/// `setTimeout`: a read or write of `socket` that waits longer than `ns`
/// nanoseconds fails with `ETIMEDOUT`; 0 waits for ever.
///
/// # Safety
///
/// `socket` must be a live socket.
#[no_mangle]
pub unsafe extern "C" fn hex_net_set_timeout(socket: *const Header, ns: i64) {
    inner_of::<Socket>(socket)
        .timeout
        .store(ns.max(0), Ordering::Release);
}

/// `setNoDelay`: whether small writes go out at once (no Nagle).
///
/// # Safety
///
/// `socket` must be a live socket.
#[no_mangle]
pub unsafe extern "C" fn hex_net_set_no_delay(socket: *const Header, on: bool) {
    if let Some(stream) = &inner_of::<Socket>(socket).stream {
        let _ = stream.set_nodelay(on);
    }
}

/// `setKeepAlive`: TCP keep-alive probes, the first after `delay_ns`
/// nanoseconds idle when it is more than 0.
///
/// # Safety
///
/// `socket` must be a live socket.
#[no_mangle]
pub unsafe extern "C" fn hex_net_set_keep_alive(socket: *const Header, on: bool, delay_ns: i64) {
    let socket = inner_of::<Socket>(socket);
    let Some(stream) = &socket.stream else {
        return;
    };
    set_keep_alive(stream, on, delay_ns);
}

#[cfg(windows)]
fn set_keep_alive(stream: &TcpStream, on: bool, delay_ns: i64) {
    use std::os::windows::io::AsRawSocket;
    let seconds = (on && delay_ns > 0).then(|| (delay_ns / 1_000_000_000).max(1) as i32);
    crate::windows::socket::keep_alive(stream.as_raw_socket(), on, seconds);
}

#[cfg(unix)]
fn set_keep_alive(stream: &TcpStream, on: bool, delay_ns: i64) {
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
    if on && delay_ns > 0 {
        let seconds = (delay_ns / 1_000_000_000).max(1) as libc::c_int;
        #[cfg(target_os = "macos")]
        set(libc::IPPROTO_TCP, libc::TCP_KEEPALIVE, seconds);
        #[cfg(not(target_os = "macos"))]
        set(libc::IPPROTO_TCP, libc::TCP_KEEPIDLE, seconds);
    }
}

/// How the last `Net`, `Dns` or `Dgram` call went.
#[no_mangle]
pub extern "C" fn hex_net_status() -> i64 {
    LAST.with(|l| l.borrow().0)
}

/// Node's message for the last call that failed.
#[no_mangle]
pub extern "C" fn hex_net_problem() -> *mut Header {
    LAST.with(|l| text(&l.borrow().1))
}

/// `Dns.lookupAll`: the addresses of `host`, as text, in the order the
/// system's resolver gives them, without repeats.
///
/// # Safety
///
/// `host` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_dns_lookup(host: *const Header) -> *mut Header {
    let host = str_of(&host).to_string();
    let mut found: Vec<String> = Vec::new();
    if let Some(addrs) = resolve(&host, 0) {
        for addr in addrs {
            let ip = addr.ip().to_string();
            if !found.contains(&ip) {
                found.push(ip);
            }
        }
        ok();
    }
    let texts: Vec<*mut Header> = found.iter().map(|s| text(s)).collect();
    crate::array::of_objects(&texts)
}

/// A UDP socket: its family, and once bound, the socket.
struct Datagram {
    v6: bool,
    bound: OnceLock<(UdpSocket, Registration)>,
    receiving: AtomicBool,
    sending: AtomicBool,
}

unsafe extern "C" fn drop_datagram(object: *mut Header, mode: u64) {
    release::<Datagram>(object, mode);
}

impl Datagram {
    fn any(&self, port: u16) -> SocketAddr {
        let ip = if self.v6 {
            IpAddr::V6(Ipv6Addr::UNSPECIFIED)
        } else {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        };
        SocketAddr::new(ip, port)
    }

    /// Binds to `addr`; recorded as `call` when it fails.
    fn bind(&self, addr: SocketAddr, call: &str) -> Option<&(UdpSocket, Registration)> {
        if self.bound.get().is_some() {
            set_last(OTHER, format!("{call} ERR_SOCKET_ALREADY_BOUND"));
            return None;
        }
        let made = UdpSocket::bind(addr).and_then(|mut socket| {
            let registration = register(&mut socket, Interest::READABLE | Interest::WRITABLE)?;
            Ok((socket, registration))
        });
        match made {
            Ok(pair) => {
                let _ = self.bound.set(pair);
                self.bound.get()
            }
            Err(error) => {
                record(call, &error, &shown(&addr));
                None
            }
        }
    }

    /// The address of `host` and `port` in this socket's family.
    fn target(&self, host: &str, port: u16) -> Option<SocketAddr> {
        let host = if host.is_empty() {
            if self.v6 {
                "::1"
            } else {
                "127.0.0.1"
            }
        } else {
            host
        };
        let addrs = resolve(host, port)?;
        let found = addrs.into_iter().find(|a| a.is_ipv6() == self.v6);
        if found.is_none() {
            set_last(NOT_FOUND, format!("getaddrinfo ENOTFOUND {host}"));
        }
        found
    }
}

/// `Dgram.createSocket`: a UDP socket of IPv6 (`v6`) or IPv4, not bound
/// yet.
#[no_mangle]
pub extern "C" fn hex_dgram_create(v6: bool) -> *mut Header {
    ignore_sigpipe();
    handle(
        Arc::new(Datagram {
            v6,
            bound: OnceLock::new(),
            receiving: AtomicBool::new(false),
            sending: AtomicBool::new(false),
        }),
        drop_datagram,
    )
}

/// Binds `socket` to `host` (every address when empty) and `port`.
///
/// # Safety
///
/// `socket` must be a live UDP socket and `host` a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_dgram_bind(socket: *const Header, host: *const Header, port: i64) {
    let socket = inner_of::<Datagram>(socket);
    let host = str_of(&host);
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("bind ERR_SOCKET_BAD_PORT {port}"));
        return;
    };
    let addr = if host.is_empty() {
        socket.any(port)
    } else {
        let Some(addrs) = resolve(host, port) else {
            return;
        };
        addrs[0]
    };
    if socket.bind(addr, "bind").is_some() {
        ok();
    }
}

/// Sends `data` to `host` and `port`, binding `socket` to a free port
/// first when it is not bound, as Node does.
///
/// # Safety
///
/// `socket` must be a live UDP socket, `data` live `bytes` and `host` a
/// live string.
#[no_mangle]
pub unsafe extern "C" fn hex_dgram_send(
    socket: *const Header,
    data: *const Header,
    host: *const Header,
    port: i64,
) {
    let socket = inner_of::<Datagram>(socket);
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("send ERR_SOCKET_BAD_PORT {port}"));
        return;
    };
    let Some(target) = socket.target(str_of(&host), port) else {
        return;
    };
    let pair = match socket.bound.get() {
        Some(pair) => pair,
        None => match socket.bind(socket.any(0), "send") {
            Some(pair) => pair,
            None => return,
        },
    };
    let Some(_busy) = Busy::take(&socket.sending, "send") else {
        return;
    };
    let message = crate::bytes::bytes(data);
    loop {
        match pair.0.send_to(message, target) {
            Ok(_) => {
                ok();
                return;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                match wait_for(&pair.1, false, forever()) {
                    Wait::Ready => {}
                    wait => {
                        record_wait("send", wait, &shown(&target));
                        return;
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => {
                record("send", &e, &shown(&target));
                return;
            }
        }
    }
}

thread_local! {
    /// Who sent the datagram the last `receive` gave.
    static SENDER: RefCell<Option<SocketAddr>> = const { RefCell::new(None) };
}

#[inline(never)]
fn set_sender(addr: Option<SocketAddr>) {
    SENDER.with(|s| *s.borrow_mut() = addr);
}

/// The next datagram `socket` receives, waiting for one; who sent it is
/// read right after with [`hex_dgram_sender_host`] and
/// [`hex_dgram_sender_port`].
///
/// # Safety
///
/// `socket` must be a live UDP socket.
#[no_mangle]
pub unsafe extern "C" fn hex_dgram_receive(socket: *const Header) -> *mut Header {
    let socket = inner_of::<Datagram>(socket);
    let none = || crate::bytes::hex_bytes_new(std::ptr::null(), 0);
    set_sender(None);
    let Some(pair) = socket.bound.get() else {
        set_last(OTHER, "recvmsg ERR_SOCKET_DGRAM_NOT_RUNNING".to_string());
        return none();
    };
    let Some(_busy) = Busy::take(&socket.receiving, "recvmsg") else {
        return none();
    };
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match pair.0.recv_from(&mut buf) {
            Ok((n, from)) => {
                set_sender(Some(from));
                ok();
                return crate::bytes::hex_bytes_new(buf.as_ptr(), n as u64);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                match wait_for(&pair.1, true, forever()) {
                    Wait::Ready => {}
                    wait => {
                        record_wait("recvmsg", wait, "");
                        return none();
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => {
                record("recvmsg", &e, "");
                return none();
            }
        }
    }
}

/// The address the last datagram came from, as text.
#[no_mangle]
pub extern "C" fn hex_dgram_sender_host() -> *mut Header {
    SENDER.with(|s| text(&s.borrow().map(|a| a.ip().to_string()).unwrap_or_default()))
}

/// The port the last datagram came from.
#[no_mangle]
pub extern "C" fn hex_dgram_sender_port() -> i64 {
    SENDER.with(|s| s.borrow().map_or(0, |a| a.port() as i64))
}

/// The address `socket` is bound to, as text; empty when it is not.
///
/// # Safety
///
/// `socket` must be a live UDP socket.
#[no_mangle]
pub unsafe extern "C" fn hex_dgram_host(socket: *const Header) -> *mut Header {
    let socket = inner_of::<Datagram>(socket);
    let local = socket.bound.get().and_then(|p| p.0.local_addr().ok());
    text(&local.map(|a| a.ip().to_string()).unwrap_or_default())
}

/// The port `socket` is bound to; 0 when it is not.
///
/// # Safety
///
/// `socket` must be a live UDP socket.
#[no_mangle]
pub unsafe extern "C" fn hex_dgram_port(socket: *const Header) -> i64 {
    let socket = inner_of::<Datagram>(socket);
    let local = socket.bound.get().and_then(|p| p.0.local_addr().ok());
    local.map_or(0, |a| a.port() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection still being opened when the grace time ends, such as a
    /// TLS handshake about to finish, calls the closure after the server
    /// has given up its own reference.
    #[test]
    fn a_connection_that_outlives_the_server_keeps_the_closure() {
        use crate::value::testing::{call_number, closure};
        let _lock = crate::object::test_lock();
        static CALLED: AtomicBool = AtomicBool::new(false);
        crate::sched::run(2, || unsafe {
            let host = text("127.0.0.1");
            let server = hex_net_listen(host, 0);
            let port = hex_net_server_port(server) as u16;
            let run = closure(|| CALLED.store(true, Ordering::Release));
            let client = std::thread::spawn(move || {
                std::net::TcpStream::connect(("127.0.0.1", port)).unwrap()
            });
            let open = |socket| {
                shutdown_all();
                // Longer than the grace time, whatever is cancelled.
                let until = Instant::now() + GRACE * 3;
                while Instant::now() < until {
                    crate::reactor::sleep(Duration::from_millis(10));
                }
                Some(handle(Arc::new(socket), drop_socket))
            };
            assert_eq!(serve_with(server, run.into_raw(), call_number(), open), OK);
            drop(client.join().unwrap());
        })
        .unwrap();
        assert!(CALLED.load(Ordering::Acquire));
    }

    #[test]
    fn errors_read_as_node_writes_them() {
        let refused = io::Error::from_raw_os_error(libc::ECONNREFUSED);
        record("connect", &refused, "127.0.0.1:1");
        assert_eq!(
            LAST.with(|l| l.borrow().clone()),
            (REFUSED, "connect ECONNREFUSED 127.0.0.1:1".to_string())
        );
        record(
            "listen",
            &io::Error::from_raw_os_error(libc::EADDRINUSE),
            ":::80",
        );
        assert_eq!(hex_net_status(), IN_USE);
        record_wait("read", Wait::TimedOut, "");
        assert_eq!(
            LAST.with(|l| l.borrow().clone()),
            (TIMED_OUT, "read ETIMEDOUT".to_string())
        );
        record_wait("read", Wait::Cancelled, "");
        assert_eq!(hex_net_status(), CANCELLED);
        assert_eq!(classify(&io::Error::other("x")), (OTHER, "EIO"));
    }

    #[test]
    fn a_refusal_that_comes_late_is_still_a_refusal() {
        // The port of a listener that is gone.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let error = match TcpStream::connect(addr) {
            Ok(stream) => {
                // Refused by now, and nobody has asked for the error yet.
                std::thread::sleep(std::time::Duration::from_millis(200));
                let error = stream.peer_addr().unwrap_err();
                why_not(&stream, error)
            }
            Err(error) => error,
        };
        assert_eq!(classify(&error), (REFUSED, "ECONNREFUSED"));
    }

    #[test]
    fn addresses_read_as_node_writes_them() {
        assert_eq!(shown(&"127.0.0.1:80".parse().unwrap()), "127.0.0.1:80");
        assert_eq!(shown(&"[::1]:80".parse().unwrap()), "::1:80");
    }
}
