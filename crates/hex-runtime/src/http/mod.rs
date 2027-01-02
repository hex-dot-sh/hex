//! The HTTP/1.1 server (D38, D44, D48, D59, T73), written in the blocking
//! style on green threads: one task per connection, which parks while the
//! socket is not ready.
//!
//! - **Requests** are read by [`parse`]: keep-alive, pipelining, bodies by
//!   length or chunked, `Expect: 100-continue`. A malformed request gets a
//!   plain answer (400, 408, 413, 431) and the connection is closed.
//! - **Limits** (D48, D59): the head 16 KB and complete within 10 s of its
//!   first byte, the body 1 MB within 30 s, an idle keep-alive connection
//!   closed after 60 s, each answer written within 30 s.
//! - **Answers** get `date` and `content-length`, and no `server` header.
//!   A handler's own `content-length`, `transfer-encoding`, `connection`
//!   and `date` are dropped; a header that could split the answer, or a
//!   status outside 200 to 599, makes it a plain 500.
//! - **Shutdown** on SIGTERM or SIGINT (see [`crate::signal`]), or by
//!   [`Shutdown::shutdown`]: the server stops accepting, closes idle
//!   connections, lets requests in progress finish with `connection:
//!   close`, and waits at most 10 s for them. Then it cancels what is left,
//!   which stops at its next suspension point (T69).
//! - **Addresses** (D59.3): `[::]`, which takes IPv4 too, or `0.0.0.0`
//!   where IPv6 is missing.
//! - **HTTPS** (T123): with a `Tls` context, each connection does its TLS
//!   handshake on its own task, within the idle time, with ALPN `h2` and
//!   `http/1.1`; a handshake that fails closes the connection.
//! - **HTTP/2** (T126, D84): a connection whose handshake chose `h2` is
//!   served by [`h2::serve`], each stream on a task of its own, with the
//!   same handler and limits.
//! - **WebSockets** (T214, D200): an HTTP/1.1 request answered with `101`
//!   hands its connection over to [`websocket`] while its handler runs;
//!   the connection then closes.

pub mod client;
pub mod form;
pub(crate) mod h2;
pub mod hex;
pub mod parse;
pub mod websocket;

use std::io::{self, Read, Write};
#[cfg(unix)]
use std::net::Ipv6Addr;
use std::net::{Ipv4Addr, SocketAddr};
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd};
#[cfg(windows)]
use std::os::windows::io::AsRawSocket;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use mio::net::{TcpListener, TcpStream};
use mio::Interest;

use crate::reactor::{register, Registration, Wait};
use crate::scope::Cancel;
use parse::{Chunked, Framing, Reject};

/// The limits of the server (D48, D59).
#[derive(Clone, Debug)]
pub struct Limits {
    pub header_bytes: usize,
    pub body_bytes: usize,
    /// From the first byte of a request to the end of its head.
    pub header_time: Duration,
    /// From the end of the head to the end of the body.
    pub body_time: Duration,
    /// Between requests on a kept-alive connection.
    pub idle_time: Duration,
    /// To write one answer.
    pub write_time: Duration,
    /// How long a shutdown waits for requests in progress.
    pub grace_time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            header_bytes: 16 * 1024,
            body_bytes: 1024 * 1024,
            header_time: Duration::from_secs(10),
            body_time: Duration::from_secs(30),
            idle_time: Duration::from_secs(60),
            write_time: Duration::from_secs(30),
            grace_time: Duration::from_secs(10),
        }
    }
}

/// A request, as the handler gets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    /// The path and query, as sent: `/todos?done=true`.
    pub target: String,
    /// Names lowercased, in order.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The body was not read before the handler: a `multipart/form-data`
    /// one, which the handler reads through [`Stream::read_body`] (T215,
    /// D206). `body` is empty then.
    pub streamed: bool,
}

/// Why the rest of a body cannot be read (T215).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyStop {
    /// It did not come within the body's time.
    TimedOut,
    /// The client went away, or sent a body that is not well framed.
    Closed,
}

/// An answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// A plain text answer, as the server's own ones are (D48).
    pub fn text(status: u16, body: &str) -> Response {
        Response {
            status,
            headers: vec![(
                "content-type".to_string(),
                "text/plain; charset=utf-8".to_string(),
            )],
            body: body.as_bytes().to_vec(),
        }
    }
}

/// What runs each request, on its connection's task.
pub type Handler = Arc<dyn Fn(Request) -> Response + Send + Sync>;

/// Where a handler can write its answer as it makes it (T129, D104): the
/// head, then the body in parts, instead of returning it whole.
pub trait Stream {
    /// Writes the head of `status` and `headers` first, then `part`; gives
    /// `false` once the connection failed or the head was refused.
    fn write(&mut self, status: u16, headers: &[(String, String)], part: &[u8]) -> bool;
    /// Ends the body; gives whether it all went out.
    fn finish(&mut self) -> bool;
    /// Whether the connection can become a WebSocket: HTTP/1.1 before any
    /// of the answer went out (T214).
    fn upgradable(&self) -> bool {
        false
    }
    /// Writes `head`, a `101` answer, then hands the connection over for a
    /// WebSocket, with where the server keeps its WebSockets and whether
    /// it is shutting down; `None` when it cannot, or the head did not go
    /// out. The server closes the connection once the handler returns.
    fn upgrade(&mut self, _head: &[u8]) -> Option<(websocket::Taken, Arc<websocket::Open>, bool)> {
        None
    }
    /// The next piece of a body the server left for the handler (T215,
    /// D206), `Ok(None)` at its end, or when there is none.
    fn read_body(&mut self) -> Result<Option<Vec<u8>>, BodyStop> {
        Ok(None)
    }
}

