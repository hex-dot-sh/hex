//! The client of `Http.fetch` (T124, D44, D95, D100): one request and its
//! answer at a time, over HTTP/1.1 and HTTPS, written in the blocking
//! style on green threads like the server.
//!
//! The stdlib (`lib/hex/Http.hex`) parses the URL, follows redirects and
//! builds the `Http.Response.t`; [`hex_http_fetch`] sends one request to a
//! host and reads the whole answer. It records how it went as `Net` does
//! ([`crate::net::hex_net_status`]), with the TLS statuses of `Tls` and
//! these:
//! - [`TIMEOUT`]: the deadline of `~timeout` passed;
//! - [`INVALID_RESPONSE`]: the server's answer is not HTTP;
//! - [`UNMOCKED`]: under `Http.withMock`, a URL with no mock.
//!
//! Connections are kept per scheme, host and port once an answer is read
//! to its end (Node's keep-alive agent): at most [`MAX_IDLE`] of them, for
//! [`Patience::idle`] each, unless the request says `connection: close`, and
//! no more than [`most_kept`] in all. [`sweep`] closes those no request
//! asked for in that time, also when the program fetches no more. A
//! kept connection the server closed meanwhile is noticed before it is
//! used; one that fails before any byte of the answer is replaced once,
//! for a method that may be sent twice.
//!
//! HTTPS offers ALPN `h2` and `http/1.1` (T127, D84). A host that chose
//! `h2` gets one HTTP/2 connection ([`super::h2::Client`]) for all its
//! requests, also those made at the same time: while it is being opened,
//! the others wait for it.
//!
//! Under `Http.withMock` (stdlib §7), the mock of the running scope answers
//! instead, and keeps a log of the requests.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;

use super::parse::Chunked;
use super::Limits;
use crate::blocking::with_room;
use crate::net::{
    connect_one, record, resolve_until, set_last, shown, wait_for, Socket, CANCELLED, OTHER, RESET,
};
use crate::reactor::{may_go_on, Wait};
use crate::system::Patient;
use crate::task::charge_io;
use crate::tls::Step;
use crate::value::{
    abi, blob, holding, or_failed, text, texts, Any, Array, Blob, Borrowed, Call, Func, Holding,
    Items, Own, Text,
};

/// The deadline of `~timeout` passed.
pub(crate) const TIMEOUT: i64 = 16;
/// The answer is not HTTP.
pub(crate) const INVALID_RESPONSE: i64 = 17;
/// `Http.withMock` has no answer for the URL.
pub(crate) const UNMOCKED: i64 = 18;
/// A method or header that cannot be sent, which JS refuses with a
/// `TypeError`: the stdlib panics.
pub(crate) const INVALID_REQUEST: i64 = 19;

/// Node's message for a fetch its `AbortSignal.timeout` stopped.
const TIMEOUT_MESSAGE: &str = "The operation was aborted due to timeout";

/// How long an answer may take, and how large it may be, with or without
/// `~timeout`, which may only make it sooner (D121, R11), as undici's
/// `headersTimeout` and `bodyTimeout`: the head within 300 s of the
/// request, the body with no pause longer than 300 s, at most 64 MB, and
/// at most 32 informational answers (1xx) before the real one. Tests make
/// them shorter with `HEX_FETCH_HEAD_MS`, `HEX_FETCH_GAP_MS`,
/// `HEX_FETCH_IDLE_MS` and `HEX_FETCH_MAX_BODY`.
pub(crate) struct Patience {
    /// To connect, handshake included, and for the head after the request
    /// was sent.
    pub head: Duration,
    /// For the next part of the request to go, or of the body to come.
    pub gap: Duration,
    /// How long a kept connection waits for a request, as Node's agent.
    pub idle: Duration,
    pub body: usize,
    pub informational: usize,
}

pub(crate) fn patience() -> &'static Patience {
    static PATIENCE: OnceLock<Patience> = OnceLock::new();
    PATIENCE.get_or_init(|| {
        let number = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
        Patience {
            head: Duration::from_millis(number("HEX_FETCH_HEAD_MS").unwrap_or(300_000)),
            gap: Duration::from_millis(number("HEX_FETCH_GAP_MS").unwrap_or(300_000)),
            idle: Duration::from_millis(number("HEX_FETCH_IDLE_MS").unwrap_or(4_000)),
            body: number("HEX_FETCH_MAX_BODY").map_or(64 << 20, |n| n as usize),
            informational: 32,
        }
    })
}

/// The earlier of `deadline` and `after` from now.
pub(crate) fn sooner(deadline: Option<Instant>, after: Duration) -> Option<Instant> {
    let limit = Instant::now() + after;
    Some(deadline.map_or(limit, |d| d.min(limit)))
}

/// Records an answer whose body is larger than [`Patience::body`].
pub(crate) fn too_large() {
    let limit = patience().body;
    let size = if limit >= 1 << 20 && limit.is_multiple_of(1 << 20) {
        format!("{} MB", limit >> 20)
    } else {
        format!("{limit} bytes")
    };
    set_last(
        INVALID_RESPONSE,
        format!("the answer's body is larger than {size}"),
    );
}

/// Records an answer with more than `most` informational ones before it.
pub(crate) fn too_many_informational(most: usize) {
    set_last(
        INVALID_RESPONSE,
        format!("the server sent more than {most} informational answers"),
    );
}

/// How many connections are kept per scheme, host and port, as Node's agent
/// (`maxFreeSockets`): fewer than a server has requests at the same time,
/// and it keeps opening and closing them.
pub(crate) const MAX_IDLE: usize = 256;
/// How long a request waits for another task's first connection to the same
/// host, which tells whether it speaks HTTP/2, before it opens its own.
const SLOW_OPEN: Duration = Duration::from_secs(1);

/// How many connections are kept in all: an eighth of what the program may
/// have open, so that its files and servers find descriptors left.
fn most_kept() -> usize {
    (crate::conns::limit() / 8).clamp(16, 1024)
}
/// The longest head an answer may have.
const MAX_HEAD: usize = 64 * 1024;

/// The answer to one request.
pub struct Answer {
    pub(crate) status: u16,
    pub(crate) reason: String,
    /// Names lowercased, in order.
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

/// One request, as the stdlib gives it.
pub(crate) struct Ask<'a> {
    pub(crate) secure: bool,
    pub(crate) host: &'a str,
    pub(crate) port: u16,
    pub(crate) method: &'a str,
    /// The path and query.
    pub(crate) target: &'a str,
    /// With `host` first; names as given.
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: &'a [u8],
    pub(crate) deadline: Option<Instant>,
}

