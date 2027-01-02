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
#[allow(
    unsafe_code,
    reason = "lends the request's stream to its handler, past its lifetime"
)]
mod slot;
pub mod websocket;

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use mio::net::{TcpListener, TcpStream};
use mio::Interest;

use crate::reactor::{may_go_on, register, Registration, Wait};
use crate::scope::Cancel;
use crate::system::Patient;
use crate::task::charge_io;
use parse::{Chunked, Framing, Reject};
pub use slot::stream_slot;
use slot::with_stream;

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
    /// The task that read was cancelled. What it did not read is still
    /// there, for another task of the request.
    Cancelled,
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
    /// Whether the client can tell the end of a body made in parts from a
    /// connection that broke. Not in HTTP/1.0: there a page, which ends, is
    /// better sent whole (D490).
    fn framed(&self) -> bool {
        true
    }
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

/// An answer written as it is made: with chunked transfer, or to a client
/// of HTTP/1.0, which knows none, up to the end of the connection.
struct Chunks<'a> {
    conn: &'a mut Conn,
    /// The client speaks HTTP/1.0.
    old: bool,
    /// Whether the server is shutting down, which closes the connection
    /// after this answer, as of when its head is written.
    stopping: &'a AtomicBool,
    /// Whether the limit of connections does, as of then.
    idle: &'a crate::conns::Idle,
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
    /// What ends the body, which begins now.
    fn extent(&self) -> Extent {
        match self.length {
            Some(n) => Extent::Length(n),
            None if self.old => Extent::Connection,
            None => Extent::Chunks,
        }
    }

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
            let (conn, unread) = (&mut *self.conn, self.unread.is_some());
            let mut more = || !unread && conn.has_more();
            let stopping = self.stopping.load(Ordering::Acquire) && !more();
            self.keep = self.keep && !stopping && !self.idle.closes_unless(more);
            let extent = self.extent();
            self.keep &= extent != Extent::Connection || self.bodiless;
            match head_of(status, headers, Kept::new(self.keep, self.old), extent) {
                Some(head) => out.extend_from_slice(head.as_bytes()),
                None => {
                    // A head that could split the answer: a plain 500.
                    let plain = Response::text(500, "internal server error");
                    out = render(&plain, self.head_only, Kept::No);
                    self.length = Some(plain.body.len());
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
            } else if self.old {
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
            } else if !self.old {
                let deadline = Instant::now() + self.write_time;
                if self.conn.write_all(b"0\r\n\r\n", deadline).is_err() {
                    self.failed = true;
                }
            }
        }
        !self.failed
    }

    fn framed(&self) -> bool {
        !self.old
    }

    fn upgradable(&self) -> bool {
        !self.old && !self.started && !self.failed && !self.finished && !self.head_only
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
        // The WebSocket takes the stream over and registers it again: the
        // server stops having it reported now, and has none to close once
        // the request is done. One descriptor per connection, as the limit
        // of connections counts them (D120).
        let mut stream = self.conn.stream.take()?;
        let _ = crate::reactor::deregister_source(&mut stream);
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
        let failed = |chunks: &mut Self, stop: Stop| match stop {
            Stop::Cancelled => Err(BodyStop::Cancelled),
            Stop::TimedOut => fail(chunks, BodyStop::TimedOut),
            _ => fail(chunks, BodyStop::Closed),
        };
        match &mut unread.left {
            Left::Length(left) => {
                if *left == 0 {
                    self.unread = None;
                    return Ok(None);
                }
                if self.conn.buf.is_empty() {
                    if let Err(e) = self.conn.fill(deadline) {
                        return failed(self, e);
                    }
                }
                let n = (*left).min(self.conn.buf.len());
                *left -= n;
                let piece = take_front(&mut self.conn.buf, n);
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
                    return failed(self, e);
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
    /// Connections accepted whose tasks have not ended.
    open: AtomicUsize,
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
    match crate::system::listen_v6(port) {
        Ok(listener) => Ok(listener),
        Err(_) => {
            let every = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
            crate::system::make_socket(|| TcpListener::bind(every))
        }
    }
}

/// Listens on `port` on every address (D59.3); 0 picks a free port.
pub fn bind(port: u16) -> io::Result<Server> {
    // A client that goes away while its answer is written, as one reading
    // an event stream does, gives `EPIPE`; it must not end the server
    // (T213).
    crate::system::ignore_sigpipe();
    server_on(listen_any(port)?)
}

/// Listens on `port` on 127.0.0.1 alone, as `hex verify --play` does
/// (stdlib §7); 0 picks a free port.
pub fn bind_loopback(port: u16) -> io::Result<Server> {
    crate::system::ignore_sigpipe();
    let here = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    server_on(crate::system::make_socket(|| TcpListener::bind(here))?)
}

/// A server on `listener`, not serving yet.
fn server_on(listener: TcpListener) -> io::Result<Server> {
    let port = listener.local_addr()?.port();
    let state = Arc::new(State {
        port,
        // Inside the caller's scope: a server whose task is cancelled stops
        // with its connections (D431).
        accept: Cancel::inside(),
        idle: Cancel::inside(),
        work: Cancel::inside(),
        stopping: AtomicBool::new(false),
        busy: AtomicUsize::new(0),
        open: AtomicUsize::new(0),
        websockets: Arc::default(),
    });
    crate::io::serves();
    Ok(Server {
        listener,
        state,
        tls: None,
    })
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
        let tls = self.tls.take();
        let start = |stream: TcpStream, slot: crate::conns::Slot| {
            let (state, limits, handler) = (state.clone(), limits.clone(), handler.clone());
            let tls = tls.clone();
            let idle = crate::conns::idle(slot, state.idle.child());
            let open = Open::new(&state);
            let spawned = crate::sched::spawn(move || {
                let _open = open;
                connection(stream, tls, &state, &limits, &handler, idle);
            });
            if spawned.is_err() {
                // No memory for a task: the stream is dropped, and the
                // client sees the connection close.
            }
        };
        // Accepted, and without a place at the limit of connections.
        let mut waiting = None;
        // Why it does not listen any more, when that was not asked for.
        let mut gone = None;
        state.accept.run(|| loop {
            // Connections may come without a pause.
            if may_go_on(None) == Wait::Cancelled {
                break;
            }
            let accepted = crate::system::accept(&self.listener);
            charge_io(0);
            match accepted {
                Ok(stream) => {
                    let _ = stream.set_nodelay(true);
                    // At the limit of connections (D120, R10) another closes
                    // for this one, and newer ones wait in the kernel's
                    // backlog.
                    let Some(slot) = crate::conns::place() else {
                        // The server stops.
                        waiting = Some(stream);
                        break;
                    };
                    start(stream, slot);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let every = crate::system::look_again();
                    let until = Instant::now() + every.unwrap_or(Duration::from_secs(3600));
                    match registration.wait_readable_until(until) {
                        Wait::Ready => {}
                        Wait::Cancelled => break,
                        Wait::TimedOut => {
                            if let Err(e) = crate::system::still_listens(&self.listener) {
                                gone = Some(e);
                                break;
                            }
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => {}
                Err(e) if crate::system::listens_no_more(&e) => {
                    gone = Some(e);
                    break;
                }
                // Out of descriptors: an idle connection closes, or one
                // closes on its own, or a second passes (R10).
                Err(_) => {
                    if !crate::conns::descriptor(Duration::from_secs(1)) {
                        break;
                    }
                }
            }
        });
        // Also when no signal stopped it, but its task was cancelled, or the
        // system took its socket.
        self::Shutdown(state.clone()).shutdown();
        state.websockets.say_goodbye();
        let stopped = Instant::now();
        let grace = stopped + limits.grace_time;
        // The connections the kernel has taken already, which would be reset
        // with the listener: one whose request is here is answered. At the
        // limit of connections each waits for one that ends.
        for _ in 0..WAITING {
            let next = match waiting.take() {
                Some(stream) => Ok(stream),
                None => crate::system::accept(&self.listener),
            };
            match next {
                Ok(stream) => {
                    let _ = stream.set_nodelay(true);
                    let Some(slot) = crate::conns::place_until(grace) else {
                        break;
                    };
                    start(stream, slot);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => {}
                Err(_) => break,
            }
        }
        drop(registration);
        crate::system::close_listener(self.listener);
        loop {
            // A connection that was waiting has only been woken: it is busy
            // once its task has found a request that came before the stop,
            // and has ended when there was none. A client of HTTP/2 that
            // does not take its leave is not waited for.
            let waited = stopped.elapsed();
            let settling = state.open.load(Ordering::Acquire) > 0 && waited < SETTLES;
            let busy = settling || state.busy.load(Ordering::Acquire) > 0;
            if !busy || waited >= limits.grace_time {
                break;
            }
            crate::reactor::sleep(Duration::from_millis(10));
        }
        state.work.cancel();
        // What the grace time ended leaves nothing behind, as a file of a
        // form that it was reading: the program may end with the server.
        let cancelled = Instant::now();
        while state.open.load(Ordering::Acquire) > 0 && cancelled.elapsed() < SETTLES {
            crate::reactor::sleep(Duration::from_millis(5));
        }
        gone.map_or(Ok(()), Err)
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
    /// `None` once a WebSocket has taken it (T214).
    stream: Option<TcpStream>,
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
    /// Whether the handshake is done and all of it is written. In TLS 1.2 the
    /// server has the last word, which the client waits for.
    shaken: bool,
    /// Whether an answer was cut short of which only a reset says so.
    broken: bool,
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

/// Lets other tasks run once this one has done much without a wait, as a
/// client that sends without a pause makes it do ([`may_go_on`]); fails
/// where a wait until `deadline` would.
fn go_on(deadline: Instant) -> Result<(), Stop> {
    match may_go_on(Some(deadline)) {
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
        let (Some(stream), buf) = (&self.stream, &mut self.buf) else {
            return Err(Stop::Closed);
        };
        if let Some(tls) = self.tls.as_mut() {
            loop {
                go_on(deadline)?;
                let stream = Patient(stream, &self.registration);
                let step = with_read_buffer(|chunk| {
                    // Nothing else writes yet, so this waits for both ways.
                    // A write of the handshake that had to wait was nobody's,
                    // and the client waited for it until the connection's
                    // time was over (D488).
                    if !self.shaken {
                        let step = crate::tls::handshake(tls, stream);
                        self.shaken = matches!(step, crate::tls::Step::Ready(_));
                        return match self.shaken {
                            true => crate::tls::Step::Again,
                            false => step,
                        };
                    }
                    let step = crate::tls::read(tls, stream, chunk);
                    if let crate::tls::Step::Ready(n) = step {
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    step
                });
                crate::tls::charge_step(&step);
                match step {
                    crate::tls::Step::Again => {}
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
            go_on(deadline)?;
            let read = if std::mem::take(&mut self.drained) && !self.registration.closed() {
                Err(io::ErrorKind::WouldBlock.into())
            } else {
                with_read_buffer(|chunk| {
                    let mut stream = stream;
                    let read = stream.read(chunk);
                    if let Ok(n) = read {
                        buf.extend_from_slice(&chunk[..n]);
                        // Windows reports a socket by another mechanism,
                        // which promises nothing after a short read.
                        self.drained = n < chunk.len() && cfg!(not(windows));
                    }
                    read
                })
            };
            charge_io(*read.as_ref().unwrap_or(&0));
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
        let Some(stream) = &self.stream else {
            return Err(Stop::Closed);
        };
        let mut stream = Patient(stream, &self.registration);
        if let Some(tls) = self.tls.as_mut() {
            loop {
                go_on(deadline)?;
                let step = crate::tls::write(tls, stream, &mut bytes);
                crate::tls::charge_step(&step);
                match step {
                    crate::tls::Step::Again => {}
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
            go_on(deadline)?;
            let wrote = stream.write(bytes);
            charge_io(*wrote.as_ref().unwrap_or(&0));
            match wrote {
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
        let Some(stream) = &self.stream else {
            return Err(Stop::Closed);
        };
        let mut stream = Patient(stream, &self.registration);
        let mut sent = 0;
        while sent < head.len() {
            go_on(deadline)?;
            let parts = [io::IoSlice::new(&head[sent..]), io::IoSlice::new(body)];
            let wrote = stream.write_vectored(&parts);
            charge_io(*wrote.as_ref().unwrap_or(&0));
            match wrote {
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

    /// Reads what has come into `buf`, without waiting; gives whether there
    /// was something.
    fn fill_now(&mut self) -> bool {
        // Each try with a new budget, as a spent one ends a read that is not
        // to wait. Over TLS a try may spend it on the record alone, and then
        // the next one finds what was in it.
        for _ in 0..2 {
            if may_go_on(None) == Wait::Cancelled {
                return false;
            }
            match self.fill(Instant::now()) {
                Err(Stop::TimedOut) => {}
                read => return read.is_ok(),
            }
        }
        false
    }

    /// Whether something of a next request is here already.
    fn has_more(&mut self) -> bool {
        !self.buf.is_empty() || self.fill_now()
    }

    /// Closes after an answer the client may still be sending to: stops
    /// writing, then reads and drops what still comes, so the close does not
    /// reset the connection and lose the answer: until the client is quiet
    /// for a moment, or for five seconds; a `patient` one until it is quiet
    /// for five seconds, or for a minute, and has all of the answer. Once
    /// `work` is cancelled, only for a moment.
    fn close(mut self, work: &Cancel, patient: bool) {
        const MOMENT: Duration = Duration::from_millis(500);
        const LONG: Duration = Duration::from_secs(5);
        let Some(stream) = &self.stream else {
            return;
        };
        let deadline = Instant::now() + MOMENT;
        if let Some(tls) = self.tls.as_mut() {
            // TLS's own end first, so the client knows the answer is whole.
            while let Some(crate::tls::Step::Wait(readable)) =
                crate::tls::close(tls, Patient(stream, &self.registration))
            {
                if wait_tls(&self.registration, readable, deadline).is_err() {
                    break;
                }
            }
        }
        let _ = stream.shutdown(std::net::Shutdown::Write);
        work.run(|| match patient {
            true => self.drain_until_sent(LONG, Duration::from_secs(60)),
            false => _ = self.drain(MOMENT, LONG),
        });
        if work.is_cancelled() {
            self.drain(MOMENT, MOMENT);
        }
    }

    /// Breaks the connection, for a client that would take its end for that
    /// of an answer that was cut short. First it gets what it was sent: macOS
    /// at times forgets a reset that leaves while bytes are still on their
    /// way, and the client would wait for good (D492).
    fn break_off(mut self, work: &Cancel) {
        const MOMENT: Duration = Duration::from_millis(500);
        work.run(|| self.wait_until_sent(Duration::from_secs(5), Duration::MAX));
        if work.is_cancelled() {
            self.wait_until_sent(MOMENT, MOMENT);
        }
        if let Some(stream) = &self.stream {
            crate::system::reset_when_closed(stream);
        }
    }

    /// Waits until the client has all that it was sent, or took nothing for
    /// `quiet`, for `time` in all, and until this work is cancelled. One that
    /// is gone takes nothing, and the system then drops what it was sent; one
    /// that has only ended its own side reads on (D494).
    fn wait_until_sent(&mut self, quiet: Duration, time: Duration) {
        let mut open = true;
        let start = Instant::now();
        let (mut left, mut since) = (usize::MAX, start);
        let mut pause = Duration::from_micros(200);
        loop {
            let unsent = self.stream.as_ref().map_or(0, crate::system::unsent);
            if unsent < left {
                (left, since) = (unsent, Instant::now());
            }
            if unsent == 0 || since.elapsed() >= quiet || start.elapsed() >= time {
                return;
            }
            // The server may have stopped, and then waits for nobody who
            // takes the answer little by little (D497).
            if open {
                match self.drain_for(pause, pause) {
                    Stop::TimedOut => {}
                    Stop::Cancelled => return,
                    Stop::Closed | Stop::Failed => open = false,
                }
            } else if crate::reactor::sleep_unless_cancelled(pause, true) {
                return;
            }
            pause = (pause * 2).min(Duration::from_millis(50));
        }
    }

    /// Reads and drops what comes, until nothing did for `quiet`, or for
    /// `time`; gives whether the client is there still.
    fn drain(&mut self, quiet: Duration, time: Duration) -> bool {
        self.drain_for(quiet, time) == Stop::TimedOut
    }

    /// [`Conn::drain`], with what ended it.
    fn drain_for(&mut self, quiet: Duration, time: Duration) -> Stop {
        let end = Instant::now() + time;
        loop {
            self.buf.clear();
            let quiet = Instant::now() + quiet;
            if let Err(stop) = self.fill(quiet.min(end)) {
                return stop;
            }
        }
    }

    /// [`Conn::drain`], and on while the client takes what it was sent,
    /// however slowly: it may say nothing for long, as it gives back window
    /// only now and then. One that takes nothing for `time` is given up.
    fn drain_until_sent(&mut self, quiet: Duration, time: Duration) {
        let mut open = self.drain(quiet, time);
        let (mut left, mut since) = (usize::MAX, Instant::now());
        while open {
            let unsent = self.stream.as_ref().map_or(0, crate::system::unsent);
            if unsent == 0 || unsent >= left && since.elapsed() >= time {
                break;
            }
            if unsent < left {
                (left, since) = (unsent, Instant::now());
            }
            open = self.drain(quiet, quiet);
        }
    }
}

/// The most connections a server that stops still takes from the kernel's
/// queue: as many as may wait there, by the standard library's `listen`.
const WAITING: usize = 128;

/// How long a server that stops waits for connections without a request to
/// have ended.
const SETTLES: Duration = Duration::from_secs(1);

/// Counts a connection as open until its task has ended.
struct Open(Arc<State>);

impl Open {
    fn new(state: &Arc<State>) -> Self {
        state.open.fetch_add(1, Ordering::AcqRel);
        Open(state.clone())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::AcqRel);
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
        stream: Some(stream),
        registration,
        buf: Vec::new(),
        drained: false,
        tls,
        shaken: false,
        broken: false,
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
    // From one request to the next that has come: a server that stops would
    // otherwise find no one busy in between, and end its grace time.
    let mut busy = None;
    loop {
        if conn.buf.is_empty() {
            busy = None;
            let deadline = if first {
                first_deadline
            } else {
                Instant::now() + limits.idle_time
            };
            let read = idle.wait(|| conn.fill(deadline));
            // A shutdown closes a connection waiting here, silently, and the
            // limit of connections does too, unless a request came before the
            // wait ended: the client must not lose it.
            let asked = idle.asked();
            let closes = asked || state.idle.is_cancelled();
            if read.is_err() && !(closes && conn.fill_now()) {
                return;
            }
            if asked {
                idle.stay();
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
                ..
            } = conn;
            if let (Some(stream), Some(tls)) = (stream, tls) {
                let io = h2::Io::new(stream, Arc::new(registration), Some(*tls), buf);
                h2::serve(io, state, limits, handler, &idle);
            }
            return;
        }
        busy.get_or_insert_with(|| Busy::new(state));
        let head_deadline = is_first.then_some(first_deadline);
        let keep = work.run(|| request(&mut conn, state, limits, handler, head_deadline, &idle));
        match keep {
            Ok(true) => {}
            Ok(false) => {
                idle.lingers();
                return conn.close(&work, false);
            }
            Err(Some(reject)) => {
                let answer = Response::text(reject.0, reject.1);
                let bytes = render(&answer, false, Kept::No);
                let deadline = Instant::now() + limits.write_time;
                if work.run(|| conn.write_all(&bytes, deadline)).is_ok() {
                    idle.lingers();
                    conn.close(&work, false);
                }
                return;
            }
            Err(None) if conn.broken => {
                idle.lingers();
                return conn.break_off(&work);
            }
            Err(None) => return,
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
    idle: &crate::conns::Idle,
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
            take_front(&mut conn.buf, n)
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
    let old = head.minor == 0;
    let mut chunks = Chunks {
        conn: &mut *conn,
        old,
        stopping: &state.stopping,
        websockets: &state.websockets,
        upgraded: false,
        write_time: limits.write_time,
        head_only,
        idle,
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
        let whole = chunks.finished && !chunks.failed;
        let keep = chunks.keep && whole && drained;
        if !whole && chunks.extent() == Extent::Connection {
            // Where that is how every body ends, by breaking it (D490).
            conn.broken = true;
            return Err(None);
        }
        return Ok(keep);
    }
    // A shutdown that began while the handler ran closes the connection once
    // the requests that came with this one are answered, and so may the limit
    // of connections.
    let stopping = state.stopping.load(Ordering::Acquire) && !conn.has_more();
    let closes = stopping || idle.closes_unless(|| conn.has_more());
    let keep = head.keep_alive && drained && !closes;
    let (bytes, body) = rendered(&answer, head_only, Kept::new(keep, old));
    let deadline = Instant::now() + limits.write_time;
    conn.write_both(&bytes, body, deadline).map_err(|_| None)?;
    Ok(keep)
}

/// From this many bytes, a body is not copied where it can be handed on
/// as it is (R17): a request's is the connection's buffer, and an
/// answer's is written after its head, not copied behind it.
const LARGE: usize = 4096;

/// Takes the first `n` bytes out of what a connection has read. Many are
/// given in the buffer that holds them (R17), and the connection goes on
/// with one for the rest, which is at most one read long. Emptied, the
/// buffer would keep its room, and the connection as much memory as its
/// largest body took, for as long as it lives (D486).
fn take_front(buf: &mut Vec<u8>, n: usize) -> Vec<u8> {
    if n < LARGE {
        return buf.drain(..n).collect();
    }
    let rest = buf.split_off(n);
    std::mem::replace(buf, rest)
}

/// The headers the server writes itself.
const OWN: &[&str] = &["content-length", "transfer-encoding", "connection", "date"];

/// What tells the client where the body of an answer ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Extent {
    Length(usize),
    Chunks,
    /// The end of the connection, in HTTP/1.0.
    Connection,
}

/// Whether the connection stays open after an answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    Yes,
    /// For HTTP/1.0, where a client that asked for it waits for the end of
    /// the connection unless the answer says so too (RFC 9112 §9.3, D490).
    Said,
    No,
}

impl Kept {
    fn new(keep: bool, old: bool) -> Kept {
        match (keep, old) {
            (true, false) => Kept::Yes,
            (true, true) => Kept::Said,
            (false, _) => Kept::No,
        }
    }
}

/// The head of an answer: `None` when the status is not from 200 to 599
/// or a header could split it.
fn head_of(
    status: u16,
    headers: &[(String, String)],
    kept: Kept,
    extent: Extent,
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
        match extent {
            Extent::Length(n) => {
                put(&["content-length: ", &n.to_string(), "\r\n"]);
            }
            Extent::Chunks => out.push_str("transfer-encoding: chunked\r\n"),
            Extent::Connection => {}
        }
    }
    match kept {
        Kept::Yes => {}
        Kept::Said => out.push_str("connection: keep-alive\r\n"),
        Kept::No => out.push_str("connection: close\r\n"),
    }
    out.push_str("\r\n");
    Some(out)
}

/// Whether an answer of `status` has no body (RFC 9110 §8.6).
fn bodiless(status: u16) -> bool {
    matches!(status, 204 | 304)
}

/// The bytes of `answer`: without its body for `HEAD`; a plain 500 when its
/// head is not valid.
fn render(answer: &Response, head_only: bool, kept: Kept) -> Vec<u8> {
    let (mut bytes, body) = rendered(answer, head_only, kept);
    bytes.extend_from_slice(body);
    bytes
}

/// [`render`], with a [`LARGE`] body given as it is, to be written after
/// the bytes.
fn rendered(answer: &Response, head_only: bool, kept: Kept) -> (Vec<u8>, &[u8]) {
    let Some(head) = head_of(
        answer.status,
        &answer.headers,
        kept,
        Extent::Length(answer.body.len()),
    ) else {
        let plain = Response::text(500, "internal server error");
        return (render(&plain, head_only, kept), &[]);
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
    fn a_large_body_leaves_no_room_behind() {
        let mut buf = vec![b'x'; 1_000_000];
        buf.extend_from_slice(b"GET / HTTP/1.1");
        let at = buf.as_ptr();
        let body = take_front(&mut buf, 1_000_000);
        // Not a copy.
        assert_eq!((body.len(), body.as_ptr()), (1_000_000, at));
        assert_eq!(buf, b"GET / HTTP/1.1");
        assert!(buf.capacity() < 100, "{}", buf.capacity());
        assert_eq!(take_front(&mut buf, 4), b"GET ");
        assert_eq!(buf, b"/ HTTP/1.1");
    }

    #[test]
    fn a_server_that_stops_answers_what_has_come() {
        // With one worker, held while the requests arrive, the server's task
        // is the first to run once it stops: no connection has seen its
        // request by then, and one has not been accepted.
        use std::io::{Read, Write};
        let _lock = crate::object::test_lock();
        let answers = Arc::new(Mutex::new(Vec::new()));
        let seen = answers.clone();
        crate::sched::run(1, move || {
            let server = bind(0).unwrap();
            let port = server.port();
            let stop = server.shutdown_handle();
            crate::sched::spawn(move || {
                let request = b"GET / HTTP/1.1\r\nhost: x\r\n\r\n";
                let connect = || std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                let mut kept = connect();
                kept.write_all(request).unwrap();
                let first = connect();
                // Both are waited for after this.
                crate::reactor::sleep(Duration::from_millis(200));
                let mut clients = vec![kept, first, connect()];
                // The new one wakes the server's task, before the others wake.
                std::thread::sleep(Duration::from_millis(100));
                let sent = clients.iter_mut().map(|c| c.write_all(request));
                sent.collect::<io::Result<()>>().unwrap();
                std::thread::sleep(Duration::from_millis(100));
                stop.shutdown();
                // Read elsewhere, as the server runs on this thread.
                std::thread::spawn(move || {
                    for mut client in clients {
                        let mut all = Vec::new();
                        let _ = client.set_read_timeout(Some(Duration::from_secs(10)));
                        let _ = client.read_to_end(&mut all);
                        let all = String::from_utf8(all).unwrap();
                        let count = all.matches("HTTP/1.1 200").count();
                        seen.lock().unwrap().push(count);
                    }
                });
            })
            .unwrap();
            let handled = Arc::new(AtomicUsize::new(0));
            let count = handled.clone();
            let handler: Handler = Arc::new(move |_| {
                count.fetch_add(1, Ordering::AcqRel);
                Response {
                    status: 200,
                    headers: Vec::new(),
                    body: b"hi".to_vec(),
                }
            });
            server.serve(Limits::default(), handler).unwrap();
            // The program may end now.
            assert_eq!(handled.load(Ordering::Acquire), 4);
        })
        .unwrap();
        let started = Instant::now();
        while answers.lock().unwrap().len() < 3 && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(5));
        }
        // The first was asked twice.
        assert_eq!(*answers.lock().unwrap(), [2, 1, 1]);
    }

    /// Over TLS the record is read first, and then what is in it. A budget
    /// spent by the first ended the read, and a server that stopped lost the
    /// request.
    #[test]
    fn what_has_come_over_tls_is_read_whatever_is_left_of_the_budget() {
        use crate::tls::{client_config, handshake, server_config, Step};
        const CA: &str = include_str!("../../../hex-cli/tests/tls/ca.pem");
        const CERT: &str = include_str!("../../../hex-cli/tests/tls/server.pem");
        const KEY: &str = include_str!("../../../hex-cli/tests/tls/server-key.pem");
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let to = listener.local_addr().unwrap();
            let mut client = std::net::TcpStream::connect(to).unwrap();
            let (taken, _) = listener.accept().unwrap();
            for stream in [&client, &taken] {
                stream.set_nonblocking(true).unwrap();
            }
            client.set_nodelay(true).unwrap();
            let mut stream = TcpStream::from_std(taken);
            let registration =
                register(&mut stream, Interest::READABLE | Interest::WRITABLE).unwrap();
            let config = Arc::new(server_config(KEY, CERT, "").unwrap());
            let served = rustls::ServerConnection::new(config).unwrap();
            let config = Arc::new(client_config(CA, Vec::new(), true).unwrap());
            let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
            let asks = rustls::ClientConnection::new(config, name).unwrap();
            let (mut served, mut asks) = (served.into(), rustls::Connection::Client(asks));
            loop {
                let one = handshake(&mut asks, &client);
                let other = handshake(&mut served, &stream);
                if let (Step::Ready(_), Step::Ready(_)) = (one, other) {
                    break;
                }
            }
            let mut conn = Conn {
                stream: Some(stream),
                registration,
                buf: Vec::new(),
                tls: Some(Box::new(served)),
                shaken: true,
                broken: false,
                drained: false,
            };
            for left in [0, 200, 400, 700, 1000, 5000] {
                asks.writer().write_all(b"GET").unwrap();
                asks.write_tls(&mut client).unwrap();
                std::thread::sleep(Duration::from_millis(5));
                crate::task::leave_budget(left);
                assert!(conn.fill_now(), "with {left} left");
                assert_eq!(conn.buf, b"GET");
                conn.buf.clear();
                assert!(!conn.fill_now());
            }
        })
        .unwrap();
    }

    /// The server's part of the handshake is written again once the system has
    /// network memory: the first of it, for which nobody waited (attack round
    /// 32, D488), and the last, which in TLS 1.2 comes after all the client
    /// says (round 33, D489). The connection was closed after ten seconds.
    #[test]
    #[cfg(target_vendor = "apple")]
    fn a_handshake_goes_on_once_there_is_network_memory() {
        use crate::tls::{client_config, server_config};
        use rustls::version::{TLS12, TLS13};
        const CA: &str = include_str!("../../../hex-cli/tests/tls/ca.pem");
        const CERT: &str = include_str!("../../../hex-cli/tests/tls/server.pem");
        const KEY: &str = include_str!("../../../hex-cli/tests/tls/server-key.pem");
        let _lock = crate::object::test_lock();
        let (say, hear) = std::sync::mpsc::channel();
        let ask = |port: u16, version, last: bool| -> io::Result<String> {
            let checks = client_config(CA, Vec::new(), true).unwrap();
            let config =
                rustls::ClientConfig::builder_with_provider(checks.crypto_provider().clone())
                    .with_protocol_versions(&[version])
                    .unwrap()
                    .with_root_certificates(crate::tls::roots_of(CA).unwrap())
                    .with_no_client_auth();
            let mut socket = std::net::TcpStream::connect(("127.0.0.1", port))?;
            socket.set_read_timeout(Some(Duration::from_secs(5)))?;
            let here = socket.local_addr()?.port();
            let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
            let mut client = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
            while last && client.wants_write() {
                client.write_tls(&mut socket)?;
            }
            // All the server says first has come once there is an answer.
            while last && !client.wants_write() {
                client.read_tls(&mut socket)?;
                client.process_new_packets().unwrap();
            }
            let short = crate::system::no_memory::to(here);
            let given = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                drop(short);
            });
            let mut stream = rustls::StreamOwned::new(client, socket);
            stream.write_all(b"GET / HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n")?;
            let mut answer = String::new();
            stream.read_to_string(&mut answer)?;
            given.join().unwrap();
            Ok(answer)
        };
        crate::sched::run(1, move || {
            let server = bind(0).unwrap();
            let server = server.with_tls(&server_config(KEY, CERT, "").unwrap());
            let (port, stop) = (server.port(), server.shutdown_handle());
            std::thread::spawn(move || {
                for (version, last) in [(&TLS13, false), (&TLS12, false), (&TLS12, true)] {
                    let answer = ask(port, version, last).map_err(|e| e.to_string());
                    say.send((version.version, last, answer)).unwrap();
                }
                stop.shutdown();
            });
            let handler: Handler = Arc::new(|_| Response {
                status: 200,
                headers: Vec::new(),
                body: b"hi".to_vec(),
            });
            server.serve(Limits::default(), handler).unwrap();
        })
        .unwrap();
        let answers = hear.iter().collect::<Vec<_>>();
        assert_eq!(answers.len(), 3);
        for (version, last, answer) in answers {
            let good = answer.as_ref().is_ok_and(|a| a.starts_with("HTTP/1.1 200"));
            assert!(good, "{version:?}, the last: {last}: {answer:?}");
        }
    }

    #[test]
    #[cfg(unix)]
    fn a_connection_waits_for_a_client_that_still_reads() {
        // It closed after five seconds without a word of the client, which a
        // slow one needs to give back window: the rest of the answer was
        // lost. Here the client reads some now and then, or nothing.
        use std::io::{Read, Write};
        let _lock = crate::object::test_lock();
        const QUIET: Duration = Duration::from_millis(20);
        crate::sched::run(1, || {
            for reads in [true, false] {
                // The system may send the last of it seconds after the client
                // has made room, as it tells that only now and then.
                let given_up = Duration::from_millis(if reads { 20_000 } else { 600 });
                let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                let mut client =
                    std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
                let (taken, _) = listener.accept().unwrap();
                taken.set_nonblocking(true).unwrap();
                let mut stream = TcpStream::from_std(taken);
                let registration =
                    register(&mut stream, Interest::READABLE | Interest::WRITABLE).unwrap();
                // Until the other side has no more room either.
                let (mut sent, mut before) = (0, 1);
                while sent != before || crate::system::unsent(&stream) == 0 {
                    before = sent;
                    while let Ok(n) = stream.write(&[b'x'; 65536]) {
                        sent += n;
                    }
                    std::thread::sleep(QUIET);
                }
                let mut conn = Conn {
                    stream: Some(stream),
                    registration,
                    buf: Vec::new(),
                    tls: None,
                    shaken: true,
                    broken: false,
                    drained: false,
                };
                let reader = std::thread::spawn(move || {
                    let mut got = 0;
                    let mut part = vec![0; sent / 8 + 1];
                    while reads && got < sent {
                        std::thread::sleep(QUIET * 8);
                        got += client.read(&mut part).unwrap();
                    }
                    (got, client)
                });
                let from = Instant::now();
                conn.drain_until_sent(QUIET, given_up);
                let left = crate::system::unsent(conn.stream.as_ref().unwrap());
                if reads {
                    assert_eq!(left, 0, "of {sent}");
                } else {
                    assert!(
                        left > 0 && from.elapsed() >= given_up,
                        "{left} of {sent}, {:?}",
                        from.elapsed()
                    );
                }
                let (got, _client) = reader.join().unwrap();
                assert_eq!(got, if reads { sent } else { 0 });
            }
        })
        .unwrap();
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
            text(render(&answer, false, Kept::Yes)),
            "HTTP/1.1 201 Created\ncontent-type: application/json\nx-id: 7\ndate: <date>\n\
             content-length: 2\n\n{}"
        );
        assert_eq!(
            text(render(&answer, true, Kept::No)),
            "HTTP/1.1 201 Created\ncontent-type: application/json\nx-id: 7\ndate: <date>\n\
             content-length: 2\nconnection: close\n"
        );
        let empty = Response {
            status: 204,
            headers: Vec::new(),
            body: b"x".to_vec(),
        };
        assert_eq!(
            text(render(&empty, false, Kept::Yes)),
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
            assert!(text(render(&bad, false, Kept::Yes))
                .starts_with("HTTP/1.1 500 Internal Server Error\n"));
        }
    }
}