/// The stream of the request running, which [`stream_slot`] finds: a
/// context of the request's scope, so it follows the task to any worker.
pub struct StreamSlot(Mutex<Option<*mut (dyn Stream + 'static)>>);

// SAFETY: the stream is used only by the request's own task, while the
// server holds it (see `with_stream`), and the pointer is cleared first.
unsafe impl Send for StreamSlot {}
unsafe impl Sync for StreamSlot {}

impl StreamSlot {
    /// Runs `f` with the stream, if the request still has one.
    pub fn with<T>(&self, f: impl FnOnce(&mut dyn Stream) -> T) -> Option<T> {
        let slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: set by `with_stream` to a stream that outlives the slot
        // being set; the lock keeps it from being cleared meanwhile.
        slot.map(|stream| f(unsafe { &mut *stream }))
    }
}

/// The stream of the request running on this task, if its server can
/// stream.
pub fn stream_slot() -> Option<Arc<StreamSlot>> {
    crate::scope::context::<StreamSlot>()
}

/// Runs `handler` for `request` with `stream` as where it may write as it
/// goes.
fn with_stream(handler: &Handler, request: Request, stream: &mut dyn Stream) -> Response {
    // SAFETY: only the lifetime changes; the slot is cleared below, before
    // `stream` goes.
    let stream: *mut (dyn Stream + 'static) = unsafe { std::mem::transmute(stream) };
    let slot = Arc::new(StreamSlot(Mutex::new(Some(stream))));
    let scope = Cancel::with_context(slot.clone());
    let answer = scope.run(|| handler(request));
    *slot.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    answer
}

/// An answer written as it is made, with chunked transfer (HTTP/1.1).
struct Chunks<'a> {
    conn: &'a mut Conn,
    /// Whether the server is shutting down, which closes the connection
    /// after this answer, as of when its head is written.
    stopping: &'a AtomicBool,
    /// The server's WebSockets, for one this request makes.
    websockets: &'a Arc<websocket::Open>,
    /// The connection became a WebSocket.
    upgraded: bool,
    write_time: Duration,
    head_only: bool,
    keep: bool,
    started: bool,
    /// The status had no body, so no chunks either.
    bodiless: bool,
    /// The `content-length` the handler gave a stream (T216: a static
    /// file known in full): the body then goes out as it is, with no
    /// chunks, and a body of another length cuts the connection off.
    length: Option<usize>,
    sent: usize,
    failed: bool,
    finished: bool,
    /// The body the handler has not read yet (T215).
    unread: Option<Unread>,
}

/// A request body the server left for the handler to read (T215, D206).
struct Unread {
    left: Left,
    /// `Expect: 100-continue` was asked and not answered yet: the client
    /// waits for it before it sends the body.
    continue_needed: bool,
    /// When the body must have arrived: the body's time from the first
    /// read.
    deadline: Option<Instant>,
    limits: Limits,
}

enum Left {
    Length(usize),
    Chunked(Chunked),
}

impl Chunks<'_> {
    /// Reads and drops what is left of the body the handler did not read,
    /// up to `max` bytes, so the connection can serve its next request;
    /// gives whether it could. A client still waiting for `100 Continue`
    /// sent none of it, and the connection closes instead.
    fn drain(&mut self, max: usize) -> bool {
        if self.unread.as_ref().is_some_and(|u| u.continue_needed) {
            self.unread = None;
            return false;
        }
        let mut dropped = 0;
        loop {
            match self.read_body() {
                Ok(Some(piece)) => {
                    dropped += piece.len();
                    if dropped > max {
                        self.unread = None;
                        return false;
                    }
                }
                Ok(None) => return true,
                Err(_) => return false,
            }
        }
    }
}

impl Stream for Chunks<'_> {
    fn write(&mut self, status: u16, headers: &[(String, String)], part: &[u8]) -> bool {
        if self.failed || self.finished {
            return false;
        }
        let mut out = Vec::new();
        if !self.started {
            self.started = true;
            self.bodiless = bodiless(status);
            self.length = headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse().ok())
                .filter(|_| !self.bodiless);
            self.keep = self.keep && !self.stopping.load(Ordering::Acquire);
            match head_of(status, headers, self.keep, self.length) {
                Some(head) => out.extend_from_slice(head.as_bytes()),
                None => {
                    // A head that could split the answer: a plain 500.
                    let plain = Response::text(500, "internal server error");
                    out = render(&plain, self.head_only, false);
                    self.keep = false;
                    let deadline = Instant::now() + self.write_time;
                    let _ = self.conn.write_all(&out, deadline);
                    self.failed = true;
                    return false;
                }
            }
        }
        if !self.head_only && !bodiless(status) && !part.is_empty() {
            if let Some(n) = self.length {
                let part = &part[..part.len().min(n.saturating_sub(self.sent))];
                self.sent += part.len();
                out.extend_from_slice(part);
            } else {
                out.extend_from_slice(format!("{:x}\r\n", part.len()).as_bytes());
                out.extend_from_slice(part);
                out.extend_from_slice(b"\r\n");
            }
        }
        let deadline = Instant::now() + self.write_time;
        if self.conn.write_all(&out, deadline).is_err() {
            self.failed = true;
        }
        !self.failed
    }

    fn finish(&mut self) -> bool {
        if self.failed || self.finished || !self.started {
            return false;
        }
        self.finished = true;
        if !self.head_only && !self.bodiless {
            if let Some(n) = self.length {
                // Fewer bytes than it said: the client would wait for the
                // rest, so the connection closes.
                if self.sent != n {
                    self.failed = true;
                }
            } else {
                let deadline = Instant::now() + self.write_time;
                if self.conn.write_all(b"0\r\n\r\n", deadline).is_err() {
                    self.failed = true;
                }
            }
        }
        !self.failed
    }

    fn upgradable(&self) -> bool {
        !self.started && !self.failed && !self.finished && !self.head_only
    }

    fn upgrade(&mut self, head: &[u8]) -> Option<(websocket::Taken, Arc<websocket::Open>, bool)> {
        if !self.upgradable() {
            return None;
        }
        self.started = true;
        self.finished = true;
        self.keep = false;
        let deadline = Instant::now() + self.write_time;
        if self.conn.write_all(head, deadline).is_err() {
            self.failed = true;
            return None;
        }
        // The WebSocket takes the descriptor itself over and registers it
        // again: the server stops having it reported now, and lets go of
        // its own `TcpStream` without closing it once the request is done
        // (`Conn::taken`). One descriptor per connection, as the limit of
        // connections counts them (D120).
        let _ = crate::reactor::deregister_source(&mut self.conn.stream);
        // SAFETY: the descriptor stays open: `connection` forgets the
        // server's stream once it sees `taken`, so only this one closes it.
        #[cfg(unix)]
        let stream = unsafe { TcpStream::from_raw_fd(self.conn.stream.as_raw_fd()) };
        // SAFETY: as above.
        #[cfg(windows)]
        let stream = unsafe { crate::windows::socket::again(self.conn.stream.as_raw_socket()) };
        self.conn.taken = true;
        self.upgraded = true;
        let taken = websocket::Taken {
            stream,
            tls: self.conn.tls.take(),
            buf: std::mem::take(&mut self.conn.buf),
        };
        let stopping = self.stopping.load(Ordering::Acquire);
        Some((taken, self.websockets.clone(), stopping))
    }

    fn read_body(&mut self) -> Result<Option<Vec<u8>>, BodyStop> {
        let Some(unread) = self.unread.as_mut() else {
            return Ok(None);
        };
        let fail = |chunks: &mut Self, stop: BodyStop| {
            chunks.unread = None;
            chunks.keep = false;
            Err(stop)
        };
        if unread.continue_needed {
            unread.continue_needed = false;
            // Once the answer has begun, the client has its answer.
            if !self.started {
                let deadline = Instant::now() + self.write_time;
                if self
                    .conn
                    .write_all(b"HTTP/1.1 100 Continue\r\n\r\n", deadline)
                    .is_err()
                {
                    return fail(self, BodyStop::Closed);
                }
            }
        }
        let unread = self.unread.as_mut().expect("still unread");
        let deadline = *unread
            .deadline
            .get_or_insert_with(|| Instant::now() + unread.limits.body_time);
        let stop = |stop: Stop| match stop {
            Stop::TimedOut => BodyStop::TimedOut,
            _ => BodyStop::Closed,
        };
        match &mut unread.left {
            Left::Length(left) => {
                if *left == 0 {
                    self.unread = None;
                    return Ok(None);
                }
                if self.conn.buf.is_empty() {
                    if let Err(e) = self.conn.fill(deadline) {
                        return fail(self, stop(e));
                    }
                }
                let n = (*left).min(self.conn.buf.len());
                *left -= n;
                let piece: Vec<u8> = self.conn.buf.drain(..n).collect();
                if *left == 0 {
                    self.unread = None;
                }
                Ok(Some(piece))
            }
            Left::Chunked(chunked) => loop {
                let mut piece = Vec::new();
                let fed = chunked.feed(&self.conn.buf, &mut piece, &unread.limits);
                let Ok((used, done)) = fed else {
                    return fail(self, BodyStop::Closed);
                };
                self.conn.buf.drain(..used);
                if done {
                    self.unread = None;
                    return Ok((!piece.is_empty()).then_some(piece));
                }
                if !piece.is_empty() {
                    return Ok(Some(piece));
                }
                if let Err(e) = self.conn.fill(deadline) {
                    return fail(self, stop(e));
                }
            },
        }
    }
}