/// A connection to a server, plain or TLS.
struct Transport {
    socket: Socket,
    tls: Option<rustls::Connection>,
    /// Bytes read and not used yet.
    buf: Vec<u8>,
    peer: String,
}

/// Records how a wait that did not end `Ready` ended.
fn waited(wait: Wait) {
    match wait {
        Wait::Cancelled => set_last(CANCELLED, String::new()),
        _ => timed_out(),
    }
}

/// Records that the deadline of `~timeout` passed.
pub(super) fn timed_out() {
    set_last(TIMEOUT, TIMEOUT_MESSAGE.to_string());
}

/// Lets other tasks run once this one has done much without a wait, as a
/// server that sends without a pause makes it do ([`may_go_on`]); fails
/// where a wait until `deadline` would.
fn go_on(deadline: Option<Instant>) -> Result<(), ()> {
    match may_go_on(deadline) {
        Wait::Ready => Ok(()),
        wait => {
            waited(wait);
            Err(())
        }
    }
}

/// Waits for `socket` as a step asks, until `deadline`.
fn wait_on(socket: &Socket, readable: bool, deadline: Option<Instant>) -> Result<(), ()> {
    let registration = socket.registration.as_ref().ok_or(())?;
    match wait_for(registration, readable, deadline) {
        Wait::Ready => Ok(()),
        wait => {
            waited(wait);
            Err(())
        }
    }
}

fn tls_failed(peer: &str, call: &str, problem: &crate::tls::Problem) {
    let (status, message) = crate::tls::failure(call, problem, peer);
    set_last(status, message);
}

impl Transport {
    fn wait(&self, readable: bool, deadline: Option<Instant>) -> Result<(), ()> {
        wait_on(&self.socket, readable, deadline)
    }

    fn tls_failed(&self, call: &str, problem: &crate::tls::Problem) {
        tls_failed(&self.peer, call, problem);
    }

    /// Reads what the socket has into `buf`: how many bytes, 0 at the end of
    /// the stream, or `None` when there is nothing now.
    fn read_some(&mut self, deadline: Option<Instant>) -> Result<Option<usize>, ()> {
        let (Some(mut stream), Some(registration)) =
            (self.socket.stream.as_ref(), &self.socket.registration)
        else {
            set_last(OTHER, "read EBADF".to_string());
            return Err(());
        };
        loop {
            go_on(deadline)?;
            let buf = &mut self.buf;
            if let Some(tls) = self.tls.as_mut() {
                let step = super::with_read_buffer(|chunk| {
                    let step = crate::tls::read(tls, Patient(stream, registration), chunk);
                    if let Step::Ready(n) = step {
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    step
                });
                crate::tls::charge_step(&step);
                match step {
                    Step::Again => continue,
                    Step::Ready(n) => return Ok(Some(n)),
                    Step::End => return Ok(Some(0)),
                    Step::Wait(_) => return Ok(None),
                    Step::Failed(problem) => {
                        self.tls_failed("read", &problem);
                        return Err(());
                    }
                }
            }
            let read = super::with_read_buffer(|chunk| {
                let read = stream.read(chunk);
                if let Ok(n) = read {
                    buf.extend_from_slice(&chunk[..n]);
                }
                read
            });
            charge_io(*read.as_ref().unwrap_or(&0));
            match read {
                Ok(n) => return Ok(Some(n)),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    record("read", &e, &self.peer);
                    return Err(());
                }
            }
        }
    }

    /// Writes what the socket takes now of `rest`, off its front.
    fn write_some(&mut self, rest: &mut &[u8]) -> Wrote {
        let (Some(stream), Some(registration)) = (&self.socket.stream, &self.socket.registration)
        else {
            set_last(OTHER, "write EBADF".to_string());
            return Wrote::Failed;
        };
        let mut stream = Patient(stream, registration);
        if let Some(tls) = &mut self.tls {
            let step = crate::tls::write(tls, stream, rest);
            crate::tls::charge_step(&step);
            return match step {
                Step::Again => Wrote::Some,
                Step::Ready(_) => Wrote::All,
                Step::Wait(_) => Wrote::Blocked,
                Step::End => {
                    set_last(RESET, "other side closed".to_string());
                    Wrote::Failed
                }
                Step::Failed(problem) => {
                    self.tls_failed("write", &problem);
                    Wrote::Failed
                }
            };
        }
        if rest.is_empty() {
            return Wrote::All;
        }
        let wrote = stream.write(rest);
        charge_io(*wrote.as_ref().unwrap_or(&0));
        match wrote {
            Ok(0) => {
                set_last(RESET, "other side closed".to_string());
                Wrote::Failed
            }
            Ok(n) => {
                *rest = &rest[n..];
                match rest.is_empty() {
                    true => Wrote::All,
                    false => Wrote::Some,
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Wrote::Blocked,
            Err(e) if e.kind() == ErrorKind::Interrupted => Wrote::Some,
            Err(e) => {
                record("write", &e, &self.peer);
                Wrote::Failed
            }
        }
    }

    /// Whether a kept connection is still open and quiet: the server sent
    /// nothing, not even the end of the stream.
    fn quiet(&mut self) -> bool {
        // What came with the last answer and was not read, which `rustls`
        // holds: it would be read as the answer to the next request.
        if let Some(tls) = self.tls.as_mut() {
            let Ok(state) = tls.process_new_packets() else {
                return false;
            };
            if state.plaintext_bytes_to_read() > 0 || state.peer_has_closed() {
                return false;
            }
        }
        let Some(stream) = self.socket.stream.as_ref() else {
            return false;
        };
        let mut probe = [0u8; 1];
        matches!(stream.peek(&mut probe), Err(e) if e.kind() == ErrorKind::WouldBlock)
    }
}

/// The settings of every HTTPS connection: the system's authorities (and
/// `SSL_CERT_FILE`), with ALPN `h2`, then `http/1.1`.
fn client_config() -> Result<Arc<rustls::ClientConfig>, ()> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(config.clone());
    }
    let alpn = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    match crate::tls::client_config("", alpn, true) {
        Ok(config) if crate::tls::knows_roots() => {
            Ok(CONFIG.get_or_init(|| Arc::new(config)).clone())
        }
        Ok(config) => Ok(Arc::new(config)),
        Err(message) => {
            set_last(crate::tls::INVALID, message);
            Err(())
        }
    }
}

