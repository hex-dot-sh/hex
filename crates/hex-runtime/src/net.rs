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

use crate::gate::Gate;
use crate::reactor::{may_go_on, register, Registration, Wait};
use crate::scope::Cancel;
use crate::system::{make_socket, Patient};
use crate::task::charge_io;
use crate::unwind::take_failure;
use crate::value::{
    abi, blob, holding, text, texts, Array, Blob, Call, Func, Holding, Own, Shared, Text,
};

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

/// The outcome of the last call, as [`set_last`] took it.
#[inline(never)]
pub(crate) fn last() -> (i64, String) {
    LAST.with(|l| l.borrow().clone())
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

/// The address without its port, as Node writes it: with its interface when
/// it is of one network only (`fe80::1%en0`), as nothing could be sent to it
/// otherwise.
pub(crate) fn host_of(addr: &SocketAddr) -> String {
    match addr {
        SocketAddr::V6(v6) if v6.scope_id() != 0 && of_one_network(v6.ip()) => {
            format!("{}%{}", v6.ip(), crate::system::interface(v6.scope_id()))
        }
        _ => addr.ip().to_string(),
    }
}

/// Whether `ip` says nothing without the network it is of: `fe80::1`, and
/// the groups of one machine or one link, such as `ff02::1`.
fn of_one_network(ip: &std::net::Ipv6Addr) -> bool {
    let [first, ..] = ip.segments();
    ip.is_unicast_link_local() || matches!(first & 0xff0f, 0xff01 | 0xff02)
}

/// How Node writes an address and port: `127.0.0.1:80`, `::1:80`.
pub(crate) fn shown(addr: &SocketAddr) -> String {
    format!("{}:{}", host_of(addr), addr.port())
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

/// The addresses of `host` and `port`: an address is its own, and a name is
/// asked of the system's resolver, as a blocking call. On failure, records it
/// as Node's `ENOTFOUND` and gives `None`, or the wait that stopped it:
/// `deadline` ends the wait until it is this call's turn; the resolver takes
/// as long as it takes.
pub(crate) fn resolve_until(
    host: &str,
    port: u16,
    deadline: Option<Instant>,
) -> Result<Vec<SocketAddr>, Option<Wait>> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let name = host.to_string();
    let found = crate::blocking::blocking_until(deadline, move || {
        (name.as_str(), port)
            .to_socket_addrs()
            .map(|addrs| addrs.collect::<Vec<_>>())
    });
    match found {
        Err(wait) => Err(Some(wait)),
        Ok(Ok(addrs)) if !addrs.is_empty() => Ok(addrs),
        _ => {
            set_last(NOT_FOUND, format!("getaddrinfo ENOTFOUND {host}"));
            Err(None)
        }
    }
}

/// [`resolve_until`], with a wait that stopped it recorded too.
fn resolve(host: &str, port: u16, deadline: Option<Instant>) -> Option<Vec<SocketAddr>> {
    resolve_until(host, port, deadline)
        .map_err(|wait| {
            if let Some(wait) = wait {
                record_wait("getaddrinfo", wait, host);
            }
        })
        .ok()
}

/// A listening TCP server, or the empty one a failed `listen` gives.
pub struct Server {
    registration: Option<Registration>,
    listener: Option<TcpListener>,
    local: Option<SocketAddr>,
    /// Held by the task that accepts, see [`accept_in_turn`].
    turn: Turn,
}

impl Drop for Server {
    fn drop(&mut self) {
        // The reactor stops reporting before the socket closes.
        drop(self.registration.take());
        if let Some(listener) = self.listener.take() {
            crate::system::close_listener(listener);
        }
    }
}

/// A TCP connection, or the empty one a failed call gives.
pub struct Socket {
    pub(crate) registration: Option<Registration>,
    pub(crate) stream: Option<TcpStream>,
    pub(crate) local: Option<SocketAddr>,
    pub(crate) peer: Option<SocketAddr>,
    /// `setTimeout`, in nanoseconds; 0 for none.
    pub(crate) timeout: AtomicI64,
    pub(crate) reading: AtomicBool,
    pub(crate) writing: AtomicBool,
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
        let taken = Busy::try_take(flag);
        if taken.is_none() {
            set_last(
                OTHER,
                format!("{call} EBUSY: another task is already doing this on the socket"),
            );
        }
        taken
    }

    /// [`Busy::take`] for a caller that does something else instead.
    pub(crate) fn try_take(flag: &'a AtomicBool) -> Option<Busy<'a>> {
        (!flag.swap(true, Ordering::AcqRel)).then(|| Busy(flag))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Listens on `host` (every address when empty, as Node's `::`) and
/// `port`; 0 picks a free port.
#[abi]
pub fn hex_net_listen(host: &str, port: i64) -> Own<Holding<Server>> {
    crate::system::ignore_sigpipe();
    let empty = || {
        holding(Arc::new(Server {
            registration: None,
            listener: None,
            local: None,
            turn: Turn::default(),
        }))
    };
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("listen ERR_SOCKET_BAD_PORT {port}"));
        return empty();
    };
    let bound = if host.is_empty() {
        crate::http::listen_any(port)
    } else {
        let Some(addrs) = resolve(host, port, None) else {
            return empty();
        };
        make_socket(|| TcpListener::bind(addrs[0]))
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
    crate::io::serves();
    holding(Arc::new(Server {
        local: listener.local_addr().ok(),
        registration: Some(registration),
        listener: Some(listener),
        turn: Turn::default(),
    }))
}

/// The address `server` listens on, as text (`::` for every address).
#[abi]
pub fn hex_net_server_host(server: &Arc<Server>) -> Own<Text> {
    text(&server.local.map(|a| host_of(&a)).unwrap_or_default())
}

/// The port `server` listens on.
#[abi]
pub fn hex_net_server_port(server: &Arc<Server>) -> i64 {
    server.local.map_or(0, |a| a.port() as i64)
}

/// The next connection to `server`, waiting for one. Several tasks may wait:
/// each connection goes to one of them.
#[abi]
pub fn hex_net_accept(server: &Arc<Server>) -> Own<Holding<Socket>> {
    let empty = || holding(Arc::new(Socket::empty()));
    let (Some(listener), Some(registration)) = (&server.listener, &server.registration) else {
        set_last(OTHER, "accept EBADF".to_string());
        return empty();
    };
    loop {
        match accept_one(&server.turn, listener, registration) {
            Ok(Some(socket)) => {
                ok();
                return holding(Arc::new(socket));
            }
            Ok(None) => {}
            Err(ended) => {
                ended.record();
                return empty();
            }
        }
    }
}

/// One connection, or `None` for a failure worth trying again after.
fn accept_one(
    turn: &Turn,
    listener: &TcpListener,
    registration: &Registration,
) -> Result<Option<Socket>, Ended> {
    let accept = || crate::system::accept(listener);
    let listens = || crate::system::still_listens(listener);
    let accepted = accept_in_turn(turn, registration, accept, listens)?;
    Ok(accepted.and_then(|stream| Socket::open(stream).ok()))
}

/// Whose turn it is to accept on a server, see [`accept_in_turn`].
#[derive(Default)]
struct Turn {
    gate: Gate,
    /// When the server was last known to listen. Kept from one call to the
    /// next, and for all the tasks: a program that accepts with a limit
    /// shorter than the time between two looks never looked (D488).
    looked: Mutex<Option<Instant>>,
    /// Why the server listens no more.
    gone: OnceLock<String>,
}

/// Why a server takes no more connections.
#[derive(Debug, PartialEq)]
enum Ended {
    /// Its task was cancelled.
    Cancelled,
    /// It listens no more, for this reason.
    Gone(String),
}

impl Ended {
    fn record(self) {
        match self {
            Ended::Cancelled => record_wait("accept", Wait::Cancelled, ""),
            Ended::Gone(why) => set_last(OTHER, why),
        }
    }
}

/// What `accept` gives once there is a connection, or `None` for a failure
/// worth trying again after.
///
/// A registration wakes one task. So of the tasks that accept on one server
/// one at a time does it, which holds `turn`, and the others wait for that.
/// The next one tries before it waits: what came while the one before it was
/// taking its connection, or giving up, is there for it.
fn accept_in_turn<T>(
    turn: &Turn,
    registration: &Registration,
    accept: impl Fn() -> io::Result<T>,
    listens: impl Fn() -> io::Result<()>,
) -> Result<Option<T>, Ended> {
    let Some(_held) = turn.gate.enter() else {
        return Err(Ended::Cancelled);
    };
    // Else each of the others would find it out by a wait of its own.
    if let Some(why) = turn.gone.get() {
        return Err(Ended::Gone(why.clone()));
    }
    let gone = |why: String| {
        let _ = turn.gone.set(why.clone());
        Ended::Gone(why)
    };
    loop {
        let accepted = accept();
        charge_io(0);
        match accepted {
            Ok(accepted) => return Ok(Some(accepted)),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                let looked = || turn.looked.lock().unwrap_or_else(|e| e.into_inner());
                let look = crate::system::look_again()
                    .map(|every| *looked().get_or_insert_with(Instant::now) + every);
                if look.is_some_and(|at| at <= Instant::now()) {
                    listens().map_err(|e| gone(e.to_string()))?;
                    *looked() = Some(Instant::now());
                } else if wait_for(registration, true, look) == Wait::Cancelled {
                    return Err(Ended::Cancelled);
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => return Ok(None),
            Err(e) if e.kind() == ErrorKind::ConnectionAborted => return Ok(None),
            Err(e) if crate::system::listens_no_more(&e) => {
                return Err(gone(format!("accept {}", classify(&e).1)));
            }
            // Out of descriptors: again once a connection closes, or after a
            // second (R10).
            Err(_) => {
                return match crate::conns::wait_for_a_close(Duration::from_secs(1)) {
                    true => Ok(None),
                    false => Err(Ended::Cancelled),
                }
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

/// A connection the server waits for when it stops, until this is dropped:
/// with the connection's task, also one that could not start.
struct Open(Arc<Serving>);

impl Open {
    fn new(serving: &Arc<Serving>) -> Open {
        serving.open.fetch_add(1, Ordering::AcqRel);
        Open(serving.clone())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::AcqRel);
    }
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
#[abi]
pub fn hex_net_serve(server: Own<Holding<Server>>, closure: Own<Func>, call: Call) -> i64 {
    serve_with(server, closure, call, |socket| {
        Some(holding(Arc::new(socket)))
    })
}

/// `hex_net_serve`, where `open` turns each connection into the object the
/// closure gets, on the connection's task; `None` drops the connection
/// (`Tls.serve`, whose handshake failed).
pub(crate) fn serve_with<T: Send + Sync + 'static>(
    server: Own<Holding<Server>>,
    closure: Own<Func>,
    call: Call,
    open: impl Fn(Socket) -> Option<Own<Holding<T>>> + Clone + Send + 'static,
) -> i64 {
    crate::io::flush_stdout();
    let inner = server.held().clone();
    drop(server);
    let closure = Shared::new(closure, call);
    let (Some(listener), Some(registration)) = (&inner.listener, &inner.registration) else {
        set_last(OTHER, "accept EBADF".to_string());
        return OTHER;
    };
    crate::signal::install();
    let serving = Arc::new(Serving {
        // Inside the caller's scope: a server whose task is cancelled stops
        // with its connections (D431).
        accept: Cancel::inside(),
        work: Cancel::inside(),
        stopping: AtomicBool::new(false),
        open: AtomicUsize::new(0),
    });
    {
        let mut all = SERVING.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|s| s.strong_count() > 0);
        all.push(Arc::downgrade(&serving));
    }
    let mut gone = None;
    serving.accept.run(|| loop {
        // Connections may come without a pause.
        if may_go_on(None) == Wait::Cancelled {
            break;
        }
        // At the limit of connections, new ones wait in the kernel's
        // backlog (D120, R10).
        if !crate::conns::wait_for_room() {
            break;
        }
        match accept_one(&inner.turn, listener, registration) {
            Ok(Some(socket)) => {
                let counted = Open::new(&serving);
                let open = open.clone();
                // Its own reference: the connection may outlive the server's.
                let closure = closure.clone();
                let slot = crate::conns::open();
                let spawned = crate::sched::spawn(move || {
                    let _slot = slot;
                    counted.0.work.run(|| {
                        let peer = socket.peer_text();
                        if let Some(object) = open(socket) {
                            connection(&closure, object, peer);
                        }
                    });
                });
                if spawned.is_err() {
                    // No memory for a task: the socket was dropped with it.
                }
            }
            Ok(None) => {}
            Err(ended) => {
                gone = (ended != Ended::Cancelled).then_some(ended);
                break;
            }
        }
    });
    // Also when no signal stopped it, but its task was cancelled.
    serving.stopping.store(true, Ordering::Release);
    let deadline = Instant::now() + GRACE;
    while serving.open.load(Ordering::Acquire) > 0 && Instant::now() < deadline {
        crate::reactor::sleep(Duration::from_millis(10));
    }
    serving.work.cancel();
    if let Some(ended) = gone {
        ended.record();
        return OTHER;
    }
    ok();
    OK
}

/// Runs the closure for one connection; a panic is logged.
fn connection<T>(closure: &Shared, object: Own<Holding<T>>, peer: String) {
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
#[abi]
pub fn hex_net_connect(host: &str, port: i64, timeout: i64) -> Own<Holding<Socket>> {
    let socket = connect_to(host, port, timeout).unwrap_or_else(Socket::empty);
    holding(Arc::new(socket))
}

/// A connection to `host` and `port`, trying each of its addresses in
/// turn, each until `timeout` nanoseconds have passed (none for 0); `None`
/// once the failure is recorded.
pub(crate) fn connect_to(host: &str, port: i64, timeout: i64) -> Option<Socket> {
    crate::system::ignore_sigpipe();
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("connect ERR_SOCKET_BAD_PORT {port}"));
        return None;
    };
    let addrs = resolve(host, port, deadline_in(timeout))?;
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
    // As Go does: the next try gets another port, most likely.
    for _ in 0..3 {
        let socket = connect_once(addr, deadline)?;
        if !meets_itself(socket.peer, socket.local) {
            return Ok(socket);
        }
    }
    let refused = io::Error::from(ErrorKind::ConnectionRefused);
    record("connect", &refused, &shown(&addr));
    Err(None)
}

/// Whether a socket is connected to itself: nobody listens on the port, and
/// the system chose that very port for this end, which TCP lets meet itself.
/// It would read what it wrote, or wait for an answer for good (D481).
fn meets_itself(peer: Option<SocketAddr>, local: Option<SocketAddr>) -> bool {
    peer.is_some() && peer == local
}

fn connect_once(addr: SocketAddr, deadline: Option<Instant>) -> Result<Socket, Option<Wait>> {
    let fail = |error: io::Error| {
        record("connect", &error, &shown(&addr));
        None
    };
    let stream = make_socket(|| TcpStream::connect(addr)).map_err(fail)?;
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
#[abi]
pub fn hex_net_read(socket: &Arc<Socket>) -> Own<Blob> {
    let none = || blob(&[]);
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
        let read = stream.read(&mut chunk);
        // Compiled code lets other tasks run once the budget is spent.
        charge_io(*read.as_ref().unwrap_or(&0));
        match read {
            Ok(0) => {
                set_last(END, String::new());
                return none();
            }
            Ok(n) => {
                ok();
                return blob(&chunk[..n]);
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
#[abi]
pub fn hex_net_write(socket: &Arc<Socket>, data: &[u8]) {
    let (Some(stream), Some(registration)) = (&socket.stream, &socket.registration) else {
        set_last(OTHER, "write EBADF".to_string());
        return;
    };
    let Some(_busy) = Busy::take(&socket.writing, "write") else {
        return;
    };
    let deadline = socket.deadline();
    let mut rest = data;
    while !rest.is_empty() {
        let wrote = Patient(stream, registration).write(rest);
        charge_io(*wrote.as_ref().unwrap_or(&0));
        match wrote {
            Ok(0) => {
                record(
                    "write",
                    &io::Error::from(ErrorKind::BrokenPipe),
                    &socket.peer_text(),
                );
                return;
            }
            Ok(n) if n < rest.len() => {
                rest = &rest[n..];
                match may_go_on(deadline) {
                    Wait::Ready => {}
                    wait => {
                        record_wait("write", wait, &socket.peer_text());
                        return;
                    }
                }
            }
            Ok(_) => break,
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
#[abi]
pub fn hex_net_end(socket: &Arc<Socket>) {
    if let Some(stream) = &socket.stream {
        let _ = stream.shutdown(Shutdown::Write);
    }
}

/// The remote (`remote`) or local address of `socket`, as text.
#[abi]
pub fn hex_net_socket_host(socket: &Arc<Socket>, remote: bool) -> Own<Text> {
    let addr = if remote { socket.peer } else { socket.local };
    text(&addr.map(|a| host_of(&a)).unwrap_or_default())
}

/// The remote (`remote`) or local port of `socket`.
#[abi]
pub fn hex_net_socket_port(socket: &Arc<Socket>, remote: bool) -> i64 {
    let addr = if remote { socket.peer } else { socket.local };
    addr.map_or(0, |a| a.port() as i64)
}

/// `setTimeout`: a read or write of `socket` that waits longer than `ns`
/// nanoseconds fails with `ETIMEDOUT`; 0 waits for ever.
#[abi]
pub fn hex_net_set_timeout(socket: &Arc<Socket>, ns: i64) {
    socket.timeout.store(ns.max(0), Ordering::Release);
}

/// `setNoDelay`: whether small writes go out at once (no Nagle).
#[abi]
pub fn hex_net_set_no_delay(socket: &Arc<Socket>, on: bool) {
    if let Some(stream) = &socket.stream {
        let _ = stream.set_nodelay(on);
    }
}

/// `setKeepAlive`: TCP keep-alive probes, the first after `delay_ns`
/// nanoseconds idle when it is more than 0.
#[abi]
pub fn hex_net_set_keep_alive(socket: &Arc<Socket>, on: bool, delay_ns: i64) {
    let Some(stream) = &socket.stream else {
        return;
    };
    let seconds = (on && delay_ns > 0).then(|| (delay_ns / 1_000_000_000).max(1) as i32);
    crate::system::keep_alive(stream, on, seconds);
}

/// How the last `Net`, `Dns` or `Dgram` call went.
#[abi]
pub fn hex_net_status() -> i64 {
    status()
}

/// Not inlined, as [`set_last`] is not: `Http.fetch` asks after a wait.
#[inline(never)]
fn status() -> i64 {
    LAST.with(|l| l.borrow().0)
}

/// Node's message for the last call that failed.
#[abi]
pub fn hex_net_problem() -> Own<Text> {
    LAST.with(|l| text(&l.borrow().1))
}

/// `Dns.lookupAll`: the addresses of `host`, as text, in the order the
/// system's resolver gives them, without repeats.
#[abi]
pub fn hex_dns_lookup(host: &str) -> Own<Array<Text>> {
    let mut found: Vec<String> = Vec::new();
    if let Some(addrs) = resolve(host, 0, None) {
        for addr in addrs {
            let ip = host_of(&addr);
            if !found.contains(&ip) {
                found.push(ip);
            }
        }
        ok();
    }
    texts(found.iter().map(String::as_str))
}

/// A UDP socket: its family, and once bound, the socket.
pub struct Datagram {
    v6: bool,
    bound: OnceLock<(UdpSocket, Registration)>,
    receiving: AtomicBool,
    /// Held by the task that waits for room to send. Without a wait, tasks
    /// send at the same time: the system takes each message whole.
    sending: Gate,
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
        let taken = || {
            set_last(OTHER, format!("{call} ERR_SOCKET_ALREADY_BOUND"));
            None
        };
        if self.bound.get().is_some() {
            return taken();
        }
        let made = make_socket(|| UdpSocket::bind(addr)).and_then(|mut socket| {
            let registration = register(&mut socket, Interest::READABLE | Interest::WRITABLE)?;
            Ok((socket, registration))
        });
        match made {
            // Another task may have bound it since (D489).
            Ok(pair) => match self.bound.set(pair) {
                Ok(()) => self.bound.get(),
                Err(_) => taken(),
            },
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
        let addrs = resolve(host, port, None)?;
        let found = addrs.into_iter().find(|a| a.is_ipv6() == self.v6);
        if found.is_none() {
            set_last(NOT_FOUND, format!("getaddrinfo ENOTFOUND {host}"));
        }
        found
    }
}

/// `Dgram.createSocket`: a UDP socket of IPv6 (`v6`) or IPv4, not bound
/// yet.
#[abi]
pub fn hex_dgram_create(v6: bool) -> Own<Holding<Datagram>> {
    crate::system::ignore_sigpipe();
    holding(Arc::new(Datagram {
        v6,
        bound: OnceLock::new(),
        receiving: AtomicBool::new(false),
        sending: Gate::default(),
    }))
}

/// Binds `socket` to `host` (every address when empty) and `port`.
#[abi]
pub fn hex_dgram_bind(socket: &Arc<Datagram>, host: &str, port: i64) {
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("bind ERR_SOCKET_BAD_PORT {port}"));
        return;
    };
    let addr = if host.is_empty() {
        socket.any(port)
    } else {
        // Attack round 50 (D510): a socket for IPv4 bound to `localhost` got
        // the address for IPv6, and nothing that was sent to it came.
        let Some(addr) = socket.target(host, port) else {
            return;
        };
        addr
    };
    if socket.bind(addr, "bind").is_some() {
        // It waits for what others send, as a server does.
        crate::io::serves();
        ok();
    }
}

/// Sends `data` to `host` and `port`, binding `socket` to a free port
/// first when it is not bound, as Node does.
#[abi]
pub fn hex_dgram_send(socket: &Arc<Datagram>, data: &[u8], host: &str, port: i64) {
    let Ok(port) = u16::try_from(port) else {
        set_last(OTHER, format!("send ERR_SOCKET_BAD_PORT {port}"));
        return;
    };
    let Some(target) = socket.target(host, port) else {
        return;
    };
    let pair = match socket.bound.get() {
        Some(pair) => pair,
        // Another task may bind it at the same moment: to send, that will do.
        None => match socket.bind(socket.any(0), "send").or(socket.bound.get()) {
            Some(pair) => pair,
            None => return,
        },
    };
    // Attack round 43 (D502): a server that answers each message in a task of
    // its own was told `EBUSY` by some of its sends, and lost the answer.
    let mut waits = None;
    loop {
        let sent = pair.0.send_to(data, target);
        charge_io(*sent.as_ref().unwrap_or(&0));
        match sent {
            Ok(_) => {
                ok();
                return;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if waits.is_none() {
                    waits = socket.sending.enter();
                }
                let wait = match waits {
                    Some(_) => wait_for(&pair.1, false, forever()),
                    None => Wait::Cancelled,
                };
                match wait {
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
/// read right after with [`hex_dgram_sender_host`],
/// [`hex_dgram_sender_family`] and
/// [`hex_dgram_sender_port`].
#[abi]
pub fn hex_dgram_receive(socket: &Arc<Datagram>) -> Own<Blob> {
    let none = || blob(&[]);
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
        let received = pair.0.recv_from(&mut buf);
        charge_io(received.as_ref().map_or(0, |(n, _)| *n));
        match received {
            Ok((n, from)) => {
                set_sender(Some(from));
                ok();
                return blob(&buf[..n]);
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
#[abi]
pub fn hex_dgram_sender_host() -> Own<Text> {
    SENDER.with(|s| text(&s.borrow().map(|a| host_of(&a)).unwrap_or_default()))
}

/// The family of the address the last datagram came from: 4 or 6.
#[abi]
pub fn hex_dgram_sender_family() -> i64 {
    SENDER.with(|s| {
        if s.borrow().is_some_and(|a| a.is_ipv6()) {
            6
        } else {
            4
        }
    })
}

/// The port the last datagram came from.
#[abi]
pub fn hex_dgram_sender_port() -> i64 {
    SENDER.with(|s| s.borrow().map_or(0, |a| a.port() as i64))
}

/// The address `socket` is bound to, as text; empty when it is not.
#[abi]
pub fn hex_dgram_host(socket: &Arc<Datagram>) -> Own<Text> {
    let local = socket.bound.get().and_then(|p| p.0.local_addr().ok());
    text(&local.map(|a| host_of(&a)).unwrap_or_default())
}

/// The port `socket` is bound to; 0 when it is not.
#[abi]
pub fn hex_dgram_port(socket: &Arc<Datagram>) -> i64 {
    let local = socket.bound.get().and_then(|p| p.0.local_addr().ok());
    local.map_or(0, |a| a.port() as i64)
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/net.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn a_socket_that_met_itself_is_seen() {
        // Attack round 25 (D481): a connection to a port where nobody listens
        // got that port for its own end, and `Postgres.connect` waited for
        // good.
        let itself = |stream: &std::net::TcpStream| {
            meets_itself(stream.peer_addr().ok(), stream.local_addr().ok())
        };
        #[cfg(target_os = "linux")]
        assert!(itself(&crate::system::met_itself()));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        assert!(!itself(&std::net::TcpStream::connect(at).unwrap()));
        assert!(meets_itself(Some(at), Some(at)));
        assert!(!meets_itself(None, None));
    }

    #[test]
    fn an_address_of_one_network_says_which() {
        let of = |ip: &str, scope| {
            let ip = ip.parse().unwrap();
            host_of(&std::net::SocketAddrV6::new(ip, 80, 0, scope).into())
        };
        assert_eq!(of("fe80::1", 0), "fe80::1");
        assert_eq!(of("2001:db8::1", 1), "2001:db8::1");
        // No interface has this number, and the system takes it as it is.
        assert_eq!(of("fe80::1", 987_654), "fe80::1%987654");
        // The first is the loopback one, `lo0` or `lo`, on Unix.
        assert!(of("fe80::1", 1).starts_with("fe80::1%"));
        // The groups of one machine and of one link, and one of any size.
        assert!(of("ff01::1", 1).starts_with("ff01::1%"));
        assert!(of("ff02::1", 1).starts_with("ff02::1%"));
        assert_eq!(of("ff0e::1", 1), "ff0e::1");
        #[cfg(unix)]
        assert!(of("fe80::1", 1).starts_with("fe80::1%lo"));
    }

    #[test]
    #[cfg(target_vendor = "apple")]
    fn a_write_without_network_memory_keeps_its_time() {
        // Attack round 31 (D487): it tried again for good, and held its
        // worker.
        use crate::system::no_memory;
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let socket = Arc::new(connect_to("127.0.0.1", i64::from(port), 0).unwrap());
            let (mut peer, _) = listener.accept().unwrap();
            hex_net_set_timeout(&socket, 200_000_000);
            let short = no_memory::to(port);
            let others = Arc::new(AtomicBool::new(false));
            let ran = others.clone();
            crate::sched::spawn(move || ran.store(true, Ordering::Release)).unwrap();
            hex_net_write(&socket, b"lost");
            assert_eq!(hex_net_status(), TIMED_OUT);
            assert!(others.load(Ordering::Acquire));
            // And goes on once there is some again.
            crate::sched::spawn(move || {
                crate::reactor::sleep(Duration::from_millis(20));
                drop(short);
            })
            .unwrap();
            hex_net_write(&socket, b"here");
            assert_eq!(hex_net_status(), OK);
            let mut got = [0; 4];
            peer.read_exact(&mut got).unwrap();
            assert_eq!(&got, b"here");
        })
        .unwrap();
    }

    #[test]
    fn a_datagram_socket_is_bound_once_whoever_else_binds_it() {
        // Attack round 33 (D489): two tasks that bound it at once were both
        // told that it was done, and one of the addresses was not.
        let _lock = crate::object::test_lock();
        let done = Arc::new([const { AtomicUsize::new(0) }; 3]);
        let said = done.clone();
        const ROUNDS: usize = 200;
        crate::sched::run(4, move || {
            for _ in 0..ROUNDS {
                let socket = Arc::new(Datagram {
                    v6: false,
                    bound: OnceLock::new(),
                    receiving: AtomicBool::new(false),
                    sending: Gate::default(),
                });
                for sends in [false, false, true] {
                    let (socket, said) = (socket.clone(), said.clone());
                    crate::sched::spawn(move || {
                        if sends {
                            hex_dgram_send(&socket, b"here", "127.0.0.1", 9);
                        } else {
                            hex_dgram_bind(&socket, "127.0.0.1", 0);
                        }
                        let (status, message) = last();
                        let bound = message == "bind ERR_SOCKET_ALREADY_BOUND";
                        assert!(status == OK || (!sends && bound), "{message}");
                        let which = if sends { 2 } else { usize::from(status == OK) };
                        said[which].fetch_add(1, Ordering::AcqRel);
                    })
                    .unwrap();
                }
            }
        })
        .unwrap();
        let [refused, bound, sent] = [0, 1, 2].map(|i| done[i].load(Ordering::Acquire));
        assert_eq!((refused + bound, sent), (2 * ROUNDS, ROUNDS));
        // At most one of each round, and none where the send came first.
        assert!(bound <= ROUNDS, "{bound}");
    }

    #[test]
    fn tasks_send_on_one_datagram_socket_at_once() {
        // Attack round 43 (D502): a server that answers each message in a
        // task of its own was told `EBUSY` by some of its sends.
        let _lock = crate::object::test_lock();
        let sent = Arc::new(AtomicUsize::new(0));
        let all = sent.clone();
        const TASKS: usize = 8;
        const MESSAGES: usize = 2_000;
        crate::sched::run(4, move || {
            let socket = Arc::new(Datagram {
                v6: false,
                bound: OnceLock::new(),
                receiving: AtomicBool::new(false),
                sending: Gate::default(),
            });
            for _ in 0..TASKS {
                let (socket, all) = (socket.clone(), all.clone());
                crate::sched::spawn(move || {
                    for _ in 0..MESSAGES {
                        hex_dgram_send(&socket, b"here", "127.0.0.1", 9);
                        assert_eq!(last(), (OK, String::new()));
                        all.fetch_add(1, Ordering::AcqRel);
                    }
                })
                .unwrap();
            }
        })
        .unwrap();
        assert_eq!(sent.load(Ordering::Acquire), TASKS * MESSAGES);
    }

    #[test]
    fn all_that_accept_learn_at_once_that_the_server_is_gone() {
        // Attack round 31 (D487): each had to find it out in its turn, five
        // seconds after the one before.
        let _lock = crate::object::test_lock();
        let asked = Arc::new(AtomicUsize::new(0));
        let asks = asked.clone();
        crate::sched::run(1, move || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let mut listener = TcpListener::from_std(listener);
            let registration = register(&mut listener, Interest::READABLE).unwrap();
            let server = Arc::new((Turn::default(), registration, listener));
            for _ in 0..5 {
                let (server, asks) = (server.clone(), asks.clone());
                crate::sched::spawn(move || {
                    let accept = || -> io::Result<()> {
                        asks.fetch_add(1, Ordering::AcqRel);
                        // Until all the others wait for their turn.
                        crate::reactor::sleep(Duration::from_millis(20));
                        let bad = if cfg!(windows) { 10009 } else { libc::EBADF };
                        Err(io::Error::from_raw_os_error(bad))
                    };
                    let accepted = accept_in_turn(&server.0, &server.1, accept, || Ok(()));
                    assert!(matches!(accepted, Err(Ended::Gone(_))));
                })
                .unwrap();
            }
        })
        .unwrap();
        assert_eq!(asked.load(Ordering::Acquire), 1);
    }

    #[test]
    #[cfg(target_vendor = "apple")]
    fn accepting_with_a_short_limit_learns_that_the_server_is_gone() {
        // Attack round 32 (D488): each call started the time until it looks
        // anew, and none took that long.
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let mut listener = TcpListener::from_std(listener);
            let registration = register(&mut listener, Interest::READABLE).unwrap();
            let turn = Turn::default();
            let every = crate::system::look_again().unwrap();
            let (mut limits, began) = (0, std::time::Instant::now());
            let why = loop {
                let limit = Cancel::default();
                let over = limit.clone();
                crate::sched::spawn(move || {
                    crate::reactor::sleep(every / 4);
                    over.cancel();
                })
                .unwrap();
                let accept = || listener.accept().map(drop);
                let closed = || Err(io::Error::other("closed"));
                match limit.run(|| accept_in_turn(&turn, &registration, accept, closed)) {
                    Err(Ended::Cancelled) => limits += 1,
                    ended => break ended,
                }
                assert!(limits < 40, "it never looked");
            };
            assert_eq!(why, Err(Ended::Gone("closed".to_string())));
            // On a busy computer one limit alone may take as long.
            assert!(began.elapsed() >= every, "{limits}");
        })
        .unwrap();
    }

    /// A connection still being opened when the grace time ends, such as a
    /// TLS handshake about to finish, calls the closure after the server
    /// has given up its own reference.
    #[test]
    fn a_connection_that_outlives_the_server_keeps_the_closure() {
        use crate::value::testing::closure;
        let _lock = crate::object::test_lock();
        static CALLED: AtomicBool = AtomicBool::new(false);
        crate::sched::run(2, || {
            let server = hex_net_listen("127.0.0.1", 0);
            let port = hex_net_server_port(server.held()) as u16;
            let (run, call) = closure(|| CALLED.store(true, Ordering::Release));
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
                Some(holding(Arc::new(socket)))
            };
            assert_eq!(serve_with(server, run, call, open), OK);
            drop(client.join().unwrap());
        })
        .unwrap();
        assert!(CALLED.load(Ordering::Acquire));
    }

    /// A connection whose task cannot start, for want of memory, is not one
    /// the server waits for when it stops.
    #[test]
    fn a_connection_that_cannot_start_is_not_waited_for() {
        use crate::value::testing::closure;
        let _lock = crate::object::test_lock();
        static LEFT: AtomicUsize = AtomicUsize::new(usize::MAX);
        // One worker, as the failure is asked for on its thread.
        crate::sched::run(1, || {
            let server = hex_net_listen("127.0.0.1", 0);
            let port = hex_net_server_port(server.held()) as u16;
            let (run, call) = closure(|| panic!("the connection's task started"));
            let client = std::thread::spawn(move || {
                let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                // Until the server drops the connection.
                let _ = stream.read(&mut [0]);
                let serving = SERVING.lock().unwrap().last().unwrap().upgrade().unwrap();
                shutdown_all();
                serving
            });
            crate::sched::FAIL_SPAWN.set(true);
            assert_eq!(hex_net_serve(server, run, call), OK);
            assert!(!crate::sched::FAIL_SPAWN.get(), "no task was refused");
            let serving = client.join().unwrap();
            LEFT.store(serving.open.load(Ordering::Acquire), Ordering::Release);
        })
        .unwrap();
        assert_eq!(LEFT.load(Ordering::Acquire), 0);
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