/// A bound server, not yet serving.
pub struct Server {
    listener: TcpListener,
    state: Arc<State>,
    tls: Option<Arc<rustls::ServerConfig>>,
}

/// Stops a server from another task or thread.
#[derive(Clone)]
pub struct Shutdown(Arc<State>);

struct State {
    port: u16,
    /// Cancelled when the server stops accepting.
    accept: Cancel,
    /// Cancelled then too: connections waiting for their next request.
    idle: Cancel,
    /// Cancelled when the grace time is over: requests in progress.
    work: Cancel,
    stopping: AtomicBool,
    /// Connections with a request in progress.
    busy: AtomicUsize,
    /// The connections that became WebSockets (T214).
    websockets: Arc<websocket::Open>,
}

impl Shutdown {
    /// Starts a graceful shutdown; [`Server::serve`] returns once it is done.
    pub fn shutdown(&self) {
        if self.0.stopping.swap(true, Ordering::AcqRel) {
            return;
        }
        self.0.accept.cancel();
        self.0.idle.cancel();
        // WebSockets close with 1001, so their clients reconnect elsewhere.
        self.0.websockets.going_away();
    }

    pub fn is_stopping(&self) -> bool {
        self.0.stopping.load(Ordering::Acquire)
    }
}

/// The servers running, which a signal shuts down.
static SERVERS: Mutex<Vec<Weak<State>>> = Mutex::new(Vec::new());