/// A new connection for `ask`, after its TLS handshake, by `deadline`.
fn open(ask: &Ask<'_>, deadline: Option<Instant>) -> Result<Transport, ()> {
    crate::system::ignore_sigpipe();
    let addrs = resolve_until(ask.host, ask.port, deadline).map_err(|wait| {
        if let Some(wait) = wait {
            waited(wait);
        }
    })?;
    let mut socket = None;
    for (i, addr) in addrs.iter().enumerate() {
        match connect_one(*addr, deadline) {
            Ok(s) => {
                socket = Some((s, *addr));
                break;
            }
            Err(Some(wait)) => {
                waited(wait);
                return Err(());
            }
            Err(None) if i + 1 == addrs.len() => return Err(()),
            Err(None) => {}
        }
    }
    let (socket, addr): (Socket, SocketAddr) = socket.ok_or(())?;
    if let Some(stream) = &socket.stream {
        let _ = stream.set_nodelay(true);
    }
    let mut transport = Transport {
        socket,
        tls: None,
        buf: Vec::new(),
        peer: shown(&addr),
    };
    if !ask.secure {
        return Ok(transport);
    }
    let config = client_config()?;
    let Ok(name) = ServerName::try_from(ask.host.to_string()) else {
        set_last(
            crate::tls::INVALID,
            format!("\"{}\" is not a host name or address", ask.host),
        );
        return Err(());
    };
    // Checking the server's certificates takes more stack than a task may
    // have left (D429).
    let conn = match with_room(|| rustls::ClientConnection::new(config, name)) {
        Ok(conn) => conn,
        Err(e) => {
            set_last(crate::tls::HANDSHAKE, e.to_string());
            return Err(());
        }
    };
    let mut conn = rustls::Connection::Client(conn);
    let stream = transport.socket.stream.as_ref().ok_or(())?;
    let registration = transport.socket.registration.as_ref().ok_or(())?;
    loop {
        go_on(deadline)?;
        let step = with_room(|| crate::tls::handshake(&mut conn, Patient(stream, registration)));
        crate::tls::charge_step(&step);
        match step {
            Step::Again => {}
            Step::Ready(_) => break,
            Step::Wait(readable) => transport.wait(readable, deadline)?,
            Step::End => {
                transport.tls_failed("connect", &crate::tls::Problem::Closed);
                return Err(());
            }
            Step::Failed(problem) => {
                transport.tls_failed("connect", &problem);
                return Err(());
            }
        }
    }
    transport.tls = Some(conn);
    Ok(transport)
}

type Key = (bool, String, u16);

/// Kept connections by scheme, host and port, newest last, with when each
/// was kept.
#[derive(Default)]
struct Kept {
    by_host: HashMap<Key, Vec<(Transport, Instant)>>,
    count: usize,
}

impl Kept {
    fn take(&mut self, key: &Key) -> Option<(Transport, Instant)> {
        let list = self.by_host.get_mut(key)?;
        let last = list.pop();
        if list.is_empty() {
            self.by_host.remove(key);
        }
        self.count -= usize::from(last.is_some());
        last
    }

    /// Takes out the oldest connection, to any host.
    fn oldest(&mut self) -> Option<Transport> {
        let first = |list: &Vec<(Transport, Instant)>| list.first().map(|(_, since)| *since);
        let (key, _) = (self.by_host.iter())
            .filter_map(|(key, list)| Some((key, first(list)?)))
            .min_by_key(|(_, since)| *since)?;
        let key = key.clone();
        self.first(&key)
    }

    /// Takes out the oldest connection to `key`.
    fn first(&mut self, key: &Key) -> Option<Transport> {
        let list = self.by_host.get_mut(key)?;
        let (transport, _) = list.remove(0);
        if list.is_empty() {
            self.by_host.remove(key);
        }
        self.count -= 1;
        Some(transport)
    }

    /// Takes out those kept for `time` or longer.
    fn older(&mut self, time: Duration) -> Vec<Transport> {
        let mut old = Vec::new();
        self.by_host.retain(|_, list| {
            let n = list.partition_point(|(_, since)| since.elapsed() >= time);
            old.extend(list.drain(..n).map(|(transport, _)| transport));
            !list.is_empty()
        });
        self.count -= old.len();
        old
    }
}

static IDLE: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

fn idle() -> MutexGuard<'static, Kept> {
    IDLE.lock().unwrap_or_else(|e| e.into_inner())
}

fn kept(key: &Key) -> Option<Transport> {
    loop {
        let (mut transport, since) = idle().take(key)?;
        if since.elapsed() < patience().idle && transport.quiet() {
            return Some(transport);
        }
    }
}

fn keep(key: Key, transport: Transport) {
    let mut idle = idle();
    let known = idle.by_host.get(&key).map_or(0, Vec::len);
    let extra = if known >= MAX_IDLE {
        idle.first(&key)
    } else if idle.count >= most_kept() {
        idle.oldest()
    } else {
        None
    };
    let list = idle.by_host.entry(key).or_default();
    list.push((transport, Instant::now()));
    idle.count += 1;
    drop(idle);
    drop(extra);
    sweep_later();
}

/// Whether [`sweep`] is going to run.
static SWEEPING: AtomicBool = AtomicBool::new(false);

/// Has [`sweep`] run in a while, on the reactor's thread.
fn sweep_later() {
    if !SWEEPING.swap(true, Ordering::AcqRel) {
        let soon = (patience().idle / 2).min(Duration::from_millis(500));
        crate::reactor::after(soon, sweep);
    }
}

/// Closes the connections no request asked for in [`Patience::idle`], to
/// any host: each holds a descriptor, which the program may need for
/// something else. Those of HTTP/2 hear meanwhile what the server says to
/// them. Runs again as long as something is left.
fn sweep() {
    SWEEPING.store(false, Ordering::Release);
    let time = patience().idle;
    let mut clients: Vec<_> = (hosts().values())
        .filter_map(|speaks| match speaks {
            Speaks::Http2(client) => Some(client.clone()),
            _ => None,
        })
        .collect();
    clients.iter().for_each(|client| client.look_while_idle());
    let mut idle = idle();
    let old = idle.older(time);
    let mut hosts = hosts();
    hosts.retain(|key, speaks| match speaks {
        Speaks::Opening => true,
        Speaks::Http1 => idle.by_host.contains_key(key),
        Speaks::Http2(client) => {
            let stays = !client.is_dead();
            if !stays {
                clients.push(client.clone());
            }
            stays
        }
    });
    let left = idle.count > 0 || !hosts.is_empty();
    drop((hosts, idle));
    // Closed once the locks are free.
    drop((old, clients));
    if left {
        sweep_later();
    }
}

