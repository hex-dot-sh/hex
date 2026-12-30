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
//! [`IDLE_TIME`] each, unless the request says `connection: close`. A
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
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;

use super::parse::Chunked;
use super::Limits;
use crate::net::{
    connect_one, handle, ignore_sigpipe, inner_of, record, release, resolve, set_last, shown,
    str_of, text, wait_for, Socket, CANCELLED, OTHER, RESET,
};
use crate::object::Header;
use crate::reactor::Wait;
use crate::tls::Step;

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
/// them shorter with `HEX_FETCH_HEAD_MS`, `HEX_FETCH_GAP_MS` and
/// `HEX_FETCH_MAX_BODY`.
pub(crate) struct Patience {
    pub head: Duration,
    pub gap: Duration,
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

/// How many connections are kept per scheme, host and port, as Node's agent
/// (`maxFreeSockets`): fewer than a server has requests at the same time,
/// and it keeps opening and closing them.
pub(crate) const MAX_IDLE: usize = 256;
/// How long a kept connection waits for a request, as Node's agent.
pub(crate) const IDLE_TIME: Duration = Duration::from_secs(4);
/// The longest head an answer may have.
const MAX_HEAD: usize = 64 * 1024;

/// The answer to one request.
pub(crate) struct Answer {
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

    /// Reads more into `buf`; 0 at the end of the stream.
    fn fill(&mut self, deadline: Option<Instant>) -> Result<usize, ()> {
        let Some(mut stream) = self.socket.stream.as_ref() else {
            set_last(OTHER, "read EBADF".to_string());
            return Err(());
        };
        loop {
            if let Some(tls) = self.tls.as_mut() {
                let buf = &mut self.buf;
                let step = super::with_read_buffer(|chunk| {
                    let step = crate::tls::read(tls, stream, chunk);
                    if let Step::Ready(n) = step {
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    step
                });
                match step {
                    Step::Ready(n) => return Ok(n),
                    Step::End => return Ok(0),
                    Step::Wait(readable) => self.wait(readable, deadline)?,
                    Step::Failed(problem) => {
                        self.tls_failed("read", &problem);
                        return Err(());
                    }
                }
                continue;
            }
            let buf = &mut self.buf;
            let read = super::with_read_buffer(|chunk| {
                let read = stream.read(chunk);
                if let Ok(n) = read {
                    buf.extend_from_slice(&chunk[..n]);
                }
                read
            });
            match read {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == ErrorKind::WouldBlock => self.wait(true, deadline)?,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    record("read", &e, &self.peer);
                    return Err(());
                }
            }
        }
    }

    fn write_all(&mut self, mut data: &[u8], deadline: Option<Instant>) -> Result<(), ()> {
        let Some(mut stream) = self.socket.stream.as_ref() else {
            set_last(OTHER, "write EBADF".to_string());
            return Err(());
        };
        if let Some(tls) = &mut self.tls {
            loop {
                match crate::tls::write(tls, stream, &mut data) {
                    Step::Ready(_) => return Ok(()),
                    Step::Wait(readable) => wait_on(&self.socket, readable, deadline)?,
                    Step::End => {
                        set_last(RESET, "other side closed".to_string());
                        return Err(());
                    }
                    Step::Failed(problem) => {
                        tls_failed(&self.peer, "write", &problem);
                        return Err(());
                    }
                }
            }
        }
        while !data.is_empty() {
            match stream.write(data) {
                Ok(0) => {
                    set_last(RESET, "other side closed".to_string());
                    return Err(());
                }
                Ok(n) => data = &data[n..],
                Err(e) if e.kind() == ErrorKind::WouldBlock => self.wait(false, deadline)?,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    record("write", &e, &self.peer);
                    return Err(());
                }
            }
        }
        Ok(())
    }

    /// Whether a kept connection is still open and quiet: the server sent
    /// nothing, not even the end of the stream.
    fn quiet(&self) -> bool {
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
        Ok(config) => Ok(CONFIG.get_or_init(|| Arc::new(config)).clone()),
        Err(message) => {
            set_last(crate::tls::INVALID, message);
            Err(())
        }
    }
}