/// Starts a graceful shutdown of every server, `Net.serve` too; gives
/// `false` when there is none to shut down, or every one is shutting down
/// already.
pub fn shutdown_all() -> bool {
    let servers: Vec<Arc<State>> = SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    let mut any = crate::net::shutdown_all();
    for state in servers {
        if !state.stopping.load(Ordering::Acquire) {
            any = true;
            Shutdown(state).shutdown();
        }
    }
    any
}

/// A listener on `port` on every address, IPv6 and IPv4 when it can (D59.3),
/// as `Net.listen` with no host uses it; 0 picks a free port.
pub(crate) fn listen_any(port: u16) -> io::Result<TcpListener> {
    match listen_v6(port) {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port))),
    }
}

/// Listens on `port` on every address (D59.3); 0 picks a free port.
pub fn bind(port: u16) -> io::Result<Server> {
    // A client that goes away while its answer is written, as one reading
    // an event stream does, gives `EPIPE`; it must not end the server
    // (T213).
    crate::net::ignore_sigpipe();
    let listener = match listen_v6(port) {
        Ok(listener) => listener,
        Err(_) => TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))?,
    };
    server_on(listener)
}

/// Listens on `port` on 127.0.0.1 alone, as `hex verify --play` does
/// (stdlib §7); 0 picks a free port.
pub fn bind_loopback(port: u16) -> io::Result<Server> {
    crate::net::ignore_sigpipe();
    server_on(TcpListener::bind(SocketAddr::from((
        Ipv4Addr::LOCALHOST,
        port,
    )))?)
}

/// A server on `listener`, not serving yet.
fn server_on(listener: TcpListener) -> io::Result<Server> {
    let port = listener.local_addr()?.port();
    let state = Arc::new(State {
        port,
        accept: Cancel::default(),
        idle: Cancel::default(),
        work: Cancel::default(),
        stopping: AtomicBool::new(false),
        busy: AtomicUsize::new(0),
        websockets: Arc::default(),
    });
    Ok(Server {
        listener,
        state,
        tls: None,
    })
}

/// A listener on `[::]` that takes IPv4 too.
#[cfg(windows)]
fn listen_v6(port: u16) -> io::Result<TcpListener> {
    let listener = crate::windows::socket::listen_v6(port)?;
    listener.set_nonblocking(true)?;
    Ok(TcpListener::from_std(listener))
}