/// Whether a request may be sent again after a kept connection failed
/// (RFC 9110 §9.2.2).
pub(super) fn idempotent(method: &str) -> bool {
    matches!(
        method,
        "GET" | "HEAD" | "PUT" | "DELETE" | "OPTIONS" | "TRACE"
    )
}

/// The headers the client writes itself, which the request's own replace.
pub(super) const OWN: &[&str] = &[
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "upgrade",
    "expect",
];

/// The `host` header of `ask`: the host, in brackets for IPv6, and the
/// port unless it is the scheme's own.
pub(super) fn authority(ask: &Ask<'_>) -> String {
    let host = if ask.host.contains(':') {
        format!("[{}]", ask.host)
    } else {
        ask.host.to_string()
    };
    if ask.port == if ask.secure { 443 } else { 80 } {
        host
    } else {
        format!("{host}:{}", ask.port)
    }
}

/// What `Http.fetch` accepts when the caller wrote no `accept-encoding`
/// (T234, D160): what `Compress` opens, as Node's `fetch` asks for what it
/// opens.
pub(super) const ACCEPT_ENCODING: &str = "gzip, deflate, br";

/// Whether `ask` has `connection: close`: the request is sent with it and
/// its connection is not kept, as Node's `fetch` does.
fn closes(ask: &Ask<'_>) -> bool {
    ask.headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("connection")
            && value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("close"))
    })
}