/// A new connection for `ask`, after its TLS handshake.
fn open(ask: &Ask<'_>) -> Result<Transport, ()> {
    ignore_sigpipe();
    let addrs = resolve(ask.host, ask.port).ok_or(())?;
    let mut socket = None;
    for (i, addr) in addrs.iter().enumerate() {
        match connect_one(*addr, ask.deadline) {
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
    let conn = match rustls::ClientConnection::new(config, name) {
        Ok(conn) => conn,
        Err(e) => {
            set_last(crate::tls::HANDSHAKE, e.to_string());
            return Err(());
        }
    };
    let mut conn = rustls::Connection::Client(conn);
    let stream = transport.socket.stream.as_ref().ok_or(())?;
    loop {
        match crate::tls::handshake(&mut conn, stream) {
            Step::Ready(_) => break,
            Step::Wait(readable) => transport.wait(readable, ask.deadline)?,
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
type Kept = HashMap<Key, Vec<(Transport, Instant)>>;

static IDLE: Mutex<Option<Kept>> = Mutex::new(None);

fn kept(key: &Key) -> Option<Transport> {
    let mut idle = IDLE.lock().unwrap_or_else(|e| e.into_inner());
    let list = idle.get_or_insert_with(HashMap::new).get_mut(key)?;
    while let Some((transport, since)) = list.pop() {
        if since.elapsed() < IDLE_TIME && transport.quiet() {
            return Some(transport);
        }
    }
    None
}

fn keep(key: Key, transport: Transport) {
    let mut idle = IDLE.lock().unwrap_or_else(|e| e.into_inner());
    let list = idle
        .get_or_insert_with(HashMap::new)
        .entry(key)
        .or_default();
    list.retain(|(_, since)| since.elapsed() < IDLE_TIME);
    if list.len() >= MAX_IDLE {
        list.remove(0);
    }
    list.push((transport, Instant::now()));
}

/// Whether a request may be sent again after a kept connection failed
/// (RFC 9110 §9.2.2).
fn idempotent(method: &str) -> bool {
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

static HOSTS: Mutex<Option<HashMap<Key, Speaks>>> = Mutex::new(None);

fn hosts() -> std::sync::MutexGuard<'static, Option<HashMap<Key, Speaks>>> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What is known of `key`: an HTTP/2 connection to use, or a wait.
enum Known {
    Http2(Arc<super::h2::Client>),
    Opening,
    Nothing,
}

fn known(key: &Key) -> Known {
    let mut hosts = hosts();
    let hosts = hosts.get_or_insert_with(HashMap::new);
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
        let hosts = hosts.get_or_insert_with(HashMap::new);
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
            hosts().get_or_insert_with(HashMap::new).insert(key, speaks);
        }
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        if let Some(key) = self.0.take() {
            let mut hosts = hosts();
            if let Some(hosts) = hosts.as_mut() {
                if matches!(hosts.get(&key), Some(Speaks::Opening)) {
                    hosts.remove(&key);
                }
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

/// Sends `ask` to its host and reads the answer.
pub(crate) fn exchange(ask: &Ask<'_>) -> Option<Answer> {
    let key: Key = (ask.secure, ask.host.to_ascii_lowercase(), ask.port);
    let mut refused = false;
    // An HTTP/2 connection to the host, or one being opened.
    let opening = loop {
        if !ask.secure {
            break Opening(None);
        }
        match known(&key) {
            Known::Http2(client) => match client.exchange(ask) {
                Ok(answer) => return Some(answer),
                // Closed before it took the stream: once on a new one.
                Err(super::h2::Failed::Refused) if !refused => refused = true,
                Err(_) => return None,
            },
            Known::Opening => {
                if !wait_a_moment(ask.deadline) {
                    return None;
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
                return Some(answer);
            }
            // Closed by the server just before it was used: once more on a
            // new connection.
            Err(Sent::Unanswered) if idempotent(ask.method) => {}
            Err(_) => return None,
        }
    }
    let mut transport = open(ask).ok()?;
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
            return None;
        };
        let client =
            super::h2::Client::start(stream, registration, tls, ask.deadline, &transport.peer)?;
        opening.settle(Speaks::Http2(client.clone()));
        return client.exchange(ask).ok();
    }
    if ask.secure {
        opening.settle(Speaks::Http1);
    }
    match send(&mut transport, &request, head_only, ask.deadline) {
        Ok((answer, reusable)) => {
            if reusable && !closes {
                keep(key, transport);
            }
            Some(answer)
        }
        Err(_) => None,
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
    if t.write_all(request, deadline).is_err() {
        return Err(if quiet_failure(last_status()) {
            Sent::Unanswered
        } else {
            Sent::Failed
        });
    }
    let limits = patience();
    let head_deadline = sooner(deadline, limits.head);
    let gap = |deadline: Option<Instant>| sooner(deadline, limits.gap);
    let mut informational = 0;
    loop {
        let parsed = {
            let mut headers = [httparse::EMPTY_HEADER; 100];
            let mut response = httparse::Response::new(&mut headers);
            match response.parse(&t.buf) {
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
                Ok(httparse::Status::Partial) if t.buf.len() <= MAX_HEAD => None,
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
            let empty = t.buf.is_empty();
            match t.fill(head_deadline) {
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
        t.buf.drain(..used);
        // An informational answer, such as 103 Early Hints: the real one
        // follows.
        if (100..200).contains(&status) && status != 101 {
            informational += 1;
            if informational > limits.informational {
                set_last(
                    INVALID_RESPONSE,
                    format!(
                        "the server sent more than {} informational answers",
                        limits.informational
                    ),
                );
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
        let bodiless = head_only || status == 204 || status == 304 || status < 200;
        let chunked = find("transfer-encoding")
            .last()
            .is_some_and(|te| te.to_ascii_lowercase().trim_end().ends_with("chunked"));
        let length = find("content-length");
        let body = if bodiless {
            Vec::new()
        } else if chunked {
            read_chunked(t, deadline)?
        } else if let Some(first) = length.first() {
            let Some(n) = first
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| length.iter().all(|l| l.trim().parse::<usize>() == Ok(*n)))
            else {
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
            while t.buf.len() < n {
                match t.fill(gap(deadline)) {
                    Ok(0) => {
                        set_last(RESET, "other side closed".to_string());
                        return Err(Sent::Failed);
                    }
                    Ok(_) => {}
                    Err(()) => return Err(Sent::Failed),
                }
            }
            t.buf.drain(..n).collect()
        } else {
            // Until the server closes the connection.
            reusable = false;
            loop {
                match t.fill(gap(deadline)) {
                    Ok(0) => break std::mem::take(&mut t.buf),
                    Ok(_) if t.buf.len() > limits.body => {
                        too_large();
                        return Err(Sent::Failed);
                    }
                    Ok(_) => {}
                    Err(()) => return Err(Sent::Failed),
                }
            }
        };
        // Bytes past the answer: the server is not speaking in turn.
        if !t.buf.is_empty() {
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

fn read_chunked(t: &mut Transport, deadline: Option<Instant>) -> Result<Vec<u8>, Sent> {
    let gap = patience().gap;
    let limits = Limits {
        body_bytes: patience().body,
        ..Limits::default()
    };
    let mut chunked = Chunked::default();
    let mut body = Vec::new();
    loop {
        match chunked.feed(&t.buf, &mut body, &limits) {
            Ok((used, done)) => {
                t.buf.drain(..used);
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
        match t.fill(sooner(deadline, gap)) {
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

unsafe extern "C" fn drop_mock(object: *mut Header, mode: u64) {
    release::<Mock>(object, mode);
}

unsafe extern "C" fn drop_answer(object: *mut Header, mode: u64) {
    release::<Answer>(object, mode);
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
#[no_mangle]
pub extern "C" fn hex_http_deadline(ns: i64) -> i64 {
    if ns <= 0 {
        return 0;
    }
    let at = Instant::now() + Duration::from_nanos(ns as u64);
    (at.duration_since(epoch()).as_nanos() as i64).max(1)
}

/// The pairs of two arrays of strings.
unsafe fn pairs(names: *const Header, values: *const Header) -> Vec<(String, String)> {
    use crate::array::{len, object_at};
    (0..len(names).min(len(values)))
        .map(|i| {
            (
                str_of(&object_at(names, i)).to_string(),
                str_of(&object_at(values, i)).to_string(),
            )
        })
        .collect()
}

fn empty_answer() -> *mut Header {
    handle(
        Arc::new(Answer {
            status: 0,
            reason: String::new(),
            headers: Vec::new(),
            body: Vec::new(),
        }),
        drop_answer,
    )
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
///
/// # Safety
///
/// The strings, arrays of strings and bytes must be live.
#[no_mangle]
pub unsafe extern "C" fn hex_http_fetch(
    method: *const Header,
    url: *const Header,
    names: *const Header,
    values: *const Header,
    body: *const Header,
    deadline: i64,
) -> *mut Header {
    let Some((secure, host, port, target)) = split_url(str_of(&url)) else {
        set_last(OTHER, format!("fetch cannot load {}", str_of(&url)));
        return empty_answer();
    };
    let ask = Ask {
        secure,
        host,
        port,
        method: str_of(&method),
        target,
        headers: pairs(names, values),
        body: crate::bytes::bytes(body),
        deadline: (deadline > 0).then(|| epoch() + Duration::from_nanos(deadline as u64)),
    };
    if let Some(problem) = invalid(&ask) {
        set_last(INVALID_REQUEST, problem);
        return empty_answer();
    }
    if let Some(mock) = crate::scope::context::<Mock>() {
        return match mocked(&mock, ask.method, str_of(&url), &ask) {
            Some(answer) => handle(answer, drop_answer),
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
            handle(Arc::new(answer), drop_answer)
        }
        None => empty_answer(),
    }
}

/// The status of an answer.
///
/// # Safety
///
/// `answer` must be a live answer.
#[no_mangle]
pub unsafe extern "C" fn hex_http_answer_status(answer: *const Header) -> i64 {
    i64::from(inner_of::<Answer>(answer).status)
}

/// The reason phrase of an answer, its `statusText`.
///
/// # Safety
///
/// `answer` must be a live answer.
#[no_mangle]
pub unsafe extern "C" fn hex_http_answer_reason(answer: *const Header) -> *mut Header {
    text(&inner_of::<Answer>(answer).reason)
}

/// The header names (`names`) or values of an answer, in order.
///
/// # Safety
///
/// `answer` must be a live answer.
#[no_mangle]
pub unsafe extern "C" fn hex_http_answer_headers(
    answer: *const Header,
    names: bool,
) -> *mut Header {
    let answer = inner_of::<Answer>(answer);
    let items: Vec<*mut Header> = answer
        .headers
        .iter()
        .map(|(n, v)| text(if names { n } else { v }))
        .collect();
    crate::array::of_objects(&items)
}

/// The body of an answer.
///
/// # Safety
///
/// `answer` must be a live answer.
#[no_mangle]
pub unsafe extern "C" fn hex_http_answer_body(answer: *const Header) -> *mut Header {
    let answer = inner_of::<Answer>(answer);
    crate::bytes::hex_bytes_new(answer.body.as_ptr(), answer.body.len() as u64)
}

/// `bytes` as text, with U+FFFD for what is not UTF-8, as JS's `text()`.
///
/// # Safety
///
/// `data` must be live bytes.
#[no_mangle]
pub unsafe extern "C" fn hex_http_lossy(data: *const Header) -> *mut Header {
    text(&String::from_utf8_lossy(crate::bytes::bytes(data)))
}

/// A mock with no answers.
#[no_mangle]
pub extern "C" fn hex_http_mock_new() -> *mut Header {
    handle(
        Arc::new(Mock {
            routes: Mutex::new(Vec::new()),
            sent: Mutex::new(Vec::new()),
        }),
        drop_mock,
    )
}

/// Adds the answer to `url` to `mock`; the first for a URL wins.
///
/// # Safety
///
/// `mock` must be a live mock, the others live strings, arrays of strings
/// and bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn hex_http_mock_add(
    mock: *const Header,
    url: *const Header,
    status: i64,
    reason: *const Header,
    names: *const Header,
    values: *const Header,
    body: *const Header,
) {
    let mock = inner_of::<Mock>(mock);
    let answer = Answer {
        status: u16::try_from(status).unwrap_or(0),
        reason: str_of(&reason).to_string(),
        headers: pairs(names, values)
            .into_iter()
            .map(|(n, v)| (n.to_ascii_lowercase(), v))
            .collect(),
        body: crate::bytes::bytes(body).to_vec(),
    };
    mock.routes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((str_of(&url).to_string(), Arc::new(answer)));
}

/// Runs `closure`, through `call`, with `mock` answering its fetches, as
/// `hex_fs_memory_run` does with files.
///
/// # Safety
///
/// `mock` must be a live mock, and `closure` a live closure that `call`
/// runs with no arguments and that gives an object.
#[no_mangle]
pub unsafe extern "C" fn hex_http_mock_run(
    mock: *mut Header,
    closure: *mut Header,
    call: u64,
) -> *mut Header {
    // SAFETY: the compiler gives the address of a function of `Entry`'s
    // convention.
    let call: crate::unwind::Entry =
        unsafe { std::mem::transmute::<u64, crate::unwind::Entry>(call) };
    let scope = crate::scope::Cancel::with_context(inner_of::<Mock>(mock));
    // SAFETY: the call takes over a reference to the closure.
    let result = scope.run(|| unsafe {
        crate::object::hex_inc(closure);
        crate::unwind::enter(call, closure as usize, 0)
    });
    match result {
        Some(object) => object as *mut Header,
        None => crate::scope::failed(),
    }
}

/// How many requests were made under `mock`.
///
/// # Safety
///
/// `mock` must be a live mock.
#[no_mangle]
pub unsafe extern "C" fn hex_http_mock_count(mock: *const Header) -> i64 {
    let mock = inner_of::<Mock>(mock);
    let sent = mock.sent.lock().unwrap_or_else(|e| e.into_inner());
    sent.len() as i64
}

/// A text of the `i`th request made under `mock`: 0 its method, 1 its URL,
/// 2 the names of its headers and 3 their values, joined by newlines.
///
/// # Safety
///
/// `mock` must be a live mock.
#[no_mangle]
pub unsafe extern "C" fn hex_http_mock_sent(
    mock: *const Header,
    i: i64,
    field: i64,
) -> *mut Header {
    let mock = inner_of::<Mock>(mock);
    let sent = mock.sent.lock().unwrap_or_else(|e| e.into_inner());
    let Some(logged) = usize::try_from(i).ok().and_then(|i| sent.get(i)) else {
        return text("");
    };
    match field {
        0 => text(&logged.method),
        1 => text(&logged.url),
        2 | 3 => {
            let items: Vec<*mut Header> = logged
                .headers
                .iter()
                .map(|(n, v)| text(if field == 2 { n } else { v }))
                .collect();
            crate::array::of_objects(&items)
        }
        _ => text(""),
    }
}

/// The body of the `i`th request made under `mock`.
///
/// # Safety
///
/// `mock` must be a live mock.
#[no_mangle]
pub unsafe extern "C" fn hex_http_mock_body(mock: *const Header, i: i64) -> *mut Header {
    let mock = inner_of::<Mock>(mock);
    let sent = mock.sent.lock().unwrap_or_else(|e| e.into_inner());
    match usize::try_from(i).ok().and_then(|i| sent.get(i)) {
        Some(logged) => crate::bytes::hex_bytes_new(logged.body.as_ptr(), logged.body.len() as u64),
        None => crate::bytes::hex_bytes_new(std::ptr::null(), 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