/// A listener on `[::]` that takes IPv4 too.
#[cfg(unix)]
fn listen_v6(port: u16) -> io::Result<TcpListener> {
    // SAFETY: plain socket calls on a socket this function owns until it
    // hands it to `TcpListener`.
    unsafe {
        let fd = libc::socket(libc::AF_INET6, libc::SOCK_STREAM, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let listener = std::net::TcpListener::from_raw_fd(fd);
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

impl Server {
    pub fn port(&self) -> u16 {
        self.state.port
    }

    /// Serves HTTPS with `config`, offering ALPN `h2`, then `http/1.1`.
    pub fn with_tls(mut self, config: &rustls::ServerConfig) -> Server {
        let mut config = config.clone();
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        self.tls = Some(Arc::new(config));
        self
    }

    pub fn shutdown_handle(&self) -> Shutdown {
        Shutdown(self.state.clone())
    }

    /// Serves until a shutdown, on a scheduler's task. Each connection gets
    /// a task of its own.
    pub fn serve(mut self, limits: Limits, handler: Handler) -> io::Result<()> {
        crate::signal::install();
        let state = self.state.clone();
        {
            let mut servers = SERVERS.lock().unwrap_or_else(|e| e.into_inner());
            servers.retain(|s| s.strong_count() > 0);
            servers.push(Arc::downgrade(&state));
        }
        let registration = register(&mut self.listener, Interest::READABLE)?;
        let limits = Arc::new(limits);
        state.accept.run(|| loop {
            // At the limit of connections (D120, R10): the longest idle one
            // closes, and new ones wait in the kernel's backlog.
            if !crate::conns::wait_for_room(true) {
                break;
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nodelay(true);
                    let (state, limits, handler) = (state.clone(), limits.clone(), handler.clone());
                    let tls = self.tls.clone();
                    let slot = crate::conns::open();
                    let idle = crate::conns::idle(state.idle.child());
                    let spawned = crate::sched::spawn(move || {
                        let _slot = slot;
                        connection(stream, tls, &state, &limits, &handler, idle);
                    });
                    if spawned.is_err() {
                        // No memory for a task: the stream is dropped, and
                        // the client sees the connection close.
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let forever = Instant::now() + Duration::from_secs(3600);
                    if registration.wait_readable_until(forever) == Wait::Cancelled {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => {}
                // Out of descriptors: an idle connection closes, or one
                // closes on its own, or a second passes (R10).
                Err(_) => {
                    crate::conns::evict_idlest();
                    if !crate::conns::wait_for_close(Some(Duration::from_secs(1))) {
                        break;
                    }
                }
            }
        });
        drop(registration);
        drop(self.listener);
        let deadline = Instant::now() + limits.grace_time;
        while state.busy.load(Ordering::Acquire) > 0 && Instant::now() < deadline {
            crate::reactor::sleep(Duration::from_millis(10));
        }
        state.work.cancel();
        Ok(())
    }
}

/// Why a connection stops reading or writing.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Closed,
    TimedOut,
    Cancelled,
    Failed,
}

struct Conn {
    stream: TcpStream,
    registration: Registration,
    /// Bytes read and not used yet.
    buf: Vec<u8>,
    /// Whether the last read took all there was, so more is there only
    /// after the reactor says so: most requests come whole in one read,
    /// and another before each wait is a system call for nothing. Not for
    /// TLS, which reads in its own pieces.
    drained: bool,
    /// The TLS connection over `stream`, for HTTPS.
    tls: Option<Box<rustls::Connection>>,
    /// A WebSocket owns `stream`'s descriptor now (T214): it must not be
    /// closed with the connection.
    taken: bool,
}

/// Waits as a TLS step asks, until `deadline`.
fn wait_tls(registration: &Registration, readable: bool, deadline: Instant) -> Result<(), Stop> {
    let wait = if readable {
        registration.wait_readable_until(deadline)
    } else {
        registration.wait_writable_until(deadline)
    };
    match wait {
        Wait::Ready => Ok(()),
        Wait::TimedOut => Err(Stop::TimedOut),
        Wait::Cancelled => Err(Stop::Cancelled),
    }
}

/// The size of a read from a socket.
const READ_SIZE: usize = 16 * 1024;

thread_local! {
    /// What a socket is read into before its bytes are appended where
    /// they are wanted: one per thread rather than an array on the task's
    /// stack, whose pages would stay in memory for as long as the task
    /// waits, hours for a WebSocket.
    static READ_BUFFER: std::cell::RefCell<Vec<u8>> =
        std::cell::RefCell::new(vec![0; READ_SIZE]);
}

/// Runs `read` with this thread's read buffer. `read` must not wait (no
/// other task may run on this thread meanwhile): it reads what is there
/// and appends it before it returns.
///
/// Not inlined: its callers read, wait and read again in a loop, and may
/// be on another thread after a wait. Inlined, they kept the address of the
/// first thread's buffer, so two threads read into one buffer and requests
/// got each other's bytes (R27).
#[inline(never)]
pub(crate) fn with_read_buffer<R>(read: impl FnOnce(&mut [u8]) -> R) -> R {
    let mut read = Some(read);
    let done = READ_BUFFER.with(|buffer| match buffer.try_borrow_mut() {
        Ok(mut buffer) => Some((read.take().expect("read once"))(&mut buffer)),
        Err(_) => None,
    });
    match done {
        Some(done) => done,
        None => (read.take().expect("read once"))(&mut vec![0; READ_SIZE]),
    }
}

impl Conn {
    /// Reads more into `buf`, waiting until `deadline`.
    fn fill(&mut self, deadline: Instant) -> Result<usize, Stop> {
        let (stream, buf) = (&self.stream, &mut self.buf);
        if let Some(tls) = self.tls.as_mut() {
            loop {
                let step = with_read_buffer(|chunk| {
                    let step = crate::tls::read(tls, stream, chunk);
                    if let crate::tls::Step::Ready(n) = step {
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    step
                });
                match step {
                    crate::tls::Step::Ready(n) => return Ok(n),
                    crate::tls::Step::Wait(readable) => {
                        wait_tls(&self.registration, readable, deadline)?
                    }
                    crate::tls::Step::End => return Err(Stop::Closed),
                    crate::tls::Step::Failed(_) => return Err(Stop::Failed),
                }
            }
        }
        loop {
            let read = if std::mem::take(&mut self.drained) && !self.registration.closed() {
                Err(io::ErrorKind::WouldBlock.into())
            } else {
                with_read_buffer(|chunk| {
                    let read = (&*stream).read(chunk);
                    if let Ok(n) = read {
                        buf.extend_from_slice(&chunk[..n]);
                        // Windows reports a socket by another mechanism,
                        // which promises nothing after a short read.
                        self.drained = n < chunk.len() && cfg!(not(windows));
                    }
                    read
                })
            };
            match read {
                Ok(0) => return Err(Stop::Closed),
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    match self.registration.wait_readable_until(deadline) {
                        Wait::Ready => {}
                        Wait::TimedOut => return Err(Stop::TimedOut),
                        Wait::Cancelled => return Err(Stop::Cancelled),
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Failed),
            }
        }
    }

    fn write_all(&mut self, mut bytes: &[u8], deadline: Instant) -> Result<(), Stop> {
        if let Some(tls) = self.tls.as_mut() {
            loop {
                match crate::tls::write(tls, &self.stream, &mut bytes) {
                    crate::tls::Step::Ready(_) => return Ok(()),
                    crate::tls::Step::Wait(readable) => {
                        wait_tls(&self.registration, readable, deadline)?
                    }
                    crate::tls::Step::End => return Err(Stop::Closed),
                    crate::tls::Step::Failed(_) => return Err(Stop::Failed),
                }
            }
        }
        while !bytes.is_empty() {
            match self.stream.write(bytes) {
                Ok(0) => return Err(Stop::Closed),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    match self.registration.wait_writable_until(deadline) {
                        Wait::Ready => {}
                        Wait::TimedOut => return Err(Stop::TimedOut),
                        Wait::Cancelled => return Err(Stop::Cancelled),
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Failed),
            }
        }
        Ok(())
    }

    /// Writes `head` then `body`, in one write where the socket takes
    /// both (R17), so a large body is not copied behind its head first.
    fn write_both(&mut self, head: &[u8], body: &[u8], deadline: Instant) -> Result<(), Stop> {
        if body.is_empty() || self.tls.is_some() {
            // TLS copies what it encrypts as it goes.
            self.write_all(head, deadline)?;
            return if body.is_empty() {
                Ok(())
            } else {
                self.write_all(body, deadline)
            };
        }
        let mut sent = 0;
        while sent < head.len() {
            let parts = [io::IoSlice::new(&head[sent..]), io::IoSlice::new(body)];
            match self.stream.write_vectored(&parts) {
                Ok(0) => return Err(Stop::Closed),
                Ok(n) => sent += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    match self.registration.wait_writable_until(deadline) {
                        Wait::Ready => {}
                        Wait::TimedOut => return Err(Stop::TimedOut),
                        Wait::Cancelled => return Err(Stop::Cancelled),
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Failed),
            }
        }
        self.write_all(&body[(sent - head.len()).min(body.len())..], deadline)
    }

    /// Closes after an answer the client may still be sending to: stops
    /// writing, then reads what is left for a moment, so the close does not
    /// reset the connection and lose the answer.
    fn close(mut self) {
        let deadline = Instant::now() + Duration::from_millis(500);
        if let Some(tls) = self.tls.as_mut() {
            // TLS's own end first, so the client knows the answer is whole.
            while let Some(crate::tls::Step::Wait(readable)) = crate::tls::close(tls, &self.stream)
            {
                if wait_tls(&self.registration, readable, deadline).is_err() {
                    break;
                }
            }
        }
        let _ = self.stream.shutdown(std::net::Shutdown::Write);
        let mut drained = 0;
        while drained < 256 * 1024 {
            self.buf.clear();
            match self.fill(deadline) {
                Ok(n) => drained += n,
                Err(_) => break,
            }
        }
    }
}

/// Counts a connection as busy while a request is in progress.
struct Busy<'a>(&'a State);

impl<'a> Busy<'a> {
    fn new(state: &'a State) -> Self {
        state.busy.fetch_add(1, Ordering::AcqRel);
        Busy(state)
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.busy.fetch_sub(1, Ordering::AcqRel);
    }
}

fn connection(
    mut stream: TcpStream,
    tls: Option<Arc<rustls::ServerConfig>>,
    state: &Arc<State>,
    limits: &Arc<Limits>,
    handler: &Handler,
    idle: crate::conns::Idle,
) {
    let Ok(registration) = register(&mut stream, Interest::READABLE | Interest::WRITABLE) else {
        return;
    };
    let tls = match tls {
        Some(config) => match rustls::ServerConnection::new(config) {
            Ok(conn) => Some(Box::new(rustls::Connection::Server(conn))),
            Err(_) => return,
        },
        None => None,
    };
    let mut conn = Conn {
        stream,
        registration,
        buf: Vec::new(),
        drained: false,
        tls,
        taken: false,
    };
    // The TLS handshake and the head of the first request come within the
    // header time from the start (D120, R10); later requests within the
    // idle time, then the header time.
    let first_deadline = Instant::now() + limits.header_time;
    let mut first = true;
    // The connection's requests run in a scope of its own inside the
    // server's work: each request opens one inside it for its stream
    // (`with_stream`), which would otherwise take the lock of the server's
    // scope that every connection shares (T456). Cancelling the server's
    // work cancels it too.
    let work = state.work.child();
    loop {
        if conn.buf.is_empty() {
            let deadline = if first {
                first_deadline
            } else {
                Instant::now() + limits.idle_time
            };
            // A shutdown, or the limit of connections, closes a connection
            // waiting here, silently.
            if idle.wait(|| conn.fill(deadline)).is_err()
                || state.idle.is_cancelled()
                || idle.evicted()
            {
                return;
            }
        }
        let is_first = std::mem::take(&mut first);
        // The handshake is done with the first bytes: HTTP/2 when it chose
        // `h2`.
        if is_first
            && conn
                .tls
                .as_ref()
                .is_some_and(|tls| tls.alpn_protocol() == Some(b"h2"))
        {
            let Conn {
                stream,
                registration,
                buf,
                tls,
                taken: _,
                drained: _,
            } = conn;
            if let Some(tls) = tls {
                h2::serve(stream, registration, *tls, buf, state, limits, handler);
            }
            return;
        }
        let _busy = Busy::new(state);
        let head_deadline = is_first.then_some(first_deadline);
        let keep = work.run(|| request(&mut conn, state, limits, handler, head_deadline));
        match keep {
            Ok(true) => {}
            Ok(false) => return conn.close(),
            Err(Some(reject)) => {
                let answer = Response::text(reject.0, reject.1);
                let bytes = render(&answer, false, false);
                let deadline = Instant::now() + limits.write_time;
                if work.run(|| conn.write_all(&bytes, deadline)).is_ok() {
                    conn.close();
                }
                return;
            }
            Err(None) => {
                if conn.taken {
                    // The WebSocket closes the descriptor.
                    let Conn { stream, .. } = conn;
                    std::mem::forget(stream);
                }
                return;
            }
        }
    }
}

/// Reads one request, runs the handler and writes its answer; gives
/// whether the connection stays open. `Err(Some(answer))` is a refusal to
/// write before closing, `Err(None)` a connection to drop.
fn request(
    conn: &mut Conn,
    state: &State,
    limits: &Limits,
    handler: &Handler,
    head_deadline: Option<Instant>,
) -> Result<bool, Option<(u16, &'static str)>> {
    let refuse = |reject: Reject| {
        Some(match reject {
            Reject::Bad => (400, "bad request"),
            Reject::TooLarge => (413, "payload too large"),
            Reject::HeadTooLarge => (431, "request header fields too large"),
        })
    };
    let timed_out = |stop: Stop| match stop {
        Stop::TimedOut => Some((408, "request timeout")),
        _ => None,
    };
    let deadline = head_deadline.unwrap_or_else(|| Instant::now() + limits.header_time);
    let (head, used) = loop {
        match parse::head(&conn.buf, limits) {
            Ok(Some(found)) => break found,
            Ok(None) => {
                conn.fill(deadline).map_err(timed_out)?;
            }
            Err(reject) => return Err(refuse(reject)),
        }
    };
    conn.buf.drain(..used);
    let deadline = Instant::now() + limits.body_time;
    let continue_needed = head.expect_continue
        && match head.framing {
            Framing::Length(n) => n > conn.buf.len(),
            Framing::Chunked => true,
        };
    // A multipart form is read by the handler, as it asks (T215).
    let unread = head.streamed.then(|| Unread {
        left: match head.framing {
            Framing::Length(n) => Left::Length(n),
            Framing::Chunked => Left::Chunked(Chunked::default()),
        },
        continue_needed,
        deadline: None,
        limits: Limits {
            body_bytes: usize::MAX,
            ..limits.clone()
        },
    });
    if continue_needed && unread.is_none() {
        let write_deadline = Instant::now() + limits.write_time;
        conn.write_all(b"HTTP/1.1 100 Continue\r\n\r\n", write_deadline)
            .map_err(|_| None)?;
    }
    let body = match head.framing {
        _ if unread.is_some() => Vec::new(),
        Framing::Length(n) => {
            while conn.buf.len() < n {
                conn.fill(deadline).map_err(timed_out)?;
            }
            if n >= LARGE && conn.buf.len() == n {
                // The buffer itself, when it holds a large body and
                // nothing after it (R17).
                std::mem::take(&mut conn.buf)
            } else {
                conn.buf.drain(..n).collect()
            }
        }
        Framing::Chunked => {
            let mut chunked = Chunked::default();
            let mut body = Vec::new();
            loop {
                let (used, done) = chunked.feed(&conn.buf, &mut body, limits).map_err(refuse)?;
                conn.buf.drain(..used);
                if done {
                    break body;
                }
                conn.fill(deadline).map_err(timed_out)?;
            }
        }
    };
    let head_only = head.method == "HEAD";
    let request = Request {
        method: head.method,
        target: head.target,
        headers: head.headers,
        body,
        streamed: unread.is_some(),
    };
    // HTTP/1.0 has no chunked transfer: its answers are whole.
    let (answer, drained) = if head.minor >= 1 {
        let mut chunks = Chunks {
            conn: &mut *conn,
            stopping: &state.stopping,
            websockets: &state.websockets,
            upgraded: false,
            write_time: limits.write_time,
            head_only,
            keep: head.keep_alive,
            started: false,
            bodiless: false,
            length: None,
            sent: 0,
            failed: false,
            finished: false,
            unread,
        };
        let answer = with_stream(handler, request, &mut chunks);
        if chunks.upgraded {
            // A WebSocket, which has ended: the connection closes.
            return Err(None);
        }
        // What the handler left of a form is read and dropped first, so
        // the next request starts where it should.
        let drained = chunks.keep && chunks.drain(limits.body_bytes);
        if chunks.started {
            // Written as it went: a body that did not end is cut off by
            // closing the connection.
            return Ok(chunks.keep && chunks.finished && !chunks.failed && drained);
        }
        (answer, drained)
    } else {
        (handler(request), true)
    };
    // A shutdown that began while the handler ran closes the connection.
    let keep = head.keep_alive && drained && !state.stopping.load(Ordering::Acquire);
    let (bytes, body) = rendered(&answer, head_only, keep);
    let deadline = Instant::now() + limits.write_time;
    conn.write_both(&bytes, body, deadline).map_err(|_| None)?;
    Ok(keep)
}

/// From this many bytes, a body is not copied where it can be handed on
/// as it is (R17): a request's is the connection's buffer, and an
/// answer's is written after its head, not copied behind it.
const LARGE: usize = 4096;

/// The headers the server writes itself.
const OWN: &[&str] = &["content-length", "transfer-encoding", "connection", "date"];

/// The head of an answer: `None` when the status is not from 200 to 599
/// or a header could split it. With `length`, `content-length`; without,
/// `transfer-encoding: chunked`. With `connection: close` unless `keep`.
fn head_of(
    status: u16,
    headers: &[(String, String)],
    keep: bool,
    length: Option<usize>,
) -> Option<String> {
    let valid = (200..=599).contains(&status)
        && headers.iter().all(|(name, value)| {
            token(name) && value.bytes().all(|b| b != b'\r' && b != b'\n' && b != 0)
        });
    if !valid {
        return None;
    }
    let mut out = String::with_capacity(256);
    let mut put = |parts: &[&str]| parts.iter().for_each(|part| out.push_str(part));
    let digits = [
        b'0' + (status / 100) as u8,
        b'0' + (status / 10 % 10) as u8,
        b'0' + (status % 10) as u8,
    ];
    let code = std::str::from_utf8(&digits).expect("digits");
    put(&["HTTP/1.1 ", code, " ", reason(status), "\r\n"]);
    for (name, value) in headers {
        if !OWN.iter().any(|own| name.eq_ignore_ascii_case(own)) {
            put(&[name, ": ", value, "\r\n"]);
        }
    }
    crate::clock::with_http_date(crate::clock::hex_time_wall(), |date| {
        put(&["date: ", date, "\r\n"])
    });
    // RFC 9110 §8.6: no length on a 204 or 304, which have no body.
    if !bodiless(status) {
        match length {
            Some(n) => {
                put(&["content-length: ", &n.to_string(), "\r\n"]);
            }
            None => out.push_str("transfer-encoding: chunked\r\n"),
        }
    }
    if !keep {
        out.push_str("connection: close\r\n");
    }
    out.push_str("\r\n");
    Some(out)
}

/// Whether an answer of `status` has no body (RFC 9110 §8.6).
fn bodiless(status: u16) -> bool {
    matches!(status, 204 | 304)
}

/// The bytes of `answer`: without its body for `HEAD`, and with
/// `connection: close` unless `keep`; a plain 500 when its head is not
/// valid.
fn render(answer: &Response, head_only: bool, keep: bool) -> Vec<u8> {
    let (mut bytes, body) = rendered(answer, head_only, keep);
    bytes.extend_from_slice(body);
    bytes
}

/// [`render`], with a [`LARGE`] body given as it is, to be written after
/// the bytes.
fn rendered(answer: &Response, head_only: bool, keep: bool) -> (Vec<u8>, &[u8]) {
    let Some(head) = head_of(
        answer.status,
        &answer.headers,
        keep,
        Some(answer.body.len()),
    ) else {
        let plain = Response::text(500, "internal server error");
        return (render(&plain, head_only, keep), &[]);
    };
    let mut bytes = head.into_bytes();
    if head_only || bodiless(answer.status) {
        return (bytes, &[]);
    }
    if answer.body.len() >= LARGE {
        return (bytes, &answer.body);
    }
    bytes.extend_from_slice(&answer.body);
    (bytes, &[])
}

/// Whether `name` is a header name (RFC 9110 §5.6.2).
fn token(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        422 => "Unprocessable Content",
        426 => "Upgrade Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        // The reason phrase may be empty (RFC 9112 §4).
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: Vec<u8>) -> String {
        let text = String::from_utf8(bytes).unwrap();
        // The date changes.
        text.lines()
            .map(|l| {
                if l.starts_with("date: ") {
                    "date: <date>"
                } else {
                    l
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn answers() {
        let answer = Response {
            status: 201,
            headers: vec![
                ("content-type".into(), "application/json".into()),
                ("Content-Length".into(), "99".into()),
                ("x-id".into(), "7".into()),
            ],
            body: b"{}".to_vec(),
        };
        assert_eq!(
            text(render(&answer, false, true)),
            "HTTP/1.1 201 Created\ncontent-type: application/json\nx-id: 7\ndate: <date>\n\
             content-length: 2\n\n{}"
        );
        assert_eq!(
            text(render(&answer, true, false)),
            "HTTP/1.1 201 Created\ncontent-type: application/json\nx-id: 7\ndate: <date>\n\
             content-length: 2\nconnection: close\n"
        );
        let empty = Response {
            status: 204,
            headers: Vec::new(),
            body: b"x".to_vec(),
        };
        assert_eq!(
            text(render(&empty, false, true)),
            "HTTP/1.1 204 No Content\ndate: <date>\n"
        );
        for bad in [
            Response {
                status: 200,
                headers: vec![("x".into(), "a\r\nset-cookie: y".into())],
                body: Vec::new(),
            },
            Response {
                status: 200,
                headers: vec![("x y".into(), "a".into())],
                body: Vec::new(),
            },
            Response {
                status: 101,
                headers: Vec::new(),
                body: Vec::new(),
            },
        ] {
            assert!(
                text(render(&bad, false, true)).starts_with("HTTP/1.1 500 Internal Server Error\n")
            );
        }
    }
}