/// The bytes of `ask`'s request: `host`, `accept`, `user-agent` and
/// `accept-encoding` unless it has its own, as Node's `fetch` sends them,
/// and `connection: close` when it asks for that.
fn request_bytes(ask: &Ask<'_>) -> Vec<u8> {
    let has = |wanted: &str| {
        ask.headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(wanted))
    };
    let mut out = format!("{} {} HTTP/1.1\r\n", ask.method, ask.target);
    if !has("host") {
        out.push_str(&format!("host: {}\r\n", authority(ask)));
    }
    for (name, value) in &ask.headers {
        if !OWN.contains(&name.to_ascii_lowercase().as_str()) {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    if !has("accept") {
        out.push_str("accept: */*\r\n");
    }
    if !has("user-agent") {
        out.push_str("user-agent: hex\r\n");
    }
    if !has("accept-encoding") {
        out.push_str(&format!("accept-encoding: {ACCEPT_ENCODING}\r\n"));
    }
    if !ask.body.is_empty() || matches!(ask.method, "POST" | "PUT" | "PATCH") {
        out.push_str(&format!("content-length: {}\r\n", ask.body.len()));
    }
    if closes(ask) {
        out.push_str("connection: close\r\n");
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(ask.body);
    bytes
}

/// What is known of how a host speaks over TLS.
enum Speaks {
    /// The first connection is being opened: wait for it.
    Opening,
    Http2(Arc<super::h2::Client>),
    Http1,
}

static HOSTS: LazyLock<Mutex<HashMap<Key, Speaks>>> = LazyLock::new(Mutex::default);

fn hosts() -> MutexGuard<'static, HashMap<Key, Speaks>> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keeps `client` for `key`; at [`most_kept`] hosts, the one that has had
/// nothing to do for longest goes.
fn keep_client(key: Key, client: Arc<super::h2::Client>) {
    let mut hosts = hosts();
    let extra = if hosts.len() >= most_kept() {
        let idle = hosts.iter().filter_map(|(key, speaks)| match speaks {
            Speaks::Http2(client) => Some((client.idle_since()?, key)),
            _ => None,
        });
        let longest = idle.min_by_key(|(at, _)| *at).map(|(_, key)| key.clone());
        longest.and_then(|key| hosts.remove(&key))
    } else {
        None
    };
    hosts.insert(key, Speaks::Http2(client));
    drop(hosts);
    drop(extra);
}

/// What is known of `key`: an HTTP/2 connection to use, or a wait.
enum Known {
    Http2(Arc<super::h2::Client>),
    Opening,
    Nothing,
}

fn known(key: &Key) -> Known {
    let mut hosts = hosts();
    match hosts.get(key) {
        Some(Speaks::Http2(client)) if client.is_dead() => {
            hosts.remove(key);
            Known::Nothing
        }
        Some(Speaks::Http2(client)) => Known::Http2(client.clone()),
        Some(Speaks::Opening) => Known::Opening,
        Some(Speaks::Http1) | None => Known::Nothing,
    }
}

/// Marks `key` as being opened until it is dropped or settled.
struct Opening(Option<Key>);

impl Opening {
    /// Marks `key`, unless it is known to speak HTTP/1.1 or another task
    /// marked it first.
    fn start(key: &Key) -> Option<Opening> {
        let mut hosts = hosts();
        match hosts.get(key) {
            Some(Speaks::Http1) => Some(Opening(None)),
            Some(Speaks::Opening) => None,
            _ => {
                hosts.insert(key.clone(), Speaks::Opening);
                Some(Opening(Some(key.clone())))
            }
        }
    }

    fn settle(mut self, speaks: Speaks) {
        if let Some(key) = self.0.take() {
            match speaks {
                Speaks::Http2(client) => keep_client(key, client),
                speaks => drop(hosts().insert(key, speaks)),
            }
            sweep_later();
        }
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        if let Some(key) = self.0.take() {
            let mut hosts = hosts();
            if matches!(hosts.get(&key), Some(Speaks::Opening)) {
                hosts.remove(&key);
            }
        }
    }
}

/// Waits a moment for another task to open a connection; `false` once the
/// deadline or a cancellation is recorded.
fn wait_a_moment(deadline: Option<Instant>) -> bool {
    if deadline.is_some_and(|d| Instant::now() >= d) {
        timed_out();
        return false;
    }
    if crate::reactor::sleep_unless_cancelled(Duration::from_millis(1), true) {
        set_last(CANCELLED, String::new());
        return false;
    }
    true
}

/// How often a request goes out again that a server did not take. Each
/// connection that is busy may end just as the request comes to it.
const TRIES: u32 = 5;

/// Sends `ask` to its host and reads the answer.
pub(crate) fn exchange(ask: &Ask<'_>) -> Option<Answer> {
    until_taken(|| attempt(ask))
}

/// The first answer of `attempt`, which is made again if that may be.
fn until_taken<T>(mut attempt: impl FnMut() -> Result<T, super::h2::Failed>) -> Option<T> {
    use super::h2::Failed;
    let (mut refused, mut again) = (0, false);
    loop {
        match attempt() {
            Ok(answer) => return Some(answer),
            Err(Failed::Refused) if refused < TRIES => refused += 1,
            Err(Failed::Unanswered) if !again => again = true,
            Err(_) => return None,
        }
    }
}

/// [`exchange`] on one connection, over HTTP/1.1 on two at most.
fn attempt(ask: &Ask<'_>) -> Result<Answer, super::h2::Failed> {
    use super::h2::Failed::ForGood;
    let key: Key = (ask.secure, ask.host.to_ascii_lowercase(), ask.port);
    let slow = Instant::now() + SLOW_OPEN;
    // An HTTP/2 connection to the host, or one being opened.
    let opening = loop {
        if !ask.secure {
            break Opening(None);
        }
        match known(&key) {
            Known::Http2(client) => return client.exchange(ask),
            // Its server may never answer the handshake.
            Known::Opening if Instant::now() >= slow => break Opening(Some(key.clone())),
            Known::Opening => {
                if !wait_a_moment(ask.deadline) {
                    return Err(ForGood);
                }
            }
            Known::Nothing => {
                // Another task may have started opening one just now.
                if let Some(opening) = Opening::start(&key) {
                    break opening;
                }
            }
        }
    };
    let request = request_bytes(ask);
    let head_only = ask.method == "HEAD";
    let closes = closes(ask);
    if let Some(mut transport) = kept(&key) {
        match send(&mut transport, &request, head_only, ask.deadline) {
            Ok((answer, reusable)) => {
                if reusable && !closes {
                    keep(key, transport);
                }
                return Ok(answer);
            }
            // Closed by the server just before it was used: once more on a
            // new connection.
            Err(Sent::Unanswered) if idempotent(ask.method) => {}
            Err(_) => return Err(ForGood),
        }
    }
    let open_by = sooner(ask.deadline, patience().head);
    let mut transport = open(ask, open_by).map_err(|_| ForGood)?;
    let chose_h2 = transport
        .tls
        .as_ref()
        .is_some_and(|tls| tls.alpn_protocol() == Some(b"h2"));
    if chose_h2 {
        let (Some(stream), Some(registration), Some(tls)) = (
            transport.socket.stream.take(),
            transport.socket.registration.take(),
            transport.tls.take(),
        ) else {
            return Err(ForGood);
        };
        let client = super::h2::Client::start(stream, registration, tls, open_by, &transport.peer);
        let client = client.ok_or(ForGood)?;
        opening.settle(Speaks::Http2(client.clone()));
        return client.first_exchange(ask);
    }
    if ask.secure {
        opening.settle(Speaks::Http1);
    }
    match send(&mut transport, &request, head_only, ask.deadline) {
        Ok((answer, reusable)) => {
            if reusable && !closes {
                keep(key, transport);
            }
            Ok(answer)
        }
        Err(_) => Err(ForGood),
    }
}

/// What [`Transport::write_some`] came to.
enum Wrote {
    /// Some of it: try again.
    Some,
    All,
    /// The socket takes no more now.
    Blocked,
    /// As recorded.
    Failed,
}

/// A request on its way and what came of its answer. The two overlap: a
/// server may answer while it reads, as one that gives back what it gets
/// does, and reads no more once nobody reads its answer.
struct Exchange<'a> {
    t: &'a mut Transport,
    /// What is left of the request.
    rest: &'a [u8],
    /// All of the request is on its way.
    sent: bool,
    /// Why the rest of the request could not be sent: the status and the
    /// message. What the server said before that still counts.
    broken: Option<(i64, String)>,
    /// The deadline of `~timeout`.
    deadline: Option<Instant>,
    /// By when the head of the answer must have come, from when the request
    /// was sent.
    head_by: Option<Instant>,
}

impl Exchange<'_> {
    /// Reads more into the transport's `buf`, and sends the request
    /// meanwhile; 0 at the end of the stream. No pause is longer than
    /// [`Patience::gap`], or for the head of the answer, once the request is
    /// sent, than [`Patience::head`] in all.
    fn fill(&mut self, head: bool) -> Result<usize, ()> {
        let mut until = self.until(head);
        loop {
            go_on(until)?;
            let mut blocked = false;
            if !self.sent {
                match self.t.write_some(&mut self.rest) {
                    Wrote::Blocked => blocked = true,
                    Wrote::Some => {
                        until = self.until(head);
                        continue;
                    }
                    wrote => {
                        self.sent = true;
                        if let Wrote::Failed = wrote {
                            self.broken = Some(crate::net::last());
                        }
                        until = self.until(head);
                    }
                }
            }
            match self.t.read_some(until) {
                Ok(None) => {}
                Ok(Some(n)) if n > 0 => return Ok(n),
                end => {
                    if let (true, Some((status, message))) = (head, self.broken.take()) {
                        set_last(status, message);
                        return Err(());
                    }
                    return end.map(|_| 0);
                }
            }
            let registration = self.t.socket.registration.as_ref().ok_or(())?;
            let wait = match blocked {
                true => registration.wait_any_until(until),
                false => wait_for(registration, true, until),
            };
            if !matches!(wait, Wait::Ready) {
                waited(wait);
                return Err(());
            }
        }
    }

    fn until(&mut self, head: bool) -> Option<Instant> {
        if !(head && self.sent) {
            return sooner(self.deadline, patience().gap);
        }
        let by = || sooner(self.deadline, patience().head);
        self.head_by = self.head_by.or_else(by);
        self.head_by
    }
}

/// How a request on a connection failed, once recorded.
enum Sent {
    /// Before any byte of the answer.
    Unanswered,
    Failed,
}

/// Writes `request` and reads its answer; gives it with whether the
/// connection can be kept.
fn send(
    t: &mut Transport,
    request: &[u8],
    head_only: bool,
    deadline: Option<Instant>,
) -> Result<(Answer, bool), Sent> {
    t.buf.clear();
    let quiet_failure = |code: i64| code == RESET || code == crate::net::BROKEN_PIPE;
    let limits = patience();
    let mut on = Exchange {
        t,
        rest: request,
        sent: false,
        broken: None,
        deadline,
        head_by: None,
    };
    let mut informational = 0;
    loop {
        let parsed = {
            let mut headers = [httparse::EMPTY_HEADER; 100];
            let mut response = httparse::Response::new(&mut headers);
            match response.parse(&on.t.buf) {
                Ok(httparse::Status::Complete(used)) => Some((
                    response.code.unwrap_or(0),
                    response.reason.unwrap_or("").to_string(),
                    response.version.unwrap_or(1),
                    response
                        .headers
                        .iter()
                        .map(|h| {
                            (
                                h.name.to_ascii_lowercase(),
                                String::from_utf8_lossy(h.value).into_owned(),
                            )
                        })
                        .collect::<Vec<_>>(),
                    used,
                )),
                Ok(httparse::Status::Partial) if on.t.buf.len() <= MAX_HEAD => None,
                Ok(httparse::Status::Partial) => {
                    set_last(
                        INVALID_RESPONSE,
                        "the answer's head is too large".to_string(),
                    );
                    return Err(Sent::Failed);
                }
                Err(e) => {
                    set_last(INVALID_RESPONSE, format!("the answer is not HTTP: {e}"));
                    return Err(Sent::Failed);
                }
            }
        };
        let Some((status, reason, minor, headers, used)) = parsed else {
            let empty = on.t.buf.is_empty();
            match on.fill(true) {
                Ok(0) => {
                    set_last(RESET, "other side closed".to_string());
                    return Err(if empty {
                        Sent::Unanswered
                    } else {
                        Sent::Failed
                    });
                }
                Ok(_) => continue,
                Err(()) if empty && quiet_failure(last_status()) => return Err(Sent::Unanswered),
                Err(()) => return Err(Sent::Failed),
            }
        };
        on.t.buf.drain(..used);
        // An informational answer, such as 103 Early Hints: the real one
        // follows.
        if (100..200).contains(&status) && status != 101 {
            informational += 1;
            if informational > limits.informational {
                too_many_informational(limits.informational);
                return Err(Sent::Failed);
            }
            continue;
        }
        let find = |name: &str| {
            headers
                .iter()
                .filter(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>()
        };
        let connection = find("connection").join(",").to_ascii_lowercase();
        let mut reusable = if minor == 0 {
            connection.contains("keep-alive")
        } else {
            !connection.contains("close")
        };
        let bodiless = bodiless(head_only, status);
        let chunked = find("transfer-encoding")
            .last()
            .is_some_and(|te| te.to_ascii_lowercase().trim_end().ends_with("chunked"));
        let length = find("content-length");
        let body = if bodiless {
            Vec::new()
        } else if chunked {
            read_chunked(&mut on)?
        } else if let Some(first) = length.first() {
            // Digits alone (RFC 9110 §8.6): `parse` takes `+5` too.
            let size = |l: &str| match l.trim() {
                l if l.bytes().all(|b| b.is_ascii_digit()) => l.parse::<usize>().ok(),
                _ => None,
            };
            let Some(n) = size(first).filter(|n| length.iter().all(|l| size(l) == Some(*n))) else {
                set_last(
                    INVALID_RESPONSE,
                    format!(
                        "the answer's content-length is not valid: {}",
                        length.join(", ")
                    ),
                );
                return Err(Sent::Failed);
            };
            if n > limits.body {
                too_large();
                return Err(Sent::Failed);
            }
            while on.t.buf.len() < n {
                match on.fill(false) {
                    Ok(0) => {
                        set_last(RESET, "other side closed".to_string());
                        return Err(Sent::Failed);
                    }
                    Ok(_) => {}
                    Err(()) => return Err(Sent::Failed),
                }
            }
            super::take_front(&mut on.t.buf, n)
        } else {
            // Until the server closes the connection.
            reusable = false;
            loop {
                match on.fill(false) {
                    Ok(0) => break std::mem::take(&mut on.t.buf),
                    Ok(_) if on.t.buf.len() > limits.body => {
                        too_large();
                        return Err(Sent::Failed);
                    }
                    Ok(_) => {}
                    Err(()) => return Err(Sent::Failed),
                }
            }
        };
        // Bytes past the answer: the server is not speaking in turn. Or it
        // answered before it had the whole request, whose rest is not sent.
        // Or it speaks another protocol from here on (101).
        if !on.t.buf.is_empty() || !on.sent || on.broken.is_some() || status == 101 {
            reusable = false;
        }
        let answer = Answer {
            status,
            reason,
            headers,
            body,
        };
        return Ok((answer, reusable));
    }
}

fn read_chunked(on: &mut Exchange<'_>) -> Result<Vec<u8>, Sent> {
    let limits = Limits {
        body_bytes: patience().body,
        ..Limits::default()
    };
    let mut chunked = Chunked::default();
    let mut body = Vec::new();
    loop {
        match chunked.feed(&on.t.buf, &mut body, &limits) {
            Ok((used, done)) => {
                on.t.buf.drain(..used);
                if done {
                    return Ok(body);
                }
            }
            Err(super::parse::Reject::TooLarge) => {
                too_large();
                return Err(Sent::Failed);
            }
            Err(_) => {
                set_last(
                    INVALID_RESPONSE,
                    "the answer's chunked body is not valid".to_string(),
                );
                return Err(Sent::Failed);
            }
        }
        match on.fill(false) {
            Ok(0) => {
                set_last(RESET, "other side closed".to_string());
                return Err(Sent::Failed);
            }
            Ok(_) => {}
            Err(()) => return Err(Sent::Failed),
        }
    }
}

fn last_status() -> i64 {
    crate::net::hex_net_status()
}

/// Whether an answer has no body, by its status or since the request asked
/// for its head alone (RFC 9110 §6.4.1).
fn bodiless(head_only: bool, status: u16) -> bool {
    head_only || status == 204 || status == 304 || status < 200
}

// The mocks of `Http.withMock` (T125).

/// The answers of `Http.withMock` by URL, and the requests made.
pub struct Mock {
    routes: Mutex<Vec<(String, Arc<Answer>)>>,
    sent: Mutex<Vec<Logged>>,
}

/// A request made under `Http.withMock`.
struct Logged {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// The answer of the running scope's mock to `url`; `None` with the
/// failure recorded when it has none.
fn mocked(mock: &Mock, method: &str, url: &str, ask: &Ask<'_>) -> Option<Arc<Answer>> {
    mock.sent
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Logged {
            method: method.to_string(),
            url: url.to_string(),
            headers: ask.headers.clone(),
            body: ask.body.to_vec(),
        });
    let routes = mock.routes.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, answer)) = routes.iter().find(|(u, _)| u == url) {
        crate::net::ok();
        // What a server sends no body with has none here.
        if bodiless(method == "HEAD", answer.status) && !answer.body.is_empty() {
            return Some(Arc::new(Answer {
                status: answer.status,
                reason: answer.reason.clone(),
                headers: answer.headers.clone(),
                body: Vec::new(),
            }));
        }
        return Some(answer.clone());
    }
    let known = if routes.is_empty() {
        "none".to_string()
    } else {
        routes
            .iter()
            .map(|(u, _)| u.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    set_last(
        UNMOCKED,
        format!("no mock for {method} {url}; the mocked URLs are: {known}"),
    );
    None
}

/// The start of the clock of [`hex_http_deadline`].
fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// The deadline `ns` nanoseconds from now, as a number for
/// [`hex_http_fetch`]; 0 for none when `ns` is 0 or less.
#[abi]
pub fn hex_http_deadline(ns: i64) -> i64 {
    if ns <= 0 {
        return 0;
    }
    let at = Instant::now() + Duration::from_nanos(ns as u64);
    (at.duration_since(epoch()).as_nanos() as i64).max(1)
}

/// The most bytes a body may have ([`Patience::body`]), for the stdlib,
/// which opens the compressed ones.
#[abi]
pub fn hex_http_body_limit() -> i64 {
    patience().body as i64
}

fn empty_answer() -> Own<Holding<Answer>> {
    holding(Arc::new(Answer {
        status: 0,
        reason: String::new(),
        headers: Vec::new(),
        body: Vec::new(),
    }))
}

/// Whether `name` is a token (RFC 9110 §5.6.2): a method or header name.
fn token(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Why `ask` cannot be sent as it is, as JS's `TypeError` says it: a value
/// with a line break would add headers or a request of its own.
fn invalid(ask: &Ask<'_>) -> Option<String> {
    if !token(ask.method) {
        return Some(format!("'{}' is not a valid HTTP method", ask.method));
    }
    for (name, value) in &ask.headers {
        if !token(name) {
            return Some(format!("\"{name}\" is an invalid header name"));
        }
        if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
            return Some(format!("{value:?} is an invalid header value"));
        }
    }
    None
}

/// The parts of an `http:` or `https:` URL as WHATWG's URL writes it,
/// without credentials or a fragment: TLS or not, the host (an IPv6
/// address without its brackets), the port, and the path and query.
fn split_url(url: &str) -> Option<(bool, &str, u16, &str)> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else {
        (false, url.strip_prefix("http://")?)
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, target) = rest.split_at(end);
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']')?;
            (host, after.strip_prefix(':'))
        }
        None => match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        },
    };
    let port = match port {
        Some(p) => p.parse().ok()?,
        None if secure => 443,
        None => 80,
    };
    let target = if target.is_empty() { "/" } else { target };
    Some((secure, host, port, target))
}

/// `Http.fetch`'s one request: `method` to `url`, which WHATWG's URL wrote
/// (see [`split_url`]), with the headers `names[i]: values[i]` and `body`,
/// until `deadline` ([`hex_http_deadline`]). Gives the answer, or an empty
/// one with the failure recorded.
#[abi]
pub fn hex_http_fetch(
    method: &str,
    url: &str,
    names: Items<'_, Text>,
    values: Items<'_, Text>,
    body: &[u8],
    deadline: i64,
) -> Own<Holding<Answer>> {
    let Some((secure, host, port, target)) = split_url(url) else {
        set_last(OTHER, format!("fetch cannot load {}", url));
        return empty_answer();
    };
    let ask = Ask {
        secure,
        host,
        port,
        method,
        target,
        headers: super::hex::pairs(names, values),
        body,
        deadline: (deadline > 0).then(|| epoch() + Duration::from_nanos(deadline as u64)),
    };
    if let Some(problem) = invalid(&ask) {
        set_last(INVALID_REQUEST, problem);
        return empty_answer();
    }
    if let Some(mock) = crate::scope::context::<Mock>() {
        return match mocked(&mock, ask.method, url, &ask) {
            Some(answer) => holding(answer),
            None => empty_answer(),
        };
    }
    if ask.deadline.is_some_and(|d| Instant::now() >= d) {
        set_last(TIMEOUT, TIMEOUT_MESSAGE.to_string());
        return empty_answer();
    }
    match exchange(&ask) {
        Some(answer) => {
            crate::net::ok();
            holding(Arc::new(answer))
        }
        None => empty_answer(),
    }
}

/// The status of an answer.
#[abi]
pub fn hex_http_answer_status(answer: &Arc<Answer>) -> i64 {
    i64::from(answer.status)
}

/// The reason phrase of an answer, its `statusText`.
#[abi]
pub fn hex_http_answer_reason(answer: &Arc<Answer>) -> Own<Text> {
    text(&answer.reason)
}

/// The header names (`names`) or values of an answer, in order.
#[abi]
pub fn hex_http_answer_headers(answer: &Arc<Answer>, names: bool) -> Own<Array<Text>> {
    let headers = answer.headers.iter();
    texts(headers.map(|(n, v)| if names { n.as_str() } else { v }))
}

/// The body of an answer.
#[abi]
pub fn hex_http_answer_body(answer: &Arc<Answer>) -> Own<Blob> {
    blob(&answer.body)
}

/// `bytes` as text, with U+FFFD for what is not UTF-8, as JS's `text()`.
#[abi]
pub fn hex_http_lossy(data: &[u8]) -> Own<Text> {
    text(&String::from_utf8_lossy(data))
}

/// A mock with no answers.
#[abi]
pub fn hex_http_mock_new() -> Own<Holding<Mock>> {
    holding(Arc::new(Mock {
        routes: Mutex::new(Vec::new()),
        sent: Mutex::new(Vec::new()),
    }))
}

/// Adds the answer to `url` to `mock`; the first for a URL wins.
#[abi]
pub fn hex_http_mock_add(
    mock: &Arc<Mock>,
    url: &str,
    status: i64,
    reason: &str,
    names: Items<'_, Text>,
    values: Items<'_, Text>,
    body: &[u8],
) {
    let answer = Answer {
        status: u16::try_from(status).unwrap_or(0),
        reason: reason.to_string(),
        headers: super::hex::pairs(names, values)
            .into_iter()
            .map(|(n, v)| (n.to_ascii_lowercase(), v))
            .collect(),
        body: body.to_vec(),
    };
    mock.routes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((url.to_string(), Arc::new(answer)));
}

/// Runs `closure`, through `call`, with `mock` answering its fetches, as
/// `hex_fs_memory_run` does with files.
#[abi]
pub fn hex_http_mock_run(mock: &Arc<Mock>, closure: Borrowed<'_, Func>, call: Call) -> Own<Any> {
    let scope = crate::scope::Cancel::with_context(mock.clone());
    or_failed(call.run_in(&scope, closure))
}

/// How many requests were made under `mock`.
#[abi]
pub fn hex_http_mock_count(mock: &Arc<Mock>) -> i64 {
    let sent = mock.sent.lock().unwrap_or_else(|e| e.into_inner());
    sent.len() as i64
}

/// A text of the `i`th request made under `mock`: 0 its method, 1 its URL,
/// 2 the names of its headers and 3 their values, joined by newlines.
#[abi]
pub fn hex_http_mock_sent(mock: &Arc<Mock>, i: i64, field: i64) -> Own<Any> {
    let sent = mock.sent.lock().unwrap_or_else(|e| e.into_inner());
    let Some(logged) = usize::try_from(i).ok().and_then(|i| sent.get(i)) else {
        return text("").any();
    };
    match field {
        0 => text(&logged.method).any(),
        1 => text(&logged.url).any(),
        2 | 3 => {
            let headers = logged.headers.iter();
            texts(headers.map(|(n, v)| if field == 2 { n.as_str() } else { v })).any()
        }
        _ => text("").any(),
    }
}

/// The body of the `i`th request made under `mock`.
#[abi]
pub fn hex_http_mock_body(mock: &Arc<Mock>, i: i64) -> Own<Blob> {
    let sent = mock.sent.lock().unwrap_or_else(|e| e.into_inner());
    match usize::try_from(i).ok().and_then(|i| sent.get(i)) {
        Some(logged) => blob(&logged.body),
        None => blob(&[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_that_no_server_took_goes_out_again() {
        // Attack round 44 (D503): each busy connection of a server that ends
        // them after a hundred requests may end just as one more comes to it.
        use super::super::h2::Failed::{self, ForGood, Refused, Unanswered};
        let attempts = |answers: fn(u32) -> Option<Failed>| {
            let mut made = 0;
            let answer = until_taken(|| {
                made += 1;
                answers(made).map_or(Ok(()), Err)
            });
            (made, answer.is_some())
        };
        assert_eq!(attempts(|_| None), (1, true));
        assert_eq!(attempts(|n| (n < 6).then_some(Refused)), (6, true));
        assert_eq!(attempts(|_| Some(Refused)), (6, false));
        // The server may have taken it each time.
        assert_eq!(attempts(|n| (n < 2).then_some(Unanswered)), (2, true));
        assert_eq!(attempts(|_| Some(Unanswered)), (2, false));
        assert_eq!(attempts(|_| Some(ForGood)), (1, false));
    }

    #[test]
    fn urls_are_split_as_whatwg_writes_them() {
        assert_eq!(
            split_url("http://example.com/a?b=1"),
            Some((false, "example.com", 80, "/a?b=1"))
        );
        assert_eq!(
            split_url("https://example.com"),
            Some((true, "example.com", 443, "/"))
        );
        assert_eq!(
            split_url("https://127.0.0.1:8443?x"),
            Some((true, "127.0.0.1", 8443, "?x"))
        );
        assert_eq!(
            split_url("http://[::1]:8080/"),
            Some((false, "::1", 8080, "/"))
        );
        assert_eq!(split_url("http://[::1]/"), Some((false, "::1", 80, "/")));
        assert_eq!(split_url("ftp://example.com/"), None);
        assert_eq!(split_url("http://example.com:99999/"), None);
    }

    #[test]
    fn kept_connections_are_counted_and_let_go_oldest_first() {
        let transport = |peer: &str| Transport {
            socket: Socket::empty(),
            tls: None,
            buf: Vec::new(),
            peer: peer.to_string(),
        };
        let start = Instant::now();
        let mut kept = Kept::default();
        for (i, (host, peer)) in [("a", "a1"), ("b", "b1"), ("a", "a2"), ("c", "c1")]
            .into_iter()
            .enumerate()
        {
            let at = start - Duration::from_secs(40 - 10 * i as u64);
            let list = kept.by_host.entry((false, host.to_string(), 80));
            list.or_default().push((transport(peer), at));
            kept.count += 1;
        }
        let key = |host: &str| (false, host.to_string(), 80);
        assert_eq!(kept.oldest().unwrap().peer, "a1");
        // Kept for 30, 20 and 10 seconds.
        let old = kept.older(Duration::from_secs(25));
        assert_eq!(
            old.iter().map(|t| t.peer.as_str()).collect::<Vec<_>>(),
            ["b1"]
        );
        assert!(!kept.by_host.contains_key(&key("b")));
        assert_eq!(kept.count, 2);
        assert_eq!(kept.take(&key("a")).unwrap().0.peer, "a2");
        assert!(kept.take(&key("a")).is_none());
        assert_eq!(kept.first(&key("c")).unwrap().peer, "c1");
        assert!(kept.oldest().is_none());
        assert_eq!((kept.count, kept.by_host.len()), (0, 0));
    }

    #[test]
    fn requests_are_written_with_their_length() {
        let ask = Ask {
            secure: false,
            host: "example.com",
            port: 80,
            method: "POST",
            target: "/a?b=1",
            headers: vec![
                ("Content-Length".into(), "99".into()),
                ("x-a".into(), "1".into()),
                ("Accept".into(), "text/html".into()),
            ],
            body: b"hi",
            deadline: None,
        };
        assert_eq!(
            String::from_utf8(request_bytes(&ask)).unwrap(),
            "POST /a?b=1 HTTP/1.1\r\nhost: example.com\r\nx-a: 1\r\nAccept: text/html\r\n\
             user-agent: hex\r\naccept-encoding: gzip, deflate, br\r\ncontent-length: 2\r\n\r\nhi"
        );
        let get = Ask {
            method: "GET",
            body: b"",
            host: "::1",
            port: 8080,
            headers: Vec::new(),
            ..ask
        };
        assert_eq!(
            String::from_utf8(request_bytes(&get)).unwrap(),
            "GET /a?b=1 HTTP/1.1\r\nhost: [::1]:8080\r\naccept: */*\r\nuser-agent: hex\r\naccept-encoding: gzip, deflate, br\r\n\r\n"
        );
    }

    #[test]
    fn a_request_that_says_close_is_sent_with_it() {
        let ask = Ask {
            secure: false,
            host: "example.com",
            port: 80,
            method: "GET",
            target: "/",
            headers: vec![("Connection".into(), "Keep-Alive, CLOSE".into())],
            body: b"",
            deadline: None,
        };
        assert!(closes(&ask));
        assert!(String::from_utf8(request_bytes(&ask))
            .unwrap()
            .ends_with("accept-encoding: gzip, deflate, br\r\nconnection: close\r\n\r\n"));
        let kept = Ask {
            headers: vec![("connection".into(), "keep-alive".into())],
            ..ask
        };
        assert!(!closes(&kept));
        assert!(!String::from_utf8(request_bytes(&kept))
            .unwrap()
            .contains("connection"));
    }
}
